# G128 Cloud Run Gateway HUD Bridge

## Overview

`crates/ef-arena-bevy-gui/src/g128_cloud_gateway_hud_bridge.rs`
(`#![forbid(unsafe_code)]`, `wasm32`-clean with default features) mounts
`G128CloudGatewayHudBridgePlugin` idempotently inside `ArenaBevyGuiPlugin` with
zero `Cargo.toml` or `Cargo.lock` edits and zero local FNV-1a helpers (reuses
`ef_arena_deckbuilder_ui::fnv1a_64`).

## Surfaces

- **Gateway probes**: `/healthz` and `/readyz` readiness flags, graceful drain
  status, and active pod count (`GatewayProbeStatus`).
- **5-platform downloads catalog**: `windows-x86_64`, `macos-arm64`,
  `linux-x86_64`, `wasm-web`, and `android-apk` entries with SHA-256 flags.
- **Zero-restart AI backend selector**: `offline`, `gemini-free-tier`, and
  `gpu-l4-scale-to-zero` (`restarts_required == 0`; unconfigured cloud options
  fail closed to `offline`).
- **Book 1-4B spoiler firewall**: mirrors `current_chapter` from
  `G115UnifiedGuiState`, keeping `spoiler_firewall_active = true` prior to
  chapter 5.
- **Commercial narrator UUID fallback**: validates `8-4-4-4-12` hex UUID syntax
  and fails closed to `00613a3b-6460-4b4c-81df-13b06418310e` under Commercial
  mode or on non-commercial clones.

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`
- `cargo clippy -p ef-arena-bevy-gui --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-arena-bevy-gui --offline --locked -j 2`
- `cargo test -p ef-arena-bevy-gui --offline --locked -j 2 --test g128_cloud_gateway_hud_bridge_tests --test g115_unified_mount_tests --test arena_bevy_gui_tests`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
