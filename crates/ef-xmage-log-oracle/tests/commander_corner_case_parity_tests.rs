//! Expanded 4-player Commander corner-case parity tests for `ef-xmage-log-oracle`.
//!
//! Covers:
//! - CR 613 timestamp ordering, Humility/Dress Down overwrites, anthem + counters + P/T switching.
//! - CR 704 state-based actions across 4 seats (simultaneous lethal life, commander damage >= 21,
//!   poison >= 10, empty-library draw, 0-toughness, lethal marked damage, non-creature immunity,
//!   CR 800.4a elimination cleanup).
//! - CR 903 commander replacement & tax escalation (+2 per cast from command zone, death/exile
//!   redirect, decline, hand-bounce edge case, prevention shields, cross-seat isolation).
//! - Smart Auto-Pass with instant-speed priority interrupts across all 4 seats (APNAP wrap-around,
//!   all priority-granting steps, untap/cleanup silence, stack wars, parity with manual pass).
//! - Replay determinism, FNV-1a digest stability, pure-ASCII logs, and differential divergence
//!   detection across `LifeTotal`, `ZoneCount`, `PermanentCount`, `CounterCount`, `PowerToughness`,
//!   and `Elimination`.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_corpus::fnv1a_64;
use ef_mtg_rules::{
    BaseCharacteristics, CardDefId, Color, ColorIdentity, CommanderStatus, CommanderTracker,
    ContinuousEffect, CounterKind, DestroyReason, EffectModification, FormatRules, GameState,
    KeywordAbility, Layer, LibraryDrawState, LossReason, ObjectId, PermanentState, Phase, PlayerId,
    PlayerStatus, PriorityOutcome, PriorityState, PtSublayer, ReplacementEffect, ReplacementEvent,
    ReplacementKind, ReplacementOutcome, ReplacementState, SbaAction, StackItem, StackItemKind,
    TapState, TurnOrder, ZoneContents, ZoneId, ZoneKind, apply_replacement, evaluate_layers,
};
use ef_xmage_log_oracle::{
    DivergenceKind, ResponseOpportunity, TraceSnapshot, TraceZone, compare_snapshots,
    evaluate_autopass_scenario, run_commander_oracle_parity_json,
    run_commander_oracle_parity_result, run_commander_tax_and_replacement_suite,
    run_smart_autopass_parity_suite,
};

