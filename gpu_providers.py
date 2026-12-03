"""ONNX Runtime Execution Provider 自动探测（与 Web 应用入口解耦，便于单测）。

rembg 主管线走 onnxruntime。不同 ORT 发行版提供的 ExecutionProvider 不同：
  * onnxruntime-gpu      -> CUDAExecutionProvider（NVIDIA）
  * onnxruntime-migraphx -> MIGraphXExecutionProvider（AMD ROCm，如 Radeon 780M / gfx1103）
  * onnxruntime (macOS)  -> CoreMLExecutionProvider
两个 Linux 发行版共享 onnxruntime/capi 目录，**不能共存于同一环境**，因此
本模块不尝试运行时切换包，而是只看 get_available_providers() 实际列出的
Provider 来选：同一份应用代码对两个构建变体都适用。

GPU 优先：默认 MIGraphX(ROCm) > CUDA > CPU；REMBG_FORCE_PROVIDER 可锁定单个 EP，
REMBG_REQUIRE_GPU=1 时拿不到真实 GPU EP 会抛 GpuUnavailableError，绝不静默回退 CPU。
探测会话还会检查 get_providers()，避免 ORT 缺 CUDA/cuDNN 运行库时创建成功却只跑 CPU。

探测不能只信 get_available_providers()（缺运行库时它会误报，例如缺 cuDNN
仍列出 CUDA）；必须用一个最小 ONNX 模型真正创建会话确认。空模型 b"" 会因
"No graph was found" 永远失败，也不能用。
"""
from __future__ import annotations

import base64
import os
import sys
from glob import glob
from typing import Callable, List, Optional, Sequence

# 单个 Relu 节点的最小 ONNX 模型（输入 x: float32[1,1]），仅用于 Provider 可用性探测。
_MIN_ONNX = base64.b64decode(
    "CA06OwoMCgF4EgF5IgRSZWx1EgFtWhMKAXgSDgoMCAESCAoCCAEKAggBYhMKAXkSDgoMCAESCAoCCAEKAggBQgQKABAN"
)

MIGRAPHX_EP = "MIGraphXExecutionProvider"
CUDA_EP = "CUDAExecutionProvider"
COREML_EP = "CoreMLExecutionProvider"
CPU_EP = "CPUExecutionProvider"

# 实验性 / 平台特定 EP（默认不探测，需 REMBG_ENABLE_NPU_EXPERIMENT=1）。
# QNN: Windows Snapdragon X / 高通 NPU；OpenVINO: Intel CPU/GPU/NPU。二者都需
# 厂商 SDK 与对应 ORT 发行版，2026 年无「全平台统一 NPU」成熟方案，因此仅作为
# gated 实验，不默认启用、不随主发行版打包、不宣称可用。
QNN_EP = "QNNExecutionProvider"
OPENVINO_EP = "OpenVINOExecutionProvider"
_EXPERIMENTAL_EPS = (QNN_EP, OPENVINO_EP)

class GpuUnavailableError(RuntimeError):
    """GPU 优先模式下没有任何 GPU EP 真正可用时抛出，不静默回退 CPU。"""


def _cuda_runtime_present() -> bool:
    """Linux 快速门禁：无可用的 NVIDIA 驱动时不要创建 CUDA 会话。

    ORT 的 get_available_providers() 即使缺运行库也会列出 CUDA，而 InferenceSession
    会打印 libcublasLt.so.12 / cuDNN 报错后静默回退 CPU。随包的 nvidia-*-cu12 wheel
    不含驱动态的 libcuda.so.1，因此「有随包运行库」不等于「有 N 卡可用」。
    Windows 由 ORT 自行判断；保持返回 True 不改变原有行为。
    """
    if not sys.platform.startswith("linux"):
        return True
    if glob("/dev/nvidia[0-9]*") or glob("/dev/nvidiactl") or glob("/dev/dxg"):
        return True
    # 容器 / 特殊驱动布局可能没有设备节点，但驱动库在动态链接器搜索路径里；
    # 直接用 libcuda.so.1 判定，避免把「随包 CUDA 运行库」误当成「有 N 卡」。
    try:
        import ctypes

        ctypes.CDLL("libcuda.so.1")
    except (OSError, ImportError):
        return False
    return True


