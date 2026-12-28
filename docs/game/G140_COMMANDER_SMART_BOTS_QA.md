# G140 Commander Smart Bots QA

Scope: `crates/ef-commander-smart-bots` integration test `tests/g140_commander_smart_bots_qa_tests.rs` (zero `src/`, `Cargo.toml`, or `Cargo.lock` edits).

## Verified Invariants

1. **Threat Assessment Determinism & Validation**:
   - `evaluate_four_player_pod_threats` rejects out-of-range viewer/opponent seat indices (`InvalidViewerSeat`, `InvalidSeatIndex`), excludes eliminated seats, returns `primary_target: None` when no active opponents remain, breaks ties deterministically by ascending `seat_index`, and waives truce discounts at `URGENT_COMMANDER_DAMAGE_THRESHOLD`.
2. **Archetype Differentiation & ASCII Safety**:
   - All five `BotPersonality::ALL` variants carry unique slugs, display names, and tuning profiles (`HertaComboControl` hand-size weighting, `JingYuanTokenAggro` aggression, `AventurineHighRollPolitics` monarch/deal weights, `StelleTrashPandaOpportunist` tapped-out pressure).
   - Every personality/situation pair in `BarkSituation` exposes a non-empty pure-ASCII bark pool.
3. **Empty-Set Legal-Action Fallback & Draw-Odds Bounds**:
   - `evaluate_table_threats` and `SmartCommanderBot::choose_action` handle empty `seats` snapshots across `Mulligan`, `ActiveGame`, and `GameOver` without panicking, falling back to `ClientCommand::PassPriority`.
   - `evaluate_draw_odds_checked` rejects `ZeroPopulation`, `SuccessesExceedPopulation`, `TooManyDrawsForWindow`, and `MinHitsUnsupported`, and accurately flags `min_hits == 0` guaranteed and `successes < min_hits` impossible queries.
4. **Deterministic Digest & Privacy**:
   - `estimate_public_only_threat_bps` produces identical outputs and `digest_u64` values regardless of hidden decklist/hand hints when `decklists_visible == false`, while reacting to public input changes.
   - `showcase_commander_smart_bots` produces deterministic `replay_digest` with `rejected_commands == 0` and `redaction_verified == true`; `showcase_commander_smart_bots_json` is pure ASCII with zero host/temp paths.
