# Proof Ratchet V Sweep Report

Recorded on branch `feat/g132-proof-ratchet-v-sweep` off `f0b30cf`.

## Updated Ratchet Baseline (`formal/proof-ratchet.json`)

| Metric | Previous | Updated | Status |
| --- | ---: | ---: | --- |
| `kani_harnesses` | `408` | `438` | PASS (`+30`) |
| `verus_proof_fns` | `76` | `76` | PASS (unchanged) |
| `lean_theorems` | `123` | `123` | PASS (unchanged) |
| `forbid_unsafe_game_crates` | `180` | `180` | PASS (reported by script) |

## Assumption-Escape Audit

A static code-only scan (line comments stripped) across all `190` Rust files containing `#[cfg(kani)]` / `#[kani::proof]` harnesses checked all `438` verified harness functions (`408` prior baseline + `30` newly merged across `15` modules):

- **New G131.10-G131.14 & G132.1-G132.11 harness modules (`15` files, `30` harnesses)**: **`0` escape hits** (`kani::`+`assume(`, `assume_precondition`, and proof-escape keywords).
- **Pre-existing non-harness string hits**: `crates/ef-engine-mcp/src/tools.rs` matches static proof-scanner token lists inside MCP tool code (outside any `#[kani::proof]` body); confirmed `0` escape calls inside `#[kani::proof]` functions.

### Audited New Harness Modules (`15` modules, `30` harnesses)

- `ef-card-renderer-core::card_frame_layout_and_text_fit_bounds` (`2`): `kani_rects_overlap_symmetric_and_disjoint_canonical`, `kani_oracle_font_step_down_bounded_and_monotonic`
- `ef-combat-choreography-ux::combat_damage_and_trample_bounds` (`2`): `kani_cr510_pair_assignment_conserves_damage_and_trample`, `kani_double_strike_split_conservation_and_bounds`
- `ef-deck-share-diff-ux::deck_diff_conservation_and_export_bounds` (`2`): `proof_symmetric_deck_diff_conservation`, `proof_export_sanitizer_blocks_controls_and_markup`
- `ef-format-ruleset-engine::custom_banlist_and_color_identity_bounds` (`2`): `verify_wubrg_color_identity_subset_and_offending_bits`, `verify_rule0_banlist_override_precedence_and_fail_closed`
- `ef-mana-autotapper-ux::autotapper_cost_conservation_bounds` (`2`): `kani_no_double_tap_and_mask_conservation`, `kani_commander_tax_and_exact_payment_sound`
- `ef-mechanic-explainer::tooltip_depth_and_cr_citation_bounds` (`2`): `proof_tooltip_depth_cap_never_exceeds_three`, `proof_cr_rule_validation_rejects_out_of_range`
- `ef-mobile-touch-shell::touch_gesture_and_safe_area_bounds` (`2`): `prove_safe_area_and_tap_target_contained`, `prove_drag_hysteresis_and_swipe_velocity_bounded`
- `ef-mtg-tournament::swiss_pairing_and_tiebreaker_bounds` (`2`): `verify_tiebreaker_33pct_floor_and_bye_conservation`, `verify_repeat_pair_guard_and_omw_bounds`
- `ef-mulligan-keep-coach::opening_hand_keep_score_bounds` (`2`): `prove_keep_score_bounded_and_structural_caps_hold`, `prove_london_mulligan_ev_delta_bounded_and_free_dominates`
- `ef-rich-card-text::mana_symbol_and_reminder_wrap_bounds` (`2`): `proof_symbol_run_width_monotone_and_exact`, `proof_line_fit_predicate_never_overflows_or_exceeds_width`
- `ef-sideboard-bo3-ux::bo3_match_timer_and_swap_audit` (`2`): `kani_sideboard_timer_capped_monotonic_and_autolocks`, `kani_bo3_swap_conserves_total_and_bounds`
- `ef-stack-trigger-ux::lifo_order_and_apnap_trigger_bounds` (`2`): `proof_apnap_distance_places_active_player_bottom`, `proof_split_second_and_depth_cap_fail_closed`
- `ef-tabletop-hand-layout::hand_fan_overlap_and_hit_bounds` (`2`): `prove_hand_fan_slot_clipped_and_nonzero_hitbox`, `prove_hand_fan_hover_z_isolation_and_strict_order`
- `ef-tabletop-shortcuts-a11y::keybind_conflict_and_focus_ring_bounds` (`2`): `verify_keybind_chord_uniqueness_and_conflict_guard`, `verify_aria_throttle_cooldown_and_wcag_bounds`
- `ef-turn-phase-cinema-ux::phase_transition_and_stop_clock_bounds` (`2`): `kani_12_step_fsm_roundtrip_and_skip_terminates`, `kani_extra_turn_lifo_cap_and_reduced_motion_zero_delay`

## Verification Gates

- `python3 scripts/check_proof_ratchet.py` (post-bump): PASS (`kani_harnesses=438, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=180`)
- `python3 scripts/check_wall.py`: PASS (`2712` files scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`direct_external_deps_count: 0`, `merge_candidates: 2`)
