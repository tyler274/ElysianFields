use ef_mulligan_keep_coach::{
    CardRole, CoachError, ColorMask, FormatKind, HandCard, HandContext, ManaColor, ManaPips,
    MulliganKeepCoach, MulliganVerdict, SeatRole, fnv1a_64, showcase_mulligan_keep_coach,
    showcase_mulligan_keep_coach_json,
};

fn white() -> ColorMask {
    ColorMask::from_colors(&[ManaColor::White])
}
fn blue() -> ColorMask {
    ColorMask::from_colors(&[ManaColor::Blue])
}
fn black() -> ColorMask {
    ColorMask::from_colors(&[ManaColor::Black])
}
fn red() -> ColorMask {
    ColorMask::from_colors(&[ManaColor::Red])
}
fn green() -> ColorMask {
    ColorMask::from_colors(&[ManaColor::Green])
}

fn pips_w(n: u8) -> ManaPips {
    ManaPips {
        white: n,
        ..ManaPips::default()
    }
}
fn pips_u(n: u8) -> ManaPips {
    ManaPips {
        blue: n,
        ..ManaPips::default()
    }
}
fn pips_b(n: u8) -> ManaPips {
    ManaPips {
        black: n,
        ..ManaPips::default()
    }
}
fn pips_r(n: u8) -> ManaPips {
    ManaPips {
        red: n,
        ..ManaPips::default()
    }
}
fn pips_g(n: u8) -> ManaPips {
    ManaPips {
        green: n,
        ..ManaPips::default()
    }
}

fn make_n_land_hand(land_count: usize) -> Vec<HandCard> {
    let mut cards = Vec::with_capacity(7);
    for i in 0..land_count {
        let id = (i + 1) as u32;
        cards.push(HandCard::land(id, format!("Solar Plains #{id}"), white()));
    }
    let roles = [
        (1, CardRole::Creature, "Dawn Scout"),
        (2, CardRole::Removal, "Light Snare"),
        (3, CardRole::Creature, "Sun Vanguard"),
        (2, CardRole::Ramp, "Aether Charm"),
        (3, CardRole::Draw, "Archive Glimpse"),
        (4, CardRole::Threat, "Sky Warden"),
        (5, CardRole::Threat, "Radiant Colossus"),
    ];
    for (idx, (mv, role, name)) in roles
        .into_iter()
        .take(7usize.saturating_sub(land_count))
        .enumerate()
    {
        let id = (land_count + idx + 1) as u32;
        cards.push(HandCard::spell(id, name, mv, role, pips_w(1)));
    }
    cards
}

#[test]
fn zero_land_hand_is_always_mulligan() {
    let coach = MulliganKeepCoach::new();
    let eval = coach
        .evaluate_hand(&make_n_land_hand(0), &HandContext::default())
        .expect("eval");
    assert_eq!(eval.land_count, 0);
    assert_eq!(eval.verdict, MulliganVerdict::Mulligan);
    assert!(eval.score_bps <= 2_400);
    assert!(eval.coaching_tip.contains("Zero lands"));
}

#[test]
fn one_land_hand_is_penalized_vs_three_land() {
    let coach = MulliganKeepCoach::new();
    let one = coach
        .evaluate_hand(&make_n_land_hand(1), &HandContext::default())
        .expect("one");
    let three = coach
        .evaluate_hand(&make_n_land_hand(3), &HandContext::default())
        .expect("three");
    assert!(one.score_bps < three.score_bps);
    assert!(three.score_bps >= 8_000);
}

#[test]
fn two_land_hand_is_keepable() {
    let coach = MulliganKeepCoach::new();
    let eval = coach
        .evaluate_hand(&make_n_land_hand(2), &HandContext::default())
        .expect("eval");
    assert_eq!(eval.land_count, 2);
    assert!(matches!(
        eval.verdict,
        MulliganVerdict::Keep | MulliganVerdict::StrongKeep
    ));
}

#[test]
fn three_land_hand_is_strong_keep() {
    let coach = MulliganKeepCoach::new();
    let eval = coach
        .evaluate_hand(&make_n_land_hand(3), &HandContext::default())
        .expect("eval");
    assert_eq!(eval.land_count, 3);
    assert_eq!(eval.verdict, MulliganVerdict::StrongKeep);
    assert!(eval.early_curve.has_t1());
    assert!(eval.early_curve.has_t2());
    assert!(eval.early_curve.has_t3());
}

