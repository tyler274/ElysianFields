use std::collections::BTreeSet;

use ef_arena_board_presets::{
    BoardPresetsEngine, BoardPresetsError, BrowsableZone, CameraPreset, CardColor, CounterEntry,
    CounterKind, ExileSubFilter, GlobalRegionKind, NormalizedRect, SummoningState, TapState,
    TokenCard, TokenRenderEntry, VIEWPORT_MAX_BPS, VisibilityState, ZoneCardEntry, ZoneFilter,
    ZoneSlotKind, ZoneSortOrder, compute_layout_plan, format_counter_badges,
    showcase_arena_board_presets, showcase_arena_board_presets_json,
};

#[test]
fn t01_one_vs_one_layout_non_overlapping_and_in_bounds() {
    let plan = compute_layout_plan(CameraPreset::OneVsOne, 2, 0).expect("valid 1v1 layout");
    assert_eq!(plan.seat_layouts.len(), 2);
    assert!(plan.verify_non_overlapping().is_ok());
    for rect in plan.all_leaf_rects() {
        assert!(rect.right() <= VIEWPORT_MAX_BPS);
        assert!(rect.bottom() <= VIEWPORT_MAX_BPS);
        assert!(rect.area() > 0);
    }
}

#[test]
fn t02_commander_2x2_layout_non_overlapping_and_all_zones_present() {
    let plan = compute_layout_plan(CameraPreset::Commander2x2, 4, 0).expect("valid 2x2 layout");
    assert_eq!(plan.seat_layouts.len(), 4);
    assert!(plan.verify_non_overlapping().is_ok());
    for seat in &plan.seat_layouts {
        assert_eq!(seat.zones.len(), ZoneSlotKind::ALL.len());
    }
}

#[test]
fn t03_two_headed_giant_layout_pairs_teams_and_non_overlapping() {
    let plan = compute_layout_plan(CameraPreset::TwoHeadedGiant, 4, 0).expect("valid 2HG layout");
    assert_eq!(plan.seat_layouts.len(), 4);
    assert!(plan.verify_non_overlapping().is_ok());

    let viewer = plan.seat_layout(0).expect("seat 0");
    let mate = plan.seat_layout(1).expect("seat 1");
    let opp_a = plan.seat_layout(2).expect("seat 2");
    let opp_b = plan.seat_layout(3).expect("seat 3");
    assert_eq!(viewer.team, Some(0));
    assert_eq!(mate.team, Some(0));
    assert_eq!(opp_a.team, Some(1));
    assert_eq!(opp_b.team, Some(1));
    // Viewer team sits on bottom half; opponents sit on top half.
    assert!(viewer.bounds.y > opp_a.bounds.y);
    assert_eq!(viewer.bounds.y, mate.bounds.y);
    assert_eq!(opp_a.bounds.y, opp_b.bounds.y);
}

#[test]
fn t04_compact_mobile_layout_non_overlapping_and_full_width_action_bar() {
    let plan =
        compute_layout_plan(CameraPreset::CompactMobile, 2, 0).expect("valid compact mobile");
    assert_eq!(plan.seat_layouts.len(), 2);
    assert!(plan.verify_non_overlapping().is_ok());
    let action_bar = plan
        .global_regions
        .iter()
        .find(|g| g.kind == GlobalRegionKind::ActionBar)
        .expect("action bar");
    assert!(action_bar.rect.width >= 9_000);
}

#[test]
fn t05_spectator_broadcast_2_and_4_seat_non_overlapping_with_ticker() {
    for seats in [2u8, 4u8] {
        let plan = compute_layout_plan(CameraPreset::SpectatorBroadcast, seats, 0)
            .expect("valid spectator layout");
        assert_eq!(plan.seat_layouts.len(), seats as usize);
        assert!(plan.verify_non_overlapping().is_ok());
        assert!(
            plan.global_regions
                .iter()
                .any(|g| g.kind == GlobalRegionKind::BroadcastTicker)
        );
    }
}

#[test]
fn t06_commander_2x2_seat_rotation_puts_viewer_in_slot_zero() {
    for viewer in 0..4u8 {
        let plan = compute_layout_plan(CameraPreset::Commander2x2, 4, viewer).expect("valid");
        let slot0 = plan
            .seat_layouts
            .iter()
            .find(|s| s.relative_slot == 0)
            .expect("slot 0");
        assert_eq!(slot0.seat, viewer);
        let slot1 = plan
            .seat_layouts
            .iter()
            .find(|s| s.relative_slot == 1)
            .expect("slot 1");
        assert_eq!(slot1.seat, (viewer + 1) % 4);
        assert!(plan.verify_non_overlapping().is_ok());
    }
}

