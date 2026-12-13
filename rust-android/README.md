# Rembg Studio · 纯 Rust 安卓版安装与使用教程

基于 [`lapk`](https://github.com/Lyco-team/lilyco-apk) 构建的 **零 JDK / 零 Gradle / 纯 Rust + ONNX Runtime** 安卓离线抠图应用，支持完全离线抠图、电商 1:1 主图制作、证件照换底与内网大文件模型分块导入。

---

## 一、下载与安装（普通用户 1 分钟上手）

### 1. 下载 APK
前往最新 Release 页面下载安装包：
- **最新正式版**：[GitHub Release `android-lapk-v0.1.1`](https://github.com/lilyco-42/rembg-ui/releases/tag/android-lapk-v0.1.1)

| 设备类型 | 下载文件 | 说明 |
|---|---|---|
| **绝大多数安卓手机**（华为/小米/OPPO/vivo/三星等） | `rembg-studio-arm64.apk`（21 MB） | `arm64-v8a`，已内置 `libonnxruntime.so` 与 V2/V3 签名 |
| **Waydroid / 安卓模拟器 / x86_64 平板** | `rembg-studio-x86_64.apk`（25 MB） | `x86_64`，已内置 `libonnxruntime.so` 与 V2/V3 签名 |

### 2. 安装到手机
- **方式 A（手机直接安装）**：将 APK 传到手机，点击安装；如系统提示「未知来源应用」或 OriginOS/MIUI 安全提醒，选择「允许/继续安装」即可。
- **方式 B（电脑 ADB 安装）**：
  ```bash
  adb install -r rembg-studio-arm64.apk
  ```

---

## 二、准备 AI 抠图模型（两种方式任选）

App 默认自带 **纯 Rust `no_std` 极速引擎**（5 ms，适合纯色棚拍/白纸签名），复杂实景人像或商品图建议启用 **ONNX AI 模型**：

### 方式 1：有网环境 —— App 内一键下载（推荐）
1. 打开 **Rembg Studio**，在下方 **「推理引擎 / ONNX 模型」** 下拉框中选择模型（推荐新手先选 **`silueta`** 或 **`u2netp`**）；
2. 点击 **「下载模型」**，App 会自动优先走国内镜像源并显示 **实时进度条、已下载 MB 与当前网速**；
3. 下载完成后永久保存在手机本地，之后**完全断网也能离线使用**。

### 方式 2：内网 / 离线环境 —— 夸克网盘下载 + 分块导入（支持 1GB+ 大模型）
如果手机处于纯内网或无法访问外网：
1. 提前从 **夸克网盘离线模型包**（永久有效 · 免提取码）下载所需 `.onnx` 文件到手机：
   - **夸克网盘合集（全部 7 个模型）**：https://pan.quark.cn/s/8569d7adef0f
2. 打开 **Rembg Studio**，点击模型下拉框右侧的 **「导入」** 按钮；
3. 在手机文件管理器中选中刚下载的 `.onnx` 文件（如 `silueta.onnx`），App 会自动按 **4 MiB 分块导入** 并显示实时进度条，导入完成即可离线使用。

---

## 三、怎么选模型？（真机实测参考）

以下耗时为 **vivo V2230A（8 GB RAM · Android 13）** 对 `736×929` 实拍图实测结果：

| 模型文件 | 体积 | 擅长场景 | 手机内存建议 | 真机实测 |
|---|---|---|---|---|
| `u2netp.onnx` | 4.4 MB | 极速通用去背，日常随手抠 | 所有安卓机 | **1.19 秒** |
| **`silueta.onnx`**（主力推荐） | **43 MB** | **发丝、商品、复杂边缘都很干净** | **所有安卓机（8GB 首选）** | **2.17 秒** |
| `u2net_human_seg.onnx` | 168 MB | 人像自拍、证件照轮廓分割 | 6GB+ RAM | ~4 秒 |
| `u2net.onnx` | 168 MB | 复杂背景经典通用分割 | 6GB+ RAM | ~4 秒 |
| `isnet-general-use.onnx` | 171 MB | `1024×1024` 高清饰品/精细商品 | 8GB+ RAM | ~10 秒 |
| `bria-rmbg-int8.onnx` | 349 MB | BRIA RMBG-2.0 量化版（1024² Swin-L） | 12GB+ 旗舰机 | 需大内存 |
| `bria-rmbg.onnx` | 977 MB | BRIA RMBG-2.0 原版 FP32（非商用许可） | 16GB+ 旗舰机 / 桌面端 | 峰值 >4.5 GB |

> **选型口诀**：8 GB 手机日常直接用 **`silueta`**（2 秒出图、边缘精细）+ **`u2netp`**（1 秒极速）；12 GB / 16 GB 旗舰机再尝试 1024² 的 `bria-rmbg-int8`。

---

## 四、使用步骤

1. **选图**：点 **「选择照片」** 从相册挑图（也可点右上角 **「示例图」** 一键体验）。
2. **选模型**：在 **「推理引擎 / ONNX 模型」** 切换已下载的模型，下方能力说明卡会提示当前模型擅长场景与内存占用。
3. **换底与构图**：
   - 背景替换：**透明 PNG** / **电商纯白** / **证件蓝** / **证件红**；
   - 勾选 **「1:1 电商方图」** 可自动裁切主体并居中留白；
   - 点击 **「旋转 90°」** 可调整方向。
4. **对比与保存**：顶部可切换 **「抠图结果 / 原图」**，确认满意后点 **「保存 PNG」** 导出无损透明图。

---

## 五、常见问题（FAQ）

- **Q：加载 `bria-rmbg.onnx` 提示可用内存不足？**
  - A：`bria-rmbg` 是 1024×1024 Swin-L 大模型，推理激活张量本身需要 ~5 GB RAM。App 已内置 `/proc/meminfo` 防闪退守卫，8 GB 手机请改用 **`silueta`** 或 **`u2netp`**。
- **Q：内网环境下点「下载模型」失败怎么办？**
  - A：用另一台有网设备从 [夸克网盘](https://pan.quark.cn/s/8569d7adef0f) 下载 `.onnx` 文件拷到手机，再点 App 内 **「导入」** 即可 100% 离线使用。
- **Q：如何清理已下载模型释放手机空间？**
  - A：选中对应模型后点击右侧 **「清理」** 按钮即可删除本地缓存并释放内存。

---

## 六、开发者从源码零 JDK 构建

```bash
# 1. 安装纯 Rust 打包器（无需 JDK / Gradle / Android Studio）
cargo binstall lapk-cli

# 2. 准备 Android ONNX Runtime 动态库（放置于 jniLibs/arm64-v8a/libonnxruntime.so）
# 可从阿里云 Maven 获取 onnxruntime-android-1.22.0.aar 解压 jni/<abi>/libonnxruntime.so

# 3. 一键交叉编译 + 16KiB 对齐 + V2/V3 签名打包
cd rust-android
lapk build --config lapk.toml --release --abi arm64-v8a

# 4. 安装到真机
adb install -r dist/rembg-studio.apk
```
