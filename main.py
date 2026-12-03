import base64
import hashlib
import io
import os
import random
import socket
import subprocess
import sys
import threading
import time
import webbrowser
from typing import Optional  # 明确类型声明，让编辑器和静态检查彻底闭嘴
from contextlib import asynccontextmanager

from sponsor import sponsor_router, set_config, SponsorConfig, SponsorMethod, TutorialLink


def find_available_port(default: int = 8042) -> int:
    """检测默认端口是否可用，不可用则随机 8000-8999"""
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
            s.bind(("127.0.0.1", default))
            return default
    except OSError:
        port = random.randint(8000, 8999)
        while port == default:
            port = random.randint(8000, 8999)
        print(f"[Port] 端口 {default} 被占用，随机使用 {port}")
        return port


def open_path(path: str):
    """跨平台用系统默认程序打开路径/URL（替代 Windows 专用的 os.startfile）"""
    # 规范化路径，避免混合分隔符（如 C:/Users/liuqi/.u2net）导致 ShellExecute 静默失败
    path = os.path.normpath(os.path.expanduser(path))
    try:
        if sys.platform == "win32":
            os.startfile(path)
        elif sys.platform == "darwin":
            subprocess.run(["open", path])
        else:
            subprocess.run(["xdg-open", path])
    except Exception as e:
        print(f"[Warn] 无法打开 {path}: {e}")

# 💡 强力注入国内 Hugging Face 镜像站，彻底解决大陆网络无法下载新模型的问题
os.environ["HF_ENDPOINT"] = "https://hf-mirror.com"
os.environ["ORT_LOGGING_LEVEL"] = "3"

import numpy as np
import uvicorn

from gpu_providers import CPU_EP, GpuUnavailableError, detect_providers, ensure_cuda_ldpath

# 在 import onnxruntime（detect_providers 内部惰性导入）之前，确保 nvidia 运行库目录
# 已进入 LD_LIBRARY_PATH；否则 cuDNN 9 的循环依赖会让 CUDA Provider 加载失败、回退 CPU。
# AMD ROCm / MIGraphX 变体没有 nvidia 目录，此调用直接返回、不会重启进程。
ensure_cuda_ldpath()
try:
    PROVIDERS = detect_providers()
except GpuUnavailableError as exc:
    print(f"[GPU] {exc}", flush=True)
    sys.exit(2)
_first_provider = PROVIDERS[0]
print(
    "[GPU] Provider: "
    + (_first_provider[0] if isinstance(_first_provider, (tuple, list)) else _first_provider),
    flush=True,
)
print(f"[GPU] Providers: {PROVIDERS}", flush=True)
from fastapi import FastAPI, File, Form, HTTPException, Request, UploadFile
from fastapi.responses import HTMLResponse, FileResponse
from PIL import Image
from product_export import compose_product, validate_product_settings
from rembg import new_session, remove
from processors.cloth_seg import ClothSegProcessor
from processors.sam_processor import MobileSAMProcessor
from security import SecurityMiddleware, security
from commerce import LicenseError, public_plan_catalog, resolve_entitlement
from license_config import OFFLINE_LICENSE_KEY_ID, OFFLINE_LICENSE_PUBLIC_KEY
from usage import UsageError, UsageLimitError, release_usage, reserve_usage, usage_snapshot

@asynccontextmanager
async def lifespan(_app):
    """Uvicorn 生命周期钩子（替代已弃用的 @app.on_event）。"""
    server_ready.set()
    print(f"[Server] 本机访问: http://127.0.0.1:{SERVER_PORT}", flush=True)
    if SERVER_HOST in ("0.0.0.0", ""):
        lan_ips = get_lan_ips()
        if lan_ips:
            for ip in lan_ips:
                print(f"[Server] 手机/局域网访问: http://{ip}:{SERVER_PORT}  （同一 WiFi 扫码即可）", flush=True)
        else:
            print("[Server] 未检测到局域网 IP，无法从手机访问", flush=True)
    else:
        print("[Server] 仅本机可访问。如需手机/局域网访问：uv run python main.py --lan  或  REMBG_HOST=0.0.0.0 uv run python main.py", flush=True)
    yield


app = FastAPI(lifespan=lifespan)
app.include_router(sponsor_router)


@app.middleware("http")
async def _rewrite_preview_path(request: Request, call_next):
    """云预览（Cloud Studio / CodeBuddy 预览）有时把本地地址拼进路径，
    例如 GET /127.0.0.1:8042 —— 应用并没有这个路由，会 404 空白页。
    把这类 `host:port` 形态的纯浏览路径重定向回首页，避免空白页。"""
    import re

    p = request.url.path
    if request.method in ("GET", "HEAD") and re.fullmatch(
        r"(\d{1,3}\.){3}\d{1,3}:\d+", p.lstrip("/")
    ):
        from starlette.responses import RedirectResponse

        return RedirectResponse("/")
    return await call_next(request)
