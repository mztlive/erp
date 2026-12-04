#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

touch "${HOME}/.bashrc"
sed -i '/case \$- in/,/esac/d' "${HOME}/.bashrc" 2>/dev/null || true
grep -qxF 'export PATH="$HOME/.local/bin:$PATH"' "${HOME}/.bashrc" || echo 'export PATH="$HOME/.local/bin:$PATH"' >> "${HOME}/.bashrc"
grep -qxF 'export CARGO_NET_RETRY=10' "${HOME}/.bashrc" || echo 'export CARGO_NET_RETRY=10' >> "${HOME}/.bashrc"
export PATH="${HOME}/.local/bin:${PATH}"
export CARGO_NET_RETRY=10

if ! command -v pdftoppm >/dev/null 2>&1 && command -v apt-get >/dev/null 2>&1; then
    APT_PREFIX=()
    if [[ "$(id -u)" -ne 0 ]] && command -v sudo >/dev/null 2>&1; then
        APT_PREFIX=(sudo)
    fi
    "${APT_PREFIX[@]}" env DEBIAN_FRONTEND=noninteractive apt-get update
    "${APT_PREFIX[@]}" env DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends poppler-utils
fi

if ! command -v helm >/dev/null 2>&1 || [[ "$(helm version --template '{{.Version}}' 2>/dev/null || true)" != v4.* ]]; then
    if [[ "$(uname -s)" == "Linux" ]]; then
        arch="$(uname -m)"
        case "${arch}" in
            x86_64) helm_arch="amd64" ;;
            aarch64|arm64) helm_arch="arm64" ;;
            *) echo "Unsupported Linux architecture for Helm: ${arch}" >&2; exit 1 ;;
        esac
        mkdir -p "${HOME}/.local/bin"
        tmpdir="$(mktemp -d)"
        trap 'rm -rf "${tmpdir}"' EXIT
        curl -fsSL "https://get.helm.sh/helm-v4.1.3-linux-${helm_arch}.tar.gz" | tar -xz -C "${tmpdir}"
        install -m 0755 "${tmpdir}/linux-${helm_arch}/helm" "${HOME}/.local/bin/helm"
        rm -rf "${tmpdir}"
        trap - EXIT
    fi
fi

(cd "${REPO_ROOT}/backend" && CARGO_NET_RETRY=10 cargo fetch --locked)
(cd "${REPO_ROOT}/erp-client" && npm ci --include=optional)
(cd "${REPO_ROOT}/e2e" && npm ci && npx playwright install chromium)
