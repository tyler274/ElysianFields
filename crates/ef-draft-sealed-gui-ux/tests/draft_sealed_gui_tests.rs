use std::collections::{BTreeMap, BTreeSet};

use ef_draft_sealed_gui_ux::{
    CardPool, CardZone, ColorFilterMode, ColorMask, ColorSignalHint, DraftCardInstance,
    DraftCardTemplate, DraftColor, DraftConfig, DraftPhase, LimitedArenaController,
    LimitedCardFilter, LimitedDeckbuilderState, LimitedMode, LimitedUiError, PackSlot,
    PassDirection, SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT, SEALED_POOL_SIZE, SHOWCASE_GUI_SEED,
    SeatRole, format_pass_code, pass_target_seat, passing_from_seat, showcase_draft_sealed_gui_ux,
    showcase_draft_sealed_gui_ux_json,
};
use ef_hsr_sets::CardRarity;
use ef_mtg_deckbuilder::CardCatalogSnapshot;

const TEST_SEED: u64 = 0xCAFE_BABE_1234_5678;

fn make_spell(
    uid: u64,
    name: &str,
    colors: &[(DraftColor, u32)],
    mana_value: u32,
    rarity: CardRarity,
) -> DraftCardInstance {
    let mut color_pips = BTreeMap::new();
    let mut color_vec = Vec::new();
    for &(color, pips) in colors {
        color_pips.insert(color, pips);
        color_vec.push(color);
    }
    DraftCardInstance {
        uid,
        template: DraftCardTemplate {
            card_id: format!("test-{uid}"),
            name: name.to_owned(),
            set_code: "TST".to_owned(),
            collector_number: Some(uid.to_string()),
            color_mask: ColorMask::from_colors(&color_vec),
            color_pips,
            mana_value,
            rarity,
            type_line: "Creature - Test".to_owned(),
            oracle_text: "Test rules text.".to_owned(),
            path_tag: None,
            is_land: false,
            is_basic_land: false,
            is_legendary: false,
            power_rating: 60,
        },
        slot: PackSlot::Common,
        pack_origin: 0,
        seat_origin: 0,
    }
}

#[test]
fn full_8p_3round_45pick_booster_draft_completes_with_lrl_pass_order() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED).unwrap();

    let mut observed_pass_codes = Vec::new();
    for step in 0..45usize {
        let view = ctrl.view_for_seat(0).unwrap();
        assert_eq!(view.phase, DraftPhase::WaitingForPicks);
        let expected_dir = match step / 15 {
            0 => PassDirection::Left,
            1 => PassDirection::Right,
            _ => PassDirection::Left,
        };
        let expected_code = match step / 15 {
            0 => "P1L",
            1 => "P2R",
            _ => "P3L",
        };
        assert_eq!(view.pass_direction, expected_dir);
        assert_eq!(view.pass_code, expected_code);
        assert_eq!(view.pod_ring.pass_code, expected_code);
        if observed_pass_codes.last().map(String::as_str) != Some(expected_code) {
            observed_pass_codes.push(expected_code.to_owned());
        }

        let card_uid = view.active_pack.as_ref().unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, card_uid).unwrap();
    }

    assert_eq!(observed_pass_codes, vec!["P1L", "P2R", "P3L"]);

    let final_view = ctrl.view_for_seat(0).unwrap();
    assert_eq!(final_view.phase, DraftPhase::Complete);
    assert_eq!(final_view.viewer_picks.len(), 45);
    assert!(final_view.active_pack.is_none());

    let all_pools = final_view.revealed_all_pools.as_ref().unwrap();
    assert_eq!(all_pools.len(), 8);
    let mut unique_uids = BTreeSet::new();
    for seat_pool in all_pools {
        assert_eq!(seat_pool.len(), 45);
        for card in seat_pool {
            assert!(unique_uids.insert(card.uid), "duplicate uid {}", card.uid);
        }
    }
    assert_eq!(unique_uids.len(), 360);
}