#[test]
fn four_land_hand_is_keepable() {
    let coach = MulliganKeepCoach::new();
    let eval = coach
        .evaluate_hand(&make_n_land_hand(4), &HandContext::default())
        .expect("eval");
    assert_eq!(eval.land_count, 4);
    assert!(matches!(
        eval.verdict,
        MulliganVerdict::Keep | MulliganVerdict::StrongKeep
    ));
}

#[test]
fn five_land_hand_is_worse_than_three_land() {
    let coach = MulliganKeepCoach::new();
    let five = coach
        .evaluate_hand(&make_n_land_hand(5), &HandContext::default())
        .expect("five");
    let three = coach
        .evaluate_hand(&make_n_land_hand(3), &HandContext::default())
        .expect("three");
    assert_eq!(five.land_count, 5);
    assert!(five.score_bps < three.score_bps);
}

#[test]
fn six_land_hand_is_mulligan() {
    let coach = MulliganKeepCoach::new();
    let eval = coach
        .evaluate_hand(&make_n_land_hand(6), &HandContext::default())
        .expect("eval");
    assert_eq!(eval.land_count, 6);
    assert_eq!(eval.verdict, MulliganVerdict::Mulligan);
    assert!(eval.score_bps <= 3_800);
}

#[test]
fn seven_land_hand_is_always_mulligan() {
    let coach = MulliganKeepCoach::new();
    let eval = coach
        .evaluate_hand(&make_n_land_hand(7), &HandContext::default())
        .expect("eval");
    assert_eq!(eval.land_count, 7);
    assert_eq!(eval.verdict, MulliganVerdict::Mulligan);
    assert!(eval.score_bps <= 2_600);
    assert!(eval.coaching_tip.contains("All lands"));
}

#[test]
fn six_five_four_card_hands_score_cleanly() {
    let coach = MulliganKeepCoach::new();
    for size in [6usize, 5, 4] {
        let hand: Vec<HandCard> = make_n_land_hand(2).into_iter().take(size).collect();
        let eval = coach
            .evaluate_hand(&hand, &HandContext::default())
            .expect("eval");
        assert_eq!(eval.hand_size, size);
        assert!(eval.score_bps <= 10_000);
    }
}

#[test]
fn invalid_hand_size_rejected() {
    let coach = MulliganKeepCoach::new();
    let tiny = vec![HandCard::land(1, "Solar Plains", white())];
    assert_eq!(
        coach.evaluate_hand(&tiny, &HandContext::default()),
        Err(CoachError::InvalidHandSize {
            size: 1,
            min: 4,
            max: 7
        })
    );
}

#[test]
fn duplicate_card_id_rejected() {
    let coach = MulliganKeepCoach::new();
    let hand = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(1, "Pyre Mountain", red()),
        HandCard::land(2, "Tide Island", blue()),
        HandCard::spell(3, "Bolt", 1, CardRole::Removal, pips_r(1)),
    ];
    assert_eq!(
        coach.evaluate_hand(&hand, &HandContext::default()),
        Err(CoachError::DuplicateCardId { card_id: 1 })
    );
}

#[test]
fn color_screw_penalized_heavily_vs_balanced_mana() {
    let coach = MulliganKeepCoach::new();
    let screwed = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Solar Plains", white()),
        HandCard::land(3, "Solar Plains", white()),
        HandCard::spell(4, "Wave Counter", 2, CardRole::Counter, pips_u(2)),
        HandCard::spell(5, "Veil Blade", 2, CardRole::Removal, pips_b(1)),
        HandCard::spell(6, "Pyre Strike", 1, CardRole::Removal, pips_r(1)),
        HandCard::spell(7, "Grove Giant", 4, CardRole::Threat, pips_g(2)),
    ];
    let balanced = vec![
        HandCard::land(1, "Tide Basin", blue().union(black())),
        HandCard::land(2, "Ember Caldera", red().union(green())),
        HandCard::land(3, "Aether Spire", ColorMask::ALL),
        HandCard::spell(4, "Wave Counter", 2, CardRole::Counter, pips_u(2)),
        HandCard::spell(5, "Veil Blade", 2, CardRole::Removal, pips_b(1)),
        HandCard::spell(6, "Pyre Strike", 1, CardRole::Removal, pips_r(1)),
        HandCard::spell(7, "Grove Giant", 4, CardRole::Threat, pips_g(2)),
    ];

    let s_eval = coach
        .evaluate_hand(&screwed, &HandContext::default())
        .expect("screwed");
    let b_eval = coach
        .evaluate_hand(&balanced, &HandContext::default())
        .expect("balanced");

    assert!(s_eval.color_screw);
    assert!(!b_eval.color_screw);
    assert_eq!(s_eval.verdict, MulliganVerdict::Mulligan);
    assert!(b_eval.score_bps > s_eval.score_bps + 3_000);
}

