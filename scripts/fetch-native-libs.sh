#!/usr/bin/env bash
set -euo pipefail

ORT_VERSION="${ORT_VERSION:-1.32.0}"
PDFIUM_TAG="${PDFIUM_TAG:-chromium/8206}"

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(dirname "$SCRIPT_DIR")"
OUT_DIR="$REPO_ROOT/libs/linux-x64"
TMP_DIR="$(mktemp -d)"

trap 'rm -rf "$TMP_DIR"' EXIT
mkdir -p "$OUT_DIR"

# 1. ONNX Runtime (CPU, Linux x64)
if [[ ! -f "$OUT_DIR/libonnxruntime.so" ]]; then
  ORT_URL="https://github.com/microsoft/onnxruntime/releases/download/v${ORT_VERSION}/onnxruntime-linux-x64-${ORT_VERSION}.tgz"
  echo "Downloading ONNX Runtime v${ORT_VERSION} (Linux x64)..."
  curl -fL "$ORT_URL" -o "$TMP_DIR/ort.tgz"
  mkdir -p "$TMP_DIR/ort"
  tar -xzf "$TMP_DIR/ort.tgz" -C "$TMP_DIR/ort"
  FOUND_ORT="$(find "$TMP_DIR/ort" -name "libonnxruntime.so.${ORT_VERSION}" | head -n 1)"
  if [[ -z "$FOUND_ORT" ]]; then
    FOUND_ORT="$(find "$TMP_DIR/ort" -name "libonnxruntime.so*" -type f | head -n 1)"
  fi
  cp -L "$FOUND_ORT" "$OUT_DIR/libonnxruntime.so"
  echo "Saved: $OUT_DIR/libonnxruntime.so"
else
  echo "Already present: $OUT_DIR/libonnxruntime.so"
fi

# 2. PDFium (Linux x64)
if [[ ! -f "$OUT_DIR/libpdfium.so" ]]; then
  PDFIUM_URL="https://github.com/bblanchon/pdfium-binaries/releases/download/${PDFIUM_TAG}/pdfium-linux-x64.tgz"
  echo "Downloading PDFium ${PDFIUM_TAG} (Linux x64)..."
  curl -fL "$PDFIUM_URL" -o "$TMP_DIR/pdfium.tgz"
  mkdir -p "$TMP_DIR/pdfium"
  tar -xzf "$TMP_DIR/pdfium.tgz" -C "$TMP_DIR/pdfium"
  FOUND_PDFIUM="$(find "$TMP_DIR/pdfium" -name "libpdfium.so" | head -n 1)"
  cp -L "$FOUND_PDFIUM" "$OUT_DIR/libpdfium.so"
  echo "Saved: $OUT_DIR/libpdfium.so"
else
  echo "Already present: $OUT_DIR/libpdfium.so"
fi

# 3. Stage native shared libraries into Tauri bundle resources for Linux packaging (.AppImage/.deb/.rpm)
TAURI_NATIVE_DIR="$REPO_ROOT/apps/desktop/src-tauri/resources/native"
mkdir -p "$TAURI_NATIVE_DIR"
cp -f "$OUT_DIR/libonnxruntime.so" "$TAURI_NATIVE_DIR/"
cp -f "$OUT_DIR/libpdfium.so" "$TAURI_NATIVE_DIR/"

echo "Done! Native libraries ready in $OUT_DIR and staged into $TAURI_NATIVE_DIR"
