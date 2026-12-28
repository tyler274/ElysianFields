//! Integration tests for Commander London mulligan odds, bottom selection,
//! and Rule-0 free-mulligan UX.

use ef_mulligan_keep_coach::{
    COMMANDER_MULLIGAN_KANI_HARNESS_COUNT, CardRole, ColorMask, CommanderDeckOddsProfile,
    FreeMulliganTracker, HandCard, LandTempo, ManaColor, ManaPips, MulliganActionLabel,
    MulliganFormatPolicy, MulliganVerdict, SeatRole, check_bottom_count_conservation,
    check_odds_and_combo_protection, evaluate_commander_opening_hand, hypergeom_at_least_bps,
    hypergeom_pmf, prob_to_bps, select_commander_london_bottoms,
};

fn spell(id: u32, name: &str, mv: u8, role: CardRole, produces: ColorMask) -> HandCard {
    HandCard {
        id,
        name: name.to_owned(),
        mana_value: mv,
        role,
        pips: ManaPips::default(),
        produces_colors: produces,
        land_tempo: LandTempo::Untapped,
        ramp_amount: if role == CardRole::Ramp { 1 } else { 0 },
    }
}

#[test]
fn free_mulligan_tracker_differentiates_commander_and_competitive() {
    assert_eq!(COMMANDER_MULLIGAN_KANI_HARNESS_COUNT, 2);

    let mut cmd = FreeMulliganTracker::new(MulliganFormatPolicy::commander_default());
    assert_eq!(cmd.free_mulligans_remaining, 1);
    assert_eq!(cmd.next_mulligan_label, MulliganActionLabel::FreeDrawSeven);

    cmd.record_mulligan();
    assert_eq!(cmd.mulligans_taken, 1);
    assert_eq!(cmd.free_mulligans_remaining, 0);
    assert_eq!(cmd.london_bottom_count, 0);
    assert_eq!(cmd.next_mulligan_label, MulliganActionLabel::LondonBottom);

    cmd.record_mulligan();
    assert_eq!(cmd.london_bottom_count, 1);

    let mut bo3 = FreeMulliganTracker::new(MulliganFormatPolicy::CompetitiveBo3);
    assert_eq!(bo3.free_mulligans_remaining, 0);
    assert_eq!(bo3.next_mulligan_label, MulliganActionLabel::LondonBottom);
    bo3.record_mulligan();
    assert_eq!(bo3.london_bottom_count, 1);

    for h in 0..=7u8 {
        for m in 0..=6u8 {
            for f in 0..=3u8 {
                assert!(check_bottom_count_conservation(h, m, f));
            }
        }
    }
}

#[test]
fn hypergeom_odds_are_accurate_and_bounded() {
    // Drawing 7 cards from 99 with 37 lands: P(X >= 2) should be ~80%.
    let p_sum: f64 = (0..=7).map(|x| hypergeom_pmf(99, 37, 7, x)).sum();
    assert!((p_sum - 1.0).abs() < 1.0e-6);

    let hit_2 = hypergeom_at_least_bps(99, 37, 7, 2);
    assert!((7_500..=8_600).contains(&hit_2), "got {hit_2}");
    assert_eq!(hypergeom_at_least_bps(99, 37, 7, 0), 10_000);
    assert_eq!(hypergeom_at_least_bps(99, 37, 7, 8), 0);
    assert_eq!(prob_to_bps(f64::NAN), 0);
    assert_eq!(prob_to_bps(2.5), 10_000);
    assert!(check_odds_and_combo_protection(3, 5, 6));
}

