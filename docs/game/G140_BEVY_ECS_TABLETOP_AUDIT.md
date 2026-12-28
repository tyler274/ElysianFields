# G140.396: `ef-bevy-ecs-tabletop` Safety, Bounds & Clean-Room Audit

## Scope

Audited `crates/ef-bevy-ecs-tabletop/src/` for non-finite float propagation, unbounded allocations, duplicate entity spawning, quaternion safety, ring-buffer caps, `#![forbid(unsafe_code)]`, pure-ASCII hygiene, and zero-escape Kani proofs. No `Cargo.toml`, `Cargo.lock`, or rules files were modified.

## Findings & Fixes

1. **`arc.rs` (`MAX_ARC_SAMPLES`, `arc_control_points`, `sample_cubic_bezier_arc`)**:
   - Added `MAX_ARC_SAMPLES = 256` (re-exported in `lib.rs`) and clamped `samples.min(MAX_ARC_SAMPLES)` to prevent unbounded allocation/OOM from crafted `TargetingArcEntity::sample_count`.
   - Wrapped computed Bezier control handles `p1`/`p2` and sampled `curve.position(t)` with `finite_or_zero` so extreme coordinates cannot overflow into `Inf`/`NaN`.
2. **`components.rs` (`TabletopCardPhysics::step` and doc comments)**:
   - Sanitized `rest_height`, `hover_lift`, `target_height`, `current_height`, `vertical_velocity`, `spring_stiffness`, and `spring_damping` at entry to `step`, and checked `next_velocity`/`next_height` finiteness after Euler integration (resetting cleanly to `target_height`/`0.0` on overflow).
   - Replaced 3 non-ASCII doc comment symbols (`U+00B0`, `U+03C0`) with pure ASCII (`deg`, `pi`).
3. **`events.rs` (`TabletopInteractionLog::push`, picking bridges)**:
   - Changed `if self.records.len() >= MAX_INTERACTION_LOG_LEN` to `while` so oversized buffers always drain down to the cap.
   - Wrapped `event.hit.position` in `bridge_pointer_drag_start` and `bridge_pointer_drag_drop` with `finite_or_zero`.
4. **`plugin.rs` (`step_card_physics_and_transforms`, `ingest_redacted_snapshot`, `export_ecs_snapshot`)**:
   - Switched `current_rot.slerp(target_rot, alpha).normalize()` to `normalize_or_identity(...)`.
   - Fixed duplicate `ObjectId` spawning within a single `RedactedTableSnapshot` by inserting newly spawned entities into `existing_by_id` immediately.
   - Enforced `MAX_TABLETOP_ENTITY_CAP` (`16_384`) for new spawns in `ingest_redacted_snapshot`.
   - Guarded `height_tenths_mm` conversion in `export_ecs_snapshot` with `.is_finite()` and `.clamp(i32::MIN as f32, i32::MAX as f32)`.
5. **`states.rs` (doc comments)**:
   - Replaced 2 raw `U+2013` en dashes (`CR 500-514`) with ASCII `-`.

## Verified Clean

- `#![forbid(unsafe_code)]` enabled at crate root (`src/lib.rs`).
- All 8 `src/*.rs` files are now strictly pure ASCII with zero raw Unicode dashes.
- Zero duplicate hash helpers (`plugin.rs` reuses `ef_commander_live_session::fnv1a_64`).
- Both zero-escape `#[cfg(kani)]` harnesses in `tabletop_pool_and_batch_sync_bounds.rs` remain intact.

## Regression Tests

Added `crates/ef-bevy-ecs-tabletop/tests/g140_bevy_ecs_tabletop_audit_tests.rs` (4 tests):
- `bezier_arc_caps_samples_and_sanitizes_extreme_coords`
- `physics_step_sanitizes_non_finite_state_and_stiffness_overflow`
- `ingest_deduplicates_object_ids_and_export_sanitizes_non_finite_height`
- `interaction_log_caps_records`

## Verification Commands

- `rustfmt --edition 2024` on all touched `.rs` files
- `cargo fmt -p ef-bevy-ecs-tabletop -- --check`
- `cargo clippy -j 2 -p ef-bevy-ecs-tabletop --lib --tests --offline --locked -- -D warnings`
- `cargo test -j 2 -p ef-bevy-ecs-tabletop --lib --test g140_bevy_ecs_tabletop_audit_tests --test g140_bevy_ecs_tabletop_qa_tests --test tabletop_pool_and_batch_sync_bounds_tests --test ecs_tabletop_tests --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
