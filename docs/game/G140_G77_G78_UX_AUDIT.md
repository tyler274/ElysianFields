# G140 G77/G78 UX Audit

Scope: `crates/ef-arena-bevy-gui/src/g77_g78_ux.rs`

## Findings and Hardening Changes

1. **Release-mode chat leak guard (`projected_chat_feed`)**:
   - Previously relied solely on `debug_assert!(verify_no_leak(&feed).is_ok())`, which is stripped in release builds.
   - Hardened to check `verify_no_leak` unconditionally at runtime. If a seated projection fails, it falls back to the spectator projection; if that also fails, it returns an empty spectator `ProjectedFeed` with `viewer: None`, `suppressed_by_mute_count: 0`, and a matching `ProjectedFeed::compute_digest`.

2. **Bounded pure-ASCII diagnostics and chat panel labels**:
   - Added `MAX_G77_G78_STATUS_BYTES` (`256`) and internal `sanitize_ascii_bounded(raw, max_bytes)` mapping non-ASCII and control characters to `'?'` and truncating safely at byte boundaries.
   - Applied to `verify_active_share_codes` (both decoded deck names and decode error messages), `send_chat_callout` error strings, `toggle_mixer_distribution_profile` error strings, and rendered `ProjectedEntry::Visible` text inside `spawn_table_chat_panel`.

3. **Fail-closed transient state reset (`reset_transient_state`)**:
   - Added `G77G78UxResource::reset_transient_state(&mut self)` to clear `profile_mode_filter` and `status_message`, reset `chat_viewer` to `None` (least-privilege spectator projection), and refresh `stem_snapshot` without discarding persistent profile, synergy, chat log, or share-diff state.

## Verified Clean

- Zero floating-point arithmetic in state logic (pure integer `bps`, `centi_db`, `avg_mv_x100`, `ratio_x100`).
- All cycle transitions (`cycle_profile_mode_filter`, `cycle_colorblind_mode`) are total and wrap deterministically.
- `CANONICAL_NARRATOR_NAME` is already pure ASCII (`Aha | Calibre narrator`).
- All panel `Node` children attach under `Node` parents with no `B0004` hierarchy mismatches.
- Zero `unsafe` code, zero network calls, zero local hash helpers.

## Regression Tests

- `crates/ef-arena-bevy-gui/tests/g140_g77_g78_ux_audit_tests.rs`:
  - `g77_g78_verify_share_codes_sanitizes_and_bounds_diagnostics`
  - `g77_g78_reset_transient_state_fails_closed_to_spectator`
  - `g77_g78_chat_panel_scrubs_non_ascii_and_preserves_ui_hierarchy`
  - `g77_g78_filter_and_colorblind_cycles_wrap_cleanly`
