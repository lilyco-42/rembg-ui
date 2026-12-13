use std::io::Cursor;
use std::time::Instant;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::imageops::FilterType;
use image::{ColorType, ImageEncoder, RgbaImage as DynRgba};
use rembg_core::{
    default_presets, process_rgba, process_with_mask, CutoutOpts, CutoutStats, GrayMask,
    PresetInfo, ProductOpts, RgbaImage,
};
use serde::{Deserialize, Serialize};

use crate::onnx::ModelHub;

const MAX_DECODED_BYTES: usize = 12 * 1024 * 1024;
const MOBILE_MAX_SIDE: u32 = 1600;

/// 抠图请求 DTO（Rule of 4: 4 fields，零信任禁止未知字段）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveBgReq {
    pub image_base64: String,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub cutout: CutoutOpts,
    #[serde(default)]
    pub product: ProductOpts,
}

/// 抠图响应 DTO（Rule of 4: 4 fields）。
#[derive(Debug, Serialize)]
pub struct RemoveBgResp {
    pub image_base64: String,
    pub stats: CutoutStats,
    pub elapsed_ms: u64,
    pub engine: String,
}

#[derive(Debug, Serialize)]
pub struct ModeItem {
    pub id: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
}

#[derive(Debug, Serialize)]
pub struct ModeCatalog {
    pub modes: Vec<ModeItem>,
    pub presets: Vec<PresetInfo>,
}

#[derive(Debug, Serialize)]
pub struct SampleResp {
    pub image_base64: String,
    pub width: u32,
    pub height: u32,
}

pub fn catalog() -> ModeCatalog {
    ModeCatalog {
        modes: vec![
            ModeItem {
                id: "auto_border",
                label: "智能边缘去背",
                desc: "自动识别四边背景色并漫水抠除，适合电商商品/证件照",
            },
            ModeItem {
                id: "chroma_key",
                label: "色键抠图",
                desc: "按指定纯色背景精确抠除，适合绿幕/蓝幕/纯色棚拍",
            },
            ModeItem {
                id: "luma_key",
                label: "亮底去白",
                desc: "按亮度移除白色纸底，适合手写签名/印章/线稿",
            },
        ],
        presets: default_presets(),
    }
}

pub fn handle_remove_bg(req: RemoveBgReq, hub: &ModelHub) -> Result<RemoveBgResp, String> {
    let started = Instant::now();
    let b64 = req
        .image_base64
        .split_once(',')
        .map(|(_, data)| data)
        .unwrap_or(req.image_base64.as_str())
        .trim();
    if b64.is_empty() {
        return Err("请先选择或加载一张图片".into());
    }
    let raw = STANDARD
        .decode(b64)
        .map_err(|e| format!("Base64 解码失败: {e}"))?;
    if raw.len() > MAX_DECODED_BYTES {
        return Err("图片解码后超过 12 MiB 上限".into());
    }

    let mut dyn_img = image::load_from_memory(&raw).map_err(|e| format!("图片解析失败: {e}"))?;
    if dyn_img.width() > MOBILE_MAX_SIDE || dyn_img.height() > MOBILE_MAX_SIDE {
        dyn_img = dyn_img.resize(MOBILE_MAX_SIDE, MOBILE_MAX_SIDE, FilterType::Triangle);
    }
    let rgba = dyn_img.to_rgba8();

    let model_id = req
        .model_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "builtin");

    let (out, stats, engine) = if let Some(mid) = model_id {
        let (mw, mh, mask_bytes) = hub.infer_mask(mid, &rgba)?;
        let mask = GrayMask::new(mw, mh, &mask_bytes).map_err(|e| e.to_string())?;
        let core_img = RgbaImage::new(rgba.width(), rgba.height(), rgba.into_raw())
            .map_err(|e| e.to_string())?;
        let (o, st) =
            process_with_mask(core_img, &mask, &req.product).map_err(|e| e.to_string())?;
        (o, st, format!("ort/{mid}"))
    } else {
        let core_img = RgbaImage::new(rgba.width(), rgba.height(), rgba.into_raw())
            .map_err(|e| e.to_string())?;
        let (o, st) =
            process_rgba(core_img, &req.cutout, &req.product).map_err(|e| e.to_string())?;
        (o, st, "rembg-core/no_std".to_string())
    };
    let png_bytes = encode_png(out.width, out.height, &out.pixels)?;

    Ok(RemoveBgResp {
        image_base64: format!("data:image/png;base64,{}", STANDARD.encode(png_bytes)),
        stats,
        elapsed_ms: started.elapsed().as_millis() as u64,
        engine,
    })
}

/// 生成内置电商商品示例图（白色棚拍背景 + 渐变珊瑚橙礼盒主体），便于无相册环境一键体验。
pub fn generate_sample_png() -> Result<SampleResp, String> {
    let (w, h) = (320u32, 240u32);
    let mut img = DynRgba::from_pixel(w, h, image::Rgba([246, 248, 252, 255]));
    for y in 0..h {
        for x in 0..w {
            let dx = x as i32 - 160;
            let dy = y as i32 - 126;
            let in_body = dx.abs() <= 68 && (-56..=64).contains(&dy);
            let in_cap = dx.abs() <= 34 && (-82..=-56).contains(&dy);
            let in_ring = dx * dx + (dy - 6) * (dy - 6) <= 28 * 28;
            if in_body || in_cap {
                let r = (232i32 - (dx / 4)).clamp(150, 248) as u8;
                let g = (76i32 + (dy / 4)).clamp(48, 128) as u8;
                let b = (92i32 - (dy / 5)).clamp(60, 140) as u8;
                let color = if in_ring {
                    [255, 224, 130, 255]
                } else if in_cap {
                    [44, 52, 74, 255]
                } else {
                    [r, g, b, 255]
                };
                img.put_pixel(x, y, image::Rgba(color));
            }
        }
    }
    let png = encode_png(w, h, img.as_raw())?;
    Ok(SampleResp {
        image_base64: format!("data:image/png;base64,{}", STANDARD.encode(png)),
        width: w,
        height: h,
    })
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, String> {
    let cap = (width as usize)
        .saturating_mul(height as usize)
        .min(4 * 1024 * 1024);
    let mut buf = Cursor::new(Vec::with_capacity(cap));
    PngEncoder::new_with_quality(&mut buf, CompressionType::Fast, PngFilter::Sub)
        .write_image(rgba, width, height, ColorType::Rgba8.into())
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(buf.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_roundtrip_remove_bg_succeeds() {
        let sample = generate_sample_png().expect("sample");
        let hub = ModelHub::new(std::env::temp_dir().join("rembg-test-codec"));
        let req = RemoveBgReq {
            image_base64: sample.image_base64,
            model_id: None,
            cutout: CutoutOpts::default(),
            product: ProductOpts {
                square: true,
                margin_pct: 12,
                rotate_deg: 0,
                bg_hex: "transparent".into(),
            },
        };
        let resp = handle_remove_bg(req, &hub).expect("remove bg");
        assert!(resp.image_base64.starts_with("data:image/png;base64,"));
        assert_eq!(resp.stats.width, resp.stats.height);
        assert!(resp.stats.fg_pixels > 1000);
    }
}
