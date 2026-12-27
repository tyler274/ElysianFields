# Subgame Boundary Isolation and Replacement-DAG Cycle Guards

Pure-Rust, zero-`unsafe`, `wasm32`-clean guard module in
`crates/ef-mtg-subgames/src/boundary_and_cycle_guards.rs`.

## Guarantees

1. **Subgame Boundary Isolation** (`validate_subgame_boundary`):
   - Blocks starter-deck mutations (`StarterDeckMutationBlocked`).
   - Blocks learned GemCAD/Intaglio design mutations (`LearnedDesignMutationBlocked`).
   - Blocks cross-boundary Ante escrow transfers (`AnteEscrowLeakageBlocked`).
   - Rejects duplicate ownership IDs (`DuplicateOwnershipId`) and unauthorized
     exiting cards (`CrossBoundaryCardLeakage`).
2. **Bounded Replacement-DAG Cycle Detection** (`resolve_replacement_dag_bounded`):
   - Uses deterministic Kahn topological ordering backed by `BTreeSet<(u16, u64)>`
     for insertion-order-independent `(priority_rank ASC, node_id ASC)` tiebreaks.
   - Returns explicit `ReplacementDagError::CycleDetected` on cycles and
     `ReplacementDagError::StepBudgetExceeded` when `max_steps` is exhausted.

## Verification

- `cargo fmt -p ef-mtg-subgames -- --check`
- `cargo clippy -p ef-mtg-subgames --all-targets --offline --locked -- -D warnings`
- `cargo check --target wasm32-unknown-unknown -p ef-mtg-subgames --offline --locked`
- `cargo test -p ef-mtg-subgames --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`

Two unconditional zero-escape `#[cfg(kani)]` harnesses prove step-budget
termination and total/antisymmetric canonical tiebreak ordering.
