# G135 Proof Ratchet VIII Sweep Report (500 Zero-Escape Kani Milestone)

Verification sweep covering all 12 new G135.2-G135.13 `*_bounds.rs` modules
(24 unconditional `#[cfg(kani)]` harnesses), crossing the 500 zero-escape
Kani harness milestone.

## Ratchet Bump

- `formal/proof-ratchet.json`: `kani_harnesses` bumped `476` -> **`500`** (`+24`).
- `verus_proof_fns`: `76` (unchanged).
- `lean_theorems`: `123` (unchanged).
- `forbid_unsafe_game_crates`: `181`.

## Audited Modules & Harnesses (0 Escape Primitives)

| Module | Commit | Harnesses | Escapes |
| --- | --- | --- | --- |
| `crates/ef-asset-baker/src/asset_hash_and_lod_manifest_bounds.rs` | `c5fbf56` | `kani_lower_hex_and_lod_chain_monotonic`, `kani_manifest_byte_accumulation_overflow_safe` | 0 |
| `crates/ef-audiobook-cast-export/src/voice_profile_commercial_gate_and_cue_bounds.rs` | `3c830ef` | `verify_commercial_voice_gate_fails_closed`, `verify_audio_cue_window_and_gain_bounds` | 0 |
| `crates/ef-board-clarity-governor/src/token_stack_grouping_and_cap_bounds.rs` | `1574944` | `proof_visible_overflow_split_and_badge_conserved`, `proof_group_sum_conservation_no_dropped_tokens` | 0 |
| `crates/ef-commander-chaos-simulator/src/chaos_pod_turn_cap_and_seed_bounds.rs` | `243bcb7` | `kani_pod_player_turn_cap_and_seed_bounds`, `kani_token_storm_budget_and_cap_invariants` | 0 |
| `crates/ef-commander-permutation-matrix/src/card_corpus_coverage_and_permutation_bounds.rs` | `239ae10` | `kani_coverage_bps_checked_bounded_and_monotonic`, `kani_shard_partition_disjoint_and_conserves_total` | 0 |
| `crates/ef-divergent-universe-equations/src/equation_activation_and_blessing_cap_bounds.rs` | `4f8525a` | `prove_blessing_cap_and_activation_monotonic`, `prove_synergy_multiplier_bps_bounded_and_monotonic` | 0 |
| `crates/ef-raccoon-betrayal-director/src/betrayal_bounty_and_truce_timer_bounds.rs` | `4fe0b51` | `prove_bounty_pool_exact_conservation`, `prove_truce_timer_monotonic_and_self_betrayal_blocked` | 0 |
| `crates/ef-ranked-season-ops/src/rank_tier_decay_and_reward_bounds.rs` | `ad5e35e` | `verify_rating_decay_monotonic_and_floor_safe`, `verify_reward_claim_single_claim_and_cap_safe` | 0 |
| `crates/ef-render-viewport-plan/src/resolution_scale_and_pass_budget_bounds.rs` | `f97198a` | `prove_scaled_viewport_even_and_bounded`, `prove_pass_budget_allocation_never_exceeds_frame_budget` | 0 |
| `crates/ef-replay-theater-format/src/replay_chunk_crc_and_version_bounds.rs` | `2035efd` | `kani_chunk_version_and_payload_bounds_fail_closed`, `kani_chunk_crc_and_monotonic_sequence_enforced` | 0 |
| `crates/ef-rig-anim/src/skeleton_joint_and_spring_clamp_bounds.rs` | `d1a4a7e` | `kani_joint_clamp_and_chain_depth_bounds`, `kani_spring_step_overflow_free_and_bounded` | 0 |
| `crates/ef-vfx-summon/src/particle_budget_and_lod_bounds.rs` | `5712476` | `kani_particle_allocation_and_retirement_invariants`, `kani_lod_culling_and_burst_clamp_bounds` | 0 |

Static audit across all 12 source modules and 12 companion integration test
files checked every harness for unconditional proof-escape primitives with
**`0` hits**.

## Gate Results

- `python3 scripts/check_proof_ratchet.py` (post-bump): PASS (`kani_harnesses=500, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=181`).
- `python3 scripts/check_wall.py`: PASS (`2777 file(s) scanned, 0 violations`).
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`fnv1a_fn: 93`, `sha256_fn: 17`, `Direct External Deps: 0`, `decklist_visibility_enum: 2`, `merge_candidates: 2`).
