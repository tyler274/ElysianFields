use ef_tabletop_hand_layout::{
    BASE_SCALE_BPS, COMMAND_ZONE_SCALE_BPS, CancelReason, CardKind, CardRole, CastTiming,
    DragActionKind, DragCastState, DragOutcome, HOVER_SCALE_BPS, HandCardInput, HandFanConfig,
    HandFanController, HandLayoutError, ManaColor, ManaCost, ManaSource, ManaSourceKind,
    ManaSourceStatus, PlayZoneBounds, PlayabilityGlow, SnapTarget, SourceUtilityFlag,
    TargetingRequirement, TimingWindow, TurnContext, UnplayableReason, ViewportPoint,
    compute_bezier_control, compute_hand_fan, preview_auto_tap, showcase_tabletop_hand_layout,
    showcase_tabletop_hand_layout_json,
};

fn make_basic_hand(count: usize) -> Vec<HandCardInput> {
    (0..count)
        .map(|i| {
            HandCardInput::spell(
                format!("card-{i:02}"),
                format!("Card {i}"),
                CardKind::Sorcery,
                ManaCost {
                    generic: 1,
                    ..ManaCost::zero()
                },
                CastTiming::SorcerySpeed,
            )
        })
        .collect()
}

fn default_ctx(sources: Vec<ManaSource>) -> TurnContext {
    TurnContext {
        timing_window: TimingWindow::SorceryMainEmptyStack,
        land_drops_remaining: 1,
        available_life: 40,
        mana_sources: sources,
    }
}

fn assert_symmetric_fan(count: usize) {
    let hand = make_basic_hand(count);
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "p1",
        "Plains",
        ManaColor::White,
    )]);
    let cfg = HandFanConfig::default();
    let layout = compute_hand_fan(&hand, None, &ctx, None, &cfg);
    assert_eq!(layout.cards.len(), count);

    for i in 0..count / 2 {
        let left = &layout.cards[i];
        let right = &layout.cards[count - 1 - i];
        assert_eq!(
            left.x_bps + right.x_bps,
            2 * cfg.center_x_bps,
            "x symmetry broken for count={count}, pair=({i}, {})",
            count - 1 - i
        );
        assert_eq!(
            left.y_bps,
            right.y_bps,
            "y symmetry broken for count={count}, pair=({i}, {})",
            count - 1 - i
        );
        assert_eq!(
            left.angle_cdeg,
            -right.angle_cdeg,
            "angle symmetry broken for count={count}, pair=({i}, {})",
            count - 1 - i
        );
        assert_eq!(left.scale_bps, BASE_SCALE_BPS);
        assert_eq!(right.scale_bps, BASE_SCALE_BPS);
    }

    if count % 2 == 1 {
        let mid = &layout.cards[count / 2];
        assert_eq!(mid.x_bps, cfg.center_x_bps);
        assert_eq!(mid.y_bps, cfg.base_y_bps);
        assert_eq!(mid.angle_cdeg, 0);
    }

    for card in &layout.cards {
        assert!((0..=10_000).contains(&card.x_bps));
        assert!((0..=10_000).contains(&card.y_bps));
    }
}

fn assert_hovered_card_unobstructed(count: usize, hover_idx: usize) {
    let hand = make_basic_hand(count);
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "p1",
        "Plains",
        ManaColor::White,
    )]);
    let cfg = HandFanConfig::default();
    let hover_id = hand[hover_idx].card_id.clone();
    let layout = compute_hand_fan(&hand, None, &ctx, Some(&hover_id), &cfg);

    let hovered = &layout.cards[hover_idx];
    assert!(hovered.hovered);
    assert_eq!(hovered.angle_cdeg, 0);
    assert_eq!(hovered.scale_bps, HOVER_SCALE_BPS);
    assert_eq!(hovered.y_bps, cfg.hover_y_bps);

    let hover_half_w = (layout.nominal_card_width_bps * i32::from(HOVER_SCALE_BPS) / 10_000) / 2;
    let neighbor_half_w = layout.nominal_card_width_bps / 2;
    let required_sep = hover_half_w + neighbor_half_w;

    for (idx, other) in layout.cards.iter().enumerate() {
        if idx == hover_idx {
            continue;
        }
        assert!(
            hovered.z_index > other.z_index,
            "hovered card must sit above all others"
        );
        let sep = (other.x_bps - hovered.x_bps).abs();
        assert!(
            sep >= required_sep,
            "overlap detected for count={count} hover={hover_idx} other={idx}: sep={sep} < required={required_sep}"
        );
    }
}

