# G140.144 QA: `ef-mana-autotapper-ux`

Clean-room integration QA suite verifying optimal mana tapping, painland and
dual-pip preservation, undo snapshot safety, manual lock guards, and
deterministic FNV-1a digest invariants.

## Test File

- `crates/ef-mana-autotapper-ux/tests/g140_mana_autotapper_ux_qa_tests.rs`

## Coverage

1. `painland_dual_pip_preservation_and_score_ordering`: verifies strict
   `score_source_penalty` ordering from basic lands through sacrifice sources,
   dual-pip `{W}{U}` payment preserving dual fixers and painlands at zero life
   cost under blue hand demand, and `commander_tax_pure` / exact payment bounds
   including clamping at `MAX_COMMANDER_CASTS`.
2. `undo_snapshot_safety_full_control_and_excluded_sources`: verifies
   `UndoSnapshot::restore()` recovery of floating mana, sorted untapped source
   IDs (excluding already-tapped sources), and life total across low-life
   Phyrexian + painland payments, `FullControlMode::Enabled` bypass, excluded
   source fail-closed `Unpayable` handling, Commander solver `LockConflict`
   rejection for ineligible/missing `ForceTap` IDs, and bitmask claim guards.
3. `deterministic_digest_json_roundtrip_and_showcase_invariants`: verifies
   order-independent deterministic digests across `AutoTapPlanner::plan_payment`
   and `solve_minimal_autotap`, digest sensitivity on mutation, lossless
   pure-ASCII `TapPreview` JSON round-trips, and deterministic
   `showcase_mana_autotapper_json()` output.
