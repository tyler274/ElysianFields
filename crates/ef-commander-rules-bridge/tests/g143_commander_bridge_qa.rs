//! Targeted QA regression tests for `ef-commander-rules-bridge` hybrid, twobrid,
//! Phyrexian, X, commander tax, convoke, overflow guards, atomic rollback, priority
//! bounds, and deterministic showcase digests.
#![forbid(unsafe_code)]

use ef_commander_rules_bridge::{
    CastCostRequest, CostModifier, ManaCost, ManaSolverError, ManaSymbol, PHYREXIAN_LIFE_COST,
    PhyrexianPolicy, PriorityPassOutcome, next_priority_seat_pure, pay_spell_cost,
    showcase_rules_bridge, solve_payment_plan, step_priority_pass_pure,
    validate_legal_action_index_pure,
};
use ef_mtg_rules::{Color, ManaPool, ManaUnit};

#[test]
fn hybrid_twobrid_phyrexian_x_and_tax_solver_respects_policy_and_rolls_back() {
    let cost = ManaCost::parse("{X}{W/U}{2/R}{B/P}").expect("parse complex cost");
    assert_eq!(cost.mana_value(), 4);

    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colored(Color::Blue), 1);
    pool.add(ManaUnit::Colored(Color::Black), 1);
    pool.add(ManaUnit::Colorless, 5);

    // PreferMana pays B for {B/P} and spends 2 generic for {2/R}, X=2, tax=2 -> 0 life paid.
    let prefer_mana = CastCostRequest {
        base_cost: cost.clone(),
        x_value: 2,
        commander_tax: 2,
        modifiers: vec![CostModifier::GenericReduction {
            label: "ruby-style".to_owned(),
            amount: 1,
        }],
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    let plan_mana = solve_payment_plan(&prefer_mana, pool, 40).expect("prefer mana succeeds");
    assert_eq!(plan_mana.life_paid, 0);
    assert_eq!(plan_mana.phyrexian_life_count, 0);
    assert_eq!(plan_mana.final_generic_cost, 3);
    assert_eq!(plan_mana.total_mana_spent, 7);
    assert_eq!(plan_mana.remaining_pool.total(), 0);

    // PreferLife pays 2 life for {B/P} and saves the black mana to cover generic cost.
    let prefer_life = CastCostRequest {
        phyrexian_policy: PhyrexianPolicy::PreferLife,
        ..prefer_mana
    };
    let plan_life = solve_payment_plan(&prefer_life, pool, 40).expect("prefer life succeeds");
    assert_eq!(plan_life.life_paid, PHYREXIAN_LIFE_COST);
    assert_eq!(plan_life.phyrexian_life_count, 1);
    assert_eq!(plan_life.total_mana_spent, 6);
    assert_eq!(plan_life.remaining_pool.total(), 1);

    // CR 119.4 / 119.8 allows paying 2 life from exactly 2 life (bringing total to 0).
    let exact_two_life = CastCostRequest {
        base_cost: ManaCost::parse("{B/P}").expect("phyrexian"),
        x_value: 0,
        commander_tax: 0,
        modifiers: Vec::new(),
        phyrexian_policy: PhyrexianPolicy::PreferLife,
    };
    let mut empty = ManaPool::new();
    let mut life = 2i32;
    let paid_down = pay_spell_cost(&exact_two_life, &mut empty, &mut life).expect("2 life legal");
    assert_eq!(paid_down.life_paid, 2);
    assert_eq!(life, 0);

    // Atomic rollback: 1 life and empty pool cannot pay {B/P}, leaving both untouched.
    let mut life_low = 1i32;
    let mut pool_low = ManaPool::new();
    let err = pay_spell_cost(&exact_two_life, &mut pool_low, &mut life_low)
        .expect_err("1 life cannot pay 2");
    assert!(matches!(err, ManaSolverError::InsufficientPayment { .. }));
    assert_eq!(life_low, 1);
    assert!(pool_low.is_empty());
}

#[test]
fn solver_overflow_guards_convoke_and_twobrid_colored_savings_hold() {
    // u32::MAX generic + commander tax fails closed with Overflow.
    let overflow_req = CastCostRequest {
        base_cost: ManaCost::new(vec![ManaSymbol::Generic(u32::MAX)]),
        x_value: 0,
        commander_tax: 2,
        modifiers: Vec::new(),
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    assert_eq!(
        solve_payment_plan(&overflow_req, ManaPool::new(), 40),
        Err(ManaSolverError::Overflow)
    );

    // {X} + X=u32::MAX + {1} fails closed with Overflow.
    let x_overflow = CastCostRequest {
        base_cost: ManaCost::parse("{X}{1}").expect("x plus 1"),
        x_value: u32::MAX,
        commander_tax: 0,
        modifiers: Vec::new(),
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    assert_eq!(
        solve_payment_plan(&x_overflow, ManaPool::new(), 40),
        Err(ManaSolverError::Overflow)
    );

    // Convoke pays colored + generic portions cleanly and leaves surplus mana untouched.
    let convoke_req = CastCostRequest {
        base_cost: ManaCost::parse("{3}{G}{W/U}").expect("convoke cost"),
        x_value: 0,
        commander_tax: 0,
        modifiers: vec![CostModifier::Convoke {
            payments: vec![Some(Color::Green), Some(Color::Blue), None],
        }],
        phyrexian_policy: PhyrexianPolicy::PreferMana,
    };
    let mut pool = ManaPool::new();
    pool.add(ManaUnit::Colorless, 3);
    let plan = solve_payment_plan(&convoke_req, pool, 40).expect("convoke reduces cost");
    assert_eq!(plan.convoke_colored_used, 2);
    assert_eq!(plan.convoke_generic_used, 1);
    assert_eq!(plan.total_mana_spent, 2);
    assert_eq!(plan.remaining_pool.colorless, 1);

    // Twobrid {2/R} spends 1 R when available instead of 2 generic.
    let twobrid_req = CastCostRequest::simple(ManaCost::parse("{2/R}").expect("twobrid"));
    let mut r_pool = ManaPool::new();
    r_pool.add(ManaUnit::Colored(Color::Red), 1);
    r_pool.add(ManaUnit::Colorless, 2);
    let tw_plan = solve_payment_plan(&twobrid_req, r_pool, 40).expect("twobrid plan");
    assert_eq!(tw_plan.total_mana_spent, 1);
    assert_eq!(tw_plan.remaining_pool.colorless, 2);
}

#[test]
fn priority_bounds_and_showcase_digest_are_deterministic() {
    assert_eq!(next_priority_seat_pure(3, 4), Ok(0));
    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, true),
        Ok(PriorityPassOutcome::ResolveStackTop {
            next_active_seat: 0
        })
    );
    assert_eq!(
        step_priority_pass_pure(0, 3, 4, 3, false),
        Ok(PriorityPassOutcome::AdvancePhase {
            next_active_seat: 0
        })
    );
    assert_eq!(
        step_priority_pass_pure(0, 1, 4, 1, false),
        Ok(PriorityPassOutcome::PassToNextSeat {
            next_seat: 2,
            consecutive_passes: 2
        })
    );
    assert!(validate_legal_action_index_pure(0, 3).is_ok());
    assert!(validate_legal_action_index_pure(3, 3).is_err());

    let a = showcase_rules_bridge();
    let b = showcase_rules_bridge();
    assert_eq!(a, b);
    assert!(a.all_ok);
    assert_eq!(a.player_count, 4);
    assert_eq!(a.commander_tax_after_cast, 4);
    assert_eq!(a.showcase_life_paid, PHYREXIAN_LIFE_COST);
}