set_config(SponsorConfig(
    methods=[
        SponsorMethod(name="微信支付", icon="💚", qr_image="wechatpay.png"),
        SponsorMethod(name="支付宝", icon="💙", qr_image="alipay.png"),
        SponsorMethod(name="爱发电", icon="🧡", url="https://ifdian.net/a/Goth_donghaitang"),
        SponsorMethod(name="B站", icon="📺", url="https://space.bilibili.com/603079076"),
    ],
    tutorials=[TutorialLink(title="B站主页", url="https://space.bilibili.com/603079076")],
    project_name="Rembg Studio",
    project_version="1.0.0",
    project_repo="https://github.com/lilyco-42/rembg-ui",
))


@app.get("/api/commercial/plans")
async def commercial_plans():
    """Expose the current pricing experiment without implying checkout support."""
    return {"status": "experiment", "plans": public_plan_catalog()}


def _request_entitlement(request: Request) -> dict:
    """Community local inference is unlimited; Pro keeps signed plans and quotas."""
    from edition_policy import current_edition, community_entitlement, require_trusted_cloud_billing
    if current_edition() == "community":
        return community_entitlement()
    try:
        require_trusted_cloud_billing()
    except RuntimeError as exc:
        raise HTTPException(status_code=503, detail=str(exc)) from exc
    try:
        return resolve_entitlement(
            request.headers.get("X-Rembg-License"),
            os.environ.get("REMBG_LICENSE_SECRET"),
            public_key=os.environ.get("REMBG_LICENSE_PUBLIC_KEY") or OFFLINE_LICENSE_PUBLIC_KEY,
            expected_key_id=os.environ.get("REMBG_LICENSE_KEY_ID") or OFFLINE_LICENSE_KEY_ID,
            device_hash=request.headers.get("X-Rembg-Device-Hash"),
        )
    except LicenseError as error:
        raise HTTPException(status_code=401, detail=str(error)) from error


def _usage_db_path() -> str:
    configured = os.environ.get("REMBG_USAGE_DB")
    if configured:
        return os.path.expanduser(configured)
    data_dir = os.environ.get("REMBG_DATA_DIR")
    if data_dir:
        return os.path.join(os.path.expanduser(data_dir), "usage.db")
    return os.path.join(os.path.expanduser("~"), ".rembg-studio", "usage.db")


def _usage_subject(request: Request, entitlement: dict) -> str:
    license_id = entitlement.get("license_id")
    if isinstance(license_id, str) and license_id:
        return f"license:{license_id}"
    # Do not persist a raw client header.  A local trial without a device
    # header intentionally gets one quota bucket per installation/database.
    device = request.headers.get("X-Rembg-Device-Hash") or "local-installation"
    digest = hashlib.sha256(device.encode("utf-8", "ignore")).hexdigest()
    return f"trial:{digest}"


def _reserve_inference(request: Request, entitlement: dict, operation: str):
    limit = entitlement.get("monthly_images")
    if limit is None:
        return None
    try:
        return reserve_usage(
            _usage_db_path(),
            _usage_subject(request, entitlement),
            1,
            int(limit),
            operation,
        )
    except UsageLimitError as error:
        snapshot = error.snapshot
        raise HTTPException(
            status_code=402,
            detail=(
                f"本期额度已用 {snapshot['used']}/{snapshot['limit']} 张，"
                f"剩余 {snapshot['remaining']} 张；请升级方案或等待下个周期"
            ),
        ) from error
    except UsageError as error:
        raise HTTPException(status_code=500, detail="本地用量账本不可用") from error
    except Exception as error:  # pragma: no cover - database/OS failures
        # Do not expose the local path or SQLite diagnostic to the client.
        raise HTTPException(status_code=500, detail="本地用量账本不可用") from error


def _release_inference(request: Request, entitlement: dict, reservation, operation: str) -> None:
    if not reservation or not entitlement:
        return
    try:
        release_usage(
            _usage_db_path(),
            _usage_subject(request, entitlement),
            1,
            f"{operation}:rollback",
            period=reservation["period"],
            limit=entitlement.get("monthly_images"),
        )
    except Exception as error:  # pragma: no cover - defensive cleanup path
        print(f"[Usage] 回滚失败: {error}")


