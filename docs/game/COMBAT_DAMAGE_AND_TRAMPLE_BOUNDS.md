# Combat Damage CR 510 Conservation, Deathtouch, Trample & Double Strike

Pure-integer, zero-Bevy, `wasm32`-clean CR 510 combat damage assignment and
validation helpers in `ef-combat-choreography-ux::combat_damage_and_trample_bounds`.

## Design Invariants

- **Exact damage conservation**: Every assignment plan guarantees
  `sum(blocker_damage) + damage_to_defending_player == attacker_power` with zero
  damage creation or loss.
- **Deathtouch & Indestructible (CR 702.2b / 702.12b)**: Any blocker with
  positive remaining toughness has lethal threshold `1` under Deathtouch
  (already-lethal blockers require `0`). Indestructible prevents destruction
  without increasing the lethal damage required for blocker ordering or Trample.
- **Trample spillover (CR 702.19b)**: Excess damage reaches the defending player
  only when the attacker has Trample and every blocker has received lethal
  damage; otherwise excess damage stays assigned to blockers.
- **First Strike & Double Strike (CR 702.4 / 702.7)**: Splits combat damage
  across first-strike and regular steps and flags Commander lethal damage at
  `COMMANDER_LETHAL_DAMAGE` (`21`, CR 903.10a).
- **Deterministic digests**: Reuses `CombatKeywordFlags` and
  `ef_core::digest::fnv1a_64` via `crate::digest::fnv1a_64`.
- **Formal verification**: Two unconditional `#[cfg(kani)]` harnesses prove
  exact CR 510 pair conservation/Trample legality and Double Strike split
  conservation across all inputs.
