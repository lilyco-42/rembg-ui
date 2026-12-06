# Rembg Studio · 纯 Rust 安卓版 (`lapk` + ONNX Runtime)

基于 [`lapk`](https://github.com/Lyco-team/lilyco-apk) 构建的 **零 JDK / 零 Gradle / 零 Android Studio** 纯 Rust Android APK：

- **`crates/rembg-core`** (`#![no_std]` + `alloc`): 纯 Rust 离线抠图、双线性掩码融合与电商 1:1 构图核心
- **`crates/rembg-app`** (`cdylib`): 集成 `lapk-runtime 0.1.1` + 官方 ONNX Runtime (`ort` 动态加载 `libonnxruntime.so`)，支持实时下载/推理进度条与 **4 MiB 分块本地 `.onnx` 导入**（支持 977 MB 大模型纯内网离线使用）
- **`web/`**: 独立移动端 WebView 前端（实时进度条、模型能力说明卡、夸克网盘离线模型包指引、暗黑/浅色自适应）

## 离线模型包（内网推荐先下载）

内网或无法直连外网时，可先从夸克网盘下载 `.onnx` 模型到手机，再在 App 内点击 **「导入」** 选中文件即可离线使用（支持任意大小模型分块导入）：

- **夸克网盘永久链接（免提取码）**：https://pan.quark.cn/s/8569d7adef0f

| 模型文件 | 体积 | 擅长场景 | 推荐设备 |
|---|---|---|---|
| `u2netp.onnx` | 4.4 MB | 极速通用去背（~1 秒出图） | 所有安卓机 |
| `silueta.onnx` | 43 MB | 轻量高精度商品/人像 | 所有安卓机 |
| `u2net_human_seg.onnx` | 168 MB | 人像自拍/证件照分割 | 6GB+ RAM |
| `u2net.onnx` | 168 MB | 复杂背景经典通用 | 6GB+ RAM |
| `isnet-general-use.onnx` | 171 MB | 1024 高清细节（饰品/商品） | 8GB+ RAM |
| `bria-rmbg-int8.onnx` | 349 MB | BRIA RMBG-2.0 量化版（手机推荐，防 OOM） | 6GB+ RAM |
| `bria-rmbg.onnx` | 977 MB | BRIA RMBG-2.0 原版 FP32（峰值 >4.5GB，仅桌面/16GB 旗舰） | 16GB+ 旗舰机 |

## 本地构建与安装

```bash
# 1. 安装打包器
cargo binstall lapk-cli

# 2. 打包签名 APK（无需 JDK / Gradle）
lapk build --config lapk.toml --release --abi arm64-v8a

# 3. 安装到 Android 真机
adb install -r dist/rembg-studio.apk
```