#[test]
fn london_bottom_heuristic_preserves_combo_fixing_and_minimum_lands() {
    let wu = ColorMask::from_colors(&[ManaColor::White, ManaColor::Blue]);
    let w = ColorMask::from_colors(&[ManaColor::White]);
    let u = ColorMask::from_colors(&[ManaColor::Blue]);

    let hand = vec![
        HandCard::land(1, "Plains", w),
        HandCard::land(2, "Island", u),
        spell(3, "Sol Ring", 1, CardRole::Ramp, ColorMask::NONE),
        spell(4, "Counterspell", 2, CardRole::Counter, ColorMask::NONE),
        spell(5, "Combo Engine", 5, CardRole::Threat, ColorMask::NONE),
        spell(6, "Clunky Angel", 6, CardRole::Creature, ColorMask::NONE),
        spell(7, "Overcosted Titan", 7, CardRole::Threat, ColorMask::NONE),
    ];

    let plan = select_commander_london_bottoms(&hand, 2, wu, &[5]);
    assert_eq!(plan.bottom_card_ids.len(), 2);
    assert_eq!(plan.kept_card_ids.len(), 5);
    assert!(plan.kept_card_ids.contains(&1), "must protect land 1");
    assert!(plan.kept_card_ids.contains(&2), "must protect land 2");
    assert!(
        plan.kept_card_ids.contains(&5),
        "must protect combo piece 5"
    );
    assert!(plan.bottom_card_ids.contains(&6));
    assert!(plan.bottom_card_ids.contains(&7));
}

#[test]
fn strong_vs_weak_commander_hands_evaluate_deterministically() {
    let wu = ColorMask::from_colors(&[ManaColor::White, ManaColor::Blue]);
    let profile = CommanderDeckOddsProfile {
        deck_size: 99,
        lands_in_deck: 37,
        ramp_in_deck: 11,
        interaction_in_deck: 10,
        combo_pieces_in_deck: 4,
        commander_mv: 4,
        commander_colors: wu,
    };

    let good_hand = vec![
        HandCard::land(1, "Hallowed Fountain", wu),
        HandCard::land(2, "Plains", ColorMask::from_colors(&[ManaColor::White])),
        HandCard::land(3, "Island", ColorMask::from_colors(&[ManaColor::Blue])),
        spell(4, "Arcane Signet", 2, CardRole::Ramp, wu),
        spell(
            5,
            "Swords to Plowshares",
            1,
            CardRole::Removal,
            ColorMask::NONE,
        ),
        spell(6, "Combo Key", 3, CardRole::Utility, ColorMask::NONE),
        spell(7, "Value Engine", 4, CardRole::Draw, ColorMask::NONE),
    ];

    let one_lander = vec![
        HandCard::land(10, "Plains", ColorMask::from_colors(&[ManaColor::White])),
        spell(11, "Big Spell A", 6, CardRole::Threat, ColorMask::NONE),
        spell(12, "Big Spell B", 7, CardRole::Threat, ColorMask::NONE),
        spell(13, "Big Spell C", 6, CardRole::Creature, ColorMask::NONE),
        spell(14, "Big Spell D", 5, CardRole::Draw, ColorMask::NONE),
        spell(15, "Big Spell E", 8, CardRole::BoardWipe, ColorMask::NONE),
        spell(16, "Big Spell F", 5, CardRole::Threat, ColorMask::NONE),
    ];

    let tracker = FreeMulliganTracker::new(MulliganFormatPolicy::commander_default());
    let eval_good =
        evaluate_commander_opening_hand(&good_hand, &profile, &tracker, SeatRole::OnThePlay, &[6]);
    let eval_good_repeat =
        evaluate_commander_opening_hand(&good_hand, &profile, &tracker, SeatRole::OnThePlay, &[6]);
    let eval_bad =
        evaluate_commander_opening_hand(&one_lander, &profile, &tracker, SeatRole::OnThePlay, &[]);

    assert_eq!(eval_good.digest, eval_good_repeat.digest);
    assert!(matches!(
        eval_good.verdict,
        MulliganVerdict::StrongKeep | MulliganVerdict::Keep
    ));
    assert_eq!(eval_bad.verdict, MulliganVerdict::Mulligan);
    assert!(eval_good.score_bps > eval_bad.score_bps + 3_000);
    assert!(eval_bad.coaching_tip.contains("free mulligan"));
}