#[test]
fn pack_rotation_moves_actual_packs_left_right_left() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 1).unwrap();

    // Pack 1 (round 0): pass Left (seat 7 passes to seat 0).
    let seat7_pack_p1 = ctrl
        .draft_engine()
        .unwrap()
        .current_pack_for(7)
        .unwrap()
        .pack_id;
    let first_uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
    let _ = ctrl.lock_pick(0, first_uid).unwrap();
    let seat0_next_p1 = ctrl
        .draft_engine()
        .unwrap()
        .current_pack_for(0)
        .unwrap()
        .pack_id;
    assert_eq!(seat0_next_p1, seat7_pack_p1);

    // Finish round 0.
    for _ in 1..15 {
        let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, uid).unwrap();
    }

    // Pack 2 (round 1): pass Right (seat 1 passes to seat 0).
    let seat1_pack_p2 = ctrl
        .draft_engine()
        .unwrap()
        .current_pack_for(1)
        .unwrap()
        .pack_id;
    let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
    let _ = ctrl.lock_pick(0, uid).unwrap();
    let seat0_next_p2 = ctrl
        .draft_engine()
        .unwrap()
        .current_pack_for(0)
        .unwrap()
        .pack_id;
    assert_eq!(seat0_next_p2, seat1_pack_p2);

    // Finish round 1.
    for _ in 1..15 {
        let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, uid).unwrap();
    }

    // Pack 3 (round 2): pass Left (seat 7 passes to seat 0).
    let seat7_pack_p3 = ctrl
        .draft_engine()
        .unwrap()
        .current_pack_for(7)
        .unwrap()
        .pack_id;
    let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
    let _ = ctrl.lock_pick(0, uid).unwrap();
    let seat0_next_p3 = ctrl
        .draft_engine()
        .unwrap()
        .current_pack_for(0)
        .unwrap()
        .pack_id;
    assert_eq!(seat0_next_p3, seat7_pack_p3);
}

#[test]
fn pod_seating_ring_visualizer_layout_and_queued_packs() {
    let pool = CardPool::from_hsr_combined();
    let ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 2).unwrap();
    let view = ctrl.view_for_seat(0).unwrap();
    let ring = &view.pod_ring;

    assert_eq!(ring.seat_count, 8);
    assert_eq!(ring.round_number, 1);
    assert_eq!(ring.pick_number, 1);
    assert_eq!(ring.seats.len(), 8);
    assert!((ring.seats[0].angle_deg - 180.0).abs() < f32::EPSILON);
    assert_eq!(ring.seats[0].role, SeatRole::Human);
    assert!(ring.seats[0].is_viewer);
    assert_eq!(ring.seats[0].pass_target_seat, 1);
    assert_eq!(ring.seats[0].passing_from_seat, 7);

    for seat in &ring.seats[1..] {
        assert!(matches!(seat.role, SeatRole::Bot(_)));
        assert!(!seat.is_viewer);
        assert_eq!(seat.queued_packs_count, 1);
        assert_eq!(seat.active_pack_size, Some(15));
        assert!(seat.primary_colors.is_none());
    }
    assert_eq!(pass_target_seat(3, 8, PassDirection::Right), 2);
    assert_eq!(passing_from_seat(3, 8, PassDirection::Right), 4);
    assert_eq!(format_pass_code(0, PassDirection::Left), "P1L");
    assert_eq!(format_pass_code(1, PassDirection::Right), "P2R");
    assert_eq!(format_pass_code(2, PassDirection::Left), "P3L");
}

#[test]
fn pick_timer_ticks_without_triggering_before_zero() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 3).unwrap();
    let initial = ctrl.view_for_seat(0).unwrap().pick_timer_secs;
    assert_eq!(initial, 45);

    let result = ctrl.tick_timer(20).unwrap();
    assert!(result.is_none());
    let after = ctrl.view_for_seat(0).unwrap();
    assert_eq!(after.pick_timer_secs, 25);
    assert!(!after.pick_timer_timed_out);
    assert_eq!(after.viewer_picks.len(), 0);
}

