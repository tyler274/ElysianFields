use ef_tabletop_hand_layout::hand_fan_overlap_and_hit_bounds::{
    FanLayoutBoundsError, HAND_FAN_BOUNDS_KANI_HARNESS_COUNT, HOVER_Z_LIFT_ORDER, HandFanViewport,
    MAX_FAN_CARD_COUNT, compute_hand_fan_bounds, fan_layout_bounds_digest, hit_test_fan_bounds,
};

#[test]
fn hand_fan_bounds_cover_1_to_60_cards_on_desktop_and_mobile() {
    assert_eq!(HAND_FAN_BOUNDS_KANI_HARNESS_COUNT, 2);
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

    let narrow = HandFanViewport {
        width_px: 40,
        height_px: 100,
        horizontal_margin_px: 0,
        bottom_margin_px: 0,
        card_width_px: 20,
        card_height_px: 30,
    };
    assert_eq!(
        compute_hand_fan_bounds(60, None, narrow),
        Err(FanLayoutBoundsError::InvalidViewport {
            width_px: 40,
            height_px: 100,
            count: 60,
        })
    );

    for vp in [
        HandFanViewport::desktop_1318x768(),
        HandFanViewport::mobile_390x844(),
    ] {
        for count in [1_usize, 7, 15, 30, 60] {
            let hovered = Some(count / 2);
            let slots = compute_hand_fan_bounds(count, hovered, vp).expect("valid fan layout");
            assert_eq!(slots.len(), count);
            assert_ne!(fan_layout_bounds_digest(&slots), 0);

            for (idx, slot) in slots.iter().enumerate() {
                assert!(slot.is_clipped_to_viewport(vp));
                assert!(slot.hitbox_width_px() >= 1);
                if idx + 1 < count {
                    assert!(slot.hitbox_right_px <= slots[idx + 1].hitbox_left_px);
                }
                let hit = hit_test_fan_bounds(
                    &slots,
                    slot.hitbox_left_px,
                    slot.y_px + (slot.height_px as i32 / 2),
                );
                assert_eq!(hit, Some(idx));
            }

            let h_slot = slots[count / 2];
            assert!(h_slot.hovered);
            assert_eq!(h_slot.z_order, HOVER_Z_LIFT_ORDER);
            for (idx, slot) in slots.iter().enumerate() {
                if idx != count / 2 {
                    assert!(!slot.hovered);
                    assert!(slot.z_order < h_slot.z_order);
                }
            }
        }
    }
}

#[test]
fn hand_fan_digest_is_deterministic_and_sensitive_to_hover() {
    let vp = HandFanViewport::desktop_1318x768();
    let a = compute_hand_fan_bounds(12, Some(3), vp).expect("layout a");
    let b = compute_hand_fan_bounds(12, Some(3), vp).expect("layout b");
    let c = compute_hand_fan_bounds(12, Some(4), vp).expect("layout c");
    assert_eq!(fan_layout_bounds_digest(&a), fan_layout_bounds_digest(&b));
    assert_ne!(fan_layout_bounds_digest(&a), fan_layout_bounds_digest(&c));
}