def rocm_device_present() -> bool:
    """是否具备 ROCm 可用的 AMD GPU（/dev/kfd + render 节点）。"""
    return (
        sys.platform.startswith("linux")
        and os.path.exists("/dev/kfd")
        and bool(glob("/dev/dri/renderD*"))
    )


def _session_uses_ep(session, ep: str) -> bool:
    """确认探测会话真的注册了 GPU EP，而不是 ORT 悄悄回退 CPU。

    onnxruntime-gpu 缺 cuDNN/CUDA 运行库时 InferenceSession 仍会创建成功，
    但 get_providers() 只有 CPUExecutionProvider；不校验就会误报 GPU 可用，
    并让之后每一个模型加载都重复打印 ORT 动态库错误。
    单测注入的假会话没有 get_providers()，按原有行为视为探测成功。
    """
    getter = getattr(session, "get_providers", None)
    if not callable(getter):
        return True
    try:
        providers = list(getter())
    except Exception:
        return False
    return ep in providers and providers != [CPU_EP]


def _probe_ep(ep, session_factory, *, options=None, config_entries=None):
    """用最小 ONNX 模型真正建会话，并验证 GPU EP 没有静默回退 CPU。"""
    provider = (ep, options) if options is not None else ep
    try:
        session = session_factory(_MIN_ONNX, [provider], config_entries)
    except Exception:
        return None
    if not _session_uses_ep(session, ep):
        print(f"[GPU] {ep} 探测会话静默回退 CPU，已忽略该 Provider", flush=True)
        return None
    return [provider, CPU_EP]


def _try_gpu_ep(ep, available, session_factory, preload_cuda, cuda_gate):
    """尝试单个 GPU EP；返回可直接传给 InferenceSession 的 providers 或 None。"""
    if ep not in available:
        return None
    if ep == CUDA_EP:
        if not cuda_gate():
            return None
        preload_cuda()
        return _probe_ep(
            CUDA_EP, session_factory,
            config_entries=[("session.use_env_allocators", "1")],
        )
    if ep == MIGRAPHX_EP:
        cache = migraphx_cache_dir()
        options = {"migraphx_model_cache_dir": cache} if cache else {}
        return _probe_ep(MIGRAPHX_EP, session_factory, options=options)
    return None


def _experimental_or_cpu(available, session_factory, enabled):
    """GPU 都不可用时的实验 EP 兜底；未开启实验则直接回退 CPU（不建会话）。"""
    if enabled:
        for name in _EXPERIMENTAL_EPS:
            if name in available:
                try:
                    session_factory(_MIN_ONNX, [name])
                except Exception:
                    continue
                return [name, CPU_EP]
    return [CPU_EP]

# providers 列表元素：str 或 (name, options_dict) 元组
Provider = object


def _cuda_lib_dirs() -> List[str]:
    """返回需要加入 CUDA 运行库搜索路径的目录（Linux）：
      - -cuda 打包产物：二进制同级的 nvidia-cuda/lib/
      - 开发环境：pip 安装的 nvidia-* 包所在 site-packages/nvidia/<pkg>/lib/
        （如 nvidia-cudnn-cu12 提供 libcudnn.so.9）。"""
    dirs: List[str] = []
    base = os.path.join(os.path.dirname(sys.executable), "nvidia-cuda", "lib")
    if os.path.isdir(base):
        dirs.append(base)
    try:
        import site

        for sp in list(site.getsitepackages()) + [os.path.dirname(os.__file__)]:
            ndir = os.path.join(sp, "nvidia")
            if os.path.isdir(ndir):
                for sub in os.listdir(ndir):
                    lib = os.path.join(ndir, sub, "lib")
                    if os.path.isdir(lib):
                        dirs.append(lib)
    except Exception:
        pass
    return dirs


def ensure_cuda_ldpath() -> None:
    """Linux 上，若 nvidia 运行库目录未进入 LD_LIBRARY_PATH，就重启本进程并前置该路径。

    onnxruntime-gpu 的 CUDA Provider 通过 dlopen 按 SONAME 查找 libcudnn.so.9 等库；
    cuDNN 9 的子库之间存在循环依赖，仅靠 ctypes 逐个预加载无法解开，必须由动态链接器
    在进程启动时就从目录里解析。因此在 import onnxruntime 之前设置 LD_LIBRARY_PATH
    并 os.execv 重启自身。AMD MIGraphX 变体没有 nvidia 目录，此函数直接返回、不重启。
    """
    if not sys.platform.startswith("linux"):
        return
    dirs = _cuda_lib_dirs()
    if not dirs:
        return
    existing = set(p for p in os.environ.get("LD_LIBRARY_PATH", "").split(os.pathsep) if p)
    if all(d in existing for d in dirs):
        return
    new_path = os.pathsep.join(
        dirs + ([os.environ["LD_LIBRARY_PATH"]] if os.environ.get("LD_LIBRARY_PATH") else [])
    )
    os.environ["LD_LIBRARY_PATH"] = new_path
    os.execv(sys.executable, [sys.executable] + sys.argv)


