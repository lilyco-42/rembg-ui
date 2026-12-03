"""Server-owned edition flags. Client parameters never grant paid entitlements."""
import os

def current_edition():
    value = os.environ.get("REMBG_EDITION", "pro").strip().lower()
    if value not in ("community", "pro"):
        raise ValueError("REMBG_EDITION must be community or pro")
    return value

def allow_local_webgpu():
    # Local inference is free for Community; Pro has no metered browser path.
    return current_edition() == "community" and os.environ.get("REMBG_ENABLE_WEBGPU_EXPERIMENT") == "1"

def community_entitlement():
    """Explicit unlimited local entitlement, not a paid or signed license."""
    return {
        "status": "active",
        "plan_id": "community",
        "label": "Community (free local)",
        "monthly_images": None,
        "max_batch_images": 10,
    }

def require_trusted_cloud_billing():
    """Fail closed for hosted paid inference until a trusted server ledger exists.

    Local SQLite usage and browser-reported usage are not trusted cloud billing.
    This flag is intended for production deployments; it never creates privileges.
    """
    if current_edition() == "pro" and os.environ.get("REMBG_HOSTED_PAID_MODE") == "1":
        raise RuntimeError("Hosted Pro billing is not configured; paid inference is disabled")

def require_commercial_license():
    """Pro 商用部署的许可护栏开关（默认关闭，不破坏既有流程）。

    仅当 REMBG_REQUIRE_COMMERCIAL_LICENSE=1 且当前为 pro 版时，推理入口才强制
    只允许 model_licenses 白名单内的模型；社区版本地推理不受此限制（免费无限）。
    """
    return (
        current_edition() == "pro"
        and os.environ.get("REMBG_REQUIRE_COMMERCIAL_LICENSE") == "1"
    )