#[test]
fn t07_two_headed_giant_rotation_keeps_opposing_viewer_team_on_bottom() {
    let plan = compute_layout_plan(CameraPreset::TwoHeadedGiant, 4, 3).expect("valid 2HG");
    let s3 = plan.seat_layout(3).expect("seat 3");
    let s2 = plan.seat_layout(2).expect("seat 2");
    let s0 = plan.seat_layout(0).expect("seat 0");
    assert_eq!(s3.relative_slot, 0);
    assert_eq!(s2.relative_slot, 1);
    assert_eq!(s3.team, Some(0));
    assert_eq!(s2.team, Some(0));
    assert_eq!(s0.team, Some(1));
    assert!(s3.bounds.y > s0.bounds.y);
}

#[test]
fn t08_invalid_seat_count_and_viewer_seat_rejected() {
    let err1 = compute_layout_plan(CameraPreset::OneVsOne, 4, 0).expect_err("must reject 4 in 1v1");
    assert!(matches!(err1, BoardPresetsError::InvalidSeatCount { .. }));

    let err2 =
        compute_layout_plan(CameraPreset::Commander2x2, 2, 0).expect_err("must reject 2 in 2x2");
    assert!(matches!(err2, BoardPresetsError::InvalidSeatCount { .. }));

    let err3 =
        compute_layout_plan(CameraPreset::Commander2x2, 4, 4).expect_err("viewer out of range");
    assert!(matches!(err3, BoardPresetsError::InvalidViewerSeat { .. }));
}

#[test]
fn t09_normalized_rect_overlap_and_contains_helpers() {
    let a = NormalizedRect::new(0, 0, 500, 500);
    let b = NormalizedRect::new(500, 0, 500, 500);
    let c = NormalizedRect::new(499, 100, 200, 200);
    assert!(!a.overlaps(&b), "touching edges must not overlap");
    assert!(a.overlaps(&c), "shared interior must overlap");
    assert!(a.contains_rect(&NormalizedRect::new(10, 10, 100, 100)));
    assert!(!a.contains_rect(&c));
}

#[test]
fn t10_zone_browser_graveyard_filter_and_search_across_seats() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::Commander2x2, 4, 0).expect("engine");
    let mut bolt = ZoneCardEntry::face_up(
        "gy-1",
        "Lightning Bolt",
        0,
        BrowsableZone::Graveyard,
        1,
        "Instant",
    );
    bolt.colors = vec![CardColor::Red];
    let mut wrath = ZoneCardEntry::face_up(
        "gy-2",
        "Wrath of God",
        1,
        BrowsableZone::Graveyard,
        4,
        "Sorcery",
    );
    wrath.colors = vec![CardColor::White];
    let mut faithless = ZoneCardEntry::face_up(
        "gy-3",
        "Faithless Looting",
        1,
        BrowsableZone::Graveyard,
        1,
        "Sorcery",
    );
    faithless.colors = vec![CardColor::Red];
    faithless.rules_tags = vec!["flashback".to_owned()];

    engine.zone_browser_mut().add_card(bolt);
    engine.zone_browser_mut().add_card(wrath);
    engine.zone_browser_mut().add_card(faithless);
    engine.zone_browser_mut().open(BrowsableZone::Graveyard);

    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Graveyard,
        seat_filter: Some(1),
        search_query: "flashback".to_owned(),
        card_type_filter: None,
        color_filter: Some(CardColor::Red),
        exile_sub_filter: ExileSubFilter::All,
        sort: ZoneSortOrder::OrderEnteredDesc,
    });

    let view = engine.zone_view();
    assert_eq!(view.total_in_zone_for_seat_filter, 2);
    assert_eq!(view.total_matching, 1);
    assert_eq!(
        view.face_up_items[0].name.as_deref(),
        Some("Faithless Looting")
    );
}

