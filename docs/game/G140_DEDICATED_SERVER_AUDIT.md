# G140 Dedicated Server Audit

Audit and hardening pass on `crates/ef-commander-dedicated-server/src/`:

- **Post-start explicit-leave token rotation**: Collapsed the duplicate branch in `RoomState::disconnect_seat` so unintentional socket drops (`force_vacate == false`) preserve the reconnect token while explicit leaves (`force_vacate == true`) rotate `entry.token`, revoking the old token immediately.
- **Fail-closed ante reset on seat swap / bot clear**: Cleared `ante` entries for both swapped seats in `RoomState::swap_seats` so swapped players must re-consent, and cleared `ante` when removing a bot seat in `RoomState::set_bot_seat`.
- **Duration conversion safety**: Replaced `as u64` truncation in `RoomState::tick` elapsed-time computation with `u64::try_from(...).unwrap_or(u64::MAX)`.
- **Counter accuracy on disconnect**: Added `self.update_counters()` in `server.rs::disconnect_conn` when removing an empty room.
- **Verified invariants**: Confirmed zero non-ASCII bytes across `crates/ef-commander-dedicated-server/src/`, salted iterated SHA-256 password verification with constant-time comparison, and fail-closed `DecklistVisibility::Closed` redaction in `seat_decklists_for_viewer` and `lobby_snapshot_for_viewer`.