#[test]
fn timeout_auto_picks_highest_rated_card_and_resets_timer() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 4).unwrap();
    let before = ctrl.view_for_seat(0).unwrap();
    let pack = before.active_pack.as_ref().unwrap();
    let expected_best = pack
        .iter()
        .max_by(|a, b| {
            a.template
                .power_rating
                .cmp(&b.template.power_rating)
                .then_with(|| b.uid.cmp(&a.uid))
        })
        .unwrap()
        .uid;

    let record = ctrl
        .tick_timer(before.pick_timer_limit_secs)
        .unwrap()
        .unwrap();
    assert_eq!(record.card_uid, expected_best);

    let after = ctrl.view_for_seat(0).unwrap();
    assert_eq!(after.last_auto_picked_card_uid, Some(expected_best));
    assert_eq!(after.viewer_picks.len(), 1);
    assert_eq!(after.viewer_picks[0].uid, expected_best);
    assert_eq!(after.pick_timer_secs, after.pick_timer_limit_secs);
    assert_eq!(after.pick_display, 2);
}

#[test]
fn hover_and_reserve_selection_work_before_locking_pick() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 5).unwrap();
    let pack = ctrl.view_for_seat(0).unwrap().active_pack.unwrap();
    let card_a = pack[0].uid;
    let card_b = pack[1].uid;

    ctrl.reserve_card(0, Some(card_a)).unwrap();
    ctrl.hover_card(0, Some(card_b)).unwrap();

    let view = ctrl.view_for_seat(0).unwrap();
    assert_eq!(view.reserved_card_uid, Some(card_a));
    assert_eq!(view.hovered_card_uid, Some(card_b));
    assert_eq!(view.hovered_preview.as_ref().unwrap().uid, card_b);
    assert!(!view.hovered_preview.as_ref().unwrap().is_reserved);

    ctrl.hover_card(0, None).unwrap();
    let fallback_view = ctrl.view_for_seat(0).unwrap();
    assert_eq!(fallback_view.hovered_preview.as_ref().unwrap().uid, card_a);
    assert!(fallback_view.hovered_preview.as_ref().unwrap().is_reserved);

    let picked = ctrl.lock_reserved_pick(0).unwrap();
    assert_eq!(picked.card_uid, card_a);

    let after = ctrl.view_for_seat(0).unwrap();
    assert!(after.reserved_card_uid.is_none());
    assert!(after.hovered_card_uid.is_none());
}

#[test]
fn lock_reserved_pick_without_reservation_errors() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 6).unwrap();
    let err = ctrl.lock_reserved_pick(0).unwrap_err();
    assert!(matches!(err, LimitedUiError::NoReservedCard { seat: 0 }));
}

#[test]
fn hover_and_reserve_reject_card_not_in_active_pack() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 7).unwrap();
    let err = ctrl.hover_card(0, Some(u64::MAX)).unwrap_err();
    assert!(matches!(err, LimitedUiError::CardNotFound { .. }));
    let err2 = ctrl.reserve_card(0, Some(u64::MAX)).unwrap_err();
    assert!(matches!(err2, LimitedUiError::CardNotFound { .. }));
}

#[test]
fn color_signal_hint_populates_after_passed_packs() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 8).unwrap();
    let initial = ctrl.view_for_seat(0).unwrap();
    assert_eq!(initial.color_signal_hint.packs_observed, 0);
    assert_eq!(
        initial.color_signal_hint.message,
        "Signals forming - observe passed packs"
    );

    for _ in 0..4 {
        let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, uid).unwrap();
    }

    let mid = ctrl.view_for_seat(0).unwrap();
    assert_eq!(mid.color_signal_hint.packs_observed, 4);
    assert!(!mid.color_signal_hint.open_colors.is_empty());
    assert!(mid.color_signal_hint.message.starts_with("Open colors: "));
}

#[test]
fn color_signal_hint_formatting_variants() {
    let none = ColorSignalHint::from_signals(vec![], 0, 0);
    assert_eq!(none.message, "Signals forming - observe passed packs");

    let one = ColorSignalHint::from_signals(vec![DraftColor::Red], 1, 2);
    assert_eq!(one.message, "Open colors: Red");

    let two = ColorSignalHint::from_signals(vec![DraftColor::Blue, DraftColor::White], 2, 5);
    assert_eq!(two.message, "Open colors: Blue/White");
}

