#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_arena_table_ux::{Board3dBudget, FullControlMode};
use ef_match_controller::{
    ClockTickOutcome, MatchCommand, MatchController, MatchFormatConfig, MatchPhase,
    PriorityClockRing, replay_transcript,
};
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckFormat, DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, PlayerId};

fn test_catalog() -> CardCatalogSnapshot {
    let basic = |id: &str, name: &str| CatalogCardEntry {
        id: CardDefId::new(id),
        name: name.to_owned(),
        set_code: "CORE".to_owned(),
        collector_number: Some("1".to_owned()),
        color_identity: ColorIdentity::EMPTY,
        colors: ColorIdentity::EMPTY,
        mana_value: 0,
        color_pips: BTreeMap::new(),
        rarity: Rarity::Common,
        type_line: format!("Basic Land - {name}"),
        oracle_text: format!("Add {name} mana."),
        path_tag: None,
        land_kind: LandKind::BasicLand,
        is_legendary: false,
        commander_legality: CommanderLegality::NotEligible,
    };

    CardCatalogSnapshot::new(vec![
        basic("plains", "Plains"),
        basic("mountain", "Mountain"),
        CatalogCardEntry {
            id: CardDefId::new("spark"),
            name: "Arc Spark".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("10".to_owned()),
            color_identity: ColorIdentity::from_color(Color::Red),
            colors: ColorIdentity::from_color(Color::Red),
            mana_value: 1,
            color_pips: BTreeMap::from([(Color::Red, 1)]),
            rarity: Rarity::Uncommon,
            type_line: "Instant".to_owned(),
            oracle_text: "Deal 3 damage to target.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: false,
            commander_legality: CommanderLegality::NotEligible,
        },
        CatalogCardEntry {
            id: CardDefId::new("cmdr"),
            name: "Astra, Star Conductor".to_owned(),
            set_code: "EF".to_owned(),
            collector_number: Some("1".to_owned()),
            color_identity: ColorIdentity::from_color(Color::White)
                .union(ColorIdentity::from_color(Color::Red)),
            colors: ColorIdentity::from_color(Color::White)
                .union(ColorIdentity::from_color(Color::Red)),
            mana_value: 4,
            color_pips: BTreeMap::from([(Color::White, 1), (Color::Red, 1)]),
            rarity: Rarity::Mythic,
            type_line: "Legendary Creature - Conductor".to_owned(),
            oracle_text: "Lead the fleet.".to_owned(),
            path_tag: None,
            land_kind: LandKind::NonLand,
            is_legendary: true,
            commander_legality: CommanderLegality::Single,
        },
    ])
}

fn commander_deck() -> DeckList {
    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Astra, Star Conductor"));
    deck.deck.push(DeckEntry::new(1, "Arc Spark"));
    deck.deck.push(DeckEntry::new(48, "Plains"));
    deck.deck.push(DeckEntry::new(50, "Mountain"));
    deck
}

fn make_4p_pod(seed: u64) -> MatchController {
    let seats = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut decks = BTreeMap::new();
    for &seat in &seats {
        let _ = decks.insert(seat, commander_deck());
    }
    let cfg = MatchFormatConfig {
        format: DeckFormat::Commander100,
        best_of: 1,
        free_first_mulligan: true,
        seat_order: seats,
        human_seats: vec![PlayerId(1)],
        budget_3d: Board3dBudget::default(),
    };
    MatchController::new(seed, cfg, decks, test_catalog()).expect("build 4p commander pod")
}

#[test]
fn match_controller_full_control_determinism_and_hidden_zone_isolation() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let mut a = make_4p_pod(2_026_085);
    let mut b = make_4p_pod(2_026_085);

    for ctrl in [&mut a, &mut b] {
        let _ = ctrl
            .submit_player_command(MatchCommand::ValidateDecks)
            .expect("validate decks");
        let winner = ctrl.coin_flip_winner().expect("coin flip winner");
        let _ = ctrl
            .submit_player_command(MatchCommand::ChoosePlayOrDraw {
                player: winner,
                go_first: true,
            })
            .expect("choose play");
        let _ = ctrl
            .submit_player_command(MatchCommand::SetFullControl {
                player: p1,
                mode: FullControlMode::PermanentCtrlShift,
            })
            .expect("p1 full control");
        let _ = ctrl
            .submit_player_command(MatchCommand::SetFullControl {
                player: p2,
                mode: FullControlMode::SingleTurnCtrl,
            })
            .expect("p2 single-turn ctrl");

        for seat in [p1, p2, p3, p4] {
            let _ = ctrl
                .submit_player_command(MatchCommand::MulliganDraw { player: seat })
                .expect("draw hand");
        }
        // Each viewer sees only their own mulligan hand; legal actions remain scoped to viewer.
        let snap1 = ctrl.snapshot_frame(p1);
        let snap2 = ctrl.snapshot_frame(p2);
        assert_eq!(snap1.viewer, p1);
        assert_eq!(snap2.viewer, p2);
        assert_eq!(snap1.mulligan_hand.len(), 7);
        assert_eq!(snap2.mulligan_hand.len(), 7);

        for seat in [p1, p2, p3, p4] {
            let _ = ctrl
                .submit_player_command(MatchCommand::KeepHand {
                    player: seat,
                    bottom_indices: Vec::new(),
                })
                .expect("keep hand");
        }
        assert_eq!(ctrl.phase(), MatchPhase::ActiveGame);
    }

    assert_eq!(
        a.phase_strip(p1).expect("p1 strip").full_control,
        FullControlMode::PermanentCtrlShift
    );
    assert_eq!(
        a.phase_strip(p2).expect("p2 strip").full_control,
        FullControlMode::SingleTurnCtrl
    );
    assert_eq!(
        a.phase_strip(p3).expect("p3 strip").full_control,
        FullControlMode::Off
    );

    assert_eq!(
        a.state_digest().expect("state digest a"),
        b.state_digest().expect("state digest b")
    );
    for seat in [p1, p2, p3, p4] {
        assert_eq!(
            a.frame_digest(seat).expect("frame digest a"),
            b.frame_digest(seat).expect("frame digest b")
        );
    }

    let verified = replay_transcript(&a.transcript()).expect("replay verifies");
    assert_eq!(
        verified.state_digest,
        a.state_digest().expect("final digest")
    );
}

#[test]
fn priority_clock_ring_auto_passes_timed_out_seat_and_preserves_others() {
    let mut ring = PriorityClockRing::new(4, 30).expect("valid 4-seat ring");
    assert_eq!(ring.priority_holder(), 0);
    let outcome = ring.tick_priority_clock(0, 30).expect("timeout tick");
    assert!(matches!(
        outcome,
        ClockTickOutcome::TimedOutAutoPass {
            seat: 0,
            strikes: 1,
            forfeited: false,
        }
    ));
    assert_eq!(ring.priority_holder(), 1);
    assert!(ring.seat_clock(0).expect("clock 0").is_time_conserved());
    assert!(!ring.seat_clock(1).expect("clock 1").timed_out);
}