fn test_creature_base(
    object_id: u64,
    controller: u32,
    power: i32,
    toughness: i32,
) -> BaseCharacteristics {
    BaseCharacteristics {
        object_id: ObjectId(object_id),
        name: "Test Bear".to_owned(),
        controller: PlayerId(controller),
        types: vec!["Creature".to_owned(), "Bear".to_owned()],
        colors: ColorIdentity::from_color(Color::Green),
        keywords: BTreeSet::from([KeywordAbility::Vigilance, KeywordAbility::Trample]),
        power,
        toughness,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

fn test_permanent(
    object_id: u64,
    owner: u32,
    controller: u32,
    power: i32,
    toughness: i32,
    is_creature: bool,
) -> PermanentState {
    PermanentState {
        object_id: ObjectId(object_id),
        card_def_id: CardDefId::new(format!("card-{object_id}")),
        controller: PlayerId(controller),
        owner: PlayerId(owner),
        tapped_state: TapState::Untapped,
        counters: BTreeMap::new(),
        power,
        toughness,
        marked_damage: 0,
        is_creature,
    }
}

// ---------------------------------------------------------------------------
// CR 613: Timestamp, Humility/Dress Down overwrite, anthem, counters, P/T swap
// ---------------------------------------------------------------------------

#[test]
fn cr613_anthem_humility_counters_and_pt_switch_respect_sublayers_regardless_of_timestamp() {
    let mut base = test_creature_base(42, 1, 2, 5);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 3);
    let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 1);

    // Order A: Anthem (+2/+1) entered earlier (ts=10), Humility (1/1 + lose abilities) later (ts=20),
    // SwitchPt at ts=30. Sublayer order MUST be: 6 -> 7b (1/1) -> 7c (+2/+1 => 3/2) -> counters (+2/+2 => 5/4) -> 7d (4/5).
    let anthem_first = vec![
        ContinuousEffect {
            id: 3,
            source: ObjectId(300),
            timestamp: 30,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(42),
            effect: EffectModification::SwitchPt,
        },
        ContinuousEffect {
            id: 1,
            source: ObjectId(100),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(42),
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 1,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(200),
            timestamp: 20,
            layer: Layer::Ability,
            target: ObjectId(42),
            effect: EffectModification::RemoveAllKeywords,
        },
        ContinuousEffect {
            id: 4,
            source: ObjectId(200),
            timestamp: 20,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(42),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
    ];

    // Order B: Humility earlier (ts=10), Anthem later (ts=20), SwitchPt ts=30.
    // Final characteristics MUST match Order A (7b always precedes 7c).
    let humility_first = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(100),
            timestamp: 20,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(42),
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 1,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(200),
            timestamp: 10,
            layer: Layer::Ability,
            target: ObjectId(42),
            effect: EffectModification::RemoveAllKeywords,
        },
        ContinuousEffect {
            id: 4,
            source: ObjectId(200),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(42),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(300),
            timestamp: 30,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(42),
            effect: EffectModification::SwitchPt,
        },
    ];

    let out_a = evaluate_layers(&base, &anthem_first);
    let out_b = evaluate_layers(&base, &humility_first);
    assert_eq!((out_a.power, out_a.toughness), (4, 5));
    assert_eq!((out_b.power, out_b.toughness), (4, 5));
    assert!(out_a.keywords.is_empty());
    assert!(out_b.keywords.is_empty());
    assert_eq!(out_a.applied_effect_ids, vec![2, 4, 1, 3]);
    assert_eq!(out_b.applied_effect_ids, vec![2, 4, 1, 3]);

    // Verify differential snapshot comparator sees zero divergence on matching P/T
    // and flags a deliberate 1-point toughness mismatch.
    let mut ref_snap = TraceSnapshot::default();
    let mut ok_snap = TraceSnapshot::default();
    let mut bad_snap = TraceSnapshot::default();
    let _ = ref_snap.power_toughness.insert(
        ("playerA".to_owned(), "Test Bear".to_owned()),
        (out_a.power, out_a.toughness),
    );
    let _ = ok_snap.power_toughness.insert(
        ("playerA".to_owned(), "Test Bear".to_owned()),
        (out_b.power, out_b.toughness),
    );
    let _ = bad_snap.power_toughness.insert(
        ("playerA".to_owned(), "Test Bear".to_owned()),
        (out_b.power, out_b.toughness - 1),
    );
    assert!(compare_snapshots("cr613_a", &ref_snap, "cr613_b", &ok_snap).parity_passed);
    let div = compare_snapshots("cr613_a", &ref_snap, "cr613_bad", &bad_snap);
    assert!(!div.parity_passed);
    assert_eq!(
        div.first_divergence.as_ref().map(|d| d.kind),
        Some(DivergenceKind::PowerToughness)
    );
}

