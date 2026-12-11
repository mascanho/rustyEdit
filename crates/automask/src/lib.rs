//! Automatic masks: the subject and the sky of a photo, found by small
//! models (`assets/models/README.md`) run here with ONNX Runtime. Nothing
//! leaves the computer; the only network use is the one-time download of
//! the sky model, which is too big to ship with the app.
//!
//! A mask is made once per photo and kind, fitted to the photo's edges
//! ([`refine`]), and kept in `rustyedit_processing::auto_masks`, where
//! renders find it.

mod refine;

use std::{
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, OnceLock,
    },
};

use anyhow::{anyhow, bail, Context as _};
use image::{imageops, ImageBuffer, Luma, RgbImage};
use ort::{session::Session, value::Tensor};
use rustyedit_core::{AutoMask, DevelopSettings, MaskRaster};
use rustyedit_processing::{auto_masks, DevelopSource};
use sha2::{Digest, Sha256};

/// The models' input size.
const SIZE: u32 = 320;
/// Long edge of a saved mask: enough for its edges to follow the photo's
/// once fitted, small enough to keep and to hand the GPU each render.
const MASK_EDGE: u32 = 1024;

/// The subject model ships inside the app.
static SUBJECT_MODEL: &[u8] = include_bytes!("../../../assets/models/u2netp.onnx");

/// The sky model, fetched on first use.
struct Download {
    url: &'static str,
    file: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const SKY: Download = Download {
    url: "https://huggingface.co/JianyuanWang/skyseg/resolve/3ba8c6df1d9ba9ff26f637c7ba9568ac11a9aa7f/skyseg.onnx",
    file: "skyseg-3ba8c6d.onnx",
    bytes: 175_997_079,
    sha256: "ab9c34c64c3d821220a2886a4a06da4642ffa14d5b30e8d5339056a089aa1d39",
};

fn models_dir() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("rustyedit").join("models"))
}

fn sky_path() -> Option<PathBuf> {
    Some(models_dir()?.join(SKY.file))
}

/// Whether `kind`'s model is on this computer, so masks can be made
/// without asking to download anything.
pub fn is_available(kind: AutoMask) -> bool {
    match kind {
        AutoMask::Subject => true,
        AutoMask::Sky => sky_path().and_then(|p| p.metadata().ok()).is_some_and(|m| m.len() == SKY.bytes),
    }
}

/// How much `kind`'s model download is, in bytes (0 when it ships with
/// the app).
pub fn download_size(kind: AutoMask) -> u64 {
    match kind {
        AutoMask::Subject => 0,
        AutoMask::Sky => SKY.bytes,
    }
}

/// Downloads `kind`'s model (with the system's `curl`), counting the bytes
/// received so far into `progress`, and checks it against its known hash
/// before keeping it. Blocks; run it off the UI thread.
pub fn download(kind: AutoMask, progress: &AtomicU64) -> anyhow::Result<()> {
    if is_available(kind) {
        return Ok(());
    }
    let model = match kind {
        AutoMask::Subject => return Ok(()),
        AutoMask::Sky => SKY,
    };
    let path = sky_path().ok_or_else(|| anyhow!("no folder for app data"))?;
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    let partial = path.with_extension("part");
    let mut child = std::process::Command::new("curl")
        .args(["--fail", "--location", "--silent", "--show-error", "--retry", "2", "--output"])
        .arg(&partial)
        .arg(model.url)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .context("couldn't start curl to download the model")?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        progress.store(partial.metadata().map_or(0, |m| m.len()), Ordering::Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    if !status.success() {
        let mut message = String::new();
        if let Some(mut err) = child.stderr.take() {
            let _ = err.read_to_string(&mut message);
        }
        let _ = std::fs::remove_file(&partial);
        bail!("download failed: {}", message.trim());
    }
    progress.store(model.bytes, Ordering::Relaxed);
    if sha256_of(&partial)? != model.sha256 {
        let _ = std::fs::remove_file(&partial);
        bail!("the downloaded model isn't the expected file; it was deleted");
    }
    std::fs::rename(&partial, &path)?;
    Ok(())
}

fn sha256_of(path: &Path) -> anyhow::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The ONNX Runtime environment: one per process.
fn environment() -> anyhow::Result<&'static ort::environment::Environment> {
    static ENV: OnceLock<Result<ort::environment::Environment, String>> = OnceLock::new();
    ENV.get_or_init(|| ort::init().with_name("rustyedit").build().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| anyhow!("couldn't start ONNX Runtime: {e}"))
}

