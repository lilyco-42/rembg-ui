use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::imageops::FilterType;
use ort::session::builder::GraphOptimizationLevel;
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};

const DOWNLOAD_MIRRORS: &[&str] = &["https://gh-proxy.com/", ""];

#[derive(Debug, Clone, Copy)]
pub struct ModelSpec {
    pub id: &'static str,
    pub label: &'static str,
    pub size_label: &'static str,
    pub input_size: u32,
    pub mean: [f32; 3],
    pub std: [f32; 3],
    pub url: &'static str,
}

const IMAGENET_MEAN: [f32; 3] = [0.485, 0.456, 0.406];
const IMAGENET_STD: [f32; 3] = [0.229, 0.224, 0.225];
const HALF_MEAN: [f32; 3] = [0.5, 0.5, 0.5];
const UNIT_STD: [f32; 3] = [1.0, 1.0, 1.0];

pub const BUILTIN_MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "u2netp",
        label: "极速通用 AI (u2netp)",
        size_label: "4.7 MB",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
    },
    ModelSpec {
        id: "silueta",
        label: "轻量高精度 (silueta)",
        size_label: "43 MB",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/silueta.onnx",
    },
    ModelSpec {
        id: "u2net_human_seg",
        label: "人像发丝 (u2net_human)",
        size_label: "176 MB",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net_human_seg.onnx",
    },
    ModelSpec {
        id: "u2net",
        label: "经典通用 (u2net)",
        size_label: "176 MB",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
    },
    ModelSpec {
        id: "isnet-general-use",
        label: "高清细节 (isnet · 1024)",
        size_label: "176 MB",
        input_size: 1024,
        mean: HALF_MEAN,
        std: UNIT_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-general-use.onnx",
    },
    ModelSpec {
        id: "bria-rmbg",
        label: "BRIA RMBG-2.0 (旗舰 · 1024)",
        size_label: "977 MB",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/bria-rmbg-2.0.onnx",
    },
];

/// 前端模型管理列表条目。
#[derive(Debug, Clone, Serialize)]
pub struct ModelStatus {
    pub id: String,
    pub label: String,
    pub size_label: String,
    pub downloaded: bool,
    pub loaded: bool,
    pub size_bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelActionReq {
    pub model_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelImportReq {
    pub model_id: String,
    pub onnx_base64: String,
}

struct CachedSession {
    id: String,
    input_name: String,
    input_size: u32,
    session: Session,
}

static ORT_INIT: OnceLock<Result<(), String>> = OnceLock::new();

fn ensure_ort_initialized() -> Result<(), String> {
    ORT_INIT
        .get_or_init(|| {
            let candidates = ort_dylib_candidates();
            let mut last_err = String::from("未找到 libonnxruntime.so");
            for path in candidates {
                match ort::init_from(&path).with_name("rembg-studio").commit() {
                    Ok(_) => return Ok(()),
                    Err(e) => {
                        last_err = format!("{path}: {e}");
                    }
                }
            }
            Err(format!("初始化 ONNX Runtime 动态库失败: {last_err}"))
        })
        .clone()
}

fn ort_dylib_candidates() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(env_path) = std::env::var("ORT_DYLIB_PATH") {
        if !env_path.trim().is_empty() {
            out.push(env_path);
        }
    }
    #[cfg(target_os = "android")]
    {
        out.push("libonnxruntime.so".to_string());
    }
    #[cfg(not(target_os = "android"))]
    {
        for p in [
            "/usr/lib/python3.14/site-packages/onnxruntime/capi/libonnxruntime.so.1.29.0",
            "/usr/lib/libonnxruntime.so",
            "libonnxruntime.so",
        ] {
            if Path::new(p).is_file() || p == "libonnxruntime.so" {
                out.push(p.to_string());
            }
        }
    }
    out
}

/// ONNX Runtime (`ort` 动态加载) 模型缓存与推理中心，100% 兼容 `bria-rmbg` / `birefnet` / `u2netp`。
pub struct ModelHub {
    models_dir: PathBuf,
    cache: Mutex<Option<CachedSession>>,
}

impl ModelHub {
    pub fn new(models_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&models_dir);
        Self {
            models_dir,
            cache: Mutex::new(None),
        }
    }

