use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, ClientCommand, CombatView, CommanderDamageEntry, CommanderLiveSession, DeckId,
    LegalActionSummary, PublicSeatView, SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_commander_smart_bots::{
    BarkSituation, BotPersonality, BotSeatSpec, PlayerTableView, SmartCommanderBot, ThreatContext,
    URGENT_COMMANDER_DAMAGE_THRESHOLD, default_four_personality_pod, evaluate_table_threats,
    run_four_personality_match, showcase_commander_smart_bots, showcase_commander_smart_bots_json,
};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, CardDefId, CardKind, Color, CombatStep,
    CommanderStatus, KeywordAbility, LossReason, ManaCost, ManaPool, ManaSymbol, ObjectId, Phase,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};

fn make_card(
    id: u64,
    name: &str,
    owner: PlayerId,
    kind: CardKind,
    mana_cost: ManaCost,
    pt: Option<(i32, i32)>,
) -> CardView {
    CardView {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("test_{id}")),
        name: name.to_owned(),
        kind,
        timing: if kind == CardKind::Instant {
            SpellTiming::Instant
        } else {
            SpellTiming::Sorcery
        },
        mana_cost,
        mana_production: Vec::new(),
        power_toughness: pt,
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        owner,
        controller: owner,
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    }
}

fn make_land(id: u64, name: &str, owner: PlayerId, colors: Vec<Color>, tapped: bool) -> CardView {
    let mut c = make_card(
        id,
        name,
        owner,
        CardKind::Land,
        ManaCost::new(Vec::new()),
        None,
    );
    c.mana_production = colors;
    c.tapped = tapped;
    c
}

fn make_creature(
    id: u64,
    name: &str,
    owner: PlayerId,
    mv: u32,
    p: i32,
    t: i32,
    kws: &[KeywordAbility],
) -> CardView {
    let mut c = make_card(
        id,
        name,
        owner,
        CardKind::Creature,
        ManaCost::new(vec![ManaSymbol::Generic(mv)]),
        Some((p, t)),
    );
    for &k in kws {
        let _ = c.keywords.insert(k);
    }
    c
}

fn make_commander(
    id: u64,
    name: &str,
    owner: PlayerId,
    mv: u32,
    p: i32,
    t: i32,
    kws: &[KeywordAbility],
) -> CardView {
    let mut c = make_creature(id, name, owner, mv, p, t, kws);
    c.commander_status = CommanderStatus::Commander;
    c
}

fn make_instant(
    id: u64,
    name: &str,
    owner: PlayerId,
    mv: u32,
    req: TargetRequirement,
    effect: AbilityEffectKind,
) -> CardView {
    let mut c = make_card(
        id,
        name,
        owner,
        CardKind::Instant,
        ManaCost::new(vec![ManaSymbol::Generic(mv)]),
        None,
    );
    c.timing = SpellTiming::Instant;
    c.target_requirement = req;
    c.spell_effect = Some(effect);
    c
}

fn make_seat(player: PlayerId, deck_id: DeckId, life: i32) -> PublicSeatView {
    PublicSeatView {
        player,
        display_name: format!("Seat {}", player.0),
        role: SeatRole::Bot,
        deck_id,
        life,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 5,
        library_count: 80,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: Vec::new(),
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

fn base_table_view(viewer: PlayerId) -> PlayerTableView {
    let seats = vec![
        make_seat(PlayerId(1), DeckId::AstralExpress, 40),
        make_seat(PlayerId(2), DeckId::BelobogCitadel, 40),
        make_seat(PlayerId(3), DeckId::XianzhouLuofu, 40),
        make_seat(PlayerId(4), DeckId::PenaconyReverie, 40),
    ];
    PlayerTableView {
        viewer,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 4,
        phase: Phase::PrecombatMain,
        active_player: viewer,
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 80,
        seats,
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 42,
    }
}

fn declare_attackers_hint() -> LegalActionSummary {
    LegalActionSummary {
        action_kind: "declare_attackers".to_owned(),
        object_id: None,
        label: "Declare attackers".to_owned(),
        cr_rule_ref: "CR 508.1".to_owned(),
        command: ClientCommand::DeclareAttackers {
            declarations: Vec::new(),
        },
    }
}

#[test]
fn all_five_personalities_have_distinct_profiles_and_barks() {
    let mut slugs = BTreeSet::new();
    let mut aggro_values = BTreeSet::new();
    for p in BotPersonality::ALL {
        assert!(slugs.insert(p.slug()));
        assert!(!p.display_name().is_empty());
        let _ = aggro_values.insert(p.profile().aggression_bps);
        for sit in [
            BarkSituation::MulliganKeep,
            BarkSituation::MulliganShip,
            BarkSituation::CastCommander,
            BarkSituation::CastSpell,
            BarkSituation::HoldMana,
            BarkSituation::Attack,
            BarkSituation::Lethal,
            BarkSituation::Block,
            BarkSituation::Pass,
        ] {
            assert!(
                !p.barks_for(sit).is_empty(),
                "missing bark pool for {:?} / {:?}",
                p,
                sit
            );
        }
    }
    assert_eq!(slugs.len(), 5);
    assert_eq!(aggro_values.len(), 5);
}

#[test]
fn zero_hidden_information_cheating_across_opponent_hand_swaps() {
    let base_seats = vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Herta".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Bronya".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Jing Yuan".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Aventurine".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
    ];

    let session_a = CommanderLiveSession::new(SessionConfig::new(1001, base_seats.clone()))
        .expect("session A valid");
    let mut session_b =
        CommanderLiveSession::new(SessionConfig::new(1001, base_seats)).expect("session B valid");

    // Mutate seat 2's hidden hand card names/costs in session_b while keeping hand count identical.
    let seat2_hand: Vec<ObjectId> = session_b
        .engine()
        .state
        .game
        .zones
        .values()
        .find(|z| z.kind() == ef_mtg_rules::ZoneKind::Hand && z.owner() == Some(PlayerId(2)))
        .expect("seat 2 hand exists")
        .objects()
        .to_vec();
    for id in seat2_hand {
        if let Some(meta) = session_b.engine_mut().state.objects.get_mut(&id) {
            meta.name = "Secret Combo Piece".to_owned();
            meta.kind = CardKind::Instant;
            meta.mana_cost = ManaCost::new(vec![ManaSymbol::Generic(9)]);
        }
    }

    let snap_a = session_a.snapshot_for(PlayerId(1)).expect("snap A");
    let snap_b = session_b.snapshot_for(PlayerId(1)).expect("snap B");

    let threat_a = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::HertaComboControl,
        &snap_a,
        &ThreatContext::default(),
    );
    let threat_b = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::HertaComboControl,
        &snap_b,
        &ThreatContext::default(),
    );
    assert_eq!(threat_a, threat_b);

    let mut bot_a = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 77);
    let mut bot_b = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 77);
    assert_eq!(bot_a.choose_action(&snap_a), bot_b.choose_action(&snap_b));
}

#[test]
fn zero_hidden_information_cheating_across_opponent_library_reordering() {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(1),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Opp2".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Opp3".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(4),
            display_name: "Opp4".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    let session_a =
        CommanderLiveSession::new(SessionConfig::new(2025, seats.clone())).expect("session A");
    let mut session_b =
        CommanderLiveSession::new(SessionConfig::new(2025, seats)).expect("session B");

    // Reverse opponent 3's hidden library order.
    let lib_key = session_b
        .engine()
        .state
        .game
        .zones
        .iter()
        .find(|(_, z)| {
            z.kind() == ef_mtg_rules::ZoneKind::Library && z.owner() == Some(PlayerId(3))
        })
        .map(|(&k, _)| k)
        .expect("seat 3 library");
    if let Some(zone) = session_b.engine_mut().state.game.zones.get_mut(&lib_key) {
        let mut cards = Vec::new();
        while let Some(id) = zone.pop_top() {
            cards.push(id);
        }
        for id in cards {
            zone.push_top(id);
        }
    }

    let snap_a = session_a.snapshot_for(PlayerId(1)).expect("snap A");
    let snap_b = session_b.snapshot_for(PlayerId(1)).expect("snap B");
    let mut bot_a =
        SmartCommanderBot::new(PlayerId(1), BotPersonality::StelleTrashPandaOpportunist, 9);
    let mut bot_b =
        SmartCommanderBot::new(PlayerId(1), BotPersonality::StelleTrashPandaOpportunist, 9);
    assert_eq!(bot_a.choose_action(&snap_a), bot_b.choose_action(&snap_b));
}

#[test]
fn threat_evaluator_flags_urgent_commander_damage_above_threshold() {
    let mut view = base_table_view(PlayerId(1));
    // Give Seat 3 a commander that dealt 15 damage (urgent!).
    let cmd3 = make_commander(301, "General Threat", PlayerId(3), 4, 5, 5, &[]);
    view.seats[2].battlefield.push(cmd3);
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: PlayerId(2),
        commander_object_id: ObjectId(301),
        damage: URGENT_COMMANDER_DAMAGE_THRESHOLD,
    });
    // Seat 2 has a bigger non-commander creature, yet Seat 3 must be flagged urgent and ranked #1.
    view.seats[1].battlefield.push(make_creature(
        201,
        "Vanilla Beater",
        PlayerId(2),
        5,
        6,
        6,
        &[],
    ));

    let report = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::BronyaTempoMidrange,
        &view,
        &ThreatContext::default(),
    );
    assert_eq!(report.highest_threat, Some(PlayerId(3)));
    assert_eq!(report.urgent_commander_threats, vec![PlayerId(3)]);
    let s3 = report
        .scores
        .iter()
        .find(|s| s.player == PlayerId(3))
        .unwrap();
    assert!(s3.urgent_commander_damage);
    assert_eq!(s3.max_commander_damage_dealt, 15);
}

#[test]
fn threat_evaluator_prioritizes_commander_damage_aimed_at_viewer() {
    let mut view = base_table_view(PlayerId(1));
    view.seats[1]
        .battlefield
        .push(make_commander(201, "Cmd Two", PlayerId(2), 4, 4, 4, &[]));
    view.seats[2]
        .battlefield
        .push(make_commander(301, "Cmd Three", PlayerId(3), 4, 4, 4, &[]));
    // Seat 2 dealt 16 to Seat 4; Seat 3 dealt 16 directly to viewer (Seat 1).
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: PlayerId(4),
        commander_object_id: ObjectId(201),
        damage: 16,
    });
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: PlayerId(1),
        commander_object_id: ObjectId(301),
        damage: 16,
    });

    let report = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::BronyaTempoMidrange,
        &view,
        &ThreatContext::default(),
    );
    assert_eq!(report.highest_threat, Some(PlayerId(3)));
}

#[test]
fn threat_evaluator_respects_explicit_and_auto_archenemy() {
    let mut view = base_table_view(PlayerId(1));
    let ctx = ThreatContext {
        archenemy: Some(PlayerId(4)),
        ..ThreatContext::default()
    };
    let report = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    assert_eq!(report.archenemy, Some(PlayerId(4)));
    assert_eq!(report.highest_threat, Some(PlayerId(4)));

    // Auto-detection when Seat 2 is way ahead on board.
    view.seats[1].battlefield.push(make_creature(
        201,
        "Apex Titan",
        PlayerId(2),
        6,
        8,
        8,
        &[KeywordAbility::Flying],
    ));
    view.seats[1].battlefield.push(make_commander(
        202,
        "Archenemy Cmd",
        PlayerId(2),
        4,
        5,
        5,
        &[],
    ));
    let auto = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ThreatContext::default(),
    );
    assert_eq!(auto.archenemy, Some(PlayerId(2)));
    assert_eq!(auto.highest_threat, Some(PlayerId(2)));
}

#[test]
fn aventurine_spikes_monarch_threat_higher_than_jing_yuan() {
    let view = base_table_view(PlayerId(1));
    let ctx = ThreatContext {
        monarch: Some(PlayerId(4)),
        ..ThreatContext::default()
    };
    let av = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    let jy = evaluate_table_threats(PlayerId(1), BotPersonality::JingYuanTokenAggro, &view, &ctx);
    let av_monarch_bps = av
        .scores
        .iter()
        .find(|s| s.player == PlayerId(4))
        .unwrap()
        .breakdown
        .monarch_bps;
    let jy_monarch_bps = jy
        .scores
        .iter()
        .find(|s| s.player == PlayerId(4))
        .unwrap()
        .breakdown
        .monarch_bps;
    assert!(av_monarch_bps > jy_monarch_bps);
    assert_eq!(av.highest_threat, Some(PlayerId(4)));
}

#[test]
fn aventurine_honors_truce_in_four_player_but_breaks_on_urgent_cmd_or_1v1() {
    let mut view = base_table_view(PlayerId(1));
    view.seats[1]
        .battlefield
        .push(make_commander(201, "Truce Cmd", PlayerId(2), 4, 4, 4, &[]));
    view.seats[2].battlefield.push(make_creature(
        301,
        "Other Threat",
        PlayerId(3),
        4,
        3,
        3,
        &[],
    ));
    let mut truce = BTreeSet::new();
    let _ = truce.insert(PlayerId(2));
    let ctx = ThreatContext {
        truce_partners: truce,
        ..ThreatContext::default()
    };

    let rep = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    let s2 = rep.scores.iter().find(|s| s.player == PlayerId(2)).unwrap();
    assert!(s2.breakdown.deal_discount_bps < 0);

    // Urgent commander damage breaks the truce immediately.
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: PlayerId(1),
        commander_object_id: ObjectId(201),
        damage: 15,
    });
    let rep_urgent = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    let s2_urgent = rep_urgent
        .scores
        .iter()
        .find(|s| s.player == PlayerId(2))
        .unwrap();
    assert_eq!(s2_urgent.breakdown.deal_discount_bps, 0);
    assert_eq!(rep_urgent.highest_threat, Some(PlayerId(2)));

    // 1v1 also ignores truce.
    view.commander_damage_entries.clear();
    view.seats[2].status = PlayerStatus::Lost(LossReason::ZeroOrLessLife);
    view.seats[3].status = PlayerStatus::Lost(LossReason::ZeroOrLessLife);
    let rep_1v1 = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    assert_eq!(rep_1v1.scores[0].breakdown.deal_discount_bps, 0);
}

#[test]
fn herta_weights_hand_size_and_open_mana_above_jing_yuan() {
    let mut view = base_table_view(PlayerId(1));
    view.seats[3].hand_count = 9;
    for i in 0..6 {
        view.seats[3].battlefield.push(make_land(
            400 + i,
            "Island",
            PlayerId(4),
            vec![Color::Blue],
            false,
        ));
    }
    view.seats[1].hand_count = 1;
    view.seats[1].battlefield.push(make_creature(
        201,
        "Small Attacker",
        PlayerId(2),
        2,
        2,
        2,
        &[],
    ));

    let herta = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::HertaComboControl,
        &view,
        &ThreatContext::default(),
    );
    let jy = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::JingYuanTokenAggro,
        &view,
        &ThreatContext::default(),
    );
    let h4 = herta
        .scores
        .iter()
        .find(|s| s.player == PlayerId(4))
        .unwrap();
    let j4 = jy.scores.iter().find(|s| s.player == PlayerId(4)).unwrap();
    assert!(h4.breakdown.hand_size_bps > j4.breakdown.hand_size_bps);
    assert!(h4.breakdown.mana_available_bps > j4.breakdown.mana_available_bps);
    assert_eq!(herta.highest_threat, Some(PlayerId(4)));
}

#[test]
fn stelle_prioritizes_tapped_out_opponent() {
    let mut view = base_table_view(PlayerId(1));
    // Seat 2 has open mana; Seat 3 is tapped out; otherwise identical.
    view.seats[1].battlefield.push(make_land(
        201,
        "Plains",
        PlayerId(2),
        vec![Color::White],
        false,
    ));
    view.seats[2].battlefield.push(make_land(
        301,
        "Forest",
        PlayerId(3),
        vec![Color::Green],
        true,
    ));

    let rep = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::StelleTrashPandaOpportunist,
        &view,
        &ThreatContext::default(),
    );
    assert_eq!(rep.highest_threat, Some(PlayerId(3)));
    let s3 = rep.scores.iter().find(|s| s.player == PlayerId(3)).unwrap();
    assert!(s3.breakdown.tapped_out_bonus_bps > 0);
}

#[test]
fn mulligan_ships_zero_and_one_land_hands() {
    let mut view = base_table_view(PlayerId(1));
    view.session_phase = SessionPhase::Mulligan;
    view.seats[0].has_kept_hand = false;
    view.seats[0].mulligans_taken = 0;

    // 0-land hand.
    view.viewer_hand = (0..7)
        .map(|i| make_creature(10 + i, "Spell", PlayerId(1), 3, 2, 2, &[]))
        .collect();
    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    assert_eq!(bot.choose_action(&view).command, ClientCommand::Mulligan);

    // 1-land hand.
    view.viewer_hand[0] = make_land(10, "Plains", PlayerId(1), vec![Color::White], false);
    assert_eq!(bot.choose_action(&view).command, ClientCommand::Mulligan);
}

#[test]
fn mulligan_ships_six_and_seven_land_flood_hands() {
    let mut view = base_table_view(PlayerId(1));
    view.session_phase = SessionPhase::Mulligan;
    view.seats[0].has_kept_hand = false;
    view.seats[0].mulligans_taken = 0;

    // 6-land hand.
    view.viewer_hand = (0..6)
        .map(|i| make_land(10 + i, "Island", PlayerId(1), vec![Color::Blue], false))
        .collect();
    view.viewer_hand
        .push(make_creature(16, "Late Dragon", PlayerId(1), 6, 5, 5, &[]));
    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 1);
    assert_eq!(bot.choose_action(&view).command, ClientCommand::Mulligan);

    // 7-land hand.
    view.viewer_hand[6] = make_land(16, "Island", PlayerId(1), vec![Color::Blue], false);
    assert_eq!(bot.choose_action(&view).command, ClientCommand::Mulligan);
}

#[test]
fn mulligan_keeps_balanced_three_land_hand_with_early_play() {
    let mut view = base_table_view(PlayerId(1));
    view.session_phase = SessionPhase::Mulligan;
    view.seats[0].has_kept_hand = false;
    view.viewer_hand = vec![
        make_land(10, "Plains", PlayerId(1), vec![Color::White], false),
        make_land(11, "Island", PlayerId(1), vec![Color::Blue], false),
        make_land(
            12,
            "Command Tower",
            PlayerId(1),
            vec![Color::White, Color::Blue],
            false,
        ),
        make_creature(13, "Two-Drop", PlayerId(1), 2, 2, 2, &[]),
        make_creature(14, "Three-Drop", PlayerId(1), 3, 3, 2, &[]),
        make_creature(15, "Four-Drop", PlayerId(1), 4, 3, 4, &[]),
        make_instant(
            16,
            "Draw",
            PlayerId(1),
            2,
            TargetRequirement::None,
            AbilityEffectKind::DrawCards(2),
        ),
    ];
    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 5);
    assert!(matches!(
        bot.choose_action(&view).command,
        ClientCommand::KeepHand { bottom_card_ids } if bottom_card_ids.is_empty()
    ));
}

#[test]
fn mulligan_diverges_between_aggro_and_control_on_two_land_hand() {
    let mut view = base_table_view(PlayerId(1));
    view.session_phase = SessionPhase::Mulligan;
    view.seats[0].has_kept_hand = false;
    // 2 lands, low-curve creature (aggro loves), no ramp/draw/instant (control ships).
    view.viewer_hand = vec![
        make_land(10, "Forest", PlayerId(1), vec![Color::Green], false),
        make_land(11, "Swamp", PlayerId(1), vec![Color::Black], false),
        make_creature(12, "One-Drop", PlayerId(1), 1, 2, 1, &[]),
        make_creature(13, "Two-Drop", PlayerId(1), 2, 2, 2, &[]),
        make_creature(14, "Five-Drop", PlayerId(1), 5, 5, 5, &[]),
        make_creature(15, "Six-Drop", PlayerId(1), 6, 6, 6, &[]),
        make_creature(16, "Seven-Drop", PlayerId(1), 7, 7, 7, &[]),
    ];

    let mut jing_yuan = SmartCommanderBot::new(PlayerId(1), BotPersonality::JingYuanTokenAggro, 3);
    let mut herta = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 3);

    assert!(matches!(
        jing_yuan.choose_action(&view).command,
        ClientCommand::KeepHand { .. }
    ));
    assert_eq!(herta.choose_action(&view).command, ClientCommand::Mulligan);
}

#[test]
fn mulligan_bottoms_excess_lands_or_highest_cmc() {
    let mut view = base_table_view(PlayerId(1));
    view.session_phase = SessionPhase::Mulligan;
    view.seats[0].has_kept_hand = false;
    view.seats[0].mulligans_taken = 2;
    view.seats[0].awaiting_bottom_count = 1;
    // 5 lands + 2 spells: excess land should be bottomed.
    view.viewer_hand = vec![
        make_land(10, "L1", PlayerId(1), vec![Color::White], false),
        make_land(11, "L2", PlayerId(1), vec![Color::White], false),
        make_land(12, "L3", PlayerId(1), vec![Color::White], false),
        make_land(13, "L4", PlayerId(1), vec![Color::White], false),
        make_land(14, "L5", PlayerId(1), vec![Color::White], false),
        make_creature(15, "Two-Drop", PlayerId(1), 2, 2, 2, &[]),
        make_creature(16, "Three-Drop", PlayerId(1), 3, 3, 3, &[]),
    ];
    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    match bot.choose_action(&view).command {
        ClientCommand::KeepHand { bottom_card_ids } => {
            assert_eq!(bottom_card_ids.len(), 1);
            assert!((10..=14).contains(&bottom_card_ids[0].0));
        }
        other => panic!("expected KeepHand, got {other:?}"),
    }

    // 3 lands + 4 spells including an 8-drop: 8-drop must be bottomed.
    view.viewer_hand = vec![
        make_land(10, "L1", PlayerId(1), vec![Color::White], false),
        make_land(11, "L2", PlayerId(1), vec![Color::White], false),
        make_land(12, "L3", PlayerId(1), vec![Color::White], false),
        make_creature(13, "Two-Drop", PlayerId(1), 2, 2, 2, &[]),
        make_creature(14, "Three-Drop", PlayerId(1), 3, 3, 3, &[]),
        make_creature(15, "Four-Drop", PlayerId(1), 4, 4, 4, &[]),
        make_creature(16, "Eight-Drop", PlayerId(1), 8, 8, 8, &[]),
    ];
    match bot.choose_action(&view).command {
        ClientCommand::KeepHand { bottom_card_ids } => {
            assert_eq!(bottom_card_ids, vec![ObjectId(16)]);
        }
        other => panic!("expected KeepHand, got {other:?}"),
    }
}

#[test]
fn main_phase_plays_dual_fixing_land_matching_hand_colors_first() {
    let mut view = base_table_view(PlayerId(1));
    view.viewer_hand = vec![
        make_land(10, "Basic Forest", PlayerId(1), vec![Color::Green], false),
        make_land(
            11,
            "Azorius Guildgate",
            PlayerId(1),
            vec![Color::White, Color::Blue],
            false,
        ),
        make_card(
            12,
            "Blue Draw",
            PlayerId(1),
            CardKind::Sorcery,
            ManaCost::new(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Blue),
            ]),
            None,
        ),
    ];
    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 11);
    assert_eq!(
        bot.choose_action(&view).command,
        ClientCommand::PlayLand {
            object_id: ObjectId(11)
        }
    );
}

#[test]
fn personalities_diverge_on_identical_main_phase_hold_vs_commander() {
    let mut view = base_table_view(PlayerId(1));
    view.seats[0].land_drops_used = 1;
    // 3 untapped lands.
    for i in 0..3 {
        view.seats[0].battlefield.push(make_land(
            100 + i,
            "Island",
            PlayerId(1),
            vec![Color::Blue],
            false,
        ));
    }
    // Commander costs 3.
    view.seats[0]
        .command_zone
        .push(make_commander(150, "Lead Cmd", PlayerId(1), 3, 3, 3, &[]));
    // Instant removal costs 2 in hand.
    view.viewer_hand.push(make_instant(
        160,
        "Spot Removal",
        PlayerId(1),
        2,
        TargetRequirement::Creature,
        AbilityEffectKind::DestroyTarget,
    ));
    // Opponent has a threatening creature on board.
    view.seats[1]
        .battlefield
        .push(make_creature(201, "Big Threat", PlayerId(2), 4, 4, 4, &[]));

    let mut herta = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 7);
    let mut jing_yuan = SmartCommanderBot::new(PlayerId(1), BotPersonality::JingYuanTokenAggro, 7);

    let d_herta = herta.choose_action(&view);
    let d_jy = jing_yuan.choose_action(&view);

    assert_eq!(
        d_herta.command,
        ClientCommand::PassPriority,
        "Herta should hold up instant removal mana"
    );
    assert!(
        matches!(
            d_jy.command,
            ClientCommand::AutoTapAndCast {
                object_id: ObjectId(150),
                from_command_zone: true,
                ..
            }
        ),
        "Jing Yuan should deploy commander immediately, got {:?}",
        d_jy.command
    );
}

