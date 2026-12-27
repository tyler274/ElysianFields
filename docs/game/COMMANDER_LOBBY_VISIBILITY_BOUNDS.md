# Commander Lobby Host Authority, Visibility & Ready-Lock Bounds

`ef-commander-lobby::lobby_visibility_rule0_and_ready_bounds` provides pure-integer, zero-Bevy, `wasm32`-clean host authority, decklist visibility, pod seat capacity, and ready-lock launch guards reusing `ef_mtg_deckbuilder::DecklistVisibility` (zero duplicate enum) and `ef_match_controller::fnv1a_64` (zero new local hash helper).

## Guarantees

- **Pod Capacity (`2..=4`) & Host Authority**: `validate_pod_seat_count_pure` and `authorize_host_action_pure` fail closed on invalid pod sizes, out-of-bounds seats, and non-host administrative actions.
- **Decklist Visibility Gating**: `can_viewer_inspect_decklist_pure` lets owners view their own decklist and lets the host validator check legality even under `DecklistVisibility::Closed`, while hiding closed lists from opponents and spectators.
- **Ready-Check Lock & Launch Gate**: `LobbyLaunchGuardState` freezes seat readiness and visibility once locked and requires Rule 0 consensus, ready lock, all active seats ready, and all decks host-validated before launch.

## Formal Proof Harnesses

- `kani_closed_visibility_blocks_opponents_and_host_only_auth`: proves closed visibility hides lists from non-owner non-host viewers and non-host auth fails closed.
- `kani_pod_launch_requires_bounds_ready_validated_and_lock`: proves launch succeeds strictly when bounds, Rule 0 consensus, ready lock, ready mask, and validation mask all hold.