#[test]
fn strict_seat_redaction_hides_other_seats_packs_and_pools_until_complete() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 9).unwrap();

    // Advance 3 picks so every seat has private picks AND distinct active packs.
    for _ in 0..3 {
        let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, uid).unwrap();
    }

    let seat0_view = ctrl.view_for_seat(0).unwrap();
    let seat1_view = ctrl.view_for_seat(1).unwrap();

    assert!(seat0_view.revealed_all_pools.is_none());
    assert!(seat1_view.revealed_all_pools.is_none());

    let seat0_pack_uids: BTreeSet<u64> = seat0_view
        .active_pack
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| c.uid)
        .collect();
    let seat1_pack_uids: BTreeSet<u64> = seat1_view
        .active_pack
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| c.uid)
        .collect();
    assert!(seat0_pack_uids.is_disjoint(&seat1_pack_uids));

    let seat1_pick_uids: BTreeSet<u64> = seat1_view.viewer_picks.iter().map(|c| c.uid).collect();
    let seat0_pick_uids: BTreeSet<u64> = seat0_view.viewer_picks.iter().map(|c| c.uid).collect();
    assert!(seat0_pick_uids.is_disjoint(&seat1_pick_uids));

    for node in &seat0_view.pod_ring.seats {
        if node.seat_index == 0 {
            assert!(node.primary_colors.is_some());
        } else {
            assert!(node.primary_colors.is_none());
        }
    }

    // Complete draft -> redaction lifts and all 8 pools are revealed.
    let _ = ctrl.auto_draft_remaining().unwrap();
    let done_view = ctrl.view_for_seat(0).unwrap();
    let revealed = done_view.revealed_all_pools.as_ref().unwrap();
    assert_eq!(revealed.len(), 8);
    assert!(
        done_view
            .pod_ring
            .seats
            .iter()
            .all(|s| s.primary_colors.is_some())
    );
}

#[test]
fn invalid_seat_rejected_across_draft_api() {
    let pool = CardPool::from_hsr_combined();
    let config = DraftConfig::standard_8p(TEST_SEED + 10);
    let err = LimitedArenaController::new_booster_draft(pool.clone(), config, 8).unwrap_err();
    assert!(matches!(
        err,
        LimitedUiError::InvalidSeat {
            seat: 8,
            seat_count: 8
        }
    ));

    let ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 10).unwrap();
    let err2 = ctrl.view_for_seat(9).unwrap_err();
    assert!(matches!(
        err2,
        LimitedUiError::InvalidSeat {
            seat: 9,
            seat_count: 8
        }
    ));
}

#[test]
fn draft_deckbuilder_requires_completion_then_loads_45_cards() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 11).unwrap();
    let err = ctrl.open_draft_deckbuilder(0).unwrap_err();
    assert!(matches!(err, LimitedUiError::DraftNotComplete));

    let _ = ctrl.auto_draft_remaining().unwrap();
    let builder = ctrl.open_draft_deckbuilder(0).unwrap();
    assert_eq!(builder.mode, LimitedMode::BoosterDraft);
    assert_eq!(builder.pool_size(), 45);
    let build = builder.auto_build_recommended().unwrap();
    assert!(build.legality.is_legal);
    assert_eq!(builder.mainboard_count(), 40);
}

#[test]
fn sealed_event_opens_6_packs_90_unique_cards() {
    let ctrl = LimitedArenaController::new_standard_sealed(TEST_SEED + 12).unwrap();
    assert_eq!(ctrl.mode(), LimitedMode::SealedPool);
    let builder = ctrl.deckbuilder().unwrap();
    assert_eq!(builder.mode, LimitedMode::SealedPool);
    assert_eq!(builder.packs_opened, SEALED_PACK_COUNT);
    assert_eq!(builder.pool_size(), SEALED_POOL_SIZE);
    let uids: BTreeSet<u64> = builder.pool_cards.iter().map(|c| c.uid).collect();
    assert_eq!(uids.len(), 90);
}

