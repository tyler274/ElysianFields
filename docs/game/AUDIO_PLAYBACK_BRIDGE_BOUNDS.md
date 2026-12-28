# Audio Playback Bridge: Bus & Ducking Bounds

Pure-integer bus gain clamping, monotonic sidechain ducking with floor clamping,
strict mute override precedence, and bounded active playback channel pool guards
in `crates/ef-audio-playback-bridge/src/playback_bus_and_ducking_bounds.rs`.

## Components

- **Bus gain clamping (`clamp_bus_gain_bps_pure`)**:
  Clamps raw gain values strictly inside `0..=10_000` bps (`PLAYBACK_GAIN_BPS_SCALE`).
- **Sidechain ducking & mute override (`apply_ducking_and_mute_pure`, `compute_bus_effective_gain_bps`)**:
  Guarantees mute always returns `0`; unmuted ducking monotonically attenuates
  within `[min(floor, base), base]` so ducking never amplifies a bus. Sidechain
  ducking targets `Music` and `Ambience` buses while preserving `Dialogue`.
- **Bounded playback channel pool (`acquire_channels_bounded_pure`, `release_channels_bounded_pure`, `PlaybackBusPoolState`)**:
  Enforces `1..=MAX_PLAYBACK_CHANNELS` (`64`, default `32`), preserving
  `granted + rejected == requested` and `active + total_released == total_acquired`.

## Formal Kani Harnesses

Unconditional zero-escape (`0` assumptions) harnesses under `#[cfg(kani)]`:

- `proof_ducking_monotonic_and_mute_override`
- `proof_playback_channel_pool_conserved`

## Verification

Offline checks (`--offline --locked`, `-j 2`):

- `cargo fmt -p ef-audio-playback-bridge -- --check`
- `cargo clippy -p ef-audio-playback-bridge --all-targets --offline --locked -j 2 -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-audio-playback-bridge --offline --locked -j 2`
- `cargo test -p ef-audio-playback-bridge --offline --locked -j 2`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
