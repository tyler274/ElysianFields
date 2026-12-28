# Arena Phase-Rail Stops, Auto-Pass Fast-Forward, and Kinetic Transitions

This document specifies the pure-integer, `wasm32`-clean phase stop and
kinetic transition module added in
`crates/ef-turn-phase-cinema-ux/src/phase_stops_and_fast_forward.rs` (default
features only, zero Bevy dependency).

## 1. 10-Step Interactive Phase-Rail Stop Set

`ArenaStopStep` models all 10 interactive MTG Arena turn steps:
`Upkeep`, `Draw`, `Main1`, `BeginCombat`, `DeclareAttackers`,
`DeclareBlockers`, `CombatDamage`, `EndCombat`, `Main2`, and `EndStep`.

- `PhaseStopMask`: compact 10-bit integer mask with `set`, `toggle`, `contains`,
  and `union`.
- `ArenaPhaseStopSet`: stores independent `own_turn` and `opponent_turn` masks
  (`arena_default()` pins own Main/Combat steps and opponent End Step).

## 2. Smart Auto-Pass Fast-Forward Timeline

`evaluate_step_stop` and `plan_fast_forward_timeline` skip steps rapidly when
no stop, legal play, stack interrupt, or Hold Full Control flag applies, with
strict precedence:

1. `HoldFullControl`
2. `StackInterrupt`
3. `ManualStopPin`
4. `HasLegalActions`
5. `FastForwardSkip`

Every timeline seals its state with a deterministic 16-hex-char FNV-1a digest
via `crate::digest::json_digest` (`ef_core::digest`).

## 3. Kinetic Slash/Wipe Transitions & Accessibility

Three pure-integer transition motifs (`PersonaSlashDiagonal`,
`MetaphorParchmentWipe`, `ZzzComicSnap`) define duration, diagonal slash angle
(cdeg), panel displacement (bps), wipe opacity, and flash peak. Enabling either
`reduced_motion` or `skip_transitions_0ms` unconditionally collapses every field
to `0` with `instant_skip == true`.

## 4. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-turn-phase-cinema-ux/src/phase_stops_and_fast_forward.rs`:

1. `prove_stop_mask_always_halts_auto_pass`: proves any active stop pin, legal
   action, stack interrupt, or full control halts fast-forward.
2. `prove_reduced_motion_always_zero_displacement_and_0ms`: proves
   `reduced_motion || skip_transitions_0ms` always yields `0 ms`, zero
   displacement, zero angle, zero flash, and `instant_skip == true`.
