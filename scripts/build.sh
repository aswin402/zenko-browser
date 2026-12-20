#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_DIR="${ROOT_DIR}/target"

export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
DRIVER="${ZENKO_CARGO_DRIVER:-auto}"

if [[ "${DRIVER}" == "forge" ]]; then
  CARGO_BIN="forge"
elif [[ "${DRIVER}" == "cargo" ]]; then
  CARGO_BIN="cargo"
elif command -v forge >/dev/null 2>&1; then
  CARGO_BIN="forge"
else
  CARGO_BIN="cargo"
fi

using_forge() {
  [[ "$(basename "${CARGO_BIN}")" == "forge" ]]
}

cd "${ROOT_DIR}"
CMD="${1:-build}"
shift || true

case "${CMD}" in
  check)
    "${CARGO_BIN}" check --workspace --tests "$@"
    ;;
  test)
    "${CARGO_BIN}" test --workspace "$@"
    ;;
  build)
    if using_forge && [[ "${ZENKO_BUILD_LLVM:-0}" == "1" ]]; then
      "${CARGO_BIN}" build --llvm -p zenko-webkit "$@"
    else
      "${CARGO_BIN}" build -p zenko-webkit "$@"
    fi
    ;;
  release|--release)
    if using_forge; then
      "${CARGO_BIN}" build --llvm --release -p zenko-webkit "$@"
    else
      "${CARGO_BIN}" build --release -p zenko-webkit "$@"
    fi
    rm -rf "${TARGET_DIR}/debug" 2>/dev/null || true
    if [[ -f "${TARGET_DIR}/release/zenko-browser" ]]; then
      echo "[zenko-browser] Desktop binary: ${TARGET_DIR}/release/zenko-browser ($(du -sh "${TARGET_DIR}/release/zenko-browser" | awk '{print $1}'))"
    fi
    if [[ -f "${TARGET_DIR}/release/zenko-webkit" ]]; then
      echo "[zenko-browser] Sidecar binary: ${TARGET_DIR}/release/zenko-webkit ($(du -sh "${TARGET_DIR}/release/zenko-webkit" | awk '{print $1}'))"
    fi
    ;;
  sweep)
    rm -rf "${TARGET_DIR}/debug/incremental" "${TARGET_DIR}/release/incremental" /tmp/zenko_browser_* 2>/dev/null || true
    ;;
  clean)
    rm -rf "${TARGET_DIR}" /tmp/zenko_browser_* 2>/dev/null || true
    ;;
  *)
    echo "Usage: $0 {check|test|build|release|sweep|clean} [cargo args...]" >&2
    exit 1
    ;;
esac