    pub fn list_models(&self) -> Vec<ModelStatus> {
        let loaded_id = self
            .cache
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|c| c.id.clone()));

        let mut items: Vec<ModelStatus> = BUILTIN_MODELS
            .iter()
            .map(|spec| {
                let path = self.resolve_model_path(spec.id);
                let size_bytes = path
                    .as_ref()
                    .and_then(|p| fs::metadata(p).ok())
                    .map(|m| m.len())
                    .unwrap_or(0);
                ModelStatus {
                    id: spec.id.to_string(),
                    label: spec.label.to_string(),
                    size_label: spec.size_label.to_string(),
                    downloaded: size_bytes > 0,
                    loaded: loaded_id.as_deref() == Some(spec.id),
                    size_bytes,
                }
            })
            .collect();

        if let Ok(entries) = fs::read_dir(&self.models_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("onnx") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                    continue;
                };
                if items.iter().any(|m| m.id == stem) {
                    continue;
                }
                let size_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                items.push(ModelStatus {
                    id: stem.to_string(),
                    label: format!("本地 ONNX ({stem})"),
                    size_label: format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0)),
                    downloaded: size_bytes > 0,
                    loaded: loaded_id.as_deref() == Some(stem),
                    size_bytes,
                });
            }
        }
        items
    }

    pub fn download_model(&self, model_id: &str) -> Result<ModelStatus, String> {
        let spec = find_spec(model_id).ok_or_else(|| {
            format!("未知内置模型: {model_id}，请使用「导入」加载自定义 .onnx 模型")
        })?;
        fs::create_dir_all(&self.models_dir).map_err(|e| format!("创建模型目录失败: {e}"))?;

        let dest = self.models_dir.join(format!("{}.onnx", spec.id));
        let tmp = self.models_dir.join(format!("{}.onnx.tmp", spec.id));

        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(12))
            .timeout_read(Duration::from_secs(600))
            .build();

        let mut last_err = String::new();
        let mut written = 0u64;
        for prefix in DOWNLOAD_MIRRORS {
            let url = format!("{prefix}{}", spec.url);
            match download_to_file(&agent, &url, &tmp) {
                Ok(n) if n >= 1024 => {
                    written = n;
                    break;
                }
                Ok(_) => {
                    let _ = fs::remove_file(&tmp);
                    last_err = "下载到的模型文件异常偏小".into();
                }
                Err(e) => {
                    let _ = fs::remove_file(&tmp);
                    last_err = e;
                }
            }
        }
        if written == 0 {
            return Err(format!("所有镜像源均下载失败: {last_err}"));
        }
        fs::rename(&tmp, &dest).map_err(|e| format!("保存模型文件失败: {e}"))?;

        Ok(ModelStatus {
            id: spec.id.to_string(),
            label: spec.label.to_string(),
            size_label: spec.size_label.to_string(),
            downloaded: true,
            loaded: false,
            size_bytes: written,
        })
    }

    pub fn import_model(&self, req: ModelImportReq) -> Result<ModelStatus, String> {
        let clean_id = req.model_id.trim().trim_end_matches(".onnx");
        validate_model_id(clean_id)?;
        let b64 = req
            .onnx_base64
            .split_once(',')
            .map(|(_, data)| data)
            .unwrap_or(req.onnx_base64.as_str())
            .trim();
        let bytes = STANDARD
            .decode(b64)
            .map_err(|e| format!("ONNX Base64 解码失败: {e}"))?;
        if bytes.len() < 1024 {
            return Err("ONNX 文件内容过小，可能无效".into());
        }
        fs::create_dir_all(&self.models_dir).map_err(|e| format!("创建模型目录失败: {e}"))?;
        let dest = self.models_dir.join(format!("{clean_id}.onnx"));
        let tmp = self.models_dir.join(format!("{clean_id}.onnx.tmp"));
        fs::write(&tmp, &bytes).map_err(|e| format!("写入模型失败: {e}"))?;
        fs::rename(&tmp, &dest).map_err(|e| format!("保存模型失败: {e}"))?;
        if let Ok(mut guard) = self.cache.lock() {
            if guard.as_ref().is_some_and(|c| c.id == clean_id) {
                *guard = None;
            }
        }
        let size_bytes = bytes.len() as u64;
        Ok(ModelStatus {
            id: clean_id.to_string(),
            label: find_spec(clean_id)
                .map(|s| s.label.to_string())
                .unwrap_or_else(|| format!("本地 ONNX ({clean_id})")),
            size_label: format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0)),
            downloaded: true,
            loaded: false,
            size_bytes,
        })
    }

    pub fn delete_model(&self, model_id: &str) -> Result<(), String> {
        validate_model_id(model_id)?;
        let path = self.models_dir.join(format!("{model_id}.onnx"));
        if path.exists() {
            fs::remove_file(&path).map_err(|e| format!("删除模型失败: {e}"))?;
        }
        if let Ok(mut guard) = self.cache.lock() {
            if guard.as_ref().is_some_and(|c| c.id == model_id) {
                *guard = None;
            }
        }
        Ok(())
    }

    /// 使用 ONNX Runtime (`ort`) 推理生成单通道前景 Alpha 掩码 `(width, height, Vec<u8>)`。
    pub fn infer_mask(
        &self,
        model_id: &str,
        rgba: &image::RgbaImage,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        validate_model_id(model_id)?;
        ensure_ort_initialized()?;

        let spec = find_spec(model_id);
        let input_size = spec.map(|s| s.input_size).unwrap_or(320);
        let mean = spec.map(|s| s.mean).unwrap_or(IMAGENET_MEAN);
        let std = spec.map(|s| s.std).unwrap_or(IMAGENET_STD);

        let mut guard = self
            .cache
            .lock()
            .map_err(|_| "模型缓存锁异常".to_string())?;

        if guard.as_ref().map(|c| c.id.as_str()) != Some(model_id) {
            *guard = None;
            let path = self
                .resolve_model_path(model_id)
                .ok_or_else(|| format!("模型 {model_id} 尚未下载，请先点击「下载模型」"))?;
            let session = Session::builder()
                .map_err(|e| format!("创建 ONNX Session 失败: {e}"))?
                .with_optimization_level(GraphOptimizationLevel::Level1)
                .map_err(|e| format!("配置图优化等级失败: {e}"))?
                .with_intra_threads(4)
                .map_err(|e| format!("配置线程数失败: {e}"))?
                .commit_from_file(&path)
                .map_err(|e| format!("加载 ONNX 模型失败: {e}"))?;
            let input_name = session
                .inputs
                .first()
                .map(|i| i.name.clone())
                .unwrap_or_else(|| "input".to_string());
            *guard = Some(CachedSession {
                id: model_id.to_string(),
                input_name,
                input_size,
                session,
            });
        }

        let cached = guard
            .as_mut()
            .ok_or_else(|| "模型加载状态异常".to_string())?;
        let tensor = preprocess_rgba(rgba, cached.input_size, mean, std)?;
        let outputs = cached
            .session
            .run(ort::inputs![cached.input_name.as_str() => tensor])
            .map_err(|e| format!("ONNX 推理失败: {e}"))?;
        let (_, first) = outputs
            .iter()
            .next()
            .ok_or_else(|| "ONNX 模型未返回输出张量".to_string())?;
        let (shape, data) = first
            .try_extract_tensor::<f32>()
            .map_err(|e| format!("读取 ONNX 输出张量失败: {e}"))?;
        extract_mask_u8(shape.as_ref(), data, cached.input_size)
    }

    fn resolve_model_path(&self, model_id: &str) -> Option<PathBuf> {
        let local = self.models_dir.join(format!("{model_id}.onnx"));
        if local.is_file() {
            return Some(local);
        }
        if let Ok(home) = std::env::var("HOME") {
            let desktop = PathBuf::from(home)
                .join(".u2net")
                .join(format!("{model_id}.onnx"));
            if desktop.is_file() {
                return Some(desktop);
            }
        }
        None
    }
}

