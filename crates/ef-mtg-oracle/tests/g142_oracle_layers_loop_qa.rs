//! G142.19 QA regression tests for `ef-mtg-oracle` covering:
//! - CR 613 continuous-effect layer classification (`1..=7`) and runtime evaluation
//!   with timestamp ties, permutation invariance, counter ordering, and overflow bounds.
//! - Replacement-effect application lifecycle, CR 903.9a/b redirection, single-use
//!   consumption, and bounded CR 614.5 step-cap termination.
//! - Mandatory-loop boundary verification and deterministic serialized replay digests.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_oracle::{OracleIr, compile_oracle_text};
use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, CommanderStatus, ContinuousEffect, CounterKind,
    EffectModification, KeywordAbility, Layer, ObjectId, PlayerId, PtSublayer, ReplacementEffect,
    ReplacementEvent, ReplacementKind, ReplacementOutcome, ReplacementState, ZoneKind,
    apply_commander_hand_or_library_replacement, apply_replacement, evaluate_layers,
};

fn base_creature(object_id: ObjectId, controller: PlayerId) -> BaseCharacteristics {
    let mut keywords = BTreeSet::new();
    let _ = keywords.insert(KeywordAbility::Vigilance);
    BaseCharacteristics {
        object_id,
        name: "Base Bear".to_owned(),
        controller,
        types: vec!["Creature".to_owned(), "Bear".to_owned()],
        colors: ColorIdentity::from_color(Color::Green),
        keywords,
        power: 2,
        toughness: 2,
        counters: BTreeMap::new(),
        text_tags: Vec::new(),
    }
}

#[test]
fn oracle_compiler_classifies_all_seven_cr613_layers_and_replacements() {
    let cases: &[(u8, &str)] = &[
        (
            1,
            "You may have this creature enter as a copy of any creature on the battlefield.",
        ),
        (2, "Gain control of target creature."),
        (
            3,
            "Change the text of target spell by replacing all instances of one color word.",
        ),
        (4, "Nonbasic lands are Mountains."),
        (
            5,
            "All spells and permanents are the chosen color in addition to their other colors.",
        ),
        (
            6,
            "All creatures lose all abilities and have base power and toughness 1/1.",
        ),
        (7, "Target creature gets +2/+2 until end of turn."),
    ];

    for &(expected_layer, oracle) in cases {
        let (ir, metrics) = compile_oracle_text(oracle);
        assert_eq!(ir.len(), 1, "expected single clause for: {oracle}");
        assert_eq!(metrics.fallback_clauses, 0);
        assert!(
            matches!(
                &ir[0],
                OracleIr::ContinuousLayerEffect { layer, .. } if *layer == expected_layer
            ),
            "expected layer {expected_layer} for '{oracle}', got {:?}",
            ir[0]
        );
    }

    let replacement = "If a creature would die, exile it instead.";
    let (rep_ir, rep_metrics) = compile_oracle_text(replacement);
    assert_eq!(rep_metrics.fallback_clauses, 0);
    assert!(matches!(&rep_ir[0], OracleIr::ReplacementSpec(_)));
}