#[test]
fn tapped_lands_slightly_lower_color_score() {
    let coach = MulliganKeepCoach::new();
    let mut untapped = make_n_land_hand(3);
    let mut tapped = make_n_land_hand(3);
    tapped[0] = HandCard::tapped_land(1, "Slow Plains", white());
    tapped[1] = HandCard::tapped_land(2, "Slow Plains", white());
    untapped[0] = HandCard::land(1, "Solar Plains", white());

    let u_eval = coach
        .evaluate_hand(&untapped, &HandContext::default())
        .expect("untapped");
    let t_eval = coach
        .evaluate_hand(&tapped, &HandContext::default())
        .expect("tapped");
    assert!(u_eval.score_bps > t_eval.score_bps);
}

#[test]
fn double_pip_support_scores_higher_than_single_source() {
    let coach = MulliganKeepCoach::new();
    let dual_w = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Solar Plains", white()),
        HandCard::land(3, "Tide Island", blue()),
        HandCard::spell(4, "Twin Decree", 2, CardRole::Removal, pips_w(2)),
        HandCard::spell(5, "Archive Opt", 1, CardRole::Draw, pips_u(1)),
        HandCard::spell(6, "Sky Knight", 3, CardRole::Creature, pips_w(1)),
        HandCard::spell(7, "Tide Drake", 3, CardRole::Creature, pips_u(1)),
    ];
    let single_w = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Tide Island", blue()),
        HandCard::land(3, "Tide Island", blue()),
        HandCard::spell(4, "Twin Decree", 2, CardRole::Removal, pips_w(2)),
        HandCard::spell(5, "Archive Opt", 1, CardRole::Draw, pips_u(1)),
        HandCard::spell(6, "Sky Knight", 3, CardRole::Creature, pips_w(1)),
        HandCard::spell(7, "Tide Drake", 3, CardRole::Creature, pips_u(1)),
    ];

    let d_eval = coach
        .evaluate_hand(&dual_w, &HandContext::default())
        .expect("dual");
    let s_eval = coach
        .evaluate_hand(&single_w, &HandContext::default())
        .expect("single");
    assert!(d_eval.score_bps > s_eval.score_bps);
}

#[test]
fn commander_free_mulligan_flags_and_bottom_count() {
    let coach = MulliganKeepCoach::new();
    let ctx_0 = HandContext {
        format: FormatKind::Commander,
        seat: SeatRole::OnThePlay,
        mulligan_count: 0,
        deck_colors: white(),
    };
    let ctx_1 = HandContext {
        mulligan_count: 1,
        ..ctx_0
    };
    let ctx_2 = HandContext {
        mulligan_count: 2,
        ..ctx_0
    };

    let e0 = coach
        .evaluate_hand(&make_n_land_hand(3), &ctx_0)
        .expect("e0");
    let e1 = coach
        .evaluate_hand(&make_n_land_hand(3), &ctx_1)
        .expect("e1");
    let e2 = coach
        .evaluate_hand(&make_n_land_hand(3), &ctx_2)
        .expect("e2");

    assert!(e0.free_mulligan_available);
    assert_eq!(e0.expected_bottom_count, 0);
    assert!(!e1.free_mulligan_available);
    assert_eq!(e1.expected_bottom_count, 0);
    assert_eq!(e2.expected_bottom_count, 1);
    assert!(e1.score_bps >= e0.score_bps);
}