#[test]
fn symmetry_1_card() {
    assert_symmetric_fan(1);
}

#[test]
fn symmetry_7_cards() {
    assert_symmetric_fan(7);
}

#[test]
fn symmetry_15_cards() {
    assert_symmetric_fan(15);
}

#[test]
fn symmetry_25_cards() {
    assert_symmetric_fan(25);
}

#[test]
fn empty_hand_still_places_command_zone_slot() {
    let commander = HandCardInput::commander(
        "cmd-0",
        "Astral Warden",
        ManaCost {
            generic: 2,
            white: 1,
            ..ManaCost::zero()
        },
        0,
    );
    let ctx = default_ctx(vec![
        ManaSource::basic_land("l1", "Plains", ManaColor::White),
        ManaSource::basic_land("l2", "Island", ManaColor::Blue),
        ManaSource::basic_land("l3", "Mountain", ManaColor::Red),
    ]);
    let layout = compute_hand_fan(&[], Some(&commander), &ctx, None, &HandFanConfig::default());
    assert!(layout.cards.is_empty());
    let slot = layout.command_zone_slot.expect("command zone slot");
    assert_eq!(slot.scale_bps, COMMAND_ZONE_SCALE_BPS);
    assert_eq!(slot.glow, PlayabilityGlow::CastCommander);
}

#[test]
fn hand_caps_at_25_cards() {
    let hand = make_basic_hand(30);
    let ctx = default_ctx(vec![]);
    let layout = compute_hand_fan(&hand, None, &ctx, None, &HandFanConfig::default());
    assert_eq!(layout.cards.len(), 25);
}

#[test]
fn hover_lift_and_separation_7_cards() {
    assert_hovered_card_unobstructed(7, 3);
}

#[test]
fn hover_lift_and_separation_15_cards() {
    assert_hovered_card_unobstructed(15, 7);
}

#[test]
fn hover_lift_and_separation_25_cards() {
    assert_hovered_card_unobstructed(25, 12);
}

#[test]
fn hover_on_edge_cards_stays_within_viewport() {
    let hand = make_basic_hand(25);
    let ctx = default_ctx(vec![]);
    let cfg = HandFanConfig::default();

    let left_layout = compute_hand_fan(&hand, None, &ctx, Some(&hand[0].card_id), &cfg);
    for c in &left_layout.cards {
        assert!((0..=10_000).contains(&c.x_bps));
    }
    assert_eq!(left_layout.cards[0].angle_cdeg, 0);
    assert_eq!(left_layout.cards[0].scale_bps, HOVER_SCALE_BPS);

    let right_layout = compute_hand_fan(&hand, None, &ctx, Some(&hand[24].card_id), &cfg);
    for c in &right_layout.cards {
        assert!((0..=10_000).contains(&c.x_bps));
    }
    assert_eq!(right_layout.cards[24].angle_cdeg, 0);
    assert_eq!(right_layout.cards[24].scale_bps, HOVER_SCALE_BPS);
}

#[test]
fn hover_command_zone_lifts_with_highest_z() {
    let hand = make_basic_hand(3);
    let cmd = HandCardInput::commander(
        "cmd-1",
        "Star Sovereign",
        ManaCost {
            blue: 1,
            ..ManaCost::zero()
        },
        0,
    );
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "i1",
        "Island",
        ManaColor::Blue,
    )]);
    let layout = compute_hand_fan(
        &hand,
        Some(&cmd),
        &ctx,
        Some("cmd-1"),
        &HandFanConfig::default(),
    );
    let slot = layout.command_zone_slot.unwrap();
    assert!(slot.hovered);
    assert_eq!(slot.scale_bps, HOVER_SCALE_BPS);
    assert!(layout.cards.iter().all(|c| slot.z_index > c.z_index));
}

