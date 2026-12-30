#![forbid(unsafe_code)]
//! Wave G162.4 regression tests for truthful non-final elimination reasons in `MatchSummary`.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_bevy_gui::{
    format_loss_reason, project_match_summary, project_match_summary_for_seat, seat_id,
};
use ef_commander_live_session::{
    CardView, CombatView, CommanderDamageEntry, DeckId, PublicSeatView, RedactedTableSnapshot,
    SeatRole, SessionPhase,
};
use ef_mtg_rules::{
    CardDefId, CardKind, CommanderStatus, LossReason, ManaCost, ManaPool, ObjectId, Phase,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement,
};

fn make_seat(seat: u8, name: &str, status: PlayerStatus, life: i32) -> PublicSeatView {
    let command_zone = if seat == 0 {
        vec![CardView {
            object_id: ObjectId(900),
            card_def_id: CardDefId::new("cmdr_0"),
            name: "Astra Commander".to_owned(),
            kind: CardKind::Creature,
            mana_cost: ManaCost::default(),
            timing: SpellTiming::Sorcery,
            target_requirement: TargetRequirement::None,
            commander_status: CommanderStatus::Commander,
            power_toughness: Some((4, 4)),
            keywords: BTreeSet::new(),
            mana_production: Vec::new(),
            spell_effect: None,
            owner: seat_id(seat),
            controller: seat_id(seat),
            tapped: false,
            summoning_sickness: SummoningSickness::Ready,
            marked_damage: 0,
            plus_one_counters: 0,
        }]
    } else {
        Vec::new()
    };
    PublicSeatView {
        player: seat_id(seat),
        display_name: name.to_owned(),
        role: SeatRole::Human,
        deck_id: DeckId::AstralExpress,
        life,
        poison_counters: 0,
        status,
        hand_count: 5,
        library_count: 60,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield: Vec::new(),
        command_zone,
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

fn make_snapshot(
    viewer: PlayerId,
    phase: SessionPhase,
    winner: Option<PlayerId>,
    seats: Vec<PublicSeatView>,
    commander_damage_entries: Vec<CommanderDamageEntry>,
) -> RedactedTableSnapshot {
    RedactedTableSnapshot {
        viewer,
        session_phase: phase,
        turn_number: 33,
        phase: Phase::Combat(ef_mtg_rules::CombatStep::CombatDamage),
        active_player: seat_id(0),
        priority_player: Some(seat_id(0)),
        winner,
        viewer_hand: Vec::new(),
        viewer_library_count: 60,
        seats,
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries,
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

#[test]
fn format_loss_reason_covers_all_variants_pure_ascii() {
    let cases = [
        (LossReason::ZeroOrLessLife, "Life <= 0"),
        (
            LossReason::LethalCommanderDamage(ObjectId(900)),
            "Commander Damage",
        ),
        (LossReason::LethalPoison, "Poison Counters"),
        (LossReason::EmptyLibraryDraw, "Library Empty"),
        (LossReason::Conceded, "Player Conceded"),
    ];
    for (reason, expected) in cases {
        let label = format_loss_reason(reason);
        assert_eq!(label, expected);
        assert!(label.is_ascii());
    }
}

#[test]
fn active_game_zero_life_elimination_is_not_labeled_conceded() {
    let seats = vec![
        make_seat(0, "Stelle", PlayerStatus::Active, 35),
        make_seat(1, "Kafka", PlayerStatus::Active, 28),
        make_seat(
            2,
            "Herta",
            PlayerStatus::Lost(LossReason::ZeroOrLessLife),
            0,
        ),
        make_seat(3, "Aventurine", PlayerStatus::Active, 22),
    ];
    let snap = make_snapshot(
        seat_id(2),
        SessionPhase::ActiveGame,
        None,
        seats,
        Vec::new(),
    );
    let summary = project_match_summary(&snap).expect("eliminated seat produces summary");
    assert_eq!(summary.winner_name, "Match Ongoing");
    assert_eq!(summary.reason, "Life <= 0 (Match Ongoing)");
    assert_eq!(summary.total_turns, 33);
    assert_eq!(summary.standings[3].seat, 2);
    assert_eq!(summary.standings[3].eliminated_on_turn, Some(33));
}

#[test]
fn viewer_seat_sees_own_loss_reason_even_if_another_seat_conceded_earlier() {
    let seats = vec![
        make_seat(0, "Stelle", PlayerStatus::Active, 30),
        make_seat(1, "Kafka", PlayerStatus::Lost(LossReason::Conceded), 20),
        make_seat(
            2,
            "Herta",
            PlayerStatus::Lost(LossReason::LethalCommanderDamage(ObjectId(900))),
            19,
        ),
        make_seat(3, "Aventurine", PlayerStatus::Active, 25),
    ];
    let cmd_dmg = vec![CommanderDamageEntry {
        defender: seat_id(2),
        commander_object_id: ObjectId(900),
        damage: 21,
    }];
    let snap = make_snapshot(seat_id(2), SessionPhase::ActiveGame, None, seats, cmd_dmg);
    let herta = project_match_summary_for_seat(&snap, 2).expect("Herta summary");
    assert_eq!(herta.winner_name, "Match Ongoing");
    assert_eq!(herta.reason, "Commander Damage (Match Ongoing)");
    assert_eq!(
        herta
            .standings
            .iter()
            .find(|s| s.seat == 0)
            .expect("seat 0")
            .commander_damage_dealt,
        21
    );

    let kafka = project_match_summary_for_seat(&snap, 1).expect("Kafka summary");
    assert_eq!(kafka.reason, "Player Conceded (Match Ongoing)");
}

#[test]
fn active_game_poison_and_empty_library_and_single_survivor_reasons() {
    let poison_seats = vec![
        make_seat(0, "Stelle", PlayerStatus::Active, 30),
        make_seat(1, "Kafka", PlayerStatus::Active, 25),
        make_seat(2, "Herta", PlayerStatus::Lost(LossReason::LethalPoison), 12),
    ];
    let poison_snap = make_snapshot(
        seat_id(2),
        SessionPhase::ActiveGame,
        None,
        poison_seats,
        Vec::new(),
    );
    assert_eq!(
        project_match_summary(&poison_snap)
            .expect("poison summary")
            .reason,
        "Poison Counters (Match Ongoing)"
    );

    let mill_seats = vec![
        make_seat(0, "Stelle", PlayerStatus::Active, 30),
        make_seat(
            1,
            "Kafka",
            PlayerStatus::Lost(LossReason::EmptyLibraryDraw),
            20,
        ),
    ];
    let mill_snap = make_snapshot(
        seat_id(1),
        SessionPhase::ActiveGame,
        None,
        mill_seats,
        Vec::new(),
    );
    let mill_summary = project_match_summary(&mill_snap).expect("mill summary");
    assert_eq!(mill_summary.winner_name, "Stelle");
    assert_eq!(mill_summary.reason, "Library Empty");
}

#[test]
fn game_over_last_player_standing_preserved() {
    let seats = vec![
        make_seat(0, "Stelle", PlayerStatus::Active, 18),
        make_seat(
            1,
            "Kafka",
            PlayerStatus::Lost(LossReason::ZeroOrLessLife),
            0,
        ),
    ];
    let snap = make_snapshot(
        seat_id(0),
        SessionPhase::GameOver {
            winner: Some(seat_id(0)),
        },
        Some(seat_id(0)),
        seats,
        Vec::new(),
    );
    let summary = project_match_summary(&snap).expect("game over summary");
    assert_eq!(summary.winner_name, "Stelle");
    assert_eq!(summary.reason, "Last Player Standing");
}
