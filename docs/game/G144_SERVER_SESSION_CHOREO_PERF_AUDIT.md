# G144 Server, Live Session, Combat Choreography, and Perf HUD Audit

Wave: `G144.53` (`DAB-3144`)
Base commit: `0e9062b4`
Branch: `feat/g144-server-session-choreo-perf-audit`

## Scope

Deep audit and targeted hardening across four pure-Rust crates:

- `crates/ef-commander-dedicated-server`
- `crates/ef-commander-live-session`
- `crates/ef-combat-choreography-ux`
- `crates/ef-crossplatform-perf-hud`

No edits were made to `Cargo.toml`, `Cargo.lock`, `formal/dry-ratchet.json`, or
`assets/rules/MagicCompRules-20261106.txt`.

## Production Fixes

1. **`crates/ef-commander-dedicated-server/src/admission_gate.rs`**
   - Added `is_invisible_or_bidi_char` and `normalize_banlist_entry` stripping
     `char::is_control()` plus invisible/bidi format characters (`U+00AD`,
     `U+061C`, `U+180E`, `U+200B..=U+200F`, `U+202A..=U+202E`, `U+2060..=U+2069`,
     `U+FEFF`) before `.trim().to_ascii_lowercase()` inside
     `compute_admission_banlist_hash`.
   - Prevents Rule-0 banlist hash parity drift between clients and host when
     card names contain zero-width, soft-hyphen, or bidi spoofing characters.

2. **`crates/ef-commander-live-session/src/session.rs`**
   - Added `MAX_EMOTE_ID_LEN` (`64`), `MAX_EMOTE_MESSAGE_LEN` (`280`),
     `is_invisible_or_bidi_char`, `sanitize_display_text`, and
     `normalize_policy_card_name`.
   - Updated `handle_emote` to strip control and invisible/bidi characters,
     trim, reject empty-after-sanitization payloads with
     `CommandRejectReason::EmptyEmote`, and enforce UTF-8-boundary-safe byte
     caps before storing or formatting log summaries.
   - Updated `validate_ruleset_update` to reject invisible-only `format_id`
     values.
   - Updated `validate_custom_deck_against_policy` to normalize
     `house_banned_cards`, `house_restricted_cards`, commander/partner names,
     and mainboard card keys so zero-width/bidi/control characters cannot bypass
     Rule-0 house bans, restrictions, or copy limits.

## Audit-Clean Crates

- **`crates/ef-combat-choreography-ux`**: Pure integer basis-point arithmetic
  throughout (`0..=10_000`), zero floating-point math, reduced-motion clamps
  (`MAX_HIT_STOP_FRAMES_REDUCED_MOTION = 2`,
  `REDUCED_MOTION_MAX_FLASH_BPS = 3_500`, zero camera shake,
  `MIN_AUDIO_DUCK_FLOOR_BPS = 1_500`), and CR 510 ordered blocker damage
  conservation (`MAX_ORDERED_BLOCKERS = 8`). Zero blocking production defects.
- **`crates/ef-crossplatform-perf-hud`**: Fixed-size zero-allocation
  120-frame ring buffer (`FrameProfiler::new(0)` clamps capacity to `1`, exact
  `u128` running sum), underflow-safe `GpuArenaTelemetry::record_free`
  (returns `false` and preserves `live_bytes`), pure-integer VRAM/frametime
  budget bounds across all 7 canonical tiers (`2_048..=24_576` MiB), and
  bounded WCAG AAA contrast calculation over `u8` RGB inputs (`100..=2100`).
  Zero blocking production defects.

## Non-Blocking Advisories

- `ef-commander-dedicated-server::server`: `RequestReplay` rejects spectators
  during `Lobby` and `InProgress`, while seated players can still export
  mid-game `.efreplay` JSONL (preserved for existing integration/QA tests).
  A future protocol version could redact `ReplayHeader.seed` and peer
  `custom_decks` until `RoomStatus::GameOver`.
- `ef-commander-dedicated-server::room`: `generate_unique_token` derives room
  reconnect tokens from `RandomState`, nonce, timestamp, and seed rather than
  an OS CSPRNG. Acceptable for offline/local room pods; upgrade to an OS CSPRNG
  before public internet exposure.

## Added QA Suites

All four suites declare `#![forbid(unsafe_code)]` and use pure ASCII:

- `crates/ef-commander-dedicated-server/tests/g144_dedicated_server_audit_qa.rs` (4 tests)
- `crates/ef-commander-live-session/tests/g144_live_session_audit_qa.rs` (3 tests)
- `crates/ef-combat-choreography-ux/tests/g144_combat_choreo_audit_qa.rs` (2 tests)
- `crates/ef-crossplatform-perf-hud/tests/g144_perf_hud_audit_qa.rs` (3 tests)

## Offline Verification

Run inside `nix develop <flake-dir> -c env CARGO_BUILD_JOBS=2 ...`:

- `cargo fmt -p ef-commander-dedicated-server -p ef-commander-live-session -p ef-combat-choreography-ux -p ef-crossplatform-perf-hud -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-commander-dedicated-server -p ef-commander-live-session -p ef-combat-choreography-ux -p ef-crossplatform-perf-hud --all-targets -- -D warnings`: PASS (0 warnings)
- `cargo test -j 2 --offline --locked -p ef-commander-dedicated-server -p ef-commander-live-session -p ef-combat-choreography-ux -p ef-crossplatform-perf-hud --lib --tests`: PASS (`216/216`)
  - `ef-combat-choreography-ux`: `50/50` (`combat_choreography_tests`=31, `combat_damage_and_trample_bounds_tests`=2, `g140_combat_choreography_ux_audit_tests`=3, `g140_combat_choreography_ux_qa_tests`=3, `g141_autotapper_combat_qa`=3, `g143_combat_choreography_qa`=2, `g144_combat_choreo_audit_qa`=2, `kinetic_combat_juice_tests`=4)
  - `ef-commander-dedicated-server`: `64/64` (`admission_gate_tests`=5, `cloud_pod_lifecycle_tests`=3, `commander_stress_corpus`=2, `dedicated_server_integration`=24, `g140_commander_dedicated_server_qa_tests`=3, `g140_dedicated_server_audit_round2_tests`=2, `g140_dedicated_server_audit_tests`=3, `g141_dedicated_server_qa`=4, `g142_dedicated_server_timer_qa`=3, `g144_dedicated_server_audit_qa`=4, `purple_team_ante_tests`=1, `purple_team_security_tests`=7, `qa_full_multiplayer_commander`=3)
  - `ef-commander-live-session`: `45/45` (`ascii_snapshot_tests`=2, `g140_commander_live_session_audit_tests`=3, `g140_commander_live_session_qa_tests`=3, `g142_4p_autopass_swarm_qa`=3, `g143_commander_live_session_qa`=2, `g144_live_session_audit_qa`=3, `g54_ruleset_tests`=4, `live_session_tests`=23, `priority_autopass_privacy_coord_tests`=2)
  - `ef-crossplatform-perf-hud`: `57/57` (`g140_crossplatform_perf_hud_audit_tests`=4, `g140_crossplatform_perf_hud_qa_tests`=4, `g141_perf_hud_qa`=4, `g141_vram_parity_qa`=2, `g142_vram_band_parity_qa`=2, `g143_perf_hud_vram_qa`=2, `g144_perf_hud_audit_qa`=3, `perf_hud_tests`=34, `vram_estimator_and_frametime_budget_bounds_tests`=2)
- `python3 scripts/check_wall.py`: PASS (`3988 file(s) scanned, 0 violations`)
