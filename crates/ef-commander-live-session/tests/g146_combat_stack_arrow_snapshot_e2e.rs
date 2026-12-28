#![forbid(unsafe_code)]
//! E2E tests verifying 4-player `CommanderLiveSession` combat and stack snapshot
//! invariants across empty-combat/stack starts, declared attackers/blockers, and
//! targeted stack items (`Permanent`, `Player`, `StackItem`), plus strict cross-seat
//! hidden-zone redaction.

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase,
};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, BlockerDeclaration, CardDefId, CardKind,
    Color, ColorIdentity, CombatStep, CommanderStatus, ManaCost, ObjectId, ObjectMetadata, Phase,
    PlayerId, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};

fn four_human_seats() -> Vec<SeatConfig> {
    vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Alice".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Bob".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Cara".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Drew".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::PenaconyReverie,
        },
    ]
}

fn keep_all_seats(session: &mut CommanderLiveSession) {
    for seat in session.seat_ids() {
        session
            .submit_command(
                seat,
                ClientCommand::KeepHand {
                    bottom_card_ids: Vec::new(),
                },
            )
            .expect("initial keep succeeds");
    }
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_eq!(session.phase(), Phase::PrecombatMain);
}

fn add_creature(
    session: &mut CommanderLiveSession,
    id: u64,
    owner: PlayerId,
    name: &str,
    pt: (i32, i32),
) -> ObjectId {
    let oid = ObjectId(id);
    let meta = ObjectMetadata {
        object_id: oid,
        card_def_id: CardDefId::new(format!("g146_crea_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some(pt),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    };
    session
        .engine_mut()
        .register_card_in_zone(meta, ZoneKind::Battlefield, None);
    oid
}

fn add_instant_in_hand(
    session: &mut CommanderLiveSession,
    id: u64,
    owner: PlayerId,
    name: &str,
    target_requirement: TargetRequirement,
    spell_effect: AbilityEffectKind,
) -> ObjectId {
    let oid = ObjectId(id);
    let meta = ObjectMetadata {
        object_id: oid,
        card_def_id: CardDefId::new(format!("g146_inst_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement,
        spell_effect: Some(spell_effect),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Instant".to_owned()],
        color_identity: ColorIdentity::from_color(Color::Blue),
    };
    session
        .engine_mut()
        .register_card_in_zone(meta, ZoneKind::Hand, Some(owner));
    oid
}

fn pass_round(session: &mut CommanderLiveSession) {
    let count = session.engine().state.game.turn_order.apnap_order().len();
    for _ in 0..count {
        if session.is_game_over() {
            return;
        }
        let holder = session.priority_player().expect("priority exists");
        session
            .submit_command(holder, ClientCommand::PassPriority)
            .expect("pass priority succeeds");
    }
}

fn assert_hidden_zone_isolation(snapshots: &[RedactedTableSnapshot; 4]) {
    let hands: Vec<BTreeSet<u64>> = snapshots
        .iter()
        .map(|s| s.viewer_hand.iter().map(|c| c.object_id.0).collect())
        .collect();
    for i in 0..4 {
        assert!(!hands[i].is_empty(), "seat {i} hand must be non-empty");
        for j in (i + 1)..4 {
            assert!(
                hands[i].is_disjoint(&hands[j]),
                "seats {i} and {j} share hidden hand object IDs"
            );
        }
    }

    for (viewer_idx, snap) in snapshots.iter().enumerate() {
        let mut public_ids = BTreeSet::new();
        for card in &snap.exile_zone {
            public_ids.insert(card.object_id.0);
        }
        for seat in &snap.seats {
            for card in seat
                .battlefield
                .iter()
                .chain(seat.graveyard.iter())
                .chain(seat.command_zone.iter())
            {
                public_ids.insert(card.object_id.0);
            }
        }
        for (owner_idx, owner_hand) in hands.iter().enumerate() {
            assert!(
                owner_hand.is_disjoint(&public_ids),
                "viewer {viewer_idx} public zones leaked seat {owner_idx} hand IDs"
            );
        }
        assert_eq!(snap.replay_digest, snapshots[0].replay_digest);
    }
}

#[test]
fn empty_combat_and_stack_start_and_live_combat_stack_targets_preserve_privacy() {
    let cfg = SessionConfig::new(202684, four_human_seats());
    let mut session = CommanderLiveSession::new(cfg).expect("session creates");
    keep_all_seats(&mut session);

    let seats = session.seat_ids();
    let [p1, p2, p3, p4] = [seats[0], seats[1], seats[2], seats[3]];

    // Fresh match has empty combat and empty stack across all 4 redacted views.
    let initial_snaps: [RedactedTableSnapshot; 4] = [
        session.snapshot_for(p1).expect("p1 snap"),
        session.snapshot_for(p2).expect("p2 snap"),
        session.snapshot_for(p3).expect("p3 snap"),
        session.snapshot_for(p4).expect("p4 snap"),
    ];
    for snap in &initial_snaps {
        assert!(snap.stack_top_to_bottom.is_empty());
        assert!(snap.combat.attackers.is_empty());
        assert!(snap.combat.blockers.is_empty());
    }
    assert_hidden_zone_isolation(&initial_snaps);

    // Populate battlefield and hands with targeted instants covering Permanent, Player, StackItem.
    let atk_obj = add_creature(&mut session, 900_001, p1, "Solar Lancer", (3, 3));
    let blk_obj = add_creature(&mut session, 900_002, p2, "Shield Warden", (2, 4));
    let perm_spell = add_instant_in_hand(
        &mut session,
        900_010,
        p1,
        "Shatter Bolt",
        TargetRequirement::AnyPermanent,
        AbilityEffectKind::DealDamage(2),
    );
    let player_spell = add_instant_in_hand(
        &mut session,
        900_011,
        p2,
        "Star Flare",
        TargetRequirement::AnyPlayer,
        AbilityEffectKind::DealDamage(3),
    );
    let stack_spell = add_instant_in_hand(
        &mut session,
        900_012,
        p3,
        "Null Echo",
        TargetRequirement::StackItem,
        AbilityEffectKind::Custom("counter".to_owned()),
    );

    // Advance to DeclareAttackers and declare P1 attacker -> P2.
    pass_round(&mut session);
    pass_round(&mut session);
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareAttackers));
    session
        .submit_command(
            p1,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: atk_obj,
                    defender: p2,
                }],
            },
        )
        .expect("declare attackers succeeds");

    // Advance to DeclareBlockers and declare P2 blocker -> P1 attacker.
    pass_round(&mut session);
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareBlockers));
    session
        .submit_command(
            p2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: blk_obj,
                    attacker: atk_obj,
                }],
            },
        )
        .expect("declare blockers succeeds");

    // Cast 3 targeted instants onto the stack in priority order: Permanent, Player, StackItem.
    session
        .submit_command(
            p1,
            ClientCommand::CastSpell {
                object_id: perm_spell,
                targets: vec![ActionTarget::Permanent(atk_obj)],
            },
        )
        .expect("cast permanent-targeted spell");
    session
        .submit_command(p1, ClientCommand::PassPriority)
        .expect("p1 passes priority");
    session
        .submit_command(
            p2,
            ClientCommand::CastSpell {
                object_id: player_spell,
                targets: vec![ActionTarget::Player(p3)],
            },
        )
        .expect("cast player-targeted spell");
    session
        .submit_command(p2, ClientCommand::PassPriority)
        .expect("p2 passes priority");
    session
        .submit_command(
            p3,
            ClientCommand::CastSpell {
                object_id: stack_spell,
                targets: vec![ActionTarget::StackItem(0)],
            },
        )
        .expect("cast stack-item-targeted spell");

    let active_snaps: [RedactedTableSnapshot; 4] = [
        session.snapshot_for(p1).expect("p1 active snap"),
        session.snapshot_for(p2).expect("p2 active snap"),
        session.snapshot_for(p3).expect("p3 active snap"),
        session.snapshot_for(p4).expect("p4 active snap"),
    ];
    for snap in &active_snaps {
        assert_eq!(snap.combat.attackers.len(), 1);
        assert_eq!(snap.combat.attackers[0].attacker, atk_obj);
        assert_eq!(snap.combat.attackers[0].defender, p2);
        assert_eq!(snap.combat.blockers.len(), 1);
        assert_eq!(snap.combat.blockers[0].blocker, blk_obj);
        assert_eq!(snap.combat.blockers[0].attacker, atk_obj);
        assert_eq!(snap.stack_top_to_bottom.len(), 3);
        assert_eq!(
            snap.stack_top_to_bottom[0].targets,
            vec![ActionTarget::StackItem(0)]
        );
        assert_eq!(
            snap.stack_top_to_bottom[1].targets,
            vec![ActionTarget::Player(p3)]
        );
        assert_eq!(
            snap.stack_top_to_bottom[2].targets,
            vec![ActionTarget::Permanent(atk_obj)]
        );
    }
    assert_hidden_zone_isolation(&active_snaps);
}
