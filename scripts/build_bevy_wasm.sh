#!/usr/bin/env bash
set -euo pipefail

# Build the real Bevy 0.20.1 Browser WASM bundle (ef-bevy-web-app) into
# crates/ef-wasm-web-client/web/bevy_pkg/ using wasm-bindgen (or wasm-pack fallback).
#
# Environment overrides:
#   BEVY_WASM_BACKEND=webgl2|webgpu   (default: webgl2)
#   BEVY_WASM_PROFILE=release|dev     (default: release)
#   BEVY_WASM_OUT_DIR=<path>          (default: crates/ef-wasm-web-client/web/bevy_pkg)

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BACKEND="${BEVY_WASM_BACKEND:-webgl2}"
PROFILE="${BEVY_WASM_PROFILE:-release}"
OUT_DIR="${BEVY_WASM_OUT_DIR:-${REPO_ROOT}/crates/ef-wasm-web-client/web/bevy_pkg}"
TARGET_DIR="${CARGO_TARGET_DIR:-${REPO_ROOT}/target}"
CRATE="ef-bevy-web-app"
WASM_NAME="ef_bevy_web_app.wasm"

case "${BACKEND}" in
  webgl2|webgpu) ;;
  *)
    echo "error: unsupported BEVY_WASM_BACKEND='${BACKEND}' (expected 'webgl2' or 'webgpu')" >&2
    exit 1
    ;;
esac

if ! command -v rustc >/dev/null 2>&1; then
  echo "error: rustc not found in PATH" >&2
  exit 1
fi

if command -v rustup >/dev/null 2>&1; then
  if ! rustup target list --installed | grep -qx "wasm32-unknown-unknown"; then
    echo "error: missing Rust target wasm32-unknown-unknown (run: rustup target add wasm32-unknown-unknown)" >&2
    exit 1
  fi
fi

CARGO_ARGS=(
  --manifest-path "${REPO_ROOT}/Cargo.toml"
  --offline
  --target wasm32-unknown-unknown
  -p "${CRATE}"
  --no-default-features
  --features "${BACKEND}"
)

if [[ "${PROFILE}" == "release" ]]; then
  CARGO_ARGS+=(--release)
  PROFILE_DIR="release"
else
  PROFILE_DIR="debug"
fi

echo "==> Building ${CRATE} (${BACKEND}, ${PROFILE}) for wasm32-unknown-unknown..."
mkdir -p "${OUT_DIR}"

if command -v wasm-bindgen >/dev/null 2>&1; then
  cargo build "${CARGO_ARGS[@]}"

  WASM_INPUT="${TARGET_DIR}/wasm32-unknown-unknown/${PROFILE_DIR}/${WASM_NAME}"
  if [[ ! -f "${WASM_INPUT}" ]]; then
    echo "error: expected WASM artifact not found at ${WASM_INPUT}" >&2
    exit 1
  fi

  BINDGEN_VER="$(wasm-bindgen --version | awk '{print $2}')"
  LOCK_VER="$(awk '/^name = "wasm-bindgen"$/{getline; gsub(/[" ]/, "", $3); print $3}' "${REPO_ROOT}/Cargo.lock" | head -n1)"
  if [[ -n "${LOCK_VER}" && "${BINDGEN_VER}" != "${LOCK_VER}" ]]; then
    echo "error: wasm-bindgen CLI (${BINDGEN_VER}) does not match Cargo.lock (${LOCK_VER}); align versions before bundling" >&2
    exit 1
  fi

  echo "==> Generating JS glue into ${OUT_DIR} via wasm-bindgen..."
  wasm-bindgen \
    --target web \
    --no-typescript \
    --out-dir "${OUT_DIR}" \
    --out-name bevy_app \
    "${WASM_INPUT}"
elif command -v wasm-pack >/dev/null 2>&1; then
  echo "==> wasm-bindgen not found; falling back to wasm-pack..."
  PACK_PROFILE="--dev"
  if [[ "${PROFILE}" == "release" ]]; then
    PACK_PROFILE="--release"
  fi
  wasm-pack build \
    "${REPO_ROOT}/crates/${CRATE}" \
    --target web \
    --out-dir "${OUT_DIR}" \
    --out-name bevy_app \
    --no-typescript \
    "${PACK_PROFILE}" \
    -- --offline --no-default-features --features "${BACKEND}"
else
  echo "error: neither wasm-bindgen nor wasm-pack found in PATH" >&2
  exit 1
fi

if [[ -f "${OUT_DIR}/bevy_app_bg.wasm" ]]; then
  cp "${OUT_DIR}/bevy_app_bg.wasm" "${OUT_DIR}/bevy_app.wasm"
fi

ls -lh "${OUT_DIR}"
echo "==> Done. Serve crates/ef-wasm-web-client/web with COOP/COEP headers and open bevy_app.html."
