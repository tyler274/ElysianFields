# G100.3 4-Player Commander E2E Parity and Security Report

- Ticket: `DAB-1868`
- Branch: `feat/g100-cmdr-e2e`
- Test Suite: `crates/ef-arena-gui-e2e/tests/g100_full_commander_e2e_parity.rs`
- Unsafe Code Policy: `#![forbid(unsafe_code)]`
- Text Encoding: Pure printable ASCII (`0x20..=0x7E`)
- Spoiler Firewall: Zero restricted v4.x frame-narrator true-name leaks (verified programmatically at runtime)

## Scope

This integration suite exercises G94 through G97 Commander gameplay, GUI parity, purple-team protocol hardening, public-only hypergeometric draw-odds tracking, offline HSR persona / Aeon Aha narrator audio routing, and CR 306 / 712 / 714 / 903.9b / token-swarm SBA rules inside `ef-arena-gui-e2e`.

## Internal Dev-Dependency Additions (`crates/ef-arena-gui-e2e/Cargo.toml`)

All added `[dev-dependencies]` are pre-existing workspace crates already present in root `Cargo.toml` and `Cargo.lock` (no external crates fetched, no edits to root `Cargo.toml` or `ef-arena-bevy-gui/`):

- `ef-bevy-rules-ecs` (G94.5 / G95.1 headless Bevy ECS rules engine & `SmartAutoPassPolicy`)
- `ef-commander-dedicated-server` (G97.3 dedicated server, spectator redaction & replay denial)
- `ef-commander-smart-bots` (G96.1 odds snapshot & public-info interaction threat policy)
- `ef-layer-dependency-solver` (CR 613 `CounterKind` for G95.1 DFC counter preservation check)
- `ef-live-ai-director` (G96.2 offline-first HSR persona directives & spoiler firewall)
- `ef-mtg-bot-ai` (G96.1 `OpponentSeenTracker` & hypergeometric draw-odds math)
- `ef-tabletop-hud-ux` (G96.4 collapsible Odds Rail view-model & viewport docking layout)
- `ef-voice-emote-director` (G96.2 dynamic Aeon Aha narrator router & Commercial UUID gate)

## Test Coverage & Parity Matrix

| Test Function | Milestone Coverage | Verified Invariants |
| --- | --- | --- |
| `g100_full_4p_commander_lifecycle_redaction_gui_and_smart_autopass` | G94/G95/G97 E2E | Real 4-human loopback TCP pod (`LoopbackPodHarness`); London Mulligan to ActiveGame; Smart Auto-Pass F6 zero-move seat vs instant/ability priority retention; strict zero-leak sentinel audit across raw JSON and `ArenaGuiState` (no opponent hand names/IDs, no library sentinels even for owner, no forbidden keys); pure-ASCII audit summary. |
| `g100_purple_team_g97_3_protocol_and_spectator_replay_denial` | G97.3 Security | Oversized payload rejection (`> DEFAULT_MAX_PAYLOAD_BYTES`); deeply-nested JSON bomb rejection (`MAX_JSON_NESTING_DEPTH + 4`); channel smuggling (`CHANNEL_SYNC` vs `CHANNEL_CONTROL`); BiDi/control-char display text rejection; live `DedicatedCommanderServer` spectator redaction; spectator mid-game `RequestReplay` denial; spectator command rejection; unseated seat-byte spoofing (`0` vs `0xFF`) fail-closed rejection. |
| `g100_odds_rail_g96_1_g96_4_public_only_tracker_and_hud_parity` | G96.1 / G96.4 Parity | Real 4-human pod redacted view fed to `build_deck_odds_snapshot_from_view` and `estimate_opponent_interaction_threat`; `OpponentSeenTracker` verified against `GroundTruthZones` for zero hidden hand leaks; `OddsOverlayViewModel::build` verified across `1280x720` and `1318x768` viewports and all 3 `OverlayMode`s (`Collapsed`, `MyDeckOdds`, `OpponentSeen`); disjoint non-overlapping layout rects; numeric parity between collapsed pill and expanded deck odds; pure-ASCII output. |
| `g100_hsr_persona_and_aeon_aha_narrator_commercial_gate_g96_2` | G96.2 Audio/Persona | All `HsrPersonaId::ALL` across all `PersonaGameEvent::ALL` routed through `build_deterministic_directive` and `route_dynamic_narration`; Commercial profile enforces narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e` and `non_commercial_only == false`; trigger precedence (`PvpveBetrayal > TokenExplosion100k > TopdeckMiracleUnder8Pct > CommanderTaxSpike`); fail-closed spoiler firewall in both JSON parser and narrator router; pure-ASCII verification. |
| `g100_rules_ecs_g95_1_g94_5_pw_saga_dfc_redirect_swarm_and_autopass` | G95.1 / G94.5 Rules | Single 4-player Commander ECS pod exercising CR 712 DFC (`Firefly -> SAM`, preserving identity/counters/attachments/front-face MV), CR 306 Planeswalker (`Kafka`, controller guard, +1 loyalty, combat damage to CR 704.5i SBA), CR 714 Saga (`Song of Amphoreus` Chapter I trigger), CR 903.9b Command Zone Hand redirect parity between ECS and `ef_mtg_rules`, 100,000-token swarm CoW split and SBA sweep (`96,213` surviving in 1 ECS entity), and `SmartAutoPassPolicy` F6 gating matrix. |

## Verification Results

Executed via `nix develop /home/luluco/code/hsr_by_brando -c` with `CARGO_BUILD_JOBS=2` and `-j 2`:

- `rustfmt --check --edition 2024 crates/ef-arena-gui-e2e/tests/g100_full_commander_e2e_parity.rs`: PASS
- `cargo clippy --offline -j 2 -p ef-arena-gui-e2e --test g100_full_commander_e2e_parity -- -D warnings`: PASS (0 warnings)
- `cargo test --offline -j 2 -p ef-arena-gui-e2e --test g100_full_commander_e2e_parity`: 5 passed, 0 failed, 0 ignored (0.27s)

Note: `cargo fmt -p ef-arena-gui-e2e -- --check` reports pre-existing formatting drift in untouched `crates/ef-arena-gui-e2e/tests/qa_deckbuilder_rule0_playtest.rs`, which was intentionally left unmodified to stay strictly scoped to G100.3.
