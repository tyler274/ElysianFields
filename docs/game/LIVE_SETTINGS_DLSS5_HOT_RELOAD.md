# Live Settings DLSS 5 Hot-Reload & VRAM Budget

## Overview

Module `crates/ef-live-settings/src/dlss5_hot_reload_and_vram_budget.rs`
provides zero-restart hot-reload planning and checked integer-MiB VRAM budget
clamping, reusing `crate::settings::DecklistVisibility` and
`ef_core::digest::fnv1a_64`.

## Guarantees

1. **Zero-Restart Hot-Reload (`plan_dlss5_hot_reload`)**: Transitions across
   neural mode, style-lock BPS (`0..=10_000`), ray-traced audio, auto-pass, and
   `DecklistVisibility` always report `restart_required == false`.
2. **Checked Integer-MiB VRAM Clamping (`evaluate_dlss5_vram_budget`)**:
   - Models `MobileWebGpu` (`2_048` MiB), `8 GiB`, `12 GiB`, `16 GiB`, and
     `24 GiB` RTX 4090 tiers with `10%` OS/compositor headroom.
   - Auto-clamps `NativeSolariNeuralPt` to `MobileWebGpuNativePbrFallback` on
     Mobile/WebGPU or when estimated VRAM exceeds usable budget.
   - Uses saturating integer arithmetic (zero overflow panics).
3. **Kani Proof Harnesses**:
   - `kani_hot_reload_zero_restarts_and_style_lock_bounds` (zero assumption escapes).
   - `kani_vram_budget_checked_no_overflow_and_mobile_fallback` (zero assumption escapes).
