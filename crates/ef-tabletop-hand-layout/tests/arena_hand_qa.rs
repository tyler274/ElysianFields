//! Comprehensive QA gauntlet for `ef-tabletop-hand-layout`:
//! - 1..=15 card arc hand-fan geometry (finite math, monotonic X, symmetry, angle bounds, hover lift & separation)
//! - Drag-to-cast targeting zones, snap targets, Bezier arrows, and cancel snapback
//! - Auto-tap mana-pool solver edge cases (multi-color, colorless, exact, shortage, dual preservation, commander tax, Phyrexian)

use ef_tabletop_hand_layout::{
    BASE_SCALE_BPS, COMMAND_ZONE_SCALE_BPS, CancelReason, CardKind, CastTiming, DragActionKind,
    DragCastState, DragOutcome, HOVER_SCALE_BPS, HandCardInput, HandFanConfig, HandFanController,
    HandFanLayout, HandLayoutError, ManaColor, ManaCost, ManaSource, ManaSourceKind,
    ManaSourceStatus, PlayZoneBounds, PlayabilityGlow, SnapTarget, SourceUtilityFlag,
    TargetingRequirement, TimingWindow, TurnContext, UnplayableReason, VIEWPORT_MAX_BPS,
    VIEWPORT_MIN_BPS, ViewportPoint, compute_bezier_control, compute_hand_fan, preview_auto_tap,
};

fn make_hand(count: usize) -> Vec<HandCardInput> {
    (0..count)
        .map(|i| {
            HandCardInput::spell(
                format!("qa-card-{i:02}"),
                format!("QA Card {i}"),
                match i % 4 {
                    0 => CardKind::Creature,
                    1 => CardKind::Instant,
                    2 => CardKind::Sorcery,
                    _ => CardKind::Artifact,
                },
                ManaCost {
                    generic: (i % 3) as u16,
                    white: u16::from(i % 2 == 0),
                    blue: u16::from(i % 2 == 1),
                    ..ManaCost::zero()
                },
                if i % 4 == 1 {
                    CastTiming::InstantSpeed
                } else {
                    CastTiming::SorcerySpeed
                },
            )
        })
        .collect()
}

fn make_ctx(sources: Vec<ManaSource>) -> TurnContext {
    TurnContext {
        timing_window: TimingWindow::SorceryMainEmptyStack,
        land_drops_remaining: 1,
        available_life: 20,
        mana_sources: sources,
    }
}

fn basic_sources(colors: &[ManaColor]) -> Vec<ManaSource> {
    colors
        .iter()
        .enumerate()
        .map(|(idx, &color)| {
            ManaSource::basic_land(
                format!("b-{idx:02}-{}", color.symbol()),
                format!("Basic {}", color.symbol()),
                color,
            )
        })
        .collect()
}

fn dual_land(id: &str, name: &str, c1: ManaColor, c2: ManaColor) -> ManaSource {
    ManaSource {
        source_id: id.to_owned(),
        name: name.to_owned(),
        kind: ManaSourceKind::DualLand,
        produced_colors: vec![c1, c2],
        amount_per_tap: 1,
        status: ManaSourceStatus::Ready,
        utility: SourceUtilityFlag::ManaOnly,
        life_cost_per_tap: 0,
        tap_priority_override: None,
    }
}

fn tri_land(id: &str, name: &str, colors: Vec<ManaColor>) -> ManaSource {
    ManaSource {
        source_id: id.to_owned(),
        name: name.to_owned(),
        kind: ManaSourceKind::TriOrRainbowLand,
        produced_colors: colors,
        amount_per_tap: 1,
        status: ManaSourceStatus::Ready,
        utility: SourceUtilityFlag::ManaOnly,
        life_cost_per_tap: 0,
        tap_priority_override: None,
    }
}