@app.get("/api/commercial/entitlement")
async def commercial_entitlement(request: Request):
    """Resolve a private signed entitlement or the bounded public trial.

    The signing secret is server-side configuration. A GitHub Pages build never
    calls this endpoint and cannot mint a paid entitlement in the browser.
    """
    return _request_entitlement(request)


@app.get("/api/commercial/usage")
async def commercial_usage(request: Request):
    """Return the current local monthly quota for the supplied entitlement."""

    entitlement = _request_entitlement(request)
    try:
        usage = usage_snapshot(
            _usage_db_path(),
            _usage_subject(request, entitlement),
            limit=entitlement.get("monthly_images"),
        )
    except UsageError as error:
        raise HTTPException(status_code=500, detail="本地用量账本不可用") from error
    except Exception as error:  # pragma: no cover - database/OS failures
        raise HTTPException(status_code=500, detail="本地用量账本不可用") from error
    return {
        "status": entitlement.get("status"),
        "plan_id": entitlement.get("plan_id"),
        "label": entitlement.get("label"),
        "monthly_images": entitlement.get("monthly_images"),
        **{key: usage[key] for key in ("period", "used", "limit", "remaining", "updated_at")},
    }
# `--lan` 快捷开关：等价于 REMBG_HOST=0.0.0.0，供手机/局域网设备访问
if "--lan" in sys.argv:
    os.environ.setdefault("REMBG_HOST", "0.0.0.0")


def get_lan_ips() -> list:
    """尽力收集本机局域网 IPv4 地址（UDP「连接」只选路、不发任何数据包）"""
    ips: set = set()
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.connect(("8.8.8.8", 80))
            ips.add(s.getsockname()[0])
    except OSError:
        pass
    try:
        for addr in socket.gethostbyname_ex(socket.gethostname())[2]:
            ips.add(addr)
    except OSError:
        pass

    def _usable(ip: str) -> bool:
        if ip.count(".") != 3 or ip.startswith(("127.", "169.254.", "0.", "255.")):
            return False
        first = int(ip.split(".")[0])
        return 1 <= first <= 223

    return sorted(ip for ip in ips if _usable(ip))


SERVER_PORT = find_available_port()
# 监听地址：默认仅本机回环；移动端/局域网场景可用 REMBG_HOST=0.0.0.0（或 --lan）放开
SERVER_HOST = os.environ.get("REMBG_HOST", "127.0.0.1")
REQUIRE_GPU = os.environ.get("REMBG_REQUIRE_GPU") == "1"


# 安全中间件：校验 Host/Origin 必须是回环或私网地址，且所有写操作需携带
# 每次启动随机生成的 X-Rembg-Token（防 DNS rebinding / CSRF）。
# 前端页面与 API 同源，无需 CORS 放行；放开 CORS 反而会让任意网站读取
# 页面中的 token。
app.add_middleware(SecurityMiddleware, security_obj=security)

model_sessions = {}
session_lock = threading.Lock()
inference_lock = threading.Lock()
uvicorn_server = None
server_ready = threading.Event()

sam_processor: Optional[MobileSAMProcessor] = None
sam_temp_path: Optional[str] = None
sam_last_result: Optional[dict] = None
cloth_processor: Optional[ClothSegProcessor] = None

def _assert_model_session_on_gpu(model_name: str, session) -> None:
    """打印模型会话实际注册的 EP；GPU 优先严格模式拒绝只有 CPU 的会话。

    ORT 在 GPU EP 初始化失败时可能仍返回 InferenceSession，但 get_providers()
    只有 CPUExecutionProvider。启动探测已校验一次，模型加载后再校验一次，
    避免大型模型加载时悄悄退回 CPU 还被日志标成 GPU。
    """
    inner = getattr(session, "inner_session", None)
    try:
        names = list(inner.get_providers()) if inner is not None else []
    except Exception:
        names = []
    print(f"[GPU] 模型={model_name} 会话 EP={names}", flush=True)
    if not REQUIRE_GPU:
        return
    label = PROVIDERS[0]
    if isinstance(label, (tuple, list)):
        label = label[0]
    if label != CPU_EP and (not names or label not in names or names[0] == CPU_EP):
        raise RuntimeError(
            f"GPU 优先模式：模型 {model_name} 未注册 {label}（实际 {names}）"
        )