#[test]
fn sixty_card_mulligan_has_no_free_mulligan_and_bottoms_immediately() {
    let coach = MulliganKeepCoach::new();
    let ctx_0 = HandContext {
        format: FormatKind::Constructed60,
        seat: SeatRole::OnThePlay,
        mulligan_count: 0,
        deck_colors: white(),
    };
    let ctx_1 = HandContext {
        mulligan_count: 1,
        ..ctx_0
    };
    let e0 = coach
        .evaluate_hand(&make_n_land_hand(3), &ctx_0)
        .expect("e0");
    let e1 = coach
        .evaluate_hand(&make_n_land_hand(3), &ctx_1)
        .expect("e1");
    assert!(!e0.free_mulligan_available);
    assert_eq!(e0.expected_bottom_count, 0);
    assert_eq!(e1.expected_bottom_count, 1);
    assert!(e1.score_bps >= e0.score_bps);
}

#[test]
fn deep_mulligan_raises_score_for_marginal_hand() {
    let coach = MulliganKeepCoach::new();
    let hand = make_n_land_hand(5);
    let e0 = coach
        .evaluate_hand(
            &hand,
            &HandContext {
                mulligan_count: 0,
                ..HandContext::default()
            },
        )
        .expect("e0");
    let e3 = coach
        .evaluate_hand(
            &hand,
            &HandContext {
                mulligan_count: 3,
                ..HandContext::default()
            },
        )
        .expect("e3");
    assert!(e3.score_bps > e0.score_bps);
}

#[test]
fn ramp_and_early_curve_boost_hand_score() {
    let coach = MulliganKeepCoach::new();
    let fast = vec![
        HandCard::land(1, "Grove Forest", green()),
        HandCard::land(2, "Grove Forest", green()),
        HandCard::land(3, "Grove Forest", green()),
        HandCard::spell(4, "Sprout Guide", 1, CardRole::Ramp, pips_g(1))
            .with_mana_production(green(), 1),
        HandCard::spell(5, "Aether Signet", 2, CardRole::Ramp, ManaPips::default())
            .with_mana_production(green(), 1),
        HandCard::spell(6, "Root Snare", 2, CardRole::Removal, pips_g(1)),
        HandCard::spell(7, "Canopy Stalker", 3, CardRole::Creature, pips_g(1)),
    ];
    let slow = vec![
        HandCard::land(1, "Grove Forest", green()),
        HandCard::land(2, "Grove Forest", green()),
        HandCard::land(3, "Grove Forest", green()),
        HandCard::spell(4, "Ancient Oak", 5, CardRole::Threat, pips_g(1)),
        HandCard::spell(5, "Elder Wurm", 6, CardRole::Threat, pips_g(1)),
        HandCard::spell(6, "World Spine", 7, CardRole::Threat, pips_g(1)),
        HandCard::spell(7, "Stone Giant", 5, CardRole::Threat, pips_g(1)),
    ];

    let f_eval = coach
        .evaluate_hand(&fast, &HandContext::default())
        .expect("fast");
    let s_eval = coach
        .evaluate_hand(&slow, &HandContext::default())
        .expect("slow");
    assert!(f_eval.ramp_count >= 2);
    assert_eq!(s_eval.ramp_count, 0);
    assert!(f_eval.score_bps > s_eval.score_bps + 2_000);
}

#[test]
fn interaction_presence_boosts_hand_score() {
    let coach = MulliganKeepCoach::new();
    let interactive = vec![
        HandCard::land(1, "Tide Island", blue()),
        HandCard::land(2, "Tide Island", blue()),
        HandCard::land(3, "Tide Island", blue()),
        HandCard::spell(4, "Spell Snag", 1, CardRole::Counter, pips_u(1)),
        HandCard::spell(5, "Mist Rebuke", 2, CardRole::Counter, pips_u(1)),
        HandCard::spell(6, "Tide Caller", 3, CardRole::Creature, pips_u(1)),
        HandCard::spell(7, "Sea Oracle", 2, CardRole::Draw, pips_u(1)),
    ];
    let goldfishing = vec![
        HandCard::land(1, "Tide Island", blue()),
        HandCard::land(2, "Tide Island", blue()),
        HandCard::land(3, "Tide Island", blue()),
        HandCard::spell(4, "Tide Sprite", 1, CardRole::Creature, pips_u(1)),
        HandCard::spell(5, "Cloud Glider", 2, CardRole::Creature, pips_u(1)),
        HandCard::spell(6, "Tide Caller", 3, CardRole::Creature, pips_u(1)),
        HandCard::spell(7, "Sea Oracle", 2, CardRole::Draw, pips_u(1)),
    ];

    let i_eval = coach
        .evaluate_hand(&interactive, &HandContext::default())
        .expect("interactive");
    let g_eval = coach
        .evaluate_hand(&goldfishing, &HandContext::default())
        .expect("goldfishing");
    assert_eq!(i_eval.interaction_count, 2);
    assert_eq!(g_eval.interaction_count, 0);
    assert!(i_eval.score_bps > g_eval.score_bps);
}

