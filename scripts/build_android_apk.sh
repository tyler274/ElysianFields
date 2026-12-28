#!/usr/bin/env bash
set -euo pipefail

# Deterministic Android APK build helper for Elysian Fields mobile client.
# Compatible with `.github/workflows/release-and-deploy-gcp.yml`:
#   bash scripts/build_android_apk.sh dist/android-apk/elysianfields-android.apk

DEFAULT_OUTPUT="dist/android-apk/elysianfields-android.apk"
ANDROID_TARGET="aarch64-linux-android"
ANDROID_PACKAGE="ef-mobile-touch-shell"
PROFILE="release"
MODE="build"
OUTPUT_PATH=""
OUTPUT_SET=0

usage() {
  cat <<'EOF'
Usage: build_android_apk.sh [OPTIONS] [OUTPUT_APK]

Options:
  --check-prereqs   Validate Android SDK/NDK, Rust target, and cargo-ndk, then exit.
  --dry-run         Validate arguments and print the planned build without executing.
  --output <path>   Destination APK path (default: dist/android-apk/elysianfields-android.apk).
  --release         Build optimized release APK (requires signing env vars).
  --debug           Build debug APK without release signing env vars.
  -h, --help        Show this help text.

Release signing environment variables (never hardcoded):
  ANDROID_KEYSTORE_PATH
  ANDROID_KEYSTORE_PASSWORD
  ANDROID_KEY_ALIAS
  ANDROID_KEY_PASSWORD
EOF
}