#[test]
fn glow_classification_land_sorcery_instant_commander() {
    let sources = vec![
        ManaSource::basic_land("l1", "Plains", ManaColor::White),
        ManaSource::basic_land("l2", "Island", ManaColor::Blue),
        ManaSource::basic_land("l3", "Mountain", ManaColor::Red),
    ];
    let ctx = default_ctx(sources);

    let land = HandCardInput::land("c-land", "Plains");
    let sorcery = HandCardInput::spell(
        "c-sorc",
        "Day of Judgment",
        CardKind::Sorcery,
        ManaCost {
            generic: 1,
            white: 1,
            ..ManaCost::zero()
        },
        CastTiming::SorcerySpeed,
    );
    let instant = HandCardInput::spell(
        "c-inst",
        "Brainstorm",
        CardKind::Instant,
        ManaCost {
            blue: 1,
            ..ManaCost::zero()
        },
        CastTiming::InstantSpeed,
    );
    let commander = HandCardInput::commander(
        "c-cmd",
        "Solar Archon",
        ManaCost {
            generic: 1,
            white: 1,
            red: 1,
            ..ManaCost::zero()
        },
        0,
    );

    let layout = compute_hand_fan(
        &[land, sorcery, instant],
        Some(&commander),
        &ctx,
        None,
        &HandFanConfig::default(),
    );
    assert_eq!(layout.cards[0].glow, PlayabilityGlow::PlayLand);
    assert_eq!(layout.cards[0].glow.aura_hex(), "#22C55E");
    assert_eq!(layout.cards[1].glow, PlayabilityGlow::CastSorceryMain);
    assert_eq!(layout.cards[1].glow.aura_hex(), "#F59E0B");
    assert_eq!(layout.cards[2].glow, PlayabilityGlow::CastInstantPriority);
    assert_eq!(layout.cards[2].glow.aura_hex(), "#06B6D4");
    let cmd_slot = layout.command_zone_slot.unwrap();
    assert_eq!(cmd_slot.glow, PlayabilityGlow::CastCommander);
    assert_eq!(cmd_slot.glow.aura_hex(), "#A855F7");
    assert_eq!(cmd_slot.glow.accent_hex(), "#F59E0B");
}

