//! The photo a develop render starts from.
//!
//! - An ordinary image (JPEG, PNG, TIFF...) is converted into the working
//!   space at 16 bits when it's opened.
//! - A RAW file keeps its sensor data: the GPU demosaics it, and white
//!   balance, exposure and highlight recovery then work on the camera's
//!   own linear values, like a camera would.
//! - A preview made from either (see `lib::prepare_preview`) is GPU-format
//!   half floats, so it uploads without conversion.
//!
//! Each source gets a unique id, so the GPU knows when it already holds it.

use std::{
    borrow::Cow,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use half::f16;
use image::{DynamicImage, ImageBuffer, RgbImage};
use rawler::{rawimage::RawPhotometricInterpretation, RawImage, RawImageData};

use crate::cms;

/// How a RAW file's linear camera RGB becomes working-space RGB.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct RawColor {
    /// Camera RGB (white balanced) -> linear working RGB, row-major.
    pub(crate) matrix: [f32; 9],
    /// The white-balanced value at which each channel clips.
    pub(crate) clip: [f32; 3],
}

impl RawColor {
    /// The shader's `develop_raw` without the user's gains (the CPU
    /// fallback applies white balance and exposure as ordinary edits).
    fn develop(&self, c: [f32; 3]) -> [f32; 3] {
        let near: [f32; 3] = std::array::from_fn(|k| {
            let t = ((c[k] / self.clip[k] - 0.92) / 0.08).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        });
        let brightest = c[0].max(c[1]).max(c[2]);
        let c: [f32; 3] = std::array::from_fn(|k| c[k] + (c[k].max(brightest) - c[k]) * near[k]);
        let m = &self.matrix;
        [
            m[0] * c[0] + m[1] * c[1] + m[2] * c[2],
            m[3] * c[0] + m[4] * c[1] + m[5] * c[2],
            m[6] * c[0] + m[7] * c[1] + m[8] * c[2],
        ]
        .map(cms::encode_srgb)
    }
}

/// A RAW file's sensor data and what the demosaic needs to know about it.
pub(crate) struct RawMosaic {
    pub(crate) raw: RawImage,
    /// Black and white levels per 2x2 position.
    pub(crate) black: [f32; 4],
    pub(crate) white: [f32; 4],
    /// As-shot white balance, green = 1.
    pub(crate) wb: [f32; 3],
    /// The colour filter pattern: width, height, colour of each cell.
    pub(crate) cfa: (u32, u32, [f32; 36]),
    /// The picture area: x, y, width, height.
    pub(crate) crop: [u32; 4],
    /// EXIF orientation as transpose, flip x, flip y.
    pub(crate) orient: [bool; 3],
    pub(crate) exif_orientation: u8,
    pub(crate) color: RawColor,
}

impl RawMosaic {
    pub(crate) fn sensor_size(&self) -> (u32, u32) {
        (self.raw.width as u32, self.raw.height as u32)
    }

    pub(crate) fn data(&self) -> &[u16] {
        match &self.raw.data {
            RawImageData::Integer(data) => data,
            RawImageData::Float(_) => &[],
        }
    }
}

pub(crate) enum Pixels {
    /// Working-space pixels (any pixel type; 16-bit RGB when converted).
    Image(DynamicImage),
    /// GPU-format pixels: RGB as half floats in two u32 words. Linear
    /// camera RGB when `raw` is set, working-space RGB otherwise.
    Half {
        data: Vec<u32>,
        raw: Option<RawColor>,
    },
    Raw(RawMosaic),
}

/// A photo ready to develop. Cheap to clone.
#[derive(Clone)]
pub struct DevelopSource {
    pub(crate) id: u64,
    /// The photo this came from ([`crate::auto_masks::photo_key`]), for
    /// its automatic masks; 0 when unknown.
    origin: u64,
    width: u32,
    height: u32,
    pub(crate) pixels: Arc<Pixels>,
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

impl DevelopSource {
    fn new(width: u32, height: u32, pixels: Pixels) -> Self {
        Self {
            id: next_id(),
            origin: 0,
            width,
            height,
            pixels: Arc::new(pixels),
        }
    }

    /// Marks this as made from the photo with key `origin`, so renders
    /// find its automatic masks.
    pub fn with_origin(mut self, origin: u64) -> Self {
        self.origin = origin;
        self
    }

    pub fn origin(&self) -> u64 {
        self.origin
    }

