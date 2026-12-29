//! Clean-room E2E tests for redacted multi-ply combat lookahead, exact hypergeometric
//! draw-outs odds, and instant-speed stack response integration in `ef-commander-smart-bots`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, CombatView, CommanderDamageEntry, DeckId, PublicSeatView, SeatRole, SessionPhase,
    StackItemView,
};
use ef_commander_smart_bots::{
    BotPersonality, PlayerTableView, ThreatContext, card_view_to_combat_profile,
    evaluate_smart_tactical_lookahead,
};
use ef_mtg_bot_ai::{LibraryOutsSummary, OpponentSeenTracker, StackResponseAction};
use ef_mtg_rules::{
    AttackerDeclaration, CardDefId, CardKind, Color, CombatStep, CommanderStatus, KeywordAbility,
    ManaCost, ManaPool, ManaSymbol, ObjectId, Phase, PlayerId, PlayerStatus, SpellTiming,
    SummoningSickness, TargetRequirement,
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
        card_def_id: CardDefId::new(format!("g148_{id}")),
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
    for &kw in kws {
        let _ = c.keywords.insert(kw);
    }
    c
}

fn make_land(id: u64, owner: PlayerId) -> CardView {
    let mut c = make_card(
        id,
        "Island",
        owner,
        CardKind::Land,
        ManaCost::new(Vec::new()),
        None,
    );
    c.mana_production = vec![Color::Blue];
    c
}