def get_model_session(model_name: str):
    """确保单例、平滑地载入并缓存 rembg 模型。

    GPU 优先：始终先用启动时探测到的 PROVIDERS 建会话；仅当该模型确实无法在
    GPU EP 上运行时，才单独降级到 CPU。不能调用不带 providers 的 new_session()：
    rembg 会按 ort.get_device() 再次尝试 CUDA，在无 N 卡机器上重新刷 ORT 错误。
    """
    with session_lock:
        if model_name not in model_sessions:
            print(f"[Rembg] 正在初始化/载入模型: {model_name}...", flush=True)
            try:
                session = new_session(model_name, providers=PROVIDERS)
            except Exception as exc:
                label = PROVIDERS[0]
                if isinstance(label, (tuple, list)):
                    label = label[0]
                if REQUIRE_GPU:
                    raise RuntimeError(
                        f"GPU 优先模式：模型 {model_name} 无法在 {label} 上运行，"
                        f"且 REMBG_REQUIRE_GPU=1 禁止 CPU 回退（{type(exc).__name__}: {exc}）",
                    ) from exc
                print(
                    f"[GPU] 模型 {model_name} 无法在 {label} 上运行"
                    f"（{type(exc).__name__}），仅该模型回退 CPU",
                    flush=True,
                )
                session = new_session(model_name, providers=[CPU_EP])
            _assert_model_session_on_gpu(model_name, session)
            model_sessions[model_name] = session
        return model_sessions[model_name]

@app.get("/api/network")
async def network_info():
    """返回本机访问地址，供前端生成「手机扫码连接」二维码"""
    lan_ips = get_lan_ips() if SERVER_HOST in ("0.0.0.0", "") else []
    return {
        "host": SERVER_HOST,
        "port": SERVER_PORT,
        "lan_ips": lan_ips,
        "lan_url": f"http://{lan_ips[0]}:{SERVER_PORT}" if lan_ips else None,
        "local_url": f"http://127.0.0.1:{SERVER_PORT}",
        "lan_enabled": bool(lan_ips),
    }


@app.get("/api/models")
async def list_models():
    """返回模型列表及本地安装状态"""
    from model_catalog import catalog, model_dir
    return {"model_dir": str(model_dir()), "models": catalog()}



# BYOM desktop download jobs; no model weights are shipped with the installer.
import uuid
from model_catalog import MODELS as BYOM_MODELS, install as install_byom
_model_download_jobs = {}
_model_download_guard = threading.Lock()

@app.post("/api/models/{model_name}/download")
async def download_model(model_name: str, request: Request):
    if request.headers.get("X-Rembg-Token") != security.token:
        raise HTTPException(403, "Forbidden")
    if model_name not in BYOM_MODELS:
        raise HTTPException(404, "Unknown model")
    if not BYOM_MODELS[model_name]["url"]:
        raise HTTPException(403, "License-gated model; import a licensed model manually")
    with _model_download_guard:
        for job_id, job in _model_download_jobs.items():
            if job["model"] == model_name and job["state"] == "running":
                return {"job_id": job_id, "state": "running"}
        job_id = uuid.uuid4().hex
        _model_download_jobs[job_id] = {"model": model_name, "state": "running"}
    def worker():
        try:
            def update_progress(received, total):
                with _model_download_guard:
                    _model_download_jobs[job_id].update(bytes_received=received, bytes_total=total)
            outcome = install_byom(model_name, progress=update_progress)
            state = {"state": "completed", "result": outcome}
        except Exception as exc:
            state = {"state": "failed", "error": str(exc)[:300]}
        with _model_download_guard:
            _model_download_jobs[job_id].update(state)
    threading.Thread(target=worker, daemon=True).start()
    return {"job_id": job_id, "state": "running"}

@app.get("/api/models/download/{job_id}")
async def download_model_status(job_id: str):
    with _model_download_guard:
        job = _model_download_jobs.get(job_id)
        if job is None:
            raise HTTPException(404, "Unknown job")
        return dict(job)

@app.get("/studio-ui/")
async def studio_ui_index():
    from pathlib import Path
    root=Path(sys._MEIPASS) if hasattr(sys,"_MEIPASS") else (Path(sys.executable).parent if getattr(sys,"frozen",False) else Path(__file__).resolve().parent)
    path=root/"frontend"/"studio-ui"/"index.html"
    if not path.is_file():raise HTTPException(503,"Studio UI not built; run npm run build in studio-ui")
    html=path.read_text(encoding="utf-8").replace("<head>","<head><meta name=\"rembg-token\" content=\""+security.token+"\">",1)
    return HTMLResponse(html,headers={"Cache-Control":"no-store"})

@app.get("/studio-ui/assets/{asset}")
async def studio_ui_asset(asset: str):
    from pathlib import Path
    if not (asset.endswith(".js") or asset.endswith(".css")) or "/" in asset or ".." in asset:
        raise HTTPException(404,"Unknown asset")
    root=Path(sys._MEIPASS) if hasattr(sys,"_MEIPASS") else (Path(sys.executable).parent if getattr(sys,"frozen",False) else Path(__file__).resolve().parent)
    path=root/"frontend"/"studio-ui"/"assets"/asset
    if not path.is_file():raise HTTPException(404,"Unknown asset")
    return FileResponse(path,media_type="text/css" if asset.endswith(".css") else "text/javascript")

