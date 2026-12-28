# G140 Proof Ratchet XIV Sweep (708 Harnesses, 100% Game-Crate Coverage)

Baseline commit: `9abd640c` (`700` harnesses)
Target commit: `09b4ca85` (`708` harnesses, `+8` across `4` modules)

## Ratchet Totals

| Metric | Previous | Current | Delta |
| --- | --- | --- | --- |
| `kani_harnesses` | 700 | 708 | +8 |
| `verus_proof_fns` | 76 | 76 | 0 |
| `lean_theorems` | 123 | 123 | 0 |
| `forbid_unsafe_game_crates` | 195 | 195 | 0 |

All `4` audited modules added in `9abd640c..09b4ca85` contain **0** assumption-escape primitives, completing **100% zero-escape Kani coverage across all game crates**.

## Audited Modules and Harnesses (4 modules, 8 harnesses)

| Module | Count | Harnesses |
| --- | --- | --- |
| `crates/m1-streaming-perf/src/streaming_budget_and_eviction_bounds.rs` | 2 | `kani_frame_stream_budget_and_prefetch_queue_bounds`, `kani_cache_eviction_conservation_exact` |
| `crates/m1-text-i18n/src/glyph_run_and_wrap_bounds.rs` | 2 | `kani_wrap_width_and_bidi_run_cap_bounds`, `kani_utf8_safe_prefix_truncation_never_splits_scalar` |
| `crates/m1-web-delivery/src/bundle_budget_and_cache_ttl_bounds.rs` | 2 | `proof_wasm_bundle_budget_and_cache_ttl_bounds`, `proof_bundle_chunk_count_ceiling_exact_and_bounded` |
| `crates/ef-arena-bevy-gui/src/gui_layout_and_modal_bounds.rs` | 2 | `kani_screen_vertical_bands_strictly_non_overlapping`, `kani_modal_rect_clamp_contained_and_overflow_safe` |

## Verification

- `python3 scripts/check_proof_ratchet.py`: PASS before and after bumping `kani_harnesses` to `708`.
- `python3 scripts/check_wall.py`: PASS.
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (`merge_candidates: 0`, `direct_external_deps: 0`).
