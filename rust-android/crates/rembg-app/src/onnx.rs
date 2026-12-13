use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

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
    pub group: &'static str,
    pub label: &'static str,
    pub size_label: &'static str,
    pub specialty: &'static str,
    pub speed_tier: &'static str,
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
    // === 极速轻量 ===
    ModelSpec {
        id: "u2netp",
        group: "极速轻量（全设备通吃）",
        label: "极速通用 (u2netp)",
        size_label: "4.4 MB",
        specialty: "日常物品、商品、人像极速去背，所有手机与低配电脑秒开",
        speed_tier: "极速 (~1s) · 320px · 超低内存",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx",
    },
    ModelSpec {
        id: "silueta",
        group: "极速轻量（全设备通吃）",
        label: "轻量高精度 (silueta · 手机主力推荐)",
        size_label: "43 MB",
        specialty: "发丝、商品与复杂边缘非常干净，8GB 手机主力首选",
        speed_tier: "较快 (~2s) · 320px · 轻量内存",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/silueta.onnx",
    },
    // === 通用高精度 ===
    ModelSpec {
        id: "u2net",
        group: "通用高精度",
        label: "经典通用 (u2net)",
        size_label: "168 MB",
        specialty: "经典多场景主体分割，稳定均衡",
        speed_tier: "中等 (~3s) · 320px · 6GB+ RAM",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx",
    },
    ModelSpec {
        id: "isnet-general-use",
        group: "通用高精度",
        label: "高清细节 (isnet-general · 1024)",
        size_label: "171 MB",
        specialty: "1024 高清输入，适合精细电商商品、饰品与毛发边缘",
        speed_tier: "高清 · 1024px · 8GB+ RAM",
        input_size: 1024,
        mean: HALF_MEAN,
        std: UNIT_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-general-use.onnx",
    },
    ModelSpec {
        id: "birefnet-general-lite",
        group: "通用高精度",
        label: "BiRefNet 轻量通用 (1024)",
        size_label: "214 MB",
        specialty: "Swin-Tiny 轻量化 BiRefNet，兼顾复杂场景边缘与速度",
        speed_tier: "高清 · 1024px · 8GB+ RAM",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-general-bb_swin_v1_tiny-epoch_232.onnx",
    },
    // === 人像 · 动漫 · 服装专精 ===
    ModelSpec {
        id: "u2net_human_seg",
        group: "人像 · 动漫 · 服装专精",
        label: "人像发丝 (u2net_human_seg)",
        size_label: "168 MB",
        specialty: "专攻人像、自拍、证件照肩颈与头发轮廓",
        speed_tier: "中等 (~3s) · 320px · 6GB+ RAM",
        input_size: 320,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net_human_seg.onnx",
    },
    ModelSpec {
        id: "isnet-anime",
        group: "人像 · 动漫 · 服装专精",
        label: "动漫插画专精 (isnet-anime · 1024)",
        size_label: "171 MB",
        specialty: "二次元立绘、动漫人物、手绘插画与细线条抠图",
        speed_tier: "高清 · 1024px · 8GB+ RAM",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: UNIT_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/isnet-anime.onnx",
    },
    ModelSpec {
        id: "u2net_cloth_seg",
        group: "人像 · 动漫 · 服装专精",
        label: "服装解析 (u2net_cloth_seg)",
        size_label: "169 MB",
        specialty: "专攻服装、上衣/下装/连衣裙电商主体分割",
        speed_tier: "中等 · 768px · 6GB+ RAM",
        input_size: 768,
        mean: HALF_MEAN,
        std: HALF_MEAN,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net_cloth_seg.onnx",
    },
    ModelSpec {
        id: "birefnet-portrait",
        group: "人像 · 动漫 · 服装专精",
        label: "BiRefNet 旗舰人像 (1024)",
        size_label: "973 MB",
        specialty: "棚拍级人像发丝、婚纱与复杂背景人像分割",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 16GB 手机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-portrait-epoch_150.onnx",
    },
    // === 旗舰大模型 (BiRefNet / BRIA RMBG) ===
    ModelSpec {
        id: "bria-rmbg-int8",
        group: "旗舰大模型 (1024px)",
        label: "BRIA RMBG-2.0 量化版 (INT8 · 349MB)",
        size_label: "349 MB",
        specialty: "INT8 动态量化旗舰发丝/半透明物体抠图（非商用许可）",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 12GB+ 手机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/lilyco-42/rembg-ui/releases/download/android-lapk-v0.1.0/bria-rmbg-int8.onnx",
    },
    ModelSpec {
        id: "bria-rmbg",
        group: "旗舰大模型 (1024px)",
        label: "BRIA RMBG-2.0 原版 (FP32 · 977MB)",
        size_label: "977 MB",
        specialty: "原版 FP32 旗舰发丝与透明玻璃抠图（非商用许可）",
        speed_tier: "极重 · 1024px · 建议桌面端 / 16GB 旗舰机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/bria-rmbg-2.0.onnx",
    },
    ModelSpec {
        id: "birefnet-general",
        group: "旗舰大模型 (1024px)",
        label: "BiRefNet 最强通用 (1024)",
        size_label: "973 MB",
        specialty: "开源 SOTA 通用高精分割，适用绝大多数复杂场景",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 16GB 旗舰机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-general-epoch_244.onnx",
    },
    ModelSpec {
        id: "birefnet-massive",
        group: "旗舰大模型 (1024px)",
        label: "BiRefNet 海量数据版 (1024)",
        size_label: "973 MB",
        specialty: "超大规模数据集训练，泛化能力极强",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 16GB 旗舰机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-massive-TR_DIS5K_TR_TEs-epoch_420.onnx",
    },
    ModelSpec {
        id: "birefnet-dis",
        group: "旗舰大模型 (1024px)",
        label: "BiRefNet 二分精细 (DIS · 1024)",
        size_label: "973 MB",
        specialty: "高精细镂空、栏杆、网纱、复杂边缘二分图像分割",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 16GB 旗舰机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-DIS-epoch_590.onnx",
    },
    ModelSpec {
        id: "birefnet-hrsod",
        group: "旗舰大模型 (1024px)",
        label: "BiRefNet 高清显著 (HRSOD · 1024)",
        size_label: "973 MB",
        specialty: "高分辨率显著物体提取，适合大场景单主体",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 16GB 旗舰机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-HRSOD_DHU-epoch_115.onnx",
    },
    ModelSpec {
        id: "birefnet-cod",
        group: "旗舰大模型 (1024px)",
        label: "BiRefNet 伪装检测 (COD · 1024)",
        size_label: "973 MB",
        specialty: "前景与背景颜色极相近的伪装/低对比度物体分离",
        speed_tier: "旗舰 · 1024px · 建议桌面端 / 16GB 旗舰机",
        input_size: 1024,
        mean: IMAGENET_MEAN,
        std: IMAGENET_STD,
        url: "https://github.com/danielgatis/rembg/releases/download/v0.0.0/BiRefNet-COD-epoch_125.onnx",
    },
];

