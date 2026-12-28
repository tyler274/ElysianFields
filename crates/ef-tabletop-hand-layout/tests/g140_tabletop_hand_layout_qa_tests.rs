//! Integration QA tests for `ef-tabletop-hand-layout` covering fan arc symmetry,
//! viewport bounds clamping, hover/zoom offset math, empty/oversized hand safety,
//! and deterministic layout digests.

#![forbid(unsafe_code)]

use ef_tabletop_hand_layout::{
    ArenaFanCardInput, FanLayoutBoundsError, FanViewportPreset, HOVER_Z_LIFT_ORDER,
    HandFanViewport, MAX_FAN_CARD_COUNT, PlayableHaloKind, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS,
    compute_arena_fan_layout, compute_hand_fan_bounds, eval_quad_bezier_clamped,
    fan_layout_bounds_digest, hit_test_fan_bounds, showcase_tabletop_hand_layout,
    showcase_tabletop_hand_layout_json,
};

fn build_hand(count: usize) -> Vec<ArenaFanCardInput> {
    (0..count)
        .map(|i| ArenaFanCardInput {
            card_id: (i as u64) + 1,
            halo: match i % 3 {
                0 => PlayableHaloKind::None,
                1 => PlayableHaloKind::LandDrop,
                _ => PlayableHaloKind::Castable,
            },
        })
        .collect()
}

#[test]
fn arc_symmetry_and_viewport_bounds_clamping_hold() {
    let hand = build_hand(7);
    for preset in [
        FanViewportPreset::Desktop,
        FanViewportPreset::Tablet,
        FanViewportPreset::Mobile,
    ] {
        let cfg = preset.arc_config();
        let layout = compute_arena_fan_layout(&hand, cfg, None, false, false);
        assert_eq!(layout.slots.len(), 7);

        // Mirrored cards around center share Y elevation and have exact opposite tilt signs.
        for offset in 1..=3_usize {
            let left = &layout.slots[3 - offset];
            let right = &layout.slots[3 + offset];
            assert_eq!(left.position.y_bps, right.position.y_bps);
            assert_eq!(
                left.tilt_cdeg, -right.tilt_cdeg,
                "tilt asymmetry preset={preset:?} offset={offset} left={} right={}",
                left.tilt_cdeg, right.tilt_cdeg
            );
        }
        assert_eq!(layout.slots[3].tilt_cdeg, 0);

        // Exact mirror antisymmetry across every odd and even hand size (1..=15).
        for count in 1..=15_usize {
            let h = build_hand(count);
            let fan = compute_arena_fan_layout(&h, cfg, None, false, false);
            for i in 0..count {
                let mirror = count - 1 - i;
                assert_eq!(
                    fan.slots[i].tilt_cdeg, -fan.slots[mirror].tilt_cdeg,
                    "tilt asymmetry preset={preset:?} count={count} i={i} mirror={mirror}: {} vs {}",
                    fan.slots[i].tilt_cdeg, fan.slots[mirror].tilt_cdeg
                );
            }
            if count % 2 == 1 {
                assert_eq!(fan.slots[count / 2].tilt_cdeg, 0);
            }

            // Mirrored hover indices preserve exact tilt antisymmetry as well.
            if count >= 2 {
                let h_left = compute_arena_fan_layout(&h, cfg, Some(0), false, false);
                let h_right = compute_arena_fan_layout(&h, cfg, Some(count - 1), false, false);
                for i in 0..count {
                    let mirror = count - 1 - i;
                    assert_eq!(h_left.slots[i].tilt_cdeg, -h_right.slots[mirror].tilt_cdeg);
                }
            }
        }

        for slot in &layout.slots {
            assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.x_bps));
            assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&slot.position.y_bps));
        }
    }

    // Quadratic Bezier clamps t_bps to [0, 10_000] so output stays in control-point bounds.
    for t in [0_u32, 2_500, 5_000, 7_500, 10_000, 99_999] {
        let bx = eval_quad_bezier_clamped(-5_000, 5_000, 15_000, t);
        let by = eval_quad_bezier_clamped(12_000, -2_000, 11_000, t);
        assert!((-5_000..=15_000).contains(&bx));
        assert!((-2_000..=12_000).contains(&by));
    }
}

