//! Integration tests for `ef-commander-live-session`.

use std::collections::BTreeSet;

use ef_commander_live_session::{
    ClientCommand, CommandRejectReason, CommanderLiveSession, DeckId, OPENING_HAND_SIZE,
    SeatConfig, SeatRole, SessionConfig, SessionError, SessionPhase, all_starter_decks,
    run_commander_live_session_showcase, run_commander_live_session_showcase_json,
};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, BlockerDeclaration, COMMANDER_DECK_SIZE,
    CardKind, Color, CombatStep, CommanderStatus, KeywordAbility, ManaCost, ManaSymbol, ManaUnit,
    ObjectId, ObjectMetadata, Phase, PlayerId, PlayerStatus, SpellTiming, SummoningSickness,
    TapState, TargetRequirement, ZoneKind, validate_commander_deck,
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
            .expect("initial keep should succeed");
    }
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_eq!(session.phase(), Phase::PrecombatMain);
}

fn zone_ids(
    session: &CommanderLiveSession,
    kind: ZoneKind,
    owner: Option<PlayerId>,
) -> Vec<ObjectId> {
    session
        .engine()
        .state
        .game
        .zones
        .values()
        .find(|z| z.kind() == kind && z.owner() == owner)
        .map(|z| z.objects().to_vec())
        .unwrap_or_default()
}

fn commander_id_for(session: &CommanderLiveSession, player: PlayerId) -> ObjectId {
    session
        .engine()
        .state
        .objects
        .iter()
        .find(|(_, m)| m.owner == player && m.commander_status == CommanderStatus::Commander)
        .map(|(&id, _)| id)
        .expect("player must have a commander")
}

fn add_untapped_land(
    session: &mut CommanderLiveSession,
    id: u64,
    owner: PlayerId,
    colors: Vec<Color>,
) -> ObjectId {
    let oid = ObjectId(id);
    let meta = ObjectMetadata {
        object_id: oid,
        card_def_id: ef_mtg_rules::CardDefId::new(format!("test_land_{id}")),
        name: format!("Test Land {id}"),
        owner,
        controller: owner,
        kind: CardKind::Land,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: colors,
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Land".to_owned()],
        color_identity: ef_mtg_rules::ColorIdentity::EMPTY,
    };
    session
        .engine_mut()
        .register_card_in_zone(meta, ZoneKind::Battlefield, None);
    oid
}

