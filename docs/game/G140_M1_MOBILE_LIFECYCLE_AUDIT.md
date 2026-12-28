# G140 Deep Audit: `m1-mobile-lifecycle`

## Scope

Deep security, bounds, overflow/underflow, determinism, pure-ASCII, and
clean-room audit of `crates/m1-mobile-lifecycle` (`#![forbid(unsafe_code)]`,
mobile lifecycle state machine, deep-link parser, push notifications, health
adapter contract, secure storage contract, state restoration codec, viewport
safe-area calculator, and headless Bevy plugin).

Audited files:
- `crates/m1-mobile-lifecycle/src/lib.rs`
- `crates/m1-mobile-lifecycle/src/deep_link.rs`
- `crates/m1-mobile-lifecycle/src/health.rs`
- `crates/m1-mobile-lifecycle/src/lifecycle.rs`
- `crates/m1-mobile-lifecycle/src/lifecycle_and_memory_bounds.rs` (untouched; 2 Kani harnesses preserved)
- `crates/m1-mobile-lifecycle/src/notifications.rs`
- `crates/m1-mobile-lifecycle/src/plugin.rs`
- `crates/m1-mobile-lifecycle/src/secure_storage.rs`
- `crates/m1-mobile-lifecycle/src/state_restore.rs`
- `crates/m1-mobile-lifecycle/src/viewport.rs`

## Findings and Fixes

1. **Deep-link URI length, control-char, and traversal hardening (`src/deep_link.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_DEEP_LINK_URI_LEN = 2_048` and added
     `DeepLinkError::UriTooLong` and `DeepLinkError::InvalidControlCharacter`.
   - Checked raw input for ASCII control bytes (`< 0x20 || 0x7f`) before
     `.trim()` so trailing CRLF or null bytes cannot bypass rejection.
   - Extended route-segment traversal rejection beyond literal `..` to also
     block backslashes (`\`) and case-insensitive percent-encoded `%2e%2e`.

2. **Saved-state frame and draft size ceilings (`src/state_restore.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_SAVED_STATE_BYTES = 256 * 1024` (256 KiB).
   - Enforced the cap in both `SavedScreenState::encode` (for `draft_text`)
     and `SavedScreenState::decode` (for incoming frames), failing closed with
     the existing `StateCodecError::FieldTooLarge` variant.

3. **Secret buffer zeroization on overwrite (`src/secure_storage.rs`)**:
   - Updated `PersistentMockKeychain::store` to zeroize the displaced byte
     vector (`old.fill(0)`) when replacing an existing credential slot, matching
     the existing `delete()` scrubbing guarantee.

4. **Bounded diagnostic and error logs (`src/plugin.rs`, `src/lib.rs`)**:
   - Added and re-exported `MAX_DIAGNOSTIC_LOG_ENTRIES = 1_024` and routed
     `diagnostic_events` and `errors` appends in `MobileAppShellResource`
     through oldest-evicting `push_diagnostic` / `push_error` helpers to prevent
     unbounded memory growth across long-running mobile sessions.

## Regression Tests Added

Added `crates/m1-mobile-lifecycle/tests/g140_m1_mobile_lifecycle_audit_tests.rs`
(4 tests, `#![forbid(unsafe_code)]`, pure ASCII):
- `deep_link_rejects_oversized_control_and_encoded_traversal_uris`
- `saved_screen_state_enforces_max_frame_and_draft_size`
- `diagnostic_and_error_logs_remain_bounded`
- `secure_storage_overwrite_replaces_secret_and_redacts_debug`

## Verification

Executed offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:
- `cargo fmt -p m1-mobile-lifecycle -- --check`: PASS
- `cargo clippy -j 2 -p m1-mobile-lifecycle --lib --tests --offline --locked -- -D warnings`: PASS
- `cargo test -j 2 -p m1-mobile-lifecycle --lib --tests --offline --locked`: PASS (22/22 total: 0 lib, 4 `g140_m1_mobile_lifecycle_audit_tests`, 3 `g140_m1_mobile_lifecycle_qa_tests`, 2 `lifecycle_and_memory_bounds_tests`, 13 `mobile_lifecycle_integration`)
- `python3 scripts/check_wall.py`: PASS (3487 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`Direct External Deps: 0`, `Merge Candidates: 0`)
- Pure-ASCII and clean-room scan across `crates/m1-mobile-lifecycle/**/*.rs`: PASS
