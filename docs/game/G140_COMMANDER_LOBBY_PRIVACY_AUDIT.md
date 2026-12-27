# G140 Commander Lobby Privacy Audit

Scope: `crates/ef-commander-lobby` integration test `tests/g140_lobby_privacy_audit_tests.rs` (zero `src/`, `Cargo.toml`, or `Cargo.lock` edits).

## Verified Invariants

1. **`DecklistVisibility` (`Open` vs `Closed`) & Host Authority**:
   - `HostValidationOnly` and `RevealCommandersOnly` both map to `DecklistVisibility::Closed`; only `FullOpenDecklists` maps to `DecklistVisibility::Open`.
   - Exhaustive check across all 4 seats and spectators (`None`) confirms `Closed` hides decklist cards and validation messages from every non-owner viewer (including non-owner room hosts), while `is_host_validator == true` permits server-side legality checks.
   - `LobbyLaunchGuardState` defaults to `Closed`, rejects non-host mutations (`NotHost`), blocks visibility and readiness changes once locked (`ReadyCheckLocked`), and fails closed until Rule-0 consensus, ready lock, all-ready bits, and all-validated bits are set.
2. **Rule-0 Switching & Admin Privacy Guards**:
   - `LobbyAdminPrivacyConfig::set_privacy_mode_as_admin` rejects non-hosts and `None` host with `UnauthorizedAdmin`.
   - `CommanderRoom::propose_rule0` rejects zero `turn_timer_secs` and `chess_clock_secs`; re-proposing a new bracket resets consensus and clears ready flags; vetoing blocks `advance_to_ready_check`.
3. **Anti-Snipe Spectator Delay & Zone Redaction**:
   - `redact_for_viewer` hides opponent hands and everyone's `library_order` and `exile_face_down` contents.
   - `SpectatorFeed` withholds frames for `current_tick < frame.tick + delay_ticks`, returns `None` on backwards ticks without underflow, reveals redacted frames at exact expiry, overwrites same-tick pushes, and caps ring length at `delay_ticks + 2`.

## Findings (No `src/` Edits in This Audit Scope)

- **`SpectatorFeed::new(delay_ticks)` pre-allocation cap**: `VecDeque::with_capacity(delay_ticks as usize + 2)` (and `max_len = self.delay_ticks as usize + 2` in `push_frame`) does not clamp `delay_ticks` to a reasonable upper bound, so an untrusted `delay_ticks` near `u32::MAX` would over-allocate (or overflow `usize` on 32-bit `wasm32`).