@app.get("/vendor/bootstrap/bootstrap.min.css")
async def bootstrap_css():
    from pathlib import Path
    root = Path(sys._MEIPASS) if hasattr(sys, "_MEIPASS") else (Path(sys.executable).parent if getattr(sys, "frozen", False) else Path(__file__).resolve().parent)
    path = root / "frontend" / "vendor" / "bootstrap" / "bootstrap.min.css"
    if not path.exists():
        raise HTTPException(404, "Bootstrap CSS not bundled")
    return FileResponse(str(path), media_type="text/css")

@app.post("/api/open-model-dir")
async def open_model_dir():
    """用系统文件管理器打开模型目录"""
    model_dir = os.path.expanduser("~/.u2net")
    os.makedirs(model_dir, exist_ok=True)
    open_path(model_dir)
    return {"success": True, "path": model_dir}


@app.post("/api/remove-bg")
def remove_bg(
    request: Request,
    file: UploadFile = File(...),
    model_name: str = Form("u2netp"),
    alpha_matting: bool = Form(False),
    alpha_matting_fg: int = Form(240),
    alpha_matting_bg: int = Form(10),
    alpha_matting_erode: int = Form(10),
    post_process: bool = Form(False),
    only_mask: bool = Form(False),
    product_size: int = Form(0),
    product_margin: int = Form(10),
    product_background: str = Form("white"),
    product_format: str = Form("png"),
):
    entitlement = None
    reservation = None
    try:
        entitlement = _request_entitlement(request)
        batch_size_header = request.headers.get("X-Rembg-Batch-Size")
        if batch_size_header is not None:
            try:
                requested_batch = int(batch_size_header)
            except ValueError as exc:
                raise HTTPException(status_code=400, detail="批量数量标头无效") from exc
            if requested_batch < 1 or requested_batch > entitlement["max_batch_images"]:
                raise HTTPException(
                    status_code=402,
                    detail=f"当前方案每批最多 {entitlement['max_batch_images']} 张",
                )
        if product_size and only_mask:
            raise HTTPException(status_code=400, detail="商品图模式不支持仅输出遮罩")
        if product_size:
            try:
                validate_product_settings(product_size, product_margin, product_background, product_format)
            except ValueError as exc:
                raise HTTPException(status_code=400, detail=str(exc)) from exc
        input_data = file.file.read(25 * 1024 * 1024 + 1)
        if len(input_data) > 25 * 1024 * 1024:
            raise HTTPException(status_code=413, detail="单张图片不能超过 25 MB")
        if model_name not in KNOWN_MODELS:
            raise HTTPException(status_code=400, detail=f"未知模型: {model_name}")
        reservation = _reserve_inference(request, entitlement, f"remove-bg:{model_name}")
        # Serialize inference to avoid multiplying model memory across browser tabs.
        with inference_lock:
            session = get_model_session(model_name)
            print(f"[Rembg] 模型={model_name} alpha={alpha_matting} fg={alpha_matting_fg} bg={alpha_matting_bg} erode={alpha_matting_erode}")

            output_data = remove(
                input_data,
                session=session,
                alpha_matting=alpha_matting,
                alpha_matting_foreground_threshold=alpha_matting_fg,
                alpha_matting_background_threshold=alpha_matting_bg,
                alpha_matting_erode_size=alpha_matting_erode,
                post_process_mask=post_process,
                only_mask=only_mask,
            )

        # 统一输出格式为二进制 bytes
        if isinstance(output_data, Image.Image):
            img_byte_arr = io.BytesIO()
            output_data.save(img_byte_arr, format="PNG")
            final_bytes = img_byte_arr.getvalue()
        elif isinstance(output_data, np.ndarray):
            img = Image.fromarray(output_data)
            img_byte_arr = io.BytesIO()
            img.save(img_byte_arr, format="PNG")
            final_bytes = img_byte_arr.getvalue()
        else:
            final_bytes = output_data

        mime = "png"
        if product_size:
            try:
                final_bytes = compose_product(final_bytes, product_size, product_margin, product_background, product_format)
            except ValueError as exc:
                raise HTTPException(status_code=400, detail=str(exc)) from exc
            mime = product_format
        base64_encoded = base64.b64encode(final_bytes).decode("utf-8")
        return {
            "success": True,
            "image": f"data:image/{mime};base64,{base64_encoded}",
        }
    except HTTPException:
        _release_inference(request, entitlement, reservation, f"remove-bg:{model_name}")
        raise
    except Exception as e:
        _release_inference(request, entitlement, reservation, f"remove-bg:{model_name}")
        print(f"[Error] 处理失败: {str(e)}")
        raise HTTPException(status_code=500, detail=str(e))