def _preload_cuda_runtime() -> None:
    """Linux 兜底：以 RTLD_GLOBAL 预加载 nvidia 运行库（SONAME 常驻进程）。
    主要解循环依赖靠 ensure_cuda_ldpath()；这里作为补充，覆盖无法改环境变量的打包产物。"""
    if not sys.platform.startswith("linux"):
        return
    import ctypes
    from glob import glob

    dirs = _cuda_lib_dirs()
    if not dirs:
        return
    remaining: List[str] = []
    for d in dirs:
        remaining += glob(os.path.join(d, "*.so*"))
    progress = True
    while progress and remaining:
        progress = False
        still: List[str] = []
        for path in remaining:
            try:
                ctypes.CDLL(path, mode=os.RTLD_GLOBAL)
                progress = True
            except OSError:
                still.append(path)
        remaining = still


def migraphx_cache_dir() -> Optional[str]:
    """MIGraphX 模型编译缓存目录。

    MIGraphX 是 AOT 编译执行：首次加载 u2netp 在 780M 上约需 5 分钟编译，命中缓存后
    仅约 5 秒。不设缓存首启会像卡死，故默认落到 ~/.cache/rembg-ui-migraphx，可用
    REMBG_MIGRAPHX_CACHE_DIR 覆盖。缓存与 GPU / 驱动 / ROCm 版本绑定，不随发布包分发。
    目录不可创建时返回 None（仍可用 MIGraphX，只是每次都重新编译）。
    """
    cache = os.environ.get("REMBG_MIGRAPHX_CACHE_DIR") or os.path.join(
        os.path.expanduser("~"), ".cache", "rembg-ui-migraphx"
    )
    try:
        os.makedirs(cache, exist_ok=True)
    except OSError:
        return None
    return cache


def _default_session_factory(model_bytes: bytes, providers, config_entries=None):
    import onnxruntime as ort

    so = ort.SessionOptions()
    so.log_severity_level = 3
    for key, value in config_entries or []:
        so.add_session_config_entry(key, value)
    return ort.InferenceSession(model_bytes, sess_options=so, providers=providers)