#[test]
fn cr613_timestamp_orders_competing_layer6_and_layer7b_overwrites() {
    let base = test_creature_base(77, 2, 3, 4);

    // Dress Down (RemoveAllKeywords) at ts=10, then grant Flying at ts=20 -> Flying survives.
    let grant_after_wipe = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(701),
            timestamp: 10,
            layer: Layer::Ability,
            target: ObjectId(77),
            effect: EffectModification::RemoveAllKeywords,
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(702),
            timestamp: 20,
            layer: Layer::Ability,
            target: ObjectId(77),
            effect: EffectModification::GrantKeyword(KeywordAbility::Flying),
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(703),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(77),
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        ContinuousEffect {
            id: 4,
            source: ObjectId(704),
            timestamp: 20,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(77),
            effect: EffectModification::SetBasePt {
                power: 5,
                toughness: 5,
            },
        },
    ];
    let res_grant_last = evaluate_layers(&base, &grant_after_wipe);
    assert_eq!(
        res_grant_last.keywords,
        BTreeSet::from([KeywordAbility::Flying])
    );
    assert_eq!((res_grant_last.power, res_grant_last.toughness), (5, 5));

    // Reversed timestamps: Flying granted at ts=10, Dress Down at ts=20 -> 0 keywords, 1/1.
    let mut wipe_after_grant = grant_after_wipe;
    wipe_after_grant[0].timestamp = 20;
    wipe_after_grant[1].timestamp = 10;
    wipe_after_grant[2].timestamp = 20;
    wipe_after_grant[3].timestamp = 10;
    let res_wipe_last = evaluate_layers(&base, &wipe_after_grant);
    assert!(res_wipe_last.keywords.is_empty());
    assert_eq!((res_wipe_last.power, res_wipe_last.toughness), (1, 1));

    // Reordering the input slice MUST yield byte-identical EffectiveCharacteristics.
    let mut reversed = wipe_after_grant.clone();
    reversed.reverse();
    assert_eq!(res_wipe_last, evaluate_layers(&base, &reversed));
}

#[test]
fn cr613_double_pt_switch_restores_stats_and_ignores_other_targets() {
    let mut base = test_creature_base(11, 3, 1, 6);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);

    let effects = vec![
        ContinuousEffect {
            id: 1,
            source: ObjectId(801),
            timestamp: 5,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(999), // different object, must be ignored
            effect: EffectModification::ModifyPt {
                power_delta: 99,
                toughness_delta: 99,
            },
        },
        ContinuousEffect {
            id: 2,
            source: ObjectId(802),
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(11),
            effect: EffectModification::SwitchPt,
        },
        ContinuousEffect {
            id: 3,
            source: ObjectId(803),
            timestamp: 20,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target: ObjectId(11),
            effect: EffectModification::SwitchPt,
        },
    ];
    let out = evaluate_layers(&base, &effects);
    // 1/6 + (+2/+2) = 3/8 -> swap -> 8/3 -> swap -> 3/8.
    assert_eq!((out.power, out.toughness), (3, 8));
    assert_eq!(out.applied_effect_ids, vec![2, 3]);
}

// ---------------------------------------------------------------------------
// CR 704: State-based actions across 4 seats
// ---------------------------------------------------------------------------

