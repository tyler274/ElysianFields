//! G148.9 E2E tests for `ef-mtg-rules`: Partner / Partner with / Choose a
//! Background / Companion pairing, Monarch, Initiative / Undercity, and Goad.

#![forbid(unsafe_code)]

use ef_mtg_rules::commander::{
    COMMANDER_DECK_SIZE, CardDef, CommanderLegality, CommanderPairingKind, RulesGoadTracker,
    RulesInitiativeState, RulesMonarchState, RulesUndercityRoom, combined_commander_identity,
    validate_commander_pair_rule, validate_companion_deck,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, ObjectId, PlayerId};

fn sample_card(id: &str, name: &str, colors: &[Color]) -> CardDef {
    let color_identity = colors.iter().fold(ColorIdentity::EMPTY, |acc, &c| {
        acc.union(ColorIdentity::from_color(c))
    });
    CardDef {
        id: CardDefId::new(id),
        name: name.to_owned(),
        color_identity,
        is_legendary: true,
        is_basic_land: false,
        can_be_commander: true,
        commander_legality: CommanderLegality::Partner,
        power_toughness: Some((2, 2)),
    }
}

#[test]
fn partner_background_and_companion_validation_enforce_identity_and_size() {
    assert!(
        validate_commander_pair_rule(
            "Commander A",
            &CommanderPairingKind::PartnerAny,
            "Commander B",
            &CommanderPairingKind::PartnerAny
        )
        .is_ok()
    );
    assert!(
        validate_commander_pair_rule(
            "Alpha",
            &CommanderPairingKind::PartnerWith("Beta".to_owned()),
            "Beta",
            &CommanderPairingKind::PartnerWith("Alpha".to_owned())
        )
        .is_ok()
    );
    assert!(
        validate_commander_pair_rule(
            "Alpha",
            &CommanderPairingKind::PartnerWith("Gamma".to_owned()),
            "Beta",
            &CommanderPairingKind::PartnerWith("Alpha".to_owned())
        )
        .is_err()
    );
    assert!(
        validate_commander_pair_rule(
            "Hero",
            &CommanderPairingKind::ChooseABackground,
            "Oath",
            &CommanderPairingKind::Background
        )
        .is_ok()
    );
    assert!(
        validate_commander_pair_rule(
            "Doctor",
            &CommanderPairingKind::Doctor,
            "Companion",
            &CommanderPairingKind::DoctorsCompanion
        )
        .is_ok()
    );
    assert!(
        validate_commander_pair_rule(
            "Solo",
            &CommanderPairingKind::Solo,
            "Partner",
            &CommanderPairingKind::PartnerAny
        )
        .is_err()
    );

    let c1 = sample_card("cmd-1", "Cmd One", &[Color::White, Color::Blue]);
    let c2 = sample_card("cmd-2", "Cmd Two", &[Color::Green]);
    let combined = combined_commander_identity(&[c1, c2]);
    let legal_comp = sample_card("comp-ok", "Legal Comp", &[Color::White, Color::Green]);
    let bad_comp = sample_card("comp-bad", "Illegal Comp", &[Color::Black]);

    assert!(validate_companion_deck(&legal_comp, combined, COMMANDER_DECK_SIZE).is_ok());
    assert!(validate_companion_deck(&legal_comp, combined, 99).is_err());
    assert!(validate_companion_deck(&bad_comp, combined, COMMANDER_DECK_SIZE).is_err());
}

#[test]
fn monarch_initiative_undercity_and_goad_progress_and_cleanup_cleanly() {
    let (p0, p1, p2) = (PlayerId(0), PlayerId(1), PlayerId(2));

    // Monarch lifecycle.
    let mut monarch = RulesMonarchState::new();
    monarch.become_monarch(p0);
    assert!(monarch.should_draw_at_end_step(p0));
    assert!(!monarch.should_draw_at_end_step(p1));
    assert!(monarch.transfer_on_combat_damage(p1, p0));
    assert_eq!(monarch.current(), Some(p1));
    monarch.on_player_left_game(p1, Some(p2));
    assert_eq!(monarch.current(), Some(p2));

    // Initiative / Undercity lifecycle.
    let mut init = RulesInitiativeState::new();
    assert_eq!(
        init.take_initiative(p0),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert_eq!(
        init.steal_on_combat_damage(p1, p0),
        Some(RulesUndercityRoom::SecretEntrance)
    );
    assert_eq!(init.upkeep_venture(p1), Some(RulesUndercityRoom::Forge));
    assert_eq!(init.advance_room(p1), Some(RulesUndercityRoom::Arena));
    assert_eq!(init.advance_room(p1), Some(RulesUndercityRoom::Archives));
    assert_eq!(
        init.advance_room(p1),
        Some(RulesUndercityRoom::ThroneOfTheDeadThree)
    );
    assert_eq!(init.advance_room(p1), None);
    assert_eq!(init.completed_runs(p1), 1);
    init.on_player_left_game(p1, Some(p2));
    assert_eq!(init.holder(), Some(p2));

    // Goad lifecycle.
    let creature = ObjectId(77);
    let mut goad = RulesGoadTracker::new();
    goad.goad_creature(creature, p0);
    assert!(goad.is_goaded(creature));
    assert!(goad.is_goaded_by(creature, p0));
    assert_eq!(goad.legal_attack_targets(creature, &[p0, p2]), vec![p2]);
    // 1v1 fallback: only goader remains alive.
    assert_eq!(goad.legal_attack_targets(creature, &[p0]), vec![p0]);
    goad.clear_for_goader_turn_start(p0);
    assert!(!goad.is_goaded(creature));
}
