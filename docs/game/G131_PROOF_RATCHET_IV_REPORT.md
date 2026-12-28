# Proof Ratchet IV Sweep Report

Recorded on branch `feat/g131-proof-ratchet-iv-sweep` off `7db8d73`.

## Updated Ratchet Baseline (`formal/proof-ratchet.json`)

| Metric | Previous | Updated | Status |
| --- | ---: | ---: | --- |
| `kani_harnesses` | `352` | `408` | PASS (`+56`) |
| `verus_proof_fns` | `76` | `76` | PASS (unchanged) |
| `lean_theorems` | `123` | `123` | PASS (unchanged) |
| `forbid_unsafe_game_crates` | `180` | `180` | PASS (reported by script) |

## Assumption-Escape Audit

A static code-only scan (line comments stripped) across all `167` Rust files containing `#[cfg(kani)]` / `#[kani::proof]` harnesses checked for `kani::` + `assume(`, `assume_precondition`, and proof-escape keywords across every harness scope:

- **Escape hits detected**: `0`
- **All 25 recently merged modules** (`50` newly added harnesses verified individually by name, plus `6` additional harnesses counted by `scripts/check_proof_ratchet.py` including attributed `#[kani::unwind(...)]` harnesses): `0` escapes.

### Audited Recent Harness Modules (`25` modules, `50` harnesses)

- `ef-arena-board-presets::preset_budget_and_theme_bounds` (`2`): `verify_vram_tier_clamping_and_monotonic_caps`, `verify_palette_id_and_reduced_motion_override`
- `ef-arena-client-ux::draw_odds_and_autopass_ux` (`2`): `kani_autopass_ux_never_passes_with_legal_moves_or_disabled`, `kani_hypergeom_endpoints_exact_and_bounded`
- `ef-arena-ux::mulligan_and_turn_stop_ux` (`2`): `verify_london_mulligan_and_bo3_conservation`, `verify_turn_stop_override_precedence`
- `ef-asset-prompt-forge::commercial_replacement_parity_audit` (`2`): `proof_coverage_bps_bounded_and_exact_endpoints`, `proof_commercial_parity_gate_fails_closed`
- `ef-audio-director::adaptive_soundscape_and_thunder_cues` (`2`): `kani_stem_crossfade_bounded_and_monotonic`, `kani_thunder_delay_safe_and_monotonic`
- `ef-card-assets::mana_glyph_and_keyword_explainer` (`2`): `proof_generic_mana_glyph_bounded_and_exact_pua`, `proof_bounded_keyword_cap_never_exceeds_max`
- `ef-cloth-hair-sim::hosiery_and_ipc_stability_bounds` (`2`): `prove_denier_opacity_monotonic_and_bounded`, `prove_ipc_barrier_and_garter_seam_bounds`
- `ef-commander-ai-playtest::complex_pod_qa_scenarios` (`2`): `verify_commander_tax_and_lethal_damage_exact`, `verify_visibility_mask_and_keep_score_monotonicity`
- `ef-commander-politics-hud::deal_escrow_and_monarch_bounds` (`2`): `kani_deal_expiration_and_self_goad_rejected`, `kani_crown_holder_conservation_at_most_one`
- `ef-commander-smart-bots::threat_eval_and_draw_odds_bounds` (`2`): `kani_four_player_threat_components_bounded_and_monotonic`, `kani_hypergeom_draw_odds_bounded_and_conserved`
- `ef-cosmetics-playmats::entitlement_and_foil_budget_bounds` (`2`): `proof_cosmetic_pay_to_win_stats_always_rejected`, `proof_foil_and_vram_budget_always_within_target_caps`
- `ef-deck-collection-manager::collection_wildcard_and_filter_bounds` (`2`): `proof_wildcard_craft_conserves_balance_and_caps_playset`, `proof_filter_mv_and_ci_subset_sound`
- `ef-draft-sealed-engine::pod_pick_and_pool_conservation` (`2`): `verify_draft_ring_bijection_and_pick_conservation`, `verify_sealed_pool_conservation_and_min_40`
- `ef-gpu-ecs-swarms::massive_token_swarm_compaction` (`2`): `proof_token_bucket_fold_and_unfold_conserve_exact`, `proof_dispatch_ceil_div_covers_all_elements_without_overflow`
- `ef-lapidary-extraction::intaglio_escrow_and_starter_protection` (`2`): `proof_starter_protected_and_two_seat_escrow_conserved`, `proof_failed_extraction_preserves_all_intaglio_unlocks`
- `ef-live-match-spectator-hud::delay_buffer_and_fow_projection` (`2`): `prove_anti_ghost_blocks_frames_newer_than_cutoff`, `prove_spectator_hidden_info_stripped_fail_closed`
- `ef-mtg-importer::universal_import_bounds_and_sanitization` (`2`): `kani_import_envelope_bounds_fail_closed`, `kani_commander_count_and_sanitized_byte_guard`
- `ef-mtg-mechanics::legend_saga_dfc_layer_guards` (`2`): `verify_legend_uniqueness_and_saga_progression`, `verify_dfc_flip_identity_and_cr613_layer_order`
- `ef-mtg-rules::autopass_and_token_scale_guards` (`2`): `prove_autopass_only_zero_actions_for_holder`, `prove_token_split_and_destroy_conserve_exact`
- `ef-procedural-card-art::kinetic_menu_art` (`2`): `proof_svg_byte_size_guard_exact`, `proof_svg_tag_allowlist_blocks_script_and_text`
- `ef-qa-corpus-extended::complex_board_state_qa` (`2`): `kani_token_wipe_conservation_and_autopass_safety`, `kani_monarch_goad_and_starter_card_immunity`
- `ef-quests-mastery-pass::quest_progress_and_reward_claim_bounds` (`2`): `prove_quest_progress_clamp_and_single_claim`, `prove_mastery_double_claim_rejected_and_tracks_isolated`
- `ef-replay-match-theater::replay_scrub_and_fow_perspective` (`2`): `prove_scrub_bounds_and_omniscient_live_blocked`, `prove_auto_bookmark_thresholds_exact`
- `ef-roguelike-run-engine::extraction_raid_and_loot_loop` (`2`): `verify_raid_conservation_and_immutable_protection`, `verify_raid_state_machine_and_slot_cap`
- `ef-voice-emote-director::emote_cooldown_and_commercial_voice_bounds` (`2`): `kani_emote_cooldown_and_mute_never_bypassed`, `kani_commercial_voice_preserves_canonical_fallback`

Note: A direct `#[kani::proof]\s*fn` regex matches `375` unattributed harnesses while `scripts/check_proof_ratchet.py` counts all `408` `#[kani::proof]` attributes across the workspace.

## Verification Gates

- `python3 scripts/check_proof_ratchet.py` (post-bump): PASS (`kani_harnesses=408, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=180`)
- `python3 scripts/check_wall.py`: PASS (`2679` files scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`direct_external_deps_count: 0`, `merge_candidates: 2`)
