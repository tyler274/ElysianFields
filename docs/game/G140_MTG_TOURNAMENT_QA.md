# G140.150 QA: `ef-mtg-tournament`

Clean-room integration QA suite verifying Swiss pairing invariants, bye and
tiebreaker conservation, Commander pod rotation and banlist/Ante isolation, and
standings determinism.

## Test File

- `crates/ef-mtg-tournament/tests/g140_mtg_tournament_qa_tests.rs`

## Coverage

1. `swiss_pairing_plan_validation_bye_selection_and_tiebreak_bounds`: verifies
   odd-round bye assignment goes to the lowest-ranked eligible player without a
   prior bye, `verify_swiss_round_plan` rejects duplicate entrants, wrong bye
   counts, repeated byes, self-pairings, and unknown participants, and extreme
   inputs preserve the `3_300..=10_000` bps tiebreaker bounds and monotonicity.
2. `commander_swiss_multi_pod_rotation_banlist_separation_and_determinism`:
   verifies multi-pod 4-player Commander seating, starter-deck protection
   (`starter_decks_at_risk == 0`), ban/unban hash separation, sorted rejection
   of Ante-mismatch and bad-hash entrants, order-independent FNV-1a pairing
   digests, round-over-round seat rotation, and pure-ASCII error/JSON output.
3. `swiss_standings_conservation_rematch_fallback_and_determinism`: verifies
   `DuelCommander1v1` and `Commander4p` Swiss determinism, match/win/loss
   conservation, strict standing sort order (`match_points` DESC, `omw_pct`
   DESC, `wins` DESC, `player_id` ASC), 4-player/4-round rematch fallback when
   rounds exceed unique opponents, and lossless pure-ASCII JSON round-trips.