#[test]
fn unplayable_reasons_cover_all_gates() {
    let land = HandCardInput::land("l", "Forest");
    let sorcery = HandCardInput::spell(
        "s",
        "Divination",
        CardKind::Sorcery,
        ManaCost {
            generic: 1,
            ..ManaCost::zero()
        },
        CastTiming::SorcerySpeed,
    );
    let targeted = HandCardInput {
        targeting: TargetingRequirement::RequiresTarget {
            has_legal_targets: false,
        },
        ..HandCardInput::spell(
            "t",
            "Doom Blade",
            CardKind::Instant,
            ManaCost {
                black: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        )
    };
    let taxed_cmd = HandCardInput::commander(
        "cmd",
        "Expensive General",
        ManaCost {
            generic: 1,
            black: 1,
            ..ManaCost::zero()
        },
        2,
    );

    let locked_ctx = TurnContext {
        timing_window: TimingWindow::Locked,
        land_drops_remaining: 1,
        available_life: 40,
        mana_sources: vec![ManaSource::basic_land("sw1", "Swamp", ManaColor::Black)],
    };
    let l1 = compute_hand_fan(
        std::slice::from_ref(&land),
        None,
        &locked_ctx,
        None,
        &HandFanConfig::default(),
    );
    assert_eq!(
        l1.cards[0].glow,
        PlayabilityGlow::Unplayable {
            reason: UnplayableReason::NoPriority
        }
    );

    let instant_ctx = TurnContext {
        timing_window: TimingWindow::InstantPriority,
        land_drops_remaining: 1,
        available_life: 40,
        mana_sources: vec![ManaSource::basic_land("sw1", "Swamp", ManaColor::Black)],
    };
    let l2 = compute_hand_fan(
        &[sorcery.clone(), targeted],
        None,
        &instant_ctx,
        None,
        &HandFanConfig::default(),
    );
    assert_eq!(
        l2.cards[0].glow,
        PlayabilityGlow::Unplayable {
            reason: UnplayableReason::WrongTiming
        }
    );
    assert_eq!(
        l2.cards[1].glow,
        PlayabilityGlow::Unplayable {
            reason: UnplayableReason::NoLegalTargets
        }
    );

    let no_land_ctx = TurnContext {
        timing_window: TimingWindow::SorceryMainEmptyStack,
        land_drops_remaining: 0,
        available_life: 40,
        mana_sources: vec![
            ManaSource::basic_land("sw1", "Swamp", ManaColor::Black),
            ManaSource::basic_land("sw2", "Swamp", ManaColor::Black),
        ],
    };
    let l3 = compute_hand_fan(
        &[land],
        Some(&taxed_cmd),
        &no_land_ctx,
        None,
        &HandFanConfig::default(),
    );
    assert_eq!(
        l3.cards[0].glow,
        PlayabilityGlow::Unplayable {
            reason: UnplayableReason::LandDropAlreadyUsed
        }
    );
    assert_eq!(
        l3.command_zone_slot.unwrap().glow,
        PlayabilityGlow::Unplayable {
            reason: UnplayableReason::CommanderTaxTooHigh
        }
    );
    assert_eq!(
        UnplayableReason::CommanderTaxTooHigh.reason_code(),
        "ERR_COMMANDER_TAX_UNPAID"
    );
}

#[test]
fn drag_to_play_commits_land_spell_and_commander() {
    let ctx = default_ctx(vec![
        ManaSource::basic_land("l1", "Plains", ManaColor::White),
        ManaSource::basic_land("l2", "Island", ManaColor::Blue),
    ]);
    let mut ctrl = HandFanController::new();
    let land = HandCardInput::land("land-1", "Plains");
    ctrl.begin_drag(
        &land,
        ViewportPoint {
            x_bps: 4_000,
            y_bps: 8_500,
        },
        &ctx,
    )
    .unwrap();
    let state = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 4_200,
    });
    assert!(matches!(
        state,
        DragCastState::DraggingToPlay {
            over_play_zone: true,
            action_kind: DragActionKind::PlayLand,
            ..
        }
    ));
    let out = ctrl.release_drag(&land, &ctx);
    assert!(matches!(
        out,
        DragOutcome::Committed {
            action: DragActionKind::PlayLand,
            ..
        }
    ));

    let cmd = HandCardInput::commander(
        "cmd-1",
        "Dawn Sentinel",
        ManaCost {
            generic: 1,
            white: 1,
            ..ManaCost::zero()
        },
        0,
    );
    ctrl.begin_drag(
        &cmd,
        ViewportPoint {
            x_bps: 760,
            y_bps: 7_600,
        },
        &ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 4_800,
        y_bps: 3_900,
    });
    let cmd_out = ctrl.release_drag(&cmd, &ctx);
    assert!(matches!(
        cmd_out,
        DragOutcome::Committed {
            action: DragActionKind::CastCommander,
            auto_tap_preview: Some(_),
            ..
        }
    ));
}

#[test]
fn drag_return_to_hand_cancels_cleanly() {
    let ctx = default_ctx(vec![]);
    let mut ctrl = HandFanController::new();
    let land = HandCardInput::land("land-1", "Forest");
    ctrl.begin_drag(
        &land,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_500,
        },
        &ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_200,
        y_bps: 4_000,
    });
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 8_200,
    });
    let out = ctrl.release_drag(&land, &ctx);
    assert_eq!(
        out,
        DragOutcome::Cancelled {
            card_id: "land-1".to_owned(),
            reason: CancelReason::DroppedInHand,
        }
    );
    assert_eq!(ctrl.drag_state, DragCastState::Idle);
}

#[test]
fn drag_cancel_escape_works_from_drag_and_targeting() {
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "r1",
        "Mountain",
        ManaColor::Red,
    )]);
    let mut ctrl = HandFanController::new();
    let bolt = HandCardInput {
        targeting: TargetingRequirement::RequiresTarget {
            has_legal_targets: true,
        },
        ..HandCardInput::spell(
            "bolt",
            "Lightning Bolt",
            CardKind::Instant,
            ManaCost {
                red: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        )
    };

    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_500,
        },
        &ctx,
    )
    .unwrap();
    assert_eq!(
        ctrl.cancel_escape(),
        DragOutcome::Cancelled {
            card_id: "bolt".to_owned(),
            reason: CancelReason::EscapePressed,
        }
    );

    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_500,
        },
        &ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 4_500,
    });
    let entered = ctrl.release_drag(&bolt, &ctx);
    assert!(matches!(entered, DragOutcome::EnteredTargeting { .. }));
    assert_eq!(
        ctrl.cancel_escape(),
        DragOutcome::Cancelled {
            card_id: "bolt".to_owned(),
            reason: CancelReason::EscapePressed,
        }
    );
}

