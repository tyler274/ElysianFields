# Proof Ratchet VI Sweep Report

Recorded on branch `feat/g133-proof-ratchet-vi-sweep` off `4d6c307`.

## Updated Ratchet Baseline (`formal/proof-ratchet.json`)

| Metric | Previous | Updated | Status |
| --- | ---: | ---: | --- |
| `kani_harnesses` | `438` | `456` | PASS (`+18` counted by script; `20` total audited) |
| `verus_proof_fns` | `76` | `76` | PASS (unchanged) |
| `lean_theorems` | `123` | `123` | PASS (unchanged) |
| `forbid_unsafe_game_crates` | `180` | `180` | PASS (reported by script) |

## Assumption-Escape Audit

A static code-only scan (line comments stripped) across all `10` newly added `G133.2`-`G133.11` harness modules (`20` total `#[kani::proof]` harnesses) confirmed **`0` assumption-escape hits** (`kani::`+`assume`, `assume_precondition`, `sorry`, `admit`, `axiom`):

- `bevy-gemcut-core::gemcad_optics_and_intaglio_relief_bounds` (`2`): `proof_index_gear_and_symmetry_fold_exact`, `proof_snell_dispersion_and_ascendancy_bounded`
- `ef-commander-lobby::lobby_visibility_rule0_and_ready_bounds` (`2`): `kani_closed_visibility_blocks_opponents_and_host_only_auth`, `kani_pod_launch_requires_bounds_ready_validated_and_lock`
- `ef-crossplatform-perf-hud::vram_estimator_and_frametime_budget_bounds` (`2`): `prove_vram_estimate_conserves_components_and_tiers`, `prove_frametime_budget_monotonic_and_sound`
- `ef-mtg-bot-ai::mulligan_mana_and_combat_eval_bounds` (`2`): `verify_mana_reservation_and_search_depth_bounds`, `verify_lethal_detection_and_draw_odds_monotonicity`
- `ef-card-search-filter::arena_query_parser_and_filter_bounds` (`2`): `proof_arena_clause_limits_exact`, `proof_arena_ci_subset_and_mv_cap_exact`
- `ef-commander-deck-compiler::partner_ci_and_basic_land_bounds` (`2`): `verify_partner_ci_union_and_subset_monotonic`, `verify_copy_cap_and_100_card_conservation`
- `ef-tutorial-campaign-coach::step_gate_and_skip_unlock_bounds` (`2`): `prove_step_gate_strict_monotonic_and_no_prereq_skip`, `prove_hint_cooldown_and_skip_all_preserves_vault`
- `ef-story-campaign-ux::spoiler_firewall_and_branch_bounds` (`2`): `proof_story_cursor_never_leaks_future_chapters`, `proof_book_gate_blocks_all_pre_5a_spoilers`
- `ef-match-stats-profile-ux::mmr_elo_and_history_ring_bounds` (`2`): `kani_elo_update_clamped_and_delta_bounded`, `kani_win_rate_bps_safe_zero_and_bounded`
- `ef-deck-upgrade-advisor::mana_curve_and_gem_upgrade_bounds` (`2`): `proof_pip_ratio_and_curve_health_bounded`, `proof_gem_upgrade_priority_bounded_and_peak_zero`

Across all `200` workspace Rust files containing `#[kani::proof]`, the only non-comment matches for escape tokens remain pre-existing scanner string literals in `crates/ef-engine-mcp/src/tools.rs` (outside any proof body).

## Finding: `check_proof_ratchet.py` Scanner Blind Spot (`456` vs `458`)

`scripts/check_proof_ratchet.py` counts **`456`** instead of **`458`** because `_strip_rust_comments_and_strings` does not skip Rust character/byte literals containing a double quote (`b'"'` / `'"'`). In `crates/ef-card-search-filter/src/arena_query_parser_and_filter_bounds.rs` (lines 161, 165, 194, 195, 216), the odd count of quote char literals leaves string-stripping mode active through EOF, masking both `#[kani::proof]` harnesses (`stripped_count=0`). This report leaves `scripts/check_proof_ratchet.py` untouched (out of scope) and sets `kani_harnesses` to the exact live script output **`456`**. Follow-up: handle char/byte literals in `_strip_rust_comments_and_strings` and re-bump `456 -> 458`.

## Verification Gates

- `python3 scripts/check_proof_ratchet.py` (post-bump): PASS (`kani_harnesses=456, verus_proof_fns=76, lean_theorems=123, forbid_unsafe_game_crates=180`)
- `python3 scripts/check_wall.py`: PASS (`2733` files scanned, `0` violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`direct_external_deps_count: 0`, `merge_candidates: 2`)