fn pain_land(id: &str, name: &str, colors: Vec<ManaColor>, life_cost: u16) -> ManaSource {
    ManaSource {
        source_id: id.to_owned(),
        name: name.to_owned(),
        kind: ManaSourceKind::DualLand,
        produced_colors: colors,
        amount_per_tap: 1,
        status: ManaSourceStatus::Ready,
        utility: SourceUtilityFlag::ManaOnly,
        life_cost_per_tap: life_cost,
        tap_priority_override: None,
    }
}

fn mana_rock(id: &str, name: &str, colors: Vec<ManaColor>, amount: u8) -> ManaSource {
    ManaSource {
        source_id: id.to_owned(),
        name: name.to_owned(),
        kind: ManaSourceKind::ManaRock,
        produced_colors: colors,
        amount_per_tap: amount,
        status: ManaSourceStatus::Ready,
        utility: SourceUtilityFlag::ManaOnly,
        life_cost_per_tap: 0,
        tap_priority_override: None,
    }
}

fn treasure_token(id: &str) -> ManaSource {
    ManaSource {
        source_id: id.to_owned(),
        name: "Treasure".to_owned(),
        kind: ManaSourceKind::TreasureToken,
        produced_colors: ManaColor::ALL[..5].to_vec(),
        amount_per_tap: 1,
        status: ManaSourceStatus::Ready,
        utility: SourceUtilityFlag::SacrificesOnUse,
        life_cost_per_tap: 0,
        tap_priority_override: None,
    }
}

fn targeted_bolt() -> HandCardInput {
    HandCardInput {
        targeting: TargetingRequirement::RequiresTarget {
            has_legal_targets: true,
        },
        ..HandCardInput::spell(
            "qa-bolt",
            "Solar Bolt",
            CardKind::Instant,
            ManaCost {
                red: 1,
                ..ManaCost::zero()
            },
            CastTiming::InstantSpeed,
        )
    }
}

// =========================================================================
// 1. Arc hand-fan geometry stress tests (1..=15 cards)
// =========================================================================

#[test]
fn arc_fan_1_to_15_finite_in_bounds_monotonic_and_symmetric() {
    let cfg = HandFanConfig::default();
    let ctx = make_ctx(basic_sources(&[
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Red,
    ]));

    for count in 1..=15 {
        let hand = make_hand(count);
        let layout = compute_hand_fan(&hand, None, &ctx, None, &cfg);
        assert_eq!(layout.cards.len(), count);
        assert!(layout.nominal_card_width_bps > 0);
        assert!(layout.nominal_card_height_bps > layout.nominal_card_width_bps);

        // No NaN/infinity when converted to renderer coordinates and all strictly inside viewport.
        for card in &layout.cards {
            let xf = card.x_bps as f64;
            let yf = card.y_bps as f64;
            let angle_deg = card.angle_cdeg as f64 / 100.0;
            let scale = f64::from(card.scale_bps) / 10_000.0;
            assert!(xf.is_finite() && yf.is_finite() && angle_deg.is_finite() && scale.is_finite());
            assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&card.x_bps));
            assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&card.y_bps));
            assert!(
                card.angle_cdeg.abs() <= cfg.max_angle_cdeg,
                "angle {} exceeds max {} for count={count}",
                card.angle_cdeg,
                cfg.max_angle_cdeg
            );
            assert_eq!(card.scale_bps, BASE_SCALE_BPS);
            assert!(!card.hovered);
        }

        // Strictly monotonic X ordering and non-decreasing fan angle left-to-right.
        for win in layout.cards.windows(2) {
            assert!(
                win[0].x_bps < win[1].x_bps,
                "non-monotonic X for count={count}: {} >= {}",
                win[0].x_bps,
                win[1].x_bps
            );
            assert!(
                win[0].angle_cdeg <= win[1].angle_cdeg,
                "non-monotonic angle for count={count}: {} > {}",
                win[0].angle_cdeg,
                win[1].angle_cdeg
            );
            assert!(win[0].z_index < win[1].z_index);
        }

        // Strict left/right mirror symmetry around center_x_bps.
        for i in 0..count / 2 {
            let left = &layout.cards[i];
            let right = &layout.cards[count - 1 - i];
            assert_eq!(
                left.x_bps + right.x_bps,
                2 * cfg.center_x_bps,
                "X symmetry violated for count={count}, idx={i}"
            );
            assert_eq!(
                left.y_bps, right.y_bps,
                "Y symmetry violated for count={count}, idx={i}"
            );
            assert_eq!(
                left.angle_cdeg, -right.angle_cdeg,
                "angle symmetry violated for count={count}, idx={i}"
            );
        }

        if count % 2 == 1 {
            let mid = &layout.cards[count / 2];
            assert_eq!(mid.x_bps, cfg.center_x_bps);
            assert_eq!(mid.y_bps, cfg.base_y_bps);
            assert_eq!(mid.angle_cdeg, 0);
        } else {
            assert_eq!(
                layout.cards[0].angle_cdeg,
                -layout.cards[count - 1].angle_cdeg
            );
        }

        // Deterministic digest & JSON round-trip.
        let layout_b = compute_hand_fan(&hand, None, &ctx, None, &cfg);
        assert_eq!(layout.digest, layout_b.digest);
        let json = serde_json::to_string(&layout).expect("serialize layout");
        let back: HandFanLayout = serde_json::from_str(&json).expect("deserialize layout");
        assert_eq!(back, layout);
    }
}

