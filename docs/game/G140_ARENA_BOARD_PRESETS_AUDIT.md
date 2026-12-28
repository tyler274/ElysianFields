# G140.383: `ef-arena-board-presets` Safety, Bounds & Redaction Audit

## Scope

Audited `crates/ef-arena-board-presets/src/` for arithmetic overflow/underflow, `as` narrowing casts, non-finite float propagation, unchecked counter increments, redaction integrity, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`tokens.rs` (`normalize_counters`)**:
   - Replaced unchecked `*merged.entry(entry.kind).or_insert(0) += entry.count;` with `saturating_add` to prevent `u32` overflow panics in debug builds (and silent wraparound in release) when duplicate counter entries sum past `u32::MAX`.
2. **`tokens.rs` (`group_tokens`)**:
   - Removed `c.count as i32` truncation and unchecked `plus - minus` subtraction when computing `+1/+1` and `-1/-1` effective P/T deltas.
   - Now computes `let delta = i64::from(plus) - i64::from(minus);` and saturates/clamps `i64::from(power/toughness).saturating_add(delta)` into `[i32::MIN, i32::MAX]`, eliminating negative wraparound on counts above `i32::MAX`.
3. **`zones.rs` (`seat_summaries` and `view_for_seat`)**:
   - Replaced 6 unchecked `+= 1` increments (`graveyard_count`, `exile_face_up_count`, `exile_face_down_count`, `command_zone_count`, `total_in_zone_for_seat_filter`, `redacted_count`) with `.saturating_add(1)`.
4. **`layout.rs` (`NormalizedRect::center`)**:
   - Switched `self.x + self.width / 2` and `self.y + self.height / 2` to `.saturating_add(...)` so arbitrary out-of-viewport rectangles cannot overflow `u32`.
5. **`commander_weather_and_escrow.rs` (`solve_token_swarm_batches`)**:
   - Replaced unchecked `.sum()` over `u64` (`total_logical_tokens`, `tail_tokens`, `total_gpu_instances`, `overflow_hidden_instances`) with `.fold(0u64, |acc, v| acc.saturating_add(v))` so synthetic `GroupedTokenStack` entries with extreme `count` values cannot panic or wrap.
6. **`bevy_plugin.rs` (`rect_to_world_pos`)**:
   - Guarded `table_width` and `table_depth` with `.is_finite()` (falling back to `0.0`) so `NaN`/`Inf` dimensions cannot poison projected `Vec3` coordinates.

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
- All `src/*.rs` files are pure ASCII with zero raw Unicode em/en dashes.
- Face-down Exile redaction in `zones.rs` hides `display_id` (replaced with `hidden-seat{owner}-{seq}`), `name`, `mana_value`, `card_type`, `subtypes`, `colors`, `rules_tags`, and `command_tax_*`, and blocks search/type/color predicate leaks.
- All 4 Kani harnesses (`commander_weather_and_escrow.rs` and `preset_budget_and_theme_bounds.rs`) remain intact with zero assumption-escape primitives.

## Regression Tests

Added `crates/ef-arena-board-presets/tests/g140_arena_board_presets_audit_tests.rs` covering:
- `normalize_counters_saturates_at_u32_max`
- `group_tokens_large_counters_never_wrap_negative`
- `zone_browser_redacts_face_down_exile_and_blocks_content_leaks`
- `normalized_rect_center_saturates_extreme_coords`
- `solve_token_swarm_batches_saturates_huge_synthetic_counts`
- `rect_to_world_pos_sanitizes_non_finite_table_dimensions` (`#[cfg(feature = "bevy-plugin")]`)

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-arena-board-presets -- --check`
- `cargo clippy -j 2 -p ef-arena-board-presets --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-arena-board-presets --lib --test g140_arena_board_presets_audit_tests --test g140_arena_board_presets_qa_tests --test board_presets_tests --test commander_weather_and_escrow_tests --test preset_budget_and_theme_bounds_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