fn add_test_instant_in_hand(
    session: &mut CommanderLiveSession,
    id: u64,
    owner: PlayerId,
    name: &str,
    cost: ManaCost,
    target_req: TargetRequirement,
    effect: AbilityEffectKind,
) -> ObjectId {
    let oid = ObjectId(id);
    let meta = ObjectMetadata {
        object_id: oid,
        card_def_id: ef_mtg_rules::CardDefId::new(format!("test_inst_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
        mana_cost: cost,
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: target_req,
        spell_effect: Some(effect),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Instant".to_owned()],
        color_identity: ef_mtg_rules::ColorIdentity::EMPTY,
    };
    session
        .engine_mut()
        .register_card_in_zone(meta, ZoneKind::Hand, Some(owner));
    oid
}

fn add_test_creature_on_battlefield(
    session: &mut CommanderLiveSession,
    id: u64,
    owner: PlayerId,
    name: &str,
    pt: (i32, i32),
    keywords: &[KeywordAbility],
    commander_status: CommanderStatus,
) -> ObjectId {
    let oid = ObjectId(id);
    let meta = ObjectMetadata {
        object_id: oid,
        card_def_id: ef_mtg_rules::CardDefId::new(format!("test_crea_{id}")),
        name: name.to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some(pt),
        keywords: keywords.iter().copied().collect(),
        commander_status,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity: ef_mtg_rules::ColorIdentity::EMPTY,
    };
    session
        .engine_mut()
        .register_card_in_zone(meta, ZoneKind::Battlefield, None);
    oid
}

fn pass_round(session: &mut CommanderLiveSession) {
    let count = session.engine().state.game.turn_order.apnap_order().len();
    for _ in 0..count {
        if session.is_game_over() {
            return;
        }
        let holder = session.priority_player().expect("priority must exist");
        session
            .submit_command(holder, ClientCommand::PassPriority)
            .expect("pass priority must succeed");
    }
}

#[test]
fn all_four_starter_decks_pass_validate_commander_deck() {
    let decks = all_starter_decks();
    assert_eq!(decks.len(), 4);
    let mut commander_names = BTreeSet::new();
    for deck in &decks {
        assert_eq!(deck.total_cards(), COMMANDER_DECK_SIZE);
        assert_eq!(deck.main_deck.len(), 99);
        assert!(
            commander_names.insert(deck.commander_name.clone()),
            "duplicate commander name"
        );
        let spec = deck.to_commander_deck_spec();
        validate_commander_deck(&spec)
            .unwrap_or_else(|err| panic!("deck {} failed validation: {err}", deck.name));
    }
}

#[test]
fn session_rejects_invalid_seat_counts_and_duplicates() {
    let one = vec![SeatConfig {
        seat: PlayerId(1),
        display_name: "Solo".to_owned(),
        role: SeatRole::Human,
        deck: DeckId::AstralExpress,
    }];
    assert!(matches!(
        CommanderLiveSession::new(SessionConfig::new(1, one)),
        Err(SessionError::InvalidSeatCount { count: 1 })
    ));

    let mut five = four_human_seats();
    five.push(SeatConfig {
        seat: PlayerId(5),
        display_name: "Fifth".to_owned(),
        role: SeatRole::Human,
        deck: DeckId::AstralExpress,
    });
    assert!(matches!(
        CommanderLiveSession::new(SessionConfig::new(1, five)),
        Err(SessionError::InvalidSeatCount { count: 5 })
    ));

    let dup = vec![
        SeatConfig {
            seat: PlayerId(7),
            display_name: "A".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(7),
            display_name: "B".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::BelobogCitadel,
        },
    ];
    assert!(matches!(
        CommanderLiveSession::new(SessionConfig::new(1, dup)),
        Err(SessionError::DuplicateSeat {
            player: PlayerId(7)
        })
    ));
}

#[test]
fn session_initializes_two_three_and_four_player_tables() {
    for count in [2usize, 3, 4] {
        let seats: Vec<SeatConfig> = four_human_seats().into_iter().take(count).collect();
        let session = CommanderLiveSession::new(SessionConfig::new(42, seats))
            .expect("valid seat count must initialize");
        assert_eq!(session.session_phase(), SessionPhase::Mulligan);
        assert_eq!(session.seat_ids().len(), count);
        for pid in session.seat_ids() {
            assert_eq!(session.engine().state.game.players[&pid].life, 40);
            assert_eq!(
                zone_ids(&session, ZoneKind::Hand, Some(pid)).len(),
                OPENING_HAND_SIZE
            );
            assert_eq!(zone_ids(&session, ZoneKind::Library, Some(pid)).len(), 92);
        }
        assert_eq!(zone_ids(&session, ZoneKind::Command, None).len(), count);
    }
}

#[test]
fn london_mulligan_free_first_then_bottom_n_cards() {
    let mut session = CommanderLiveSession::new(SessionConfig::new(101, four_human_seats()))
        .expect("init must succeed");
    let p1 = PlayerId(1);

    // First Commander mulligan is free (still draw 7, bottom 0).
    let out1 = session
        .submit_command(p1, ClientCommand::Mulligan)
        .expect("free mulligan must succeed");
    assert!(out1.summary.contains("free"));
    assert_eq!(
        session.mulligan_state(p1).unwrap().awaiting_bottom_count(),
        0
    );
    assert_eq!(zone_ids(&session, ZoneKind::Hand, Some(p1)).len(), 7);
    assert_eq!(zone_ids(&session, ZoneKind::Library, Some(p1)).len(), 92);

    // Second mulligan requires bottoming 1 card.
    session
        .submit_command(p1, ClientCommand::Mulligan)
        .expect("second mulligan must succeed");
    assert_eq!(
        session.mulligan_state(p1).unwrap().awaiting_bottom_count(),
        1
    );

    // Third mulligan requires bottoming 2 cards.
    session
        .submit_command(p1, ClientCommand::Mulligan)
        .expect("third mulligan must succeed");
    assert_eq!(
        session.mulligan_state(p1).unwrap().awaiting_bottom_count(),
        2
    );

    let hand = zone_ids(&session, ZoneKind::Hand, Some(p1));
    let bottom_pick = vec![hand[0], hand[1]];
    session
        .submit_command(
            p1,
            ClientCommand::KeepHand {
                bottom_card_ids: bottom_pick.clone(),
            },
        )
        .expect("valid keep with 2 bottomed cards must succeed");

    assert_eq!(zone_ids(&session, ZoneKind::Hand, Some(p1)).len(), 5);
    let lib = zone_ids(&session, ZoneKind::Library, Some(p1));
    assert_eq!(lib.len(), 94);
    // Bottom of library is index 0; last pushed bottom card sits at index 0.
    assert_eq!(lib[0], bottom_pick[1]);
    assert_eq!(lib[1], bottom_pick[0]);
}

#[test]
fn london_mulligan_rejects_bad_bottom_selection_and_double_keep() {
    let mut session = CommanderLiveSession::new(SessionConfig::new(202, four_human_seats()))
        .expect("init must succeed");
    let p1 = PlayerId(1);
    session.submit_command(p1, ClientCommand::Mulligan).unwrap(); // free
    session.submit_command(p1, ClientCommand::Mulligan).unwrap(); // paid (need 1)

    // Wrong count (0 instead of 1).
    let err = session
        .submit_command(
            p1,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap_err();
    assert!(matches!(
        err,
        CommandRejectReason::InvalidMulliganBottomSelection {
            expected: 1,
            actual: 0
        }
    ));

    // Card not in hand.
    let err = session
        .submit_command(
            p1,
            ClientCommand::KeepHand {
                bottom_card_ids: vec![ObjectId(999_999)],
            },
        )
        .unwrap_err();
    assert!(matches!(
        err,
        CommandRejectReason::InvalidMulliganBottomSelection {
            expected: 1,
            actual: 0
        }
    ));

    // Valid keep followed by duplicate keep fails cleanly.
    let hand = zone_ids(&session, ZoneKind::Hand, Some(p1));
    session
        .submit_command(
            p1,
            ClientCommand::KeepHand {
                bottom_card_ids: vec![hand[0]],
            },
        )
        .unwrap();
    let err = session
        .submit_command(
            p1,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap_err();
    assert_eq!(err, CommandRejectReason::AlreadyKeptHand);
}

#[test]
fn mulligan_concede_starts_active_game_when_remaining_seats_kept() {
    let seats: Vec<SeatConfig> = four_human_seats().into_iter().take(3).collect();
    let mut session = CommanderLiveSession::new(SessionConfig::new(7, seats)).unwrap();
    session
        .submit_command(
            PlayerId(1),
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    session
        .submit_command(
            PlayerId(2),
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    assert_eq!(session.session_phase(), SessionPhase::Mulligan);
    session
        .submit_command(PlayerId(3), ClientCommand::Concede)
        .unwrap();
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_eq!(session.phase(), Phase::PrecombatMain);
}

#[test]
fn land_drop_limit_enforced_with_clear_toast() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(11, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);

    let l1 = ObjectId(700_001);
    let l2 = ObjectId(700_002);
    for id in [l1, l2] {
        let meta = ObjectMetadata {
            object_id: id,
            card_def_id: ef_mtg_rules::CardDefId::new(format!("plains_{}", id.0)),
            name: "Plains".to_owned(),
            owner: p1,
            controller: p1,
            kind: CardKind::Land,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::default(),
            mana_production: vec![Color::White],
            power_toughness: None,
            keywords: BTreeSet::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            abilities: Vec::new(),
            summoning_sickness: SummoningSickness::Ready,
            types: vec!["Basic".to_owned(), "Land".to_owned()],
            color_identity: ef_mtg_rules::ColorIdentity::from_color(Color::White),
        };
        session
            .engine_mut()
            .register_card_in_zone(meta, ZoneKind::Hand, Some(p1));
    }

    session
        .submit_command(p1, ClientCommand::PlayLand { object_id: l1 })
        .expect("first land drop must succeed");
    let err = session
        .submit_command(p1, ClientCommand::PlayLand { object_id: l2 })
        .expect_err("second land drop must fail");
    assert_eq!(err.cr_rule_ref(), "CR 305.2");
    assert!(err.message().to_lowercase().contains("already played"));
}

#[test]
fn tap_for_mana_and_auto_tap_and_cast_atomic_failure() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(12, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);

    let l1 = add_untapped_land(&mut session, 710_001, p1, vec![Color::Blue]);
    let spell = add_test_instant_in_hand(
        &mut session,
        710_002,
        p1,
        "Starlight Bolt",
        ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ]),
        TargetRequirement::Opponent,
        AbilityEffectKind::DealDamage(4),
    );

    // Only 1 land available for {1}{U}: AutoTapAndCast must fail atomically WITHOUT tapping l1.
    let err = session
        .submit_command(
            p1,
            ClientCommand::AutoTapAndCast {
                object_id: spell,
                targets: vec![ActionTarget::Player(PlayerId(2))],
                from_command_zone: false,
            },
        )
        .unwrap_err();
    assert_eq!(err.cr_rule_ref(), "CR 601.2f");
    assert_eq!(
        session.engine().state.game.permanents[&l1].tapped_state,
        TapState::Untapped
    );

    // Adding a second land makes AutoTapAndCast succeed!
    let _l2 = add_untapped_land(&mut session, 710_003, p1, vec![Color::White]);
    session
        .submit_command(
            p1,
            ClientCommand::AutoTapAndCast {
                object_id: spell,
                targets: vec![ActionTarget::Player(PlayerId(2))],
                from_command_zone: false,
            },
        )
        .expect("auto tap and cast must succeed with 2 lands");
    assert_eq!(session.engine().state.game.stack.len(), 1);
}

#[test]
fn wrong_priority_rejected_with_cr_117_toast() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(13, four_human_seats())).unwrap();
    keep_all_seats(&mut session);

    let err = session
        .submit_command(PlayerId(2), ClientCommand::PassPriority)
        .unwrap_err();
    assert_eq!(err.cr_rule_ref(), "CR 117.1");
    assert!(
        err.message()
            .to_lowercase()
            .contains("not your turn to act")
    );
}