#[test]
fn arc_fan_1_to_15_every_hover_slot_lifts_separates_and_stays_monotonic() {
    let cfg = HandFanConfig::default();
    let ctx = make_ctx(basic_sources(&[ManaColor::White, ManaColor::Blue]));

    for count in 1..=15 {
        let hand = make_hand(count);
        for hover_idx in 0..count {
            let hover_id = hand[hover_idx].card_id.as_str();
            let layout = compute_hand_fan(&hand, None, &ctx, Some(hover_id), &cfg);
            assert_eq!(layout.cards.len(), count);
            assert_eq!(layout.hovered_card_id.as_deref(), Some(hover_id));

            let hovered = &layout.cards[hover_idx];
            assert!(hovered.hovered);
            assert_eq!(hovered.y_bps, cfg.hover_y_bps);
            assert!(hovered.y_bps < cfg.base_y_bps);
            assert_eq!(hovered.angle_cdeg, 0);
            assert_eq!(hovered.scale_bps, HOVER_SCALE_BPS);

            let hover_half_w =
                (layout.nominal_card_width_bps * i32::from(HOVER_SCALE_BPS) / 10_000) / 2;
            let neighbor_half_w = layout.nominal_card_width_bps / 2;
            let min_required = hover_half_w + neighbor_half_w + cfg.hover_clearance_bps;

            // Every other card stays below z_index, clear of hovered card, and within viewport.
            for (idx, other) in layout.cards.iter().enumerate() {
                assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&other.x_bps));
                assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&other.y_bps));
                if idx == hover_idx {
                    continue;
                }
                assert!(!other.hovered);
                assert!(hovered.z_index > other.z_index);
                let sep = (other.x_bps - hovered.x_bps).abs();
                assert!(
                    sep >= min_required,
                    "hover clearance failed for count={count}, hover={hover_idx}, other={idx}: sep={sep} < min={min_required}"
                );
            }

            // Monotonic X ordering preserved even under neighbor push.
            for win in layout.cards.windows(2) {
                assert!(
                    win[0].x_bps < win[1].x_bps,
                    "hover broke monotonic X for count={count}, hover={hover_idx}: {} >= {}",
                    win[0].x_bps,
                    win[1].x_bps
                );
            }
        }
    }
}