def _select_providers(
    platform: Optional[str] = None,
    available: Optional[Sequence[str]] = None,
    session_factory: Optional[Callable] = None,
    preload_cuda: Optional[Callable] = None,
    npu_experiment: Optional[bool] = None,
    cuda_gate: Optional[Callable] = None,
    force_provider: Optional[str] = None,
) -> list:
    """按平台探测可用 GPU 加速，返回可直接传给 ort.InferenceSession 的 providers 列表。

    优先级：Apple CoreML(mac) > MIGraphX / CUDA(通用) > 实验 NPU > CPU；Windows CUDA 优先。
    参数仅供测试注入；生产调用 detect_providers() 无参。
    """
    platform = platform or sys.platform
    injected = platform is not None or available is not None or session_factory is not None
    if cuda_gate is None:
        # 生产调用才做 CUDA 运行库门禁；单测注入 available/session_factory 时
        # 按调用方声明的 available 覆盖分支，便于测试 CUDA 选择/失败路径。
        cuda_gate = (lambda: True) if injected else _cuda_runtime_present
    try:
        if available is None or session_factory is None:
            import onnxruntime as ort

            if available is None:
                available = ort.get_available_providers()
            if session_factory is None:
                session_factory = _default_session_factory
        if preload_cuda is None:
            preload_cuda = _preload_cuda_runtime
        if npu_experiment is None:
            npu_experiment = os.environ.get("REMBG_ENABLE_NPU_EXPERIMENT") == "1"

        force = (force_provider or os.environ.get("REMBG_FORCE_PROVIDER") or "").strip()
        if force and force not in (MIGRAPHX_EP, CUDA_EP, CPU_EP):
            print(f"[GPU] 忽略未知 REMBG_FORCE_PROVIDER={force!r}", flush=True)
            force = ""
        if force == CPU_EP:
            return [CPU_EP]
        if force:
            # 强制模式：只认指定的 EP，绝不退而求其次选另一个 GPU/CPU 后假装成功。
            forced = _try_gpu_ep(force, available, session_factory, preload_cuda, cuda_gate)
            if forced:
                return forced
            print(f"[GPU] 强制指定的 {force} 不可用（检查 ORT 发行版 / 驱动 / 运行库）", flush=True)
            return [CPU_EP]

        if platform == "darwin":
            if COREML_EP in available:
                return [COREML_EP, CPU_EP]
            return [CPU_EP]

        if platform == "win32":
            # Windows 唯一成熟稳定的 GPU 路径是 NVIDIA CUDA；DirectML 已进入维护
            # 模式（微软 2025-07 官方确认），不再探测。QNN(Snapdragon NPU) /
            # OpenVINO(Intel) 属实验，仅显式开关且 CUDA 不可用时兜底。
            selected = _try_gpu_ep(CUDA_EP, available, session_factory, preload_cuda, cuda_gate)
            if selected:
                return selected
            return _experimental_or_cpu(available, session_factory, npu_experiment)

        # AMD ROCm / MIGraphX（Radeon 780M 等 gfx11 核显）：onnxruntime-migraphx 发行版。
        # 用最小模型真建会话确认；带模型编译缓存目录避免首次 u2netp 编译数分钟。
        # GPU 优先顺序：MIGraphX(ROCm) > CUDA > CPU；每个 EP 都验证未静默回退。
        selected = _try_gpu_ep(MIGRAPHX_EP, available, session_factory, preload_cuda, cuda_gate)
        if selected:
            return selected
        selected = _try_gpu_ep(CUDA_EP, available, session_factory, preload_cuda, cuda_gate)
        if selected:
            return selected
        if (
            platform.startswith("linux")
            and rocm_device_present()
            and MIGRAPHX_EP not in available
            and not cuda_gate()
            and not injected
        ):
            print(
                "[GPU] 检测到 ROCm GPU，但当前安装的是 CUDA 版 onnxruntime；"
                "请执行 `uv sync --extra amd --no-install-package onnxruntime-gpu` "
                "（或 bash scripts/run-rocm.sh）后重启，以启用 MIGraphX 加速。",
                flush=True,
            )
        return _experimental_or_cpu(available, session_factory, npu_experiment)
    except Exception:
        return [CPU_EP]

def detect_providers(
    platform: Optional[str] = None,
    available: Optional[Sequence[str]] = None,
    session_factory: Optional[Callable] = None,
    preload_cuda: Optional[Callable] = None,
    npu_experiment: Optional[bool] = None,
    cuda_gate: Optional[Callable] = None,
    force_provider: Optional[str] = None,
    require_gpu: Optional[bool] = None,
) -> list:
    """对外入口：GPU 优先，支持强制 Provider / 禁止静默 CPU 回退。

    环境变量：
      REMBG_FORCE_PROVIDER=MIGraphXExecutionProvider|CUDAExecutionProvider|CPUExecutionProvider
      REMBG_REQUIRE_GPU=1  得不到真实 GPU EP 时抛 GpuUnavailableError，而不是伪装成 GPU 成功。
    """
    result = _select_providers(
        platform=platform,
        available=available,
        session_factory=session_factory,
        preload_cuda=preload_cuda,
        npu_experiment=npu_experiment,
        cuda_gate=cuda_gate,
        force_provider=force_provider,
    )
    if force_provider is None:
        force_provider = os.environ.get("REMBG_FORCE_PROVIDER") or None
    if require_gpu is None:
        require_gpu = os.environ.get("REMBG_REQUIRE_GPU") == "1"
    if require_gpu and result == [CPU_EP] and force_provider != CPU_EP:
        raise GpuUnavailableError(
            "GPU 优先模式：未获得任何真实可用的 GPU ExecutionProvider。"
            "AMD ROCm 请运行 `bash scripts/run-rocm.sh`（等价于 "
            "`uv sync --extra amd --no-install-package onnxruntime-gpu`）；"
            "NVIDIA 请确认驱动 / CUDA 12 / cuDNN 9 运行库就位。"
            "取消 REMBG_REQUIRE_GPU=1 才允许 CPU 回退。"
        )
    return result
