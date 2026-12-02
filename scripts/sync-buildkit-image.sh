#!/usr/bin/env bash
# 同步 BuildKit 基础镜像（委托 sync-erp-images.sh --buildkit）。
# 升级时可指定源版本：BUILDKIT_SOURCE_REF='sha256:...' bash sync-buildkit-image.sh
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
exec bash "$SCRIPT_DIR/sync-erp-images.sh" --buildkit