#[test]
fn arc_fan_hover_push_is_mirror_symmetric_for_opposite_slots() {
    let cfg = HandFanConfig::default();
    let ctx = make_ctx(basic_sources(&[ManaColor::White]));

    for count in 2..=15 {
        let hand = make_hand(count);
        for left_idx in 0..count / 2 {
            let right_idx = count - 1 - left_idx;
            let left_layout =
                compute_hand_fan(&hand, None, &ctx, Some(&hand[left_idx].card_id), &cfg);
            let right_layout =
                compute_hand_fan(&hand, None, &ctx, Some(&hand[right_idx].card_id), &cfg);

            for i in 0..count {
                let a = &left_layout.cards[i];
                let b = &right_layout.cards[count - 1 - i];
                assert_eq!(
                    a.x_bps + b.x_bps,
                    2 * cfg.center_x_bps,
                    "hover X mirror broken for count={count}, left={left_idx}, right={right_idx}, slot={i}"
                );
                assert_eq!(a.y_bps, b.y_bps);
                assert_eq!(a.angle_cdeg, -b.angle_cdeg);
            }
        }
    }
}

#[test]
fn arc_fan_1_to_15_with_command_zone_never_collides_or_clips() {
    let cfg = HandFanConfig::default();
    let ctx = make_ctx(basic_sources(&[
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Red,
    ]));
    let cmd = HandCardInput::commander(
        "qa-cmd",
        "Himeko, Trailblaze Navigator",
        ManaCost {
            generic: 1,
            red: 1,
            white: 1,
            ..ManaCost::zero()
        },
        0,
    );

    for count in 1..=15 {
        let hand = make_hand(count);
        let resting = compute_hand_fan(&hand, Some(&cmd), &ctx, None, &cfg);
        let cmd_slot = resting.command_zone_slot.expect("command zone slot");
        assert_eq!(cmd_slot.scale_bps, COMMAND_ZONE_SCALE_BPS);
        assert_eq!(cmd_slot.glow, PlayabilityGlow::CastCommander);
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&cmd_slot.x_bps));
        assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&cmd_slot.y_bps));
        assert!(
            cmd_slot.x_bps < resting.cards[0].x_bps,
            "command zone should sit left of hand fan for count={count}"
        );

        let hovered = compute_hand_fan(&hand, Some(&cmd), &ctx, Some("qa-cmd"), &cfg);
        let cmd_hover = hovered.command_zone_slot.expect("hovered command slot");
        assert!(cmd_hover.hovered);
        assert!(cmd_hover.y_bps < cmd_slot.y_bps);
        assert_eq!(cmd_hover.scale_bps, HOVER_SCALE_BPS);
        assert!(hovered.cards.iter().all(|c| cmd_hover.z_index > c.z_index));
    }
}

// =========================================================================
// 2. Drag-to-cast targeting zones & cancel snapback
// =========================================================================

