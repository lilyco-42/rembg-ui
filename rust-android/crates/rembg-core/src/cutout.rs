use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use crate::types::{CutoutMode, CutoutOpts, RembgError, RgbaImage};

/// 对 RGBA 图像执行纯 Rust `no_std` 背景抠图（原地修改 Alpha 通道）。
pub fn apply_cutout(img: &mut RgbaImage, opts: &CutoutOpts) -> Result<(), RembgError> {
    let key_rgb = opts.validate()?;
    match opts.mode {
        CutoutMode::AutoBorder => auto_border_cutout(img, opts.tolerance, opts.feather),
        CutoutMode::ChromaKey => chroma_key_cutout(img, key_rgb, opts.tolerance, opts.feather),
        CutoutMode::LumaKey => luma_key_cutout(img, opts.tolerance, opts.feather),
    }
    Ok(())
}

/// 采样图像四条边缘的平均 RGB，作为自适应背景参考色。
fn sample_border_rgb(img: &RgbaImage) -> [u8; 3] {
    let w = img.width as usize;
    let h = img.height as usize;
    let mut sum = [0u64; 3];
    let mut count = 0u64;

    let mut add = |x: usize, y: usize| {
        let i = (y * w + x) * 4;
        if let Some(px) = img.pixels.get(i..i + 4) {
            sum[0] += u64::from(px[0]);
            sum[1] += u64::from(px[1]);
            sum[2] += u64::from(px[2]);
            count += 1;
        }
    };

    for x in 0..w {
        add(x, 0);
        if h > 1 {
            add(x, h - 1);
        }
    }
    for y in 1..h.saturating_sub(1) {
        add(0, y);
        if w > 1 {
            add(w - 1, y);
        }
    }
    if count == 0 {
        return [255, 255, 255];
    }
    [
        (sum[0] / count) as u8,
        (sum[1] / count) as u8,
        (sum[2] / count) as u8,
    ]
}

/// 加权感知 RGB 距离平方（近似人眼敏感度 2:4:3，避免浮点开方）。
#[inline]
fn color_dist_sq(a: [u8; 3], b: [u8; 3]) -> u32 {
    let dr = i32::from(a[0]) - i32::from(b[0]);
    let dg = i32::from(a[1]) - i32::from(b[1]);
    let db = i32::from(a[2]) - i32::from(b[2]);
    (2 * dr * dr + 4 * dg * dg + 3 * db * db) as u32
}

#[inline]
fn threshold_sq(tol: u8) -> u32 {
    let t = u32::from(tol);
    9 * t * t
}

