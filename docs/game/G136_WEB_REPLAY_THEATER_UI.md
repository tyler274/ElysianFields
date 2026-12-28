# Browser Replay Theater Scrubber and Privacy Badge HUD

Live client-side `#replay-modal` added to `crates/ef-wasm-web-client/web/`.

## Summary

- **Topbar trigger**: `#replay-open-btn` (`Replay`) matching compact button styling with zero wrap/overlap at `1318x768`.
- **Modal & scrubber containment**: `#replay-modal .g77-modal` sets `overflow-x: hidden; max-height: calc(100vh - 48px);`, `#replay-modal .g77-modal-body` scrolls internally, and `#replay-scrubber-input` uses `width: 100%; max-width: 100%; box-sizing: border-box; margin: 0;`.
- **Privacy badge**: `#replay-privacy-badge` displays **`Hidden Info Redacted`**; snapshots expose public zones only with zero opponent hand cards.
- **Interactive controls**:
  - Turn scrubber slider (`T1..=T8`) + `Step Back` / `Step Next` buttons
  - `Play` / `Pause` toggle + speed selector (`1x`, `2x`, `4x`) with automatic stop when modal closes
  - Deterministic Commander turn snapshot (`Turn Number`, `Active Seat`, `Stack Depth`, `Life Totals` for Seats 1-4)
  - Monotonic replay event log highlighting the current frame (`replay-event-active`, `aria-current="step"`)

## Verification

- `rustfmt --edition 2024 --check crates/ef-wasm-web-client/tests/g136_replay_theater_ui_tests.rs`
- `cargo clippy -j 2 -p ef-wasm-web-client --all-targets --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-wasm-web-client --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