/// 前端模型管理列表条目。
#[derive(Debug, Clone, Serialize)]
pub struct ModelStatus {
    pub id: String,
    pub group: String,
    pub label: String,
    pub size_label: String,
    pub specialty: String,
    pub speed_tier: String,
    pub downloaded: bool,
    pub loaded: bool,
    pub size_bytes: u64,
}

/// 实时任务进度快照（Rule of 4: 4 fields）。
#[derive(Debug, Clone, Serialize)]
pub struct ProgressSnapshot {
    pub phase: String,
    pub label: String,
    pub percent: u8,
    pub detail: String,
}

impl Default for ProgressSnapshot {
    fn default() -> Self {
        Self {
            phase: "idle".to_string(),
            label: String::new(),
            percent: 0,
            detail: String::new(),
        }
    }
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

/// 大文件分块导入请求（Rule of 4: 4 fields，突破 16 MiB 单次请求限制，支持 977 MB 模型）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelImportChunkReq {
    pub model_id: String,
    pub chunk_index: u32,
    pub total_chunks: u32,
    pub data_base64: String,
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
        let lib_name = if cfg!(target_os = "windows") {
            "onnxruntime.dll"
        } else if cfg!(target_os = "macos") {
            "libonnxruntime.dylib"
        } else {
            "libonnxruntime.so"
        };
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                let beside = dir.join(lib_name);
                if beside.is_file() {
                    out.push(beside.to_string_lossy().into_owned());
                }
            }
        }
        #[cfg(target_os = "linux")]
        for p in [
            "/usr/lib/python3.14/site-packages/onnxruntime/capi/libonnxruntime.so.1.29.0",
            "/usr/lib/libonnxruntime.so",
        ] {
            if Path::new(p).is_file() {
                out.push(p.to_string());
            }
        }
        out.push(lib_name.to_string());
    }
    out
}

