"""模型权重商用许可白名单（A 路线：商用化护栏，默认 gated）。

引擎层（ONNX Runtime / rembg）许可证干净（MIT / Apache-2.0），真正限制商用的是
「模型权重」的许可。本表按 2026-11-12 核实的上游许可，对 rembg 内置 16 个模型做
「白名单制」判定：只有已确认可商用的模型才放行；其余（非商用 / 未声明 / 需另行
核实的厂商条款）一律不放行（fail closed）。

依据与来源见 docs/ACCELERATION_COMMERCIAL.zh-CN.md。
"""
from __future__ import annotations

# SPDX / 事实来源（GitHub /license 与 HuggingFace cardData.license 实检）：
#  xuebinqin/U-2-Net      -> Apache-2.0
#  ZhengPeng7/BiRefNet    -> MIT
#  briaai/RMBG-2.0 / 1.4  -> 非商用（other / CC BY-NC），需购买商业授权
#  sky-2000/IS-Net        -> 未声明 license（GitHub /license key=null）
#  Ultralytics SAM (sam)  -> 需单独核实 AGPL / 企业条款，不默认放行
_U2NET = {
    "license": "Apache-2.0",
    "source": "xuebinqin/U-2-Net",
    "url": "https://github.com/xuebinqin/U-2-Net",
    "commercial_safe": True,
}
_BIREFNET = {
    "license": "MIT",
    "source": "ZhengPeng7/BiRefNet",
    "url": "https://github.com/ZhengPeng7/BiRefNet",
    "commercial_safe": True,
}

LICENSES = {
    "u2netp": dict(_U2NET, model="u2netp"),
    "u2net": dict(_U2NET, model="u2net"),
    "u2net_human_seg": dict(_U2NET, model="u2net_human_seg"),
    "u2net_cloth_seg": dict(_U2NET, model="u2net_cloth_seg"),
    "silueta": dict(_U2NET, model="silueta"),
    "birefnet-general": dict(_BIREFNET, model="birefnet-general"),
    "birefnet-massive": dict(_BIREFNET, model="birefnet-massive"),
    "birefnet-portrait": dict(_BIREFNET, model="birefnet-portrait"),
    "birefnet-general-lite": dict(_BIREFNET, model="birefnet-general-lite"),
    "birefnet-dis": dict(_BIREFNET, model="birefnet-dis"),
    "birefnet-hrsod": dict(_BIREFNET, model="birefnet-hrsod"),
    "birefnet-cod": dict(_BIREFNET, model="birefnet-cod"),
    "isnet-anime": {
        "license": "UNDECLARED", "source": "sky-2000/IS-Net",
        "url": "https://github.com/sky-2000/IS-Net",
        "commercial_safe": False, "model": "isnet-anime",
    },
    "isnet-general-use": {
        "license": "UNDECLARED", "source": "sky-2000/IS-Net",
        "url": "https://github.com/sky-2000/IS-Net",
        "commercial_safe": False, "model": "isnet-general-use",
    },
    "bria-rmbg": {
        "license": "CC-BY-NC-4.0 / other (non-commercial)", "source": "briaai/RMBG-2.0",
        "url": "https://huggingface.co/briaai/RMBG-2.0",
        "commercial_safe": False, "model": "bria-rmbg",
    },
    "sam": {
        "license": "VERIFY-REQUIRED (Ultralytics SAM)", "source": "ultralytics SAM / MobileSAM",
        "url": "https://github.com/ultralytics/ultralytics",
        "commercial_safe": False, "model": "sam",
    },
}

# 白名单制：仅 5 个 U-2-Net + 7 个 BiRefNet = 12 个已核实可商用模型。
COMMERCIAL_SAFE_MODELS = frozenset(k for k, v in LICENSES.items() if v["commercial_safe"])


def license_info(model_name: str) -> dict:
    """返回模型许可信息；未知模型返回保守的「UNKNOWN / 不可商用」。"""
    return dict(LICENSES.get(model_name, {
        "license": "UNKNOWN", "source": "unknown", "url": "",
        "commercial_safe": False, "model": model_name,
    }))


def is_commercial_safe(model_name: str) -> bool:
    """白名单制：只有已核实可商用的模型返回 True，其余一律 False。"""
    return model_name in COMMERCIAL_SAFE_MODELS


def commercial_safe_models() -> list:
    return sorted(COMMERCIAL_SAFE_MODELS)