#[test]
fn on_the_draw_coaching_note_appears_on_keep() {
    let coach = MulliganKeepCoach::new();
    let hand = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Solar Plains", white()),
        HandCard::land(3, "Solar Plains", white()),
        HandCard::spell(4, "Vanguard", 2, CardRole::Creature, pips_w(1)),
        HandCard::spell(5, "Sky Lancer", 3, CardRole::Creature, pips_w(1)),
        HandCard::spell(6, "Griffin Rider", 4, CardRole::Threat, pips_w(1)),
        HandCard::spell(7, "Sun Decree", 5, CardRole::Threat, pips_w(1)),
    ];
    let eval = coach
        .evaluate_hand(
            &hand,
            &HandContext {
                seat: SeatRole::OnTheDraw,
                ..HandContext::default()
            },
        )
        .expect("eval");
    assert_eq!(eval.verdict, MulliganVerdict::Keep);
    assert!(eval.coaching_tip.contains("Drawing first"));
}

#[test]
fn london_bottom_never_bottoms_land_when_two_or_fewer_lands() {
    let coach = MulliganKeepCoach::new();
    let hand = make_n_land_hand(2);
    let rec = coach
        .recommend_bottom_cards(&hand, 3, &HandContext::default())
        .expect("rec");
    assert_eq!(rec.bottom_count, 3);
    assert_eq!(rec.remaining_land_count, 2);
    assert!(rec.bottomed.iter().all(|choice| !choice.is_land));
}

#[test]
fn london_bottom_never_bottoms_last_land_when_one_land() {
    let coach = MulliganKeepCoach::new();
    let hand = make_n_land_hand(1);
    let rec = coach
        .recommend_bottom_cards(&hand, 3, &HandContext::default())
        .expect("rec");
    assert_eq!(rec.remaining_land_count, 1);
    assert!(rec.bottomed.iter().all(|choice| !choice.is_land));
}

#[test]
fn london_bottom_picks_off_color_dead_spell_first() {
    let coach = MulliganKeepCoach::new();
    let hand = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Solar Plains", white()),
        HandCard::land(3, "Solar Plains", white()),
        HandCard::spell(4, "Dawn Scout", 1, CardRole::Creature, pips_w(1)),
        HandCard::spell(5, "Light Snare", 2, CardRole::Removal, pips_w(1)),
        HandCard::spell(6, "Sun Captain", 3, CardRole::Creature, pips_w(1)),
        HandCard::spell(7, "Abyssal Curse", 3, CardRole::Removal, pips_b(2)),
    ];
    let rec = coach
        .recommend_bottom_cards(&hand, 1, &HandContext::default())
        .expect("rec");
    assert_eq!(rec.bottomed[0].card_id, 7);
    assert!(rec.bottomed[0].rationale.contains("Off-color"));
}

#[test]
fn london_bottom_prefers_duplicate_high_mv_clunker() {
    let coach = MulliganKeepCoach::new();
    let hand = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Solar Plains", white()),
        HandCard::land(3, "Solar Plains", white()),
        HandCard::spell(4, "Dawn Scout", 1, CardRole::Creature, pips_w(1)),
        HandCard::spell(5, "Sky Warden", 5, CardRole::Threat, pips_w(1)),
        HandCard::spell(6, "Sky Warden", 5, CardRole::Threat, pips_w(1)),
        HandCard::spell(7, "Star Titan", 5, CardRole::Threat, pips_w(1)),
    ];
    let rec = coach
        .recommend_bottom_cards(&hand, 1, &HandContext::default())
        .expect("rec");
    assert!(rec.bottomed[0].card_id == 5 || rec.bottomed[0].card_id == 6);
    assert!(rec.bottomed[0].rationale.contains("duplicate"));
}