#[test]
fn commander_cast_replacement_and_plus_two_tax_enforced() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(14, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let cmd = commander_id_for(&session, p1);

    // Himeko costs {2}{W}{U}. Give 4 lands and cast her first time.
    for (id, color) in [
        (720_001, Color::White),
        (720_002, Color::Blue),
        (720_003, Color::White),
        (720_004, Color::Blue),
    ] {
        let _ = add_untapped_land(&mut session, id, p1, vec![color]);
    }
    session
        .submit_command(
            p1,
            ClientCommand::AutoTapAndCast {
                object_id: cmd,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .expect("first commander cast must succeed");

    // Resolve Himeko onto battlefield via APNAP passes.
    pass_round(&mut session);
    assert!(session.engine().state.game.permanents.contains_key(&cmd));
    assert_eq!(
        session
            .engine()
            .state
            .game
            .commander_tracker
            .commander_tax(cmd),
        2
    );

    // Destroy Himeko using an instant removal spell; she redirects to Command Zone (CR 903.9a).
    let doom = add_test_instant_in_hand(
        &mut session,
        720_010,
        p2,
        "Shatter Command",
        ManaCost::new(vec![ManaSymbol::Generic(1)]),
        TargetRequirement::Creature,
        AbilityEffectKind::DestroyTarget,
    );
    let _ = add_untapped_land(&mut session, 720_011, p2, vec![Color::White]);
    session
        .submit_command(p1, ClientCommand::PassPriority)
        .unwrap();
    session
        .submit_command(
            p2,
            ClientCommand::AutoTapAndCast {
                object_id: doom,
                targets: vec![ActionTarget::Permanent(cmd)],
                from_command_zone: false,
            },
        )
        .unwrap();
    pass_round(&mut session);
    assert!(!session.engine().state.game.permanents.contains_key(&cmd));
    assert!(zone_ids(&session, ZoneKind::Command, None).contains(&cmd));

    // Re-casting with only base cost {2}{W}{U} MUST fail with CR 903.8 CommanderTaxRequired.
    for id in [720_001, 720_002, 720_003, 720_004] {
        if let Some(perm) = session
            .engine_mut()
            .state
            .game
            .permanents
            .get_mut(&ObjectId(id))
        {
            perm.tapped_state = TapState::Untapped;
        }
    }
    let err = session
        .submit_command(
            p1,
            ClientCommand::AutoTapAndCast {
                object_id: cmd,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .unwrap_err();
    assert_eq!(err.cr_rule_ref(), "CR 903.8");
    assert!(err.message().contains("+2"));

    // Add 2 more lands (total 6 mana) and re-cast succeeds with tax escalating to +4!
    let _ = add_untapped_land(&mut session, 720_005, p1, vec![Color::White]);
    let _ = add_untapped_land(&mut session, 720_006, p1, vec![Color::Blue]);
    session
        .submit_command(
            p1,
            ClientCommand::AutoTapAndCast {
                object_id: cmd,
                targets: Vec::new(),
                from_command_zone: true,
            },
        )
        .expect("re-cast with commander tax paid must succeed");
    assert_eq!(
        session
            .engine()
            .state
            .game
            .commander_tracker
            .commander_tax(cmd),
        4
    );
}

#[test]
fn apnap_priority_and_lifo_stack_resolution_order() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(15, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let bolt1 = add_test_instant_in_hand(
        &mut session,
        730_001,
        p1,
        "First Bolt",
        ManaCost::new(vec![ManaSymbol::Colored(Color::Blue)]),
        TargetRequirement::Opponent,
        AbilityEffectKind::DealDamage(3),
    );
    let heal2 = add_test_instant_in_hand(
        &mut session,
        730_002,
        p2,
        "Emergency Mend",
        ManaCost::new(vec![ManaSymbol::Colored(Color::White)]),
        TargetRequirement::None,
        AbilityEffectKind::GainLife(5),
    );
    session
        .engine_mut()
        .state
        .game
        .players
        .get_mut(&p1)
        .unwrap()
        .mana_pool
        .add(ManaUnit::Colored(Color::Blue), 1);
    session
        .engine_mut()
        .state
        .game
        .players
        .get_mut(&p2)
        .unwrap()
        .mana_pool
        .add(ManaUnit::Colored(Color::White), 1);

    // P1 casts First Bolt targeting P3.
    session
        .submit_command(
            p1,
            ClientCommand::CastSpell {
                object_id: bolt1,
                targets: vec![ActionTarget::Player(p3)],
            },
        )
        .unwrap();
    // P1 passes priority -> P2 receives it.
    session
        .submit_command(p1, ClientCommand::PassPriority)
        .unwrap();
    assert_eq!(session.priority_player(), Some(p2));

    // P2 responds with Emergency Mend (goes on TOP of stack).
    session
        .submit_command(
            p2,
            ClientCommand::CastSpell {
                object_id: heal2,
                targets: Vec::new(),
            },
        )
        .unwrap();

    let snap = session.snapshot_for(p1).unwrap();
    assert_eq!(snap.stack_top_to_bottom.len(), 2);
    assert_eq!(snap.stack_top_to_bottom[0].name, "Emergency Mend");
    assert_eq!(snap.stack_top_to_bottom[1].name, "First Bolt");

    // Full APNAP round resolves Emergency Mend FIRST (P2 gains 5 -> 45, P3 still 40!).
    pass_round(&mut session);
    assert_eq!(session.engine().state.game.players[&p2].life, 45);
    assert_eq!(session.engine().state.game.players[&p3].life, 40);
    assert_eq!(session.engine().state.game.stack.len(), 1);

    // Second APNAP round resolves First Bolt (P3 takes 3 -> 37).
    pass_round(&mut session);
    assert_eq!(session.engine().state.game.players[&p3].life, 37);
    assert!(session.engine().state.game.stack.is_empty());
}

#[test]
fn multi_opponent_combat_flying_and_menace_blocking_rules() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(16, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    let flyer = add_test_creature_on_battlefield(
        &mut session,
        740_001,
        p1,
        "Sky Lancer",
        (3, 3),
        &[KeywordAbility::Flying],
        CommanderStatus::Standard,
    );
    let menace = add_test_creature_on_battlefield(
        &mut session,
        740_002,
        p1,
        "Dread Duo",
        (4, 3),
        &[KeywordAbility::Menace],
        CommanderStatus::Standard,
    );
    let ground_p2 = add_test_creature_on_battlefield(
        &mut session,
        740_003,
        p2,
        "Ground Squire",
        (2, 2),
        &[],
        CommanderStatus::Standard,
    );
    let guard_p3 = add_test_creature_on_battlefield(
        &mut session,
        740_004,
        p3,
        "Solo Guard",
        (2, 2),
        &[],
        CommanderStatus::Standard,
    );
    let reach_p2 = add_test_creature_on_battlefield(
        &mut session,
        740_005,
        p2,
        "Tower Archer",
        (2, 4),
        &[KeywordAbility::Reach],
        CommanderStatus::Standard,
    );

    // Advance PrecombatMain -> BeginningOfCombat -> DeclareAttackers.
    pass_round(&mut session);
    pass_round(&mut session);
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareAttackers));

    // P1 attacks P2 with flyer AND P3 with menace simultaneously.
    session
        .submit_command(
            p1,
            ClientCommand::DeclareAttackers {
                declarations: vec![
                    AttackerDeclaration {
                        attacker: flyer,
                        defender: p2,
                    },
                    AttackerDeclaration {
                        attacker: menace,
                        defender: p3,
                    },
                ],
            },
        )
        .unwrap();

    // Advance to DeclareBlockers.
    pass_round(&mut session);
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareBlockers));
    assert_eq!(session.awaiting_blockers_from(), vec![p2, p3]);

    // Ground creature cannot block flyer (CR 509.1b).
    let err = session
        .submit_command(
            p2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: ground_p2,
                    attacker: flyer,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(err.cr_rule_ref(), "CR 509.1b");

    // Solo guard cannot block menace (CR 702.111b).
    let err = session
        .submit_command(
            p3,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: guard_p3,
                    attacker: menace,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(err.cr_rule_ref(), "CR 702.111b");

    // Reach creature CAN block flyer!
    session
        .submit_command(
            p2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: reach_p2,
                    attacker: flyer,
                }],
            },
        )
        .unwrap();

    // Advance to CombatDamage: flyer is blocked (P2 stays at 40), menace hits P3 (36).
    pass_round(&mut session);
    assert_eq!(session.engine().state.game.players[&p2].life, 40);
    assert_eq!(session.engine().state.game.players[&p3].life, 36);
}

