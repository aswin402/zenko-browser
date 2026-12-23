#!/usr/bin/env bash
set -euo pipefail

# Zenko Browser cross-platform installer for Linux & macOS.
# Downloads the latest GitHub Release archive, verifies its SHA-256 checksum,
# and invokes `zenko-browser --install-desktop`.

REPO="aswin402/zenko-browser"
OS="$(uname -s)"
ARCH="$(uname -m)"

case "${OS}" in
  Linux)
    if [ "${ARCH}" != "x86_64" ]; then
      echo "Unsupported Linux architecture: ${ARCH} (expected x86_64; build from source with ./scripts/build.sh install)" >&2
      exit 1
    fi
    ASSET_SUFFIX="linux-x86_64.tar.gz"
    ;;
  Darwin)
    ASSET_SUFFIX="macos-universal.tar.gz"
    ;;
  *)
    echo "Unsupported OS: ${OS}. On Windows, use scripts/install.ps1." >&2
    exit 1
    ;;
esac

TAG="${ZENKO_VERSION:-}"
if [ -z "${TAG}" ]; then
  TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1)"
fi
if [ -z "${TAG}" ]; then
  echo "Failed to resolve latest Zenko Browser release tag from GitHub." >&2
  exit 1
fi

VER="${TAG#v}"
ASSET="zenko-browser-${VER}-${ASSET_SUFFIX}"
BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

echo "Downloading Zenko Browser ${TAG} (${ASSET})..."
curl -fsSL "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"
curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt"

EXPECTED="$(grep " ${ASSET}\$" "${TMP_DIR}/SHA256SUMS.txt" | awk '{print $1}')"
if [ -z "${EXPECTED}" ]; then
  echo "Checksum entry for ${ASSET} missing in SHA256SUMS.txt; aborting." >&2
  exit 1
fi

if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
else
  ACTUAL="$(shasum -a 256 "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
fi

if [ "${EXPECTED}" != "${ACTUAL}" ]; then
  echo "SHA-256 mismatch for ${ASSET}! Expected ${EXPECTED}, got ${ACTUAL}." >&2
  exit 1
fi
echo "SHA-256 verified."

tar -xzf "${TMP_DIR}/${ASSET}" -C "${TMP_DIR}"
chmod +x "${TMP_DIR}/zenko-browser"
"${TMP_DIR}/zenko-browser" --install-desktop "$@"
