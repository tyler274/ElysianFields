# G144 Desktop Profile, Onboarding & Chat Parity Strips

Pure-ASCII summary of the three Desktop Mode Hub parity strips added in
`crates/ef-arena-bevy-gui` (matching Browser WASM `G144.38`, `G144.41`, and
`G144.48`) with zero new Bevy system parameters.

## Changes

- **Shared helper (`src/desktop_hub.rs`)**: extracted `spawn_labeled_pill_pair`
  so `spawn_guarantee_pills_row`, Profile privacy pills, and Chat guard pills
  share one `FlexWrap::Wrap`, `flex_shrink: 0.0`, `Overflow::clip()`,
  `Node`-backed `B0004`-safe implementation.
- **Desktop Profile (`src/g77_g78_ux.rs`, `src/lib.rs`)**: added
  `ProfilePrivacyPillsMarker` and `ClosedDecklistsPillMarker`, rendering
  `[STARTERS SAFE]` + `[CLOSED DECKLISTS]` inside `spawn_profile_replays_panel`.
- **Desktop Onboarding (`src/g76_ux.rs`, `src/lib.rs`)**: added
  `OnboardingWubrgProgressPillMarker`, `OnboardingWubrgProgressTextMarker`, and
  `format_onboarding_wubrg_progress`, rendering
  `Completed X / 5 WUBRG Challenges | Skip Latency: 0 ms` inside
  `spawn_color_challenge_panel`.
- **Desktop Chat (`src/g77_g78_ux.rs`, `src/lib.rs`)**: added
  `ChatGuardPillsMarker` and `WhisperIsolatedPillMarker`, rendering
  `[WHISPER ISOLATED]` + `[SPOILER FIREWALL: ACTIVE]` inside
  `spawn_table_chat_panel`.

## Verification

Offline gates run with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g144_desktop_profile_onboarding_chat_qa --test g144_desktop_audio_cosmetics_qa --test g144_desktop_firewall_hover_qa --test g144_desktop_lobby_rule0_qa`: PASS (`9/9`: `g144_desktop_profile_onboarding_chat_qa` `3/3`, `g144_desktop_audio_cosmetics_qa` `2/2`, `g144_desktop_firewall_hover_qa` `2/2`, `g144_desktop_lobby_rule0_qa` `2/2`)
- `python3 scripts/check_wall.py`: PASS (`4023 file(s) scanned, 0 violations`)
