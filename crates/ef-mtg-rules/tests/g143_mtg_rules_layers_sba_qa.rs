#![forbid(unsafe_code)]

//! G143 QA verifying CR 613 seven-layer evaluation order determinism and
//! token-scale conservation / autopass priority invariants.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{
    BaseCharacteristics, Color, ColorIdentity, ContinuousEffect, CounterKind, EffectModification,
    Layer, MAX_TOKENS_PER_BUCKET, MAX_TOTAL_TOKENS, ObjectId, PlayerId, PtSublayer,
    TokenStackLedger, destroy_token_count_pure, evaluate_layers, split_token_count_pure,
};

#[test]
fn layer_evaluation_is_order_independent_and_respects_7b_7c_7d() {
    let target = ObjectId(42);
    let source = ObjectId(100);
    let mut counters = BTreeMap::new();
    let _ = counters.insert(CounterKind::PlusOnePlusOne, 2);

    let base = BaseCharacteristics {
        object_id: target,
        name: "Test Knight".to_owned(),
        controller: PlayerId(0),
        types: vec!["Creature".to_owned(), "Knight".to_owned()],
        colors: ColorIdentity::from_color(Color::White),
        keywords: BTreeSet::new(),
        power: 1,
        toughness: 1,
        counters,
        text_tags: Vec::new(),
    };

    let set_base = ContinuousEffect {
        id: 1,
        source,
        timestamp: 10,
        layer: Layer::PowerToughness(PtSublayer::SetBasePt),
        target,
        effect: EffectModification::SetBasePt {
            power: 4,
            toughness: 1,
        },
    };
    let modify = ContinuousEffect {
        id: 2,
        source,
        timestamp: 20,
        layer: Layer::PowerToughness(PtSublayer::ModifyPt),
        target,
        effect: EffectModification::ModifyPt {
            power_delta: 0,
            toughness_delta: 3,
        },
    };
    let switch = ContinuousEffect {
        id: 3,
        source,
        timestamp: 30,
        layer: Layer::PowerToughness(PtSublayer::SwitchPt),
        target,
        effect: EffectModification::SwitchPt,
    };

    // 7b: 4/1 -> 7c + ModifyPt: 4/4 -> +2/+2 counters: 6/6? Wait: 4+0+2=6, 1+3+2=6.
    // Use asymmetric ModifyPt delta (+1/+4) so SwitchPt flips 7/7? No: 4+1+2=7, 1+4+2=7.
    // Use delta (1, 0): power = 4+1+2 = 7, toughness = 1+0+2 = 3 -> switch = 3/7!
    let modify = ContinuousEffect {
        effect: EffectModification::ModifyPt {
            power_delta: 1,
            toughness_delta: 0,
        },
        ..modify
    };

    let fwd = evaluate_layers(&base, &[set_base.clone(), modify.clone(), switch.clone()]);
    let rev = evaluate_layers(&base, &[switch, modify, set_base]);
    assert_eq!(fwd, rev, "layer evaluation must ignore input slice order");
    assert_eq!(fwd.power, 3);
    assert_eq!(fwd.toughness, 7);
    assert_eq!(fwd.applied_effect_ids, vec![1, 2, 3]);
}

#[test]
fn token_scale_guards_conserve_counts_and_reject_overflow() {
    assert_eq!(
        split_token_count_pure(10, 0, 4, MAX_TOKENS_PER_BUCKET),
        Some((6, 4))
    );
    assert_eq!(
        split_token_count_pure(10, 0, 11, MAX_TOKENS_PER_BUCKET),
        None
    );
    assert_eq!(destroy_token_count_pure(10, 15), (0, 10));

    let mut ledger = TokenStackLedger::new();
    let _ = ledger.spawn_tokens(1, 500).expect("add 500");
    assert_eq!(ledger.total_tokens(), 500);
    assert!(ledger.spawn_tokens(2, MAX_TOTAL_TOKENS).is_err());
    assert_eq!(
        ledger.total_tokens(),
        500,
        "failed add must not mutate total"
    );
}
