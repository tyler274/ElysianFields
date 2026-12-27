# G140 Hidden-Info, Fog-of-War, and Auto-Pass Priority QA

Integration QA report covering `crates/ef-commander-lobby/tests/g140_hidden_info_and_autopass_qa_tests.rs`.

## Verified Scenarios

1. **Closed decklist privacy & host validation** (`closed_decklists_prevent_cross_seat_leak_and_preserve_host_validation`):
   - `LobbyAdminPrivacyConfig` defaults to `DecklistPrivacyMode::HostValidationOnly` (`DecklistVisibility::Closed`).
   - Non-host privacy toggle attempts fail closed with `LobbyPrivacyError::UnauthorizedAdmin`.
   - Host validates legality server-side (`validate_deck_as_host`) even while decklists remain closed.
   - Owner receives full decklist and diagnostic text; opponents and spectators receive redacted status/counts only with zero leaked card names (commander, decklist, or banned diagnostics).
   - `LobbyLaunchGuardState` enforces host authority, Rule 0 consensus, deck validation, and ready-check lock before launch.
2. **Fog-of-war zone redaction & delayed spectator feed** (`fog_of_war_redaction_and_spectator_delay_buffer`):
   - `redact_for_viewer` exposes strictly each viewer's own hand and never leaks opponent hands, library orders, or face-down exile cards.
   - `SpectatorFeed` withholds frames until `frame.tick + DEFAULT_SPECTATOR_DELAY_TICKS <= current_tick` and serves strictly redacted views.
3. **Smart auto-pass priority** (`autopass_priority_skips_zero_legal_seats_and_pauses_for_legal_moves`):
   - `SmartAutoPassNoLegalMoves` skips seats with zero legal plays across APNAP rotation (including wraparound) and pauses strictly for seats holding legal hand, board, or other-zone actions.
   - Returns `AllPassed` when every seat has zero legal plays.
   - `YieldUntilEndOfTurn` auto-passes until `notify_new_stack_item()` fires a single `StackInterrupt` hold and reverts the seat to `SmartAutoPassNoLegalMoves`.
   - `HoldFullControl` and `Disabled` pause even when zero legal plays are available.