#[test]
fn dragging_unplayable_card_returns_error() {
    let ctx = default_ctx(vec![]);
    let mut ctrl = HandFanController::new();
    let spell = HandCardInput::spell(
        "big",
        "Colossus",
        CardKind::Creature,
        ManaCost {
            generic: 6,
            ..ManaCost::zero()
        },
        CastTiming::SorcerySpeed,
    );
    let err = ctrl
        .begin_drag(
            &spell,
            ViewportPoint {
                x_bps: 5_000,
                y_bps: 8_500,
            },
            &ctx,
        )
        .unwrap_err();
    assert_eq!(
        err,
        HandLayoutError::CardUnplayable {
            card_id: "big".to_owned(),
            reason_code: "ERR_INSUFFICIENT_MANA",
        }
    );
}

#[test]
fn targeted_spell_transitions_to_bezier_arrow_then_commits_on_snap() {
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "r1",
        "Mountain",
        ManaColor::Red,
    )]);
    let play_zone = PlayZoneBounds {
        snap_targets: vec![SnapTarget {
            target_id: "creature-9".to_owned(),
            label: "Bear".to_owned(),
            anchor_bps: ViewportPoint {
                x_bps: 6_200,
                y_bps: 2_800,
            },
            radius_bps: 450,
        }],
        ..PlayZoneBounds::default()
    };
    let mut ctrl = HandFanController::new().with_play_zone(play_zone);
    let bolt = HandCardInput {
        targeting: TargetingRequirement::RequiresTarget {
            has_legal_targets: true,
        },
        ..HandCardInput::spell(
            "bolt",
            "Lightning Bolt",
            CardKind::Instant,
            ManaCost {
                red: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        )
    };

    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 5_000,
    });
    let enter = ctrl.release_drag(&bolt, &ctx);
    assert!(matches!(enter, DragOutcome::EnteredTargeting { .. }));

    let aiming = ctrl.update_drag(ViewportPoint {
        x_bps: 6_150,
        y_bps: 2_850,
    });
    match aiming {
        DragCastState::AimingTargetArrow {
            hovered_target_id,
            bezier_control_bps,
            anchor_bps,
            cursor_bps,
            ..
        } => {
            assert_eq!(hovered_target_id.as_deref(), Some("creature-9"));
            assert_eq!(
                bezier_control_bps,
                compute_bezier_control(anchor_bps, cursor_bps)
            );
            assert!(bezier_control_bps.y_bps < (anchor_bps.y_bps + cursor_bps.y_bps) / 2);
        }
        other => panic!("expected AimingTargetArrow, got {other:?}"),
    }

    let commit = ctrl.release_drag(&bolt, &ctx);
    match commit {
        DragOutcome::Committed {
            action, target_id, ..
        } => {
            assert_eq!(action, DragActionKind::CastSpell);
            assert_eq!(target_id.as_deref(), Some("creature-9"));
        }
        other => panic!("expected Committed, got {other:?}"),
    }
}

#[test]
fn targeted_spell_snaps_directly_on_first_release() {
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "r1",
        "Mountain",
        ManaColor::Red,
    )]);
    let play_zone = PlayZoneBounds {
        snap_targets: vec![SnapTarget {
            target_id: "opp".to_owned(),
            label: "Opponent".to_owned(),
            anchor_bps: ViewportPoint {
                x_bps: 5_000,
                y_bps: 1_800,
            },
            radius_bps: 500,
        }],
        ..PlayZoneBounds::default()
    };
    let mut ctrl = HandFanController::new().with_play_zone(play_zone);
    let bolt = HandCardInput {
        targeting: TargetingRequirement::RequiresTarget {
            has_legal_targets: true,
        },
        ..HandCardInput::spell(
            "bolt",
            "Lightning Bolt",
            CardKind::Instant,
            ManaCost {
                red: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        )
    };
    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 1_900,
    });
    let out = ctrl.release_drag(&bolt, &ctx);
    assert!(matches!(
        out,
        DragOutcome::Committed {
            target_id: Some(ref t),
            ..
        } if t == "opp"
    ));
}

