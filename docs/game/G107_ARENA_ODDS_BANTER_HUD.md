# G107.3 Arena Draw-Odds HUD Overlay and Character Banter Strip

## Scope

Extends `ef-arena-bevy-gui::odds_persona_hud` (without adding dependencies or editing
`Cargo.toml` / `Cargo.lock`) to expose:

1. **Lazily cached, privacy-safe draw-odds summary** (`DrawOddsHudSummary`):
   - Integer basis-point probabilities clamped to `0..=10_000` (`0.0%..=100.0%`) for
     `Land`, `Removal`, and `Threat`/`Wincon` draw percentages.
   - Seven pure-ASCII mana-curve pip buckets (`0, 1, 2, 3, 4, 5, 6+`) capped at
     `MAX_MANA_CURVE_PIP_COUNT = 6` glyphs per bucket so the `264px` rail never overflows.
   - Reuses `ef-tabletop-hud-ux`, `ef-mtg-bot-ai::probability::format_bps_percent`, and
     viewer-only `local_deck_baseline`; never inspects opponent library order or hidden hands.
   - Exposed via `OddsWinconSummaryMarker` and `OddsManaCurveStripMarker` inside `MyDeckOdds`;
     `OverlayMode::Collapsed` remains default and renders zero rail nodes.

2. **Toggleable character banter / narration toast strip**:
   - Retains offline `DeterministicPersonaFallback` + `route_dynamic_narration` (`ef-live-ai-director`
     and `ef-voice-emote-director`) with zero runtime web/API calls.
   - Preserves the Commercial narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`.
   - Enforces bounded history length (`MAX_BANTER_HISTORY_LEN = 3`) via `VecDeque` eviction and
     displays the `BanterHistoryBadgeMarker` (`n/3`).
   - Adds `ArenaButtonAction::ToggleBanterTicker` (`BanterStripToggleButtonMarker`) with a
     compact in-flow `Banter` reopen pill when hidden (adds zero pixels to the `1280px` top bar).
   - Tracks `reduced_motion` synced from `ArenaButtonAction::KineticToggleReducedMotion`, rendering
     a static border and `STATIC` badge when enabled.

## Verification Summary (offline, `--locked`, `CARGO_BUILD_JOBS=2 -j 2`)

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-bevy-gui --all-targets --offline --locked -- -D warnings`: PASS (0 warnings)
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-arena-bevy-gui --offline --locked`: PASS
- `cargo test -j 2 -p ef-arena-bevy-gui --offline --locked --test dab_1905_odds_banter_hud_tests`: **3 passed, 0 failed**
- Full crate test sweep (33 headless binaries): **168 passed, 5 failed** (all 5 pre-existing on base
  `3d5491d` and outside this diff: `g95` `StackCascadeRoot`, `g97` header label wording drift,
  `qa_desktop_client_ux_pass` zone drawer + `AutoPassStackF2`, `qa_gui_ux_playtest` duplicate
  `MainMenu` action tags).
- `python3 scripts/check_wall.py`: PASS (`2689 file(s) scanned, 0 violations`)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`:
  `DRY Ratchet: PASS` (`fnv1a_fn: 93`, `Direct External Deps: 0`, `decklist_visibility_enum: 2`)
