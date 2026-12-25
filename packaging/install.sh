#!/usr/bin/env bash
# Pinned-release, SHA-256 verified installer for SVault (https://github.com/macncrash/svault)
# Usage: curl -fsSL https://raw.githubusercontent.com/macncrash/svault/v0.1.0/packaging/install.sh | SVAULT_VERSION=v0.1.0 bash
set -euo pipefail

REPO="macncrash/svault"
VERSION="${SVAULT_VERSION:-v0.1.0}"
PREFIX="${SVAULT_PREFIX:-$HOME/.local/bin}"

OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
ARCH="$(uname -m)"

case "${OS}-${ARCH}" in
  linux-x86_64)   TARGET="svault-${VERSION}-x86_64-unknown-linux-gnu.tar.gz" ;;
  linux-aarch64)  TARGET="svault-${VERSION}-aarch64-unknown-linux-gnu.tar.gz" ;;
  darwin-arm64)   TARGET="svault-${VERSION}-aarch64-apple-darwin.tar.gz" ;;
  darwin-x86_64)  TARGET="svault-${VERSION}-x86_64-apple-darwin.tar.gz" ;;
  freebsd-amd64)  TARGET="svault-${VERSION}-x86_64-unknown-freebsd.tar.gz" ;;
  *)
    echo "Unsupported platform: ${OS}-${ARCH}. Build from source with: cargo install --git https://github.com/${REPO}" >&2
    exit 1
    ;;
esac

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
echo "[svault] Downloading ${TARGET} and SHA256SUMS (${VERSION})..."
curl -fsSL --proto '=https' --tlsv1.2 "${BASE_URL}/${TARGET}" -o "${TMP}/${TARGET}"
curl -fsSL --proto '=https' --tlsv1.2 "${BASE_URL}/SHA256SUMS" -o "${TMP}/SHA256SUMS"

echo "[svault] Verifying SHA-256 checksum..."
(cd "$TMP" && grep " ${TARGET}\$" SHA256SUMS | (sha256sum -c - || shasum -a 256 -c -))

mkdir -p "$PREFIX"
tar -xzf "${TMP}/${TARGET}" -C "$TMP"
install -m 755 "${TMP}/svault" "${PREFIX}/svault"

echo "[svault] Installed ${PREFIX}/svault (${VERSION})"
echo "[svault] Run Web UI:  svault serve"
echo "[svault] Run TUI:     svault tui"
echo "[svault] Run MCP:     svault mcp"
