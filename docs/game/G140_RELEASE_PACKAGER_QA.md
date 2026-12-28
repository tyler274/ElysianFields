# G140.172 Release Packager QA

## Scope

Adds integration QA coverage in
`crates/ef-release-packager/tests/g140_release_packager_qa_tests.rs`
(`#![forbid(unsafe_code)]`, pure ASCII, reusing the existing public API):

- **FIPS 180-4 SHA-256 & size caps** (`digest_vectors_checksum_validation_and_size_caps_hold`):
  - Confirms `verify_nist_vectors()`, empty and `"abc"` digests, strict lowercase 64-hex validation, and single-byte tamper detection.
  - Verifies `ALL_CLOUD_PLATFORMS_MASK` completeness checks and `check_cloud_size_caps_pure` single/total byte bounds.
- **Zero-traversal & no-absolute-path guards** (`relative_path_guards_block_absolute_and_traversal_leaks`):
  - Rejects empty strings, Unix/Windows absolute paths, parent traversal (`..`), backslashes, and NUL bytes; accepts clean POSIX bundle paths.
  - Verifies `validate_version` and `validate_mount_path` (`WASM_STATIC_MOUNT_PATH`).
- **5-platform manifest & showcase determinism** (`cloud_manifest_target_validation_and_showcase_determinism`):
  - `build_cloud_distribution_manifest` is identical across reversed inputs and canonical JSON rendering; fails closed on incomplete platforms, insecure URLs, byte tampering, and manifest digest mismatch.
  - Repeated `run_release_packager_showcase()` runs match identically with pure-ASCII JSON free of local user/temp absolute path leaks.