#[test]
fn sealed_pool_filters_by_color_cmc_rarity_type_and_name() {
    let cards = vec![
        make_spell(
            1,
            "Azure Scout",
            &[(DraftColor::Blue, 1)],
            2,
            CardRarity::Common,
        ),
        make_spell(
            2,
            "Crimson Bolt",
            &[(DraftColor::Red, 1)],
            1,
            CardRarity::Uncommon,
        ),
        make_spell(
            3,
            "Azorius Arbiter",
            &[(DraftColor::White, 1), (DraftColor::Blue, 1)],
            4,
            CardRarity::Rare,
        ),
        make_spell(4, "Chronicle Automaton", &[], 3, CardRarity::Mythic),
    ];
    let mut builder = LimitedDeckbuilderState::from_draft_pool(
        cards,
        "Filter Test",
        1,
        1,
        CardCatalogSnapshot::new(vec![]),
    );

    builder.set_filter(LimitedCardFilter {
        colors: Some(ColorMask::from_color(DraftColor::Blue)),
        color_mode: ColorFilterMode::Any,
        ..Default::default()
    });
    assert_eq!(builder.filtered_sideboard().len(), 2);

    builder.set_filter(LimitedCardFilter {
        colors: Some(ColorMask::from_color(DraftColor::Blue)),
        color_mode: ColorFilterMode::Subset,
        ..Default::default()
    });
    assert_eq!(builder.filtered_sideboard().len(), 2); // Blue mono + colorless

    builder.set_filter(LimitedCardFilter {
        colors: Some(ColorMask::from_color(DraftColor::Blue)),
        color_mode: ColorFilterMode::Exact,
        ..Default::default()
    });
    assert_eq!(builder.filtered_sideboard().len(), 1);

    builder.set_filter(LimitedCardFilter {
        color_mode: ColorFilterMode::ColorlessOnly,
        ..Default::default()
    });
    assert_eq!(builder.filtered_sideboard().len(), 1);

    builder.set_filter(LimitedCardFilter {
        min_cmc: Some(2),
        max_cmc: Some(3),
        rarities: vec![CardRarity::Common, CardRarity::Mythic],
        ..Default::default()
    });
    assert_eq!(builder.filtered_sideboard().len(), 2);

    builder.set_filter(LimitedCardFilter {
        name_query: Some("arbiter".to_owned()),
        type_query: Some("creature".to_owned()),
        ..Default::default()
    });
    assert_eq!(builder.filtered_sideboard().len(), 1);
    assert_eq!(builder.filtered_sideboard()[0].uid, 3);

    builder.clear_filter();
    assert_eq!(builder.filtered_sideboard().len(), 4);
}

#[test]
fn click_to_move_toggle_between_sideboard_and_mainboard() {
    let mut ctrl = LimitedArenaController::new_standard_sealed(TEST_SEED + 13).unwrap();
    let builder = ctrl.deckbuilder_mut().unwrap();
    let uid = builder.pool_cards[0].uid;

    assert_eq!(builder.toggle_card(uid).unwrap(), CardZone::Mainboard);
    assert_eq!(builder.mainboard_uids, vec![uid]);
    assert_eq!(builder.filtered_sideboard().len(), 89);

    assert_eq!(builder.toggle_card(uid).unwrap(), CardZone::PoolSideboard);
    assert!(builder.mainboard_uids.is_empty());
    assert_eq!(builder.filtered_sideboard().len(), 90);

    builder.move_to_mainboard(uid).unwrap();
    builder.move_to_mainboard(uid).unwrap(); // idempotent
    assert_eq!(builder.mainboard_uids.len(), 1);

    builder.move_to_sideboard(uid).unwrap();
    assert!(builder.mainboard_uids.is_empty());

    assert!(matches!(
        builder.move_to_sideboard(uid),
        Err(LimitedUiError::CardNotFound { .. })
    ));
    assert!(matches!(
        builder.toggle_card(999_999),
        Err(LimitedUiError::CardNotFound { .. })
    ));
}

