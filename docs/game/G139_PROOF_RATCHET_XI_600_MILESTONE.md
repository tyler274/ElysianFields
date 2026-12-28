# G139 Proof Ratchet XI Sweep (614 Zero-Escape Kani Milestone)

Audit range: `c2d2ae5..2b29e945`.

- Previous baseline: `kani_harnesses = 578`
- New live verified count: `kani_harnesses = 614` (`+36` across `18` new modules)
- Unchanged ratchet fields: `verus_proof_fns = 76`, `lean_theorems = 123`
- `forbid_unsafe_game_crates = 190`
- Assumption-escape primitives across all 18 audited modules and 36 harnesses: `0`

## Audited Modules and Harnesses (`c2d2ae5..2b29e945`)

| Module | Harnesses | Escapes |
| --- | --- | --- |
| `crates/ef-diff-triad-harness/src/triad_diff_mismatch_and_budget_bounds.rs` | `proof_triad_parity_accounting_and_zero_budget_fail_closed`, `proof_mismatch_rate_bps_bounded_and_exact` | 0 |
| `crates/ef-gpu-cloth-hair-compute/src/workgroup_dispatch_and_strand_bounds.rs` | `kani_workgroup_dispatch_within_webgpu_limit`, `kani_strand_caps_and_buffer_bytes_overflow_safe` | 0 |
| `crates/ef-gpu-golden/src/golden_psnr_threshold_and_rect_bounds.rs` | `kani_psnr_threshold_clamp_and_monotonic_ratchet`, `kani_rect_containment_overflow_safe_and_nonzero` | 0 |
| `crates/ef-gpu-pathtrace-tabletop/src/restir_reservoir_and_bounce_bounds.rs` | `kani_restir_m_cap_and_ray_bounce_bounds`, `kani_vram_tile_buffer_bytes_overflow_safe` | 0 |
| `crates/ef-live-release-gate/src/release_gate_quorum_and_verdict_bounds.rs` | `kani_quorum_fail_closed_and_verdict_downgrade_monotonic`, `kani_release_gate_accounting_exact_conservation` | 0 |
| `crates/ef-loom-concurrency/src/epoch_slot_and_backpressure_bounds.rs` | `kani_backpressure_watermarks_and_epoch_slot_bounds`, `kani_queue_flow_exact_conservation` | 0 |
| `crates/ef-migration-rehearsal/src/migration_step_and_rollback_bounds.rs` | `kani_migration_monotonic_step_and_rollback_exact`, `kani_rehearsal_row_count_conservation_exact` | 0 |
| `crates/ef-mtg-catalog-scale/src/catalog_shard_and_lookup_bounds.rs` | `kani_shard_routing_and_cache_capacity_bounds`, `kani_lookup_page_bounds_and_overflow_safe` | 0 |
| `crates/ef-mtg-cr/src/cr_section_number_and_subrule_bounds.rs` | `kani_cr_section_and_subrule_bounds_exact`, `kani_canonical_rule_sort_key_strictly_order_preserving` | 0 |
| `crates/ef-mtg-full-rules-audit/src/audit_rule_coverage_and_pass_bounds.rs` | `kani_rule_audit_conservation_and_zero_total_fail_closed`, `kani_rule_audit_bps_coverage_bounds_and_partition` | 0 |
| `crates/ef-mtg-scenario-dsl/src/scenario_step_and_assertion_bounds.rs` | `kani_scenario_step_cap_and_monotonic_index`, `kani_assertion_ledger_exact_conservation` | 0 |
| `crates/ef-oracle-ability-synthesizer/src/ability_ast_depth_and_cost_bounds.rs` | `kani_ast_depth_and_node_budget_clamping`, `kani_mana_cost_synthesis_overflow_safe_and_bounded` | 0 |
| `crates/ef-oracle-rule-compiler/src/rule_bytecode_and_op_cap_bounds.rs` | `kani_instruction_cap_and_jump_target_bounds`, `kani_fuel_budget_clamp_and_step_conservation` | 0 |
| `crates/ef-pvpve-raccoon-mode/src/betrayal_and_extraction_pool_bounds.rs` | `kani_extraction_pool_conservation_and_starter_protection`, `kani_betrayal_cooldown_and_stack_bounds` | 0 |
| `crates/ef-recursive-subgame-engine/src/subgame_depth_and_stack_bounds.rs` | `kani_subgame_depth_clamp_and_push_pop_symmetry`, `kani_subgame_card_partition_and_restoration_conservation` | 0 |
| `crates/ef-scryfall-bulk-ingest/src/bulk_ingest_chunk_and_schema_bounds.rs` | `kani_scryfall_chunk_and_cursor_overflow_safe`, `kani_scryfall_ingest_accounting_exact_conservation` | 0 |
| `crates/ef-set-ingest-cli/src/manifest_entry_and_collector_bounds.rs` | `proof_manifest_cap_and_collector_number_bounds`, `proof_ingest_accounting_conservation_exact` | 0 |
| `crates/ef-studio-cli-bridge/src/ipc_frame_and_timeout_bounds.rs` | `proof_ipc_frame_clamp_and_header_payload_exact`, `proof_timeout_ms_clamp_and_expiry_bounds` | 0 |

## Verification

- `python3 scripts/check_proof_ratchet.py`: PASS (`kani_harnesses=614, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=190`)
- `python3 scripts/check_wall.py`: PASS
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS
