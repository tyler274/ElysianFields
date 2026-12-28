//! E2E tests for CR 714 Sagas (including Read Ahead) and CR 704.5d/j/q zone-level SBAs.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::ids::{CardDefId, ObjectId, PlayerId, ZoneId};
use ef_mtg_rules::saga::{
    RULE_SAGA_READ_AHEAD, RULE_SAGA_SACRIFICE, SagaError, SagaState, apply_saga_sacrifice_sbas,
    check_saga_sacrifice_sbas,
};
use ef_mtg_rules::state::{CounterKind, FormatRules, GameState, PermanentState, TapState};
use ef_mtg_rules::turn::Phase;
use ef_mtg_rules::zones::{
    RULE_COUNTER_ANNIHILATION, RULE_LEGEND_RULE, RULE_TOKEN_EVAPORATION, ZoneContents, ZoneKind,
    ZoneSbaError, annihilate_plus_minus_counters, apply_counter_annihilation,
    evaporate_tokens_in_zone, select_legend_rule_survivor,
};

fn p(id: u32) -> PlayerId {
    PlayerId(id)
}

fn o(id: u64) -> ObjectId {
    ObjectId(id)
}

fn z(id: u64) -> ZoneId {
    ZoneId(id)
}

#[test]
fn saga_read_ahead_skips_earlier_chapters_and_advances_exact_sequence() {
    let mut saga = SagaState::new(3, [(1, "Scry"), (2, "Draw"), (3, "Deal Damage")]);
    let entry = saga
        .enter_with_read_ahead(o(101), p(1), 2)
        .expect("read ahead chapter 2 should succeed");

    assert_eq!(entry.rule, RULE_SAGA_READ_AHEAD);
    assert_eq!(entry.skipped_chapters, vec![1]);
    assert_eq!(entry.triggered.chapter, 2);
    assert_eq!(entry.triggered.label, "Draw");
    assert_eq!(saga.lore_counters, 2);
    assert!(!saga.final_chapter_on_stack);
    assert!(!saga.should_sacrifice_sba());

    // Non-precombat phases must not advance Saga lore counters.
    assert!(
        saga.advance_on_precombat_main(o(101), p(1), Phase::PostcombatMain)
            .is_empty()
    );
    assert_eq!(saga.lore_counters, 2);

    // Precombat main triggers ONLY chapter 3 and holds final_chapter_on_stack.
    let next = saga.advance_on_precombat_main(o(101), p(1), Phase::PrecombatMain);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].chapter, 3);
    assert_eq!(next[0].label, "Deal Damage");
    assert!(saga.final_chapter_on_stack);
    assert!(
        !saga.should_sacrifice_sba(),
        "must never sacrifice while final chapter is on the stack"
    );

    // Additional lore beyond final chapter must not re-trigger prior chapters.
    assert!(saga.advance_lore(o(101), p(1), 2).is_empty());
    assert_eq!(saga.lore_counters, 5);
    assert!(!saga.should_sacrifice_sba());

    // Once final chapter resolves, sacrifice SBA fires.
    saga.mark_final_chapter_resolved();
    assert!(saga.should_sacrifice_sba());
    let sbas = check_saga_sacrifice_sbas([(o(101), p(1), &saga)]);
    assert_eq!(sbas.len(), 1);
    assert_eq!(sbas[0].rule, RULE_SAGA_SACRIFICE);
    assert_eq!(sbas[0].object_id, o(101));
}