#[test]
fn suggest_basic_lands_proportional_split_sums_to_40() {
    // 23 spells: 18 Blue pips + 9 White pips (2:1 ratio) -> 17 lands => 11 Islands + 6 Plains.
    let mut cards = Vec::new();
    for i in 0..9 {
        cards.push(make_spell(
            i + 1,
            &format!("BlueSpell{i}"),
            &[(DraftColor::Blue, 2)],
            2,
            CardRarity::Common,
        ));
    }
    for i in 0..9 {
        cards.push(make_spell(
            i + 10,
            &format!("WhiteSpell{i}"),
            &[(DraftColor::White, 1)],
            2,
            CardRarity::Common,
        ));
    }
    for i in 0..5 {
        cards.push(make_spell(
            i + 20,
            &format!("Artifact{i}"),
            &[],
            3,
            CardRarity::Common,
        ));
    }

    let mut builder = LimitedDeckbuilderState::from_draft_pool(
        cards,
        "Pip Ratio Test",
        7,
        1,
        CardCatalogSnapshot::new(vec![]),
    );
    for uid in builder.pool_cards.iter().map(|c| c.uid).collect::<Vec<_>>() {
        builder.move_to_mainboard(uid).unwrap();
    }
    assert_eq!(builder.mainboard_uids.len(), 23);

    let suggestion = builder.suggest_basic_lands(SEALED_MIN_DECK_SIZE);
    assert_eq!(suggestion.total(), 17);
    assert_eq!(suggestion.island, 11);
    assert_eq!(suggestion.plains, 6);
    assert_eq!(suggestion.swamp, 0);
    assert_eq!(suggestion.mountain, 0);
    assert_eq!(suggestion.forest, 0);

    let applied = builder.apply_suggested_basic_lands(SEALED_MIN_DECK_SIZE);
    assert_eq!(applied, suggestion);
    assert_eq!(builder.mainboard_count(), 40);
}

#[test]
fn suggest_basic_lands_colorless_pool_distributes_evenly_to_40() {
    let cards: Vec<DraftCardInstance> = (0..25)
        .map(|i| make_spell(i + 1, &format!("Construct{i}"), &[], 2, CardRarity::Common))
        .collect();
    let mut builder = LimitedDeckbuilderState::from_draft_pool(
        cards,
        "Colorless Test",
        9,
        1,
        CardCatalogSnapshot::new(vec![]),
    );
    for uid in 1..=25 {
        builder.move_to_mainboard(uid).unwrap();
    }
    let suggestion = builder.apply_suggested_basic_lands(40);
    assert_eq!(suggestion.total(), 15);
    assert_eq!(suggestion.plains, 3);
    assert_eq!(suggestion.island, 3);
    assert_eq!(suggestion.swamp, 3);
    assert_eq!(suggestion.mountain, 3);
    assert_eq!(suggestion.forest, 3);
    assert_eq!(builder.mainboard_count(), 40);
}

#[test]
fn manual_basic_land_adjustment_clamps_at_zero() {
    let mut ctrl = LimitedArenaController::new_standard_sealed(TEST_SEED + 14).unwrap();
    let builder = ctrl.deckbuilder_mut().unwrap();
    builder.set_basic_land(DraftColor::Green, 2);
    builder.adjust_basic_land(DraftColor::Green, 5);
    assert_eq!(builder.basic_lands.forest, 7);
    builder.adjust_basic_land(DraftColor::Green, -20);
    assert_eq!(builder.basic_lands.forest, 0);
}

#[test]
fn limited_legality_indicator_and_export_enforce_40_card_minimum() {
    let mut ctrl = LimitedArenaController::new_standard_sealed(TEST_SEED + 15).unwrap();
    let builder = ctrl.deckbuilder_mut().unwrap();

    for card in builder
        .pool_cards
        .iter()
        .take(15)
        .map(|c| c.uid)
        .collect::<Vec<_>>()
    {
        builder.move_to_mainboard(card).unwrap();
    }
    let illegal = builder.legality_status();
    assert!(!illegal.is_legal);
    assert_eq!(illegal.current_mainboard, 15);
    assert_eq!(illegal.missing_cards, 25);
    assert!(matches!(
        builder.export_decklist(),
        Err(LimitedUiError::DeckTooSmall {
            min: 40,
            actual: 15
        })
    ));

    let _ = builder.apply_suggested_basic_lands(40);
    let legal = builder.legality_status();
    assert!(legal.is_legal);
    assert_eq!(legal.current_mainboard, 40);
    assert_eq!(legal.missing_cards, 0);

    let deck = builder.export_decklist().unwrap();
    assert_eq!(deck.mainboard_count(), 40);
    assert_eq!(deck.sideboard_count(), 75);
}

