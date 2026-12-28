# G140 Audit Report: `ef-mobile-desktop`

## Scope

- Crate: `crates/ef-mobile-desktop`
- Branch: `feat/g140-mobile-desktop-audit` (off `75b30067`)
- Source files audited in full (4,658 lines):
  - `src/config.rs` (346 lines)
  - `src/forms.rs` (297 lines)
  - `src/lib.rs` (161 lines)
  - `src/main.rs` (49 lines)
  - `src/smoke.rs` (364 lines)
  - `src/state.rs` (1,341 lines)
  - `src/ui.rs` (1,488 lines)
  - `src/worker.rs` (612 lines)
- Existing Kani harnesses: none in this crate (0 `kani::assume` / `sorry` / `axiom` / `admit`).

## Findings and Fixes

1. **Stale async live-worker responses bypassing `SignInHoldsNothing` after sign-out (`src/worker.rs`)**
   - `poll_live_server_worker_system` already gated `SyncHealthSnapshot`, `ExportData`, and `DisconnectConnectedCare` on `MobileClientScreen::SignedIn { .. }`, but omitted the same check on `VerifyDob`, `ShareConnectedCare`, and `SendForMyDoctor`.
   - A response returning after the user signed out could repopulate `desktop.practice_preview_name`, `mobile_state.last_dob_outcome`, `mobile_state.last_connection_standing`, or `mobile_state.sent_envelopes` on the signed-out screen.
   - Added the matching `SignedIn` guard to `VerifyDob`, `ShareConnectedCare`, and `SendForMyDoctor`.

2. **CLI email validation bypass and server URL authority parsing (`src/config.rs`)**
   - `--email` / `--email=` only checked `is_empty()` and `contains('@')`, accepting malformed values such as `"@"`, `"a@b@c"`, whitespace, and CRLF control characters. Switched both arms to reuse `crate::forms::parse_email`.
   - `parse_server_addr` only split the authority on `'/'` and did not reject control characters or whitespace. Added explicit control/whitespace rejection and split authority on `['/', '?', '#']`.
   - Replaced the raw `U+2014` em-dash in `MOBILE_WINDOW_TITLE` with ASCII `-` so all 8 `src/*.rs` files are pure ASCII.

3. **Draft loss on signed-out live-mode send and `i64` overflow in demo snapshot (`src/state.rs`)**
   - `DesktopAction::ReviewAndSendDoctorNote` checked `active_session_id` after calling `composer.apply(ComposerAction::EnterSubmit)`, clearing the user's draft text before rejecting a signed-out live-mode send. Moved the `active_session_id` check before `EnterSubmit`.
   - `build_demo_health_snapshot` used unchecked `i64` arithmetic for `steps_milli`, `rhr_milli`, `bp_systolic_milli`, and `sleep_milli`. Switched to saturating arithmetic and `rem_euclid`.

## Non-Blocking Observations

- `tests/mobile_desktop_e2e.rs` retains pre-existing non-ASCII Arabic test fixture text and a doc/comment em-dash; left untouched to keep diff scope minimal.
- `LiveWorkerResponse::FlushOwedSignOuts` clears all local owed sign-outs when the HTTP batch succeeds; verifying partial `revoked_count` vs queued session IDs is a potential future hardening item.
- `LiveServerWorker::spawn_with_timeout` uses `.expect("spawn ef-mobile-http-worker thread")` on OS thread creation (standard for desktop app startup).

## Regression Tests

- Added `crates/ef-mobile-desktop/tests/g140_mobile_desktop_audit_tests.rs` (`#![forbid(unsafe_code)]`, pure ASCII) covering:
  - Pure-ASCII `MOBILE_WINDOW_TITLE`, strict `--email` / `--email=` validation, and `parse_server_addr` query/fragment/control handling.
  - Signed-out live-mode `ReviewAndSendDoctorNote` preserving composer draft text.
  - Delayed mock-HTTP `VerifyDob` response arriving after `OfflineSignOut` failing to repopulate `last_dob_outcome` or `practice_preview_name`.
  - Extreme `next_health_sync_seq = u64::MAX` in demo snapshot synthesis without overflow or panic.

## Verification

- `cargo fmt -p ef-mobile-desktop -- --check`: PASS
- `cargo clippy -j 2 -p ef-mobile-desktop --lib --tests --offline --locked -- -D warnings`: PASS (0.71s)
- `cargo test -j 2 -p ef-mobile-desktop --lib --tests --offline --locked`: PASS (22/22: 0 lib, 0 main, 4 audit, 5 health_trends_records, 4 live_mobile_worker_e2e, 9 mobile_desktop_e2e)
- `python3 scripts/check_wall.py`: PASS (3415 files scanned, 0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates=0`, `Direct External Deps=0`)
- Clean-room scan (`src/*.rs` + owned files): PASS (`CLEAN_ROOM_DIFF_OK files=5 src_checked=8 escapes=0`)