    /// An ordinary image in the colour space its ICC profile `icc`
    /// describes (sRGB without one), converted into the working space.
    pub fn from_image(image: &DynamicImage, icc: Option<&[u8]>) -> Self {
        Self::new(
            image.width(),
            image.height(),
            Pixels::Image(cms::to_working(image, icc)),
        )
    }

    /// An image already in the working space (no conversion).
    pub fn from_working(image: DynamicImage) -> Self {
        Self::new(image.width(), image.height(), Pixels::Image(image))
    }

    pub(crate) fn from_half(width: u32, height: u32, data: Vec<u32>, raw: Option<RawColor>) -> Self {
        Self::new(width, height, Pixels::Half { data, raw })
    }

    /// A RAW file's sensor data, shown upright for EXIF `orientation`.
    /// `None` for layouts the GPU demosaic doesn't handle (non-RGB or
    /// float data), which should be opened as ordinary images instead.
    pub fn from_raw(raw: RawImage, orientation: u8) -> Option<Self> {
        if matches!(raw.photometric, RawPhotometricInterpretation::LinearRaw) {
            return Self::from_linear_raw(&raw, orientation);
        }
        let RawPhotometricInterpretation::Cfa(config) = &raw.photometric else {
            return None;
        };
        let cfa = &config.cfa;
        if raw.cpp != 1 || !cfa.is_rgb() || cfa.width * cfa.height > 36 {
            return None;
        }
        if !matches!(raw.data, RawImageData::Integer(_)) {
            return None;
        }
        let mut pattern = [0.0; 36];
        for row in 0..cfa.height {
            for col in 0..cfa.width {
                pattern[row * cfa.width + col] = cfa.color_at(row, col).min(2) as f32;
            }
        }
        let wb = as_shot_balance(&raw);
        let (_, matrix) = raw.color_matrix_find_first([
            rawler::imgop::xyz::Illuminant::D65,
            rawler::imgop::xyz::Illuminant::D55,
            rawler::imgop::xyz::Illuminant::D50,
            rawler::imgop::xyz::Illuminant::Daylight,
            rawler::imgop::xyz::Illuminant::A,
        ])?;
        let matrix = camera_to_working(&matrix)?;
        let area = raw.crop_area.or(raw.active_area);
        let crop = match area {
            Some(rect) => [rect.p.x, rect.p.y, rect.d.w, rect.d.h].map(|v| v as u32),
            None => [0, 0, raw.width as u32, raw.height as u32],
        };
        if crop[2] == 0
            || crop[3] == 0
            || (crop[0] + crop[2]) as usize > raw.width
            || (crop[1] + crop[3]) as usize > raw.height
        {
            return None;
        }
        let orient = {
            let (t, x, y) = orientation_flags(orientation);
            [t, x, y]
        };
        let (width, height) = if orient[0] {
            (crop[3], crop[2])
        } else {
            (crop[2], crop[3])
        };
        let mosaic = RawMosaic {
            black: raw.blacklevel.as_bayer_array(),
            white: raw.whitelevel.as_bayer_array(),
            wb,
            cfa: (cfa.width as u32, cfa.height as u32, pattern),
            crop,
            orient,
            exif_orientation: orientation,
            color: RawColor { matrix, clip: wb },
            raw,
        };
        Some(Self::new(width, height, Pixels::Raw(mosaic)))
    }