#[test]
fn mana_curve_histogram_counts_match_nonland_mainboard() {
    let cards = vec![
        make_spell(
            1,
            "ZeroDrop",
            &[(DraftColor::White, 1)],
            0,
            CardRarity::Common,
        ),
        make_spell(
            2,
            "OneDrop",
            &[(DraftColor::White, 1)],
            1,
            CardRarity::Common,
        ),
        make_spell(
            3,
            "TwoDropA",
            &[(DraftColor::Blue, 1)],
            2,
            CardRarity::Common,
        ),
        make_spell(
            4,
            "TwoDropB",
            &[(DraftColor::Blue, 1)],
            2,
            CardRarity::Common,
        ),
        make_spell(
            5,
            "BigFinisher",
            &[(DraftColor::Blue, 2)],
            7,
            CardRarity::Rare,
        ),
    ];
    let mut builder = LimitedDeckbuilderState::from_draft_pool(
        cards,
        "Curve Test",
        11,
        1,
        CardCatalogSnapshot::new(vec![]),
    );
    for uid in 1..=5 {
        builder.move_to_mainboard(uid).unwrap();
    }
    let curve = builder.curve_histogram();
    assert_eq!(curve.len(), 7);
    assert_eq!(curve[0].count, 1);
    assert_eq!(curve[1].count, 1);
    assert_eq!(curve[2].count, 2);
    assert_eq!(curve[6].label, "6+");
    assert_eq!(curve[6].count, 1);
    assert_eq!(curve.iter().map(|b| b.count).sum::<usize>(), 5);
    assert_eq!(curve[2].share_pct, 40);
}

#[test]
fn sealed_auto_build_validates_and_exports_mtga_text() {
    let mut ctrl = LimitedArenaController::new_standard_sealed(TEST_SEED + 16).unwrap();
    let builder = ctrl.deckbuilder_mut().unwrap();
    let build = builder.auto_build_recommended().unwrap();
    assert!(build.legality.is_legal);
    assert_eq!(build.legality.mainboard_count, 40);
    assert_eq!(builder.mainboard_count(), 40);

    let validated = builder.validate_and_build().unwrap();
    assert!(validated.legality.is_legal);
    let text = builder.export_decklist_text().unwrap();
    assert!(text.contains("Deck"));
    assert!(text.contains("Sideboard"));
    let exported = ctrl.export_decklist().unwrap();
    assert_eq!(exported.mainboard_count(), 40);
}

#[test]
fn deterministic_fnv1a_digest_matches_identical_runs_and_diverges_on_change() {
    let pool_a = CardPool::from_hsr_combined();
    let pool_b = CardPool::from_hsr_combined();
    let mut ctrl_a = LimitedArenaController::new_standard_8p_draft(pool_a, TEST_SEED + 17).unwrap();
    let ctrl_b = LimitedArenaController::new_standard_8p_draft(pool_b, TEST_SEED + 17).unwrap();

    assert_eq!(ctrl_a.digest().unwrap(), ctrl_b.digest().unwrap());
    assert_eq!(
        ctrl_a.view_for_seat(0).unwrap().digest,
        ctrl_b.view_for_seat(0).unwrap().digest
    );

    let first_uid = ctrl_a.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
    ctrl_a.reserve_card(0, Some(first_uid)).unwrap();
    assert_ne!(ctrl_a.digest().unwrap(), ctrl_b.digest().unwrap());
}

