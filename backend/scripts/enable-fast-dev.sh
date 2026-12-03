#!/usr/bin/env bash
# 本地开发编译加速配置脚本（全部写入 .gitignore 忽略的本地文件，不影响 Docker / CI / stable 默认构建）。
# 用法:
#   bash backend/scripts/enable-fast-dev.sh               # 启用隔离 target-dir + nightly/Cranelift/-Zthreads=8/workspace feature 统一
#   bash backend/scripts/enable-fast-dev.sh --stable      # 仅启用仓库专属隔离 target-dir，保持 stable 工具链
#   bash backend/scripts/enable-fast-dev.sh --disable     # 清理本地 nightly 工具链与加速配置
#   bash backend/scripts/enable-fast-dev.sh --status      # 查看当前本地工具链与 target-dir 状态
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPO_ROOT="$(cd "${BACKEND_DIR}/.." && pwd)"

LOCAL_CARGO_DIR="${REPO_ROOT}/.cargo"
LOCAL_CARGO_CONFIG="${LOCAL_CARGO_DIR}/config.toml"
LOCAL_TOOLCHAIN="${BACKEND_DIR}/rust-toolchain.toml"

DEFAULT_TARGET_DIR="/Volumes/Kingston/rust-build-target/erp-backend"
if [[ ! -d "/Volumes/Kingston" ]]; then
    DEFAULT_TARGET_DIR="${BACKEND_DIR}/target/erp-backend"
fi
TARGET_DIR="${ERP_CARGO_TARGET_DIR:-${DEFAULT_TARGET_DIR}}"

MODE="nightly"
case "${1:-}" in
    ""|"--nightly")
        MODE="nightly"
        ;;
    "--stable")
        MODE="stable"
        ;;
    "--disable")
        MODE="disable"
        ;;
    "--status")
        MODE="status"
        ;;
    "--help"|"-h")
        sed -n '2,8p' "$0" | sed 's/^# \?//'
        exit 0
        ;;
    *)
        echo "未知参数: ${1}" >&2
        exit 1
        ;;
esac

if [[ "${MODE}" == "status" ]]; then
    echo "仓库根目录配置 (${LOCAL_CARGO_CONFIG}):"
    if [[ -f "${LOCAL_CARGO_CONFIG}" ]]; then
        sed 's/^/  /' "${LOCAL_CARGO_CONFIG}"
    else
        echo "  (未配置)"
    fi
    echo "后端工具链覆盖 (${LOCAL_TOOLCHAIN}):"
    if [[ -f "${LOCAL_TOOLCHAIN}" ]]; then
        sed 's/^/  /' "${LOCAL_TOOLCHAIN}"
    else
        echo "  (未配置，使用系统默认)"
    fi
    echo "当前生效 target_directory:"
    (cd "${BACKEND_DIR}" && cargo metadata --format-version 1 --no-deps | python3 -c 'import json,sys; print("  " + json.load(sys.stdin)["target_directory"])')
    exit 0
fi

if [[ "${MODE}" == "disable" ]]; then
    rm -f "${LOCAL_TOOLCHAIN}" "${LOCAL_CARGO_CONFIG}"
    rmdir "${LOCAL_CARGO_DIR}" 2>/dev/null || true
    echo "已移除本地快速开发配置与工具链覆盖。"
    exit 0
fi

mkdir -p "${LOCAL_CARGO_DIR}" "${TARGET_DIR}"

if [[ "${MODE}" == "stable" ]]; then
    rm -f "${LOCAL_TOOLCHAIN}"
    cat > "${LOCAL_CARGO_CONFIG}" <<EOF
# 由 backend/scripts/enable-fast-dev.sh --stable 生成（已 gitignore）
[build]
target-dir = "${TARGET_DIR}"
EOF
    echo "已启用仓库专属隔离 target-dir (stable): ${TARGET_DIR}"
    exit 0
fi

if ! rustup toolchain list | grep -q '^nightly'; then
    echo "错误: 未检测到 nightly 工具链，请先安装或改用 --stable。" >&2
    exit 1
fi
if ! rustup component list --toolchain nightly --installed | grep -q '^rustc-codegen-cranelift'; then
    echo "错误: nightly 工具链缺少 rustc-codegen-cranelift 组件，请执行: rustup component add --toolchain nightly rustc-codegen-cranelift" >&2
    exit 1
fi

cat > "${LOCAL_TOOLCHAIN}" <<'EOF'
# 由 backend/scripts/enable-fast-dev.sh 生成（已 gitignore）
[toolchain]
channel = "nightly"
EOF

cat > "${LOCAL_CARGO_CONFIG}" <<EOF
# 由 backend/scripts/enable-fast-dev.sh 生成（已 gitignore）
[unstable]
codegen-backend = true
feature-unification = true

[resolver]
feature-unification = "workspace"

[build]
target-dir = "${TARGET_DIR}"
rustflags = ["-Zthreads=8"]

[profile.dev]
codegen-backend = "cranelift"

[profile.dev.package."*"]
codegen-backend = "llvm"

# Cranelift 在 macOS ARM64 上无法正常展开 panic，导致 catch_unwind / spawn panic 单测中止；测试保持 LLVM。
[profile.test]
codegen-backend = "llvm"
EOF

echo "已启用本地快速开发配置 (nightly + Cranelift + -Zthreads=8 + workspace feature-unification)"
echo "隔离 target-dir: ${TARGET_DIR}"