#[test]
fn cr704_four_seat_simultaneous_losses_and_creature_sbas_with_cleanup() {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("4p game");

    // Seat 1: lethal life (0)
    state.players.get_mut(&PlayerId(1)).expect("p1").life = 0;
    // Seat 2: 21 commander combat damage from seat 4's commander while life is still positive
    let cmdr_p4 = ObjectId(9004);
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(PlayerId(2), cmdr_p4, 21);
    // Seat 3: 10 poison counters
    state
        .players
        .get_mut(&PlayerId(3))
        .expect("p3")
        .poison_counters = 10;
    // Seat 4: alive with empty-library draw still Normal
    assert_eq!(
        state
            .players
            .get(&PlayerId(4))
            .expect("p4")
            .library_draw_state,
        LibraryDrawState::Normal
    );

    // Add battlefield & graveyards so CR 800.4a cleanup and DestroyPermanent are verified.
    let mut bf = ZoneContents::new(ZoneId(10), ZoneKind::Battlefield, None);
    bf.push_top(ObjectId(501)); // owned by p1
    bf.push_top(ObjectId(502)); // owned by p4, stolen by p2 (must return to p4!)
    bf.push_top(ObjectId(503)); // creature owned by p4 reduced to 0 toughness via -1/-1 counters
    bf.push_top(ObjectId(504)); // non-creature artifact with toughness=0 (immune to CR 704.5f)
    bf.push_top(ObjectId(505)); // creature owned by p4 with lethal marked damage
    let _ = state.zones.insert(ZoneId(10), bf);
    let _ = state.zones.insert(
        ZoneId(24),
        ZoneContents::new(ZoneId(24), ZoneKind::Graveyard, Some(PlayerId(4))),
    );

    let _ = state
        .permanents
        .insert(ObjectId(501), test_permanent(501, 1, 1, 2, 2, true));
    let _ = state
        .permanents
        .insert(ObjectId(502), test_permanent(502, 4, 2, 3, 3, true));
    let mut zero_t = test_permanent(503, 4, 4, 2, 2, true);
    let _ = zero_t.counters.insert(CounterKind::MinusOneMinusOne, 2);
    let _ = state.permanents.insert(ObjectId(503), zero_t);
    let _ = state
        .permanents
        .insert(ObjectId(504), test_permanent(504, 4, 4, 0, 0, false));
    let mut lethal_dmg = test_permanent(505, 4, 4, 3, 3, true);
    lethal_dmg.marked_damage = 3;
    let _ = state.permanents.insert(ObjectId(505), lethal_dmg);

    // Push a spell controlled by eliminated player 1 onto the stack.
    state.stack.push(StackItem {
        id: ObjectId(601),
        kind: StackItemKind::Spell {
            object_id: ObjectId(601),
            controller: PlayerId(1),
            card_def_id: CardDefId::new("bolt"),
        },
    });

    let actions = state.check_state_based_actions();
    assert!(actions.contains(&SbaAction::PlayerLoses {
        player: PlayerId(1),
        reason: LossReason::ZeroOrLessLife,
    }));
    assert!(actions.contains(&SbaAction::PlayerLoses {
        player: PlayerId(2),
        reason: LossReason::LethalCommanderDamage(cmdr_p4),
    }));
    assert!(actions.contains(&SbaAction::PlayerLoses {
        player: PlayerId(3),
        reason: LossReason::LethalPoison,
    }));
    assert!(actions.contains(&SbaAction::DestroyPermanent {
        object_id: ObjectId(503),
        reason: DestroyReason::ZeroOrLessToughness,
    }));
    assert!(actions.contains(&SbaAction::DestroyPermanent {
        object_id: ObjectId(505),
        reason: DestroyReason::LethalDamage,
    }));
    assert!(
        !actions.iter().any(|a| matches!(
            a,
            SbaAction::DestroyPermanent { object_id, .. } if *object_id == ObjectId(504)
        )),
        "non-creature permanent must not die to CR 704.5f"
    );

    // Verify deterministic JSON snapshot roundtrip before applying SBAs.
    let snap_before = state.to_snapshot_json().expect("json before");
    assert!(snap_before.is_ascii());
    let reloaded = GameState::from_snapshot_json(&snap_before).expect("reload");
    assert_eq!(reloaded, state);

    state.apply_sba(&actions);

    assert_eq!(
        state.players.get(&PlayerId(1)).expect("p1").status,
        PlayerStatus::Lost(LossReason::ZeroOrLessLife)
    );
    assert_eq!(
        state.players.get(&PlayerId(2)).expect("p2").status,
        PlayerStatus::Lost(LossReason::LethalCommanderDamage(cmdr_p4))
    );
    assert_eq!(
        state.players.get(&PlayerId(3)).expect("p3").status,
        PlayerStatus::Lost(LossReason::LethalPoison)
    );
    assert_eq!(
        state.players.get(&PlayerId(4)).expect("p4").status,
        PlayerStatus::Active
    );
    // p1's owned permanent removed; p4's stolen permanent returned to p4; p1's stack spell removed.
    assert!(!state.permanents.contains_key(&ObjectId(501)));
    assert_eq!(
        state
            .permanents
            .get(&ObjectId(502))
            .expect("returned")
            .controller,
        PlayerId(4)
    );
    assert!(state.permanents.contains_key(&ObjectId(504)));
    assert!(!state.permanents.contains_key(&ObjectId(503)));
    assert!(!state.permanents.contains_key(&ObjectId(505)));
    assert!(state.stack.is_empty());
    let gy4 = state.zones.get(&ZoneId(24)).expect("gy4");
    assert!(gy4.contains(ObjectId(503)));
    assert!(gy4.contains(ObjectId(505)));
    assert_eq!(state.turn_order.apnap_order(), vec![PlayerId(4)]);
}