#[test]
fn t11_zone_browser_sort_orders_deterministic() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "c1",
        "Sol Ring",
        0,
        BrowsableZone::Graveyard,
        1,
        "Artifact",
    ));
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "c2",
        "Counterspell",
        0,
        BrowsableZone::Graveyard,
        2,
        "Instant",
    ));
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "c3",
        "Avacyn, Angel of Hope",
        0,
        BrowsableZone::Graveyard,
        8,
        "Creature",
    ));

    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Graveyard,
        sort: ZoneSortOrder::ManaValueDesc,
        ..ZoneFilter::default()
    });
    let mv_names: Vec<_> = engine
        .zone_view()
        .face_up_items
        .into_iter()
        .filter_map(|c| c.name)
        .collect();
    assert_eq!(
        mv_names,
        vec!["Avacyn, Angel of Hope", "Counterspell", "Sol Ring"]
    );

    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Graveyard,
        sort: ZoneSortOrder::NameAsc,
        ..ZoneFilter::default()
    });
    let alpha_names: Vec<_> = engine
        .zone_view()
        .face_up_items
        .into_iter()
        .filter_map(|c| c.name)
        .collect();
    assert_eq!(
        alpha_names,
        vec!["Avacyn, Angel of Hope", "Counterspell", "Sol Ring"]
    );
}

#[test]
fn t12_exile_separates_face_up_and_face_down_with_owner_visibility() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "ex-pub",
        "Swords to Plowshares",
        1,
        BrowsableZone::Exile,
        1,
        "Instant",
    ));
    let mut secret =
        ZoneCardEntry::exile_face_down("secret-embercleave", "Embercleave", 0, 6, "Artifact");
    secret.colors = vec![CardColor::Red];
    secret.rules_tags = vec!["foretell".to_owned()];
    engine.zone_browser_mut().add_card(secret);
    engine.zone_browser_mut().open(BrowsableZone::Exile);

    // Owner (seat 0) sees both face-up and face-down details.
    let owner_view = engine.zone_view();
    assert_eq!(owner_view.face_up_items.len(), 1);
    assert_eq!(owner_view.face_down_items.len(), 1);
    assert_eq!(owner_view.redacted_count, 0);
    assert!(!owner_view.face_down_items[0].is_redacted);
    assert_eq!(
        owner_view.face_down_items[0].name.as_deref(),
        Some("Embercleave")
    );
    assert_eq!(
        owner_view.face_down_items[0].display_id,
        "secret-embercleave"
    );

    // Opponent (seat 1) sees face-down card completely redacted, including display_id.
    engine.rotate_viewer(1).expect("rotate");
    let opp_view = engine.zone_view();
    assert_eq!(opp_view.face_up_items.len(), 1);
    assert_eq!(opp_view.face_down_items.len(), 1);
    assert_eq!(opp_view.redacted_count, 1);
    let hidden = &opp_view.face_down_items[0];
    assert!(hidden.is_redacted);
    assert!(hidden.name.is_none());
    assert!(hidden.mana_value.is_none());
    assert!(hidden.card_type.is_none());
    assert!(hidden.colors.is_empty());
    assert!(hidden.rules_tags.is_empty());
    assert!(hidden.display_id.starts_with("hidden-seat0-"));
    assert!(!hidden.display_id.contains("embercleave"));
}

#[test]
fn t13_exile_search_and_filters_do_not_leak_face_down_cards() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 1).expect("engine");
    let mut secret = ZoneCardEntry::exile_face_down("s-1", "Doomsday", 0, 3, "Sorcery");
    secret.colors = vec![CardColor::Black];
    engine.zone_browser_mut().add_card(secret);

    // Search query matching secret name returns 0 for non-owner.
    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Exile,
        search_query: "doomsday".to_owned(),
        ..ZoneFilter::default()
    });
    assert_eq!(engine.zone_view().total_matching, 0);

    // Color filter matching secret color returns 0 for non-owner.
    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Exile,
        color_filter: Some(CardColor::Black),
        ..ZoneFilter::default()
    });
    assert_eq!(engine.zone_view().total_matching, 0);

    // Card type filter matching secret type returns 0 for non-owner.
    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Exile,
        card_type_filter: Some("Sorcery".to_owned()),
        ..ZoneFilter::default()
    });
    assert_eq!(engine.zone_view().total_matching, 0);

    // Sub-filter FaceDownOnly without content query still shows redacted placeholder count.
    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Exile,
        exile_sub_filter: ExileSubFilter::FaceDownOnly,
        ..ZoneFilter::default()
    });
    let view = engine.zone_view();
    assert_eq!(view.face_up_items.len(), 0);
    assert_eq!(view.face_down_items.len(), 1);
    assert_eq!(view.redacted_count, 1);
}

