# G140 Core Audit (`ef-core`)

## Scope

Audited all 13 source files under `crates/ef-core/src/` on branch `feat/g140-core-audit` (base `74d6567d`).

Modified files:
- `crates/ef-core/src/spoiler_norm.rs`
- `crates/ef-core/src/locale.rs`
- `crates/ef-core/src/telemetry.rs`
- `crates/ef-core/src/subpath.rs`
- `crates/ef-core/src/digest.rs`

Added files:
- `crates/ef-core/tests/g140_core_audit_tests.rs`
- `docs/game/G140_CORE_AUDIT.md`

Unchanged:
- `Cargo.toml`, `Cargo.lock`, `assets/rules/`
- All public API signatures preserved across `ef-core`.
- All 9 zero-escape `#[cfg(kani)]` harnesses intact (`spoiler_norm.rs` 2, `digest.rs` 2, `pcm.rs` 3, `prng.rs` 2).

## Findings and Fixes

1. **RLE bidi override gap (`spoiler_norm.rs`)**:
   - Extended `has_bidi_override` to cover `U+202B` (`RLE`, Right-to-Left Embedding) alongside `U+202E` (`RLO`) and `U+2067` (`RLI`), closing the reversed-spoiler bypass noted during the `ef-design-workbench` audit.
2. **Nested-array PHI and JSON-escaped delimiter bypasses (`telemetry.rs`)**:
   - Added recursive `check_value_zero_phi` handling `serde_json::Value::Array` so forbidden PHI/secret fields nested inside JSON arrays cannot bypass `assert_zero_phi`.
   - Checked decoded `serde_json::Value::String` values for `?` and `@` so JSON-escaped `\u003f` and `\u0040` cannot bypass query-string or email-marker rejection.
3. **Path traversal, scheme, and loopback port validation (`subpath.rs`)**:
   - Extended `validate_no_external_or_traversal` to reject `vbscript:`, `data:`, and `file:` schemes as well as mixed-encoded traversal tokens (`%2e.`, `.%2e`, `%5c`).
   - Added `is_valid_tcp_port` (`1..=65535`) to `LoopbackApiOverride::parse` for both IPv4/hostname and bracketed IPv6 authorities, rejecting port `0` and out-of-range ports.
4. **Pure ASCII source hygiene (`locale.rs`)**:
   - Escaped all 35 non-ASCII characters in `Locale::autonym()` and `Locale::short_badge()` as explicit `\u{XXXX}` escapes, keeping runtime UTF-8 values bit-identical while making all 13 `src/*.rs` files strictly pure ASCII.
5. **Saturating SHA-256 buffer size calculation (`digest.rs`)**:
   - Switched `padded_len` in `sha256` from unchecked `+ 9` / `* 64` to `saturating_add(9)` / `saturating_mul(64)`.

## Verification

- `cargo fmt -p ef-core -- --check`: PASS
- `cargo clippy -j 2 -p ef-core --lib --tests --offline --locked -- -D warnings`: PASS (0.91s)
- `cargo test -j 2 -p ef-core --lib --tests --offline --locked`: PASS (`17` lib + `5` core_invariants + `4` g140_core_audit + `3` spoiler_norm_purple_audit + `2` spoiler_norm_tests = `31 passed; 0 failed`)
- `python3 scripts/check_wall.py`: `Clean-room wall check OK: 3371 file(s) scanned, 0 violations.`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: `DRY Ratchet: PASS` (`merge_candidates=0`, `Direct External Deps=0`)