TEMP_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "temp")
os.makedirs(TEMP_DIR, exist_ok=True)

KNOWN_MODELS = {
    "bria-rmbg", "birefnet-general", "birefnet-massive", "birefnet-portrait",
    "u2net_human_seg", "isnet-anime", "birefnet-general-lite", "u2net",
    "u2netp", "silueta", "isnet-general-use", "u2net_cloth_seg",
    "birefnet-dis", "birefnet-hrsod", "birefnet-cod", "sam",
}


def _safe_ext(filename: str) -> str:
    """从上传文件名中提取安全的图片扩展名（防止路径穿越）。"""
    ext = os.path.splitext(filename or "image.png")[1]
    if not ext or "/" in ext or "\\" in ext or ".." in ext or len(ext) > 10:
        return ".png"
    return ext


def _get_sam() -> MobileSAMProcessor:
    global sam_processor
    if sam_processor is None:
        print("[SAM] 初始化 SAM-B 模型...")
        sam_processor = MobileSAMProcessor()
    return sam_processor


@app.post("/api/sam/load-image")
async def sam_load_image(file: UploadFile = File(...)):
    global sam_temp_path
    try:
        content = await file.read()
        ext = _safe_ext(file.filename)
        sam_temp_path = os.path.join(TEMP_DIR, f"sam_input{ext}")
        with open(sam_temp_path, "wb") as f:
            f.write(content)

        proc = _get_sam()
        proc.load_image(sam_temp_path)
        w, h = proc._orig_size
        print(f"[SAM] 图片已加载: {w}x{h}")
        return {"success": True, "width": w, "height": h}
    except Exception as e:
        print(f"[SAM Error] 加载失败: {e}")
        raise HTTPException(status_code=500, detail=str(e))


@app.post("/api/sam/segment")
async def sam_segment(request: Request, points_json: str = Form(...)):
    global sam_temp_path, sam_last_result
    entitlement = None
    reservation = None
    if not sam_temp_path or not os.path.exists(sam_temp_path):
        raise HTTPException(status_code=400, detail="请先加载图片")
    try:
        import json
        points_data = json.loads(points_json)
        pts = [(p["x"], p["y"]) for p in points_data]
        labels = [p["label"] for p in points_data]  # 1=前景, 0=背景

        entitlement = _request_entitlement(request)
        reservation = _reserve_inference(request, entitlement, "sam-segment")
        proc = _get_sam()
        result = proc.segment_with_points(pts, labels)
        orig = Image.open(sam_temp_path)
        candidates = []
        for c in result.candidates:
            rgba = proc.apply_mask(orig, c.mask)
            buf = io.BytesIO()
            rgba.save(buf, format="PNG")
            b64 = base64.b64encode(buf.getvalue()).decode("utf-8")
            candidates.append({
                "label": c.label,
                "score": round(c.score, 3),
                "area_pct": round(c.area_pct, 1),
                "image": f"data:image/png;base64,{b64}",
            })
        sam_last_result = {
            "orig_size": proc._orig_size,
            "candidates": result.candidates,
        }
        return {"success": True, "candidates": candidates}
    except HTTPException:
        if reservation:
            _release_inference(request, entitlement, reservation, "sam-segment")
        raise
    except Exception as e:
        if reservation:
            _release_inference(request, entitlement, reservation, "sam-segment")
        print(f"[SAM Error] 分割失败: {e}")
        raise HTTPException(status_code=500, detail=str(e))