#[test]
fn cr613_full_seven_layer_pipeline_is_ordered_and_permutation_invariant() {
    let target = ObjectId(42);
    let src = ObjectId(100);
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let mut base = base_creature(target, p1);
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 2);
    let _ = base.counters.insert(CounterKind::MinusOneMinusOne, 1);

    let mut copied_keywords = BTreeSet::new();
    let _ = copied_keywords.insert(KeywordAbility::Flying);

    let effects = vec![
        ContinuousEffect {
            id: 74,
            source: src,
            timestamp: 1,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target,
            effect: EffectModification::SwitchPt,
        },
        ContinuousEffect {
            id: 73,
            source: src,
            timestamp: 2,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target,
            effect: EffectModification::ModifyPt {
                power_delta: 3,
                toughness_delta: 0,
            },
        },
        ContinuousEffect {
            id: 72,
            source: src,
            timestamp: 3,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target,
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 1,
            },
        },
        ContinuousEffect {
            id: 71,
            source: src,
            timestamp: 4,
            layer: Layer::PowerToughness(PtSublayer::CharacteristicDefining),
            target,
            effect: EffectModification::SetCharacteristicDefiningPt {
                power: 5,
                toughness: 6,
            },
        },
        ContinuousEffect {
            id: 61,
            source: src,
            timestamp: 5,
            layer: Layer::Ability,
            target,
            effect: EffectModification::RemoveAllKeywords,
        },
        ContinuousEffect {
            id: 62,
            source: src,
            timestamp: 6,
            layer: Layer::Ability,
            target,
            effect: EffectModification::GrantKeyword(KeywordAbility::Haste),
        },
        ContinuousEffect {
            id: 51,
            source: src,
            timestamp: 7,
            layer: Layer::Color,
            target,
            effect: EffectModification::AddColor(Color::Red),
        },
        ContinuousEffect {
            id: 41,
            source: src,
            timestamp: 8,
            layer: Layer::Type,
            target,
            effect: EffectModification::AddType("Construct".to_owned()),
        },
        ContinuousEffect {
            id: 31,
            source: src,
            timestamp: 9,
            layer: Layer::Text,
            target,
            effect: EffectModification::AddTextTag("color_hacked".to_owned()),
        },
        ContinuousEffect {
            id: 21,
            source: src,
            timestamp: 10,
            layer: Layer::Control,
            target,
            effect: EffectModification::ChangeController(p2),
        },
        ContinuousEffect {
            id: 11,
            source: src,
            timestamp: 11,
            layer: Layer::Copy,
            target,
            effect: EffectModification::CopyFrom {
                name: "Copied Angel".to_owned(),
                types: vec!["Creature".to_owned(), "Angel".to_owned()],
                colors: ColorIdentity::from_color(Color::White),
                keywords: copied_keywords,
                power: 4,
                toughness: 4,
            },
        },
        // Unrelated effect targeting a different object must be ignored.
        ContinuousEffect {
            id: 999,
            source: src,
            timestamp: 0,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target: ObjectId(999),
            effect: EffectModification::SetBasePt {
                power: 99,
                toughness: 99,
            },
        },
    ];

    let forward = evaluate_layers(&base, &effects);
    let mut reversed = effects.clone();
    reversed.reverse();
    let backward = evaluate_layers(&base, &reversed);

    assert_eq!(forward, backward);
    assert_eq!(
        forward.applied_effect_ids,
        vec![11, 21, 31, 41, 51, 61, 62, 71, 72, 73, 74]
    );
    assert_eq!(forward.name, "Copied Angel");
    assert_eq!(forward.controller, p2);
    assert_eq!(forward.text_tags, vec!["color_hacked".to_owned()]);
    assert_eq!(
        forward.types,
        vec![
            "Creature".to_owned(),
            "Angel".to_owned(),
            "Construct".to_owned()
        ]
    );
    assert!(forward.colors.contains(Color::White));
    assert!(forward.colors.contains(Color::Red));
    assert!(!forward.colors.contains(Color::Green));
    assert_eq!(forward.keywords, BTreeSet::from([KeywordAbility::Haste]));
    // 7a -> (5,6), 7b -> (1,1), 7c -> (4,1), net +1/+1 counters -> (5,2), 7d SwitchPt -> (2,5).
    assert_eq!((forward.power, forward.toughness), (2, 5));
}

