# G140 Odds Persona HUD Audit

Audit of `crates/ef-arena-bevy-gui/src/odds_persona_hud.rs` with focused
integration tests in
`crates/ef-arena-bevy-gui/tests/g140_odds_persona_hud_audit_tests.rs`.

## Findings (No `src/` Changes Required)

1. **Pure-ASCII & spoiler scrubbing**: PASS
   - `scrub_pure_ascii_no_spoiler` normalizes em/en dashes, curly quotes,
     middle dots, bullets, and ASCII control characters, replaces remaining
     non-ASCII characters with `?`, trims whitespace, and returns `[REDACTED]`
     whenever either `ef-live-ai-director` or `ef-voice-emote-director` detects
     a restricted frame-narrator token.
2. **Draw-odds NaN & bounds clamping**: PASS
   - All draw probabilities are pure integer basis points (`u32`/`u16`) clamped
     with `.min(10_000)` (`0.0%..=100.0%`). Floating-point `NaN`/`Inf` values
     are unrepresentable in `DrawOddsHudSummary`.
   - `format_mana_curve_pips_ascii` clamps `pip_count` to
     `MAX_MANA_CURVE_PIP_COUNT` (`6`) and folds `mana_value >= 6` into `6+`.
3. **Persona display-name capitalization**: PASS
   - `ticker_speaker_label` and banter entries format
     `active_persona.display_name()` (Title-cased, pure ASCII, no snake_case
     slugs), matching `ef-voice-emote-director::format_speaker_display_name`
     (`G140.126`).
   - `persona_for_seat_or_name` handles case and underscore variants and wraps
     unknown seat indices modulo `HsrPersonaId::ALL.len()`.
4. **Zero `B0004` hierarchy warnings**: PASS
   - Spawning `spawn_odds_toggle_pill`, `spawn_persona_narrator_ticker`, and
     `spawn_odds_side_rail` across `Collapsed`, `MyDeckOdds`, and
     `OpponentSeen` produces zero `VIS_B0004` / `NODE_B0004` violations and
     strictly pure-ASCII `Text` nodes.
5. **Minor note**:
   - `OddsPersonaHudResource` is already clean and consistent; `ticker_speaker_label`
     uses `HsrPersonaId::display_name()` directly rather than calling the
     crate-private `format_speaker_display_name` in `ef-voice-emote-director`.