/// ONNX Runtime (`ort` 动态加载) 模型缓存与高性能推理中心。
pub struct ModelHub {
    models_dir: PathBuf,
    cache: Mutex<Option<CachedSession>>,
    progress: Mutex<ProgressSnapshot>,
}

impl ModelHub {
    pub fn new(models_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&models_dir);
        Self {
            models_dir,
            cache: Mutex::new(None),
            progress: Mutex::new(ProgressSnapshot::default()),
        }
    }

    pub fn progress(&self) -> ProgressSnapshot {
        self.progress.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn set_progress(&self, phase: &str, label: &str, percent: u8, detail: String) {
        if let Ok(mut guard) = self.progress.lock() {
            guard.phase = phase.to_string();
            guard.label = label.to_string();
            guard.percent = percent.min(100);
            guard.detail = detail;
        }
    }

    fn reset_progress(&self) {
        if let Ok(mut guard) = self.progress.lock() {
            *guard = ProgressSnapshot::default();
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
                    group: spec.group.to_string(),
                    label: spec.label.to_string(),
                    size_label: spec.size_label.to_string(),
                    specialty: spec.specialty.to_string(),
                    speed_tier: spec.speed_tier.to_string(),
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
                    group: "自定义本地导入".to_string(),
                    label: format!("本地 ONNX ({stem})"),
                    size_label: format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0)),
                    specialty: "用户自定义导入的本地 ONNX 模型".to_string(),
                    speed_tier: "自定义 · 320px · 离线".to_string(),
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
            format!("未知内置模型: {model_id}，请使用「导入 .onnx」加载自定义模型")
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
        for (idx, prefix) in DOWNLOAD_MIRRORS.iter().enumerate() {
            let url = format!("{prefix}{}", spec.url);
            let source_name = if idx == 0 {
                "国内镜像"
            } else {
                "GitHub 直连"
            };
            self.set_progress(
                "downloading",
                &format!("正在下载 {}.onnx", spec.id),
                1,
                format!("连接 {source_name} ({})…", spec.size_label),
            );
            match download_to_file(&agent, &url, &tmp, |done, total, speed_mbs| {
                let pct = done
                    .saturating_mul(100)
                    .checked_div(total)
                    .map(|p| p.min(99) as u8)
                    .unwrap_or(15);
                let done_mb = done as f64 / (1024.0 * 1024.0);
                let detail = if total > 0 {
                    let tot_mb = total as f64 / (1024.0 * 1024.0);
                    format!("{done_mb:.1} / {tot_mb:.1} MB · {speed_mbs:.1} MB/s ({source_name})")
                } else {
                    format!("{done_mb:.1} MB · {speed_mbs:.1} MB/s ({source_name})")
                };
                self.set_progress(
                    "downloading",
                    &format!("正在下载 {}.onnx", spec.id),
                    pct,
                    detail,
                );
            }) {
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
            self.reset_progress();
            return Err(format!("所有镜像源均下载失败: {last_err}"));
        }
        fs::rename(&tmp, &dest).map_err(|e| {
            self.reset_progress();
            format!("保存模型文件失败: {e}")
        })?;
        self.reset_progress();

        Ok(ModelStatus {
            id: spec.id.to_string(),
            group: spec.group.to_string(),
            label: spec.label.to_string(),
            size_label: spec.size_label.to_string(),
            specialty: spec.specialty.to_string(),
            speed_tier: spec.speed_tier.to_string(),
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
        Ok(build_imported_status(clean_id, size_bytes, true))
    }

    pub fn import_chunk(&self, req: ModelImportChunkReq) -> Result<ModelStatus, String> {
        let clean_id = req.model_id.trim().trim_end_matches(".onnx");
        validate_model_id(clean_id)?;
        if req.total_chunks == 0 || req.chunk_index >= req.total_chunks {
            return Err("分块参数无效".into());
        }
        let b64 = req
            .data_base64
            .split_once(',')
            .map(|(_, data)| data)
            .unwrap_or(req.data_base64.as_str())
            .trim();
        let bytes = STANDARD
            .decode(b64)
            .map_err(|e| format!("分块 Base64 解码失败: {e}"))?;

        fs::create_dir_all(&self.models_dir).map_err(|e| format!("创建模型目录失败: {e}"))?;
        let part = self.models_dir.join(format!("{clean_id}.onnx.part"));
        let dest = self.models_dir.join(format!("{clean_id}.onnx"));

        if req.chunk_index == 0 {
            let _ = fs::remove_file(&part);
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part)
            .map_err(|e| format!("打开分块临时文件失败: {e}"))?;
        file.write_all(&bytes)
            .map_err(|e| format!("写入分块失败: {e}"))?;
        drop(file);

        let cur_bytes = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
        let pct =
            (u64::from(req.chunk_index + 1) * 100 / u64::from(req.total_chunks)).min(99) as u8;
        self.set_progress(
            "importing",
            &format!("正在导入 {clean_id}.onnx"),
            pct,
            format!(
                "分块 {}/{} · 已写入 {:.1} MB",
                req.chunk_index + 1,
                req.total_chunks,
                cur_bytes as f64 / (1024.0 * 1024.0)
            ),
        );

        let finished = req.chunk_index + 1 == req.total_chunks;
        if finished {
            if cur_bytes < 1024 {
                let _ = fs::remove_file(&part);
                self.reset_progress();
                return Err("导入的 ONNX 文件内容过小，可能无效".into());
            }
            fs::rename(&part, &dest).map_err(|e| {
                self.reset_progress();
                format!("保存导入模型失败: {e}")
            })?;
            if let Ok(mut guard) = self.cache.lock() {
                if guard.as_ref().is_some_and(|c| c.id == clean_id) {
                    *guard = None;
                }
            }
            self.reset_progress();
        }

        Ok(build_imported_status(clean_id, cur_bytes, finished))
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
        let res = self.infer_mask_inner(model_id, rgba);
        self.reset_progress();
        res
    }

    fn infer_mask_inner(
        &self,
        model_id: &str,
        rgba: &image::RgbaImage,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        validate_model_id(model_id)?;
        let title = format!("AI 推理 ({model_id})");
        self.set_progress("inferring", &title, 10, "初始化 ONNX Runtime 引擎…".into());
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
            let path = self.resolve_model_path(model_id).ok_or_else(|| {
                format!("模型 {model_id} 尚未下载，请先点击「下载模型」或「导入」")
            })?;
            let file_bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
            check_memory_headroom(model_id, file_bytes)?;

            let is_huge = file_bytes > 200 * 1024 * 1024;
            let opt_level = if is_huge {
                GraphOptimizationLevel::Disable
            } else {
                GraphOptimizationLevel::Level3
            };
            let threads = optimal_intra_threads(is_huge);
            self.set_progress(
                "inferring",
                &title,
                30,
                format!("加载 {model_id}.onnx ({threads} 线程优化)…"),
            );
            let session = Session::builder()
                .map_err(|e| format!("创建 ONNX Session 失败: {e}"))?
                .with_optimization_level(opt_level)
                .map_err(|e| format!("配置图优化等级失败: {e}"))?
                .with_memory_pattern(!is_huge)
                .map_err(|e| format!("配置内存模式失败: {e}"))?
                .with_inter_threads(1)
                .map_err(|e| format!("配置并发调度失败: {e}"))?
                .with_intra_threads(threads)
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
        self.set_progress(
            "inferring",
            &title,
            52,
            format!(
                "快速预处理 {}×{} 张量…",
                cached.input_size, cached.input_size
            ),
        );
        let tensor = preprocess_rgba_fast(rgba, cached.input_size, mean, std)?;
        self.set_progress(
            "inferring",
            &title,
            72,
            "执行 ONNX 神经网络前向推理…".into(),
        );
        let outputs = cached
            .session
            .run(ort::inputs![cached.input_name.as_str() => tensor])
            .map_err(|e| format!("ONNX 推理失败: {e}"))?;
        self.set_progress(
            "inferring",
            &title,
            92,
            "提取 Alpha 掩码并高速 PNG 编码…".into(),
        );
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

fn build_imported_status(clean_id: &str, size_bytes: u64, downloaded: bool) -> ModelStatus {
    let spec = find_spec(clean_id);
    ModelStatus {
        id: clean_id.to_string(),
        group: spec
            .map(|s| s.group.to_string())
            .unwrap_or_else(|| "自定义本地导入".to_string()),
        label: spec
            .map(|s| s.label.to_string())
            .unwrap_or_else(|| format!("本地 ONNX ({clean_id})")),
        size_label: format!("{:.1} MB", size_bytes as f64 / (1024.0 * 1024.0)),
        specialty: spec
            .map(|s| s.specialty.to_string())
            .unwrap_or_else(|| "用户自定义导入的本地 ONNX 模型".to_string()),
        speed_tier: spec
            .map(|s| s.speed_tier.to_string())
            .unwrap_or_else(|| "自定义 · 320px · 离线".to_string()),
        downloaded,
        loaded: false,
        size_bytes,
    }
}

fn optimal_intra_threads(is_huge: bool) -> usize {
    if is_huge {
        return 2;
    }
    let cpus = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    if cfg!(target_os = "android") {
        cpus.clamp(2, 4)
    } else {
        (cpus / 2).clamp(2, 8)
    }
}

fn check_memory_headroom(model_id: &str, file_bytes: u64) -> Result<(), String> {
    let model_mb = file_bytes as f64 / (1024.0 * 1024.0);
    if model_mb < 150.0 {
        return Ok(());
    }
    let Some(avail_mb) = read_available_mem_mb() else {
        return Ok(());
    };
    let needed_mb = if model_mb > 300.0 {
        model_mb * 3.5 + 1200.0
    } else {
        model_mb * 2.5 + 450.0
    };
    if avail_mb < needed_mb {
        return Err(format!(
            "当前可用内存仅 {avail_mb:.0} MB，不足以安全加载 {model_id}（约需 {needed_mb:.0} MB），已自动拦截防闪退。建议改用 silueta / u2netp。"
        ));
    }
    Ok(())
}

fn read_available_mem_mb() -> Option<f64> {
    let raw = fs::read_to_string("/proc/meminfo").ok()?;
    for line in raw.lines() {
        if let Some(rest) = line.strip_prefix("MemAvailable:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb as f64 / 1024.0);
        }
    }
    None
}

fn download_to_file<F>(
    agent: &ureq::Agent,
    url: &str,
    tmp: &Path,
    on_progress: F,
) -> Result<u64, String>
where
    F: Fn(u64, u64, f64),
{
    let resp = agent.get(url).call().map_err(|e| format!("{url}: {e}"))?;
    let total = resp
        .header("content-length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    let mut reader = resp.into_reader();
    let mut file = File::create(tmp).map_err(|e| format!("创建临时模型文件失败: {e}"))?;
    let mut buf = [0u8; 64 * 1024];
    let mut done = 0u64;
    let started = Instant::now();
    let mut last_emit = Instant::now();

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("读取模型数据流失败: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| format!("写入模型文件失败: {e}"))?;
        done = done.saturating_add(n as u64);
        if last_emit.elapsed() >= Duration::from_millis(200) || (total > 0 && done >= total) {
            let secs = started.elapsed().as_secs_f64().max(0.05);
            let speed_mbs = (done as f64 / (1024.0 * 1024.0)) / secs;
            on_progress(done, total, speed_mbs);
            last_emit = Instant::now();
        }
    }
    Ok(done)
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

/// 预计算 FMA 缩放与偏移，单遍无越界遍历填充 NCHW 张量。
fn preprocess_rgba_fast(
    rgba: &image::RgbaImage,
    size: u32,
    mean: [f32; 3],
    std: [f32; 3],
) -> Result<Tensor<f32>, String> {
    let resized = image::imageops::resize(rgba, size, size, FilterType::Triangle);
    let s = size as usize;
    let plane = s * s;
    let mut data = vec![0f32; 3 * plane];
    let (r_plane, rest) = data.split_at_mut(plane);
    let (g_plane, b_plane) = rest.split_at_mut(plane);

    let scale_r = 1.0 / (255.0 * std[0]);
    let scale_g = 1.0 / (255.0 * std[1]);
    let scale_b = 1.0 / (255.0 * std[2]);
    let bias_r = -mean[0] / std[0];
    let bias_g = -mean[1] / std[1];
    let bias_b = -mean[2] / std[2];

    for (i, px) in resized.as_raw().as_chunks::<4>().0.iter().enumerate() {
        if i >= plane {
            break;
        }
        r_plane[i] = f32::from(px[0]).mul_add(scale_r, bias_r);
        g_plane[i] = f32::from(px[1]).mul_add(scale_g, bias_g);
        b_plane[i] = f32::from(px[2]).mul_add(scale_b, bias_b);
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
    let inv_span = 255.0 / (max_v - min_v).max(1e-6);
    let mask = slice
        .iter()
        .map(|&v| {
            if v.is_finite() {
                ((v - min_v) * inv_span).clamp(0.0, 255.0) as u8
            } else {
                0
            }
        })
        .collect();
    Ok((w, h, mask))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_hub_lists_all_16_builtin_models_and_validates_id() {
        let dir = std::env::temp_dir().join("rembg-test-models");
        let hub = ModelHub::new(dir);
        let list = hub.list_models();
        assert!(list.len() >= 16);
        for id in [
            "u2netp",
            "silueta",
            "u2net",
            "isnet-general-use",
            "isnet-anime",
            "u2net_human_seg",
            "u2net_cloth_seg",
            "birefnet-general-lite",
            "birefnet-general",
            "birefnet-massive",
            "birefnet-portrait",
            "birefnet-dis",
            "birefnet-hrsod",
            "birefnet-cod",
            "bria-rmbg-int8",
            "bria-rmbg",
        ] {
            assert!(list.iter().any(|m| m.id == id), "missing model {id}");
        }
        assert!(validate_model_id("../etc").is_err());
        assert!(validate_model_id("birefnet-general").is_ok());
    }

    #[test]
    fn chunked_import_assembles_model_atomically() {
        let dir = std::env::temp_dir().join("rembg-test-chunk-import");
        let _ = fs::remove_dir_all(&dir);
        let hub = ModelHub::new(dir.clone());
        let chunk = STANDARD.encode(vec![7u8; 1024]);
        let r0 = hub
            .import_chunk(ModelImportChunkReq {
                model_id: "demo_custom.onnx".into(),
                chunk_index: 0,
                total_chunks: 2,
                data_base64: chunk.clone(),
            })
            .expect("chunk 0");
        assert!(!r0.downloaded);
        let r1 = hub
            .import_chunk(ModelImportChunkReq {
                model_id: "demo_custom.onnx".into(),
                chunk_index: 1,
                total_chunks: 2,
                data_base64: chunk,
            })
            .expect("chunk 1");
        assert!(r1.downloaded);
        assert_eq!(r1.size_bytes, 2048);
        assert!(dir.join("demo_custom.onnx").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
