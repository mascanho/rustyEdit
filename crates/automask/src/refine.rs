//! Fitting a model's coarse answer to the photo's own edges.
//!
//! The models see the photo at 320 × 320, so their masks are blurry when
//! scaled up. A guided filter (He, Sun and Tang, 2010) re-draws the mask
//! as a local linear function of the photo's brightness, so its edges snap
//! to the edges in the picture: hair, branches, rooftops against the sky.

use image::{imageops, GrayImage, ImageBuffer, Luma, RgbImage};

/// `coarse` (the model's answer, any size) scaled to `guide`'s size and
/// fitted to its edges.
pub(crate) fn refine(coarse: &ImageBuffer<Luma<f32>, Vec<f32>>, guide: &RgbImage) -> GrayImage {
    let (w, h) = guide.dimensions();
    let p = imageops::resize(coarse, w, h, imageops::FilterType::Triangle);
    let i: Vec<f32> = guide
        .pixels()
        .map(|px| (0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32) / 255.0)
        .collect();
    // About 1% of the long edge: wide enough to cross the model's blur,
    // narrow enough to keep thin shapes.
    let radius = (w.max(h) / 128).max(2) as usize;
    let q = guided_filter(&i, p.as_raw(), w as usize, h as usize, radius, 2e-3);
    GrayImage::from_raw(w, h, q.iter().map(|v| (settle(*v) * 255.0).round() as u8).collect())
    .expect("one value per pixel")
}

/// Fitting to the photo's texture leaves a faint haze of low values around
/// a subject (and specks inside it); those would apply a weak edit where
/// nothing was meant to be. So the ends are settled: nearly none becomes
/// none and nearly all becomes all, with a smooth step between.
fn settle(v: f32) -> f32 {
    const LOW: f32 = 0.12;
    const HIGH: f32 = 0.88;
    let t = ((v - LOW) / (HIGH - LOW)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The guided filter of `p` by `i` (both `w` × `h`, row by row).
fn guided_filter(i: &[f32], p: &[f32], w: usize, h: usize, r: usize, eps: f32) -> Vec<f32> {
    let mean = |v: &[f32]| box_mean(v, w, h, r);
    let ip: Vec<f32> = i.iter().zip(p).map(|(a, b)| a * b).collect();
    let ii: Vec<f32> = i.iter().map(|a| a * a).collect();
    let (mean_i, mean_p, mean_ip, mean_ii) = (mean(i), mean(p), mean(&ip), mean(&ii));
    let mut a = vec![0.0; w * h];
    let mut b = vec![0.0; w * h];
    for k in 0..w * h {
        let cov = mean_ip[k] - mean_i[k] * mean_p[k];
        let var = mean_ii[k] - mean_i[k] * mean_i[k];
        a[k] = cov / (var + eps);
        b[k] = mean_p[k] - a[k] * mean_i[k];
    }
    let (mean_a, mean_b) = (mean(&a), mean(&b));
    (0..w * h).map(|k| mean_a[k] * i[k] + mean_b[k]).collect()
}

/// The mean of `v` over a (2r+1)² square around each pixel (smaller at
/// the borders), from a summed-area table.
fn box_mean(v: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let stride = w + 1;
    let mut sum = vec![0f64; stride * (h + 1)];
    for y in 0..h {
        let mut row = 0f64;
        for x in 0..w {
            row += v[y * w + x] as f64;
            sum[(y + 1) * stride + x + 1] = sum[y * stride + x + 1] + row;
        }
    }
    let mut out = vec![0.0; w * h];
    for y in 0..h {
        let (y0, y1) = (y.saturating_sub(r), (y + r + 1).min(h));
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(r), (x + r + 1).min(w));
            let total = sum[y1 * stride + x1] - sum[y0 * stride + x1] - sum[y1 * stride + x0]
                + sum[y0 * stride + x0];
            out[y * w + x] = (total / ((y1 - y0) * (x1 - x0)) as f64) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faint_values_settle_to_none_and_strong_ones_to_all() {
        assert_eq!(settle(0.05), 0.0);
        assert_eq!(settle(0.95), 1.0);
        assert!((settle(0.5) - 0.5).abs() < 1e-6);
        assert!(settle(0.3) < 0.3 && settle(0.7) > 0.7);
    }

    #[test]
    fn box_mean_averages_its_square() {
        let v = [1.0, 2.0, 3.0, 4.0];
        assert_eq!(box_mean(&v, 2, 2, 1), vec![2.5; 4]);
        assert_eq!(box_mean(&v, 2, 2, 0), v.to_vec());
    }

    #[test]
    fn a_blurry_mask_snaps_to_the_photo_edge() {
        // A photo dark on the left and bright from x = 512, and a mask
        // that fades across 16 pixels there, as a model's 320-pixel
        // answer does once scaled up to 1024.
        let guide = RgbImage::from_fn(1024, 64, |x, _| image::Rgb([if x < 512 { 20 } else { 230 }; 3]));
        let coarse = ImageBuffer::from_fn(1024, 64, |x, _| {
            Luma([((x as f32 - 504.0) / 16.0).clamp(0.0, 1.0)])
        });
        let refined = refine(&coarse, &guide);
        let at = |x| refined.get_pixel(x, 32)[0];
        // Most of the change now happens in one step at the photo's edge
        // (the fade was 16 even steps of 16); each side keeps only a
        // little of the old fade.
        assert!(at(512) as i32 - at(511) as i32 > 100, "{} {}", at(511), at(512));
        assert!(at(507) < 60, "{}", at(507));
        assert!(at(516) > 195, "{}", at(516));
    }
}