#[test]
fn london_bottom_trims_extra_lands_when_flooded() {
    let coach = MulliganKeepCoach::new();
    let hand = make_n_land_hand(5);
    let rec = coach
        .recommend_bottom_cards(&hand, 2, &HandContext::default())
        .expect("rec");
    assert_eq!(rec.bottom_count, 2);
    assert!(rec.bottomed.iter().any(|choice| choice.is_land));
    assert!(rec.remaining_land_count <= 4);
}

#[test]
fn london_bottom_protects_sole_color_source() {
    let coach = MulliganKeepCoach::new();
    let hand = vec![
        HandCard::land(1, "Solar Plains", white()),
        HandCard::land(2, "Solar Plains", white()),
        HandCard::land(3, "Solar Plains", white()),
        HandCard::land(4, "Tide Island", blue()),
        HandCard::spell(5, "Archive Opt", 1, CardRole::Draw, pips_u(1)),
        HandCard::spell(6, "Wave Counter", 2, CardRole::Counter, pips_u(1)),
        HandCard::spell(7, "Light Snare", 2, CardRole::Removal, pips_w(1)),
    ];
    let rec = coach
        .recommend_bottom_cards(&hand, 1, &HandContext::default())
        .expect("rec");
    // Should trim an extra Solar Plains rather than the sole Tide Island.
    assert!(rec.bottomed[0].is_land);
    assert_ne!(rec.bottomed[0].card_id, 4);
}

#[test]
fn london_bottom_zero_and_invalid_counts() {
    let coach = MulliganKeepCoach::new();
    let hand = make_n_land_hand(3);
    let empty = coach
        .recommend_bottom_cards(&hand, 0, &HandContext::default())
        .expect("zero");
    assert!(empty.bottomed.is_empty());
    assert_eq!(empty.kept_card_ids.len(), 7);

    assert_eq!(
        coach.recommend_bottom_cards(&hand, 8, &HandContext::default()),
        Err(CoachError::InvalidBottomCount {
            bottom_count: 8,
            hand_size: 7
        })
    );
}

#[test]
fn snapshot_json_roundtrip_is_lossless() {
    let coach = MulliganKeepCoach::new();
    let ctx = HandContext {
        format: FormatKind::Constructed60,
        seat: SeatRole::OnThePlay,
        mulligan_count: 1,
        deck_colors: white(),
    };
    let snap = coach
        .build_snapshot(&make_n_land_hand(3), &ctx)
        .expect("snap");
    let json = coach.to_snapshot_json(&snap).expect("json");
    let decoded = coach.from_snapshot_json(&json).expect("decode");
    assert_eq!(snap, decoded);
    assert!(decoded.bottom_recommendation.is_some());
}

#[test]
fn evaluation_and_digest_are_deterministic() {
    let coach = MulliganKeepCoach::new();
    let ctx = HandContext {
        format: FormatKind::Constructed60,
        seat: SeatRole::OnTheDraw,
        mulligan_count: 1,
        deck_colors: white(),
    };
    let hand = make_n_land_hand(3);
    let s1 = coach.build_snapshot(&hand, &ctx).expect("s1");
    let s2 = coach.build_snapshot(&hand, &ctx).expect("s2");
    assert_eq!(s1, s2);
    assert_eq!(
        coach.snapshot_digest(&s1).expect("d1"),
        coach.snapshot_digest(&s2).expect("d2")
    );
    assert_ne!(fnv1a_64(b"alpha"), fnv1a_64(b"beta"));
}

#[test]
fn showcase_bundle_builds_and_serializes() {
    let bundle = showcase_mulligan_keep_coach().expect("bundle");
    assert_eq!(
        bundle.strong_keep.evaluation.verdict,
        MulliganVerdict::StrongKeep
    );
    assert!(
        bundle
            .commander_free_mulligan
            .evaluation
            .free_mulligan_available
    );
    assert_eq!(
        bundle
            .london_bottom_six
            .bottom_recommendation
            .as_ref()
            .expect("rec")
            .bottom_count,
        1
    );
    let json = showcase_mulligan_keep_coach_json().expect("json");
    assert!(json.contains("StrongKeep"));
    assert_ne!(bundle.digest, 0);
}