#[test]
fn drag_zone_boundaries_dead_zone_and_clamping() {
    let ctx = make_ctx(basic_sources(&[ManaColor::Green]));
    let mut ctrl = HandFanController::new();
    let land = HandCardInput::land("qa-land", "Forest");

    // Out-of-bounds origin is rejected cleanly.
    assert!(
        ctrl.begin_drag(
            &land,
            ViewportPoint {
                x_bps: -1,
                y_bps: 8_500,
            },
            &ctx,
        )
        .is_err()
    );
    assert!(
        ctrl.begin_drag(
            &land,
            ViewportPoint {
                x_bps: 5_000,
                y_bps: 10_001,
            },
            &ctx,
        )
        .is_err()
    );
    assert_eq!(ctrl.drag_state, DragCastState::Idle);

    // Exact play zone boundary commits.
    let y_max = ctrl.play_zone.play_zone_y_max_bps;
    let y_hand = ctrl.play_zone.hand_zone_y_min_bps;
    ctrl.begin_drag(
        &land,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &ctx,
    )
    .unwrap();
    let st_edge = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: y_max,
    });
    assert!(matches!(
        st_edge,
        DragCastState::DraggingToPlay {
            over_play_zone: true,
            ..
        }
    ));
    assert!(matches!(
        ctrl.release_drag(&land, &ctx),
        DragOutcome::Committed {
            action: DragActionKind::PlayLand,
            ..
        }
    ));

    // Dead zone between play_zone_y_max_bps and hand_zone_y_min_bps snaps back cleanly.
    let dead_y = (y_max + y_hand) / 2;
    ctrl.begin_drag(
        &land,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &ctx,
    )
    .unwrap();
    let st_dead = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: dead_y,
    });
    assert!(matches!(
        st_dead,
        DragCastState::DraggingToPlay {
            over_play_zone: false,
            ..
        }
    ));
    assert_eq!(
        ctrl.release_drag(&land, &ctx),
        DragOutcome::Cancelled {
            card_id: "qa-land".to_owned(),
            reason: CancelReason::DroppedInHand,
        }
    );
    assert_eq!(ctrl.drag_state, DragCastState::Idle);

    // Out-of-bounds cursor during update_drag clamps into [0, 10000].
    ctrl.begin_drag(
        &land,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &ctx,
    )
    .unwrap();
    let clamped = ctrl.update_drag(ViewportPoint {
        x_bps: -5_000,
        y_bps: -2_000,
    });
    match clamped {
        DragCastState::DraggingToPlay {
            cursor_bps,
            over_play_zone,
            ..
        } => {
            assert_eq!(cursor_bps.x_bps, 0);
            assert_eq!(cursor_bps.y_bps, 0);
            assert!(over_play_zone);
        }
        other => panic!("expected DraggingToPlay, got {other:?}"),
    }
    assert_eq!(
        ctrl.cancel_escape(),
        DragOutcome::Cancelled {
            card_id: "qa-land".to_owned(),
            reason: CancelReason::EscapePressed,
        }
    );
    assert_eq!(ctrl.cancel_escape(), DragOutcome::Idle);
}

#[test]
fn snap_target_radius_nearest_and_deterministic_tie_breaking() {
    let zone = PlayZoneBounds {
        snap_targets: vec![
            SnapTarget {
                target_id: "target-b".to_owned(),
                label: "Unit B".to_owned(),
                anchor_bps: ViewportPoint {
                    x_bps: 4_000,
                    y_bps: 3_000,
                },
                radius_bps: 500,
            },
            SnapTarget {
                target_id: "target-a".to_owned(),
                label: "Unit A".to_owned(),
                anchor_bps: ViewportPoint {
                    x_bps: 5_000,
                    y_bps: 3_000,
                },
                radius_bps: 500,
            },
        ],
        ..PlayZoneBounds::default()
    };

    // Equidistant tie at exact radius (dx = 500, dy = 0): selects lexicographically smaller id.
    let tie = zone
        .find_snap_target(ViewportPoint {
            x_bps: 4_500,
            y_bps: 3_000,
        })
        .expect("exact radius tie hit");
    assert_eq!(tie.target_id, "target-a");

    // Nearest wins even with larger target_id.
    let near_b = zone
        .find_snap_target(ViewportPoint {
            x_bps: 4_200,
            y_bps: 3_000,
        })
        .expect("near target-b");
    assert_eq!(near_b.target_id, "target-b");

    // 1 bps outside radius misses cleanly.
    assert!(
        zone.find_snap_target(ViewportPoint {
            x_bps: 5_501,
            y_bps: 3_000,
        })
        .is_none()
    );
}