#[test]
fn cr704_single_seat_dual_lethal_records_life_loss_and_tracks_commander_damage() {
    // Note: in `ef-mtg-rules/src/state.rs`, `check_state_based_actions()` short-circuits
    // per player via `continue` after checking `life <= 0`, so both reasons are not
    // emitted simultaneously in the same Vec for a single seat. Verify the exact current
    // contract AND confirm `commander_tracker` independently detects >= 21.
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("4p game");
    let cmdr = ObjectId(9100);
    state.players.get_mut(&PlayerId(1)).expect("p1").life = -2;
    let _ = state
        .commander_tracker
        .record_commander_combat_damage(PlayerId(1), cmdr, 21);

    let actions = state.check_state_based_actions();
    assert_eq!(
        actions,
        vec![SbaAction::PlayerLoses {
            player: PlayerId(1),
            reason: LossReason::ZeroOrLessLife,
        }]
    );
    assert_eq!(
        state.commander_tracker.lethal_commander_damage(PlayerId(1)),
        Some((cmdr, 21))
    );
}

#[test]
fn cr704_empty_library_draw_and_snapshot_divergence_detection_for_legend_and_tokens() {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("4p game");
    state
        .players
        .get_mut(&PlayerId(3))
        .expect("p3")
        .library_draw_state = LibraryDrawState::DrewFromEmpty;
    let actions = state.check_state_based_actions();
    assert_eq!(
        actions,
        vec![SbaAction::PlayerLoses {
            player: PlayerId(3),
            reason: LossReason::EmptyLibraryDraw,
        }]
    );

    // Differential oracle detects mismatches for legend rule permanent count, token exile zone
    // count, counter count, and elimination status across 4 seats.
    let mut reference = TraceSnapshot::default();
    let mut candidate = TraceSnapshot::default();
    let _ = reference.permanent_counts.insert(
        ("playerA".to_owned(), "Atraxa, Praetors' Voice".to_owned()),
        1,
    );
    let _ = candidate.permanent_counts.insert(
        ("playerA".to_owned(), "Atraxa, Praetors' Voice".to_owned()),
        2,
    );
    let _ = reference
        .zone_counts
        .insert(("playerB".to_owned(), TraceZone::Exile), 1);
    let _ = candidate
        .zone_counts
        .insert(("playerB".to_owned(), TraceZone::Exile), 0);
    let _ = reference.counters.insert(
        (
            "playerC".to_owned(),
            "Commander".to_owned(),
            "tax".to_owned(),
        ),
        4,
    );
    let _ = candidate.counters.insert(
        (
            "playerC".to_owned(),
            "Commander".to_owned(),
            "tax".to_owned(),
        ),
        2,
    );
    let _ = reference.eliminated.insert("playerD".to_owned());

    let diff = compare_snapshots("sba_ref", &reference, "sba_cand", &candidate);
    assert!(!diff.parity_passed);
    let kinds: BTreeSet<DivergenceKind> = diff.divergences.iter().map(|d| d.kind).collect();
    assert!(kinds.contains(&DivergenceKind::ZoneCount));
    assert!(kinds.contains(&DivergenceKind::PermanentCount));
    assert!(kinds.contains(&DivergenceKind::CounterCount));
    assert!(kinds.contains(&DivergenceKind::Elimination));
}

// ---------------------------------------------------------------------------
// CR 903: Commander replacement, tax scaling, bounce edge case, shields
// ---------------------------------------------------------------------------

