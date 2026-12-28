# Stem Mixer HUD: Volume & Mute/Solo Mask Bounds

Pure-integer guards for stem volume basis-point clamping, bounded channel-index
validation, and deterministic solo/mute effective-gain evaluation in
`crates/ef-stem-mixer-hud/src/stem_volume_and_mute_mask_bounds.rs`.

## Components

- **Volume & channel-index bounds (`clamp_stem_volume_bps_pure`, `validate_stem_channel_index_pure`)**:
  Clamps volume strictly inside `0..=10_000` bps and enforces
  `channel_idx < channel_count <= MAX_STEM_CHANNELS` (`16`, default `7`).
- **Deterministic solo/mute matrix (`effective_stem_gain_bps_pure`, `apply_stem_mute_solo_matrix_pure`)**:
  Muted channels, non-solo channels when any active solo bit is set, and
  out-of-range channel indices strictly evaluate to `0` gain.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_stem_volume_and_channel_index_bounds`
- `proof_stem_solo_mute_effective_gain_exact`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-stem-mixer-hud -- --check`
- `cargo clippy -p ef-stem-mixer-hud --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-stem-mixer-hud --offline --locked -j 2`
- `cargo test -p ef-stem-mixer-hud --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