#[test]
fn personalities_diverge_on_identical_combat_target() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareAttackers);
    view.legal_actions.push(declare_attackers_hint());
    view.seats[0].battlefield.push(make_creature(
        101,
        "Sky Lancer",
        PlayerId(1),
        3,
        3,
        3,
        &[KeywordAbility::Flying],
    ));
    // Seat 2 is Monarch with open mana; Seat 3 is tapped out and not Monarch.
    view.seats[1].battlefield.push(make_land(
        201,
        "Plains",
        PlayerId(2),
        vec![Color::White],
        false,
    ));
    view.seats[2].battlefield.push(make_land(
        301,
        "Forest",
        PlayerId(3),
        vec![Color::Green],
        true,
    ));

    let mut aventurine =
        SmartCommanderBot::new(PlayerId(1), BotPersonality::AventurineHighRollPolitics, 1);
    aventurine.set_context(ThreatContext {
        monarch: Some(PlayerId(2)),
        ..ThreatContext::default()
    });
    let mut stelle =
        SmartCommanderBot::new(PlayerId(1), BotPersonality::StelleTrashPandaOpportunist, 1);

    let d_av = aventurine.choose_action(&view);
    let d_st = stelle.choose_action(&view);

    assert_eq!(
        d_av.command,
        ClientCommand::DeclareAttackers {
            declarations: vec![AttackerDeclaration {
                attacker: ObjectId(101),
                defender: PlayerId(2),
            }]
        }
    );
    assert_eq!(
        d_st.command,
        ClientCommand::DeclareAttackers {
            declarations: vec![AttackerDeclaration {
                attacker: ObjectId(101),
                defender: PlayerId(3),
            }]
        }
    );
}

#[test]
fn recognizes_lethal_life_swing() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareAttackers);
    view.legal_actions.push(declare_attackers_hint());
    view.seats[1].life = 7;
    view.seats[0].battlefield.push(make_creature(
        101,
        "Finisher",
        PlayerId(1),
        4,
        4,
        4,
        &[KeywordAbility::Flying],
    ));
    view.seats[0].battlefield.push(make_creature(
        102,
        "Wingmate",
        PlayerId(1),
        3,
        3,
        2,
        &[KeywordAbility::Flying],
    ));
    // Ground blocker cannot stop flying lethal!
    view.seats[1].battlefield.push(make_creature(
        201,
        "Ground Wall",
        PlayerId(2),
        4,
        0,
        8,
        &[KeywordAbility::Defender],
    ));

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 1);
    let decision = bot.choose_action(&view);
    assert!(
        decision.rationale.to_ascii_lowercase().contains("lethal"),
        "expected lethal rationale, got {}",
        decision.rationale
    );
    match decision.command {
        ClientCommand::DeclareAttackers { declarations } => {
            assert_eq!(declarations.len(), 2);
            assert!(declarations.iter().all(|d| d.defender == PlayerId(2)));
        }
        other => panic!("expected DeclareAttackers, got {other:?}"),
    }
}

#[test]
fn recognizes_lethal_twenty_one_commander_damage_swing() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareAttackers);
    view.legal_actions.push(declare_attackers_hint());
    view.seats[3].life = 40;
    view.seats[0].battlefield.push(make_commander(
        101,
        "Apex Cmd",
        PlayerId(1),
        4,
        5,
        5,
        &[KeywordAbility::Flying],
    ));
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: PlayerId(4),
        commander_object_id: ObjectId(101),
        damage: 16,
    });

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 1);
    let decision = bot.choose_action(&view);
    assert!(decision.rationale.contains("commander damage"));
    assert_eq!(
        decision.command,
        ClientCommand::DeclareAttackers {
            declarations: vec![AttackerDeclaration {
                attacker: ObjectId(101),
                defender: PlayerId(4),
            }]
        }
    );
}

#[test]
fn avoids_suicidal_commander_attack_into_bigger_blocker() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareAttackers);
    view.legal_actions.push(declare_attackers_hint());
    view.seats[0].battlefield.push(make_commander(
        101,
        "Fragile Cmd",
        PlayerId(1),
        3,
        2,
        2,
        &[],
    ));
    // All opponents have bigger blockers ready.
    for (idx, pid) in [PlayerId(2), PlayerId(3), PlayerId(4)]
        .into_iter()
        .enumerate()
    {
        view.seats[idx + 1].battlefield.push(make_creature(
            200 + idx as u64,
            "Giant Wall",
            pid,
            5,
            5,
            5,
            &[],
        ));
    }

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    let decision = bot.choose_action(&view);
    assert_eq!(
        decision.command,
        ClientCommand::PassPriority,
        "should not suicide 2/2 commander into 5/5 blockers"
    );
}

#[test]
fn avoids_suicidal_commander_chump_block_when_safe() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareBlockers);
    view.combat.awaiting_blockers_from = vec![PlayerId(1)];
    view.seats[0].life = 35;
    // Only blocker is a prized 2/2 commander.
    view.seats[0]
        .battlefield
        .push(make_commander(101, "Value Cmd", PlayerId(1), 3, 2, 2, &[]));
    // Incoming attacker is a 4/4 vanilla (not lethal).
    view.seats[1]
        .battlefield
        .push(make_creature(201, "Mid Beater", PlayerId(2), 4, 4, 4, &[]));
    view.combat.attackers.push(AttackerDeclaration {
        attacker: ObjectId(201),
        defender: PlayerId(1),
    });

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    let decision = bot.choose_action(&view);
    assert_eq!(
        decision.command,
        ClientCommand::DeclareBlockers {
            declarations: Vec::new()
        },
        "must preserve high-value commander instead of chump-blocking non-lethal 4/4"
    );
}