fn auto_border_cutout(img: &mut RgbaImage, tol: u8, feather: u8) {
    let w = img.width as usize;
    let h = img.height as usize;
    let bg = sample_border_rgb(img);
    let max_d2 = threshold_sq(tol);

    let mut visited = vec![false; w * h];
    let mut is_bg = vec![false; w * h];
    let mut queue = VecDeque::new();

    let enqueue_border =
        |x: usize, y: usize, visited: &mut [bool], queue: &mut VecDeque<(usize, usize)>| {
            let idx = y * w + x;
            if let Some(v) = visited.get_mut(idx) {
                if !*v {
                    *v = true;
                    queue.push_back((x, y));
                }
            }
        };

    for x in 0..w {
        enqueue_border(x, 0, &mut visited, &mut queue);
        if h > 1 {
            enqueue_border(x, h - 1, &mut visited, &mut queue);
        }
    }
    for y in 1..h.saturating_sub(1) {
        enqueue_border(0, y, &mut visited, &mut queue);
        if w > 1 {
            enqueue_border(w - 1, y, &mut visited, &mut queue);
        }
    }

    while let Some((x, y)) = queue.pop_front() {
        let idx = y * w + x;
        let off = idx * 4;
        let Some(px) = img.pixels.get(off..off + 4) else {
            continue;
        };
        if color_dist_sq([px[0], px[1], px[2]], bg) > max_d2 {
            continue;
        }
        if let Some(flag) = is_bg.get_mut(idx) {
            *flag = true;
        }
        let neighbors = [
            (x.wrapping_sub(1), y, x > 0),
            (x + 1, y, x + 1 < w),
            (x, y.wrapping_sub(1), y > 0),
            (x, y + 1, y + 1 < h),
        ];
        for (nx, ny, ok) in neighbors {
            if !ok {
                continue;
            }
            let nidx = ny * w + nx;
            if let Some(v) = visited.get_mut(nidx) {
                if !*v {
                    *v = true;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    for (idx, &bg_flag) in is_bg.iter().enumerate() {
        if bg_flag {
            if let Some(a) = img.pixels.get_mut(idx * 4 + 3) {
                *a = 0;
            }
        }
    }

    if feather > 0 {
        feather_alpha_edges(img, feather);
    }
}

fn chroma_key_cutout(img: &mut RgbaImage, key_rgb: [u8; 3], tol: u8, feather: u8) {
    let low_d2 = threshold_sq(tol);
    let soft_tol = tol.saturating_add(feather.saturating_mul(4));
    let high_d2 = threshold_sq(soft_tol).max(low_d2 + 1);
    let span = high_d2 - low_d2;

    for px in img.pixels.as_chunks_mut::<4>().0 {
        let d2 = color_dist_sq([px[0], px[1], px[2]], key_rgb);
        if d2 <= low_d2 {
            px[3] = 0;
        } else if d2 < high_d2 {
            let ratio = ((u64::from(d2 - low_d2) * 255) / u64::from(span)) as u8;
            px[3] = ((u16::from(px[3]) * u16::from(ratio)) / 255) as u8;
        }
    }
}

fn luma_key_cutout(img: &mut RgbaImage, tol: u8, feather: u8) {
    let cut = 255u16.saturating_sub(u16::from(tol));
    let soft = cut.saturating_sub(u16::from(feather).saturating_mul(3));
    let span = cut.saturating_sub(soft).max(1);

    for px in img.pixels.as_chunks_mut::<4>().0 {
        let luma =
            (299 * u32::from(px[0]) + 587 * u32::from(px[1]) + 114 * u32::from(px[2])) / 1000;
        let luma16 = luma as u16;
        if luma16 >= cut {
            px[3] = 0;
        } else if luma16 > soft {
            let keep = ((cut - luma16) * 255 / span) as u8;
            px[3] = ((u16::from(px[3]) * u16::from(keep)) / 255) as u8;
        }
    }
}

/// 轻量 3×3 迭代边缘羽化：仅平滑透明/不透明交界处，保留主体内部锐度。
fn feather_alpha_edges(img: &mut RgbaImage, passes: u8) {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 3 || h < 3 {
        return;
    }
    let steps = passes.min(6);
    let mut next_alpha: Vec<u8> = vec![0; w * h];

    for _ in 0..steps {
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let cur = img.pixels.get(idx * 4 + 3).copied().unwrap_or(0);
                if cur == 0 || x == 0 || y == 0 || x + 1 == w || y + 1 == h {
                    if let Some(dst) = next_alpha.get_mut(idx) {
                        *dst = cur;
                    }
                    continue;
                }
                let mut has_transparent_nb = false;
                let mut sum = 0u16;
                for dy in [y - 1, y, y + 1] {
                    for dx in [x - 1, x, x + 1] {
                        let a = img.pixels.get((dy * w + dx) * 4 + 3).copied().unwrap_or(0);
                        if a < 128 {
                            has_transparent_nb = true;
                        }
                        sum += u16::from(a);
                    }
                }
                let out = if has_transparent_nb {
                    (sum / 9) as u8
                } else {
                    cur
                };
                if let Some(dst) = next_alpha.get_mut(idx) {
                    *dst = out;
                }
            }
        }
        for (idx, &a) in next_alpha.iter().enumerate() {
            if let Some(dst) = img.pixels.get_mut(idx * 4 + 3) {
                *dst = a;
            }
        }
    }
}
