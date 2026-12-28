//! Integration tests for Arena hand-fan Bezier arc polish, playable halo taxonomy,
//! smart auto-pass dimming overrides, and symmetric hover-peek neighbor pushing.

use ef_tabletop_hand_layout::{
    AUTOPASS_DIM_BPS, ArenaFanCardInput, AutoPassDimmingMode, FanViewportPreset,
    INTERRUPT_UNPLAYABLE_DIM_BPS, MAX_POLISH_FAN_CARDS, PlayableHaloKind, compute_arena_fan_layout,
};

fn make_hand(count: usize) -> Vec<ArenaFanCardInput> {
    let halos = [
        PlayableHaloKind::None,
        PlayableHaloKind::LandDrop,
        PlayableHaloKind::Castable,
        PlayableHaloKind::InstantSpeed,
        PlayableHaloKind::CommanderCast,
    ];
    (0..count)
        .map(|i| ArenaFanCardInput {
            card_id: (i as u64) + 1,
            halo: halos[i % halos.len()],
        })
        .collect()
}

#[test]
fn bezier_fan_handles_zero_to_fifteen_cards_across_all_presets() {
    for preset in [
        FanViewportPreset::Desktop,
        FanViewportPreset::Tablet,
        FanViewportPreset::Mobile,
    ] {
        let cfg = preset.arc_config();
        for count in 0..=MAX_POLISH_FAN_CARDS {
            let hand = make_hand(count);
            let layout = compute_arena_fan_layout(&hand, cfg, None, false, false);
            assert_eq!(layout.slots.len(), count);
            assert_eq!(layout.preset, preset);
            assert_eq!(layout.digest_hex.len(), 16);

            // Check strict bounds and monotonic left-to-right ordering.
            for win in layout.slots.windows(2) {
                assert!(win[0].position.x_bps <= win[1].position.x_bps);
                assert!(win[0].tilt_cdeg <= win[1].tilt_cdeg);
            }
            for slot in &layout.slots {
                assert!((0..=10_000).contains(&slot.position.x_bps));
                assert!((0..=10_000).contains(&slot.position.y_bps));
            }
        }
    }
}

#[test]
fn hover_peek_lifts_card_flattens_tilt_and_pushes_neighbors_symmetrically() {
    let hand = make_hand(7);
    let cfg = FanViewportPreset::Desktop.arc_config();
    let rest = compute_arena_fan_layout(&hand, cfg, None, false, false);
    let hover = compute_arena_fan_layout(&hand, cfg, Some(3), false, false);

    assert_eq!(hover.hovered_index, Some(3));
    assert!(hover.slots[3].is_hovered);
    assert_eq!(hover.slots[3].tilt_cdeg, 0);
    assert_eq!(hover.slots[3].scale_bps, cfg.hover_scale_bps);
    assert_eq!(hover.slots[3].z_index, 100);
    assert!(hover.slots[3].position.y_bps < rest.slots[3].position.y_bps);

    // Immediate neighbors (2 and 4) push outward by identical magnitude.
    let push_left = rest.slots[2].position.x_bps - hover.slots[2].position.x_bps;
    let push_right = hover.slots[4].position.x_bps - rest.slots[4].position.x_bps;
    assert_eq!(push_left, cfg.neighbor_push_bps);
    assert_eq!(push_right, cfg.neighbor_push_bps);
    assert_eq!(push_left, push_right);

    // Farther neighbors (1 and 5) push half as far.
    let far_left = rest.slots[1].position.x_bps - hover.slots[1].position.x_bps;
    let far_right = hover.slots[5].position.x_bps - rest.slots[5].position.x_bps;
    assert_eq!(far_left, cfg.neighbor_push_bps / 2);
    assert_eq!(far_right, cfg.neighbor_push_bps / 2);
}

#[test]
fn auto_pass_dimming_respects_interrupt_overrides_and_halo_taxonomy() {
    let hand = make_hand(5);
    let cfg = FanViewportPreset::Tablet.arc_config();

    let dimmed = compute_arena_fan_layout(&hand, cfg, None, true, false);
    assert_eq!(dimmed.dimming_mode, AutoPassDimmingMode::AutoPassActive);
    assert!(dimmed.slots.iter().all(|s| s.dim_bps == AUTOPASS_DIM_BPS));

    let interrupted = compute_arena_fan_layout(&hand, cfg, None, true, true);
    assert_eq!(
        interrupted.dimming_mode,
        AutoPassDimmingMode::InterruptOverride
    );
    assert_eq!(interrupted.slots[0].dim_bps, INTERRUPT_UNPLAYABLE_DIM_BPS);
    for slot in &interrupted.slots[1..] {
        assert_eq!(slot.dim_bps, 0);
        assert!(slot.halo.is_playable());
        assert_ne!(slot.halo.color_rgba_hex(), "#00000000");
    }

    // Determinism check across repeated runs.
    let repeat = compute_arena_fan_layout(&hand, cfg, None, true, true);
    assert_eq!(interrupted.digest_hex, repeat.digest_hex);
    assert_ne!(dimmed.digest_hex, interrupted.digest_hex);
}
