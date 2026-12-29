#![forbid(unsafe_code)]
//! E2E tests wiring CR 509-510 multi-blocker combat evaluation into `ef-commander-smart-bots`
//! and running deterministic multi-seed 4-player pod tournaments across personality rotations.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, CombatView, CommanderDamageEntry, DeckId, PublicSeatView, SeatRole, SessionPhase,
};
use ef_commander_smart_bots::{
    BotPersonality, BotSeatSpec, PlayerTableView, default_four_personality_pod,
    evaluate_smart_bot_cr509_attack_and_block, evaluate_smart_bot_cr509_multi_attack,
    evaluate_smart_bot_cr509_ordered_line, run_four_personality_match_bounded,
};
use ef_mtg_bot_ai::Cr509CombatEvalConfig;
use ef_mtg_rules::combat::{ExtendedCombatKeywords, KeywordAbility};
use ef_mtg_rules::{
    CardDefId, CardKind, CommanderStatus, ManaCost, ManaPool, ObjectId, Phase, PlayerId,
    PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};

fn make_creature(
    id: u64,
    name: &str,
    owner: PlayerId,
    power: i32,
    toughness: i32,
    keywords: &[KeywordAbility],
    commander_status: CommanderStatus,
) -> CardView {
    CardView {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("sb_cr509_{id}")),
        name: name.to_owned(),
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some((power, toughness)),
        keywords: keywords.iter().copied().collect(),
        commander_status,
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

fn make_seat(player: PlayerId, life: i32, battlefield: Vec<CardView>) -> PublicSeatView {
    PublicSeatView {
        player,
        display_name: format!("Seat {}", player.0),
        role: SeatRole::Bot,
        deck_id: DeckId::AstralExpress,
        status: PlayerStatus::Active,
        life,
        poison_counters: 0,
        mana_pool: ManaPool::new(),
        hand_count: 0,
        library_count: 60,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield,
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

#[test]
fn smart_bot_cr509_wiring_handles_extended_keywords_and_commander_damage() {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let attacker = make_creature(
        101,
        "Vanguard Commander",
        p1,
        5,
        5,
        &[
            KeywordAbility::Trample,
            KeywordAbility::Deathtouch,
            KeywordAbility::Lifelink,
            KeywordAbility::Menace,
        ],
        CommanderStatus::Commander,
    );
    let defender_wall = make_creature(
        102,
        "Shield Wall",
        p1,
        0,
        4,
        &[KeywordAbility::Defender],
        CommanderStatus::Standard,
    );
    let b1 = make_creature(
        201,
        "Indestructible Guard",
        p2,
        2,
        7,
        &[],
        CommanderStatus::Standard,
    );
    let b2 = make_creature(
        202,
        "Protected Warder",
        p2,
        1,
        6,
        &[],
        CommanderStatus::Standard,
    );

    let view = PlayerTableView {
        viewer: p1,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 5,
        phase: Phase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
        active_player: p1,
        priority_player: Some(p1),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 60,
        seats: vec![
            make_seat(p1, 30, vec![attacker, defender_wall]),
            make_seat(p2, 20, vec![b1, b2]),
        ],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: vec![CommanderDamageEntry {
            defender: p2,
            commander_object_id: ObjectId(101),
            damage: 18,
        }],
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 1,
    };

    let mut extra = BTreeMap::new();
    let _ = extra.insert(ObjectId(101), ExtendedCombatKeywords::NONE);
    let _ = extra.insert(ObjectId(201), ExtendedCombatKeywords::INDESTRUCTIBLE);
    let _ = extra.insert(
        ObjectId(202),
        ExtendedCombatKeywords::PROTECTION_FROM_ATTACKER,
    );

    let config = Cr509CombatEvalConfig::default();
    let ordered = evaluate_smart_bot_cr509_ordered_line(
        p1,
        p2,
        ObjectId(101),
        &[ObjectId(201), ObjectId(202)],
        &view,
        &extra,
        &config,
    )
    .expect("ordered CR 509 evaluation");

    // 1 to Indestructible Guard (survives), 1 to Protected Warder (prevented),
    // 3 tramples to p2 -> commander damage 18 + 3 = 21 (lethal commander hit!).
    assert_eq!(ordered.excess_trample_damage, 3);
    assert_eq!(ordered.prevented_by_protection, 1);
    assert_eq!(ordered.indestructible_survivors, vec![ObjectId(201)]);
    assert!(ordered.lethal_commander_hit);
    assert!(ordered.lethal_to_defender);
    // Lifelink: 1 (b1) + 3 (p2) = 4 (NOT prevented 1 on b2).
    assert_eq!(ordered.attacker_life_delta, 4);

    // Multi-attack skips Defender wall automatically and evaluates only Vanguard Commander.
    let plans = evaluate_smart_bot_cr509_multi_attack(p1, p2, &view, &extra, &config);
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].attacker_id, ObjectId(101));

    let single =
        evaluate_smart_bot_cr509_attack_and_block(p1, p2, ObjectId(101), &view, &extra, &config)
            .expect("single attack/block plan");
    assert_eq!(single, plans[0]);
}

#[test]
fn multi_seed_6_precon_style_4p_smart_bot_tournament_is_deterministic() {
    // Rotate through all 5 distinct BotPersonality archetypes across starter deck pods.
    let pods: Vec<[BotSeatSpec; 4]> = vec![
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
                personality: BotPersonality::BronyaTempoMidrange,
                deck: DeckId::BelobogCitadel,
            },
            BotSeatSpec {
                seat: PlayerId(4),
                personality: BotPersonality::JingYuanTokenAggro,
                deck: DeckId::XianzhouLuofu,
            },
        ],
    ];
    let seeds = [42u64, 1337u64, 2026u64];
    let mut digests = BTreeSet::new();

    for (pod_idx, pod) in pods.iter().enumerate() {
        for &seed in &seeds {
            let run_a = run_four_personality_match_bounded(seed, *pod, 40);
            let run_b = run_four_personality_match_bounded(seed, *pod, 40);
            assert_eq!(
                run_a.replay_digest, run_b.replay_digest,
                "pod {pod_idx} seed {seed} replay digest drifted"
            );
            assert_eq!(run_a.turn_number, run_b.turn_number);
            assert!(run_a.total_commands > 0);
            let _ = digests.insert(run_a.replay_digest);
        }
    }
    assert!(
        digests.len() >= 2,
        "distinct seeds/pods must produce varied transcripts"
    );
}
