#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET_DIR="${ROOT_DIR}/target"

export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
DRIVER="${ZENKO_BUILD_DRIVER:-${ZENKO_CARGO_DRIVER:-auto}}"

# Prefer Forge (`0xtlt/forge`) everywhere; fall back to `cargo` only when Forge is absent.
resolve_driver() {
  if [[ "${DRIVER}" == "forge" ]]; then
    if command -v forge >/dev/null 2>&1; then
      echo "forge"
    elif [[ -x "${HOME}/.forge/bin/forge" ]]; then
      echo "${HOME}/.forge/bin/forge"
    else
      echo "error: forge requested but not found in PATH or ~/.forge/bin/forge" >&2
      exit 1
    fi
  elif [[ "${DRIVER}" == "cargo" ]]; then
    echo "cargo"
  elif command -v forge >/dev/null 2>&1; then
    echo "forge"
  elif [[ -x "${HOME}/.forge/bin/forge" ]]; then
    echo "${HOME}/.forge/bin/forge"
  else
    echo "cargo"
  fi
}

BUILD_BIN="$(resolve_driver)"

using_forge() {
  [[ "$(basename "${BUILD_BIN}")" == "forge" ]]
}

# Cargo-pretty-style inline TUI progress wrapper for interactive release builds & installs.
# Strictly uses Zenko 60/30/10 Obsidian Vermilion palette (#ea5829 / #f5f5f6 / #a1a1aa / #26262b).
run_pretty_tui_build() {
  local title="$1"
  shift

  if [[ ! -t 1 || "${TERM:-}" == "dumb" ]]; then
    "$@"
    return $?
  fi

  local accent="" text="" muted="" border="" bold="" reset=""
  if [[ -z "${NO_COLOR:-}" ]]; then
    accent=$'\033[38;2;234;88;41m'
    text=$'\033[38;2;245;245;246m'
    muted=$'\033[38;2;161;161;170m'
    border=$'\033[38;2;38;38;43m'
    bold=$'\033[1m'
    reset=$'\033[0m'
  fi

  local log_file
  log_file="$(mktemp /tmp/zenko_forge_build.XXXXXX.log)"
  local cleaned=0
  cleanup_tui() {
    if [[ "${cleaned}" -eq 0 ]]; then
      cleaned=1
      printf '\033[?25h\033[0m'
      rm -f "${log_file}" 2>/dev/null || true
    fi
  }
  trap cleanup_tui EXIT INT TERM

  local frames=("⠋" "⠙" "⠹" "⠸" "⠼" "⠴" "⠦" "⠧" "⠇" "⠏")
  local driver_label
  driver_label="$(basename "${BUILD_BIN}")"
  local start_ms
  start_ms="$(date +%s%3N 2>/dev/null || echo 0)"
  local bar_width=28
  local tick=0
  local prev_lines=0

  printf '\033[?25l'
  "$@" >"${log_file}" 2>&1 &
  local pid=$!

  while kill -0 "${pid}" 2>/dev/null; do
    local frame="${frames[$((tick % ${#frames[@]}))]}"
    local compiled_count=0
    local latest_crate="preparing build graph"
    local active_tail=""

    if [[ -s "${log_file}" ]]; then
      compiled_count="$(grep -Ec '^[[:space:]]*(Compiling|Checking|Finished) ' "${log_file}" 2>/dev/null || echo 0)"
      active_tail="$(grep -E '^[[:space:]]*(Compiling|Checking) ' "${log_file}" 2>/dev/null | tail -n 3 || true)"
      local last_line
      last_line="$(printf '%s\n' "${active_tail}" | tail -n 1 | sed -E 's/^[[:space:]]*(Compiling|Checking)[[:space:]]+//')"
      if [[ -n "${last_line}" ]]; then
        latest_crate="${last_line}"
      fi
    fi

    local now_ms elapsed_str="0.0s"
    now_ms="$(date +%s%3N 2>/dev/null || echo 0)"
    if [[ "${start_ms}" -gt 0 && "${now_ms}" -ge "${start_ms}" ]]; then
      local diff_ds=$(( (now_ms - start_ms) / 100 ))
      elapsed_str="$((diff_ds / 10)).$((diff_ds % 10))s"
    fi

    # Smooth bouncing pulse + crate progress fill
    local fill=$(( (compiled_count * bar_width) / 48 ))
    if [[ "${fill}" -ge "${bar_width}" ]]; then
      fill=$((bar_width - 1))
    fi
    if [[ "${fill}" -lt 1 ]]; then
      fill=$(( (tick / 2) % (bar_width - 1) + 1 ))
    fi
    local bar=""
    local i
    for ((i = 0; i < fill; i++)); do bar+="━"; done
    bar+="╸"
    for ((i = fill + 1; i < bar_width; i++)); do bar+="─"; done

    if [[ "${prev_lines}" -gt 0 ]]; then
      printf '\033[%dA\r\033[J' "${prev_lines}"
    fi

    printf ' %s%s%s%s %s%s%s%s %s· %s (%s)%s  %s%s%s\n' \
      "${accent}" "${bold}" "${frame}" "${reset}" \
      "${bold}" "${text}" "${title}" "${reset}" \
      "${muted}" "${driver_label}" "${compiled_count} units" "${reset}" \
      "${muted}" "${elapsed_str}" "${reset}"
    printf '   %s%s%s%s  %s%s%s\n' \
      "${accent}" "${bar:0:$((fill + 1))}" "${border}${bar:$((fill + 1))}" "${reset}" \
      "${muted}" "${latest_crate:0:46}" "${reset}"
    prev_lines=2

    tick=$((tick + 1))
    sleep 0.07
  done

  local rc=0
  wait "${pid}" || rc=$?

  local now_ms elapsed_str="0.0s"
  now_ms="$(date +%s%3N 2>/dev/null || echo 0)"
  if [[ "${start_ms}" -gt 0 && "${now_ms}" -ge "${start_ms}" ]]; then
    local diff_ds=$(( (now_ms - start_ms) / 100 ))
    elapsed_str="$((diff_ds / 10)).$((diff_ds % 10))s"
  fi

  if [[ "${prev_lines}" -gt 0 ]]; then
    printf '\033[%dA\r\033[J' "${prev_lines}"
  fi

  if [[ "${rc}" -eq 0 ]]; then
    local full_bar=""
    local i
    for ((i = 0; i < bar_width; i++)); do full_bar+="━"; done
    printf ' %s%s✓%s %s%s%s%s %s· %s build complete%s  %s%s%s\n' \
      "${accent}" "${bold}" "${reset}" \
      "${bold}" "${text}" "${title}" "${reset}" \
      "${muted}" "${driver_label}" "${reset}" \
      "${muted}" "${elapsed_str}" "${reset}"
    printf '   %s%s%s  %s%s100%%%s\n' \
      "${accent}" "${full_bar}" "${reset}" \
      "${bold}" "${text}" "${reset}"
    cleanup_tui
    trap - EXIT INT TERM
    return 0
  else
    printf ' %s%s✗%s %s%s%s%s %s· build failed (%s)%s\n' \
      "${accent}" "${bold}" "${reset}" \
      "${bold}" "${text}" "${title}" "${reset}" \
      "${muted}" "${elapsed_str}" "${reset}"
    cat "${log_file}" >&2
    cleanup_tui
    trap - EXIT INT TERM
    return "${rc}"
  fi
}

