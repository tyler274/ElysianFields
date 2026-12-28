# G140 Live Match Spectator HUD QA

Clean-room QA verification summary for `crates/ef-live-match-spectator-hud`.

## Scope

New integration suite:
- `crates/ef-live-match-spectator-hud/tests/g140_live_match_spectator_hud_qa_tests.rs`

Zero changes were made to crate source files, `Cargo.toml`, or `Cargo.lock`.

## Verified Invariants

1. **State Transitions, Draw Horizon, and Bookmark Gates** (`qa_hud_state_transitions_draw_horizon_and_bookmark_access_gates`, `qa_hud_caster_override_and_ring_monotonic_current_tick`)
   - `BroadcastSpectatorHud::new` rejects `MAX_DELAY_TICKS + 1` and `capacity == 0`.
   - `set_draw_horizon(0)` clamps safely to `1`.
   - Dynamic `set_delay_ticks` updates gate both `latest_view` and `visible_sparkline` without exposing withheld frames.
   - `set_caster_live_override` transitions `CasterLive` cleanly `PublicDelayed -> CasterLive -> PublicDelayed`, updating both frame tick and private-hand redaction.
   - `view_at_tick` returns `WithheldByDelay` for delayed ticks and `FrameNotFound` for absent ticks.
   - `AntiSnipeRingBuffer::push` keeps `current_tick` monotonic on out-of-order ticks.

2. **Hidden-Hand Redaction and `u64::MAX` Overflow Safety** (`qa_hidden_hand_redaction_and_anti_ghost_u64_max_safety`)
   - `is_tick_visible_anti_ghost` uses overflow-safe subtraction near `u64::MAX`, blocks future ticks, and handles `delay_ticks == 0`.
   - `AntiGhostDelayRing` rejects decreasing ticks, accepts `MAX_ANTI_GHOST_CAPACITY`, and skips future frames (`tick > now_tick`) even under `CasterLive`/`Replay`.
   - Exhaustive check over all 4 `BroadcastAccessMode` variants and `decklists_visible` confirms `visible_library_order` is always empty and `DecklistRedactionMode::UnredactedCaster` requires both private-hand and decklist visibility.
   - `build_decklist_sidebar` clamps over-revealed card counts to `registered_count` with zero underflow.

3. **Caster Overlay Clamping, Ticker Truncation, and Spoiler Bounds** (`qa_caster_overlay_clamping_ticker_truncation_and_spoiler_bounds`)
   - `CommanderFowConfig::sanitized()` clamps `u64::MAX` delay to `MAX_DELAY_TICKS` and zero frame/sparkline limits to `1`.
   - Single-slot buffers evict prior frames cleanly and return `None` from `biggest_visible_swing()` with fewer than 2 points.
   - `scrub_spoiler_text` truncates long lines to `MAX_TICKER_LEN` (`160`), strips control and non-ASCII characters, and enforces the Book 4 (`< 5`) vs Book 5A (`5`) spoiler gate.
   - `build_spoiler_safe_ticker_line` emits signed basis-point deltas only when `swing_bps != 0`.
   - `compute_win_prob_bps` handles extreme `i32`/`u32` inputs without overflow and preserves exact sum `TOTAL_WIN_PROB_BPS` (`10_000`).

4. **Deterministic Digests and Malformed JSON Rejection** (`qa_deterministic_digests_and_malformed_json_rejection`)
   - `BroadcastSpectatorHud::from_json` rejects empty and malformed JSON with `SpectatorHudError::Json`.
   - `fnv1a_64_digest`, `CommanderSpectatorDelayBuffer::digest_fnv1a64`, `ProjectedCommanderFrame::digest_fnv1a64`, and `SpectatorFrameStripped::digest` are deterministic, non-zero, and sensitive to configuration and privacy-mode changes.
   - Repeated `showcase_live_match_spectator_hud()` executions produce byte-identical JSON and identical digests.