@app.post("/api/sam/segment-box")
async def sam_segment_box(request: Request, x1: int = Form(...), y1: int = Form(...), x2: int = Form(...), y2: int = Form(...)):
    global sam_temp_path, sam_last_result
    entitlement = None
    reservation = None
    if not sam_temp_path or not os.path.exists(sam_temp_path):
        raise HTTPException(status_code=400, detail="请先加载图片")
    try:
        entitlement = _request_entitlement(request)
        reservation = _reserve_inference(request, entitlement, "sam-segment-box")
        proc = _get_sam()
        result = proc.segment_with_prompts(boxes=[(x1, y1, x2, y2)])
        orig = Image.open(sam_temp_path)
        candidates = []
        for c in result.candidates:
            rgba = proc.apply_mask(orig, c.mask)
            buf = io.BytesIO()
            rgba.save(buf, format="PNG")
            b64 = base64.b64encode(buf.getvalue()).decode("utf-8")
            candidates.append({
                "label": c.label,
                "score": round(c.score, 3),
                "area_pct": round(c.area_pct, 1),
                "image": f"data:image/png;base64,{b64}",
            })
        sam_last_result = {
            "orig_size": proc._orig_size,
            "candidates": result.candidates,
        }
        return {"success": True, "candidates": candidates}
    except HTTPException:
        if reservation:
            _release_inference(request, entitlement, reservation, "sam-segment-box")
        raise
    except Exception as e:
        if reservation:
            _release_inference(request, entitlement, reservation, "sam-segment-box")
        print(f"[SAM Error] 框选分割失败: {e}")
        raise HTTPException(status_code=500, detail=str(e))


@app.post("/api/sam/auto-segment")
async def sam_auto_segment(request: Request):
    global sam_temp_path, sam_last_result
    entitlement = None
    reservation = None
    if not sam_temp_path or not os.path.exists(sam_temp_path):
        raise HTTPException(status_code=400, detail="请先加载图片")
    try:
        entitlement = _request_entitlement(request)
        reservation = _reserve_inference(request, entitlement, "sam-auto-segment")
        proc = _get_sam()
        result = proc.auto_segment(sam_temp_path)
        orig = Image.open(sam_temp_path)
        candidates = []
        for c in result.candidates:
            rgba = proc.apply_mask(orig, c.mask)
            buf = io.BytesIO()
            rgba.save(buf, format="PNG")
            b64 = base64.b64encode(buf.getvalue()).decode("utf-8")
            candidates.append({
                "label": c.label,
                "score": c.score,
                "area_pct": c.area_pct,
                "image": f"data:image/png;base64,{b64}",
            })
        sam_last_result = {
            "orig_size": proc._orig_size,
            "candidates": result.candidates,
        }
        return {"success": True, "candidates": candidates}
    except HTTPException:
        if reservation:
            _release_inference(request, entitlement, reservation, "sam-auto-segment")
        raise
    except Exception as e:
        if reservation:
            _release_inference(request, entitlement, reservation, "sam-auto-segment")
        print(f"[SAM Error] 自动分割失败: {e}")
        raise HTTPException(status_code=500, detail=str(e))


def _get_cloth() -> ClothSegProcessor:
    global cloth_processor
    if cloth_processor is None:
        print("[Cloth] 初始化 u2net_cloth_seg...")
        cloth_processor = ClothSegProcessor(session=get_model_session("u2net_cloth_seg"))
    return cloth_processor


@app.post("/api/cloth-seg")
async def cloth_seg(request: Request, file: UploadFile = File(...)):
    """服装分层：上装 / 下装 / 全身，方便动漫差分图。"""
    entitlement = None
    reservation = None
    try:
        content = await file.read()
        if not content:
            raise HTTPException(status_code=400, detail="空文件")
        try:
            img = Image.open(io.BytesIO(content))
            img.load()
        except Exception:
            raise HTTPException(status_code=400, detail="无法解析图片")
        entitlement = _request_entitlement(request)
        reservation = _reserve_inference(request, entitlement, "cloth-seg")
        layers = _get_cloth().segment_image(img)
        out = []
        for cat, img in layers.items():
            buf = io.BytesIO()
            img.save(buf, format="PNG")
            b64 = base64.b64encode(buf.getvalue()).decode("utf-8")
            out.append({
                "label": cat,
                "image": f"data:image/png;base64,{b64}",
            })
        return {"success": True, "layers": out}
    except HTTPException:
        if reservation:
            _release_inference(request, entitlement, reservation, "cloth-seg")
        raise
    except Exception as e:
        if reservation:
            _release_inference(request, entitlement, reservation, "cloth-seg")
        print(f"[Cloth Error] {e}")
        raise HTTPException(status_code=500, detail=str(e))


@app.get("/vendor/ort/{asset_name}")
async def webgpu_runtime_asset(asset_name: str):
    """Serve pinned, local ORT WebGPU assets; do not rely on external CDN."""
    from pathlib import Path
    allowed = {"ort.webgpu.min.mjs", "ort-wasm-simd-threaded.jsep.mjs", "ort-wasm-simd-threaded.jsep.wasm"}
    if asset_name not in allowed:
        raise HTTPException(404, "Unknown runtime asset")
    root = Path(__file__).resolve().parent
    if hasattr(sys, "_MEIPASS"):
        root = Path(sys._MEIPASS)
    elif getattr(sys, "frozen", False):
        root = Path(sys.executable).parent
    path = root / "frontend" / "vendor" / "ort" / asset_name
    if not path.is_file():
        raise HTTPException(503, "Missing local WebGPU runtime; run scripts/install_webgpu_runtime.py")
    mime = "application/wasm" if asset_name.endswith(".wasm") else "text/javascript"
    return FileResponse(str(path), media_type=mime, headers={"Cache-Control": "public, max-age=86400"})


