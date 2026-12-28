# G140.157: Commander Synergy Graph Bounds, Cycle & Digest QA

Scope: headless pure-Rust QA coverage for `crates/ef-commander-synergy-graph`
verifying edge-weight and graph DoS bounds, partial-cycle detection, diamond
DAG topological ordering, edge-cap exhaustion, and deterministic showcase digests.

## Covered Invariants

1. **Edge Weight, Graph Limit & Traversal Budget Predicates** (`edge_weight_bounds_graph_limits_and_traversal_budget_predicates`)
   - Verifies `check_graph_limits_pure` inclusive limits (`MAX_SYNERGY_NODES`,
     `MAX_SYNERGY_EDGES`, `usize::MAX`), `check_traversal_budget_pure` cap clamping at
     `MAX_SYNERGY_TRAVERSAL_STEPS`, `clamp_synergy_bps`, and `add_combo_score_bps_pure` /
     `compute_combo_score_saturated_bps` saturation at `10_000` bps.
   - Verifies pure-ASCII `Display` output across all `SynergyAuditError` variants.

2. **Empty Graph, Diamond DAG, Partial Cycle & Serde Round-Trip** (`empty_graph_diamond_dag_partial_cycle_and_serde_roundtrip`)
   - Verifies empty graph traversal (`ordered_nodes.is_empty()`, `steps_executed == 0`).
   - Verifies diamond DAG plus isolated node topological order, `canonical_digest`,
     and JSON round-trip of `BoundedSynergyGraph` and `SynergyTraversalSummary`.
   - Verifies partial cycle detection reports exact `remaining_nodes == 2`.

3. **Edge Limit Exhaustion** (`edge_limit_exhaustion_fails_closed`)
   - Inserts `MAX_SYNERGY_EDGES` (`2_048`) valid edges and verifies the next insertion
     fails closed with `SynergyAuditError::EdgeLimitExceeded` without growing `edge_count`.

4. **Showcase Report Ranking, Digest & Tamper Rejection** (`showcase_synergy_report_ranking_digest_and_tamper_rejection`)
   - Verifies `showcase_commander_synergy_graph()` and JSON output are byte-identical
     and pure ASCII, `verify_report_digest` accepts valid reports and rejects tampered
     `present_combos`, and BPS metrics remain `<= 10_000`.

## Fixed Defect

- `BoundedSynergyGraph::edge_weights` (`BTreeMap<(u32, u32), u16>`) previously failed
  `serde_json::to_string` with `"key must be a string"` on any non-empty graph.
  Fixed via a deterministic `#[serde(with = "serde_edge_weights")]` sorted entry-array
  adapter while preserving the `BTreeMap<(u32, u32), u16>` field type and visibility;
  non-empty graphs now round-trip losslessly with identical `canonical_digest` and
  post-restore traversal output.

## Verification Files

- `crates/ef-commander-synergy-graph/tests/g140_commander_synergy_graph_qa_tests.rs`
- `docs/game/G140_COMMANDER_SYNERGY_GRAPH_QA.md`