#[test]
fn saga_read_ahead_to_final_chapter_waits_for_resolution_before_sacrifice() {
    let mut state = GameState::new_game(FormatRules::Commander, vec![p(1), p(2)]).expect("state");
    let saga_id = o(202);
    let mut bf = ZoneContents::new(z(1), ZoneKind::Battlefield, None);
    bf.push_top(saga_id);
    let _ = state.zones.insert(z(1), bf);
    let gy = ZoneContents::new(z(2), ZoneKind::Graveyard, Some(p(1)));
    let _ = state.zones.insert(z(2), gy);
    let _ = state.permanents.insert(
        saga_id,
        PermanentState {
            object_id: saga_id,
            card_def_id: CardDefId("saga_final".to_owned()),
            controller: p(1),
            owner: p(1),
            tapped_state: TapState::Untapped,
            counters: BTreeMap::new(),
            power: 0,
            toughness: 0,
            marked_damage: 0,
            is_creature: false,
        },
    );

    let mut saga = SagaState::with_chapters(4);
    let entry = saga
        .enter_with_read_ahead(saga_id, p(1), 4)
        .expect("read ahead to final chapter");
    assert_eq!(entry.skipped_chapters, vec![1, 2, 3]);
    assert_eq!(entry.triggered.chapter, 4);
    assert!(saga.final_chapter_on_stack);
    assert!(check_saga_sacrifice_sbas([(saga_id, p(1), &saga)]).is_empty());

    saga.mark_final_chapter_resolved();
    let sbas = check_saga_sacrifice_sbas([(saga_id, p(1), &saga)]);
    assert_eq!(sbas.len(), 1);
    let moved = apply_saga_sacrifice_sbas(&mut state, &sbas);
    assert_eq!(moved, vec![saga_id]);
    assert!(!state.permanents.contains_key(&saga_id));
    assert!(state.zones.get(&z(2)).expect("gy").contains(saga_id));
}

#[test]
fn saga_read_ahead_rejects_invalid_inputs() {
    let mut empty = SagaState::with_chapters(0);
    assert_eq!(
        empty.enter_with_read_ahead(o(1), p(1), 1),
        Err(SagaError::EmptySagaChapters)
    );

    let mut saga = SagaState::with_chapters(3);
    assert_eq!(
        saga.enter_with_read_ahead(o(1), p(1), 0),
        Err(SagaError::InvalidReadAheadChapter {
            chosen: 0,
            chapter_count: 3,
        })
    );
    assert_eq!(
        saga.enter_with_read_ahead(o(1), p(1), 4),
        Err(SagaError::InvalidReadAheadChapter {
            chosen: 4,
            chapter_count: 3,
        })
    );

    let _ = saga.advance_on_etb(o(1), p(1));
    assert_eq!(
        saga.enter_with_read_ahead(o(1), p(1), 2),
        Err(SagaError::AlreadyEntered { current_lore: 1 })
    );
}

#[test]
fn saga_lore_jump_triggers_exact_ascending_chapters() {
    let mut saga = SagaState::with_chapters(3);
    let triggers = saga.advance_lore(o(55), p(2), 3);
    let nums: Vec<u32> = triggers.iter().map(|t| t.chapter).collect();
    assert_eq!(nums, vec![1, 2, 3]);
    assert!(saga.final_chapter_on_stack);
    assert!(!saga.should_sacrifice_sba());

    let drained = saga.drain_triggered_chapters();
    assert_eq!(drained.len(), 3);
    assert!(saga.drain_triggered_chapters().is_empty());

    saga.mark_final_chapter_resolved();
    assert!(saga.should_sacrifice_sba());
}

#[test]
fn saga_lore_advance_saturates_at_u32_max() {
    let mut saga = SagaState::with_chapters(2);
    let first = saga.advance_lore(o(77), p(1), u32::MAX);
    assert_eq!(first.len(), 2);
    assert_eq!(saga.lore_counters, u32::MAX);
    assert!(saga.advance_lore(o(77), p(1), 1).is_empty());
    assert_eq!(saga.lore_counters, u32::MAX);
}