reject_invalid_output_path() {
  local raw="$1"
  if [ -z "$raw" ]; then
    echo "ERROR: output path must not be empty" >&2
    exit 2
  fi
  if [[ "$raw" == /* ]]; then
    echo "ERROR: absolute output paths are not allowed: $raw" >&2
    exit 2
  fi
  if [[ "$raw" == -* ]]; then
    echo "ERROR: output path must not start with '-': $raw" >&2
    exit 2
  fi
  if [[ "$raw" == *"\\"* ]]; then
    echo "ERROR: backslashes are not allowed in output path: $raw" >&2
    exit 2
  fi
  if [[ "$raw" == *".."* ]]; then
    # Check each path component strictly so foo..bar is allowed but '..' is rejected.
    local old_ifs="$IFS"
    IFS='/'
    local part
    for part in $raw; do
      if [ "$part" = ".." ]; then
        IFS="$old_ifs"
        echo "ERROR: path traversal segment '..' rejected in output path: $raw" >&2
        exit 2
      fi
    done
    IFS="$old_ifs"
  fi
}

check_prereqs() {
  local missing=0

  if ! command -v cargo >/dev/null 2>&1; then
    echo "MISSING: cargo not found in PATH" >&2
    missing=$((missing + 1))
  fi

  if ! command -v cargo-ndk >/dev/null 2>&1; then
    echo "MISSING: cargo-ndk not found in PATH" >&2
    missing=$((missing + 1))
  fi

  if command -v rustup >/dev/null 2>&1; then
    if ! rustup target list --installed 2>/dev/null | grep -qx "${ANDROID_TARGET}"; then
      echo "MISSING: Rust target ${ANDROID_TARGET} not installed (rustup target add ${ANDROID_TARGET})" >&2
      missing=$((missing + 1))
    fi
  else
    echo "MISSING: rustup not found in PATH (cannot verify ${ANDROID_TARGET})" >&2
    missing=$((missing + 1))
  fi

  local sdk_dir="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
  if [ -z "$sdk_dir" ] || [ ! -d "$sdk_dir" ]; then
    echo "MISSING: ANDROID_HOME or ANDROID_SDK_ROOT directory not set or missing" >&2
    missing=$((missing + 1))
  fi

  local ndk_dir="${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}"
  if [ -z "$ndk_dir" ] || [ ! -d "$ndk_dir" ]; then
    echo "MISSING: ANDROID_NDK_HOME or ANDROID_NDK_ROOT directory not set or missing" >&2
    missing=$((missing + 1))
  fi

  if [ "$missing" -ne 0 ]; then
    echo "Prerequisite check failed (${missing} missing requirement(s))." >&2
    return 1
  fi
  echo "Prerequisite check OK: cargo, cargo-ndk, ${ANDROID_TARGET}, Android SDK, and NDK present."
  return 0
}

check_signing_env() {
  local missing=0
  local var_name
  for var_name in \
    ANDROID_KEYSTORE_PATH \
    ANDROID_KEYSTORE_PASSWORD \
    ANDROID_KEY_ALIAS \
    ANDROID_KEY_PASSWORD; do
    if [ -z "${!var_name:-}" ]; then
      echo "MISSING: release signing env var ${var_name} is unset or empty" >&2
      missing=$((missing + 1))
    fi
  done
  if [ -n "${ANDROID_KEYSTORE_PATH:-}" ] && [ ! -f "${ANDROID_KEYSTORE_PATH}" ]; then
    echo "MISSING: ANDROID_KEYSTORE_PATH file does not exist: ${ANDROID_KEYSTORE_PATH}" >&2
    missing=$((missing + 1))
  fi
  if [ "$missing" -ne 0 ]; then
    return 1
  fi
  return 0
}

emit_sha256_sidecar() {
  local target_file="$1"
  local sidecar="${target_file}.sha256"
  if command -v sha256sum >/dev/null 2>&1; then
    local digest
    digest="$(sha256sum "$target_file" | awk '{print tolower($1)}')"
    printf "%s  %s\n" "$digest" "$(basename "$target_file")" > "$sidecar"
  elif command -v python3 >/dev/null 2>&1; then
    python3 - "$target_file" "$sidecar" <<'PY'
import hashlib, pathlib, sys
src = pathlib.Path(sys.argv[1])
dst = pathlib.Path(sys.argv[2])
h = hashlib.sha256()
with src.open("rb") as fh:
    for chunk in iter(lambda: fh.read(65536), b""):
        h.update(chunk)
dst.write_text(f"{h.hexdigest()}  {src.name}\n", encoding="utf-8")
PY
  else
    echo "ERROR: neither sha256sum nor python3 available to emit checksum" >&2
    exit 1
  fi
  echo "Wrote checksum sidecar: ${sidecar}"
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --check-prereqs)
      MODE="check"
      shift
      ;;
    --dry-run)
      MODE="dry-run"
      shift
      ;;
    --release)
      PROFILE="release"
      shift
      ;;
    --debug)
      PROFILE="debug"
      shift
      ;;
    --output)
      if [ "$#" -lt 2 ]; then
        echo "ERROR: --output requires a path argument" >&2
        exit 2
      fi
      if [ -z "$2" ]; then
        echo "ERROR: output path must not be empty" >&2
        exit 2
      fi
      OUTPUT_PATH="$2"
      OUTPUT_SET=1
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    --*)
      echo "ERROR: unknown option: $1" >&2
      usage >&2
      exit 2
      ;;
    *)
      if [ -n "$OUTPUT_PATH" ]; then
        echo "ERROR: unexpected extra positional argument: $1" >&2
        exit 2
      fi
      OUTPUT_PATH="$1"
      shift
      ;;
  esac
done

if [ "$OUTPUT_SET" -eq 0 ] && [ -z "$OUTPUT_PATH" ]; then
  OUTPUT_PATH="$DEFAULT_OUTPUT"
fi

reject_invalid_output_path "$OUTPUT_PATH"

if [ "$MODE" = "check" ]; then
  check_prereqs
  exit $?
fi

CARGO_PROFILE_FLAG=""
if [ "$PROFILE" = "release" ]; then
  CARGO_PROFILE_FLAG="--release"
fi

SIGNING_STATUS="unsigned-debug"
if [ "$PROFILE" = "release" ]; then
  if [ -n "${ANDROID_KEYSTORE_PATH:-}" ] && [ -n "${ANDROID_KEYSTORE_PASSWORD:-}" ] && [ -n "${ANDROID_KEY_ALIAS:-}" ] && [ -n "${ANDROID_KEY_PASSWORD:-}" ]; then
    SIGNING_STATUS="env-signed"
  else
    SIGNING_STATUS="missing-signing-env"
  fi
fi

if [ "$MODE" = "dry-run" ]; then
  echo "DRY RUN: build_android_apk.sh"
  echo "  package : ${ANDROID_PACKAGE}"
  echo "  target  : ${ANDROID_TARGET}"
  echo "  profile : ${PROFILE}"
  echo "  output  : ${OUTPUT_PATH}"
  echo "  sidecar : ${OUTPUT_PATH}.sha256"
  echo "  signing : ${SIGNING_STATUS}"
  echo "  command : cargo ndk -t arm64-v8a build --locked ${CARGO_PROFILE_FLAG} -p ${ANDROID_PACKAGE}"
  exit 0
fi

check_prereqs

if [ "$PROFILE" = "release" ]; then
  check_signing_env
fi

out_dir="$(dirname "$OUTPUT_PATH")"
if [ -L "$out_dir" ]; then
  echo "ERROR: refusing to write into symlinked output directory: ${out_dir}" >&2
  exit 2
fi
mkdir -p "$out_dir"
if [ -L "$OUTPUT_PATH" ]; then
  echo "ERROR: refusing to overwrite symlink output path: ${OUTPUT_PATH}" >&2
  exit 2
fi

echo "Building ${ANDROID_PACKAGE} (${PROFILE}) native library for ${ANDROID_TARGET}..."
# shellcheck disable=SC2086
cargo ndk -t arm64-v8a build --locked ${CARGO_PROFILE_FLAG} -p "${ANDROID_PACKAGE}"

staged_apk="target/${ANDROID_TARGET}/${PROFILE}/${ANDROID_PACKAGE}.apk"
if [ -L "$staged_apk" ]; then
  echo "ERROR: refusing symlinked staged APK: ${staged_apk}" >&2
  exit 1
fi
if [ ! -f "$staged_apk" ]; then
  echo "ERROR: cargo-ndk builds the native .so library only; APK packaging/signing step not yet configured (missing ${staged_apk})" >&2
  exit 1
fi

cp -fP "$staged_apk" "$OUTPUT_PATH"
emit_sha256_sidecar "$OUTPUT_PATH"
echo "APK packaged: ${OUTPUT_PATH}"