#[test]
fn twenty_one_commander_damage_is_lethal_sba() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(17, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let cmd = add_test_creature_on_battlefield(
        &mut session,
        750_001,
        p1,
        "Lethal Avatar",
        (21, 5),
        &[],
        CommanderStatus::Commander,
    );

    // Advance to DeclareAttackers.
    pass_round(&mut session);
    pass_round(&mut session);
    session
        .submit_command(
            p1,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: cmd,
                    defender: p2,
                }],
            },
        )
        .unwrap();
    // To DeclareBlockers, then CombatDamage.
    pass_round(&mut session);
    pass_round(&mut session);

    // P2 still has 19 life, yet MUST lose to 21 commander combat damage (CR 903.10a)!
    assert_eq!(session.engine().state.game.players[&p2].life, 19);
    assert!(matches!(
        session.engine().state.game.players[&p2].status,
        PlayerStatus::Lost(ef_mtg_rules::LossReason::LethalCommanderDamage(c)) if c == cmd
    ));

    let snap = session.snapshot_for(p1).unwrap();
    assert_eq!(
        snap.commander_damage_matrix
            .get(&format!("{}:{}", p2.0, cmd.0)),
        Some(&21)
    );
}

#[test]
fn poison_and_zero_life_eliminate_players_via_sba() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(18, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);

    session
        .engine_mut()
        .state
        .game
        .players
        .get_mut(&p2)
        .unwrap()
        .poison_counters = 10;
    session
        .engine_mut()
        .state
        .game
        .players
        .get_mut(&p3)
        .unwrap()
        .life = 0;

    session
        .submit_command(PlayerId(1), ClientCommand::PassPriority)
        .unwrap();

    assert_eq!(
        session.engine().state.game.players[&p2].status,
        PlayerStatus::Lost(ef_mtg_rules::LossReason::LethalPoison)
    );
    assert_eq!(
        session.engine().state.game.players[&p3].status,
        PlayerStatus::Lost(ef_mtg_rules::LossReason::ZeroOrLessLife)
    );
}

