# G140 Spectator Broadcast UI QA Report

## Scope

- Crate: `ef-spectator-broadcast-ui`
- Owned test file: `crates/ef-spectator-broadcast-ui/tests/g140_spectator_broadcast_ui_qa_tests.rs`
- Owned doc file: `docs/game/G140_SPECTATOR_BROADCAST_UI_QA.md`
- Source edits: `crates/ef-spectator-broadcast-ui/src/overlay.rs` (`DelayedCasterFeed::try_reveal_hand_at`), `crates/ef-commander-lobby/src/redaction.rs` (`SpectatorFeed::latest_visible`, `SpectatorFeed::drain_ready`)

## Verified Invariants

1. **Broadcast Delay Clamping and Extreme Tick Boundaries**
   - Verified `AntiSnipeRingConfig::validate` accepts exact bounds (`required_delay_ticks = 0` or `MAX_ANTI_SNIPE_DELAY_TICKS`, `capacity = 1` or `MAX_ANTI_SNIPE_RING_CAPACITY`) and rejects `MAX_ANTI_SNIPE_DELAY_TICKS + 1`.
   - Verified `is_frame_delay_cleared` blocks future frame ticks (`frame_tick > current_tick`), clears zero-delay frames at the same tick, and enforces exact `u64::MAX` subtraction boundaries without wrapping.
   - Verified capacity-1 `AntiSnipeDelayRing` evicts accurately, `project_caster_frame_redacted` returns `None` on future ticks even under `FullOpenDecklists` and `CasterHandRevealDelayed`, and `is_frame_delay_cleared(u64::MAX, u64::MAX, 10)` returns `false`.
2. **Hidden-Hand, Closed-Decklist, and Spoiler Redaction**
   - Exhaustively exercised the 2x2x2 truth table across `(decklists_visible, delay_cleared, caster_mode)` in `build_commander_broadcast_overlay` and `overlay_exposed_decklist_len`: decklists stay empty whenever `decklists_visible == false`, hands stay empty unless `delay_cleared && caster_mode`, and library order never leaks.
   - Verified `scrub_overlay_ticker_ascii` blocks leetspeak, zero-width-split, bidi-reversed, and fullwidth spoiler attempts prior to `OVERLAY_SPOILER_BOOK_5A_INDEX` (5), unlocks at index 5, enforces `MAX_OVERLAY_TICKER_LEN` (160 bytes), strips ASCII control characters, folds non-ASCII whitespace to ASCII space, and scrubs seat display names before Book 5A.
3. **Integer Bounds and Overflow Safety**
   - Verified `normalize_four_seat_chart_bps` handles `[u32::MAX; 4]` and `[u32::MAX, 0, 0, 0]` without overflow, keeping sums within `0..=10_000` BPS.
   - Verified `compute_top_deck_odds_bps(u32::MAX, u32::MAX)` and `clamp_bps(u32::MAX)` stay bounded within `0..=TOTAL_WIN_PROB_BPS`.
4. **Deterministic Digest and JSON Round-Trip Parity**
   - Verified `overlay_digest_hex` is deterministic across identical calls, 16 hex chars long, and sensitive to ticker and escrow shard changes.
   - Verified `serde_json` round-trip equality for `CommanderBroadcastOverlay`, `CasterRedactedProjection`, and `SpectatorBroadcastReport`.

## Findings Fixed

- **`saturating_add(delay)` bypass at `u64::MAX` ticks (FIXED)**:
  - Replaced `saturating_add(delay)` with overflow-safe subtraction (`current_tick >= tick && current_tick - tick >= delay`, matching `anti_snipe_and_caster_guard::is_frame_delay_cleared`) in:
    - `crates/ef-spectator-broadcast-ui/src/overlay.rs` (`DelayedCasterFeed::try_reveal_hand_at`)
    - `crates/ef-commander-lobby/src/redaction.rs` (`SpectatorFeed::latest_visible` and `SpectatorFeed::drain_ready`)
  - Regression assertions confirm delayed frames remain hidden at `u64::MAX` and clear only at exact `tick == u64::MAX - delay`.

## Notes

- **Camera Focus Bounds**: `ef-spectator-broadcast-ui` does not expose a camera controller or viewport/camera focus-bounds API; its layout and bounds invariants are ring capacity/delay clamping, ticker length clamping, and BPS apportionment ceilings (all verified above). Camera focus math belongs to viewport/renderer crates.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-spectator-broadcast-ui -- --check`
- `cargo clippy -j 2 -p ef-spectator-broadcast-ui --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-spectator-broadcast-ui --offline --locked`
- `cargo test -j 2 -p ef-spectator-broadcast-ui --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
