//! Where the pictures of automatic masks (`rustyedit_core::auto_mask`)
//! are kept: per photo and kind, in memory for the photos in use and on
//! disk (as small greyscale PNGs) so they're found again next time.
//!
//! The model that makes them lives in the `rustyedit-automask` crate;
//! this is only the store renders read from.

use std::{
    hash::Hasher,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
};

use rustyedit_core::{AutoMask, Gradient, MaskRaster};

/// How many pictures are kept in memory.
const IN_MEMORY: usize = 24;

static DIR: OnceLock<PathBuf> = OnceLock::new();
type Entry = ((u64, AutoMask), Arc<MaskRaster>);
/// Most recently used last.
static MEMORY: Mutex<Vec<Entry>> = Mutex::new(Vec::new());

/// Where the pictures are saved. Set once, at start-up.
pub fn set_cache_dir(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = DIR.set(dir);
}

/// The key a photo's masks are kept under: its path, size and modified
/// time, so changing the file (e.g. in another app) finds its masks
/// again. Never 0, which means "no photo".
pub fn photo_key(path: &Path) -> u64 {
    // FNV-1a: stable across runs (the default hasher isn't).
    struct Fnv(u64);
    impl Hasher for Fnv {
        fn write(&mut self, bytes: &[u8]) {
            for b in bytes {
                self.0 = (self.0 ^ *b as u64).wrapping_mul(0x100_0000_01b3);
            }
        }
        fn finish(&self) -> u64 {
            self.0
        }
    }
    let mut hash = Fnv(0xcbf2_9ce4_8422_2325);
    hash.write(path.as_os_str().as_encoded_bytes());
    if let Ok(meta) = std::fs::metadata(path) {
        hash.write(&meta.len().to_le_bytes());
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        hash.write(&modified.to_le_bytes());
    }
    hash.finish().max(1)
}

fn file(photo: u64, kind: AutoMask) -> Option<PathBuf> {
    Some(DIR.get()?.join(format!("{photo:016x}-{}.png", kind.slug())))
}

fn remember(key: (u64, AutoMask), raster: Arc<MaskRaster>) {
    let mut memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
    memory.retain(|(k, _)| *k != key);
    memory.push((key, raster));
    let excess = memory.len().saturating_sub(IN_MEMORY);
    memory.drain(..excess);
}

/// The picture of `photo`'s `kind` mask, if it has been made.
pub fn get(photo: u64, kind: AutoMask) -> Option<Arc<MaskRaster>> {
    if photo == 0 {
        return None;
    }
    let key = (photo, kind);
    {
        let mut memory = MEMORY.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = memory.iter().position(|(k, _)| *k == key) {
            let entry = memory.remove(pos);
            let raster = entry.1.clone();
            memory.push(entry);
            return Some(raster);
        }
    }
    let path = file(photo, kind).filter(|p| p.exists())?;
    let image = image::open(&path).ok()?.to_luma8();
    let (w, h) = image.dimensions();
    let raster = Arc::new(MaskRaster::new(w, h, image.into_raw())?);
    remember(key, raster.clone());
    Some(raster)
}

/// Whether `photo`'s `kind` mask has been made.
pub fn has(photo: u64, kind: AutoMask) -> bool {
    get(photo, kind).is_some()
}

/// Keeps `raster` as `photo`'s `kind` mask (also on disk, best effort).
pub fn insert(photo: u64, kind: AutoMask, raster: MaskRaster) -> Arc<MaskRaster> {
    if let Some(path) = file(photo, kind) {
        if let Some(image) =
            image::GrayImage::from_raw(raster.width, raster.height, raster.data.clone())
        {
            // Written whole, then moved into place, so a reader never sees half.
            let partial = path.with_extension("part.png");
            if image.save(&partial).is_ok() {
                let _ = std::fs::rename(&partial, &path);
            }
        }
    }
    let raster = Arc::new(raster);
    remember((photo, kind), raster.clone());
    raster
}

/// The picture each of `layers` draws from (`None` for drawn layers).
pub(crate) fn for_layers(layers: &[Gradient]) -> Vec<Option<Arc<MaskRaster>>> {
    layers.iter().map(for_layer).collect()
}

pub(crate) fn for_layer(layer: &Gradient) -> Option<Arc<MaskRaster>> {
    get(layer.photo, layer.kind.auto_mask()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_are_kept_per_photo_and_kind() {
        let raster = MaskRaster::new(1, 1, vec![200]).unwrap();
        insert(41, AutoMask::Sky, raster.clone());
        assert_eq!(get(41, AutoMask::Sky).as_deref(), Some(&raster));
        assert!(get(41, AutoMask::Subject).is_none());
        assert!(get(42, AutoMask::Sky).is_none());
        assert!(get(0, AutoMask::Sky).is_none());
    }

    #[test]
    fn a_photo_key_changes_with_the_file() {
        let dir = std::env::temp_dir().join(format!("rustyedit-key-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.jpg");
        std::fs::write(&path, b"one").unwrap();
        let first = photo_key(&path);
        assert_eq!(first, photo_key(&path));
        std::fs::write(&path, b"three").unwrap();
        assert_ne!(first, photo_key(&path));
        assert_ne!(photo_key(&dir.join("b.jpg")), photo_key(&path));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
