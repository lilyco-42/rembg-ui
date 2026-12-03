#!/usr/bin/env bash
# Linux / AMD ROCm 源码启动：强制 MIGraphX GPU 加速，GPU 优先且不静默回退 CPU。
# 用法：bash scripts/run-rocm.sh [--lan]
set -euo pipefail
cd "$(dirname "$0")/.."

# onnxruntime-gpu(CUDA) 与 onnxruntime-migraphx(ROCm) 共享 onnxruntime/capi，
# 必须排除前者；--no-sync 防止 uv run 再把 CUDA 版同步回来。
if [[ ! -e /dev/kfd || -z "$(ls /dev/dri/renderD* 2>/dev/null)" ]]; then
  echo "错误：未检测到 ROCm GPU（/dev/kfd 或 /dev/dri/renderD* 缺失）。" >&2
  exit 1
fi
if [[ ! -e /opt/rocm/lib/libmigraphx_c.so.3 ]]; then
  echo "错误：缺少 ROCm MIGraphX 用户态（/opt/rocm/lib/libmigraphx_c.so.3）。" >&2
  echo "Arch/CachyOS: sudo pacman -S --needed rocm-hip-sdk migraphx rocminfo" >&2
  exit 1
fi
uv sync --frozen --extra amd --no-install-package onnxruntime-gpu
# ORT 1.27.1 的 MIGraphX EP 会无条件打印一条
# "[MIGraphX EP] MIGraphX ENV Override Variables Set:" 警告（上游日志，非错误）。
# 这里仍清空所有 MIGRAPHX_* 环境变量，避免它们意外覆盖精度 / 缓存路径配置。
while IFS= read -r _var; do
  unset "$_var"
done < <(compgen -e | grep "^MIGRAPHX_" || true)
export REMBG_FORCE_PROVIDER=MIGraphXExecutionProvider
export REMBG_REQUIRE_GPU=1
exec uv run --no-sync python main.py "$@"
