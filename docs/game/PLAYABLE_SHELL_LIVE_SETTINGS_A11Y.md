# Playable Shell Zero-Restart Live Settings and Accessibility Routing

This document specifies the pure-Rust, `wasm32`-clean live settings hot-swap
module in `crates/ef-playable-shell/src/live_settings_and_a11y_routing.rs`
(zero Bevy dependency, reuses `crate::save_profile::fnv1a_64_digest`).

## 1. Zero-Restart Hot-Swap (`apply_live_settings_hotswap`)

- `ShellQualityTier`: `Low4GbMobile` (`992 MiB`), `Balanced60` (`1_848 MiB`),
  `HighDesktop` (`3_278 MiB`), `Ultra` (`7_291 MiB`), and `CinematicFullRt`
  (`13_006 MiB`).
- `classify_vram_budget` emits `Green` (`<= 80%`), `Amber` (`81%..=100%`), or
  `RedOverBudget` (`> 100%`).
- `restarts_required` is unconditionally `0`.

## 2. Accessibility, Audio & Rule-0 Privacy Routing

- `effective_transition_ms` unconditionally returns `0` when `reduced_motion`
  or `skip_transitions_0ms` is enabled.
- `headphone_binaural_hrtf` toggles cleanly between `"BINAURAL_HRTF"` and
  `"STEREO_SPEAKERS"`.
- `decklists_visible` exposes `"CLOSED (HOST VALIDATION)"` vs
  `"OPEN (RULE-0)"`.
- `A11yInputMode`: `Keyboard`, `Gamepad`, and `PointerTouch`.

## 3. Formal Harnesses (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-playable-shell/src/live_settings_and_a11y_routing.rs`:

1. `prove_live_hotswap_zero_restarts`
2. `prove_reduced_motion_clamps_transition_to_0ms`