#[test]
fn all_coaching_tips_factors_and_bottom_rationales_are_ascii_safe() {
    let coach = MulliganKeepCoach::new();
    let mut saw_borderline_free_mulligan = false;

    for lands in 0..=7 {
        let hand = make_n_land_hand(lands);
        for format in [FormatKind::Commander, FormatKind::Constructed60] {
            for mulligan_count in 0..=3 {
                for seat in [SeatRole::OnThePlay, SeatRole::OnTheDraw] {
                    let ctx = HandContext {
                        format,
                        seat,
                        mulligan_count,
                        deck_colors: white(),
                    };
                    let snap = coach.build_snapshot(&hand, &ctx).expect("snapshot");
                    let eval = &snap.evaluation;
                    assert!(
                        eval.coaching_tip.is_ascii(),
                        "non-ASCII coaching tip: {:?}",
                        eval.coaching_tip
                    );
                    if eval.free_mulligan_available
                        && matches!(eval.verdict, MulliganVerdict::Borderline)
                    {
                        saw_borderline_free_mulligan = true;
                        assert!(
                            eval.coaching_tip.contains("free - try drawing"),
                            "expected ASCII dash in borderline free-mulligan tip, got {:?}",
                            eval.coaching_tip
                        );
                    }
                    for factor in &eval.factors {
                        assert!(factor.label.is_ascii(), "non-ASCII label: {:?}", factor);
                        assert!(factor.summary.is_ascii(), "non-ASCII summary: {:?}", factor);
                    }
                    if let Some(bottom) = &snap.bottom_recommendation {
                        assert!(
                            bottom.summary.is_ascii(),
                            "non-ASCII bottom summary: {:?}",
                            bottom.summary
                        );
                        for choice in &bottom.bottomed {
                            assert!(
                                choice.rationale.is_ascii(),
                                "non-ASCII bottom rationale: {:?}",
                                choice.rationale
                            );
                        }
                    }
                }
            }
        }
    }

    // Ensure the previously em-dash borderline free-mulligan branch is exercised explicitly.
    if !saw_borderline_free_mulligan {
        let borderline_hand = vec![
            HandCard::land(1, "Solar Plains", white()),
            HandCard::land(2, "Solar Plains", white()),
            HandCard::land(3, "Solar Plains", white()),
            HandCard::spell(4, "Sky Warden", 4, CardRole::Threat, pips_w(1)),
            HandCard::spell(5, "Radiant Colossus", 5, CardRole::Threat, pips_w(1)),
            HandCard::spell(6, "Crown Archon", 6, CardRole::Threat, pips_w(1)),
            HandCard::spell(7, "Sun Vanguard", 5, CardRole::Threat, pips_w(1)),
        ];
        let ctx = HandContext {
            format: FormatKind::Commander,
            seat: SeatRole::OnThePlay,
            mulligan_count: 0,
            deck_colors: white(),
        };
        let eval = coach
            .evaluate_hand(&borderline_hand, &ctx)
            .expect("borderline eval");
        assert_eq!(eval.verdict, MulliganVerdict::Borderline);
        assert!(eval.coaching_tip.is_ascii());
        assert!(eval.coaching_tip.contains("free - try drawing"));
    }
}

#[test]
fn deterministic_showcase_snapshot_regression() {
    let json_a = showcase_mulligan_keep_coach_json().expect("json A");
    let json_b = showcase_mulligan_keep_coach_json().expect("json B");
    assert_eq!(json_a, json_b, "showcase JSON must be byte-deterministic");
    assert!(json_a.is_ascii(), "showcase JSON must be ASCII-safe");

    let b1 = showcase_mulligan_keep_coach().expect("bundle 1");
    let b2 = showcase_mulligan_keep_coach().expect("bundle 2");
    assert_eq!(b1, b2);
    assert_eq!(b1.digest, b2.digest);
    assert_eq!(
        b1.strong_keep.evaluation.verdict,
        MulliganVerdict::StrongKeep
    );
    assert!(
        b1.commander_free_mulligan
            .evaluation
            .free_mulligan_available
    );
    assert_eq!(
        b1.london_bottom_six
            .bottom_recommendation
            .as_ref()
            .expect("bottom rec")
            .bottom_count,
        1
    );
}
