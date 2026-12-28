# G144 Audit: Targeting Arrows, Turn Phase Cinema, UI Catalog, and Voice Emote Director

Scope: `[G144.72] DAB-3163` audit and targeted fixes across four crates:
1. `crates/ef-targeting-arrow-ux`
2. `crates/ef-turn-phase-cinema-ux`
3. `crates/ef-ui-catalog`
4. `crates/ef-voice-emote-director`

## Concrete Production Defects Fixed

1. **`crates/ef-targeting-arrow-ux/src/overlay.rs` (`escape_svg_text`)**
   - Previously stripped XML 1.0 C0/DEL controls, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2066..=U+2069`, and `U+FEFF`, but missed:
     - Unicode C1 controls (`U+0080..=U+009F`)
     - Soft hyphen (`U+00AD`)
     - Arabic letter mark (`U+061C`)
     - Mongolian vowel separator (`U+180E`)
     - Word joiner / invisible math operators (`U+2060..=U+2065`, widened `U+2066..=U+2069` to `U+2060..=U+2069`)
   - Fixed inline in `escape_svg_text` and covered by `g144_targeting_arrow_audit_qa.rs`.

2. **`crates/ef-voice-emote-director/src/types.rs` (`is_positive_decimal_seconds`)**
   - Previously parsed the fractional component of `[pause:<secs>s]` via `f.parse::<u32>().unwrap_or(0)`. Inputs with >10 fractional digits overflowed `u32` and silently fell back to `0`, allowing `[pause:10.9999999999999s]` to bypass the `<= 10.0s` cap and falsely rejecting `[pause:0.9999999999999s]` as non-positive.
   - Replaced with exact byte scan `f.bytes().any(|b| b != b'0')` (zero overflow, arbitrary precision) and covered by `g144_voice_emote_audit_qa.rs`.

## Additional Audited Surfaces (No Additional Default-Feature Defect Found)

- **`ef-targeting-arrow-ux`**: Integer Bezier math (`isqrt_u64`, `compute_arrow_curve`), viewport clamps, segment/arrow caps, and `0 ms` instant clear all remain overflow-free and deterministic. Note: optional `bevy-plugin` feature (`src/bevy_plugin.rs`) leaves `world_scale` finiteness in `project_point` and `opacity_percent` clamping in `highlight_color` as optional feature-gated hardening candidates (not compiled under default features).
- **`ef-turn-phase-cinema-ux`**: `effective_transition_duration_ms_pure`, `compute_kinetic_transition`, `advance_turn_step_pure`, `SkipPhaseFlags` (`Cleanup` never skipped), tampered `extra_turn_len`/`active_seat` guards, and `bevy_plugin.rs` `dt_secs.is_finite() && dt_secs > 0.0` all hold cleanly.
- **`ef-ui-catalog`**: `MotionPolicy::for_preference(ReducedMotion::Reduce)` snaps all durations to `0 ms` (`progress(..., 0) == 1.0`), `IdleRedrawGate` blocks decorative ticks, `VirtualizedListView`/`compute_visible_range`/`ComposerSurface`/`TextScale` sanitize non-finite `f32` values, and integer WCAG AA contrast bounds hold for Light and Dark themes.
- **`ef-voice-emote-director`**: `DistributionProfile::Commercial` fails closed to `aha_narrator` and `00613a3b-6460-4b4c-81df-13b06418310e` across `resolve_commercial_voice_route`, `resolve_voice_binding`, `route_dynamic_narration`, `route_table_event_cue`, and `VoiceCueDescriptor::resolve_for_profile`. Loopback endpoint validation rejects `@`, `\`, non-loopback hosts, and non-HTTP(S) schemes. Spoiler firewall and ASCII scrubbing neutralize obfuscated confusable/invisible/BiDi payloads.

## New Verification Suites

- `crates/ef-targeting-arrow-ux/tests/g144_targeting_arrow_audit_qa.rs`
- `crates/ef-turn-phase-cinema-ux/tests/g144_turn_phase_cinema_audit_qa.rs`
- `crates/ef-ui-catalog/tests/g144_ui_catalog_audit_qa.rs`
- `crates/ef-voice-emote-director/tests/g144_voice_emote_audit_qa.rs`