#[test]
fn concede_ends_match_and_blocks_further_game_commands() {
    let seats: Vec<SeatConfig> = four_human_seats().into_iter().take(2).collect();
    let mut session = CommanderLiveSession::new(SessionConfig::new(19, seats)).unwrap();
    keep_all_seats(&mut session);

    let out = session
        .submit_command(PlayerId(2), ClientCommand::Concede)
        .unwrap();
    assert_eq!(out.winner, Some(PlayerId(1)));
    assert_eq!(
        session.session_phase(),
        SessionPhase::GameOver {
            winner: Some(PlayerId(1))
        }
    );

    let err = session
        .submit_command(PlayerId(1), ClientCommand::PassPriority)
        .unwrap_err();
    assert_eq!(err, CommandRejectReason::GameAlreadyOver);
}

fn collect_json_object_ids(value: &serde_json::Value, out: &mut BTreeSet<u64>) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                if matches!(
                    k.as_str(),
                    "object_id" | "source_object_id" | "stack_item_id"
                ) && let Some(id) = v.as_u64()
                {
                    let _ = out.insert(id);
                }
                collect_json_object_ids(v, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_json_object_ids(item, out);
            }
        }
        _ => {}
    }
}

#[test]
fn strict_redaction_never_leaks_opponent_hands_or_library_order() {
    let session = CommanderLiveSession::new(SessionConfig::new(999, four_human_seats())).unwrap();
    let seat_ids = session.seat_ids();

    for &viewer in &seat_ids {
        let snap = session.snapshot_for(viewer).unwrap();
        let value = serde_json::to_value(&snap).unwrap();
        let mut exposed_ids = BTreeSet::new();
        collect_json_object_ids(&value, &mut exposed_ids);

        // Viewer sees exactly their own hand cards.
        let own_hand: BTreeSet<ObjectId> = zone_ids(&session, ZoneKind::Hand, Some(viewer))
            .into_iter()
            .collect();
        let snap_hand: BTreeSet<ObjectId> = snap.viewer_hand.iter().map(|c| c.object_id).collect();
        assert_eq!(own_hand, snap_hand);

        // ZERO opponent hand card IDs may appear anywhere in viewer_hand or serialized JSON!
        for &other in &seat_ids {
            if other == viewer {
                continue;
            }
            for opp_card in zone_ids(&session, ZoneKind::Hand, Some(other)) {
                assert!(
                    !snap.viewer_hand.iter().any(|c| c.object_id == opp_card),
                    "viewer {viewer} saw opponent {other}'s hand card {opp_card}"
                );
                assert!(
                    !exposed_ids.contains(&opp_card.0),
                    "serialized snapshot for {viewer} leaked opponent card {opp_card}"
                );
            }
        }

        // ZERO library card IDs (even viewer's own) may appear anywhere in the snapshot!
        for &owner in &seat_ids {
            for lib_card in zone_ids(&session, ZoneKind::Library, Some(owner)) {
                assert!(
                    !exposed_ids.contains(&lib_card.0),
                    "serialized snapshot for {viewer} leaked library card {lib_card} of {owner}"
                );
            }
        }
    }
}

