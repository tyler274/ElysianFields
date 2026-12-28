# G141.30 Autotapper & Combat Choreography UX QA

Crates (actual workspace names):
- `crates/ef-mana-autotapper-ux` (`tests/g141_autotapper_combat_qa.rs`)
- `crates/ef-combat-choreography-ux` (`tests/g141_autotapper_combat_qa.rs`)

## Verified Invariants

### `ef-mana-autotapper-ux`
1. **Minimal-tap priority & Commander tax conservation (`autotapper_cost_conservation_bounds.rs`)**:
   - `solve_minimal_autotap` taps `BasicOrColorless` sources before `DualLand`, `PainLand`, and `UtilityLand`, tracks `{2} * prior_commander_casts`, produces deterministic digests, and enforces unique non-double-tap bitmask claims.
   - Rejects duplicate `source_id` (`DuplicateSourceId`) and `> MAX_SOLVER_SOURCES` (`32`, `TooManySources`).
   - `commander_tax_pure` caps at `MAX_COMMANDER_CASTS` (`32`); `try_claim_source_slot_pure` blocks re-claims and slots `>= 32`.
2. **Hold-up reservations & manual overrides (`commander_autotap_solver.rs`, `planner.rs`)**:
   - `solve_commander_autotap` preserves declared instant-speed hold-up reservations (`Counterspell` `{U}{U}`) when feasible with deterministic `digest_fnv1a64`.
   - `force_hold_ids` locks out sources cleanly (returning `Unpayable` when no legal white source remains).
   - `FullControlMode::Enabled` skips automatic tapping, returns `ManualSelectionRequired`, and preserves the `UndoSnapshot` without mutating life or tapping sources.

### `ef-combat-choreography-ux`
1. **Ordered CR 510 combat damage conservation (`combat_damage_and_trample_bounds.rs`)**:
   - Verified `Deathtouch` (lethal threshold `1` when remaining toughness `> 0`), `Trample` spillover, `Lifelink` total gain, `Indestructible` (counts as lethal for assignment/Trample without destruction), and already-marked lethal toughness (`0` required).
   - Pure `assign_damage_pair_pure` without `Trample` routes excess damage back to blocker 0 while conserving total power.
2. **Manual assignment validator**:
   - Rejects `AssignmentLengthMismatch`, `TotalMismatch`, `NonLethalBeforeNextBlocker`, `ExcessToPlayerWithoutTrample`, and `TrampleWithoutLethalBlockers`, and accepts exact legal splits.
3. **First Strike / Double Strike & Commander lethal split**:
   - `strike_phase_plan_pure` activates first/regular steps accurately, checks `COMMANDER_LETHAL_DAMAGE` (`21`), and saturates `u32::MAX` Double Strike totals without wrapping.

## Follow-Up Fix (G141.35)

1. **Resolved**: In `crates/ef-combat-choreography-ux/src/combat_damage_and_trample_bounds.rs`, `validate_manual_combat_assignment` now accumulates `assigned_to_player` + `assigned_to_blockers` in `u128` (comparing against `u128::from(attacker_power)` while preserving `CombatDamageError::TotalMismatch` `u32` payload clamping). Over-assigned splits such as `[u32::MAX, 1]` and `[u32::MAX, 0]` + `player = 1` when `attacker_power == u32::MAX` now fail closed. Covered in `manual_assignment_validator_rejects_illegal_splits`.

## Verification Results

- `cargo fmt -p ef-combat-choreography-ux -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-combat-choreography-ux --all-targets -- -D warnings`: PASS (0 warnings, 0.80s)
- `cargo test -j 2 --offline --locked -p ef-combat-choreography-ux --lib --tests`: PASS (46/46)
- `python3 scripts/check_wall.py`: PASS (3540 file(s) scanned, 0 violations)