#[test]
fn t14_command_zone_tracks_tax_and_always_stays_public() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::Commander2x2, 4, 2).expect("engine");
    let mut cmd = ZoneCardEntry::face_up(
        "cmd-1",
        "Krenko, Mob Boss",
        0,
        BrowsableZone::CommandZone,
        4,
        "Legendary Creature",
    );
    // Attempt to mark command zone card face-down; browser must force it FaceUp.
    cmd.visibility = VisibilityState::FaceDown;
    cmd.command_tax_casts = 3;
    engine.zone_browser_mut().add_card(cmd);
    engine.zone_browser_mut().open(BrowsableZone::CommandZone);

    let view = engine.zone_view();
    assert_eq!(view.face_up_items.len(), 1);
    assert_eq!(view.face_down_items.len(), 0);
    assert_eq!(view.face_up_items[0].command_tax_casts, 3);
    assert_eq!(view.face_up_items[0].command_tax_mana, 6);
    assert!(!view.face_up_items[0].is_redacted);
}

#[test]
fn t15_zone_browser_seat_summaries_accurate() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "g1",
        "Opt",
        0,
        BrowsableZone::Graveyard,
        1,
        "Instant",
    ));
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "e1",
        "Path",
        0,
        BrowsableZone::Exile,
        1,
        "Instant",
    ));
    engine
        .zone_browser_mut()
        .add_card(ZoneCardEntry::exile_face_down(
            "e2",
            "Gonti Pick",
            1,
            3,
            "Creature",
        ));
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "c1",
        "Thrasios",
        1,
        BrowsableZone::CommandZone,
        2,
        "Legendary Creature",
    ));

    let summaries = engine.zone_view().summary_by_seat;
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].graveyard_count, 1);
    assert_eq!(summaries[0].exile_face_up_count, 1);
    assert_eq!(summaries[0].exile_face_down_count, 0);
    assert_eq!(summaries[1].exile_face_down_count, 1);
    assert_eq!(summaries[1].command_zone_count, 1);
}

#[test]
fn t16_five_hundred_identical_tokens_collapse_into_one_stack() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    for i in 0..500u32 {
        engine.add_token(TokenCard::simple(
            format!("gob-{i:03}"),
            0,
            "Goblin",
            1,
            1,
            vec![CardColor::Red],
        ));
    }

    let stacks = engine.grouped_tokens();
    assert_eq!(stacks.len(), 1);
    assert_eq!(stacks[0].count, 500);
    assert_eq!(stacks[0].representative_id, "gob-000");
    assert_eq!(stacks[0].display_label, "Goblin 1/1 x500");

    let rendered = engine.rendered_token_entries();
    assert_eq!(rendered.len(), 1);
    assert!(matches!(
        rendered[0],
        TokenRenderEntry::CollapsedStack { .. }
    ));
}

#[test]
fn t17_five_hundred_tokens_split_by_tap_state_and_summoning_sickness() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    for i in 0..500u32 {
        let mut t = TokenCard::simple(
            format!("tok-{i:03}"),
            0,
            "Soldier",
            1,
            1,
            vec![CardColor::White],
        );
        if (150..350).contains(&i) {
            t.tap_state = TapState::Tapped;
        } else if i >= 350 {
            t.sick_state = SummoningState::SummoningSick;
        }
        engine.add_token(t);
    }

    let stacks = engine.grouped_tokens();
    assert_eq!(stacks.len(), 3);
    let counts: Vec<usize> = stacks.iter().map(|s| s.count).collect();
    assert!(counts.contains(&150));
    assert!(counts.contains(&200));
    assert_eq!(counts.iter().sum::<usize>(), 500);
}

#[test]
fn t18_tokens_split_by_counters_keywords_colors_and_pt() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    let base = TokenCard::simple("t1", 0, "Angel", 4, 4, vec![CardColor::White]);

    let mut with_kw = base.clone();
    with_kw.instance_id = "t2".to_owned();
    with_kw.keywords = vec!["Flying".to_owned(), "Vigilance".to_owned()];

    let mut with_kw_reordered = base.clone();
    with_kw_reordered.instance_id = "t3".to_owned();
    with_kw_reordered.keywords = vec!["vigilance".to_owned(), "flying".to_owned()];

    let mut with_counter = with_kw.clone();
    with_counter.instance_id = "t4".to_owned();
    with_counter.counters = vec![CounterEntry::new(CounterKind::PlusOnePlusOne, 2)];

    let mut diff_color = base.clone();
    diff_color.instance_id = "t5".to_owned();
    diff_color.colors = vec![CardColor::White, CardColor::Red];

    let mut diff_pt = base.clone();
    diff_pt.instance_id = "t6".to_owned();
    diff_pt.power = 3;
    diff_pt.toughness = 3;

    engine.set_tokens(vec![
        base,
        with_kw,
        with_kw_reordered,
        with_counter,
        diff_color,
        diff_pt,
    ]);

    let stacks = engine.grouped_tokens();
    assert_eq!(
        stacks.len(),
        5,
        "reordered/case-variant keywords must merge"
    );
    let merged_kw = stacks
        .iter()
        .find(|s| s.keywords.len() == 2 && s.counters.is_empty())
        .expect("merged keyword stack");
    assert_eq!(merged_kw.count, 2);

    let boosted = stacks
        .iter()
        .find(|s| !s.counters.is_empty())
        .expect("boosted stack");
    assert_eq!(boosted.effective_power, 6);
    assert_eq!(boosted.effective_toughness, 6);
}