cd "${ROOT_DIR}"
CMD="${1:-build}"
shift || true

case "${CMD}" in
  check)
    "${BUILD_BIN}" check --workspace --tests "$@"
    ;;
  clippy)
    "${BUILD_BIN}" clippy --workspace --all-targets "$@"
    ;;
  test)
    "${BUILD_BIN}" test --workspace "$@"
    ;;
  build)
    if using_forge && [[ "${ZENKO_BUILD_LLVM:-0}" == "1" ]]; then
      "${BUILD_BIN}" build --llvm -p zenko-webkit -p zenko-webkit-ext "$@"
    else
      "${BUILD_BIN}" build -p zenko-webkit -p zenko-webkit-ext "$@"
    fi
    ;;
  release|--release)
    if using_forge; then
      run_pretty_tui_build "Zenko Browser Release" "${BUILD_BIN}" build --llvm --release -p zenko-webkit -p zenko-webkit-ext "$@"
    else
      run_pretty_tui_build "Zenko Browser Release" "${BUILD_BIN}" build --release -p zenko-webkit -p zenko-webkit-ext "$@"
    fi
    rm -rf "${TARGET_DIR}/debug" 2>/dev/null || true
    if [[ -f "${TARGET_DIR}/release/zenko-browser" ]]; then
      echo "   Desktop binary: ${TARGET_DIR}/release/zenko-browser ($(du -sh "${TARGET_DIR}/release/zenko-browser" | awk '{print $1}'))"
    fi
    if [[ -f "${TARGET_DIR}/release/zenko-webkit" ]]; then
      echo "   Sidecar binary: ${TARGET_DIR}/release/zenko-webkit ($(du -sh "${TARGET_DIR}/release/zenko-webkit" | awk '{print $1}'))"
    fi
    if [[ -f "${TARGET_DIR}/release/libzenko_webext.so" ]]; then
      echo "   LocalCDN WebExt: ${TARGET_DIR}/release/libzenko_webext.so ($(du -sh "${TARGET_DIR}/release/libzenko_webext.so" | awk '{print $1}'))"
    fi
    ;;
  install)
    if using_forge; then
      run_pretty_tui_build "Zenko Browser Release" "${BUILD_BIN}" build --llvm --release -p zenko-webkit -p zenko-webkit-ext -j 1
    else
      run_pretty_tui_build "Zenko Browser Release" "${BUILD_BIN}" build --release -p zenko-webkit -p zenko-webkit-ext -j 1
    fi
    rm -rf "${TARGET_DIR}/debug" 2>/dev/null || true
    "${TARGET_DIR}/release/zenko-browser" --install-desktop "$@"
    ;;
  sweep)
    rm -rf "${TARGET_DIR}/debug/incremental" "${TARGET_DIR}/release/incremental" /tmp/zenko_browser_* /tmp/zenko_forge_build.* 2>/dev/null || true
    ;;
  clean)
    rm -rf "${TARGET_DIR}" /tmp/zenko_browser_* /tmp/zenko_forge_build.* 2>/dev/null || true
    ;;
  *)
    echo "Usage: $0 {check|clippy|test|build|release|install|sweep|clean} [forge args...]" >&2
    exit 1
    ;;
esac