#[test]
fn chump_blocks_to_prevent_lethal_commander_damage() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareBlockers);
    view.combat.awaiting_blockers_from = vec![PlayerId(1)];
    view.seats[0].life = 40;
    view.seats[0]
        .battlefield
        .push(make_creature(101, "Chump Guard", PlayerId(1), 1, 1, 1, &[]));
    view.seats[1].battlefield.push(make_commander(
        201,
        "Voltron Boss",
        PlayerId(2),
        4,
        6,
        6,
        &[],
    ));
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: PlayerId(1),
        commander_object_id: ObjectId(201),
        damage: 16,
    });
    view.combat.attackers.push(AttackerDeclaration {
        attacker: ObjectId(201),
        defender: PlayerId(1),
    });

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    match bot.choose_action(&view).command {
        ClientCommand::DeclareBlockers { declarations } => {
            assert_eq!(declarations.len(), 1);
            assert_eq!(declarations[0].blocker, ObjectId(101));
            assert_eq!(declarations[0].attacker, ObjectId(201));
        }
        other => panic!("expected DeclareBlockers, got {other:?}"),
    }
}

#[test]
fn double_blocks_menace_attacker_legally() {
    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareBlockers);
    view.combat.awaiting_blockers_from = vec![PlayerId(1)];
    view.seats[0]
        .battlefield
        .push(make_creature(101, "Guard A", PlayerId(1), 2, 2, 3, &[]));
    view.seats[0]
        .battlefield
        .push(make_creature(102, "Guard B", PlayerId(1), 2, 2, 3, &[]));
    view.seats[1].battlefield.push(make_creature(
        201,
        "Menace Bruiser",
        PlayerId(2),
        4,
        4,
        4,
        &[KeywordAbility::Menace],
    ));
    view.combat.attackers.push(AttackerDeclaration {
        attacker: ObjectId(201),
        defender: PlayerId(1),
    });

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    match bot.choose_action(&view).command {
        ClientCommand::DeclareBlockers { declarations } => {
            assert_eq!(declarations.len(), 2);
            assert!(declarations.iter().all(|d| d.attacker == ObjectId(201)));
        }
        other => panic!("expected double-block DeclareBlockers, got {other:?}"),
    }
}

#[test]
fn buffs_own_best_creature_and_removes_top_threat_creature() {
    let mut view = base_table_view(PlayerId(1));
    view.seats[0].land_drops_used = 1;
    view.seats[0].battlefield.push(make_land(
        10,
        "Plains",
        PlayerId(1),
        vec![Color::White],
        false,
    ));
    view.seats[0].battlefield.push(make_land(
        11,
        "Plains",
        PlayerId(1),
        vec![Color::White],
        false,
    ));
    view.seats[0]
        .battlefield
        .push(make_creature(101, "Own Knight", PlayerId(1), 2, 2, 2, &[]));
    view.seats[2]
        .battlefield
        .push(make_creature(301, "Opp Giant", PlayerId(3), 6, 6, 6, &[]));

    let mut buff = make_card(
        120,
        "Training Boon",
        PlayerId(1),
        CardKind::Sorcery,
        ManaCost::new(vec![ManaSymbol::Generic(1)]),
        None,
    );
    buff.target_requirement = TargetRequirement::Creature;
    buff.spell_effect = Some(AbilityEffectKind::AddPlusOneCounter);
    view.viewer_hand = vec![buff];

    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::BronyaTempoMidrange, 1);
    match bot.choose_action(&view).command {
        ClientCommand::AutoTapAndCast { targets, .. } => {
            assert_eq!(targets, vec![ActionTarget::Permanent(ObjectId(101))]);
        }
        other => panic!("expected buff targeting own creature, got {other:?}"),
    }

    // Now replace with DestroyTarget sorcery: must target opponent's 6/6.
    let mut removal = make_card(
        121,
        "Cleanse",
        PlayerId(1),
        CardKind::Sorcery,
        ManaCost::new(vec![ManaSymbol::Generic(2)]),
        None,
    );
    removal.target_requirement = TargetRequirement::Creature;
    removal.spell_effect = Some(AbilityEffectKind::DestroyTarget);
    view.viewer_hand = vec![removal];
    match bot.choose_action(&view).command {
        ClientCommand::AutoTapAndCast { targets, .. } => {
            assert_eq!(targets, vec![ActionTarget::Permanent(ObjectId(301))]);
        }
        other => panic!("expected removal targeting opp creature, got {other:?}"),
    }
}

