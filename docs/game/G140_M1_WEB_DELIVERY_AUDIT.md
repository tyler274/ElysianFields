# G140.546 Audit Report: `m1-web-delivery`

## Scope

Deep code, logic, security, and clean-room audit of `crates/m1-web-delivery`:
- All 8 source files under `src/` inspected (`lib.rs`, `main.rs`, `csp.rs`,
  `cross_origin_isolation.rs`, `graphics.rs`, `context_loss.rs`, `subpath.rs`,
  `bundle_budget_and_cache_ttl_bounds.rs`).
- Both existing zero-escape Kani harnesses in
  `src/bundle_budget_and_cache_ttl_bounds.rs` left intact.
- Pure-Rust, `#![forbid(unsafe_code)]`, default features only.

## Findings and Fixes

1. **HIGH - CRLF/control-character bypass and missing dangerous schemes in
   `parse_and_verify_csp`** (`src/csp.rs`):
   - `parse_and_verify_csp` used `split_whitespace()`, silently accepting
     `\r\n` and other control characters inside CSP header values.
   - Fix: reject any `header_value` containing `char::is_control` fail-closed
     (reusing `CspViolation::ForbiddenSource` to preserve enum compatibility),
     and block `javascript:`, `blob:`, `ws:`, `wss:`, and `data:` schemes
     across all directives.

2. **HIGH - Mixed-encoding traversal, inline schemes, and origin userinfo in
   `subpath.rs`** (`src/subpath.rs`):
   - `is_traversal_segment` missed mixed encodings (`%2e.`, `.%2e`).
   - `normalize_mounted_target` allowed scheme-only payloads without `://`
     (`javascript:`, `data:`, `vbscript:`, `blob:`).
   - `NormalizedOrigin::parse` allowed `@` userinfo authority smuggling.
   - Fix: reject `@` in origin authority, reject `javascript:`/`data:`/
     `vbscript:`/`blob:` prefixes, and block `%2e.` / `.%2e` traversal segments.

## Non-Blocking Observations

- `src/main.rs` contains `#[unsafe(no_mangle)]` on the C-ABI WASM probe export
  `elysian_m1_delivery_probe`; required for strict-CSP JS/WASM harnesses while
  the library crate maintains `#![forbid(unsafe_code)]`.
- All 8 `src/*.rs` files are pure ASCII with zero forbidden tokens.

## Verification

- Regression tests added in `tests/g140_m1_web_delivery_audit_tests.rs`.
- Offline gates executed via `nix develop --offline . --no-write-lock-file`:
  `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  `scripts/check_wall.py`, `scripts/audit_dry_duplication.py`, and clean-room
  ASCII/path/attribution scan.