#[test]
fn cr903_commander_tax_scales_plus_two_per_cast_with_seat_isolation() {
    let mut tracker = CommanderTracker::new();
    let cmdrs = [
        ObjectId(1001),
        ObjectId(1002),
        ObjectId(1003),
        ObjectId(1004),
    ];

    // Repeated cast -> death/exile -> redirect cycles across all 4 seats.
    for cast_round in 1..=3_u32 {
        let tax = tracker.record_cast_from_command_zone(cmdrs[0]);
        assert_eq!(tax, cast_round * 2);
        // Other seats' commanders remain strictly isolated at 0.
        for &other in &cmdrs[1..] {
            assert_eq!(tracker.commander_tax(other), 0);
        }

        let mut effects = vec![ReplacementEffect {
            id: u64::from(cast_round),
            source: cmdrs[0],
            target: cmdrs[0],
            kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
            state: ReplacementState::Active,
        }];
        let dest = if cast_round % 2 == 1 {
            ZoneKind::Graveyard
        } else {
            ZoneKind::Exile
        };
        let outcome = apply_replacement(
            ReplacementEvent::ZoneChange {
                object_id: cmdrs[0],
                commander_status: CommanderStatus::Commander,
                from: ZoneKind::Battlefield,
                to: dest,
            },
            &mut effects,
        );
        assert!(matches!(
            outcome,
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange {
                    to: ZoneKind::Command,
                    ..
                },
                ..
            }
        ));
    }

    // Bounce-to-hand note: `ef-mtg-rules` ReplacementKind::CommanderDeathOrExileToCommandZone
    // currently intercepts only Graveyard and Exile (CR 903.9a), returning Unchanged for Hand.
    let mut bounce_effects = vec![ReplacementEffect {
        id: 99,
        source: cmdrs[0],
        target: cmdrs[0],
        kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
        state: ReplacementState::Active,
    }];
    let bounce_outcome = apply_replacement(
        ReplacementEvent::ZoneChange {
            object_id: cmdrs[0],
            commander_status: CommanderStatus::Commander,
            from: ZoneKind::Battlefield,
            to: ZoneKind::Hand,
        },
        &mut bounce_effects,
    );
    assert!(matches!(
        bounce_outcome,
        ReplacementOutcome::Unchanged(ReplacementEvent::ZoneChange {
            to: ZoneKind::Hand,
            ..
        })
    ));
    // Re-casting from hand does not increment tax; seat 0 stays at 6.
    assert_eq!(tracker.commander_tax(cmdrs[0]), 6);
}

#[test]
fn cr903_prevention_shield_consumes_once_and_partial_prevention_reduces_damage() {
    let target = ObjectId(777);
    let mut effects = vec![ReplacementEffect {
        id: 1,
        source: ObjectId(778),
        target,
        kind: ReplacementKind::ShieldPreventAllOnce,
        state: ReplacementState::Active,
    }];

    let first = apply_replacement(
        ReplacementEvent::Damage { target, amount: 12 },
        &mut effects,
    );
    assert!(matches!(first, ReplacementOutcome::PreventedAll { .. }));
    assert_eq!(effects[0].state, ReplacementState::Consumed);

    let second = apply_replacement(
        ReplacementEvent::Damage { target, amount: 12 },
        &mut effects,
    );
    assert!(matches!(
        second,
        ReplacementOutcome::Unchanged(ReplacementEvent::Damage { amount: 12, .. })
    ));

    let mut partial_effects = vec![ReplacementEffect {
        id: 2,
        source: ObjectId(779),
        target,
        kind: ReplacementKind::PreventDamage { amount: 4 },
        state: ReplacementState::Active,
    }];
    let partial = apply_replacement(
        ReplacementEvent::Damage { target, amount: 7 },
        &mut partial_effects,
    );
    assert!(matches!(
        partial,
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::Damage { amount: 3, .. },
            ..
        }
    ));
}

// ---------------------------------------------------------------------------
// Smart Auto-Pass with instant-speed priority interrupts across 4 seats
// ---------------------------------------------------------------------------

