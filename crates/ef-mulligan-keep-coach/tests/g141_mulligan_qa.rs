#![forbid(unsafe_code)]
//! QA tests for London Mulligan bottom-to-library ordering, conservation,
//! Commander free-first-mulligan rules, combo/land protection, and determinism
//! in `ef-mulligan-keep-coach`.

use ef_mulligan_keep_coach::{
    CardRole, ColorMask, CommanderDeckOddsProfile, FreeMulliganTracker, HandCard, ManaPips,
    MulliganActionLabel, MulliganFormatPolicy, SeatRole, check_bottom_count_conservation,
    evaluate_commander_opening_hand, rule0_london_bottom_counts, select_commander_london_bottoms,
};

fn sample_commander_hand() -> Vec<HandCard> {
    vec![
        HandCard::land(1, "Command Tower", ColorMask::from_colors(&[])),
        HandCard::land(2, "Island", ColorMask::from_colors(&[])),
        HandCard::spell(3, "Sol Ring", 1, CardRole::Ramp, ManaPips::default()),
        HandCard::spell(4, "Counterspell", 2, CardRole::Counter, ManaPips::default()),
        HandCard::spell(
            5,
            "Thassa's Oracle",
            2,
            CardRole::Utility,
            ManaPips::default(),
        ),
        HandCard::spell(
            6,
            "Hullbreaker Horror",
            7,
            CardRole::Threat,
            ManaPips::default(),
        ),
        HandCard::spell(
            7,
            "Apex Devastator",
            10,
            CardRole::Threat,
            ManaPips::default(),
        ),
    ]
}

#[test]
fn free_first_commander_mulligan_and_competitive_london_progression() {
    let mut cmdr = FreeMulliganTracker::new(MulliganFormatPolicy::commander_default());
    assert_eq!(cmdr.free_mulligans_remaining, 1);
    assert_eq!(cmdr.london_bottom_count, 0);
    assert_eq!(cmdr.next_mulligan_label, MulliganActionLabel::FreeDrawSeven);

    // 1st mulligan in 4p Commander is free (draw 7, bottom 0).
    cmdr.record_mulligan();
    assert_eq!(cmdr.mulligans_taken, 1);
    assert_eq!(cmdr.free_mulligans_remaining, 0);
    assert_eq!(cmdr.london_bottom_count, 0);
    assert_eq!(cmdr.next_mulligan_label, MulliganActionLabel::LondonBottom);

    // 2nd mulligan puts 1 card on bottom; 3rd puts 2 cards on bottom.
    cmdr.record_mulligan();
    assert_eq!(cmdr.london_bottom_count, 1);
    cmdr.record_mulligan();
    assert_eq!(cmdr.london_bottom_count, 2);

    // Competitive Bo1 / Bo3 grant 0 free mulligans.
    for policy in [
        MulliganFormatPolicy::CompetitiveBo1,
        MulliganFormatPolicy::CompetitiveBo3,
    ] {
        let mut comp = FreeMulliganTracker::new(policy);
        assert_eq!(comp.free_mulligans_remaining, 0);
        assert_eq!(comp.next_mulligan_label, MulliganActionLabel::LondonBottom);
        comp.record_mulligan();
        assert_eq!(comp.london_bottom_count, 1);
        comp.record_mulligan();
        assert_eq!(comp.london_bottom_count, 2);
    }

    // Rule-0 extra free mulligans clamp at 3 (total max 4 free).
    let clamped = MulliganFormatPolicy::CommanderPod4p {
        free_first_mulligan: true,
        extra_rule0_free_mulligans: 99,
    };
    assert_eq!(clamped.total_free_mulligans(), 4);
    assert_eq!(rule0_london_bottom_counts(7, 255, 4), (0, 7));
    assert_eq!(rule0_london_bottom_counts(7, 4, 4), (7, 0));
    assert_eq!(rule0_london_bottom_counts(7, 5, 4), (6, 1));
}

#[test]
fn london_bottom_picker_conserves_counts_protects_combo_and_is_deterministic() {
    let hand = sample_commander_hand();
    let combo_ids = [5_u32];

    for bottom_count in [0_u8, 1, 2, 3, 7, 15] {
        let plan_a =
            select_commander_london_bottoms(&hand, bottom_count, ColorMask::NONE, &combo_ids);
        let plan_b =
            select_commander_london_bottoms(&hand, bottom_count, ColorMask::NONE, &combo_ids);
        assert_eq!(plan_a, plan_b, "bottom picker must be deterministic");

        let expected_bottom = usize::from(bottom_count).min(hand.len());
        assert_eq!(plan_a.bottom_card_ids.len(), expected_bottom);
        assert_eq!(plan_a.kept_card_ids.len(), hand.len() - expected_bottom);
        assert!(check_bottom_count_conservation(
            u8::try_from(hand.len()).expect("hand fits u8"),
            u8::try_from(plan_a.kept_card_ids.len()).expect("kept fits u8"),
            u8::try_from(plan_a.bottom_card_ids.len()).expect("bottom fits u8"),
        ));

        if bottom_count <= 2 {
            // Protect lands and declared combo piece when bottoming 1 or 2 cards.
            assert!(
                !plan_a.bottom_card_ids.contains(&1),
                "land 1 protected for bottom={bottom_count}"
            );
            assert!(
                !plan_a.bottom_card_ids.contains(&2),
                "land 2 protected for bottom={bottom_count}"
            );
            assert!(
                !plan_a.bottom_card_ids.contains(&5),
                "combo piece protected for bottom={bottom_count}"
            );
        }
    }

    // Commander opening-hand evaluation stays deterministic across repeated calls.
    let profile = CommanderDeckOddsProfile::default();
    let tracker = FreeMulliganTracker::new(MulliganFormatPolicy::commander_default());
    let eval_a =
        evaluate_commander_opening_hand(&hand, &profile, &tracker, SeatRole::OnThePlay, &combo_ids);
    let eval_b =
        evaluate_commander_opening_hand(&hand, &profile, &tracker, SeatRole::OnThePlay, &combo_ids);
    assert_eq!(eval_a, eval_b);
}
