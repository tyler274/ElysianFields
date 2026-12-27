# Arena Smart Auto-Pass Priority and Lobby Admin Decklist Privacy

This document specifies the pure-Rust, `wasm32`-clean extensions added to
`crates/ef-commander-lobby` (`src/auto_pass_and_visibility.rs`).

## 1. Per-Seat Smart Auto-Pass Priority

### `AutoPassPolicy`

Each seated player configures one of four Arena-compatible priority policies:

- `Disabled`: Never auto-pass; every priority window pauses for explicit input.
- `SmartAutoPassNoLegalMoves` (default): Auto-pass strictly when the seat has
  zero legal plays in hand, on board, or in other zones (graveyard, exile,
  command zone). Any seat with at least one legal play keeps its full
  interactive priority/response window.
- `YieldUntilEndOfTurn`: F6-style yield for the remainder of the turn,
  automatically interrupted whenever a new stack item is pushed.
- `HoldFullControl`: Always hold every priority window explicitly, even after
  the seat's own spells or abilities.

### `PriorityPassResolver`

- Tracks fixed clockwise seating order and computes deterministic APNAP wrap
  order via `apnap_order(start_seat)` for 2-6 player Commander pods (including
  4-player pods).
- Evaluates each seat through the shared pure function
  `evaluate_priority_decision(seat, policy, legal_actions, stack_interrupted)`.
- `notify_new_stack_item()` increments the monotonic `stack_revision`. Any seat
  with `YieldUntilEndOfTurn` enabled at an earlier revision receives
  `PriorityHoldReason::StackInterrupt` on the next `resolve_apnap_cycle` and
  reverts to `SmartAutoPassNoLegalMoves` so normal smart auto-pass applies
  until the player re-yields.
- `begin_new_turn()` clears `YieldUntilEndOfTurn` flags while preserving
  `Disabled`, `SmartAutoPassNoLegalMoves`, and `HoldFullControl`.

## 2. Lobby Admin Decklist Privacy Overrides

### `DecklistPrivacyMode`

The room host/admin toggles decklist disclosure via
`LobbyAdminPrivacyConfig::set_privacy_mode_as_admin`:

- `HostValidationOnly` (default): Only the authoritative server host (for
  validation) and the owning seat may inspect decklist contents. Non-owners
  and spectators receive only validation status, blocking error count, and
  total card count.
- `RevealCommandersOnly`: Non-owners and spectators additionally see designated
  commander names, while the remaining decklist and diagnostic card names stay
  redacted.
- `FullOpenDecklists`: Peers and allowed spectators may inspect the full
  validated decklist and diagnostics.

Non-host attempts fail closed with `LobbyPrivacyError::UnauthorizedAdmin`.

### Authoritative Host Validation vs. Wire Projection

Regardless of `DecklistPrivacyMode`, `LobbyAdminPrivacyConfig::validate_deck_as_host`
always validates every submitted deck on the server host via
`ef-mtg-deckbuilder::validate_deck_with_rule0`:

- Format deck size, singleton/copy limits, and base card legality.
- Standardized banlist and Rule-0 `house_banned_cards` (fail-closed highest
  precedence).
- Admin `custom_allowlist` (merged into `unbanned_cards`; cannot override
  `house_banned_cards`).
- Optional admin `color_identity_override` ceiling across active deck sections.
- Opt-in `AnteRulesetMode` and starter-deck soulbound stake protection.

Wire projections built by `project_for_viewer` / `project_all_for_viewer` use
the shared `decklist_projection_mask(privacy_mode, is_owner)` helper. In
`HostValidationOnly` and `RevealCommandersOnly`, `validation_messages` is set
to `None` for non-owners so banned or off-color card names never leak through
error text.

## 3. Formal Verification (`#[cfg(kani)]`)

Two unconditional (zero assumption-escape) harnesses reside in
`crates/ef-commander-lobby/src/auto_pass_and_visibility.rs`:

1. `prove_smart_auto_pass_never_skips_legal_action`: Proves that for all
   possible `hand_legal`, `board_legal`, `other_zone_legal` counts and
   `stack_interrupted` flags, `SmartAutoPassNoLegalMoves` holds priority when
   any zone has at least one legal action and auto-passes with `NoLegalActions`
   only when all zones are zero.
2. `prove_host_validation_only_never_exposes_opponent_decklist`: Proves that
   for any `viewer_seat != owner_seat` under `HostValidationOnly`, the
   projection mask is redacted and exposes zero commanders, zero
   library/decklist cards, and zero validation messages.
