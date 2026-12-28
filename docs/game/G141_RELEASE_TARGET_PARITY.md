# G141.86 Release Target Parity Audit

## Scope

Audited the three platform/target enums across `ef-release-packager` and `ef-live-release-gate`:

- `ef_release_packager::manifest::Platform` (4 variants, gated by `ef_live_release_gate::packaging_gate::evaluate_packaging_gate`)
- `ef_release_packager::cloud_distribution_manifest::CloudTargetPlatform` (5 variants)
- `ef_release_packager::packager::ReleaseTarget` (6 variants)

## Parity Matrix

| `ReleaseTarget` (6) | `Platform` (4, core gate) | `CloudTargetPlatform` (5) | Target Triple | Container |
| --- | --- | --- | --- | --- |
| `DesktopLinux` | `Some(Platform::Linux)` | `LinuxX86_64` | `x86_64-unknown-linux-gnu` | `tar.gz` |
| `DesktopMacOS` | `Some(Platform::MacOs)` | `MacOsArm64` | `aarch64-apple-darwin` | `tar.gz` |
| `DesktopWindows` | `Some(Platform::Windows)` | `WindowsX86_64` | `x86_64-pc-windows-msvc` | `zip` |
| `BrowserWasm` | `Some(Platform::Wasm)` | `WasmWeb` | `wasm32-unknown-unknown` | `tar.gz` |
| `AndroidApk` | `None` (mobile gate) | `AndroidApk` (`None`) | `aarch64-linux-android` | `apk` |
| `IosIpa` | `None` (mobile gate) | (absent) | `aarch64-apple-ios` | `ipa` |

## Changes

- **`crates/ef-release-packager/src/packager.rs`**:
  - Added `ReleaseTarget::to_core_platform(self) -> Option<Platform>` (matching `CloudTargetPlatform::to_core_platform`).
  - Added `ReleaseTarget::requires_separate_mobile_gate(self) -> bool` returning `true` for `AndroidApk` and `IosIpa`.
- **`crates/ef-live-release-gate/tests/g141_release_target_parity_qa.rs`** (`#![forbid(unsafe_code)]`, 3 tests):
  - Verifies exact bijection between the 4 desktop/Wasm `ReleaseTarget` variants and `Platform::ALL`, including identical `target_triple()` and `container_extension()` / `archive_extension()`, and asserts both mobile targets return `requires_separate_mobile_gate() == true`.
  - Verifies `CloudTargetPlatform::ALL` maps bijectively onto `Platform::ALL` with `AndroidApk` unmapped.
  - Verifies `evaluate_packaging_gate` fails closed with `PackagingFindingKind::PlatformMissing` whenever any mapped core `ReleaseTarget` is omitted.

## Remaining Non-Blocking Gaps

- `AndroidApk` and `IosIpa` are intentionally outside `ef_live_release_gate::evaluate_packaging_gate` (`Platform::ALL`); a future mobile release gate should verify signed APK/IPA bundles, CycloneDX 1.5 SBOMs, and SHA-256 checksums for both.
- `IosIpa` is present in `ReleaseTarget` but absent from `CloudTargetPlatform::ALL`.

## Verification

Offline commands executed with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-release-packager -p ef-live-release-gate -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-release-packager -p ef-live-release-gate --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-release-packager -p ef-live-release-gate --lib --tests`: PASS (`109/109`)
  - `ef-live-release-gate` (`45/45`): lib `0`, `g140_live_release_gate_audit_tests` `3`, `g140_live_release_gate_qa_tests` `3`, `g141_live_release_gate_qa` `5`, `g141_release_target_parity_qa` `3`, `live_release_gate_tests` `29`, `release_gate_quorum_and_verdict_bounds_tests` `2`
  - `ef-release-packager` (`64/64`): lib `0`, `cloud_distribution_manifest_tests` `4`, `g140_release_packager_audit_tests` `3`, `g140_release_packager_qa_tests` `3`, `g141_release_packager_qa` `5`, `g74_release_packager_tests` `29`, `release_packager_tests` `20`
- `python3 scripts/check_wall.py`: PASS (`3625 file(s) scanned, 0 violations`)
