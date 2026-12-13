use alloc::vec;

use crate::cutout::apply_cutout;
use crate::types::{CutoutOpts, CutoutStats, GrayMask, ProductOpts, RembgError, RgbaImage};

/// 端到端纯 Rust `no_std` 抠图 + 旋转 + 电商 1:1 构图 + 背景合成管线。
pub fn process_rgba(
    mut img: RgbaImage,
    cutout: &CutoutOpts,
    product: &ProductOpts,
) -> Result<(RgbaImage, CutoutStats), RembgError> {
    let bg_rgb = product.validate()?;
    apply_cutout(&mut img, cutout)?;
    finalize_rgba(img, product, bg_rgb)
}

/// 将外部 AI/ONNX 模型输出的单通道掩码双线性采样回填到 RGBA 图像，再执行旋转/电商构图/背景合成。
pub fn process_with_mask(
    mut img: RgbaImage,
    mask: &GrayMask<'_>,
    product: &ProductOpts,
) -> Result<(RgbaImage, CutoutStats), RembgError> {
    let bg_rgb = product.validate()?;
    apply_bilinear_mask(&mut img, mask);
    finalize_rgba(img, product, bg_rgb)
}

fn finalize_rgba(
    mut img: RgbaImage,
    product: &ProductOpts,
    bg_rgb: Option<[u8; 3]>,
) -> Result<(RgbaImage, CutoutStats), RembgError> {
    if product.rotate_deg != 0 {
        img = rotate_rgba(&img, product.rotate_deg)?;
    }

    let stats = compute_stats(&img);
    if stats.fg_pixels == 0 {
        return Err(RembgError::EmptyForeground);
    }

    if product.square {
        img = compose_square(&img, product.margin_pct)?;
    }
    if let Some(rgb) = bg_rgb {
        composite_solid_bg(&mut img, rgb);
    }

    let final_stats = CutoutStats {
        width: img.width,
        height: img.height,
        fg_pixels: stats.fg_pixels,
        fg_ratio_pct: stats.fg_ratio_pct,
    };
    Ok((img, final_stats))
}

fn apply_bilinear_mask(img: &mut RgbaImage, mask: &GrayMask<'_>) {
    let dst_w = img.width as usize;
    let dst_h = img.height as usize;
    let src_w = mask.width as usize;
    let src_h = mask.height as usize;
    if dst_w == 0 || dst_h == 0 || src_w == 0 || src_h == 0 {
        return;
    }

    for y in 0..dst_h {
        let fy_num = y * src_h.saturating_sub(1);
        let sy0 = fy_num / dst_h.saturating_sub(1).max(1);
        let sy1 = (sy0 + 1).min(src_h - 1);
        let ty = ((fy_num % dst_h.saturating_sub(1).max(1)) * 256) / dst_h.saturating_sub(1).max(1);

        for x in 0..dst_w {
            let fx_num = x * src_w.saturating_sub(1);
            let sx0 = fx_num / dst_w.saturating_sub(1).max(1);
            let sx1 = (sx0 + 1).min(src_w - 1);
            let tx =
                ((fx_num % dst_w.saturating_sub(1).max(1)) * 256) / dst_w.saturating_sub(1).max(1);

            let m00 = usize::from(mask.data.get(sy0 * src_w + sx0).copied().unwrap_or(0));
            let m10 = usize::from(mask.data.get(sy0 * src_w + sx1).copied().unwrap_or(0));
            let m01 = usize::from(mask.data.get(sy1 * src_w + sx0).copied().unwrap_or(0));
            let m11 = usize::from(mask.data.get(sy1 * src_w + sx1).copied().unwrap_or(0));

            let top = m00 * (256 - tx) + m10 * tx;
            let bot = m01 * (256 - tx) + m11 * tx;
            let alpha = ((top * (256 - ty) + bot * ty) >> 16).min(255) as u8;

            if let Some(a) = img.pixels.get_mut((y * dst_w + x) * 4 + 3) {
                *a = ((u16::from(*a) * u16::from(alpha)) / 255) as u8;
            }
        }
    }
}