#[test]
fn cr613_timestamp_ties_break_by_effect_id_and_switch_applies_counters_once() {
    let target = ObjectId(7);
    let src = ObjectId(8);
    let mut base = base_creature(target, PlayerId(1));
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, 3);

    // Same layer (7b), same timestamp (10): higher id (20) must win regardless of slice order.
    let effects_a = vec![
        ContinuousEffect {
            id: 20,
            source: src,
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target,
            effect: EffectModification::SetBasePt {
                power: 6,
                toughness: 1,
            },
        },
        ContinuousEffect {
            id: 10,
            source: src,
            timestamp: 10,
            layer: Layer::PowerToughness(PtSublayer::SetBasePt),
            target,
            effect: EffectModification::SetBasePt {
                power: 1,
                toughness: 9,
            },
        },
        ContinuousEffect {
            id: 30,
            source: src,
            timestamp: 11,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target,
            effect: EffectModification::SwitchPt,
        },
        ContinuousEffect {
            id: 31,
            source: src,
            timestamp: 12,
            layer: Layer::PowerToughness(PtSublayer::SwitchPt),
            target,
            effect: EffectModification::SwitchPt,
        },
    ];
    let mut effects_b = effects_a.clone();
    effects_b.swap(0, 1);

    let out_a = evaluate_layers(&base, &effects_a);
    let out_b = evaluate_layers(&base, &effects_b);
    assert_eq!(out_a, out_b);
    assert_eq!(out_a.applied_effect_ids, vec![10, 20, 30, 31]);
    // 7b winners -> (6,1), counters (+3/+3) added ONCE -> (9,4), two SwitchPt cancel -> (9,4).
    assert_eq!((out_a.power, out_a.toughness), (9, 4));
}

#[test]
fn cr613_saturating_math_prevents_overflow_on_extreme_deltas_and_counters() {
    let target = ObjectId(55);
    let mut base = base_creature(target, PlayerId(1));
    base.power = i32::MAX - 1;
    base.toughness = i32::MIN + 1;
    let _ = base.counters.insert(CounterKind::PlusOnePlusOne, u32::MAX);

    let effects = vec![ContinuousEffect {
        id: 1,
        source: ObjectId(56),
        timestamp: 1,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target,
        effect: EffectModification::ModifyPt {
            power_delta: i32::MAX,
            toughness_delta: i32::MIN,
        },
    }];

    let out = evaluate_layers(&base, &effects);
    assert_eq!(out.power, i32::MAX);
    // toughness: (i32::MIN + 1) sat+ i32::MIN = i32::MIN, then sat+ i32::MAX = -1.
    assert_eq!(out.toughness, -1);
}