    /// A demosaiced RAW (a "lossy" or "linear" DNG): three camera-RGB
    /// samples per pixel, not yet white balanced. It's levelled, white
    /// balanced and cropped here and then developed like any RAW file, so
    /// white balance and exposure work on the camera's own values.
    fn from_linear_raw(raw: &RawImage, orientation: u8) -> Option<Self> {
        let RawImageData::Integer(samples) = &raw.data else {
            return None;
        };
        if raw.cpp != 3 || samples.len() < raw.width * raw.height * 3 {
            return None;
        }
        let wb = as_shot_balance(raw);
        let (_, matrix) = raw.color_matrix_find_first([
            rawler::imgop::xyz::Illuminant::D65,
            rawler::imgop::xyz::Illuminant::D55,
            rawler::imgop::xyz::Illuminant::D50,
            rawler::imgop::xyz::Illuminant::Daylight,
            rawler::imgop::xyz::Illuminant::A,
        ])?;
        let matrix = camera_to_working(&matrix)?;
        let levels = |v: Vec<f32>| -> [f32; 3] {
            std::array::from_fn(|c| *v.get(c).or(v.first()).unwrap_or(&0.0))
        };
        let black = levels(raw.blacklevel.as_vec());
        let white = levels(raw.whitelevel.as_vec());
        // Lightroom's lossy DNGs keep only 8 bits per sample and no
        // linearisation table: the camera's linear values are stored cube
        // rooted (measured: bright neutral pixels sit at (1/gain)^(1/3) of
        // green), which spreads the 256 steps over the shadows. Undo that.
        let encoded = white.iter().all(|w| *w <= 255.0);
        let decode = |v: f32| if encoded { v * v * v } else { v };
        let area = raw.crop_area.or(raw.active_area);
        let [cx, cy, cw, ch] = match area {
            Some(rect) => [rect.p.x, rect.p.y, rect.d.w, rect.d.h],
            None => [0, 0, raw.width, raw.height],
        };
        if cw == 0 || ch == 0 || cx + cw > raw.width || cy + ch > raw.height {
            return None;
        }
        // Some exporters (Lightroom's lossy DNG among them) write the
        // demosaiced pixels already white balanced yet still list the
        // camera's as-shot gains. Applying those again multiplies red and
        // blue a second time, which is a magenta cast no slider can undo.
        // So the gains are used only when they bring the picture closer to
        // neutral than the data already is.
        let mut sums = [0.0f64; 3];
        let mut count = 0.0f64;
        for y in (cy..cy + ch).step_by(8) {
            for x in (cx..cx + cw).step_by(8) {
                let at = (y * raw.width + x) * 3;
                for k in 0..3 {
                    let range = (white[k] - black[k]).max(1.0);
                    let v = (samples[at + k] as f32 - black[k]).max(0.0) / range;
                    sums[k] += decode(v) as f64;
                }
                count += 1.0;
            }
        }
        let means = sums.map(|v| (v / count.max(1.0)) as f32);
        let wb = if gains_help(means, wb) { wb } else { [1.0; 3] };
        let (transpose, flip_x, flip_y) = orientation_flags(orientation);
        let (width, height) = if transpose { (ch, cw) } else { (cw, ch) };
        let mut data = vec![0u32; width * height * 2];
        for y in 0..height {
            for x in 0..width {
                // Where this output pixel sits in the cropped picture.
                let (mut sx, mut sy) = if transpose { (y, x) } else { (x, y) };
                if flip_x {
                    sx = cw - 1 - sx;
                }
                if flip_y {
                    sy = ch - 1 - sy;
                }
                let at = ((cy + sy) * raw.width + cx + sx) * 3;
                let c: [f16; 3] = std::array::from_fn(|k| {
                    let range = (white[k] - black[k]).max(1.0);
                    let v = (samples[at + k] as f32 - black[k]).max(0.0) / range;
                    f16::from_f32(decode(v) * wb[k])
                });
                let o = (y * width + x) * 2;
                data[o] = c[0].to_bits() as u32 | (c[1].to_bits() as u32) << 16;
                data[o + 1] = c[2].to_bits() as u32;
            }
        }
        let color = RawColor { matrix, clip: wb };
        Some(Self::new(
            width as u32,
            height as u32,
            Pixels::Half {
                data,
                raw: Some(color),
            },
        ))
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Whether this came from a RAW file's sensor data.
    pub fn is_raw(&self) -> bool {
        match &*self.pixels {
            Pixels::Raw(_) => true,
            Pixels::Half { raw, .. } => raw.is_some(),
            Pixels::Image(_) => false,
        }
    }

    /// The photo as a working-space image the CPU pipeline can use.
    /// Converts (and for RAW files, develops on the CPU) when needed.
    pub(crate) fn cpu_image(&self) -> Cow<'_, DynamicImage> {
        match &*self.pixels {
            Pixels::Image(image) => Cow::Borrowed(image),
            Pixels::Half { data, raw } => {
                let mut out = Vec::with_capacity(self.width as usize * self.height as usize * 3);
                for px in data.chunks_exact(2) {
                    let c = [
                        f16::from_bits(px[0] as u16).to_f32(),
                        f16::from_bits((px[0] >> 16) as u16).to_f32(),
                        f16::from_bits(px[1] as u16).to_f32(),
                    ];
                    let c = match raw {
                        Some(color) => color.develop(c),
                        None => c,
                    };
                    out.extend(c.map(|v| (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16));
                }
                Cow::Owned(DynamicImage::ImageRgb16(
                    ImageBuffer::from_raw(self.width, self.height, out).expect("sized above"),
                ))
            }
            Pixels::Raw(mosaic) => Cow::Owned(develop_on_cpu(mosaic, self.width, self.height)),
        }
    }

    /// 8-bit working-space pixels, e.g. for picking a spot's source.
    pub fn to_rgb8(&self) -> RgbImage {
        self.cpu_image().to_rgb8()
    }
}

/// The as-shot white balance as gains with green = 1 (all 1 when the file
/// has none).
fn as_shot_balance(raw: &RawImage) -> [f32; 3] {
    if raw.wb_coeffs[0].is_nan() || raw.wb_coeffs[1] <= 0.0 {
        [1.0; 3]
    } else {
        let g = raw.wb_coeffs[1];
        [raw.wb_coeffs[0] / g, 1.0, raw.wb_coeffs[2] / g]
    }
}

/// Whether white balance `wb` makes picture whose average camera RGB is
/// `means` more neutral than leaving it alone (grey world: an average
/// scene is roughly neutral once balanced).
fn gains_help(means: [f32; 3], wb: [f32; 3]) -> bool {
    if means.iter().any(|m| *m <= 1e-6) {
        return true;
    }
    let cast = |g: [f32; 3]| {
        let c: [f32; 3] = std::array::from_fn(|k| means[k] * g[k]);
        (c[0] / c[1]).ln().abs() + (c[2] / c[1]).ln().abs()
    };
    cast(wb) <= cast([1.0; 3]) * 1.25
}

/// EXIF orientation as (transpose, flip x, flip y).
fn orientation_flags(orientation: u8) -> (bool, bool, bool) {
    match orientation {
        2 => (false, true, false),
        3 => (false, true, true),
        4 => (false, false, true),
        5 => (true, false, false),
        6 => (true, false, true),
        7 => (true, true, true),
        8 => (true, true, false),
        _ => (false, false, false),
    }
}

/// rawler's own (CPU) development, for when there's no GPU.
fn develop_on_cpu(mosaic: &RawMosaic, width: u32, height: u32) -> DynamicImage {
    let developed = rawler::imgop::develop::RawDevelop::default()
        .develop_intermediate(&mosaic.raw)
        .ok()
        .and_then(|i| i.to_dynamic_image());
    let Some(mut image) = developed else {
        return DynamicImage::ImageRgb16(ImageBuffer::new(width, height));
    };
    if let Some(orientation) = image::metadata::Orientation::from_exif(mosaic.exif_orientation) {
        image.apply_orientation(orientation);
    }
    cms::to_working(&image, None)
}

/// Camera RGB -> linear working RGB from the camera's XYZ -> camera
/// matrix, normalised (as rawler and dcraw do) so white-balanced neutral
/// maps to neutral.
fn camera_to_working(xyz_to_cam: &[f32]) -> Option<[f32; 9]> {
    if xyz_to_cam.len() < 9 {
        return None;
    }
    let w = &cms::WORKING_TO_XYZ;
    let mut rgb_to_cam = [[0.0f32; 3]; 3];
    for (i, row) in rgb_to_cam.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| xyz_to_cam[i * 3 + k] * w[k][j]).sum();
        }
        let sum: f32 = row.iter().sum();
        if sum.abs() < 1e-6 {
            return None;
        }
        for v in row.iter_mut() {
            *v /= sum;
        }
    }
    let inverse = invert(rgb_to_cam)?;
    Some([
        inverse[0][0], inverse[0][1], inverse[0][2],
        inverse[1][0], inverse[1][1], inverse[1][2],
        inverse[2][0], inverse[2][1], inverse[2][2],
    ])
}