fn compute_stats(img: &RgbaImage) -> CutoutStats {
    let total = (img.width as u64).saturating_mul(img.height as u64).max(1);
    let mut fg = 0u32;
    for px in img.pixels.as_chunks::<4>().0 {
        if px[3] > 16 {
            fg = fg.saturating_add(1);
        }
    }
    let ratio = ((u64::from(fg) * 100) / total).min(100) as u8;
    CutoutStats {
        width: img.width,
        height: img.height,
        fg_pixels: fg,
        fg_ratio_pct: ratio,
    }
}

fn rotate_rgba(img: &RgbaImage, deg: u16) -> Result<RgbaImage, RembgError> {
    let w = img.width as usize;
    let h = img.height as usize;
    let (nw, nh) = match deg {
        90 | 270 => (h, w),
        180 => (w, h),
        _ => return Ok(img.clone()),
    };
    let mut out = vec![0u8; nw * nh * 4];
    for y in 0..h {
        for x in 0..w {
            let (nx, ny) = match deg {
                90 => (h - 1 - y, x),
                180 => (w - 1 - x, h - 1 - y),
                270 => (y, w - 1 - x),
                _ => (x, y),
            };
            let src = (y * w + x) * 4;
            let dst = (ny * nw + nx) * 4;
            if let (Some(s), Some(d)) = (img.pixels.get(src..src + 4), out.get_mut(dst..dst + 4)) {
                d.copy_from_slice(s);
            }
        }
    }
    RgbaImage::new(nw as u32, nh as u32, out)
}

