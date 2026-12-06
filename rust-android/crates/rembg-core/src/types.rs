use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 最大支持单边像素，防止移动端 OOM。
pub const MAX_DIMENSION: u32 = 4096;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RembgError {
    #[error("图片尺寸无效或超过 {MAX_DIMENSION}px 上限")]
    InvalidDimensions,
    #[error("RGBA 像素缓冲长度与宽高不匹配")]
    BufferLengthMismatch,
    #[error("颜色值须为 transparent 或 #RRGGBB 格式")]
    InvalidHexColor,
    #[error("参数越界: {0}")]
    InvalidParam(&'static str),
    #[error("未检测到有效主体，请适当调低容差后重试")]
    EmptyForeground,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CutoutMode {
    /// 智能边缘漫水去背（自动采样四边背景色 + BFS 漫水 + 边缘羽化）
    #[default]
    AutoBorder,
    /// 指定色键抠图（绿幕 / 纯色底 / 证件底）
    ChromaKey,
    /// 亮底亮度抠图（白纸签名 / 印章 / 线稿）
    LumaKey,
}

/// 抠图核心参数（Rule of 4: 4 fields）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutoutOpts {
    #[serde(default)]
    pub mode: CutoutMode,
    /// 背景色容差 (0..=200)
    #[serde(default = "default_tolerance")]
    pub tolerance: u8,
    /// 边缘柔和羽化半径 (0..=16)
    #[serde(default = "default_feather")]
    pub feather: u8,
    /// 色键模式下的目标背景色（#RRGGBB，默认纯白）
    #[serde(default = "default_key_hex")]
    pub key_hex: String,
}

fn default_tolerance() -> u8 {
    42
}

fn default_feather() -> u8 {
    3
}

fn default_key_hex() -> String {
    "#ffffff".to_string()
}

impl Default for CutoutOpts {
    fn default() -> Self {
        Self {
            mode: CutoutMode::AutoBorder,
            tolerance: default_tolerance(),
            feather: default_feather(),
            key_hex: default_key_hex(),
        }
    }
}

impl CutoutOpts {
    pub fn validate(&self) -> Result<[u8; 3], RembgError> {
        if self.tolerance > 200 {
            return Err(RembgError::InvalidParam("tolerance 须在 0..=200"));
        }
        if self.feather > 16 {
            return Err(RembgError::InvalidParam("feather 须在 0..=16"));
        }
        parse_hex_rgb(&self.key_hex)
    }
}

/// 电商构图与背景替换参数（Rule of 4: 4 fields）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductOpts {
    /// 是否自动裁切主体并居中放入 1:1 电商方图画布
    #[serde(default)]
    pub square: bool,
    /// 1:1 电商方图留白比例 (0..=30%)
    #[serde(default = "default_margin")]
    pub margin_pct: u8,
    /// 顺时针旋转角度（0 / 90 / 180 / 270）
    #[serde(default)]
    pub rotate_deg: u16,
    /// 输出背景色（"transparent" 或 "#RRGGBB"）
    #[serde(default = "default_bg_hex")]
    pub bg_hex: String,
}

fn default_margin() -> u8 {
    10
}

fn default_bg_hex() -> String {
    "transparent".to_string()
}

impl Default for ProductOpts {
    fn default() -> Self {
        Self {
            square: false,
            margin_pct: default_margin(),
            rotate_deg: 0,
            bg_hex: default_bg_hex(),
        }
    }
}

impl ProductOpts {
    pub fn validate(&self) -> Result<Option<[u8; 3]>, RembgError> {
        if self.margin_pct > 30 {
            return Err(RembgError::InvalidParam("margin_pct 须在 0..=30"));
        }
        if !matches!(self.rotate_deg, 0 | 90 | 180 | 270) {
            return Err(RembgError::InvalidParam("rotate_deg 须为 0/90/180/270"));
        }
        let bg = self.bg_hex.trim();
        if bg.is_empty() || bg.eq_ignore_ascii_case("transparent") {
            return Ok(None);
        }
        parse_hex_rgb(bg).map(Some)
    }
}

/// 纯内存 RGBA 像素画布（3 fields）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, RembgError> {
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(RembgError::InvalidDimensions);
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or(RembgError::InvalidDimensions)?;
        if pixels.len() != expected {
            return Err(RembgError::BufferLengthMismatch);
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Result<Self, RembgError> {
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(RembgError::InvalidDimensions);
        }
        let count = (width as usize)
            .checked_mul(height as usize)
            .ok_or(RembgError::InvalidDimensions)?;
        let mut pixels = Vec::with_capacity(count.saturating_mul(4));
        for _ in 0..count {
            pixels.extend_from_slice(&rgba);
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }
}

/// 单通道灰度 Alpha 掩码（3 fields，供 ONNX 推理输出回填至原图）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrayMask<'a> {
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
}

impl<'a> GrayMask<'a> {
    pub fn new(width: u32, height: u32, data: &'a [u8]) -> Result<Self, RembgError> {
        if width == 0 || height == 0 || width > MAX_DIMENSION || height > MAX_DIMENSION {
            return Err(RembgError::InvalidDimensions);
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .ok_or(RembgError::InvalidDimensions)?;
        if data.len() != expected {
            return Err(RembgError::BufferLengthMismatch);
        }
        Ok(Self {
            width,
            height,
            data,
        })
    }
}

/// 处理结果统计（Rule of 4: 4 fields）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CutoutStats {
    pub width: u32,
    pub height: u32,
    pub fg_pixels: u32,
    pub fg_ratio_pct: u8,
}

/// 前端展示的预设场景卡片（Rule of 4: 4 fields）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetInfo {
    pub id: &'static str,
    pub label: &'static str,
    pub desc: &'static str,
    pub bg_hex: &'static str,
}

/// 解析 `#RRGGBB` 十六进制颜色。
pub fn parse_hex_rgb(input: &str) -> Result<[u8; 3], RembgError> {
    let raw = input.trim().strip_prefix('#').unwrap_or(input.trim());
    if raw.len() != 6 || !raw.is_ascii() {
        return Err(RembgError::InvalidHexColor);
    }
    let r = u8::from_str_radix(&raw[0..2], 16).map_err(|_| RembgError::InvalidHexColor)?;
    let g = u8::from_str_radix(&raw[2..4], 16).map_err(|_| RembgError::InvalidHexColor)?;
    let b = u8::from_str_radix(&raw[4..6], 16).map_err(|_| RembgError::InvalidHexColor)?;
    Ok([r, g, b])
}

/// 返回内置背景预设列表。
pub fn default_presets() -> Vec<PresetInfo> {
    vec![
        PresetInfo {
            id: "transparent",
            label: "透明 PNG",
            desc: "无损透明通道，适合二次设计",
            bg_hex: "transparent",
        },
        PresetInfo {
            id: "ecommerce_white",
            label: "电商纯白",
            desc: "淘宝/京东/亚马逊商品主图白底",
            bg_hex: "#ffffff",
        },
        PresetInfo {
            id: "id_blue",
            label: "证件照蓝",
            desc: "标准证件照蓝底 #438EDB",
            bg_hex: "#438edb",
        },
        PresetInfo {
            id: "id_red",
            label: "证件照红",
            desc: "标准证件照红底 #D92B2B",
            bg_hex: "#d92b2b",
        },
    ]
}
