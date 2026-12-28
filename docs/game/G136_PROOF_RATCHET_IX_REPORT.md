# G136 Proof Ratchet IX Sweep Report (522 Zero-Escape Kani Milestone)

Verification sweep covering all 11 merged G136 `*_bounds.rs` modules since
`ff8f3ee` (22 unconditional `#[cfg(kani)]` harnesses), advancing the workspace
from 500 to 522 zero-escape Kani harnesses.

## Ratchet Bump

- `formal/proof-ratchet.json`: `kani_harnesses` bumped `500` -> **`522`** (`+22`).
- `verus_proof_fns`: `76` (unchanged).
- `lean_theorems`: `123` (unchanged).
- `forbid_unsafe_game_crates`: `182` (`+1`).

## Audited Modules & Harnesses (0 Escape Primitives)

| Module | Commit | Harnesses | Escapes |
| --- | --- | --- | --- |
| `crates/avian-fluid-sim/src/fluid_particle_and_wetness_bounds.rs` | `4987604` | `proof_fluid_pool_spawn_retire_conserved`, `proof_wetness_runoff_and_evaporation_invariants` | 0 |
| `crates/bevy-binaural-dsp/src/hrtf_delay_and_gain_bounds.rs` | `444fb99` | `prove_itd_clamp_and_thunder_delay_monotonic`, `prove_ild_gain_clamp_and_mix_limiter_bounded` | 0 |
| `crates/ef-arena-telemetry-hud/src/telemetry_window_and_frame_budget_bounds.rs` | `a76be0e` | `kani_telemetry_window_and_percentile_ordering`, `kani_frame_budget_alert_tier_monotonic_and_clamped` | 0 |
| `crates/ef-asset-pipeline/src/import_manifest_and_hash_bounds.rs` | `d05cb57` | `kani_stage_transition_strictly_forward`, `kani_batch_cap_and_byte_accumulation_safe` | 0 |
| `crates/ef-asset-streaming/src/streaming_budget_and_mip_residency_bounds.rs` | `96e0dff` | `kani_residency_budget_and_eviction_bounds`, `kani_mip_monotonic_and_io_queue_cap_bounds` | 0 |
| `crates/ef-asset-swap-orchestrator/src/swap_rollback_and_slot_bounds.rs` | `cbfcd8b` | `kani_swap_slot_cap_and_atomic_rollback_restores`, `kani_swap_commit_preserves_distinct_handles_and_epoch` | 0 |
| `crates/ef-boundaries/src/boundary_clamp_and_zone_bounds.rs` | `45207cb` | `kani_boundary_clamp_and_layer_isolation_sound`, `kani_boundary_budget_conservation_never_exceeds_limit` | 0 |
| `crates/ef-card-summon-3d-fx/src/summon_timeline_and_fx_cap_bounds.rs` | `fbb48cc` | `kani_summon_timeline_monotonic_and_bounded`, `kani_emitter_cap_and_reduced_motion_flash_bounded` | 0 |
| `crates/ef-commander-deck-harvester/src/harvester_quota_and_dedup_bounds.rs` | `af0b1e7` | `kani_quota_clamp_and_rate_bucket_conservation`, `kani_harvester_accounting_and_quota_invariants` | 0 |
| `crates/ef-commander-rules-bridge/src/rules_action_and_priority_bounds.rs` | `31ce9f8` | `prove_priority_rotation_and_autopass_termination`, `prove_legal_action_index_bounds_exact` | 0 |
| `crates/ef-corpus-ingestor-bridge/src/ingest_batch_and_checksum_bounds.rs` | `727e16d` | `kani_ingest_batch_size_and_monotonic_offset`, `kani_ingest_accounting_conservation_and_cap_safe` | 0 |

Static audit across all 11 source modules and their companion integration
test files checked every harness for unconditional proof-escape primitives
with **`0` hits**.

## Gate Results

- `python3 scripts/check_proof_ratchet.py` (post-bump): PASS (`kani_harnesses=522, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=182`).
- `python3 scripts/check_wall.py`: PASS (`2801 file(s) scanned, 0 violations`).
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn: 93`, `sha256_fn: 17`, `Direct External Deps: 0`, `decklist_visibility_enum: 2`, `merge_candidates: 2`).