#[test]
fn chat_emotes_work_without_priority_and_reject_empty_payload() {
    let seats: Vec<SeatConfig> = four_human_seats().into_iter().take(2).collect();
    let mut session = CommanderLiveSession::new(SessionConfig::new(20, seats)).unwrap();
    keep_all_seats(&mut session);

    // Reject empty emote.
    let err = session
        .submit_command(
            PlayerId(2),
            ClientCommand::ChatEmote {
                emote_id: "   ".to_owned(),
                message: "hello".to_owned(),
            },
        )
        .unwrap_err();
    assert_eq!(err, CommandRejectReason::EmptyEmote);

    // Non-priority player sends emote; priority stays on P1.
    session
        .submit_command(
            PlayerId(2),
            ClientCommand::ChatEmote {
                emote_id: "nice_play".to_owned(),
                message: "Good luck!".to_owned(),
            },
        )
        .unwrap();
    assert_eq!(session.priority_player(), Some(PlayerId(1)));

    // Allowed even after conceding!
    session
        .submit_command(PlayerId(2), ClientCommand::Concede)
        .unwrap();
    session
        .submit_command(
            PlayerId(2),
            ClientCommand::ChatEmote {
                emote_id: "gg".to_owned(),
                message: "Well played!".to_owned(),
            },
        )
        .unwrap();
    let snap = session.snapshot_for(PlayerId(1)).unwrap();
    assert_eq!(snap.recent_emotes.len(), 2);
}