fn find_alpha_bbox(img: &RgbaImage) -> Option<(usize, usize, usize, usize)> {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0usize;
    let mut max_y = 0usize;
    let mut found = false;

    for y in 0..h {
        for x in 0..w {
            let a = img.pixels.get((y * w + x) * 4 + 3).copied().unwrap_or(0);
            if a > 16 {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    found.then_some((min_x, min_y, max_x - min_x + 1, max_y - min_y + 1))
}

fn compose_square(img: &RgbaImage, margin_pct: u8) -> Result<RgbaImage, RembgError> {
    let Some((bx, by, bw, bh)) = find_alpha_bbox(img) else {
        return Err(RembgError::EmptyForeground);
    };
    let side = (img.width.max(img.height) as usize).clamp(64, 1600);
    let pad = (side * usize::from(margin_pct)) / 100;
    let avail = side.saturating_sub(pad.saturating_mul(2)).max(1);

    let (tw, th) = if bw >= bh {
        let th = ((bh * avail) / bw.max(1)).max(1);
        (avail, th)
    } else {
        let tw = ((bw * avail) / bh.max(1)).max(1);
        (tw, avail)
    };
    let ox = (side - tw) / 2;
    let oy = (side - th) / 2;

    let mut canvas = RgbaImage::filled(side as u32, side as u32, [0, 0, 0, 0])?;
    let sw = img.width as usize;

    for dy in 0..th {
        let sy = by + (dy * bh) / th.max(1);
        for dx in 0..tw {
            let sx = bx + (dx * bw) / tw.max(1);
            let src = (sy * sw + sx) * 4;
            let dst = ((oy + dy) * side + (ox + dx)) * 4;
            if let (Some(s), Some(d)) = (
                img.pixels.get(src..src + 4),
                canvas.pixels.get_mut(dst..dst + 4),
            ) {
                d.copy_from_slice(s);
            }
        }
    }
    Ok(canvas)
}

fn composite_solid_bg(img: &mut RgbaImage, bg: [u8; 3]) {
    for px in img.pixels.as_chunks_mut::<4>().0 {
        let a = u16::from(px[3]);
        let inv = 255 - a;
        px[0] = ((u16::from(px[0]) * a + u16::from(bg[0]) * inv) / 255) as u8;
        px[1] = ((u16::from(px[1]) * a + u16::from(bg[1]) * inv) / 255) as u8;
        px[2] = ((u16::from(px[2]) * a + u16::from(bg[2]) * inv) / 255) as u8;
        px[3] = 255;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CutoutMode;

    fn synthetic_product_image() -> RgbaImage {
        let mut img = RgbaImage::filled(32, 24, [248, 249, 250, 255]).expect("bg");
        for y in 6..18 {
            for x in 10..22 {
                let off = (y * 32 + x) * 4;
                img.pixels[off..off + 4].copy_from_slice(&[210, 48, 60, 255]);
            }
        }
        img
    }

    #[test]
    fn auto_border_removes_background_and_preserves_subject() {
        let img = synthetic_product_image();
        let (out, stats) = process_rgba(img, &CutoutOpts::default(), &ProductOpts::default())
            .expect("auto border cutout");
        assert_eq!(out.pixels[3], 0);
        let center = (12 * 32 + 16) * 4;
        assert!(out.pixels[center + 3] > 200);
        assert!(stats.fg_pixels >= 100);
        assert!(stats.fg_ratio_pct > 10 && stats.fg_ratio_pct < 40);
    }

    #[test]
    fn square_ecommerce_mode_and_solid_bg_work() {
        let img = synthetic_product_image();
        let product = ProductOpts {
            square: true,
            margin_pct: 15,
            rotate_deg: 90,
            bg_hex: "#438edb".into(),
        };
        let (out, _) = process_rgba(img, &CutoutOpts::default(), &product).expect("square bg");
        assert_eq!(out.width, out.height);
        assert_eq!(out.pixels[0], 0x43);
        assert_eq!(out.pixels[1], 0x8e);
        assert_eq!(out.pixels[2], 0xdb);
        assert_eq!(out.pixels[3], 255);
    }

    #[test]
    fn chroma_key_and_luma_key_work() {
        let mut green = RgbaImage::filled(16, 16, [20, 220, 40, 255]).expect("green");
        for y in 4..12 {
            for x in 4..12 {
                let off = (y * 16 + x) * 4;
                green.pixels[off..off + 4].copy_from_slice(&[30, 30, 200, 255]);
            }
        }
        let chroma = CutoutOpts {
            mode: CutoutMode::ChromaKey,
            tolerance: 45,
            feather: 2,
            key_hex: "#14dc28".into(),
        };
        let (out, stats) = process_rgba(green, &chroma, &ProductOpts::default()).expect("chroma");
        assert_eq!(out.pixels[3], 0);
        assert!(stats.fg_pixels >= 64);

        let luma = CutoutOpts {
            mode: CutoutMode::LumaKey,
            tolerance: 30,
            feather: 2,
            key_hex: "#ffffff".into(),
        };
        let (out2, _) =
            process_rgba(synthetic_product_image(), &luma, &ProductOpts::default()).expect("luma");
        assert_eq!(out2.pixels[3], 0);
    }

    #[test]
    fn rejects_invalid_params() {
        let img = synthetic_product_image();
        let bad = ProductOpts {
            margin_pct: 50,
            ..ProductOpts::default()
        };
        assert!(process_rgba(img, &CutoutOpts::default(), &bad).is_err());
    }

    #[test]
    fn process_with_mask_upsamples_and_composes() {
        let img = synthetic_product_image();
        let mut mask_data = vec![0u8; 8 * 6];
        for y in 1..5 {
            for x in 2..6 {
                mask_data[y * 8 + x] = 255;
            }
        }
        let mask = GrayMask::new(8, 6, &mask_data).expect("mask");
        let (out, stats) =
            process_with_mask(img, &mask, &ProductOpts::default()).expect("mask compose");
        assert_eq!(out.pixels[3], 0);
        let center = (12 * 32 + 16) * 4;
        assert_eq!(out.pixels[center + 3], 255);
        assert!(stats.fg_pixels > 100);
    }
}
