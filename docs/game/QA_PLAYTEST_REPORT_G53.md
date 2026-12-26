# G53 Autonomous Agent QA Playtest & Verification Report

**Verdict: GO — 45 / 45 autonomous QA playtests PASS against the live compiled `ef-game-app --features native-window` binary.**

## 1. Test Suites Executed

| Suite | Crate | Focus | Initial Run | Post-Fix Run |
| --- | --- | --- | --- | --- |
| `qa_rules_adversary.rs` | `ef-arena-gui-e2e` | Mulligan, mana/land, `+2/+4` Commander tax, APNAP/LIFO stack, combat keywords, 21 commander damage, wire redaction, concede, 4 full multi-deck bot games, live `--serve-pod` | `9/17` | **`17/17` PASS** (`20.17s`) |
| `qa_gui_ux_playtest.rs` | `ef-arena-bevy-gui` | All 5 screens (`MainMenu` -> `MultiplayerLobby` -> `MulliganModal` -> `LiveTabletop` -> `MatchSummary`), buttons/hotkeys (`Space`, `Esc`), error toasts, inspector, 1,024-token badge bounds, live binary `--help`/`--arena-e2e`/`--serve-pod` | `9/20` | **`20/20` PASS** (`1.50s`) |
| `qa_net_chaos_playtest.rs` | `ef-commander-tcp-net` | Spawned `ef-game-app --serve-pod`, 4 real TCP clients, mid-combat drop & valid reconnect, token hijacking/spoofing, malformed `EFNT` frame storm, slowloris partial frames, 20-cycle join/leave churn, `channel_id`/monotonic `seq` | `7/8` | **`8/8` PASS** (`4.04s`) |
| **Total** | | | `25/45` | **`45/45` PASS** |

## 2. Bugs Found & Fixed

### Rules & Session (`ef-mtg-rules`, `ef-commander-live-session`)
- **[P0] Non-creatures (Basic Lands) attacking or blocking**: Added Layer-4-aware `is_effective_creature` filtering in `build_combat_creatures` and explicit `CR 508.1a` / `CR 509.1a` rejections.
- **[P0] Double `DeclareBlockers` reusing same blocker**: Rejected already-assigned blockers and enforced `awaiting_blockers_from` removal on declaration.
- **[P1] Double `DeclareAttackers` erasing attackers after tapping**: Rejected repeat `DeclareAttackers` once `attackers_declared_this_combat` is true.
- **[P1] Non-defending player `DeclareBlockers` bypass**: Enforced `Combat(DeclareBlockers)` + `awaiting_blockers_from` seat check.
- **[P1] Missing CR 800.4a cleanup on SBA elimination**: Extracted `cleanup_eliminated_player_objects` + `handoff_after_eliminations` shared by `execute_concede` and `run_sba_with_replacements`, plus kernel cleanup in `GameState::apply_sba`.
- **[P1] Stale phase/attackers on mid-combat active-player SBA death**: Reset phase to `Beginning(Untap)`, cleared combat lists, emptied mana pools, and advanced cleanly.
- **[P2] Turn 1 starting-player draw (CR 103.8a / CR 903.11)**: Enabled turn-1 draw for multiplayer pods (`>= 3` players).
- **[P2] Wrong-color mana tap toast**: Switched from `InvalidTarget` to `InsufficientMana` with explicit `CR 605.1a` color-mismatch copy.

### Bevy `0.20.1` Arena GUI & State (`ef-arena-bevy-gui`, `ef-arena-gui-state`)
- **[P0] Native buttons unclickable via mouse**: Attached `Interaction::default()` + hover/press visuals and handled `Changed<Interaction>` alongside `Added<Pressed>`.
- **[P1] Toasts invisible on 4 of 5 screens**: Rendered shared `spawn_toast_overlay` on all 5 screens.
- **[P1] Expired toasts stuck in UI tree**: Bumped `ui_revision` whenever `AdvanceTicks` removes expired toasts.
- **[P1] `AddBot`/`RemoveBot`/`SelectDeck`/`SetReady` silently dropped**: Wired embedded host mutations via `SharedLiveSessionPodHandler` and added clear remote non-host warnings.
- **[P1] Failed `HostPod` stranded user in broken lobby**: Reverts to `MainMenu` with visible `HOST_FAILED` toast.
- **[P1] `Concede` dead on `MulliganModal`**: Enabled `ClickConcede` on both `MulliganModal` and `LiveTabletop`.
- **[P1] Multiplayer `Rematch` no-op**: Clean disconnect back to `MainMenu` with informative toast.
- **[P1] `token_clusters` never projected or rendered**: Added `build_token_clusters` + compact `spawn_token_cluster_badge` (`89 -> 92` live nodes for 1,024 tokens).
- **[P1] Targeted spells bypassed `TargetMode::Selecting`**: Wired target requirement tracking and amber target highlights.
- **[P2] Polish**: Opponent battlefield `+{N} more` overflow indicator, `PlayerId(seat + 1)` sentinel alignment, `PodCommandHandler::on_leave` integration, Mulligan bottom-selection preservation across refreshes, and dynamic `configured_seats`/`configured_bots`.

### TCP Net & Dedicated Server (`ef-commander-tcp-net`, `ef-game-app/src/main.rs`)
- **[P1] Permanent pre-start seat-slot leak**: Added defaulted `PodCommandHandler::on_leave`, freed departed lobby slots pre-start, invalidated pre-start tokens, promoted `host_seat`, and verified `20/20` join/leave churn.
- **[P1] Slowloris / unbounded unauthenticated sockets**: Enforced `ServerLimits` (`max_concurrent_connections = 32`, `unauth_idle_timeout = 5s`, slow-drip reap) by default on `bind`/`bind_with_config`.
- **[P2] `channel_id` & monotonic `seq` validation**: Rejected invalid channel IDs and non-monotonic/replayed client sequence numbers.
- **[P2] Pipelined pre-error frames & outbound buffer safety**: Full batch decode before execution, `4 * max_payload_bytes` `write_buf` cap, and explicit error frame on oversized outbound payloads.
- **[P2] Bind-before-ready-line ordering**: `run_serve_pod_cli` now binds first and prints the resolved `local_addr()` (fixing `127.0.0.1:0` output).

## 3. Related Documentation
- [MULTIPLAYER_ARENA_GUI_CLONE.md](./MULTIPLAYER_ARENA_GUI_CLONE.md)
- [PLAYABLE_MULTIPLAYER_COMMANDER_GUIDE.md](./PLAYABLE_MULTIPLAYER_COMMANDER_GUIDE.md)
- [ARCHITECTURE.md](./ARCHITECTURE.md)
