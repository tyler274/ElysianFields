#![forbid(unsafe_code)]
//! Regression tests for face-down Foretell validation, duplicate Legend Rule
//! ID rejection, and planeswalker loyalty extreme-delta safety in `ef-mtg-mechanics`.

use ef_mtg_mechanics::{
    CastDestination, ForetoldCardState, LegendRuleViolation, LoyaltyAbility, MechanicError,
    PlaneswalkerState, SorceryTimingContext, activate_loyalty_ability, cast_foretold,
    resolve_legend_rule_choice,
};
use ef_mtg_rules::{ManaCost, ManaPool, ManaSymbol, ManaUnit, ObjectId, Phase, PlayerId};

#[test]
fn cast_foretold_rejects_face_up_card() {
    let state = ForetoldCardState {
        object_id: ObjectId(901),
        controller: PlayerId(1),
        foretold_turn: 2,
        cast_cost: ManaCost::new(vec![ManaSymbol::Generic(1)]),
        face_down: false,
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 2);

    let err = cast_foretold(&state, 3, CastDestination::Graveyard, &pool)
        .expect_err("face-up foretold card must be rejected");
    assert!(matches!(err, MechanicError::InvalidAltCostKind { .. }));
}

#[test]
fn resolve_legend_rule_choice_rejects_duplicate_object_ids() {
    let violation = LegendRuleViolation {
        controller: PlayerId(1),
        name: "Kafka".to_owned(),
        permanents: vec![ObjectId(10), ObjectId(10)],
    };
    let err = resolve_legend_rule_choice(&violation, ObjectId(10))
        .expect_err("duplicate object IDs must fail closed");
    assert!(matches!(
        err,
        MechanicError::InvalidLegendRuleKeep { keep_id, .. } if keep_id == ObjectId(10)
    ));
}

#[test]
fn planeswalker_handles_i32_min_negative_delta_without_overflow_panic() {
    let p1 = PlayerId(1);
    let mut pw = PlaneswalkerState {
        object_id: ObjectId(902),
        controller: p1,
        loyalty: 5,
        activated_this_turn: false,
        abilities: vec![LoyaltyAbility {
            ability_index: 0,
            delta: i32::MIN,
            effect_label: "Extreme minus".to_owned(),
        }],
    };
    let timing = SorceryTimingContext::new(p1, Phase::PrecombatMain, true);
    let err = activate_loyalty_ability(&mut pw, p1, 0, timing)
        .expect_err("i32::MIN loyalty cost must fail cleanly");
    assert!(matches!(
        err,
        MechanicError::InsufficientLoyalty {
            required: 2_147_483_648,
            available: 5,
            ..
        }
    ));
}
