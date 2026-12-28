//! G148.3 E2E tests for `ef-mtg-cards`: composable `CardEffectIr` and offline
//! Oracle-text compiler covering removal, draw/scry/surveil, mana/ramp,
//! counterspells, anthems, triggers, modals, keywords, and all 52 staples.

#![forbid(unsafe_code)]

use ef_mtg_cards::{
    EffectIr, TriggerEventIr, compile_expanded_staple_pack_ir, compile_oracle_text_to_ir,
};

#[test]
fn compiles_core_effect_families_and_modal_spells_deterministically() {
    let removal = compile_oracle_text_to_ir("Destroy target creature. It can't be regenerated.");
    assert!(
        removal
            .ir
            .spell_effects
            .iter()
            .any(|e| matches!(e, EffectIr::Destroy { .. }))
    );
    assert!(
        removal
            .ir
            .statics
            .iter()
            .any(|s| s.kind == "no_regeneration")
    );
    assert_eq!(removal.coverage_bps, 10_000);

    let bolt = compile_oracle_text_to_ir("Lightning Bolt deals 3 damage to any target.");
    assert!(
        bolt.ir
            .spell_effects
            .iter()
            .any(|e| matches!(e, EffectIr::DealDamage { amount: 3, .. }))
    );

    let draw_scry = compile_oracle_text_to_ir("Scry 2. Surveil 1. Draw 2 cards.");
    assert_eq!(draw_scry.coverage_bps, 10_000);
    assert!(
        draw_scry
            .ir
            .spell_effects
            .iter()
            .any(|e| matches!(e, EffectIr::Scry { count: 2 }))
    );
    assert!(
        draw_scry
            .ir
            .spell_effects
            .iter()
            .any(|e| matches!(e, EffectIr::Surveil { count: 1 }))
    );
    assert!(
        draw_scry
            .ir
            .spell_effects
            .iter()
            .any(|e| matches!(e, EffectIr::DrawCards { count: 2, .. }))
    );

    let mana_rock = compile_oracle_text_to_ir("{T}: Add {C}{C}.");
    assert_eq!(mana_rock.ir.activated.len(), 1);
    assert!(mana_rock.ir.activated[0].is_mana_ability);

    let ramp = compile_oracle_text_to_ir(
        "Search your library for up to two basic land cards, put one onto the battlefield tapped and the other into your hand, then shuffle.",
    );
    assert!(ramp.ir.spell_effects.iter().any(|e| matches!(
        e,
        EffectIr::SearchLandRamp {
            basic_only: true,
            count: 2,
            tapped: true,
            ..
        }
    )));

    let counter = compile_oracle_text_to_ir("Counter target noncreature spell.");
    assert!(counter.ir.spell_effects.iter().any(|e| matches!(
        e,
        EffectIr::CounterSpell {
            noncreature_only: true
        }
    )));

    let anthem = compile_oracle_text_to_ir("Other creatures you control get +2/+2.");
    assert!(
        anthem
            .ir
            .statics
            .iter()
            .any(|s| s.kind == "continuous_modifier")
    );

    let trig = compile_oracle_text_to_ir(
        "Whenever this creature attacks, draw a card.\nFlying, vigilance, ward {2}",
    );
    assert!(
        trig.ir
            .triggers
            .iter()
            .any(|t| t.event == TriggerEventIr::Attacks)
    );
    assert_eq!(trig.ir.keywords.len(), 3);

    let modal = compile_oracle_text_to_ir(
        "Choose two --\n* Destroy target artifact or enchantment.\n* Draw 2 cards.\n* Gain 4 life.",
    );
    assert_eq!(modal.ir.modals.len(), 1);
    assert_eq!(modal.ir.modals[0].choose_count, 2);
    assert_eq!(modal.ir.modals[0].modes.len(), 3);
}

#[test]
fn compiles_all_52_expanded_commander_staples_without_panic() {
    let summary_a = compile_expanded_staple_pack_ir();
    let summary_b = compile_expanded_staple_pack_ir();
    assert_eq!(summary_a, summary_b);
    assert_eq!(summary_a.card_count, 52);
    assert!(summary_a.total_clauses >= 52);
    assert!(
        summary_a.coverage_bps >= 8_000,
        "expected >= 80% clause coverage across 52 staples, got {} bps ({}/{})",
        summary_a.coverage_bps,
        summary_a.parsed_clauses,
        summary_a.total_clauses
    );
}
