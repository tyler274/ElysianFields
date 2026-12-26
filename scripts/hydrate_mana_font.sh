#!/usr/bin/env bash
# Explicit opt-in offline hydrator for Andrew Gioia's `mana-font`
# (SIL OFL 1.1 font binaries / MIT CSS stylesheets).
#
# This script is NEVER invoked automatically by Cargo builds, tests, or CI.
# Only run it manually for non-commercial Fan Content development builds.
# Commercial builds always fail closed to the built-in WCAG AAA inline SVG pips.
#
# Usage:
#   ./scripts/hydrate_mana_font.sh [--version TAG] [--verify-only] [--skip-web-mirror] [--help]
#
# Optional SHA-256 pinning environment variables:
#   MANA_FONT_TTF_SHA256
#   MANA_FONT_WOFF2_SHA256
#   MANA_FONT_CSS_SHA256

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

MANA_FONT_VERSION="${MANA_FONT_VERSION:-v1.18.0}"
FONT_DIR="${REPO_ROOT}/assets/fonts/mana"
WEB_FONT_DIR="${REPO_ROOT}/crates/ef-wasm-web-client/web/fonts"
SUMS_FILE="${FONT_DIR}/SHA256SUMS"
LICENSE_FILE="${FONT_DIR}/LICENSE-MANA-FONT.txt"

VERIFY_ONLY=0
SKIP_WEB_MIRROR=0

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      MANA_FONT_VERSION="${2:?missing value for --version}"
      shift 2
      ;;
    --verify-only)
      VERIFY_ONLY=1
      shift
      ;;
    --skip-web-mirror)
      SKIP_WEB_MIRROR=1
      shift
      ;;
    --help|-h)
      sed -n '2,16p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "error: unknown option: $1" >&2
      exit 2
      ;;
  esac
done

sha256_of() {
  local target="$1"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$target" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$target" | awk '{print $1}'
  else
    echo "error: neither sha256sum nor shasum found" >&2
    exit 1
  fi
}

verify_checksum_if_pinned() {
  local file_path="$1"
  local expected="$2"
  local label="$3"
  if [[ -n "$expected" ]]; then
    local actual
    actual="$(sha256_of "$file_path")"
    if [[ "$actual" != "$expected" ]]; then
      echo "error: SHA-256 mismatch for ${label}: expected ${expected}, got ${actual}" >&2
      exit 1
    fi
    echo "verified pinned SHA-256 for ${label}: ${actual}"
  fi
}

write_license_notice() {
  cat > "${LICENSE_FILE}" <<'EOF'
mana-font Attribution & Fan Content Notice
==========================================

Font files (`mana.ttf`, `mana.woff2`):
  Author: Andrew Gioia (mana-font)
  License: SIL Open Font License 1.1 (SIL OFL 1.1)
  Full license text: https://openfontlicense.org

Stylesheet (`mana.min.css`):
  Author: Andrew Gioia (mana-font)
  License: MIT License

Wizards of the Coast Fan Content Policy:
  Portions of the symbol designs are unofficial Fan Content permitted under
  the Wizards of the Coast Fan Content Policy. Not approved or endorsed by
  Wizards of the Coast. Portions of the materials used are property of
  Wizards of the Coast. (c) Wizards of the Coast LLC.

Commercial Distribution Gate:
  Commercial builds MUST use `FontDistributionProfile::Commercial`, which
  always fails closed to the built-in geometric / WCAG-AAA inline SVG pips
  in `crates/ef-rich-card-text` and never emits `mana-font` PUA or `.ms` glyphs.
EOF
}