#[test]
fn targeting_arrow_release_without_target_cancels() {
    let ctx = default_ctx(vec![ManaSource::basic_land(
        "r1",
        "Mountain",
        ManaColor::Red,
    )]);
    let mut ctrl = HandFanController::new();
    let bolt = HandCardInput {
        targeting: TargetingRequirement::RequiresTarget {
            has_legal_targets: true,
        },
        ..HandCardInput::spell(
            "bolt",
            "Lightning Bolt",
            CardKind::Instant,
            ManaCost {
                red: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        )
    };
    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 4_800,
    });
    let _ = ctrl.release_drag(&bolt, &ctx);
    let cancel = ctrl.release_drag(&bolt, &ctx);
    assert_eq!(
        cancel,
        DragOutcome::Cancelled {
            card_id: "bolt".to_owned(),
            reason: CancelReason::NoTargetSelected,
        }
    );
}

#[test]
fn auto_tap_preserves_dual_utility_and_treasure_lands() {
    let sources = vec![
        ManaSource {
            source_id: "treasure-1".to_owned(),
            name: "Treasure Token".to_owned(),
            kind: ManaSourceKind::TreasureToken,
            produced_colors: ManaColor::ALL[..5].to_vec(),
            amount_per_tap: 1,
            status: ManaSourceStatus::Ready,
            utility: SourceUtilityFlag::SacrificesOnUse,
            life_cost_per_tap: 0,
            tap_priority_override: None,
        },
        ManaSource {
            source_id: "util-1".to_owned(),
            name: "Castle Locthwain".to_owned(),
            kind: ManaSourceKind::UtilityLand,
            produced_colors: vec![ManaColor::Black],
            amount_per_tap: 1,
            status: ManaSourceStatus::Ready,
            utility: SourceUtilityFlag::HasActivatedAbility,
            life_cost_per_tap: 0,
            tap_priority_override: None,
        },
        ManaSource {
            source_id: "dual-1".to_owned(),
            name: "Watery Grave".to_owned(),
            kind: ManaSourceKind::DualLand,
            produced_colors: vec![ManaColor::Blue, ManaColor::Black],
            amount_per_tap: 1,
            status: ManaSourceStatus::Ready,
            utility: SourceUtilityFlag::ManaOnly,
            life_cost_per_tap: 0,
            tap_priority_override: None,
        },
        ManaSource::basic_land("basic-island", "Island", ManaColor::Blue),
        ManaSource::basic_land("basic-swamp", "Swamp", ManaColor::Black),
    ];

    let cost = ManaCost {
        generic: 1,
        blue: 1,
        ..ManaCost::zero()
    };
    let preview = preview_auto_tap(&cost, 0, &sources, 20);
    assert!(preview.can_pay);
    let ids: Vec<&str> = preview
        .sources_to_tap
        .iter()
        .map(|s| s.source_id.as_str())
        .collect();
    assert_eq!(ids, vec!["basic-island", "basic-swamp"]);
    assert!(!ids.contains(&"dual-1"));
    assert!(!ids.contains(&"util-1"));
    assert!(!ids.contains(&"treasure-1"));
}

#[test]
fn auto_tap_skips_tapped_and_summoning_sick_sources() {
    let sources = vec![
        ManaSource {
            source_id: "dork-sick".to_owned(),
            name: "Llanowar Elves".to_owned(),
            kind: ManaSourceKind::CreatureDork,
            produced_colors: vec![ManaColor::Green],
            amount_per_tap: 1,
            status: ManaSourceStatus::SummoningSick,
            utility: SourceUtilityFlag::ManaOnly,
            life_cost_per_tap: 0,
            tap_priority_override: None,
        },
        ManaSource {
            source_id: "tapped-forest".to_owned(),
            name: "Forest".to_owned(),
            kind: ManaSourceKind::BasicLand,
            produced_colors: vec![ManaColor::Green],
            amount_per_tap: 1,
            status: ManaSourceStatus::Tapped,
            utility: SourceUtilityFlag::ManaOnly,
            life_cost_per_tap: 0,
            tap_priority_override: None,
        },
        ManaSource::basic_land("ready-forest", "Forest", ManaColor::Green),
    ];
    let cost = ManaCost {
        green: 1,
        ..ManaCost::zero()
    };
    let preview = preview_auto_tap(&cost, 0, &sources, 20);
    assert!(preview.can_pay);
    assert_eq!(preview.sources_to_tap.len(), 1);
    assert_eq!(preview.sources_to_tap[0].source_id, "ready-forest");
}