@app.get("/webgpu-infer.mjs")
async def webgpu_worker_script():
    """Serve the same-origin WebGPU Worker used by the desktop browser UI."""
    from pathlib import Path
    folder = Path(__file__).resolve().parent
    if hasattr(sys, "_MEIPASS"):
        folder = Path(sys._MEIPASS)
    elif getattr(sys, "frozen", False):
        folder = Path(sys.executable).parent
    target = folder / "frontend" / "webgpu-infer.mjs"
    if not target.is_file():
        raise HTTPException(404, "WebGPU Worker is not bundled")
    return FileResponse(str(target), media_type="text/javascript", headers={"Cache-Control": "no-store"})


@app.get("/api/webgpu/u2netp-model")
async def webgpu_u2netp_model(request: Request):
    """Read an existing local U2Netp weight file; do not redistribute weights.
    An auth header is required, including for access on local/LAN networks.
    """
    from pathlib import Path
    if request.headers.get("X-Rembg-Token") != security.token:
        raise HTTPException(403, "Forbidden")
    # Local browser inference is unlimited in Community but never an implicit
    # paid Pro entitlement. Do not use a frontend flag as billing authority.
    from edition_policy import allow_local_webgpu
    if not allow_local_webgpu():
        raise HTTPException(403, "Local WebGPU is disabled for this edition or experiment")
    path = Path.home() / ".u2net" / "u2netp-webgpu.onnx"
    if not path.is_file():
        raise HTTPException(404, "Missing WebGPU-converted model. Run: uv run --no-project --with onnx python scripts/prepare_webgpu_model.py")
    return FileResponse(str(path), media_type="application/octet-stream", headers={"Cache-Control": "no-store"})


@app.get("/", response_class=HTMLResponse)
async def read_index():
    if hasattr(sys, "_MEIPASS"):
        base_path = sys._MEIPASS
    elif getattr(sys, "frozen", False):
        exe_dir = os.path.dirname(sys.executable)
        if os.path.exists(os.path.join(exe_dir, "frontend", "index.html")):
            base_path = exe_dir
        else:
            base_path = os.path.dirname(sys.executable)
    else:
        base_path = os.path.dirname(os.path.abspath(__file__))

    html_path = os.path.join(base_path, "frontend", "index.html")

    try:
        with open(html_path, "r", encoding="utf-8") as f:
            content = f.read()
        # 注入本次启动的安全 token，前端 JS 读取后附加到写请求头
        meta = f'<meta name="rembg-token" content="{security.token}">'
        content = content.replace("<head>", f"<head>\n    {meta}", 1)
        # 禁止缓存：确保每次启动都加载最新的前端页面，避免 WebView2 展示旧版本
        return HTMLResponse(
            content=content,
            headers={"Cache-Control": "no-store, no-cache, must-revalidate"},
        )
    except FileNotFoundError:
        raise HTTPException(
            status_code=404,
            detail="前端资源文件丢失，请检查 frontend/index.html 是否打包在内",
        )



def run_server():
    """在子线程中安全运行 Uvicorn"""
    global uvicorn_server
    config = uvicorn.Config(app, host=SERVER_HOST, port=SERVER_PORT, log_level="warning")
    uvicorn_server = uvicorn.Server(config)
    uvicorn_server.run()


def _open_browser_when_ready():
    """服务就绪后自动打开浏览器访问本地 API"""
    server_ready.wait(timeout=60)
    url = f"http://127.0.0.1:{SERVER_PORT}"
    print(f"[UI] 服务已就绪，自动打开: {url}", flush=True)
    webbrowser.open(url)


if __name__ == "__main__":
    # 1. 后端丢给子线程启动
    server_thread = threading.Thread(target=run_server)
    server_thread.daemon = True
    server_thread.start()

    # 2. 自动打开浏览器访问对应端口（不打包任何原生窗口 / pywebview）
    threading.Thread(target=_open_browser_when_ready, daemon=True).start()

    # 3. 主线程保持存活，Ctrl+C 退出
    try:
        while True:
            time.sleep(3600)
    except KeyboardInterrupt:
        print("[Server] 正在退出...")
        if uvicorn_server:
            uvicorn_server.should_exit = True