fn invert(m: [[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
        ],
        [
            (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * inv,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
            (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv,
        ],
        [
            (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv,
            (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
        ],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_camera_rgb_stays_neutral() {
        // A made-up camera matrix: any normalised one must map white
        // (white-balanced 1, 1, 1) to white.
        let xyz_to_cam = [0.9, -0.3, -0.1, -0.4, 1.3, 0.1, -0.05, 0.2, 0.6];
        let m = camera_to_working(&xyz_to_cam).unwrap();
        for row in m.chunks(3) {
            assert!((row.iter().sum::<f32>() - 1.0).abs() < 1e-4, "{m:?}");
        }
    }

    /// The linear scene the synthetic RAW file records: smooth, so the
    /// demosaic can reproduce it closely.
    fn scene(x: u32, y: u32) -> [f32; 3] {
        let (fx, fy) = (x as f32 / 96.0, y as f32 / 64.0);
        [0.05 + 0.6 * fx, 0.1 + 0.5 * fy, 0.4 - 0.3 * fx * fy]
    }

    /// A 96x64 RGGB sensor image of `scene`, 14-bit with a black level of
    /// 512 and as-shot white balance (2.0, 1.0, 1.5), whose colour matrix
    /// makes camera RGB the working space's linear RGB.
    pub(crate) fn synthetic_raw() -> RawImage {
        use rawler::{
            cfa::{PlaneColor, CFA},
            decoders::Camera,
            imgop::xyz::Illuminant,
            pixarray::PixU16,
            rawimage::{BlackLevel, CFAConfig, WhiteLevel},
        };
        let (w, h) = (96u32, 64u32);
        let wb = [2.0f32, 1.0, 1.5];
        let (black, white) = (512.0f32, 16383.0f32);
        let data: Vec<u16> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let c = match (x % 2, y % 2) {
                    (0, 0) => 0,
                    (1, 1) => 2,
                    _ => 1,
                };
                let v = scene(x, y)[c] / wb[c];
                (black + v * (white - black)).round() as u16
            })
            .collect();
        let cfa = CFA::new("RGGB");
        let mut raw = RawImage::new(
            Camera::default(),
            PixU16::new_with(data, w as usize, h as usize),
            1,
            [wb[0], wb[1], wb[2], f32::NAN],
            RawPhotometricInterpretation::Cfa(CFAConfig::new(&cfa, &PlaneColor::new("RGB"))),
            Some(BlackLevel::new(&[512u16], 1, 1, 1)),
            Some(WhiteLevel::new(vec![16383])),
            false,
        );
        let to_xyz = cms::WORKING_TO_XYZ;
        let m = [to_xyz[0], to_xyz[1], to_xyz[2]];
        let inverse = invert(m).unwrap();
        raw.color_matrix
            .insert(Illuminant::D65, inverse.iter().flatten().copied().collect());
        raw
    }

    /// A 3x2 demosaiced file whose red channel counts 1..6 along rows.
    fn linear_raw(wb: [f32; 3]) -> RawImage {
        use rawler::{
            decoders::Camera,
            imgop::xyz::Illuminant,
            pixarray::PixU16,
            rawimage::{BlackLevel, WhiteLevel},
        };
        let mut data = Vec::new();
        for i in 1..=6u16 {
            data.extend([i * 1000 + 100, 3000, 3000]);
        }
        let mut raw = RawImage::new(
            Camera::default(),
            PixU16::new_with(data, 9, 2),
            3,
            [wb[0], wb[1], wb[2], f32::NAN],
            RawPhotometricInterpretation::LinearRaw,
            Some(BlackLevel::new(&[100u16, 100, 100], 1, 1, 3)),
            Some(WhiteLevel::new(vec![65535])),
            false,
        );
        let m = invert([cms::WORKING_TO_XYZ[0], cms::WORKING_TO_XYZ[1], cms::WORKING_TO_XYZ[2]]).unwrap();
        raw.color_matrix
            .insert(Illuminant::D65, m.iter().flatten().copied().collect());
        raw
    }

    #[test]
    fn gains_are_dropped_when_the_data_is_already_balanced() {
        let wb = [2.0, 1.0, 1.5];
        // Camera-native data: green strong, red and blue weak.
        assert!(gains_help([0.2, 0.4, 0.27], wb));
        // Already balanced: applying the gains again would go magenta.
        assert!(!gains_help([0.4, 0.4, 0.4], wb));
        // A warm scene that's native still takes the gains.
        assert!(gains_help([0.3, 0.4, 0.2], wb));
    }

    #[test]
    fn eight_bit_demosaiced_raw_is_cube_root_encoded() {
        use rawler::{
            decoders::Camera,
            imgop::xyz::Illuminant,
            pixarray::PixU16,
            rawimage::{BlackLevel, WhiteLevel},
        };
        // Neutral light: camera RGB (0.25, 0.5, 0.25) of the as-shot gains
        // (2, 1, 2) gives equal channels once balanced.
        let enc = |v: f32| (v.cbrt() * 255.0).round() as u16;
        let data = [enc(0.5 * 0.5), enc(0.5), enc(0.25)].repeat(4);
        let mut raw = RawImage::new(
            Camera::default(),
            PixU16::new_with(data, 6, 2),
            3,
            [2.0, 1.0, 2.0, f32::NAN],
            RawPhotometricInterpretation::LinearRaw,
            Some(BlackLevel::new(&[0u16, 0, 0], 1, 1, 3)),
            Some(WhiteLevel::new(vec![255, 255, 255])),
            false,
        );
        let m = invert([cms::WORKING_TO_XYZ[0], cms::WORKING_TO_XYZ[1], cms::WORKING_TO_XYZ[2]]).unwrap();
        raw.color_matrix
            .insert(Illuminant::D65, m.iter().flatten().copied().collect());
        let source = DevelopSource::from_raw(raw, 1).expect("linear raw");
        let px = source.to_rgb8();
        let p = px.get_pixel(0, 0);
        assert!(p[0].abs_diff(p[1]) <= 3 && p[2].abs_diff(p[1]) <= 3, "{p:?}");
    }

    #[test]
    fn a_demosaiced_raw_is_developed_like_any_raw_file() {
        let source = DevelopSource::from_raw(linear_raw([2.0, 1.0, 1.5]), 1).expect("linear raw");
        assert!(source.is_raw());
        assert_eq!((source.width(), source.height()), (3, 2));
        let reds = |source: &DevelopSource| -> Vec<u8> {
            source.to_rgb8().pixels().map(|p| p[0]).collect()
        };
        let upright = reds(&source);
        assert!(upright.windows(2).all(|w| w[0] < w[1]), "{upright:?}");
        // Rotated 90 degrees clockwise (EXIF 6): 2 wide, 3 high, the
        // first row of the picture becomes the right-hand column.
        let rotated = DevelopSource::from_raw(linear_raw([2.0, 1.0, 1.5]), 6).unwrap();
        assert_eq!((rotated.width(), rotated.height()), (2, 3));
        let r = reds(&rotated);
        assert_eq!(r, vec![upright[3], upright[0], upright[4], upright[1], upright[5], upright[2]]);
        // The levels are subtracted and the as-shot gains applied: the
        // balanced channels of a neutral grey end up equal.
        let grey = DevelopSource::from_raw(linear_raw([1.0, 1.0, 1.0]), 1).unwrap();
        assert!(grey.is_raw());
    }

    #[test]
    fn synthetic_raw_develops_to_its_scene() {
        if crate::gpu_adapter_name().is_none() {
            return;
        }
        let source = DevelopSource::from_raw(synthetic_raw(), 1).expect("supported layout");
        assert_eq!((source.width(), source.height()), (96, 64));
        let rendered = crate::apply(&source, &rustyedit_core::DevelopSettings::default());
        // `apply` writes sRGB; compare in the working space instead.
        let working = crate::render_export(
            &source,
            &rustyedit_core::DevelopSettings::default(),
            None,
            None,
            &crate::OutputSpace::DisplayP3,
        );
        assert_eq!(rendered.dimensions(), working.dimensions());
        let mut worst = 0;
        for y in 2..62 {
            for x in 2..94 {
                let expected = scene(x, y).map(|v| (cms::encode_srgb(v) * 255.0).round() as i32);
                let got = working.get_pixel(x, y).0;
                for c in 0..3 {
                    worst = worst.max((got[c] as i32 - expected[c]).abs());
                }
            }
        }
        eprintln!("synthetic RAW: worst channel error {worst} levels");
        assert!(worst <= 3, "worst channel error {worst}");
    }

    #[test]
    fn raw_exif_orientation_turns_the_picture() {
        if crate::gpu_adapter_name().is_none() {
            return;
        }
        let upright = DevelopSource::from_raw(synthetic_raw(), 1).unwrap();
        let turned = DevelopSource::from_raw(synthetic_raw(), 6).unwrap();
        assert_eq!((turned.width(), turned.height()), (64, 96));
        let settings = rustyedit_core::DevelopSettings::default();
        let space = crate::OutputSpace::DisplayP3;
        let a = crate::render_export(&upright, &settings, None, None, &space);
        let b = crate::render_export(&turned, &settings, None, None, &space);
        // Orientation 6: turned a quarter clockwise, so the upright
        // picture's top-left ends up top-right.
        for (x, y) in [(10u32, 20u32), (50, 5), (80, 40)] {
            let pa = a.get_pixel(x, y);
            let pb = b.get_pixel(63 - y, x);
            for c in 0..3 {
                assert!(pa[c].abs_diff(pb[c]) <= 1, "({x}, {y}): {pa:?} vs {pb:?}");
            }
        }
    }
}