/// A loaded model, kept for the rest of the session: loading takes a
/// second or more (much more for the sky), running a tenth of that.
fn session(kind: AutoMask) -> anyhow::Result<Arc<Mutex<Session>>> {
    static SESSIONS: Mutex<Vec<(AutoMask, Arc<Mutex<Session>>)>> = Mutex::new(Vec::new());
    // Held while loading, so two masks of a kind don't load it twice.
    let mut sessions = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, session)) = sessions.iter().find(|(k, _)| *k == kind) {
        return Ok(session.clone());
    }
    let mut builder = Session::builder(environment()?).map_err(|e| anyhow!("{e}"))?;
    let session = match kind {
        AutoMask::Subject => builder.commit_from_memory(SUBJECT_MODEL),
        AutoMask::Sky => {
            if !is_available(kind) {
                bail!("the sky model hasn't been downloaded");
            }
            let path = sky_path().ok_or_else(|| anyhow!("no folder for app data"))?;
            builder.commit_from_file(path)
        }
    }
    .map_err(|e| anyhow!("couldn't load the {} model: {e}", kind.slug()))?;
    let session = Arc::new(Mutex::new(session));
    sessions.push((kind, session.clone()));
    Ok(session)
}

/// Loads `kind`'s model now (if it's on this computer), so the first mask
/// doesn't wait for it.
pub fn warm_up(kind: AutoMask) {
    if is_available(kind) {
        let _ = session(kind);
    }
}

/// How strongly each pixel of `photo` (sRGB) is `kind`, 0..=1, at the
/// model's size.
fn infer(kind: AutoMask, photo: &RgbImage) -> anyhow::Result<ImageBuffer<Luma<f32>, Vec<f32>>> {
    let small = imageops::resize(photo, SIZE, SIZE, imageops::FilterType::Triangle);
    // ImageNet normalisation, as both models were trained with.
    let (mean, std) = ([0.485f32, 0.456, 0.406], [0.229f32, 0.224, 0.225]);
    let n = (SIZE * SIZE) as usize;
    let mut input = vec![0f32; 3 * n];
    for (i, px) in small.pixels().enumerate() {
        for c in 0..3 {
            input[c * n + i] = (px[c] as f32 / 255.0 - mean[c]) / std[c];
        }
    }
    let tensor = Tensor::from_array(([1usize, 3, SIZE as usize, SIZE as usize], input))
        .map_err(|e| anyhow!("{e}"))?;
    let session = session(kind)?;
    let mut session = session.lock().unwrap_or_else(|e| e.into_inner());
    let outputs = session.run(ort::inputs![tensor]).map_err(|e| anyhow!("{e}"))?;
    // The first output is the fused, full-size answer.
    let (shape, data) = outputs[0].try_extract_tensor::<f32>().map_err(|e| anyhow!("{e}"))?;
    let (h, w) = match **shape {
        [.., h, w] => (h as u32, w as u32),
        _ => bail!("unexpected model output"),
    };
    ImageBuffer::from_raw(w, h, data.iter().map(|v| v.clamp(0.0, 1.0)).collect())
        .ok_or_else(|| anyhow!("unexpected model output size"))
}

/// Finds `kind` on `photo` (sRGB, upright as decoded): the model's answer
/// fitted to the photo's edges.
pub fn find(kind: AutoMask, photo: &RgbImage) -> anyhow::Result<MaskRaster> {
    let (w, h) = photo.dimensions();
    if w < 2 || h < 2 {
        bail!("the photo is too small");
    }
    let guide = if w.max(h) > MASK_EDGE {
        let scale = MASK_EDGE as f32 / w.max(h) as f32;
        let (nw, nh) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
        imageops::resize(photo, nw, nh, imageops::FilterType::Triangle)
    } else {
        photo.clone()
    };
    let coarse = infer(kind, &guide)?;
    let refined = refine::refine(&coarse, &guide);
    let (rw, rh) = refined.dimensions();
    MaskRaster::new(rw, rh, refined.into_raw()).ok_or_else(|| anyhow!("empty mask"))
}