fn download_to_file(agent: &ureq::Agent, url: &str, tmp: &Path) -> Result<u64, String> {
    let resp = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let mut reader = resp.into_reader();
    let mut file = File::create(tmp).map_err(|e| format!("创建临时模型文件失败: {e}"))?;
    io::copy(&mut reader, &mut file).map_err(|e| format!("写入模型文件失败: {e}"))
}

fn find_spec(id: &str) -> Option<&'static ModelSpec> {
    BUILTIN_MODELS.iter().find(|m| m.id == id)
}

fn validate_model_id(id: &str) -> Result<(), String> {
    let valid = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid {
        return Err("非法模型标识".into());
    }
    Ok(())
}

fn preprocess_rgba(
    rgba: &image::RgbaImage,
    size: u32,
    mean: [f32; 3],
    std: [f32; 3],
) -> Result<Tensor<f32>, String> {
    let resized = image::imageops::resize(rgba, size, size, FilterType::Triangle);
    let s = size as usize;
    let plane = s * s;
    let mut data = vec![0f32; 3 * plane];

    for y in 0..s {
        for x in 0..s {
            let px = resized.get_pixel(x as u32, y as u32);
            let idx = y * s + x;
            data[idx] = (f32::from(px[0]) / 255.0 - mean[0]) / std[0];
            data[plane + idx] = (f32::from(px[1]) / 255.0 - mean[1]) / std[1];
            data[2 * plane + idx] = (f32::from(px[2]) / 255.0 - mean[2]) / std[2];
        }
    }
    Tensor::from_array(([1usize, 3, s, s], data)).map_err(|e| format!("构建输入张量失败: {e}"))
}