#[test]
fn drag_cancel_mid_gesture_when_card_becomes_unplayable_and_targeting_bezier() {
    let full_ctx = make_ctx(basic_sources(&[ManaColor::Red]));
    let empty_ctx = make_ctx(vec![]);
    let bolt = targeted_bolt();
    let mut ctrl = HandFanController::new().with_play_zone(PlayZoneBounds {
        snap_targets: vec![SnapTarget {
            target_id: "foe-01".to_owned(),
            label: "Opponent".to_owned(),
            anchor_bps: ViewportPoint {
                x_bps: 5_000,
                y_bps: 1_500,
            },
            radius_bps: 400,
        }],
        ..PlayZoneBounds::default()
    });

    // Mana disappears before release during DraggingToPlay.
    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &full_ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 4_200,
    });
    assert_eq!(
        ctrl.release_drag(&bolt, &empty_ctx),
        DragOutcome::Cancelled {
            card_id: "qa-bolt".to_owned(),
            reason: CancelReason::CardNoLongerPlayable,
        }
    );
    assert_eq!(ctrl.drag_state, DragCastState::Idle);

    // Priority lost mid-AimingTargetArrow cancels cleanly.
    ctrl.begin_drag(
        &bolt,
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 8_600,
        },
        &full_ctx,
    )
    .unwrap();
    let _ = ctrl.update_drag(ViewportPoint {
        x_bps: 5_000,
        y_bps: 4_800,
    });
    assert!(matches!(
        ctrl.release_drag(&bolt, &full_ctx),
        DragOutcome::EnteredTargeting { .. }
    ));
    let bezier = compute_bezier_control(
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 4_800,
        },
        ViewportPoint {
            x_bps: 5_000,
            y_bps: 1_500,
        },
    );
    assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&bezier.x_bps));
    assert!((VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&bezier.y_bps));
    assert!(bezier.y_bps < (4_800 + 1_500) / 2);

    let locked_ctx = TurnContext {
        timing_window: TimingWindow::Locked,
        ..full_ctx.clone()
    };
    assert_eq!(
        ctrl.release_drag(&bolt, &locked_ctx),
        DragOutcome::Cancelled {
            card_id: "qa-bolt".to_owned(),
            reason: CancelReason::CardNoLongerPlayable,
        }
    );
    assert_eq!(ctrl.drag_state, DragCastState::Idle);

    // All unplayable reason codes surface from begin_drag.
    let cases = [
        (
            HandCardInput::land("l", "Plains"),
            TurnContext {
                timing_window: TimingWindow::Locked,
                ..full_ctx.clone()
            },
            UnplayableReason::NoPriority.reason_code(),
        ),
        (
            HandCardInput::spell(
                "s",
                "Divination",
                CardKind::Sorcery,
                ManaCost::zero(),
                CastTiming::SorcerySpeed,
            ),
            TurnContext {
                timing_window: TimingWindow::InstantPriority,
                ..full_ctx.clone()
            },
            UnplayableReason::WrongTiming.reason_code(),
        ),
        (
            HandCardInput::land("l2", "Island"),
            TurnContext {
                land_drops_remaining: 0,
                ..full_ctx.clone()
            },
            UnplayableReason::LandDropAlreadyUsed.reason_code(),
        ),
        (
            HandCardInput::spell(
                "m",
                "Titan",
                CardKind::Creature,
                ManaCost {
                    generic: 7,
                    ..ManaCost::zero()
                },
                CastTiming::SorcerySpeed,
            ),
            full_ctx.clone(),
            UnplayableReason::NotEnoughMana.reason_code(),
        ),
        (
            HandCardInput::commander(
                "c",
                "General",
                ManaCost {
                    red: 1,
                    ..ManaCost::zero()
                },
                1,
            ),
            full_ctx.clone(),
            UnplayableReason::CommanderTaxTooHigh.reason_code(),
        ),
        (
            HandCardInput {
                targeting: TargetingRequirement::RequiresTarget {
                    has_legal_targets: false,
                },
                ..bolt
            },
            full_ctx,
            UnplayableReason::NoLegalTargets.reason_code(),
        ),
    ];
    for (card, ctx, expected_code) in cases {
        let err = ctrl
            .begin_drag(
                &card,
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
                card_id: card.card_id,
                reason_code: expected_code,
            }
        );
    }
}

// =========================================================================
// 3. Auto-tap mana-pool solver edge cases
// =========================================================================