if [[ "$VERIFY_ONLY" -eq 1 ]]; then
  if [[ ! -f "${SUMS_FILE}" ]]; then
    echo "error: ${SUMS_FILE} not found; run hydrator first" >&2
    exit 1
  fi
  for fname in mana.ttf mana.woff2 mana.min.css; do
    if [[ ! -f "${FONT_DIR}/${fname}" ]]; then
      echo "error: missing ${FONT_DIR}/${fname}" >&2
      exit 1
    fi
    expected="$(awk -v f="$fname" '$2 == f {print $1}' "${SUMS_FILE}")"
    if [[ -z "$expected" ]]; then
      echo "error: missing checksum entry for ${fname} in ${SUMS_FILE}" >&2
      exit 1
    fi
    verify_checksum_if_pinned "${FONT_DIR}/${fname}" "$expected" "$fname"
  done
  echo "all local mana-font assets verified offline"
  exit 0
fi

if ! command -v curl >/dev/null 2>&1; then
  echo "error: curl is required for explicit manual hydration" >&2
  exit 1
fi

BASE_URL="https://raw.githubusercontent.com/andrewgioia/mana/${MANA_FONT_VERSION}"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "${TMP_DIR}"' EXIT

mkdir -p "${FONT_DIR}"

echo "downloading mana-font ${MANA_FONT_VERSION} into ${FONT_DIR}..."
curl -fsSL "${BASE_URL}/fonts/mana.ttf" -o "${TMP_DIR}/mana.ttf"
curl -fsSL "${BASE_URL}/fonts/mana.woff2" -o "${TMP_DIR}/mana.woff2"
curl -fsSL "${BASE_URL}/css/mana.min.css" -o "${TMP_DIR}/mana.min.css"

verify_checksum_if_pinned "${TMP_DIR}/mana.ttf" "${MANA_FONT_TTF_SHA256:-}" "mana.ttf"
verify_checksum_if_pinned "${TMP_DIR}/mana.woff2" "${MANA_FONT_WOFF2_SHA256:-}" "mana.woff2"
verify_checksum_if_pinned "${TMP_DIR}/mana.min.css" "${MANA_FONT_CSS_SHA256:-}" "mana.min.css"

install -m 0644 "${TMP_DIR}/mana.ttf" "${FONT_DIR}/mana.ttf"
install -m 0644 "${TMP_DIR}/mana.woff2" "${FONT_DIR}/mana.woff2"
install -m 0644 "${TMP_DIR}/mana.min.css" "${FONT_DIR}/mana.min.css"
write_license_notice

{
  printf "%s  mana.ttf\n" "$(sha256_of "${FONT_DIR}/mana.ttf")"
  printf "%s  mana.woff2\n" "$(sha256_of "${FONT_DIR}/mana.woff2")"
  printf "%s  mana.min.css\n" "$(sha256_of "${FONT_DIR}/mana.min.css")"
} > "${SUMS_FILE}"

if [[ "$SKIP_WEB_MIRROR" -eq 0 ]]; then
  mkdir -p "${WEB_FONT_DIR}"
  install -m 0644 "${FONT_DIR}/mana.ttf" "${WEB_FONT_DIR}/mana.ttf"
  install -m 0644 "${FONT_DIR}/mana.woff2" "${WEB_FONT_DIR}/mana.woff2"
  install -m 0644 "${FONT_DIR}/mana.min.css" "${WEB_FONT_DIR}/mana.min.css"
  install -m 0644 "${LICENSE_FILE}" "${WEB_FONT_DIR}/LICENSE-MANA-FONT.txt"
  for fname in mana.ttf mana.woff2 mana.min.css; do
    src_hash="$(sha256_of "${FONT_DIR}/${fname}")"
    dst_hash="$(sha256_of "${WEB_FONT_DIR}/${fname}")"
    if [[ "$src_hash" != "$dst_hash" ]]; then
      echo "error: mirror checksum mismatch for ${fname}" >&2
      exit 1
    fi
  done
  echo "mirrored verified assets to ${WEB_FONT_DIR}"
fi

echo "hydrated mana-font ${MANA_FONT_VERSION} successfully:"
cat "${SUMS_FILE}"