#[test]
fn cr704_5d_token_evaporation_guards_battlefield_and_clears_other_zones() {
    let tokens: BTreeSet<ObjectId> = [o(10), o(20)].into_iter().collect();

    // Battlefield MUST preserve all tokens.
    let mut battlefield = ZoneContents::new(z(1), ZoneKind::Battlefield, None);
    battlefield.push_top(o(1));
    battlefield.push_top(o(10));
    battlefield.push_top(o(20));
    let bf_out = evaporate_tokens_in_zone(&mut battlefield, &tokens);
    assert_eq!(bf_out.rule, RULE_TOKEN_EVAPORATION);
    assert!(bf_out.evaporated.is_empty());
    assert_eq!(bf_out.preserved_on_battlefield, vec![o(10), o(20)]);
    assert_eq!(battlefield.objects(), &[o(1), o(10), o(20)]);

    // Every non-battlefield zone evaporates tokens while preserving non-token order.
    for (idx, kind) in [
        ZoneKind::Library,
        ZoneKind::Hand,
        ZoneKind::Graveyard,
        ZoneKind::Stack,
        ZoneKind::Exile,
        ZoneKind::Command,
    ]
    .into_iter()
    .enumerate()
    {
        let mut zone = ZoneContents::new(z((idx + 2) as u64), kind, Some(p(1)));
        zone.push_top(o(2));
        zone.push_top(o(10));
        zone.push_top(o(3));
        zone.push_top(o(20));
        zone.push_top(o(4));

        let out = evaporate_tokens_in_zone(&mut zone, &tokens);
        assert_eq!(out.rule, RULE_TOKEN_EVAPORATION);
        assert_eq!(out.zone_kind, kind);
        assert_eq!(out.evaporated, vec![o(10), o(20)]);
        assert!(out.preserved_on_battlefield.is_empty());
        assert_eq!(zone.objects(), &[o(2), o(3), o(4)]);
    }
}

#[test]
fn cr704_5j_legend_rule_requires_explicit_valid_survivor() {
    assert_eq!(
        select_legend_rule_survivor(p(1), "Relic Keeper", &[], o(1)),
        Err(ZoneSbaError::EmptyLegendGroup)
    );
    assert_eq!(
        select_legend_rule_survivor(p(1), "Relic Keeper", &[o(1), o(2)], o(9)),
        Err(ZoneSbaError::InvalidLegendSurvivor {
            controller: p(1),
            name: "Relic Keeper".to_owned(),
            chosen: o(9),
        })
    );

    let out =
        select_legend_rule_survivor(p(1), "Relic Keeper", &[o(30), o(10), o(20), o(10)], o(20))
            .expect("valid chosen survivor");
    assert_eq!(out.rule, RULE_LEGEND_RULE);
    assert_eq!(out.controller, p(1));
    assert_eq!(out.kept_survivor, o(20));
    assert_eq!(out.sent_to_graveyard, vec![o(10), o(30)]);

    // Single unique legend results in zero graveyard moves.
    let single =
        select_legend_rule_survivor(p(2), "Sole Regent", &[o(7), o(7)], o(7)).expect("single ok");
    assert!(single.sent_to_graveyard.is_empty());
}

#[test]
fn cr704_5q_counter_annihilation_handles_pairs_and_extremes() {
    let eq = annihilate_plus_minus_counters(5, 5);
    assert_eq!(eq.rule, RULE_COUNTER_ANNIHILATION);
    assert_eq!(eq.annihilated_pairs, 5);
    assert_eq!(eq.remaining_plus_one, 0);
    assert_eq!(eq.remaining_minus_one, 0);

    let max = annihilate_plus_minus_counters(u32::MAX, u32::MAX);
    assert_eq!(max.annihilated_pairs, u32::MAX);
    assert_eq!(max.remaining_plus_one, 0);
    assert_eq!(max.remaining_minus_one, 0);

    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 4);
    let _ = counters.insert(CounterKind::MinusOneMinusOne, 7);
    let _ = counters.insert(CounterKind::Loyalty, 3);
    let applied = apply_counter_annihilation(&mut counters);
    assert_eq!(applied.annihilated_pairs, 4);
    assert_eq!(applied.remaining_plus_one, 0);
    assert_eq!(applied.remaining_minus_one, 3);
    assert!(!counters.contains_key(&CounterKind::PlusOnePlusOne));
    assert_eq!(counters.get(&CounterKind::MinusOneMinusOne), Some(&3));
    assert_eq!(counters.get(&CounterKind::Loyalty), Some(&3));
}