#[test]
fn human_plus_three_bots_mulligan_and_turns_flow_smoothly() {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Human".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Bot Belobog".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Bot Xianzhou".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Bot Penacony".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    let mut session = CommanderLiveSession::new(SessionConfig::new(55, seats)).unwrap();

    // Human keeps, bots automatically mulligan/keep.
    session
        .submit_command(
            PlayerId(1),
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    let steps = session.run_bots_until_human_or_end(64).unwrap();
    assert!(steps >= 3);
    assert_eq!(session.session_phase(), SessionPhase::ActiveGame);
    assert_eq!(session.priority_player(), Some(PlayerId(1)));
}

#[test]
fn four_bot_match_progresses_legally_and_casts_spells() {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Bot 1".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Bot 2".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Bot 3".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Bot 4".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    let mut session = CommanderLiveSession::new(SessionConfig::new(8888, seats)).unwrap();
    let steps = session.run_bots_until_human_or_end(1_200).unwrap();
    assert!(
        steps > 50,
        "expected substantial bot progression, got {steps}"
    );
    assert!(session.turn_number() >= 4, "expected at least turn 4");

    let battlefield_total: usize = session.engine().state.game.permanents.len();
    assert!(
        battlefield_total >= 4,
        "bots should have deployed lands/permanents, got {battlefield_total}"
    );
}

#[test]
fn deterministic_replay_digest_matches_across_identical_runs() {
    let make_bots = || {
        vec![
            SeatConfig {
                seat: PlayerId(1),
                display_name: "B1".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::AstralExpress,
            },
            SeatConfig {
                seat: PlayerId(2),
                display_name: "B2".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::BelobogCitadel,
            },
            SeatConfig {
                seat: PlayerId(3),
                display_name: "B3".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::XianzhouLuofu,
            },
            SeatConfig {
                seat: PlayerId(4),
                display_name: "B4".to_owned(),
                role: SeatRole::Bot,
                deck: DeckId::PenaconyReverie,
            },
        ]
    };

    let mut s1 = CommanderLiveSession::new(SessionConfig::new(1337, make_bots())).unwrap();
    let mut s2 = CommanderLiveSession::new(SessionConfig::new(1337, make_bots())).unwrap();
    let _ = s1.run_bots_until_human_or_end(250).unwrap();
    let _ = s2.run_bots_until_human_or_end(250).unwrap();

    assert_eq!(s1.replay_digest(), s2.replay_digest());
    assert_eq!(s1.turn_number(), s2.turn_number());
    assert_eq!(
        s1.snapshot_for(PlayerId(1)).unwrap(),
        s2.snapshot_for(PlayerId(1)).unwrap()
    );
}

#[test]
fn showcase_runs_cleanly_and_serializes_valid_json() {
    let report = run_commander_live_session_showcase();
    assert_eq!(report.decks_validated, 4);
    assert!(report.redaction_verified);
    assert!(report.bot_steps_executed > 50);
    assert_eq!(report.seats.len(), 4);
    assert_ne!(report.replay_digest, 0);

    let json = run_commander_live_session_showcase_json();
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(parsed["decks_validated"], 4);
    assert_eq!(parsed["redaction_verified"], true);
}

#[test]
fn qa_session_rules_fixes_turn1_draw_mana_toast_and_combat_guards() {
    // 4-player Commander starting player draws on Turn 1 (CR 103.8a / CR 903.11).
    let mut s4 = CommanderLiveSession::new(SessionConfig::new(4201, four_human_seats())).unwrap();
    keep_all_seats(&mut s4);
    let snap4 = s4.snapshot_for(PlayerId(1)).unwrap();
    assert_eq!(snap4.phase, Phase::PrecombatMain);
    assert_eq!(snap4.viewer_hand.len(), OPENING_HAND_SIZE + 1);

    // 2-player game starting player still skips Turn 1 draw (7 cards).
    let two_seats: Vec<SeatConfig> = four_human_seats().into_iter().take(2).collect();
    let mut s2 = CommanderLiveSession::new(SessionConfig::new(4202, two_seats)).unwrap();
    for pid in [PlayerId(1), PlayerId(2)] {
        s2.submit_command(
            pid,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        )
        .unwrap();
    }
    assert_eq!(
        s2.snapshot_for(PlayerId(1)).unwrap().viewer_hand.len(),
        OPENING_HAND_SIZE
    );

    // Setup combat & wrong-color mana checks on 4p session.
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let plains_p1 = ObjectId(980_001);
    let plains_p2 = ObjectId(980_002);
    for (id, owner) in [(plains_p1, p1), (plains_p2, p2)] {
        s4.engine_mut().register_card_in_zone(
            ObjectMetadata {
                object_id: id,
                card_def_id: ef_mtg_rules::CardDefId::new(format!("qa_plains_{}", id.0)),
                name: "Plains".to_owned(),
                owner,
                controller: owner,
                kind: CardKind::Land,
                timing: SpellTiming::Sorcery,
                mana_cost: ManaCost::default(),
                mana_production: vec![Color::White],
                power_toughness: None,
                keywords: BTreeSet::new(),
                commander_status: CommanderStatus::Standard,
                target_requirement: TargetRequirement::None,
                spell_effect: None,
                abilities: Vec::new(),
                summoning_sickness: SummoningSickness::Ready,
                types: vec!["Basic".to_owned(), "Land".to_owned()],
                color_identity: ef_mtg_rules::ColorIdentity::EMPTY,
            },
            ZoneKind::Battlefield,
            None,
        );
    }
    let atk1 = add_test_creature_on_battlefield(
        &mut s4,
        980_010,
        p1,
        "Atk1",
        (3, 3),
        &[],
        CommanderStatus::Standard,
    );
    let atk2 = add_test_creature_on_battlefield(
        &mut s4,
        980_011,
        p1,
        "Atk2",
        (3, 3),
        &[],
        CommanderStatus::Standard,
    );
    let blk_p2 = add_test_creature_on_battlefield(
        &mut s4,
        980_020,
        p2,
        "Blk",
        (2, 2),
        &[],
        CommanderStatus::Standard,
    );

    // Wrong-color mana tap toast clearly cites CR 605.1a and color mismatch.
    let mana_err = s4
        .submit_command(
            p1,
            ClientCommand::TapForMana {
                object_id: plains_p1,
                color: Color::Blue,
            },
        )
        .unwrap_err();
    assert_eq!(mana_err.cr_rule_ref(), "CR 605.1a");
    assert!(mana_err.message().contains("cannot produce U mana"));

    // Advance to DeclareAttackers.
    pass_round(&mut s4);
    pass_round(&mut s4);
    assert_eq!(s4.phase(), Phase::Combat(CombatStep::DeclareAttackers));

    // Land cannot attack (CR 508.1a).
    let land_atk_err = s4
        .submit_command(
            p1,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: plains_p1,
                    defender: p2,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(land_atk_err.cr_rule_ref(), "CR 508.1a");

    // Legal attacker declaration succeeds, repeat DeclareAttackers is rejected.
    s4.submit_command(
        p1,
        ClientCommand::DeclareAttackers {
            declarations: vec![
                AttackerDeclaration {
                    attacker: atk1,
                    defender: p2,
                },
                AttackerDeclaration {
                    attacker: atk2,
                    defender: p2,
                },
            ],
        },
    )
    .unwrap();
    let repeat_atk = s4
        .submit_command(
            p1,
            ClientCommand::DeclareAttackers {
                declarations: Vec::new(),
            },
        )
        .unwrap_err();
    assert_eq!(repeat_atk.cr_rule_ref(), "CR 508.1");
    assert!(
        !s4.snapshot_for(p1)
            .unwrap()
            .legal_actions
            .iter()
            .any(|a| a.action_kind == "declare_attackers")
    );

    // Advance to DeclareBlockers.
    pass_round(&mut s4);
    assert_eq!(s4.phase(), Phase::Combat(CombatStep::DeclareBlockers));

    // Non-defending player P3 cannot submit DeclareBlockers.
    assert!(
        s4.submit_command(
            p3,
            ClientCommand::DeclareBlockers {
                declarations: Vec::new(),
            },
        )
        .is_err()
    );

    // Land cannot block (CR 509.1a).
    let land_blk_err = s4
        .submit_command(
            p2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: plains_p2,
                    attacker: atk1,
                }],
            },
        )
        .unwrap_err();
    assert_eq!(land_blk_err.cr_rule_ref(), "CR 509.1a");

    // First legal DeclareBlockers succeeds; repeat call reusing same blocker is rejected.
    s4.submit_command(
        p2,
        ClientCommand::DeclareBlockers {
            declarations: vec![BlockerDeclaration {
                blocker: blk_p2,
                attacker: atk1,
            }],
        },
    )
    .unwrap();
    assert!(
        s4.submit_command(
            p2,
            ClientCommand::DeclareBlockers {
                declarations: vec![BlockerDeclaration {
                    blocker: blk_p2,
                    attacker: atk2,
                }],
            },
        )
        .is_err()
    );
}