fn make_seat(player: PlayerId, name: &str, life: i32) -> PublicSeatView {
    PublicSeatView {
        player,
        display_name: name.to_owned(),
        role: SeatRole::Bot,
        deck_id: DeckId::AstralExpress,
        life,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 4,
        library_count: 60,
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

fn make_view(viewer: PlayerId, seats: Vec<PublicSeatView>) -> PlayerTableView {
    PlayerTableView {
        viewer,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 6,
        phase: Phase::PrecombatMain,
        active_player: viewer,
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 60,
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

#[test]
fn g148_card_view_keyword_mapping_covers_all_rules_keywords() {
    let p0 = PlayerId(0);
    let land = make_land(1, p0);
    assert!(card_view_to_combat_profile(&land).is_none());

    let mut cr = make_creature(
        2,
        "Keyword Test",
        p0,
        5,
        4,
        5,
        &[
            KeywordAbility::Flying,
            KeywordAbility::Reach,
            KeywordAbility::FirstStrike,
            KeywordAbility::Trample,
            KeywordAbility::Deathtouch,
            KeywordAbility::Lifelink,
            KeywordAbility::Vigilance,
            KeywordAbility::Menace,
        ],
    );
    cr.commander_status = CommanderStatus::Commander;
    let prof = card_view_to_combat_profile(&cr).expect("creature profile");
    assert!(prof.is_commander);
    assert!(prof.can_attack);
    assert!(prof.keywords.flying);
    assert!(prof.keywords.reach);
    assert!(prof.keywords.first_strike);
    assert!(prof.keywords.trample);
    assert!(prof.keywords.deathtouch);
    assert!(prof.keywords.lifelink);
    assert!(prof.keywords.vigilance);
    assert!(prof.keywords.menace);

    cr.keywords.insert(KeywordAbility::Defender);
    assert!(
        !card_view_to_combat_profile(&cr)
            .expect("defender")
            .can_attack
    );
}

#[test]
fn g148_redacted_lookahead_detects_lethal_commander_and_determinism() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut s0 = make_seat(p0, "Herta", 28);
    let mut cmd = make_creature(
        10,
        "Flying Commander",
        p0,
        4,
        5,
        4,
        &[KeywordAbility::Flying],
    );
    cmd.commander_status = CommanderStatus::Commander;
    s0.battlefield.push(cmd);
    s0.battlefield.push(make_land(11, p0));
    s0.battlefield.push(make_land(12, p0));

    let mut s1 = make_seat(p1, "Opp", 35);
    s1.battlefield
        .push(make_creature(20, "Ground Beater", p1, 5, 6, 6, &[]));

    let mut view = make_view(p0, vec![s0, s1]);
    view.commander_damage_entries.push(CommanderDamageEntry {
        defender: p1,
        commander_object_id: ObjectId(10),
        damage: 16,
    });
    view.viewer_hand.push(make_card(
        30,
        "Counterspell",
        p0,
        CardKind::Instant,
        ManaCost::new(vec![ManaSymbol::Generic(2)]),
        None,
    ));

    let outs = LibraryOutsSummary {
        remaining_library: 60,
        land_outs: 20,
        removal_outs: 5,
        board_wipe_outs: 2,
        counterspell_outs: 4,
        threat_outs: 8,
    };
    let tracker = OpponentSeenTracker::default();
    let ctx = ThreatContext::default();

    let plan_a = evaluate_smart_tactical_lookahead(
        p0,
        BotPersonality::HertaComboControl,
        &view,
        &ctx,
        &outs,
        &tracker,
        2,
    );
    let plan_b = evaluate_smart_tactical_lookahead(
        p0,
        BotPersonality::HertaComboControl,
        &view,
        &ctx,
        &outs,
        &tracker,
        2,
    );

    assert_eq!(plan_a, plan_b);
    assert_eq!(plan_a.target_opponent, Some(p1));
    assert!(plan_a.attack_plan.is_lethal);
    assert_eq!(plan_a.attack_plan.attacker_ids, vec![10]);
    assert_eq!(plan_a.attack_plan.projected_commander_damage, 5);
    assert!(plan_a.draw_outs.removal_hit_prob > 0.0);
    assert!(plan_a.draw_outs.removal_hit_prob < 1.0);
    assert!(plan_a.stack_response.rationale.is_ascii());
}

#[test]
fn g148_redacted_lookahead_blocks_lethal_and_responds_on_stack() {
    let p0 = PlayerId(0);
    let p1 = PlayerId(1);
    let mut s0 = make_seat(p0, "Bronya", 5);
    s0.battlefield.push(make_creature(
        10,
        "Deathtouch Guard",
        p0,
        2,
        1,
        1,
        &[KeywordAbility::Deathtouch],
    ));
    s0.battlefield.push(make_land(11, p0));
    s0.battlefield.push(make_land(12, p0));

    let mut s1 = make_seat(p1, "Aggro", 25);
    s1.battlefield
        .push(make_creature(20, "Charging Giant", p1, 6, 7, 7, &[]));

    let mut view = make_view(p0, vec![s0, s1]);
    view.phase = Phase::Combat(CombatStep::DeclareBlockers);
    view.combat = CombatView {
        attackers: vec![AttackerDeclaration {
            attacker: ObjectId(20),
            defender: p0,
        }],
        blockers: Vec::new(),
        awaiting_blockers_from: vec![p0],
    };
    view.stack_top_to_bottom.push(StackItemView {
        stack_item_id: ObjectId(99),
        source_object_id: ObjectId(98),
        name: "Wincon Spell".to_owned(),
        controller: p1,
        is_spell: true,
        targets: Vec::new(),
        effect_label: "Win the game".to_owned(),
    });
    view.viewer_hand.push(make_card(
        30,
        "Negate",
        p0,
        CardKind::Instant,
        ManaCost::new(vec![ManaSymbol::Generic(2)]),
        None,
    ));

    let outs = LibraryOutsSummary {
        remaining_library: 50,
        land_outs: 15,
        removal_outs: 4,
        board_wipe_outs: 1,
        counterspell_outs: 2,
        threat_outs: 6,
    };
    let plan = evaluate_smart_tactical_lookahead(
        p0,
        BotPersonality::BronyaTempoMidrange,
        &view,
        &ThreatContext::default(),
        &outs,
        &OpponentSeenTracker::default(),
        2,
    );

    let def = plan.defense_plan.expect("defense plan when attacked");
    assert!(def.prevents_lethal);
    assert_eq!(def.assignments, vec![(20, 10)]);
    assert_eq!(plan.stack_response.action, StackResponseAction::RespondNow);
    assert_eq!(plan.stack_response.mana_to_hold, 2);
}
