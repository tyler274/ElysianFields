//! Focused audit regression tests for `ef-commander-smart-bots` covering
//! huge-value lethal burn detection, saturating threat/blocking/value arithmetic,
//! `hand_count` saturation, mulligan odds safety, and pure-ASCII source hygiene.
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, ClientCommand, CombatView, DeckId, PublicSeatView, RedactedTableSnapshot, SeatRole,
    SessionPhase,
};
use ef_commander_smart_bots::{
    BotPersonality, SmartCommanderBot, ThreatContext, build_deck_odds_snapshot_from_view,
    choose_mulligan_with_odds, evaluate_table_threats,
};
use ef_mtg_rules::{
    AbilityEffectKind, ActionTarget, AttackerDeclaration, CardDefId, CardKind, Color, CombatStep,
    CommanderStatus, ManaCost, ManaPool, ManaUnit, ObjectId, Phase, PlayerId, PlayerStatus,
    SpellTiming, SummoningSickness, TargetRequirement,
};

fn seat_view(player: PlayerId, life: i32, hand_count: usize) -> PublicSeatView {
    PublicSeatView {
        player,
        display_name: format!("Seat {}", player.0),
        role: SeatRole::Bot,
        deck_id: DeckId::AstralExpress,
        life,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count,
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

fn card_view(
    object_id: u64,
    owner: PlayerId,
    name: &str,
    kind: CardKind,
    power_toughness: Option<(i32, i32)>,
) -> CardView {
    CardView {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId(object_id.to_string()),
        name: name.to_owned(),
        kind,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness,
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

#[test]
fn huge_burn_damage_still_targets_lethal_without_i32_wrap() {
    let viewer = PlayerId(1);
    let low_opp = PlayerId(2);
    let high_threat_opp = PlayerId(3);

    let mut burn = card_view(10, viewer, "Mega Burn", CardKind::Instant, None);
    burn.timing = SpellTiming::Instant;
    burn.target_requirement = TargetRequirement::AnyPlayer;
    burn.spell_effect = Some(AbilityEffectKind::DealDamage(u32::MAX));

    let mut me = seat_view(viewer, 40, 1);
    me.mana_pool.add(ManaUnit::Colored(Color::Red), 1);

    let mut threat_seat = seat_view(high_threat_opp, 40, 7);
    threat_seat.battlefield.push(card_view(
        30,
        high_threat_opp,
        "Giant Threat",
        CardKind::Creature,
        Some((20, 20)),
    ));

    let view = RedactedTableSnapshot {
        viewer,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 5,
        phase: Phase::PrecombatMain,
        active_player: viewer,
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: vec![burn],
        viewer_library_count: 70,
        seats: vec![me, seat_view(low_opp, 40, 0), threat_seat],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    };

    let mut bot = SmartCommanderBot::new(viewer, BotPersonality::BronyaTempoMidrange, 7);
    let decision = bot.choose_action(&view);
    match decision.command {
        ClientCommand::CastSpell { targets, .. }
        | ClientCommand::AutoTapAndCast { targets, .. } => {
            assert_eq!(targets, vec![ActionTarget::Player(low_opp)]);
        }
        other => panic!("expected lethal burn cast, got {other:?}"),
    }
}

#[test]
fn extreme_stats_and_hand_counts_do_not_overflow_in_threat_or_blocking() {
    let viewer = PlayerId(1);
    let opp = PlayerId(2);

    let mut me = seat_view(viewer, 40, 0);
    me.battlefield.push(card_view(
        101,
        viewer,
        "Blocker A",
        CardKind::Creature,
        Some((i32::MAX / 2 + 10, i32::MAX / 2 + 10)),
    ));
    me.battlefield.push(card_view(
        102,
        viewer,
        "Blocker B",
        CardKind::Creature,
        Some((i32::MAX / 2 + 10, i32::MAX / 2 + 10)),
    ));

    let mut opp_seat = seat_view(opp, 40, usize::MAX);
    let mut attacker = card_view(
        201,
        opp,
        "Huge Attacker",
        CardKind::Creature,
        Some((i32::MAX, i32::MAX)),
    );
    attacker.commander_status = CommanderStatus::Commander;
    opp_seat.battlefield.push(attacker);

    let view = RedactedTableSnapshot {
        viewer,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 6,
        phase: Phase::Combat(CombatStep::DeclareBlockers),
        active_player: opp,
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 60,
        seats: vec![me, opp_seat],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView {
            attackers: vec![AttackerDeclaration {
                attacker: ObjectId(201),
                defender: viewer,
            }],
            blockers: Vec::new(),
            awaiting_blockers_from: vec![viewer],
        },
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    };

    let report = evaluate_table_threats(
        viewer,
        BotPersonality::HertaComboControl,
        &view,
        &ThreatContext::default(),
    );
    assert_eq!(report.highest_threat, Some(opp));

    let mut bot = SmartCommanderBot::new(viewer, BotPersonality::BronyaTempoMidrange, 9);
    let decision = bot.choose_action(&view);
    assert!(matches!(
        decision.command,
        ClientCommand::DeclareBlockers { .. }
    ));
    assert!(decision.rationale.is_ascii());
    assert!(decision.bark.is_ascii());

    let mull = choose_mulligan_with_odds(&[], 0, 10, 10, 0, BotPersonality::HertaComboControl);
    assert!(!mull.should_keep);
    assert!(mull.rationale.is_ascii());

    let odds_snap = build_deck_odds_snapshot_from_view(viewer, &view, Vec::new());
    assert_eq!(odds_snap.remaining_library, 60);
}

#[test]
fn smart_bots_source_tree_is_pure_ascii() {
    let sources = [
        ("bot.rs", include_str!("../src/bot.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
        ("personality.rs", include_str!("../src/personality.rs")),
        (
            "privacy_odds_and_persona_policy.rs",
            include_str!("../src/privacy_odds_and_persona_policy.rs"),
        ),
        (
            "probability_policy.rs",
            include_str!("../src/probability_policy.rs"),
        ),
        ("simulator.rs", include_str!("../src/simulator.rs")),
        ("swarm.rs", include_str!("../src/swarm.rs")),
        ("threat.rs", include_str!("../src/threat.rs")),
        (
            "threat_eval_and_draw_odds_bounds.rs",
            include_str!("../src/threat_eval_and_draw_odds_bounds.rs"),
        ),
    ];
    for (name, src) in sources {
        assert!(src.is_ascii(), "non-ASCII byte in src/{name}");
    }
}