#[test]
fn auto_tap_tracks_floating_remainder_from_sol_ring() {
    let sources = vec![ManaSource {
        source_id: "sol-ring".to_owned(),
        name: "Sol Ring".to_owned(),
        kind: ManaSourceKind::ManaRock,
        produced_colors: vec![ManaColor::Colorless],
        amount_per_tap: 2,
        status: ManaSourceStatus::Ready,
        utility: SourceUtilityFlag::ManaOnly,
        life_cost_per_tap: 0,
        tap_priority_override: None,
    }];
    let cost = ManaCost {
        generic: 1,
        ..ManaCost::zero()
    };
    let preview = preview_auto_tap(&cost, 0, &sources, 20);
    assert!(preview.can_pay);
    assert_eq!(
        preview
            .floating_remainder
            .get(&ManaColor::Colorless)
            .copied(),
        Some(1)
    );
}

#[test]
fn auto_tap_applies_commander_tax() {
    let sources = vec![
        ManaSource::basic_land("w1", "Plains", ManaColor::White),
        ManaSource::basic_land("w2", "Plains", ManaColor::White),
        ManaSource::basic_land("w3", "Plains", ManaColor::White),
        ManaSource::basic_land("w4", "Plains", ManaColor::White),
    ];
    let cost = ManaCost {
        generic: 1,
        white: 1,
        ..ManaCost::zero()
    };
    let preview_ok = preview_auto_tap(&cost, 1, &sources, 40);
    assert!(preview_ok.can_pay);
    assert_eq!(preview_ok.commander_tax_applied, 2);
    assert_eq!(preview_ok.sources_to_tap.len(), 4);

    let preview_short = preview_auto_tap(&cost, 2, &sources, 40);
    assert!(!preview_short.can_pay);
    assert_eq!(preview_short.commander_tax_applied, 4);
    assert!(
        preview_short
            .shortage_reason
            .as_deref()
            .unwrap()
            .contains("2 generic")
    );
}

#[test]
fn auto_tap_phyrexian_uses_mana_then_life_fallback() {
    let sources = vec![ManaSource::basic_land("g1", "Forest", ManaColor::Green)];
    let cost = ManaCost {
        phyrexian: vec![ManaColor::Green, ManaColor::Green],
        ..ManaCost::zero()
    };
    let preview = preview_auto_tap(&cost, 0, &sources, 10);
    assert!(preview.can_pay);
    assert_eq!(preview.sources_to_tap.len(), 1);
    assert_eq!(preview.life_payment, 2);

    let blocked = preview_auto_tap(&cost, 0, &sources, 1);
    assert!(!blocked.can_pay);
    assert!(blocked.shortage_reason.unwrap().contains("{G/P}"));
}

#[test]
fn auto_tap_reports_unpayable_color_shortage() {
    let sources = vec![ManaSource::basic_land("i1", "Island", ManaColor::Blue)];
    let cost = ManaCost {
        red: 1,
        blue: 1,
        ..ManaCost::zero()
    };
    let preview = preview_auto_tap(&cost, 0, &sources, 20);
    assert!(!preview.can_pay);
    let reason = preview.shortage_reason.unwrap();
    assert!(reason.contains("1 {R}"), "unexpected shortage: {reason}");
}

