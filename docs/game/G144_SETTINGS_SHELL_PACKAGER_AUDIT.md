# G144 Settings, Playable Shell, and Release Packager Audit

## Scope

Audited three cross-platform runtime and distribution crates for 7-tier VRAM
`2G..24G` parity, zero-restart hot-reload invariants, non-finite settings
clamping, and offline path-traversal / manifest integrity rejection:

1. `crates/ef-live-settings`
2. `crates/ef-playable-shell`
3. `crates/ef-release-packager`

## Findings and Fixes

### Fixed Defects

1. **`crates/ef-release-packager/src/cloud_distribution_manifest.rs` (`validate_download_base_url`)**
   - Previously rejected percent-encoded traversal sequences `%2e`, `%2f`, and
     `%5c`, but omitted `%00` (percent-encoded NUL), unlike
     `manifest::validate_relative_bundle_path`.
   - Fixed by rejecting `%00` inside `validate_download_base_url`.

2. **`crates/ef-release-packager/src/manifest.rs` (`BundleManifest::verify_integrity`)**
   - Previously hashed the compile-time constants `MANIFEST_SCHEMA_VERSION` and
     `APP_NAME` without checking `self.schema_version`, `self.app_name`,
     `self.target_triple`, or `self.archive_name` against expected values, so
     tampered header fields in deserialized manifests could pass verification.
   - Fixed by validating all four header fields explicitly at the start of
     `BundleManifest::verify_integrity()`.

### Verified Invariants (No Blocking Defects Found)

- **`ef-live-settings`**: `GameSettingsV1::sanitized` clamps all `NaN`/`Inf`
  floats cleanly; `GameSettingsV1::validate` rejects non-finite values;
  `GpuVramTier::ALL` strictly ascends across `2_048..=24_576` MiB with exact
  10% OS reserve; mobile/WebGPU tiers force fallback from neural PT;
  `plan_dlss5_hot_reload` always sets `restart_required = false`.
- **`ef-playable-shell`**: `CANONICAL_VRAM_TIER_SPECS` matches
  `ef-live-settings`'s 7 tiers (`1_844..=22_119` MiB usable) exactly;
  `apply_live_settings_hotswap` always reports `restarts_required == 0`;
  `effective_transition_ms` clamps to `0 ms` on `reduced_motion` or
  `skip_transitions_0ms`; zero VRAM budget fails closed to `RedOverBudget`.
- **`ef-release-packager`**: `validate_relative_bundle_path` rejects empty,
  absolute, backslash, traversal, drive-letter, control, and percent-encoded
  traversal/NUL sequences; `ReleasePackager::evaluate_licenses` fails closed
  on commercial distributions carrying non-commercial assets.

## New QA Suites

- `crates/ef-live-settings/tests/g144_live_settings_audit_qa.rs`
- `crates/ef-playable-shell/tests/g144_playable_shell_audit_qa.rs`
- `crates/ef-release-packager/tests/g144_release_packager_audit_qa.rs`
