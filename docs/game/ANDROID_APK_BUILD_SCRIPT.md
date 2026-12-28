# Android APK Build Script

`scripts/build_android_apk.sh` provides a fail-closed, deterministic packaging
entry point for the Android client (`ef-mobile-touch-shell`, target
`aarch64-linux-android`).

## Usage

```bash
# Check local toolchain & SDK/NDK prerequisites (fails closed on missing tools)
bash scripts/build_android_apk.sh --check-prereqs

# Print the planned command and signing status without building
bash scripts/build_android_apk.sh --dry-run dist/android-apk/elysianfields-android.apk

# Workflow-compatible release build (requires signing environment variables)
bash scripts/build_android_apk.sh dist/android-apk/elysianfields-android.apk

# Debug build (unsigned)
bash scripts/build_android_apk.sh --debug --output dist/android-apk/elysianfields-debug.apk
```

## Signing Environment Contract

Release builds refuse to proceed unless all four environment variables are set
and `ANDROID_KEYSTORE_PATH` points to an existing file (zero hardcoded secrets
or keystores in the repository):

- `ANDROID_KEYSTORE_PATH`
- `ANDROID_KEYSTORE_PASSWORD`
- `ANDROID_KEY_ALIAS`
- `ANDROID_KEY_PASSWORD`

When a build succeeds, the script emits a lowercase SHA-256 sidecar file at
`<output>.sha256` alongside the packaged APK.

## Path Safety

Output paths containing `..` traversal segments, backslashes, empty values, or
leading `-` are rejected with exit code `2`.

## Offline Validation

- Syntax check: `bash -n scripts/build_android_apk.sh`
- Unit tests: `python3 -m unittest -v scripts/test_build_android_apk.py`
- Cross-artifact readiness check: `python3 scripts/verify_gcp_deploy_readiness.py`
