# G140 Net Session Sync Audit

Audit and hardening pass on `crates/ef-net-session-sync/src/`:

- **Duplicate seat rejection**: Added duplicate `seat_index` check in `AuthoritativeSyncCoordinator::new` so colliding seat indices fail closed with `SyncError::UnknownSeat` instead of silently overwriting a client cursor.
- **Atomic `apply_delta`**: Added `validate_op_seats` before mutating `current_tick` or seat state so a later op referencing an unknown seat rejects cleanly without leaving partial state mutations or checksum drift.
- **Capacity and counter overflow safety**: Clamped initial `spectator_buffer` capacity to `1_024` (preventing OOM abort on huge `spectator_delay_ticks`), switched `max_len` calculation to `saturating_add`, and replaced `as u32` casts for `delta_ops_count` with `u32::try_from(...).unwrap_or(u32::MAX)`.
- **Pure-ASCII source**: Replaced the 2 non-ASCII em-dashes (`U+2014`) in `replicon_plugin.rs` comments with ASCII `-`.
- **Verified invariants**: Confirmed zero-escape Kani harnesses in `session_sequence_and_delta_bounds.rs`, strict sequence monotonicity checks, per-seat redaction in `protocol.rs`, and pure-ASCII error diagnostics.