/// Makes `kind`'s mask for the photo `source` was decoded from (it must
/// carry the photo's key, as `rustyedit_io::open_for_develop` sets), and
/// keeps it where renders find it. Nothing to do if it's already made.
pub fn make_from(source: &DevelopSource, kind: AutoMask) -> anyhow::Result<()> {
    let photo = source.origin();
    if photo == 0 {
        bail!("don't know which photo this is");
    }
    if auto_masks::has(photo, kind) {
        return Ok(());
    }
    let small = rustyedit_processing::prepare_preview(source, MASK_EDGE);
    // The photo as decoded, in sRGB: no edits, which would change what
    // the model sees from one edit to the next.
    let rgb = rustyedit_processing::apply(&small, &DevelopSettings::default());
    auto_masks::insert(photo, kind, find(kind, &rgb)?);
    Ok(())
}

/// [`make_from`] for the photo at `path`, decoding it first. For renders
/// away from Develop (export), so a mask made in another session or on
/// another computer is made again. Only the kinds whose model is here.
pub fn ensure(path: &Path, kinds: &[AutoMask]) -> anyhow::Result<()> {
    let photo = auto_masks::photo_key(path);
    let missing: Vec<AutoMask> = kinds
        .iter()
        .copied()
        .filter(|k| is_available(*k) && !auto_masks::has(photo, *k))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let source = rustyedit_io::open_for_develop(path)?;
    for kind in missing {
        make_from(&source, kind)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_subject_model_is_the_known_file() {
        let digest: String =
            Sha256::digest(SUBJECT_MODEL).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(digest, "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8");
        assert!(is_available(AutoMask::Subject));
        assert_eq!(download_size(AutoMask::Subject), 0);
    }

    #[test]
    fn a_subject_layer_lifts_the_subject_of_a_photo_on_disk() {
        use rustyedit_core::{Gradient, GradientKind, LocalAdjust};
        let dir = std::env::temp_dir().join(format!("rustyedit-automask-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        auto_masks::set_cache_dir(dir.join("masks"));
        let path = dir.join("disc.png");
        RgbImage::from_fn(400, 300, |x, y| {
            let d = ((x as f32 - 200.0).powi(2) + (y as f32 - 150.0).powi(2)).sqrt();
            image::Rgb(if d < 70.0 { [90, 90, 90] } else { [200, 200, 200] })
        })
        .save(&path)
        .unwrap();

        // As an export does: decode, make the masks, render.
        let source = rustyedit_io::open_for_develop(&path).unwrap();
        assert_eq!(source.origin(), auto_masks::photo_key(&path));
        let mut settings = DevelopSettings::default();
        settings.gradients.push(Gradient {
            kind: GradientKind::Subject,
            adjust: LocalAdjust { exposure: 60.0, ..Default::default() },
            ..Default::default()
        });
        let before = rustyedit_processing::apply(&source, &settings);
        ensure(&path, &settings.gradients.auto_masks()).unwrap();
        assert!(auto_masks::has(source.origin(), AutoMask::Subject));
        let after = rustyedit_processing::apply(&source, &settings);
        let luma = |img: &RgbImage, x, y| img.get_pixel(x, y)[1] as i32;
        // The disc is lifted; the ground isn't.
        assert_eq!(luma(&before, 200, 150), luma(&rustyedit_processing::apply(&source, &DevelopSettings::default()), 200, 150));
        assert!(luma(&after, 200, 150) > luma(&before, 200, 150) + 30);
        assert!((luma(&after, 20, 20) - luma(&before, 20, 20)).abs() <= 2);
        // Saved: a fresh decode of the same file finds it again.
        let again = rustyedit_io::open_for_develop(&path).unwrap();
        assert!(auto_masks::has(again.origin(), AutoMask::Subject));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_subject_model_finds_a_shape_on_a_plain_ground() {
        // A dark disc on a light ground: the obvious subject.
        let photo = RgbImage::from_fn(400, 300, |x, y| {
            let d = ((x as f32 - 200.0).powi(2) + (y as f32 - 150.0).powi(2)).sqrt();
            image::Rgb(if d < 70.0 { [40, 50, 160] } else { [235, 230, 220] })
        });
        let mask = find(AutoMask::Subject, &photo).unwrap();
        assert_eq!((mask.width, mask.height), (400, 300));
        assert!(mask.sample(0.5, 0.5) > 0.8, "centre {}", mask.sample(0.5, 0.5));
        assert!(mask.sample(0.05, 0.05) < 0.2, "corner {}", mask.sample(0.05, 0.05));
    }
}