#[test]
fn full_four_personality_matches_complete_cleanly_across_multiple_seeds() {
    let pods = [
        default_four_personality_pod(),
        [
            BotSeatSpec {
                seat: PlayerId(1),
                personality: BotPersonality::StelleTrashPandaOpportunist,
                deck: DeckId::AstralExpress,
            },
            BotSeatSpec {
                seat: PlayerId(2),
                personality: BotPersonality::HertaComboControl,
                deck: DeckId::PenaconyReverie,
            },
            BotSeatSpec {
                seat: PlayerId(3),
                personality: BotPersonality::JingYuanTokenAggro,
                deck: DeckId::XianzhouLuofu,
            },
            BotSeatSpec {
                seat: PlayerId(4),
                personality: BotPersonality::AventurineHighRollPolitics,
                deck: DeckId::BelobogCitadel,
            },
        ],
    ];

    for (idx, pod) in pods.into_iter().enumerate() {
        let seed = 0xCAFE_0001 + (idx as u64) * 1337;
        let report_a = run_four_personality_match(seed, pod);
        let report_b = run_four_personality_match(seed, pod);

        assert_eq!(
            report_a.replay_digest, report_b.replay_digest,
            "match must be deterministic for seed {seed}"
        );
        assert_eq!(report_a.rejected_commands, 0, "no illegal commands allowed");
        assert!(
            report_a.redaction_verified,
            "strict redaction invariant violated"
        );
        assert!(
            matches!(report_a.session_phase, SessionPhase::GameOver { .. }),
            "expected GameOver for seed {seed}, got {:?} at turn {} ({} cmds)",
            report_a.session_phase,
            report_a.turn_number,
            report_a.total_commands
        );
        assert!(
            report_a.winner.is_some(),
            "expected natural winner for seed {seed}"
        );
        assert!(report_a.winner_personality.is_some());
        assert!(!report_a.sample_barks.is_empty());
        assert!(report_a.seats.iter().all(|s| s.lands_played > 0));
    }
}

#[test]
fn showcase_helper_and_json_export_succeed() {
    let showcase = showcase_commander_smart_bots();
    assert_eq!(showcase.personalities.len(), 5);
    assert!(showcase.match_report.redaction_verified);
    assert_eq!(showcase.match_report.rejected_commands, 0);
    assert!(showcase.match_report.winner.is_some());

    let json = showcase_commander_smart_bots_json();
    assert!(json.contains("Herta"));
    assert!(json.contains("Stelle"));
    assert!(json.contains("replay_digest"));
}

#[test]
fn all_user_facing_labels_barks_and_decisions_are_ascii_safe() {
    let situations = [
        BarkSituation::MulliganKeep,
        BarkSituation::MulliganShip,
        BarkSituation::CastCommander,
        BarkSituation::CastSpell,
        BarkSituation::HoldMana,
        BarkSituation::Attack,
        BarkSituation::Lethal,
        BarkSituation::Block,
        BarkSituation::Pass,
    ];
    for personality in BotPersonality::ALL {
        assert!(
            personality.display_name().is_ascii(),
            "non-ASCII display name: {:?}",
            personality.display_name()
        );
        assert!(
            personality.slug().is_ascii(),
            "non-ASCII slug: {:?}",
            personality.slug()
        );
        for situation in situations {
            for bark in personality.barks_for(situation) {
                assert!(
                    bark.is_ascii(),
                    "non-ASCII bark for {personality:?}/{situation:?}: {bark:?}"
                );
            }
        }
    }

    let mut view = base_table_view(PlayerId(1));
    view.phase = Phase::Combat(CombatStep::DeclareAttackers);
    view.legal_actions.push(declare_attackers_hint());
    view.seats[1].life = 5;
    view.seats[0].battlefield.push(make_creature(
        101,
        "Ascendant Wing",
        PlayerId(1),
        4,
        5,
        5,
        &[KeywordAbility::Flying],
    ));
    let mut bot = SmartCommanderBot::new(PlayerId(1), BotPersonality::HertaComboControl, 1);
    let decision = bot.choose_action(&view);
    assert!(
        decision.rationale.is_ascii(),
        "non-ASCII decision rationale: {:?}",
        decision.rationale
    );
    assert!(
        decision.bark.is_ascii(),
        "non-ASCII decision bark: {:?}",
        decision.bark
    );
}

#[test]
fn deterministic_showcase_and_threat_snapshot_regression() {
    let json_a = showcase_commander_smart_bots_json();
    let json_b = showcase_commander_smart_bots_json();
    assert_eq!(json_a, json_b, "showcase JSON must be byte-deterministic");
    assert!(json_a.is_ascii(), "showcase JSON must be ASCII-safe");

    let showcase = showcase_commander_smart_bots();
    assert_eq!(
        showcase.personalities,
        vec![
            "Herta - Curio Architect",
            "Bronya - Supreme Commander",
            "Jing Yuan - Vanguard General",
            "Aventurine - Cornerstone Gambler",
            "Stelle - Opportunist Trailblazer",
        ]
    );
    assert!(showcase.match_report.redaction_verified);
    assert_eq!(showcase.match_report.rejected_commands, 0);
    assert_ne!(showcase.match_report.replay_digest, 0);
    for entry in &showcase.match_report.sample_barks {
        assert!(entry.bark.is_ascii(), "non-ASCII sample bark: {:?}", entry);
    }

    let mut view = base_table_view(PlayerId(1));
    view.seats[1]
        .battlefield
        .push(make_commander(201, "Cmd Two", PlayerId(2), 4, 4, 4, &[]));
    view.seats[2].hand_count = 7;
    let ctx = ThreatContext {
        monarch: Some(PlayerId(3)),
        ..ThreatContext::default()
    };
    let threat_a = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    let threat_b = evaluate_table_threats(
        PlayerId(1),
        BotPersonality::AventurineHighRollPolitics,
        &view,
        &ctx,
    );
    let threat_json_a = serde_json::to_string_pretty(&threat_a).expect("threat json A");
    let threat_json_b = serde_json::to_string_pretty(&threat_b).expect("threat json B");
    assert_eq!(threat_json_a, threat_json_b);
    assert!(threat_json_a.is_ascii());
}
