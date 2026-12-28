#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${REPO_ROOT}/crates/ef-wasm-web-client/web/pkg"
TARGET_DIR="${CARGO_TARGET_DIR:-${REPO_ROOT}/target}"

cargo build \
  --manifest-path "${REPO_ROOT}/Cargo.toml" \
  --offline \
  --release \
  --target wasm32-unknown-unknown \
  -p ef-wasm-web-client

mkdir -p "${OUT_DIR}"
cp "${TARGET_DIR}/wasm32-unknown-unknown/release/ef_wasm_web_client.wasm" "${OUT_DIR}/ef_wasm_web_client.wasm"

ls -lh "${OUT_DIR}/ef_wasm_web_client.wasm"
