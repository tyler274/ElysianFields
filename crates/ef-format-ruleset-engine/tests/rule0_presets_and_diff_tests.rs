//! Integration tests for Rule-0 admin banlist presets, override diffs,
//! order-independent compatibility hashing, conflict rejection, and starter-deck safety.

use ef_format_ruleset_engine::{
    AnteRulesetMode, DecklistVisibility, HouseOverrideEntry, HouseOverrideOp, Rule0AdminPreset,
    Rule0PresetError, build_rule0_preset_diff, order_independent_pair_hash,
    rule0_reports_compatible,
};

#[test]
fn all_five_presets_preserve_starter_floor_and_ante_exemption() {
    assert_eq!(Rule0AdminPreset::ALL.len(), 5);
    for preset in Rule0AdminPreset::ALL {
        let spec = preset.spec();
        assert!(spec.starter_decks_always_legal);
        assert!(spec.starter_decks_ante_exempt);
        assert!(spec.starting_life > 0);
    }
    assert_eq!(
        Rule0AdminPreset::AnteEnabledOptIn.spec().ante_mode,
        AnteRulesetMode::EnabledUnanimousOnly
    );
    assert_eq!(
        Rule0AdminPreset::ClassicCommander.spec().ante_mode,
        AnteRulesetMode::Disabled
    );
    assert_eq!(Rule0AdminPreset::PauperCommander.spec().starting_life, 30);
}

#[test]
fn override_hash_is_order_independent_and_respects_privacy_override() {
    let forward = [
        HouseOverrideEntry {
            card_name: "Sol Ring".to_owned(),
            op: HouseOverrideOp::Restrict,
        },
        HouseOverrideEntry {
            card_name: "Flash".to_owned(),
            op: HouseOverrideOp::Ban,
        },
        HouseOverrideEntry {
            card_name: "Coalition Victory".to_owned(),
            op: HouseOverrideOp::Unban,
        },
    ];
    let reversed = [forward[2].clone(), forward[0].clone(), forward[1].clone()];

    let r1 = build_rule0_preset_diff(
        Rule0AdminPreset::ClassicCommander,
        &forward,
        &["Command Tower", "Arcane Signet"],
        Some(DecklistVisibility::Open),
    )
    .expect("valid forward diff");
    let r2 = build_rule0_preset_diff(
        Rule0AdminPreset::ClassicCommander,
        &reversed,
        &["Command Tower", "Arcane Signet"],
        Some(DecklistVisibility::Open),
    )
    .expect("valid reversed diff");

    assert_eq!(r1.compatibility_hash_u64, r2.compatibility_hash_u64);
    assert_eq!(r1.compatibility_hash_hex, r2.compatibility_hash_hex);
    assert_eq!(r1.effective_visibility, DecklistVisibility::Open);
    assert_eq!(r1.banned_count, 1);
    assert_eq!(r1.unbanned_count, 1);
    assert_eq!(r1.restricted_count, 1);
    assert!(rule0_reports_compatible(&r1, &r2));
    assert_eq!(
        order_independent_pair_hash(11, 99),
        order_independent_pair_hash(99, 11)
    );

    let closed = build_rule0_preset_diff(
        Rule0AdminPreset::ClassicCommander,
        &forward,
        &["Command Tower"],
        Some(DecklistVisibility::Closed),
    )
    .expect("valid closed diff");
    assert!(!rule0_reports_compatible(&r1, &closed));
}

#[test]
fn conflicts_empty_names_and_starter_deck_bans_fail_closed() {
    let conflict = [
        HouseOverrideEntry {
            card_name: "Hullbreacher".to_owned(),
            op: HouseOverrideOp::Ban,
        },
        HouseOverrideEntry {
            card_name: "hullbreacher".to_owned(),
            op: HouseOverrideOp::Unban,
        },
    ];
    let err = build_rule0_preset_diff(Rule0AdminPreset::CompetitiveEdh, &conflict, &[], None)
        .expect_err("ban+unban conflict must fail closed");
    assert!(matches!(
        err,
        Rule0PresetError::ConflictingBanAndUnban { .. }
    ));

    let starter_ban = [HouseOverrideEntry {
        card_name: "Command Tower".to_owned(),
        op: HouseOverrideOp::Ban,
    }];
    let err_starter = build_rule0_preset_diff(
        Rule0AdminPreset::ClassicCommander,
        &starter_ban,
        &["Command Tower"],
        None,
    )
    .expect_err("starter-deck card ban must fail closed");
    assert!(matches!(
        err_starter,
        Rule0PresetError::StarterDeckCardBanned { .. }
    ));

    let empty = [HouseOverrideEntry {
        card_name: "   ".to_owned(),
        op: HouseOverrideOp::Ban,
    }];
    assert_eq!(
        build_rule0_preset_diff(Rule0AdminPreset::NoBannedListTest, &empty, &[], None),
        Err(Rule0PresetError::EmptyCardName)
    );
}
