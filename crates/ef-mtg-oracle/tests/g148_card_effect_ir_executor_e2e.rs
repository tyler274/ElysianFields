//! G148.13 E2E tests for `ef-mtg-oracle::ir_executor`: executes core effect
//! families, adversarial saturation/token-cap bounds, and all 52 expanded
//! Commander staples deterministically with zero panics.

#![forbid(unsafe_code)]

use ef_mtg_cards::{EffectIr, expanded_commander_staple_pack};
use ef_mtg_oracle::{
    IrExecutionContext, IrTargetRef, MAX_IR_TOKENS_PER_EFFECT, MAX_IR_TOTAL_TOKENS,
    compile_oracle_text_to_ir, execute_card_effect_ir,
};

#[test]
fn executor_runs_core_effects_bounds_tokens_and_saturates_math() {
    let report = compile_oracle_text_to_ir(
        "Destroy target creature. Lightning Bolt deals 3 damage to any target. Scry 2. Surveil 1. Mill 3. Draw 2 cards. Gain 4 life. {T}: Add {C}{C}.",
    );
    let mut ctx_a = IrExecutionContext::default();
    let mut ctx_b = IrExecutionContext::default();
    let r_a = execute_card_effect_ir(&report.ir, &mut ctx_a, IrTargetRef::Player(1));
    let r_b = execute_card_effect_ir(&report.ir, &mut ctx_b, IrTargetRef::Player(1));

    assert_eq!(r_a, r_b);
    assert_eq!(ctx_a, ctx_b);
    assert_eq!(ctx_a.opponent_life, 37);
    assert_eq!(ctx_a.controller_life, 44);
    assert_eq!(ctx_a.cards_in_hand, 9);
    assert_eq!(ctx_a.scried_total, 2);
    assert_eq!(ctx_a.surveiled_total, 1);
    assert_eq!(ctx_a.milled_total, 3);
    assert_eq!(ctx_a.mana_pool_total, 2);

    // Token creation caps and saturating arithmetic hold under extreme counts.
    let mut swarm_ir = ef_mtg_cards::CardEffectIr::default();
    swarm_ir.spell_effects.push(EffectIr::CreateToken {
        name: "Treasure".to_owned(),
        count: u32::MAX,
    });
    let mut swarm_ctx = IrExecutionContext {
        tokens_on_battlefield: MAX_IR_TOTAL_TOKENS - 50,
        ..IrExecutionContext::default()
    };
    let receipt = execute_card_effect_ir(&swarm_ir, &mut swarm_ctx, IrTargetRef::None);
    assert_eq!(receipt.tokens_after, MAX_IR_TOTAL_TOKENS);
    const { assert!(MAX_IR_TOKENS_PER_EFFECT < MAX_IR_TOTAL_TOKENS) };
}

#[test]
fn executes_all_52_expanded_commander_staples_deterministically() {
    let pack = expanded_commander_staple_pack();
    assert_eq!(pack.len(), 52);

    for card in pack.all() {
        let compiled = compile_oracle_text_to_ir(&card.oracle_text);
        let mut ctx_a = IrExecutionContext::default();
        let mut ctx_b = IrExecutionContext::default();
        let r_a = execute_card_effect_ir(&compiled.ir, &mut ctx_a, IrTargetRef::Permanent(1));
        let r_b = execute_card_effect_ir(&compiled.ir, &mut ctx_b, IrTargetRef::Permanent(1));
        assert_eq!(r_a.receipt_digest, r_b.receipt_digest, "card={}", card.name);
        assert_eq!(r_a.events, r_b.events, "card={}", card.name);
        assert!(
            ctx_a.tokens_on_battlefield <= MAX_IR_TOTAL_TOKENS,
            "card={}",
            card.name
        );
    }
}
