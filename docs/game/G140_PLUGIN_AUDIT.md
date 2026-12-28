# G140 Plugin Audit

Audit and hardening pass on `crates/ef-arena-bevy-gui/src/plugin.rs`:

- **Pure-ASCII source & diagnostics**: Replaced non-ASCII `1280\u{00d7}720+` doc comment text with ASCII `1280x720+`. Added `scrub_ascii_diag` (printable ASCII `0x20..=0x7E`, mapping control/non-ASCII chars to `'?'`) and applied it in `push_toast_notice` and `push_rules_error` (including `last_error`).
- **Fail-closed teardown cleanup**: Cleared `seat_decklists` in `disconnect_dedicated_server`, cleared `dedicated_reconnect_token` on `DedicatedServerMsg::LeftRoom`, cleared `seat_decklists` and `last_spectator_snapshot` on `GuiActionIntent::ReturnToMenu`, and cleared `solo_bot_decklists`/`seat_decklists`/`last_spectator_snapshot` on the non-solo `GuiActionIntent::RequestRematch` path.
- **Overflow-safe seat formatting & integer conversions**: Replaced `seat + 1` with `u16::from(seat) + 1` in `PeerDisconnected`, `PeerReconnected`, `DedicatedLobbyCommand::AddBot`, and `RoomCreated`/`JoinedRoom` messages. Converted `starting_life.max(1)` via `u32::try_from(...).unwrap_or(1)`.
- **Verified invariants**: Confirmed `LiveSessionPodHandler::new` already clamps `max_seats` (`2..=4`) and `target_bots` (`0..=max_seats-1`), `apply_seat_decklists` fails closed when `DecklistVisibility::Closed`, and headless plugin startup maintains zero `B0004` hierarchy violations.