#[test]
fn booster_draft_controller_json_roundtrip_preserves_state() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 18).unwrap();
    for _ in 0..4 {
        let uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, uid).unwrap();
    }
    let next_uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
    ctrl.reserve_card(0, Some(next_uid)).unwrap();

    let json = ctrl.to_json().unwrap();
    let restored = LimitedArenaController::from_json(&json).unwrap();
    assert_eq!(ctrl.digest().unwrap(), restored.digest().unwrap());
    assert_eq!(
        ctrl.view_for_seat(0).unwrap(),
        restored.view_for_seat(0).unwrap()
    );
}

#[test]
fn sealed_deckbuilder_json_roundtrip_preserves_state() {
    let mut ctrl = LimitedArenaController::new_standard_sealed(TEST_SEED + 19).unwrap();
    let builder = ctrl.deckbuilder_mut().unwrap();
    let _ = builder.auto_build_recommended().unwrap();
    let json = builder.to_json().unwrap();
    let restored = LimitedDeckbuilderState::from_json(&json).unwrap();
    assert_eq!(builder.digest().unwrap(), restored.digest().unwrap());
    assert_eq!(builder.mainboard_count(), restored.mainboard_count());

    let ctrl_json = ctrl.to_json().unwrap();
    let ctrl_restored = LimitedArenaController::from_json(&ctrl_json).unwrap();
    assert_eq!(ctrl.digest().unwrap(), ctrl_restored.digest().unwrap());
}

#[test]
fn showcase_draft_sealed_gui_ux_is_deterministic_and_verified() {
    let r1 = showcase_draft_sealed_gui_ux();
    let r2 = showcase_draft_sealed_gui_ux();
    assert_eq!(r1, r2);
    assert_eq!(r1.seed, SHOWCASE_GUI_SEED);
    assert_eq!(r1.draft_seat_count, 8);
    assert_eq!(r1.pass_codes_observed, vec!["P1L", "P2R", "P3L"]);
    assert_eq!(r1.human_picks_count, 45);
    assert_eq!(r1.total_pod_cards, 360);
    assert!(r1.redaction_verified);
    assert!(r1.timeout_auto_pick_verified);
    assert_eq!(r1.sealed_pool_size, 90);
    assert_eq!(r1.sealed_mainboard_count, 40);
    assert!(r1.sealed_deck_legal);
    assert_ne!(r1.report_hash, 0);

    let json = showcase_draft_sealed_gui_ux_json();
    assert!(json.contains("\"P2R\""));
}

#[test]
fn draft_sealed_ui_summaries_and_snapshot_are_ascii_safe_and_deterministic() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, TEST_SEED + 77).unwrap();
    assert!(ctrl.last_event_summary().is_ascii());

    let view0 = ctrl.view_for_seat(0).unwrap();
    assert!(view0.color_signal_hint.message.is_ascii());
    assert!(view0.pass_code.is_ascii());
    for node in &view0.pod_ring.seats {
        assert!(node.display_name.is_ascii());
        assert!(node.role.badge_label().is_ascii());
    }

    let first_uid = view0.active_pack.unwrap()[0].uid;
    let _ = ctrl.lock_pick(0, first_uid).unwrap();
    assert!(ctrl.last_event_summary().is_ascii());
    assert!(ctrl.last_event_summary().contains(" - passing "));

    let _ = ctrl.tick_timer(600).unwrap();
    assert!(ctrl.last_event_summary().is_ascii());

    let _ = ctrl.auto_draft_remaining().unwrap();
    assert!(ctrl.last_event_summary().is_ascii());
    assert!(ctrl.last_event_summary().contains("Draft complete - "));

    let snap_json_a = ctrl.to_json().unwrap();
    let restored = LimitedArenaController::from_json(&snap_json_a).unwrap();
    let snap_json_b = restored.to_json().unwrap();
    assert_eq!(snap_json_a, snap_json_b);
    assert_eq!(ctrl.digest().unwrap(), restored.digest().unwrap());

    let _ = ctrl.open_draft_deckbuilder(0).unwrap();
    assert!(ctrl.last_event_summary().is_ascii());

    let r1 = showcase_draft_sealed_gui_ux_json();
    let r2 = showcase_draft_sealed_gui_ux_json();
    assert_eq!(r1, r2);
    assert!(r1.is_ascii(), "showcase JSON contains non-ASCII chars");
}
