# Rembg Studio · 纯 Rust 安卓版 (`lapk`)

基于 [`lapk`](https://github.com/Lyco-team/lilyco-apk) 构建的 **零 JDK / 零 Gradle / 零 Android Studio** 纯 Rust Android APK：

- **`crates/rembg-core`** (`#![no_std]` + `alloc`): 纯 Rust 离线抠图与电商 1:1 构图核心（智能边缘漫水去背 / 色键抠图 / 亮底去白 + 边缘羽化 + 旋转 + 纯色/透明背景合成）
- **`crates/rembg-app`** (`cdylib`): 集成 `lapk-runtime 0.1.1`，在 Android 本机启动 loopback HTTP/1.1 服务并挂载 `/api/modes`、`/api/sample`、`/api/remove-bg`
- **`web/`**: 独立移动端 WebView 前端（暗黑/浅色自适应、棋盘格透明预览、一键示例图、相册选图、PNG 下载、Zod 强类型契约）

## 本地构建与安装

```bash
# 1. 安装打包器
cargo binstall lapk-cli

# 2. 打包签名 APK（无需 JDK / Gradle）
lapk build --config lapk.toml --release

# 3. 安装到 Android / Waydroid
adb install -r dist/rembg-studio.apk
```