#[test]
fn t19_token_stack_expand_collapse_toggle() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    for i in 0..4u32 {
        engine.add_token(TokenCard::simple(
            format!("elf-{i}"),
            0,
            "Elf Warrior",
            1,
            1,
            vec![CardColor::Green],
        ));
    }

    let gid = engine.grouped_tokens()[0].group_id.clone();
    assert_eq!(engine.rendered_token_entries().len(), 1);

    let expanded = engine.toggle_token_group(&gid).expect("toggle expand");
    assert!(expanded);
    let entries = engine.rendered_token_entries();
    assert_eq!(entries.len(), 4);
    assert!(
        entries
            .iter()
            .all(|e| matches!(e, TokenRenderEntry::ExpandedMember { .. }))
    );

    let collapsed = engine.toggle_token_group(&gid).expect("toggle collapse");
    assert!(!collapsed);
    assert_eq!(engine.rendered_token_entries().len(), 1);
}

#[test]
fn t20_toggle_unknown_token_group_returns_error() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    let err = engine
        .toggle_token_group("tokgrp-does-not-exist")
        .expect_err("must reject unknown group");
    assert!(matches!(err, BoardPresetsError::UnknownTokenGroup { .. }));
}

#[test]
fn t21_all_twelve_counter_badges_formatted_deterministically() {
    let entries: Vec<CounterEntry> = CounterKind::ALL
        .into_iter()
        .enumerate()
        .map(|(i, k)| CounterEntry::new(k, (i as u32) + 2))
        .collect();
    let badges = format_counter_badges(&entries);
    assert_eq!(badges.len(), 12);

    let texts: BTreeSet<String> = badges.iter().map(|b| b.badge_text.clone()).collect();
    assert!(texts.contains("+1/+1 x2"));
    assert!(texts.contains("-1/-1 x3"));
    assert!(texts.contains("Loyalty: 4"));
    assert!(texts.contains("Shield: 5"));
    assert!(texts.contains("Stun: 6"));
    assert!(texts.contains("Charge: 7"));
    assert!(texts.contains("Rad: 8"));
    assert!(texts.contains("Oil: 9"));
    assert!(texts.contains("Time: 10"));
    assert!(texts.contains("Energy: 11"));
    assert!(texts.contains("Lore: 12"));
    assert!(texts.contains("Finality: 13"));
}

#[test]
fn t22_counter_normalization_merges_duplicates_and_drops_zeroes() {
    let raw = vec![
        CounterEntry::new(CounterKind::PlusOnePlusOne, 1),
        CounterEntry::new(CounterKind::Oil, 0),
        CounterEntry::new(CounterKind::PlusOnePlusOne, 2),
        CounterEntry::new(CounterKind::Shield, 1),
    ];
    let badges = format_counter_badges(&raw);
    assert_eq!(badges.len(), 2);
    assert_eq!(badges[0].kind, CounterKind::PlusOnePlusOne);
    assert_eq!(badges[0].count, 3);
    assert_eq!(badges[0].badge_text, "+1/+1 x3");
    assert_eq!(badges[1].kind, CounterKind::Shield);
    assert_eq!(badges[1].badge_text, "Shield: 1");
}

#[test]
fn t23_effective_pt_combines_plus_and_minus_counters() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    let mut t = TokenCard::simple("t1", 0, "Servo", 1, 1, vec![CardColor::Colorless]);
    t.counters = vec![
        CounterEntry::new(CounterKind::PlusOnePlusOne, 3),
        CounterEntry::new(CounterKind::MinusOneMinusOne, 1),
    ];
    engine.add_token(t);
    let stack = &engine.grouped_tokens()[0];
    assert_eq!(stack.effective_power, 3);
    assert_eq!(stack.effective_toughness, 3);
    assert_eq!(stack.display_label, "Servo 3/3");
}