#[test]
fn smart_autopass_handles_reverse_apnap_interrupt_and_all_priority_steps() {
    // `evaluate_autopass_scenario` visits opportunities strictly in APNAP order starting at
    // active seat 0, and preserves parity with manual pass regardless of input slice order.
    let reverse_opps = [
        ResponseOpportunity {
            seat: 3,
            step_label: "precombat_main".to_owned(),
            stack_non_empty: false,
            reason: "seat3_instant_interrupt".to_owned(),
        },
        ResponseOpportunity {
            seat: 0,
            step_label: "precombat_main".to_owned(),
            stack_non_empty: true,
            reason: "seat0_counter_after_pass".to_owned(),
        },
    ];
    let rev = evaluate_autopass_scenario("reverse_apnap_wrap", &reverse_opps);
    assert!(rev.parity_passed);
    assert_eq!(rev.expected_responses, 2);
    assert_eq!(rev.smart_responses_caught, 2);
    assert_eq!(rev.missed_responses, 0);
    assert_eq!(rev.stopped_windows.len(), 2);
    assert!(rev.stopped_windows[0].starts_with("seat=0:step=precombat_main:"));
    assert!(rev.stopped_windows[1].starts_with("seat=3:step=precombat_main:"));
    assert!(rev.stopped_windows.iter().all(|w| w.is_ascii()));

    // Verify true reverse APNAP wrap-around on `PriorityState`:
    // Seat 1 (active) passes -> Seat 2 passes -> Seat 3 passes -> Seat 4 casts instant
    // (`record_action()` resets consecutive passes to 0) -> Seat 1 gets priority back and
    // counters -> Seats 2, 3, 4 pass -> top of stack resolves.
    let turn_order =
        TurnOrder::new(vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]).expect("4 seats");
    let apnap = turn_order.apnap_order();
    let mut prio = PriorityState::new();
    prio.grant_to_active(turn_order.active_player());
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(2))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(3))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(4))
    );
    assert_eq!(prio.consecutive_passes(), 3);
    // Seat 4 casts an instant: resets pass counter and wraps priority to Seat 1.
    prio.record_action();
    assert_eq!(prio.consecutive_passes(), 0);
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(1))
    );
    // Seat 1 counters: resets pass counter again so seats 2, 3, 4 all get a response window.
    prio.record_action();
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(2))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(3))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::NextPlayer(PlayerId(4))
    );
    assert_eq!(
        prio.pass_priority(&apnap),
        PriorityOutcome::ResolveTopOrAdvanceStep
    );

    // Verify untap and cleanup grant zero normal priority (CR 502.4, CR 514.3).
    let illegal_window_opps = [
        ResponseOpportunity {
            seat: 1,
            step_label: "untap".to_owned(),
            stack_non_empty: false,
            reason: "no_priority_untap".to_owned(),
        },
        ResponseOpportunity {
            seat: 2,
            step_label: "cleanup".to_owned(),
            stack_non_empty: false,
            reason: "no_priority_cleanup".to_owned(),
        },
    ];
    let silent = evaluate_autopass_scenario("untap_cleanup_silent", &illegal_window_opps);
    assert!(silent.parity_passed);
    assert_eq!(silent.expected_responses, 0);
    assert_eq!(silent.smart_priority_stops, 0);
    assert_eq!(silent.passes_saved, silent.manual_priority_stops);
    assert_eq!(
        Phase::ALL_IN_ORDER
            .iter()
            .filter(|p| p.grants_normal_priority())
            .count(),
        10
    );
}

#[test]
fn smart_autopass_and_oracle_reports_are_pure_ascii_and_digest_stable() {
    let ap1 = run_smart_autopass_parity_suite();
    let ap2 = run_smart_autopass_parity_suite();
    assert_eq!(ap1, ap2);
    assert_eq!(ap1.digest_hex, ap2.digest_hex);
    assert!(ap1.all_passed);

    let tax1 = run_commander_tax_and_replacement_suite();
    let tax2 = run_commander_tax_and_replacement_suite();
    assert_eq!(tax1, tax2);
    assert!(tax1.all_passed);

    let r1 = run_commander_oracle_parity_result().expect("oracle parity ok");
    let j1 = run_commander_oracle_parity_json().expect("json 1");
    let j2 = run_commander_oracle_parity_json().expect("json 2");
    assert_eq!(j1, j2);
    assert!(j1.is_ascii(), "oracle parity JSON log must be pure ASCII");
    assert_eq!(r1.report_digest_hex.len(), 16);
    assert!(
        r1.report_digest_hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    );
    assert_ne!(fnv1a_64(j1.as_bytes()), 0);
}
