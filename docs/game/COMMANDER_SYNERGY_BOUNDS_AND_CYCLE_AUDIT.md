# Commander Synergy Graph Bounds & Cycle Audit

## Overview

Module `crates/ef-commander-synergy-graph/src/bounds_and_cycle_audit.rs` adds
DoS-bounded, pure-integer, `wasm32`-clean verification guards complementing
`analyzer.rs`:

1. **Max-Node/Edge DoS Bounds & Duplicate-Edge Rejection (`BoundedSynergyGraph`)**
   - Backed by `BTreeSet` / `BTreeMap` (zero `HashMap`).
   - Enforces `MAX_SYNERGY_NODES = 256` and `MAX_SYNERGY_EDGES = 2_048`.
   - Rejects duplicate nodes, self-loops, unknown endpoints, duplicate edges,
     and weights above `BPS_SCALE` (`10_000`).
2. **Pure-Integer BPS Synergy Weights & Saturation**
   - `add_combo_score_bps_pure` and `compute_combo_score_saturated_bps` enforce
     integer `0..=10_000` BPS saturation with zero floating-point arithmetic.
3. **Bounded Cycle Detection (`traverse_dependencies_bounded`)**
   - Insertion-order-independent Kahn topological traversal capped at
     `min(max_steps, MAX_SYNERGY_TRAVERSAL_STEPS)` (`512`).
   - Returns explicit `StepBudgetExceeded` or `CycleDetected`.
   - Reuses `crate::digest::fnv1a_64` for canonical digests.
4. **Kani Proof Harnesses**
   - `kani_synergy_bps_saturation_and_bounds` (zero assumption escapes).
   - `kani_traversal_step_budget_never_exceeded` (zero assumption escapes).