#[test]
fn deterministic_digest_and_json_round_trip() {
    let hand = make_basic_hand(7);
    let ctx = default_ctx(vec![
        ManaSource::basic_land("p1", "Plains", ManaColor::White),
        ManaSource::basic_land("p2", "Plains", ManaColor::White),
    ]);
    let mut ctrl_a = HandFanController::new();
    let mut ctrl_b = HandFanController::new();
    ctrl_a.set_hover(Some("card-03".to_owned()));
    ctrl_b.set_hover(Some("card-03".to_owned()));

    let layout_a = ctrl_a.compute_layout(&hand, None, &ctx);
    let layout_b = ctrl_b.compute_layout(&hand, None, &ctx);
    assert_eq!(layout_a.digest, layout_b.digest);
    assert_eq!(ctrl_a.digest(), ctrl_b.digest());

    ctrl_b.set_hover(Some("card-02".to_owned()));
    let layout_c = ctrl_b.compute_layout(&hand, None, &ctx);
    assert_ne!(layout_a.digest, layout_c.digest);

    let raw = serde_json::to_string(&ctrl_a).unwrap();
    let decoded: HandFanController = serde_json::from_str(&raw).unwrap();
    assert_eq!(decoded, ctrl_a);

    let layout_raw = serde_json::to_string(&layout_a).unwrap();
    let layout_decoded: ef_tabletop_hand_layout::HandFanLayout =
        serde_json::from_str(&layout_raw).unwrap();
    assert_eq!(layout_decoded, layout_a);
}

#[test]
fn showcase_and_validation_helpers() {
    let showcase = showcase_tabletop_hand_layout();
    assert_eq!(showcase.card_count, 7);
    assert!(showcase.command_zone_present);
    assert_eq!(showcase.hovered_card_id.as_deref(), Some("c4"));
    assert_eq!(showcase.drag_commit_action.as_deref(), Some("CastSpell"));
    assert!(!showcase.hovered_auto_tap_sources.is_empty());

    let json = showcase_tabletop_hand_layout_json();
    assert!(json.contains("\"layout_digest\""));

    let bad_cfg = HandFanConfig {
        max_angle_cdeg: 9_000,
        ..HandFanConfig::default()
    };
    assert!(HandFanController::new().with_config(bad_cfg).is_err());
    assert!(ViewportPoint::try_new(-1, 500).is_err());
    assert!(ViewportPoint::try_new(500, 10_001).is_err());
    assert_eq!(
        CardRole::Commander { previous_casts: 3 }.commander_casts(),
        3
    );
}

#[test]
fn showcase_and_labels_are_ascii_safe_and_deterministic() {
    let first = showcase_tabletop_hand_layout();
    let second = showcase_tabletop_hand_layout();
    assert_eq!(first, second);
    assert_eq!(first.layout_digest, second.layout_digest);

    let first_json = showcase_tabletop_hand_layout_json();
    let second_json = showcase_tabletop_hand_layout_json();
    assert_eq!(first_json, second_json);
    assert!(
        first_json.is_ascii(),
        "showcase JSON contains non-ASCII chars"
    );

    for card in &first.layout.cards {
        assert!(
            card.card_id.is_ascii(),
            "non-ASCII card_id: {:?}",
            card.card_id
        );
        assert!(
            card.glow.label().is_ascii(),
            "non-ASCII glow label: {:?}",
            card.glow.label()
        );
    }
    for label in &first.glow_labels {
        assert!(label.is_ascii(), "non-ASCII glow_labels entry: {label:?}");
    }
    for src in &first.hovered_auto_tap_sources {
        assert!(src.is_ascii(), "non-ASCII auto-tap source id: {src:?}");
    }
    if let Some(action) = &first.drag_commit_action {
        assert!(
            action.is_ascii(),
            "non-ASCII drag_commit_action: {action:?}"
        );
    }

    for reason in [
        UnplayableReason::NoPriority,
        UnplayableReason::WrongTiming,
        UnplayableReason::LandDropAlreadyUsed,
        UnplayableReason::NotEnoughMana,
        UnplayableReason::CommanderTaxTooHigh,
        UnplayableReason::NoLegalTargets,
    ] {
        assert!(
            reason.reason_code().is_ascii(),
            "non-ASCII reason_code: {:?}",
            reason.reason_code()
        );
        assert!(
            reason.explanation().is_ascii(),
            "non-ASCII explanation: {:?}",
            reason.explanation()
        );
    }

    let restored: ef_tabletop_hand_layout::TabletopHandLayoutShowcase =
        serde_json::from_str(&first_json).expect("round-trip showcase json");
    assert_eq!(restored, first);
    assert_eq!(restored.layout_digest, first.layout_digest);
}
