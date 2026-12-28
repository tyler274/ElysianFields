# G144 M1 Platform Crates Deep Audit

Scope: `m1-accessibility`, `m1-mobile-lifecycle`, `m1-streaming-perf`,
`m1-text-i18n`, and `m1-web-delivery`.

## Findings and Targeted Fixes

1. **`crates/m1-mobile-lifecycle/src/deep_link.rs`**
   - Added `is_invisible_format_char` (`U+00AD`, `U+061C`, `U+180E`,
     `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`, `U+FEFF`).
   - Hardened `DeepLinkRoute::parse` to reject all Unicode control characters
     and invisible/bidi format characters (replacing the ASCII-only byte check)
     and to reject `%2e`, `%2f`, `%5c`, `%00`, and `%25` in route segments.

2. **`crates/m1-web-delivery/src/subpath.rs`**
   - Added `is_invisible_format_char` and enforced it inside
     `validate_no_control_or_backslash` and `NormalizedOrigin::parse` (also
     rejecting `\` inside origin authorities).
   - Extended `is_traversal_segment` to reject `%00` (encoded NUL) and `%25`
     (double-encoded traversal or separator sequences).

3. **Audit-clean crates**
   - `m1-accessibility`: zero-division-safe WCAG 2.1 contrast calculation (both
     float and pure integer), AA palette verification, non-finite `TextScale`
     rejection, and reduced-motion transition zeroing.
   - `m1-streaming-perf`: clamped streaming byte budgets, prefetch queue caps,
     overflow-safe frame admission, and exact cache eviction conservation.
   - `m1-text-i18n`: BCP-47 locale validation, wrap-width and bidi-run ceiling
     clamping, and UTF-8 scalar-safe truncation (preserving legitimate
     script-joining ZWJ/ZWNJ inside `grapheme.rs`).

## Added QA Suites

- `crates/m1-accessibility/tests/g144_m1_accessibility_audit_qa.rs`
- `crates/m1-mobile-lifecycle/tests/g144_m1_mobile_lifecycle_audit_qa.rs`
- `crates/m1-streaming-perf/tests/g144_m1_streaming_perf_audit_qa.rs`
- `crates/m1-text-i18n/tests/g144_m1_text_i18n_audit_qa.rs`
- `crates/m1-web-delivery/tests/g144_m1_web_delivery_audit_qa.rs`

## Verification

Offline gates (`CARGO_BUILD_JOBS=2 -j 2 --offline --locked`):

- `cargo fmt -p m1-accessibility -p m1-mobile-lifecycle -p m1-streaming-perf -p m1-text-i18n -p m1-web-delivery -- --check`: PASS
- `cargo clippy --offline --locked -j 2 -p m1-accessibility -p m1-mobile-lifecycle -p m1-streaming-perf -p m1-text-i18n -p m1-web-delivery --all-targets -- -D warnings`: PASS (0 warnings, `0.98s`)
- `cargo test --offline --locked -j 2 -p m1-accessibility -p m1-mobile-lifecycle -p m1-streaming-perf -p m1-text-i18n -p m1-web-delivery --lib --tests`: PASS (`102/102`)
  - `m1-accessibility`: `17/17`
  - `m1-mobile-lifecycle`: `24/24`
  - `m1-streaming-perf`: `15/15`
  - `m1-text-i18n`: `25/25`
  - `m1-web-delivery`: `21/21`
- `python3 scripts/check_wall.py`: PASS (`4109 file(s) scanned, 0 violations`)
- Clean-room and pure-ASCII scan: PASS (`8 files, 0 violations`)