#[test]
fn qa_session_active_player_sba_death_mid_combat_resets_phase_and_clears_attackers() {
    let mut session =
        CommanderLiveSession::new(SessionConfig::new(4203, four_human_seats())).unwrap();
    keep_all_seats(&mut session);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    if let Some(p1_state) = session.engine_mut().state.game.players.get_mut(&p1) {
        p1_state.life = 2;
    }
    let atk = add_test_creature_on_battlefield(
        &mut session,
        981_001,
        p1,
        "DoomedAttacker",
        (3, 3),
        &[],
        CommanderStatus::Standard,
    );
    let self_burn = ObjectMetadata {
        object_id: ObjectId(981_002),
        card_def_id: ef_mtg_rules::CardDefId::new("qa_self_burn"),
        name: "SelfBurn".to_owned(),
        owner: p1,
        controller: p1,
        kind: CardKind::Instant,
        timing: SpellTiming::Instant,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: None,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::AnyPlayer,
        spell_effect: Some(AbilityEffectKind::DealDamage(5)),
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Instant".to_owned()],
        color_identity: ef_mtg_rules::ColorIdentity::EMPTY,
    };
    session
        .engine_mut()
        .register_card_in_zone(self_burn, ZoneKind::Hand, Some(p1));

    pass_round(&mut session);
    pass_round(&mut session);
    assert_eq!(session.phase(), Phase::Combat(CombatStep::DeclareAttackers));
    session
        .submit_command(
            p1,
            ClientCommand::DeclareAttackers {
                declarations: vec![AttackerDeclaration {
                    attacker: atk,
                    defender: p2,
                }],
            },
        )
        .unwrap();
    session
        .submit_command(
            p1,
            ClientCommand::CastSpell {
                object_id: ObjectId(981_002),
                targets: vec![ActionTarget::Player(p1)],
            },
        )
        .unwrap();
    pass_round(&mut session);

    assert_eq!(session.active_player(), p2);
    assert_ne!(session.phase(), Phase::Combat(CombatStep::DeclareAttackers));
    assert!(session.engine().state.current_attackers.is_empty());
    assert!(session.engine().state.current_blockers.is_empty());
    assert!(!session.attackers_declared_this_combat());
    assert!(session.awaiting_blockers_from().is_empty());
    assert!(!session.engine().state.game.permanents.contains_key(&atk));
}
