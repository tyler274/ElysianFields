# `ef-tabletop-3d` Layout, Zone Spacing, and Camera Bounds QA

Integration QA summary for `crates/ef-tabletop-3d/tests/g140_tabletop_3d_qa_tests.rs`.

## Verified Invariants

- **Playmat, permanent-slot, and camera zoom bounds**: checks standard card dimensions (`63 x 88 mm`), `HAND_FAN_SPACING > CARD_WIDTH`, `PlaymatBoundsMm` defaults and extreme clamping (`0`, `u32::MAX`), fail-closed `validate_playmat_bounds` / `validate_zoom_mm`, `TabletopCameraZoomMm::zoom_by_delta_mm` saturation under `i32::MIN` / `i32::MAX`, and strict `< capacity` permanent-slot indexing.
- **Hand fan, tap rotation, and targeting arc layout**: verifies `compute_hand_fan_transforms` produces finite, normalized, unit-scale transforms with adjacent horizontal spacing exceeding `CARD_WIDTH` and sanitizes non-finite origins/yaws; checks `tap_rotation` for `Untapped` (`Quat::IDENTITY`) and `Tapped` (`-90 deg` Y); validates `sample_targeting_arc` endpoint preservation, exact midpoint apex height, and `NaN` apex sanitization.
- **Headless Bevy ECS card-slab spawning**: boots `build_headless_tabletop_app()`, confirms `TabletopCard::new` sanitizes non-finite inputs, spawns a card slab via `spawn_card_slab` with `RigidBody::Kinematic`, `Collider`, and `TutorialHighlightPulse`, ticks `app.update()`, and asserts bounded pulse intensity (`[0.0, 1.0]`) and finite normalized transforms.
