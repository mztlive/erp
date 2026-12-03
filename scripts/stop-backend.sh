#!/usr/bin/env bash
# 默认停止 web-api。--for-reset 排空本工作区的开发 API 和 Worker。
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BACKEND_DIR="$(cd "${SCRIPT_DIR}/../backend" && pwd)"
# 与 restart-backend.sh 同源：产物目录以 cargo metadata 为准，避免误杀其他同名进程。
TARGET_DIR="$(cd "${BACKEND_DIR}" && cargo metadata --format-version 1 --no-deps 2>/dev/null | python3 -B -c 'import json,sys; print(json.load(sys.stdin).get("target_directory", ""))' 2>/dev/null || true)"
if [[ -z "${TARGET_DIR}" ]]; then
    if [[ "${1:-}" == "--for-reset" ]]; then
        echo "无法识别开发后端的构建目录，已中止重置。" >&2
        exit 1
    fi
    TARGET_DIR="${BACKEND_DIR}/target"
fi
WEB_API_BIN="${TARGET_DIR}/debug/web-api"

if [[ "${1:-}" == "--for-reset" ]]; then
    escape_ere() { sed 's/[][(){}.^$*+?|\\]/\\&/g' <<<"$1"; }

    api_bin="$(escape_ere "${WEB_API_BIN}")"
    worker_bin="$(escape_ere "${TARGET_DIR}/debug/erp-worker")"
    api_config="$(escape_ere "${BACKEND_DIR}/config.toml")"
    worker_config="$(escape_ere "${BACKEND_DIR}/config.worker.local.toml")"
    backend_cwd="$(cd "${BACKEND_DIR}" && pwd -P)"
    find_processes() {
        local status=0
        pgrep -fx -- "$1" || status=$?
        if (( status > 1 )); then
            echo "无法检查开发 API 和 Worker 进程，已中止重置。" >&2
            return "${status}"
        fi
    }

    find_dev_writers() {
        local bare_pids pid cwd
        # 只匹配开发配置。隔离运行器使用自己的配置和数据库。
        find_processes "(${api_bin} --config-path( |=)${api_config}|${worker_bin} --config-path( |=)(${api_config}|${worker_config}))" || return
        # 无参进程从工作目录加载 config.toml。多个工作区可能共用同一构建目录。
        bare_pids="$(find_processes "(${api_bin}|${worker_bin})")" || return
        for pid in ${bare_pids}; do
            if ! cwd="$(lsof -a -p "${pid}" -d cwd -Fn)"; then
                echo "无法核对开发进程的工作目录，已中止重置。" >&2
                return 1
            fi
            if grep -Fxq "n${backend_cwd}" <<<"${cwd}"; then
                printf '%s\n' "${pid}"
            fi
        done
    }

    pids="$(find_dev_writers)"
    if [[ -n "${pids}" ]]; then
        echo "排空开发 API 和 Worker: ${pids}"
        kill -TERM ${pids} 2>/dev/null || true
        for _ in $(seq 1 65); do
            pids="$(find_dev_writers)"
            [[ -n "${pids}" ]] || break
            sleep 1
        done
    fi
    pids="$(find_dev_writers)"
    if [[ -n "${pids}" ]]; then
        echo "开发 API 或 Worker 尚未退出，已中止重置。" >&2
        exit 1
    fi
    exit 0
fi

PIDS="$(pgrep -f "${WEB_API_BIN}" || true)"
if [[ -z "${PIDS}" ]]; then
    echo "web-api 未在运行"
    exit 0
fi
echo "停止 web-api: ${PIDS}"
kill ${PIDS}
for _ in $(seq 1 15); do
    if ! pgrep -f "${WEB_API_BIN}" >/dev/null 2>&1; then
        echo "web-api 已停止"
        exit 0
    fi
    sleep 1
done
echo "强制终止 web-api"
pkill -9 -f "${WEB_API_BIN}" || true
