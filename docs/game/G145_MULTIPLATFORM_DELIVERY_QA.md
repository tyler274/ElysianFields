# G145 Multi-Platform Delivery QA

Scope: `[G145.11] DAB-3195` end-to-end delivery hardening and offline QA across:
1. `crates/ef-wasm-web-client`
2. `crates/ef-desktop-wasm-runner`
3. `crates/ef-release-packager`
4. `crates/ef-mobile-desktop`

## Concrete Production Defects Fixed

1. **`crates/ef-release-packager/src/manifest.rs` (`validate_relative_bundle_path`)**
   - Previously checked only ASCII controls (`< 0x20`, `0x7f`) and `%2e`/`%2f`/`%5c`/`%00`, missing Unicode C1 controls (`U+0080..=U+009F`), soft hyphen (`U+00AD`), Arabic letter mark (`U+061C`), Mongolian vowel separator (`U+180E`), invisible/BiDi controls (`U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`), and double-encoding (`%25`).
   - Hardened to reject all of them via `ch.is_control()`, invisible/BiDi range matching, and `%25` detection.

2. **`crates/ef-release-packager/src/cloud_distribution_manifest.rs` (`validate_download_base_url`)**
   - Previously checked only ASCII controls and `%2e`/`%2f`/`%5c`/`%00`.
   - Hardened with the same Unicode control, invisible/BiDi format character, and `%25` double-encoding checks.

3. **`crates/ef-wasm-web-client/src/web_runtime_polish.rs` (`normalize_subpath_base`)**
   - Previously checked ASCII-only, controls, backslashes, and literal `..`, but allowed percent-encoded traversal/separator/NUL/double-encoding (`%2e`, `%2f`, `%5c`, `%00`, `%25`).
   - Hardened to return `None` when any of those sequences appear in the path component.

## New Verification Suites

- `crates/ef-wasm-web-client/tests/g145_multiplatform_delivery_qa.rs`
- `crates/ef-desktop-wasm-runner/tests/g145_multiplatform_delivery_qa.rs`
- `crates/ef-release-packager/tests/g145_multiplatform_delivery_qa.rs`
- `crates/ef-mobile-desktop/tests/g145_multiplatform_delivery_qa.rs`