#[test]
fn replacement_single_use_shields_command_zone_redirects_and_step_cap_guard() {
    let target = ObjectId(10);
    let mut shield_effects = vec![ReplacementEffect {
        id: 1,
        source: ObjectId(11),
        target,
        kind: ReplacementKind::ShieldPreventAllOnce,
        state: ReplacementState::Active,
    }];

    // Zero damage does not consume a shield.
    let zero = apply_replacement(
        ReplacementEvent::Damage { target, amount: 0 },
        &mut shield_effects,
    );
    assert!(matches!(zero, ReplacementOutcome::Unchanged(_)));
    assert_eq!(shield_effects[0].state, ReplacementState::Active);

    // First positive damage is prevented and consumes the shield (no re-fire / loop).
    let first = apply_replacement(
        ReplacementEvent::Damage { target, amount: 5 },
        &mut shield_effects,
    );
    assert!(matches!(first, ReplacementOutcome::PreventedAll { .. }));
    assert_eq!(shield_effects[0].state, ReplacementState::Consumed);

    let second = apply_replacement(
        ReplacementEvent::Damage { target, amount: 5 },
        &mut shield_effects,
    );
    assert!(matches!(second, ReplacementOutcome::Unchanged(_)));

    // CR 614.5 applied-set + bounded step cap prevents repeated application of
    // non-consuming PreventDamage shields.
    let mut prevent_effects = vec![ReplacementEffect {
        id: 7,
        source: ObjectId(12),
        target,
        kind: ReplacementKind::PreventDamage { amount: 2 },
        state: ReplacementState::Active,
    }];
    let max_steps: usize = 64;
    let mut applied_ids = BTreeSet::new();
    let mut current = ReplacementEvent::Damage { target, amount: 5 };
    let mut steps = 0usize;
    while steps < max_steps {
        let outcome = apply_replacement(current, &mut prevent_effects);
        match outcome {
            ReplacementOutcome::Replaced {
                resulting_event,
                applied_effect_id,
                ..
            } => {
                if !applied_ids.insert(applied_effect_id) {
                    // CR 614.5: effect already applied to this event; terminate cleanly.
                    break;
                }
                current = resulting_event;
                steps += 1;
            }
            ReplacementOutcome::PreventedAll { .. } | ReplacementOutcome::Unchanged(_) => break,
        }
    }
    assert_eq!(steps, 1);
    assert_eq!(current, ReplacementEvent::Damage { target, amount: 3 });

    // CR 903.9a commander death/exile redirection is repeatable without consuming state.
    let cmd = ObjectId(20);
    let mut cmd_rep = vec![ReplacementEffect {
        id: 2,
        source: cmd,
        target: cmd,
        kind: ReplacementKind::CommanderDeathOrExileToCommandZone,
        state: ReplacementState::Active,
    }];
    for dest in [ZoneKind::Graveyard, ZoneKind::Exile] {
        let out = apply_replacement(
            ReplacementEvent::ZoneChange {
                object_id: cmd,
                commander_status: CommanderStatus::Commander,
                from: ZoneKind::Battlefield,
                to: dest,
            },
            &mut cmd_rep,
        );
        assert!(matches!(
            out,
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange {
                    to: ZoneKind::Command,
                    ..
                },
                rule_ref,
                ..
            } if rule_ref == "CR 903.9a"
        ));
    }

    // CR 903.9b hand/library opt-in vs opt-out redirection.
    let bounce = ReplacementEvent::ZoneChange {
        object_id: cmd,
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Hand,
    };
    assert!(matches!(
        apply_commander_hand_or_library_replacement(bounce, false, 99),
        ReplacementOutcome::Unchanged(_)
    ));
    assert!(matches!(
        apply_commander_hand_or_library_replacement(bounce, true, 99),
        ReplacementOutcome::Replaced {
            resulting_event: ReplacementEvent::ZoneChange {
                to: ZoneKind::Command,
                ..
            },
            rule_ref,
            ..
        } if rule_ref == "CR 903.9b"
    ));
}

#[test]
fn deterministic_oracle_and_layer_replay_json_matches_byte_for_byte() {
    let text = concat!(
        "Flying, vigilance\n",
        "Nonbasic lands are Mountains.\n",
        "If a creature would die, exile it instead.\n",
        "Target creature gets +1/+1 until end of turn."
    );
    let base = base_creature(ObjectId(1), PlayerId(1));
    let effects = vec![
        ContinuousEffect {
            id: 2,
            source: ObjectId(9),
            timestamp: 5,
            layer: Layer::PowerToughness(PtSublayer::ModifyPt),
            target: ObjectId(1),
            effect: EffectModification::ModifyPt {
                power_delta: 2,
                toughness_delta: 3,
            },
        },
        ContinuousEffect {
            id: 1,
            source: ObjectId(9),
            timestamp: 5,
            layer: Layer::Color,
            target: ObjectId(1),
            effect: EffectModification::AddColor(Color::Blue),
        },
    ];

    let run = || {
        let (ir, metrics) = compile_oracle_text(text);
        let eff = evaluate_layers(&base, &effects);
        serde_json::to_string(&(ir, metrics, eff)).expect("canonical JSON serialization")
    };

    let digest_a = run();
    let digest_b = run();
    let digest_c = run();
    assert_eq!(digest_a, digest_b);
    assert_eq!(digest_b, digest_c);
}
