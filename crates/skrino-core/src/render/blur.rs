//! Fast gaussian-approximation blur for privacy regions.
//!
//! Uses three successive box blurs, which converges to a true gaussian
//! (central limit theorem). Operates in-place on a clamped sub-region of the
//! (straight-alpha) base image. Screenshots are opaque, so we blur all four
//! channels uniformly and let alpha ride along harmlessly.

use crate::annotation::Rect as ARect;
use image::RgbaImage;

/// Blur `rect` of `img` with the given `sigma` (in pixels).
///
/// The region is clamped to image bounds; empty/degenerate regions are skipped.
pub fn apply_blur(img: &mut RgbaImage, rect: &ARect, sigma: f32) {
    if !sigma.is_finite() || sigma <= 0.0 {
        return;
    }
    let (iw, ih) = (img.width() as i64, img.height() as i64);
    if iw == 0 || ih == 0 {
        return;
    }

    // Clamp rect to image bounds, rounding outward so the whole visible region
    // is covered.
    let x0 = (rect.min.x.floor() as i64).clamp(0, iw);
    let y0 = (rect.min.y.floor() as i64).clamp(0, ih);
    let x1 = (rect.max.x.ceil() as i64).clamp(0, iw);
    let y1 = (rect.max.y.ceil() as i64).clamp(0, ih);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let w = (x1 - x0) as usize;
    let h = (y1 - y0) as usize;
    let stride = iw as usize * 4;
    let offset = y0 as usize * stride + x0 as usize * 4;
    let pixels = &mut img.as_mut()[offset..];
    let ideal = (4.0 * sigma * sigma + 1.0).sqrt();
    // Bound the sliding sum, even for malformed inputs outside the UI range.
    let r = (((ideal - 1.0) / 2.0).round() as usize).clamp(1, 8_000_000);
    let window = (2 * r + 1) as u32;

    // Each pass writes rounded bytes. Keep only the horizontal pass in
    // scratch space and write vertical results straight back to the image.
    let mut tmp = vec![0u8; w * h * 4];
    let mut columns = vec![0u32; w * 4];
    for _ in 0..3 {
        for (src, dst) in pixels.chunks(stride).zip(tmp.chunks_exact_mut(w * 4)) {
            horizontal(&src[..w * 4], dst, r, window);
        }
        vertical(&tmp, pixels, stride, &mut columns, r, window);
    }
}

fn horizontal(src: &[u8], dst: &mut [u8], r: usize, window: u32) {
    let (src, _) = src.as_chunks::<4>();
    let last = src.len() - 1;
    let mut sum = [0u32; 4];
    for (c, s) in sum.iter_mut().enumerate() {
        *s =
            src[0][c] as u32 * (r + 1) as u32 + src[last][c] as u32 * r.saturating_sub(last) as u32;
    }
    for px in &src[1..=r.min(last)] {
        for c in 0..4 {
            sum[c] += px[c] as u32;
        }
    }
    for (x, pixel) in dst.chunks_exact_mut(4).enumerate() {
        let add = src[(x + r + 1).min(last)];
        let sub = src[x.saturating_sub(r)];
        for c in 0..4 {
            pixel[c] = ((sum[c] + window / 2) / window) as u8;
            sum[c] += add[c] as u32;
            sum[c] -= sub[c] as u32;
        }
    }
}

/// Process complete rows together instead of traversing the image down
/// one column at a time. Only one row of running sums stays hot.
fn vertical(src: &[u8], dst: &mut [u8], stride: usize, sums: &mut [u32], r: usize, window: u32) {
    let width = sums.len();
    let last = src.len() / width - 1;
    let row = |y: usize| &src[y * width..(y + 1) * width];
    for (i, s) in sums.iter_mut().enumerate() {
        *s =
            row(0)[i] as u32 * (r + 1) as u32 + row(last)[i] as u32 * r.saturating_sub(last) as u32;
    }
    for y in 1..=r.min(last) {
        for (s, &v) in sums.iter_mut().zip(row(y)) {
            *s += v as u32;
        }
    }
    for (y, out) in dst.chunks_mut(stride).take(last + 1).enumerate() {
        let add = row((y + r + 1).min(last));
        let sub = row(y.saturating_sub(r));
        for i in 0..width {
            out[i] = ((sums[i] + window / 2) / window) as u8;
            sums[i] += add[i] as u32;
            sums[i] -= sub[i] as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Point;
    use image::Rgba;

    #[test]
    fn matches_naive_clamped_blur_including_alpha_and_narrow_regions() {
        for (w, h) in [(1, 1), (1, 9), (8, 1), (9, 7), (15, 11)] {
            let mut img = RgbaImage::from_fn(18, 14, |x, y| {
                Rgba([x as u8 * 13, y as u8 * 17, (x * y) as u8, (x ^ y) as u8])
            });
            let mut expected = img.clone();
            let rect = ARect::from_points(
                Point::new(2.0, 1.0),
                Point::new((2 + w) as f32, (1 + h) as f32),
            );
            apply_blur(&mut img, &rect, 4.0);
            for _ in 0..3 {
                for (dx, dy) in [(1, 0), (0, 1)] {
                    let before = expected.clone();
                    for y in 1..1 + h {
                        for x in 2..2 + w {
                            for c in 0..4 {
                                let total: u32 = (-4..=4)
                                    .map(|i| {
                                        let sx = (x + i * dx).clamp(2, 1 + w);
                                        let sy = (y + i * dy).clamp(1, h);
                                        before.get_pixel(sx as u32, sy as u32)[c] as u32
                                    })
                                    .sum();
                                expected.get_pixel_mut(x as u32, y as u32)[c] =
                                    ((total + 4) / 9) as u8;
                            }
                        }
                    }
                }
            }
            assert_eq!(img, expected);
        }
    }
}
