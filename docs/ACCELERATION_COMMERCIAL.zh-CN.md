# 全平台加速（GPU / NPU）与商用化护栏 —— A 路线落地说明

状态：technical preview，非「可售 / sale-ready」。本文只描述已落地且可验证的代码护栏，不代表 8 条发布闸门已解除。

## 1. 选型结论（来自 /lyco 预研）

- 继续 Adopt ONNX Runtime，不引入第二套推理引擎（ncnn / MNN 需重转模型 + 双份维护，收益不足）。
- 全平台「统一 NPU」在 2026 年无成熟方案：Android NNAPI 已弃用（Android 15）、AMD Ryzen AI NPU 的 VitisAI EP 仅 Windows、QNN 需高通 SDK、WebNN 仍需 flag。故 NPU 一律降为按平台 gated 实验，默认关闭、不宣称可用。
- 商用真门槛不是引擎许可（ORT/rembg 均为 MIT/Apache-2.0，干净），而是「模型权重」的许可。

## 2. 商用许可白名单（新增 model_licenses.py，fail closed）

采用白名单制：只有已核实可商用的 12 个模型放行，其余（非商用 / 未声明 / 需另行核实）默认拒绝。

| 模型族 | 数量 | 许可 | 依据 | 可商用 |
| --- | --- | --- | --- | --- |
| U-2-Net 系（u2netp/u2net/u2net_human_seg/u2net_cloth_seg/silueta） | 5 | Apache-2.0 | github.com/xuebinqin/U-2-Net | 是 |
| BiRefNet 系（general/lite/massive/portrait/dis/hrsod/cod） | 7 | MIT | github.com/ZhengPeng7/BiRefNet | 是 |
| IS-Net（isnet-anime / isnet-general-use） | 2 | 未声明 | github.com/sky-2000/IS-Net（/license 为 null） | 否 |
| BRIA RMBG-2.0（bria-rmbg） | 1 | 非商用 | huggingface.co/briaai/RMBG-2.0（需购买商业授权） | 否 |
| SAM（sam / sam_b） | 1 | 需核实 | Ultralytics AGPL / 企业条款 | 否 |

护栏开关（默认关闭，不破坏既有流程）：

    REMBG_EDITION=pro
    REMBG_REQUIRE_COMMERCIAL_LICENSE=1

两者同时成立时，主推理入口对非白名单模型返回 403 并给出原因；社区版（community）本地推理不受限。BRIA 模型原本就无下载源（url 为空），仍要求用户自备已授权权重。

## 3. 分平台 EP 探测（gpu_providers.py）

| 平台 | 首选 | 说明 |
| --- | --- | --- |
| macOS | CoreML（含 ANE） | 沿用原行为 |
| Linux + AMD RDNA3 | MIGraphX | 780M 真机约 1.7x，带 *.mxr 编译缓存 |
| Linux + NVIDIA | CUDA | use_env_allocators，缺运行库回退 CPU |
| Windows + NVIDIA | CUDA | 唯一成熟稳定路径 |
| Windows + AMD/Intel | 回退 CPU 或 gated 实验 | DirectML 已进入维护模式（微软 2025-07 确认），不再探测 |
| 各平台 NPU（实验） | QNN / OpenVINO | 需 REMBG_ENABLE_NPU_EXPERIMENT=1 + 厂商 SDK 与对应 ORT 发行版 |

实验开关（默认关闭）：

    REMBG_ENABLE_NPU_EXPERIMENT=1

开启后，仅在 CUDA / MIGraphX 不可用时才用最小 ONNX 模型真建会话探测 QNN / OpenVINO；探测失败静默回退 CPU。默认路径与改动前完全一致（13 个既有单测不变）。

## 4. 真机验证范围（如实标注）

- 已真机：Linux / AMD Radeon 780M（gfx1103）+ MIGraphX，u2netp 去背景出 RGBA 透明图；WebGPU 780M（Chromium + RADV）。
- 未真机：Windows CUDA / QNN、macOS CoreML/ANE、Android、Intel OpenVINO。代码已支持优雅探测与回退，但对应 GPU 变体打包与真机验证需相应硬件 + 厂商 SDK，属后续工作，不在此宣布完成。

## 5. 边界

- 不宣布 sale-ready：8 条发布闸门（后端统一版本权限、WebGPU 默认关、负面测试、双版本绿 CI 等）仍未全部满足。
- Android 资产仍为 unsigned（缺 keystore secret）。
- NPU 为实验，不构成「已支持全平台 NPU 加速」的承诺。