#[test]
fn auto_tap_handles_zero_cost_exact_mana_and_five_color_wubrg() {
    let wubrg_sources = basic_sources(&[
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]);

    let zero = preview_auto_tap(&ManaCost::zero(), 0, &wubrg_sources, 20);
    assert!(zero.can_pay);
    assert!(zero.sources_to_tap.is_empty());
    assert!(zero.floating_remainder.is_empty());
    assert_eq!(zero.life_payment, 0);
    assert_eq!(zero.total_mana_required, 0);

    let wubrg_cost = ManaCost {
        white: 1,
        blue: 1,
        black: 1,
        red: 1,
        green: 1,
        ..ManaCost::zero()
    };
    let exact = preview_auto_tap(&wubrg_cost, 0, &wubrg_sources, 20);
    assert!(exact.can_pay);
    assert_eq!(exact.sources_to_tap.len(), 5);
    assert!(exact.floating_remainder.is_empty());
    assert!(exact.shortage_reason.is_none());

    // Reverse source ordering must produce the exact same assignment deterministically.
    let mut rev_sources = wubrg_sources;
    rev_sources.reverse();
    let exact_rev = preview_auto_tap(&wubrg_cost, 0, &rev_sources, 20);
    assert_eq!(exact, exact_rev);
}

#[test]
fn auto_tap_distinguishes_colorless_pips_from_generic_mana() {
    let only_colored = basic_sources(&[ManaColor::White, ManaColor::Blue, ManaColor::Red]);
    let eldrazi_cost = ManaCost {
        generic: 1,
        colorless: 1,
        ..ManaCost::zero()
    };

    // Colored basics cannot pay {C}!
    let fail = preview_auto_tap(&eldrazi_cost, 0, &only_colored, 20);
    assert!(!fail.can_pay);
    assert!(
        fail.shortage_reason
            .as_deref()
            .unwrap_or("")
            .contains("1 {C}")
    );

    // Sol Ring produces {C}{C}, satisfying both {C} and {1} cleanly with zero floating.
    let mut with_ring = only_colored;
    with_ring.push(mana_rock(
        "sol-ring",
        "Sol Ring",
        vec![ManaColor::Colorless],
        2,
    ));
    let ok = preview_auto_tap(&eldrazi_cost, 0, &with_ring, 20);
    assert!(ok.can_pay);
    assert_eq!(ok.sources_to_tap.len(), 1);
    assert_eq!(ok.sources_to_tap[0].source_id, "sol-ring");
    assert!(ok.floating_remainder.is_empty());
}