fn extract_mask_u8(
    shape: &[i64],
    data: &[f32],
    fallback_side: u32,
) -> Result<(u32, u32, Vec<u8>), String> {
    let (h, w) = match shape.len() {
        4 => (shape[2] as u32, shape[3] as u32),
        3 => (shape[1] as u32, shape[2] as u32),
        2 => (shape[0] as u32, shape[1] as u32),
        _ => (fallback_side, fallback_side),
    };
    let count = (w as usize).saturating_mul(h as usize);
    if data.len() < count || count == 0 {
        return Err("ONNX 输出掩码尺寸异常".into());
    }
    let slice = &data[..count];

    let mut min_v = f32::INFINITY;
    let mut max_v = f32::NEG_INFINITY;
    for &v in slice {
        if v.is_finite() {
            min_v = min_v.min(v);
            max_v = max_v.max(v);
        }
    }
    let span = (max_v - min_v).max(1e-6);
    let mask = slice
        .iter()
        .map(|&v| {
            let norm = if v.is_finite() {
                ((v - min_v) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (norm * 255.0) as u8
        })
        .collect();
    Ok((w, h, mask))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_hub_lists_builtin_models_and_validates_id() {
        let dir = std::env::temp_dir().join("rembg-test-models");
        let hub = ModelHub::new(dir);
        let list = hub.list_models();
        assert!(list.iter().any(|m| m.id == "u2netp"));
        assert!(list.iter().any(|m| m.id == "bria-rmbg"));
        assert!(validate_model_id("../etc").is_err());
        assert!(validate_model_id("bria-rmbg").is_ok());
    }
}