#[test]
fn t24_json_snapshot_round_trip_and_fnv1a_digest_stable() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::Commander2x2, 4, 1).expect("engine");
    engine.zone_browser_mut().add_card(ZoneCardEntry::face_up(
        "cmd-a",
        "Meren of Clan Nel Toth",
        1,
        BrowsableZone::CommandZone,
        4,
        "Legendary Creature",
    ));
    engine
        .zone_browser_mut()
        .add_card(ZoneCardEntry::exile_face_down(
            "ex-s",
            "Force of Will",
            2,
            5,
            "Instant",
        ));
    engine.zone_browser_mut().open(BrowsableZone::Exile);

    for i in 0..20u32 {
        engine.add_token(TokenCard::simple(
            format!("t-{i}"),
            1,
            "Treasure",
            0,
            0,
            vec![CardColor::Colorless],
        ));
    }
    let gid = engine.grouped_tokens()[0].group_id.clone();
    engine.set_group_expanded(&gid, true).expect("expand");

    let json = engine.to_json().expect("serialize");
    let restored = BoardPresetsEngine::from_json(&json).expect("deserialize");
    assert_eq!(engine, restored);
    assert_eq!(engine.digest(), restored.digest());
    assert_eq!(engine.digest_u64(), restored.digest_u64());
    assert_eq!(engine.digest().len(), 16);
}

#[test]
fn t25_digest_changes_when_state_changes() {
    let mut a = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("a");
    let b = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("b");
    assert_eq!(a.digest(), b.digest());
    a.rotate_viewer(1).expect("rotate");
    assert_ne!(a.digest(), b.digest());
}

#[test]
fn t26_showcase_arena_board_presets_valid_and_deterministic() {
    let s1 = showcase_arena_board_presets();
    let s2 = showcase_arena_board_presets();
    assert_eq!(s1, s2);
    assert_eq!(s1.preset_count, 5);
    assert_eq!(s1.raw_token_count, 500);
    assert_eq!(s1.grouped_stack_count, 3);
    assert_eq!(s1.exile_face_up_visible, 1);
    assert_eq!(s1.exile_face_down_redacted, 1);
    assert_eq!(s1.sample_counter_badges.len(), 12);
    assert_eq!(s1.snapshot_digest.len(), 16);

    let json = showcase_arena_board_presets_json();
    assert!(json.contains("\"snapshot_digest\""));
    assert!(json.contains("commander_2x2"));
}

#[test]
fn t27_remove_token_prunes_empty_expanded_group() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 0).expect("engine");
    engine.add_token(TokenCard::simple(
        "only",
        0,
        "Spirit",
        1,
        1,
        vec![CardColor::White],
    ));
    let gid = engine.grouped_tokens()[0].group_id.clone();
    engine.set_group_expanded(&gid, true).expect("expand");
    assert!(engine.remove_token("only"));
    assert!(!engine.remove_token("only"));
    assert!(engine.grouped_tokens().is_empty());
}

#[test]
fn t28_exile_sort_does_not_leak_hidden_names_or_mana_values() {
    let mut engine = BoardPresetsEngine::new(CameraPreset::OneVsOne, 2, 1).expect("engine");
    engine
        .zone_browser_mut()
        .add_card(ZoneCardEntry::exile_face_down(
            "z-card",
            "Zulaport Cutthroat",
            0,
            2,
            "Creature",
        ));
    engine
        .zone_browser_mut()
        .add_card(ZoneCardEntry::exile_face_down(
            "a-card",
            "Abrupt Decay",
            0,
            2,
            "Instant",
        ));
    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Exile,
        sort: ZoneSortOrder::NameAsc,
        ..ZoneFilter::default()
    });
    let asc_ids: Vec<String> = engine
        .zone_view()
        .face_down_items
        .into_iter()
        .map(|c| c.display_id)
        .collect();

    engine.zone_browser_mut().set_filter(ZoneFilter {
        zone: BrowsableZone::Exile,
        sort: ZoneSortOrder::NameDesc,
        ..ZoneFilter::default()
    });
    let desc_ids: Vec<String> = engine
        .zone_view()
        .face_down_items
        .into_iter()
        .map(|c| c.display_id)
        .collect();
    assert_eq!(
        asc_ids, desc_ids,
        "sort direction must not permute redacted cards"
    );
}