#[test]
fn auto_tap_leaves_dual_tri_and_treasure_open_when_basics_suffice() {
    let sources = vec![
        treasure_token("tr-1"),
        tri_land(
            "tri-1",
            "Raffine's Tower",
            vec![ManaColor::White, ManaColor::Blue, ManaColor::Black],
        ),
        dual_land(
            "dual-wu",
            "Hallowed Fountain",
            ManaColor::White,
            ManaColor::Blue,
        ),
        dual_land("dual-ub", "Watery Grave", ManaColor::Blue, ManaColor::Black),
        ManaSource::basic_land("b-w", "Plains", ManaColor::White),
        ManaSource::basic_land("b-u", "Island", ManaColor::Blue),
        ManaSource::basic_land("b-r", "Mountain", ManaColor::Red),
    ];

    let cost = ManaCost {
        generic: 1,
        white: 1,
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
    assert_eq!(ids.len(), 3);
    assert!(ids.contains(&"b-w"));
    assert!(ids.contains(&"b-u"));
    assert!(ids.contains(&"b-r"));
    assert!(!ids.contains(&"dual-wu"));
    assert!(!ids.contains(&"dual-ub"));
    assert!(!ids.contains(&"tri-1"));
    assert!(!ids.contains(&"tr-1"));
}

#[test]
fn auto_tap_solves_constrained_dual_land_pairing_without_wasting_flexibility() {
    let sources = vec![
        dual_land(
            "dual-wb",
            "Godless Shrine",
            ManaColor::White,
            ManaColor::Black,
        ),
        dual_land(
            "dual-wu",
            "Hallowed Fountain",
            ManaColor::White,
            ManaColor::Blue,
        ),
        ManaSource::basic_land("b-u", "Island", ManaColor::Blue),
    ];
    let cost = ManaCost {
        white: 1,
        blue: 1,
        black: 1,
        ..ManaCost::zero()
    };
    let preview = preview_auto_tap(&cost, 0, &sources, 20);
    assert!(preview.can_pay);
    assert_eq!(preview.sources_to_tap.len(), 3);
    let wb = preview
        .sources_to_tap
        .iter()
        .find(|s| s.source_id == "dual-wb")
        .unwrap();
    let wu = preview
        .sources_to_tap
        .iter()
        .find(|s| s.source_id == "dual-wu")
        .unwrap();
    assert_eq!(wb.chosen_color, ManaColor::Black);
    assert_eq!(wu.chosen_color, ManaColor::White);
}

#[test]
fn auto_tap_respects_life_budget_for_pain_lands_and_phyrexian_pips() {
    let sources = vec![
        pain_land(
            "pain-rb",
            "Sulfurous Springs",
            vec![ManaColor::Red, ManaColor::Black],
            1,
        ),
        ManaSource::basic_land("b-w", "Plains", ManaColor::White),
    ];
    let cost = ManaCost {
        phyrexian: vec![ManaColor::Black],
        ..ManaCost::zero()
    };

    // With 1 life, paying pain land (1 life) is strictly better than paying 2 life.
    let via_pain = preview_auto_tap(&cost, 0, &sources, 1);
    assert!(via_pain.can_pay);
    assert_eq!(via_pain.life_payment, 1);
    assert_eq!(via_pain.sources_to_tap.len(), 1);
    assert_eq!(via_pain.sources_to_tap[0].source_id, "pain-rb");

    // With 0 life, neither pain land nor Phyrexian life fallback is legal.
    let blocked = preview_auto_tap(&cost, 0, &sources, 0);
    assert!(!blocked.can_pay);
    assert!(
        blocked
            .shortage_reason
            .as_deref()
            .unwrap_or("")
            .contains("{B/P}")
    );
}

#[test]
fn auto_tap_honors_priority_override_and_commander_tax_thresholds() {
    let mut preferred_dual = dual_land(
        "dual-prio",
        "Priority Dual",
        ManaColor::White,
        ManaColor::Blue,
    );
    preferred_dual.tap_priority_override = Some(1);
    let sources = vec![
        ManaSource::basic_land("b-w1", "Plains 1", ManaColor::White),
        ManaSource::basic_land("b-w2", "Plains 2", ManaColor::White),
        preferred_dual,
    ];
    let cost = ManaCost {
        white: 1,
        ..ManaCost::zero()
    };

    let prio_preview = preview_auto_tap(&cost, 0, &sources, 20);
    assert!(prio_preview.can_pay);
    assert_eq!(prio_preview.sources_to_tap[0].source_id, "dual-prio");

    // Commander tax = 2 * 1 = {2} extra generic -> total 3 mana (exact match!).
    let tax_1 = preview_auto_tap(&cost, 1, &sources, 20);
    assert!(tax_1.can_pay);
    assert_eq!(tax_1.commander_tax_applied, 2);
    assert_eq!(tax_1.total_mana_required, 3);
    assert_eq!(tax_1.sources_to_tap.len(), 3);

    // Commander tax = 2 * 2 = {4} extra generic -> short 2 generic.
    let tax_2 = preview_auto_tap(&cost, 2, &sources, 20);
    assert!(!tax_2.can_pay);
    assert_eq!(tax_2.commander_tax_applied, 4);
    assert_eq!(tax_2.total_mana_required, 5);
    assert!(
        tax_2
            .shortage_reason
            .as_deref()
            .unwrap_or("")
            .contains("2 generic")
    );
}
