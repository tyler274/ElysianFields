//! Integration tests for weather-synced tabletop presets, 4-seat Commander escrow
//! zone geometry, and bounded GPU-instancing token-swarm batching.

use std::collections::BTreeSet;

use ef_arena_board_presets::{
    COMMANDER_SEAT_COUNT, CardColor, EscrowTrayStatus, HARD_MAX_INSTANCES_PER_BATCH,
    HARD_MAX_TOKEN_DRAW_CALLS, MAX_BPS, RaidSatchelStatus, SeatEscrowStatus, TokenBatchConfig,
    TokenCard, WeatherPresetKind, WeatherTabletopPreset, build_commander_weather_escrow_bundle,
    build_four_seat_escrow_rects, group_tokens, model_capped_draw_calls, solve_token_swarm_batches,
    verify_escrow_rects,
};

#[test]
fn weather_presets_bounded_overrides_and_reduced_motion() {
    for kind in WeatherPresetKind::ALL {
        let preset = WeatherTabletopPreset::from_kind(kind);
        assert!(preset.is_valid());
        assert!(preset.rain_puddle_intensity_bps <= MAX_BPS);
        assert!(preset.fog_depth_bps <= MAX_BPS);
        assert!(preset.lightning_flash_intensity_bps <= MAX_BPS);

        let reduced = preset.apply_reduced_motion();
        assert_eq!(reduced.lightning_flash_intensity_bps, 0);
        assert!(reduced.reduced_motion_capped);
        assert!(reduced.is_valid());
    }

    let overridden = WeatherTabletopPreset::from_kind(WeatherPresetKind::ClearDaylight)
        .with_overrides(Some(15_000), Some(12_000), Some(u16::MAX));
    assert_eq!(overridden.rain_puddle_intensity_bps, MAX_BPS);
    assert_eq!(overridden.fog_depth_bps, MAX_BPS);
    assert_eq!(overridden.lightning_flash_intensity_bps, MAX_BPS);
    assert_eq!(overridden.wetness_specular_bps, MAX_BPS);
    assert!(overridden.is_valid());
}

#[test]
fn four_seat_escrow_geometry_non_overlapping_all_rotations() {
    for viewer in 0..COMMANDER_SEAT_COUNT as u8 {
        let layout = build_four_seat_escrow_rects(viewer);
        assert_eq!(layout.viewer_seat, viewer);
        assert_eq!(layout.seats[0].seat, viewer);
        verify_escrow_rects(&layout).expect("4-seat escrow geometry must validate");

        // Ensure all 4 seats appear exactly once.
        let mut seen = BTreeSet::new();
        for seat in &layout.seats {
            let _ = seen.insert(seat.seat);
        }
        assert_eq!(seen.len(), COMMANDER_SEAT_COUNT);
    }
}

#[test]
fn token_swarm_batch_solver_respects_draw_cap_and_conserves_count() {
    let mut cards = Vec::new();
    // Create 80 distinct token stacks with varying swarm sizes (total = 500 + 79*2 = 658).
    for group_idx in 0..80u32 {
        let copies = if group_idx == 0 { 500 } else { 2 };
        for c in 0..copies {
            cards.push(TokenCard::simple(
                format!("tok-{group_idx}-{c}"),
                (group_idx % 4) as u8,
                format!("Swarm-{group_idx:02}"),
                1,
                1,
                vec![CardColor::Green],
            ));
        }
    }
    let stacks = group_tokens(&cards, &BTreeSet::new());
    assert_eq!(stacks.len(), 80);

    let plan = solve_token_swarm_batches(
        &stacks,
        TokenBatchConfig {
            max_draw_calls: 120, // intentionally above hard cap
            max_instances_per_batch: 4_096,
            compact_overflow_threshold: 64,
        },
    );
    assert_eq!(plan.max_draw_calls_cap, HARD_MAX_TOKEN_DRAW_CALLS);
    assert_eq!(
        plan.max_instances_per_batch_cap,
        HARD_MAX_INSTANCES_PER_BATCH
    );
    assert_eq!(plan.total_draw_calls, HARD_MAX_TOKEN_DRAW_CALLS);
    assert_eq!(plan.overflow_collapsed_groups, 17);
    assert_eq!(plan.total_logical_tokens, 658);
    let conserved: u64 = plan.batches.iter().map(|b| b.instance_count).sum();
    assert_eq!(conserved, plan.total_logical_tokens);
    assert!(plan.batches.last().is_some_and(|b| b.is_overflow_aggregate));
    assert_eq!(model_capped_draw_calls(0, 10), 0);
    assert_eq!(model_capped_draw_calls(100, 0), 1);
    assert_eq!(model_capped_draw_calls(100, 200), HARD_MAX_TOKEN_DRAW_CALLS);

    // Single-draw-call floor merges every stack cleanly into one overflow aggregate.
    let single = solve_token_swarm_batches(
        &stacks,
        TokenBatchConfig {
            max_draw_calls: 1,
            max_instances_per_batch: 32,
            compact_overflow_threshold: 16,
        },
    );
    assert_eq!(single.total_draw_calls, 1);
    assert_eq!(single.total_gpu_instances, 32);
    assert_eq!(single.overflow_hidden_instances, 626);
}

#[test]
fn bundle_digest_is_deterministic_and_rejects_risked_designs() {
    let weather = WeatherTabletopPreset::from_kind(WeatherPresetKind::MonsoonStorm);
    let mut statuses = [
        SeatEscrowStatus::empty(0),
        SeatEscrowStatus::empty(1),
        SeatEscrowStatus::empty(2),
        SeatEscrowStatus::empty(3),
    ];
    statuses[0].escrow_status = EscrowTrayStatus::Locked;
    statuses[0].staked_ante_cards = 1;
    statuses[0].starter_protected_count = 100;
    statuses[0].raid_status = RaidSatchelStatus::CarryingRawGems;
    statuses[0].raw_gems_in_satchel = 7;

    let cards = vec![TokenCard::simple(
        "t-1",
        0,
        "Saproling",
        1,
        1,
        vec![CardColor::Green],
    )];
    let stacks = group_tokens(&cards, &BTreeSet::new());

    let b1 = build_commander_weather_escrow_bundle(
        weather,
        0,
        statuses,
        &stacks,
        TokenBatchConfig::DEFAULT,
    )
    .expect("valid bundle");
    let b2 = build_commander_weather_escrow_bundle(
        weather,
        0,
        statuses,
        &stacks,
        TokenBatchConfig::DEFAULT,
    )
    .expect("valid bundle");
    assert_eq!(b1.digest_fnv1a, b2.digest_fnv1a);
    assert_eq!(b1.digest_hex, b2.digest_hex);
    assert_eq!(b1.digest_hex.len(), 16);

    let b_rot = build_commander_weather_escrow_bundle(
        weather,
        2,
        statuses,
        &stacks,
        TokenBatchConfig::DEFAULT,
    )
    .expect("rotated bundle");
    assert_ne!(b1.digest_fnv1a, b_rot.digest_fnv1a);

    statuses[1].learned_designs_risked = 1;
    let err = build_commander_weather_escrow_bundle(
        weather,
        0,
        statuses,
        &stacks,
        TokenBatchConfig::DEFAULT,
    );
    assert!(err.is_err());
}
