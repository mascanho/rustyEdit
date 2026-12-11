//! Automatic masks: the subject or the sky of a photo, found by a model
//! (see the `rustyedit-automask` crate) rather than drawn.
//!
//! A model's answer is an image, which can't live in `DevelopSettings`
//! (it is `Copy`). So a mask layer only says *what* to select, and the
//! picture of it, a [`MaskRaster`], is kept per photo outside the
//! settings, found again by the photo's key when rendering.

use serde::{Deserialize, Serialize};

/// What a model picks out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AutoMask {
    /// The main subject (salient object): people, animals, objects.
    Subject,
    Sky,
}

impl AutoMask {
    pub const ALL: [AutoMask; 2] = [AutoMask::Subject, AutoMask::Sky];

    /// Used in file names.
    pub fn slug(&self) -> &'static str {
        match self {
            AutoMask::Subject => "subject",
            AutoMask::Sky => "sky",
        }
    }
}

/// A mask as found on the photo: one byte of coverage per pixel (255 =
/// fully selected), row by row, on the photo as decoded (upright for its
/// EXIF orientation, before the user's rotation), at reduced size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaskRaster {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl MaskRaster {
    /// `None` unless `data` holds exactly `width * height` bytes.
    pub fn new(width: u32, height: u32, data: Vec<u8>) -> Option<Self> {
        (width > 0 && height > 0 && data.len() == width as usize * height as usize)
            .then_some(Self { width, height, data })
    }

    /// Coverage (0..=1) at (`u`, `v`), fractions of the photo, blended
    /// between the nearest pixels.
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        let (w, h) = (self.width as usize, self.height as usize);
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x as usize, y as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (tx, ty) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.data[y * w + x] as f32;
        let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * tx;
        let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * tx;
        (top + (bottom - top) * ty) / 255.0
    }
}

/// The user's quarter turns and flips, packed into a byte for a layer
/// on display: the turns in the low two bits, then horizontal and
/// vertical flips.
pub(crate) fn pack_turn(quarters: u8, flip_h: bool, flip_v: bool) -> u8 {
    (quarters & 3) | (flip_h as u8) << 2 | (flip_v as u8) << 3
}

/// A point on the photo as shown (fractions) → the same point on the
/// photo as decoded, for a layer turned by `turn` ([`pack_turn`]).
/// The same as `retouch::to_source`.
pub(crate) fn unturn(turn: u8, x: f32, y: f32) -> (f32, f32) {
    let (u, v) = match turn & 3 {
        1 => (y, 1.0 - x),
        2 => (1.0 - x, 1.0 - y),
        3 => (1.0 - y, x),
        _ => (x, y),
    };
    (
        if turn & 4 != 0 { 1.0 - u } else { u },
        if turn & 8 != 0 { 1.0 - v } else { v },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{retouch::to_source, DevelopSettings};

    #[test]
    fn sampling_blends_between_pixels() {
        let mask = MaskRaster::new(2, 1, vec![0, 255]).unwrap();
        assert_eq!(mask.sample(0.0, 0.5), 0.0);
        assert_eq!(mask.sample(1.0, 0.5), 1.0);
        assert!((mask.sample(0.5, 0.5) - 0.5).abs() < 1e-6);
        assert!(MaskRaster::new(2, 2, vec![0; 3]).is_none());
    }

    #[test]
    fn unturning_matches_the_retouch_mapping() {
        for quarters in 0..4u8 {
            for (flip_h, flip_v) in [(false, false), (true, false), (false, true), (true, true)] {
                let settings = DevelopSettings {
                    rotation_degrees: quarters as f32 * 90.0,
                    flip_horizontal: flip_h,
                    flip_vertical: flip_v,
                    ..Default::default()
                };
                let turn = pack_turn(quarters, flip_h, flip_v);
                for p in [(0.1, 0.7), (0.9, 0.2)] {
                    let (a, b) = (unturn(turn, p.0, p.1), to_source(p, &settings));
                    assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
                }
            }
        }
    }
}
