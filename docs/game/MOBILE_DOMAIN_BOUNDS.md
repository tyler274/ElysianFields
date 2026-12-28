# Mobile Domain Touch Viewport and Battery Tier Bounds

Pure-integer, zero-Bevy, `#![forbid(unsafe_code)]`, `wasm32`-clean invariants for `crates/ef-mobile-domain/src/touch_viewport_and_battery_tier_bounds.rs`.

## Invariants

- **Safe-area inset viewport clamping**: `compute_inner_viewport_pure` subtracts saturating horizontal/vertical insets without underflow and preserves exact pixel conservation (`width + inset_horizontal_used == outer_width`, `height + inset_vertical_used == outer_height`). `compute_inner_viewport_checked` rejects zero outer dimensions fail-closed.
- **Accessible thumb-target floor**: `MIN_THUMB_TARGET_PX = 44`, `MAX_THUMB_TARGET_PX = 256`; `validate_thumb_target_px` rejects sub-floor targets fail-closed.
- **Monotonic thermal/battery FPS downgrade**: `effective_mobile_fps_cap_pure` returns `min(thermal_fps_cap, battery_fps_cap)` across `120` / `60` / `30` / `15` FPS tiers. Higher thermal severity or lower battery percentage never raises the FPS cap.

## Proof Harnesses

- `kani_safe_area_viewport_and_thumb_floor_bounds` (unconditional, zero assumption escapes)
- `kani_thermal_battery_fps_cap_monotonic_downgrade` (unconditional, zero assumption escapes)

## Verification

- `cargo fmt -p ef-mobile-domain -- --check`
- `cargo clippy -j 2 -p ef-mobile-domain --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-mobile-domain --offline --locked`
- `cargo test -j 2 -p ef-mobile-domain --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