#[test]
fn hover_lift_zoom_offsets_and_empty_oversized_hand_safety() {
    // Empty hand is safe in polish layout and fails closed in strict hit-bounds solver.
    let cfg = FanViewportPreset::Desktop.arc_config();
    let empty = compute_arena_fan_layout(&[], cfg, Some(0), false, false);
    assert!(empty.slots.is_empty());

    assert_eq!(
        compute_hand_fan_bounds(0, None, HandFanViewport::desktop_1318x768()),
        Err(FanLayoutBoundsError::ZeroCards)
    );
    assert_eq!(
        compute_hand_fan_bounds(
            MAX_FAN_CARD_COUNT + 1,
            None,
            HandFanViewport::desktop_1318x768()
        ),
        Err(FanLayoutBoundsError::TooManyCards {
            count: MAX_FAN_CARD_COUNT + 1,
            max: MAX_FAN_CARD_COUNT,
        })
    );

    // Hover lifts center card, flattens tilt, boosts scale/z-order, and pushes neighbors symmetrically.
    let hand = build_hand(7);
    let rest = compute_arena_fan_layout(&hand, cfg, None, false, false);
    let hovered = compute_arena_fan_layout(&hand, cfg, Some(3), false, false);
    assert!(hovered.slots[3].position.y_bps < rest.slots[3].position.y_bps);
    assert_eq!(hovered.slots[3].tilt_cdeg, 0);
    assert_eq!(hovered.slots[3].scale_bps, cfg.hover_scale_bps);
    assert!(hovered.slots[3].z_index > rest.slots[3].z_index);
    let push_l = rest.slots[2].position.x_bps - hovered.slots[2].position.x_bps;
    let push_r = hovered.slots[4].position.x_bps - rest.slots[4].position.x_bps;
    assert_eq!(push_l, push_r);
    assert_eq!(push_l, cfg.neighbor_push_bps);

    // Hit-bounds solver clips inside desktop & mobile viewports with disjoint hitboxes.
    for vp in [
        HandFanViewport::desktop_1318x768(),
        HandFanViewport::mobile_390x844(),
    ] {
        let slots = compute_hand_fan_bounds(15, Some(7), vp).expect("bounds layout");
        assert_eq!(slots[7].z_order, HOVER_Z_LIFT_ORDER);
        for (i, slot) in slots.iter().enumerate() {
            assert!(slot.is_clipped_to_viewport(vp));
            if i + 1 < slots.len() {
                assert!(slot.hitbox_right_px <= slots[i + 1].hitbox_left_px);
            }
            let mid_y = slot.y_px + i32::try_from(slot.height_px / 2).expect("i32");
            assert_eq!(
                hit_test_fan_bounds(&slots, slot.hitbox_left_px, mid_y),
                Some(i)
            );
        }
    }
}

#[test]
fn showcase_layout_and_json_digest_are_deterministic_and_ascii() {
    let vp = HandFanViewport::desktop_1318x768();
    let b1 = compute_hand_fan_bounds(10, Some(2), vp).expect("b1");
    let b2 = compute_hand_fan_bounds(10, Some(2), vp).expect("b2");
    let b3 = compute_hand_fan_bounds(10, Some(5), vp).expect("b3");
    assert_eq!(fan_layout_bounds_digest(&b1), fan_layout_bounds_digest(&b2));
    assert_ne!(fan_layout_bounds_digest(&b1), fan_layout_bounds_digest(&b3));

    let show_a = showcase_tabletop_hand_layout();
    let show_b = showcase_tabletop_hand_layout();
    assert_eq!(show_a, show_b);
    assert!(!show_a.layout_digest.is_empty());

    let json_a = showcase_tabletop_hand_layout_json();
    let json_b = showcase_tabletop_hand_layout_json();
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
}
