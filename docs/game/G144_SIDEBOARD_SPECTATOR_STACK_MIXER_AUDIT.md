# G144 Sideboard, Spectator Broadcast, Stack Trigger, and Stem Mixer Audit

Wave: `G144.71` (`DAB-3162`)
Base commit: `ab683dd8`
Branch: `feat/g144-sideboard-spectator-stack-mixer-audit`

## Scope

Deep audit and targeted hardening across four crates:

- `crates/ef-sideboard-bo3-ux`
- `crates/ef-spectator-broadcast-ui`
- `crates/ef-stack-trigger-ux`
- `crates/ef-stem-mixer-hud`

No edits were made to `Cargo.toml`, `Cargo.lock`, `formal/dry-ratchet.json`, or
`assets/rules/MagicCompRules-20261106.txt`.

## Production Fixes

1. **`crates/ef-spectator-broadcast-ui/src/commander_broadcast_overlay.rs`**
   (`fold_ticker_char`, `contains_ticker_spoiler`)
   - Extended invisible/format character stripping in `fold_ticker_char` to
     include `U+00AD` (soft hyphen), `U+180E` (Mongolian vowel separator), and
     `U+2061..=U+2065` (invisible math/format operators via `0x2060..=0x2069`).
   - Extended the reversed-text bidi trigger in `contains_ticker_spoiler` to
     include `U+061C` and `U+200F` alongside `U+202B`, `U+202E`, and `U+2067`.
   - Closes obfuscated late-arc spoiler bypasses in broadcast ticker headlines
     prior to Book 5A.

2. **`crates/ef-stem-mixer-hud/src/bevy_plugin.rs`** (`centi_db_to_linear_gain`)
   - Clamped `centi_db` into `GAIN_MIN_CDB..=GAIN_MAX_CDB` (`-6000..=600`)
     before computing `10.0_f32.powf(clamped as f32 / 2000.0_f32)`.
   - Prevents `i32::MAX` / `i32::MIN` inputs from producing non-finite
     (`inf`) or out-of-range linear audio gain multipliers.

## Audit-Clean Crates

- **`crates/ef-sideboard-bo3-ux`**: Pure-integer Bo3 timer clamping
  (`1..=120s`, auto-lock on expiry), `60`-min mainboard / `15`-max sideboard /
  registered total conservation, and duplicate-entry fabrication protection in
  `validate_and_apply_guide`. Zero blocking production defects.
- **`crates/ef-stack-trigger-ux`**: Pure-integer LIFO stack depth ceiling
  (`MAX_STACK_DEPTH = 64`), CR 702.61a split-second lock enforcement, CR 603.3b
  APNAP trigger ordering (active seat at bottom/resolves last), duplicate ID
  rejection, and bounded move-permutation bijection. Zero blocking production
  defects.

## Added QA Suites

All four suites declare `#![forbid(unsafe_code)]` and use pure ASCII:

- `crates/ef-sideboard-bo3-ux/tests/g144_sideboard_bo3_audit_qa.rs` (2 tests)
- `crates/ef-spectator-broadcast-ui/tests/g144_spectator_broadcast_audit_qa.rs` (2 tests)
- `crates/ef-stack-trigger-ux/tests/g144_stack_trigger_audit_qa.rs` (2 tests)
- `crates/ef-stem-mixer-hud/tests/g144_stem_mixer_audit_qa.rs` (2 default / 3 with `--features bevy-plugin`)

## Offline Verification

Run inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-sideboard-bo3-ux -p ef-spectator-broadcast-ui -p ef-stack-trigger-ux -p ef-stem-mixer-hud -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-sideboard-bo3-ux -p ef-spectator-broadcast-ui -p ef-stack-trigger-ux -p ef-stem-mixer-hud --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-sideboard-bo3-ux -p ef-spectator-broadcast-ui -p ef-stack-trigger-ux -p ef-stem-mixer-hud --lib --tests`: PASS (`193/193`)
  - `ef-sideboard-bo3-ux`: `52/52` (`ascii_hud_snapshot_tests`=2, `bo3_match_timer_and_swap_audit_tests`=2, `g140_sideboard_bo3_ux_audit_tests`=3, `g140_sideboard_bo3_ux_qa_tests`=4, `g141_sideboard_qa`=2, `g143_sideboard_bo3_qa`=3, `g144_sideboard_bo3_audit_qa`=2, `sideboard_bo3`=30, `tournament_clock_and_wishboard_tests`=4)
  - `ef-spectator-broadcast-ui`: `38/38` (`anti_snipe_and_caster_guard_tests`=3, `broadcast_ui`=19, `commander_broadcast_overlay_tests`=2, `g140_spectator_broadcast_ui_audit_tests`=4, `g140_spectator_broadcast_ui_qa_tests`=3, `g141_spectator_broadcast_qa`=3, `g143_spectator_privacy_qa`=2, `g144_spectator_broadcast_audit_qa`=2)
  - `ef-stack-trigger-ux`: `63/63` (`g140_stack_trigger_ux_audit_tests`=3, `g140_stack_trigger_ux_qa_tests`=3, `g141_arena_tabletop_ux_qa`=3, `g143_stack_trigger_qa`=3, `g144_stack_trigger_audit_qa`=2, `lifo_chain_and_apnap_reorder_tests`=4, `lifo_order_and_apnap_trigger_bounds_tests`=2, `stack_trigger_ux`=43)
  - `ef-stem-mixer-hud`: `40/40` (`g140_stem_mixer_hud_audit_tests`=2, `g140_stem_mixer_hud_qa_tests`=3, `g141_stem_mixer_hud_qa`=2, `g144_stem_mixer_audit_qa`=2, `stem_mixer_hud_tests`=29, `stem_volume_and_mute_mask_bounds_tests`=2)
- `cargo clippy -j 2 --offline --locked -p ef-stem-mixer-hud --features bevy-plugin --test g144_stem_mixer_audit_qa -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-stem-mixer-hud --features bevy-plugin --test g144_stem_mixer_audit_qa`: PASS (`3/3`)
- `python3 scripts/check_wall.py`: PASS (`4030 file(s) scanned, 0 violations`)
