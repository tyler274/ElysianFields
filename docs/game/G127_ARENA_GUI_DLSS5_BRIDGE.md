# G127 Arena GUI DLSS 5 and Neural Frontier Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g127_dlss5_neural_gui_bridge.rs`
(`#![forbid(unsafe_code)]`, `wasm32`-clean with default features) mounts
`G127Dlss5NeuralGuiBridgePlugin` idempotently inside `ArenaBevyGuiPlugin` with
zero `Cargo.toml` or `Cargo.lock` edits and zero local FNV-1a helpers (reuses
`ef_arena_deckbuilder_ui::fnv1a_64`).

## Live Zero-Restart Controls (`UpdateDlss5NeuralGuiSettings`)

- `native_neural_pt_enabled`: requests native neural path tracing; reports
  `Dlss5NeuralBackendMode::FallbackPbrWebGpu` honestly when unavailable.
- `artist_style_lock_bps`: clamped fail-closed to `0..=10_000` bps.
- `spatial_radius_halving_allowed`: Solari `0.20` invariant, strictly `false`
  (any request to enable increments `halving_rejections`).
- `semantic_classes_enabled_mask`: 8-bit mask covering classes `0..=7`
  (`default`, `skin`, `hosiery`, `velvet`, `satin`, `clear_vinyl`, `gemstone`,
  `foil`).
- `reduced_motion`: mirrored from `G115UnifiedGuiState`, capping temporal
  flicker sensitivity at `3_500` bps.
- `estimated_vram_mib` / `vram_delta_mib`: integer MiB telemetry with
  `restarts_required == 0`.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -p ef-arena-bevy-gui --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-arena-bevy-gui --offline --locked -j 2`
- `cargo test -p ef-arena-bevy-gui --offline --locked -j 2 --test g127_dlss5_neural_gui_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
