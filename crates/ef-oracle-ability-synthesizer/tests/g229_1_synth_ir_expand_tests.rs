#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompilationGrade, CostAtom, EffectAmount, OracleAbilitySynthesizer,
    OracleCardInput, PredefinedTokenKind, StaticEffectIr, StaticRestrictionKind, TriggerEvent,
    compute_ir_digest, count_compiled_ir_nodes, parse_static_effects, synthesize_batch_report,
};

fn synth(
    name: &str,
    type_line: &str,
    oracle: &str,
) -> ef_oracle_ability_synthesizer::CompiledAbilityIr {
    OracleAbilitySynthesizer::new().synthesize(&OracleCardInput::new(name, type_line, oracle))
}

#[test]
fn static_effects_cover_cr613_layers_restrictions_and_cost_mods() {
    let l1 = parse_static_effects(
        "You may have this creature enter as a copy of any creature on the battlefield.",
    );
    assert!(
        l1.iter()
            .any(|s| matches!(s, StaticEffectIr::CopyOrClone { .. }))
    );

    let l4 = parse_static_effects("Nonbasic lands are Mountains.");
    assert!(l4.iter().any(|s| matches!(
        s,
        StaticEffectIr::TypeChange {
            additive: false,
            ..
        }
    )));

    let l4_add =
        parse_static_effects("All creatures are Zombies in addition to their other types.");
    assert!(
        l4_add
            .iter()
            .any(|s| matches!(s, StaticEffectIr::TypeChange { additive: true, .. }))
    );

    let l5 = parse_static_effects("All creatures are blue in addition to their other colors.");
    assert!(
        l5.iter()
            .any(|s| matches!(s, StaticEffectIr::ColorChange { additive: true, .. }))
    );

    let l6_grant = parse_static_effects("Creatures you control have flying and vigilance.");
    assert!(
        l6_grant.iter().any(
            |s| matches!(s, StaticEffectIr::AbilityGrant { ability, .. } if ability == "flying")
        )
    );

    let l6_rem = parse_static_effects("All creatures lose all abilities.");
    assert!(
        l6_rem.iter().any(
            |s| matches!(s, StaticEffectIr::AbilityRemoval { ability, .. } if ability == "all")
        )
    );

    let l7a = parse_static_effects(
        "This creature's power and toughness are each equal to the number of lands you control.",
    );
    assert!(
        l7a.iter()
            .any(|s| matches!(s, StaticEffectIr::CharacteristicPt { .. }))
    );

    let l7b = parse_static_effects("All creatures have base power and toughness 1/1.");
    assert!(l7b.iter().any(|s| matches!(
        s,
        StaticEffectIr::SetPt {
            power: 1,
            toughness: 1,
            ..
        }
    )));

    let l7c = parse_static_effects("Other Elves you control get +1/+1.");
    assert!(l7c.iter().any(|s| matches!(
        s,
        StaticEffectIr::ModifyPt {
            power_delta: 1,
            toughness_delta: 1,
            excludes_self: true,
            ..
        }
    )));

    let l7d = parse_static_effects("Enchanted creature's power and toughness are switched.");
    assert!(
        l7d.iter()
            .any(|s| matches!(s, StaticEffectIr::SwitchPt { .. }))
    );

    // M1: fixed-duration temporary spell text is NOT a continuous CR 613 static effect.
    assert!(
        parse_static_effects("All creatures get -2/-2 until end of turn.").is_empty(),
        "temporary pump/shrink must not emit StaticEffectIr"
    );
    assert!(
        parse_static_effects("Switch target creature's power and toughness until end of turn.")
            .is_empty(),
        "temporary switch must not emit StaticEffectIr"
    );
    assert!(
        parse_static_effects("Your opponents can't cast spells this turn.").is_empty(),
        "this-turn restriction must not emit StaticEffectIr"
    );
    let temp_spell = synth(
        "Temp Frog",
        "Instant",
        "Target creature loses all abilities and has base power and toughness 1/1 until end of turn.",
    );
    assert!(temp_spell.static_effects.is_empty());
    let uncounterable_spell = synth(
        "Uncounterable Bolt",
        "Instant",
        "This spell can't be countered.\nDeal 3 damage to any target.",
    );
    assert!(uncounterable_spell.static_effects.iter().any(|s| matches!(
        s,
        StaticEffectIr::Restriction {
            kind: StaticRestrictionKind::CantBeCountered,
            ..
        }
    )));
    let non_perm_type = synth(
        "NonPerm Static",
        "Sorcery",
        "All creatures lose all abilities.",
    );
    assert!(
        non_perm_type.static_effects.is_empty(),
        "sorcery resolution must not retain non-self StaticEffectIr"
    );

    let tax = parse_static_effects("Noncreature spells cost {1} more to cast.");
    assert!(tax.iter().any(|s| matches!(
        s,
        StaticEffectIr::CostModification {
            is_tax: true,
            is_activation: false,
            ..
        }
    )));

    let red = parse_static_effects("Artifact spells you cast cost {1} less to cast.");
    assert!(red.iter().any(|s| matches!(
        s,
        StaticEffectIr::CostModification {
            is_tax: false,
            is_activation: false,
            ..
        }
    )));

    let restr = synth("Lock Piece", "Enchantment", "Players can't gain life.");
    assert_eq!(restr.grade, CompilationGrade::Full);
    assert!(restr.static_effects.iter().any(|s| matches!(
        s,
        StaticEffectIr::Restriction {
            kind: StaticRestrictionKind::CantGainLife,
            ..
        }
    )));
    assert_eq!(restr.ir_digest, compute_ir_digest(&restr));
}

#[test]
fn expanded_trigger_events_classify_all_14_new_variants() {
    let cases = [
        (
            "Whenever this creature blocks, draw a card.",
            TriggerEvent::Blocks,
        ),
        (
            "Whenever this creature becomes blocked, draw a card.",
            TriggerEvent::BecomesBlocked,
        ),
        (
            "Whenever this creature becomes tapped, gain 1 life.",
            TriggerEvent::BecomesTapped,
        ),
        (
            "Whenever this creature becomes untapped, gain 1 life.",
            TriggerEvent::BecomesUntapped,
        ),
        (
            "Whenever you gain life, draw a card.",
            TriggerEvent::GainsLife,
        ),
        (
            "Whenever an opponent loses life, draw a card.",
            TriggerEvent::LosesLife,
        ),
        (
            "Whenever you discard a card, gain 1 life.",
            TriggerEvent::DiscardsCard,
        ),
        (
            "Whenever you sacrifice a permanent, draw a card.",
            TriggerEvent::SacrificesPermanent,
        ),
        (
            "Whenever a +1/+1 counter is put on this creature, draw a card.",
            TriggerEvent::CounterPlaced,
        ),
        (
            "Whenever this creature becomes the target of a spell, draw a card.",
            TriggerEvent::SpellTargeted,
        ),
        (
            "At the beginning of combat on your turn, draw a card.",
            TriggerEvent::BeginningOfCombat,
        ),
        (
            "At the beginning of your draw step, gain 1 life.",
            TriggerEvent::BeginningOfDrawStep,
        ),
        (
            "When this card is put into your graveyard from anywhere, shuffle your library.",
            TriggerEvent::EntersGraveyardFromAnywhere,
        ),
        (
            "Whenever a card leaves your graveyard, draw a card.",
            TriggerEvent::LeavesGraveyard,
        ),
    ];
    for (idx, (text, expected)) in cases.iter().enumerate() {
        let ir = synth(&format!("Trig{idx}"), "Creature", text);
        assert_eq!(ir.triggers.len(), 1, "expected 1 trigger for `{text}`");
        assert_eq!(&ir.triggers[0].event, expected, "mismatch for `{text}`");
        assert_eq!(ir.ir_digest, compute_ir_digest(&ir));
    }
}

#[test]
fn expanded_cost_atoms_classify_all_7_new_variants() {
    let ir = synth(
        "Cost Tester",
        "Artifact",
        "Tap two untapped creatures you control, exile this artifact, exile a card from your hand, return this artifact to its owner's hand, remove a counter from among permanents you control, sacrifice this artifact, mill three cards: Draw a card.",
    );
    assert_eq!(ir.activated.len(), 1);
    let costs = &ir.activated[0].costs;
    assert!(
        costs
            .iter()
            .any(|c| matches!(c, CostAtom::TapUntappedCreature(2)))
    );
    assert!(costs.contains(&CostAtom::ExileSelf));
    assert!(
        costs
            .iter()
            .any(|c| matches!(c, CostAtom::ExileFromHand(1)))
    );
    assert!(costs.contains(&CostAtom::BounceSelf));
    assert!(
        costs
            .iter()
            .any(|c| matches!(c, CostAtom::RemoveAnyCounter(1)))
    );
    assert!(costs.contains(&CostAtom::SacrificeSelf));
    assert!(costs.iter().any(|c| matches!(c, CostAtom::MillSelf(3))));
}

#[test]
fn expanded_atomic_effects_and_multi_clause_chaining() {
    let ir1 = synth(
        "Control Spell",
        "Instant",
        "Gain control of target creature until end of turn. Copy target spell.",
    );
    assert!(ir1.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::GainControl {
            until_end_of_turn: true,
            ..
        }
    )));
    assert!(
        ir1.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::CopyObject { is_spell: true, .. }))
    );

    let ir2 = synth(
        "Action Spell",
        "Sorcery",
        "Target creature fights target creature. Prevent the next 3 damage that would be dealt to you. Remove a counter from target permanent. Proliferate. Populate. Transform target permanent. Attach target Equipment to target creature.",
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Fight { .. }))
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DamagePrevent { .. }))
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::RemoveCounters { .. }))
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Proliferate))
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Populate))
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Transform { .. }))
    );
    assert!(
        ir2.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Attach { .. }))
    );

    let ir3 = synth(
        "Utility Spell",
        "Sorcery",
        "Exile target creature, then return it to the battlefield at the beginning of the next end step. You may play those cards from exile this turn. Target creature has base power and toughness 3/3 until end of turn. Target creature phases out. Goad target creature. Investigate. Create a Treasure token. Put target permanent on the bottom of its owner's library. Choose a color. Choose a creature type.",
    );
    assert!(ir3.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::FlickerExileReturn {
            delayed_end_step: true,
            ..
        }
    )));
    assert!(
        ir3.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::PlayFromExile { .. }))
    );
    assert!(ir3.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::SetBasePt {
            power: 3,
            toughness: 3,
            ..
        }
    )));
    assert!(
        ir3.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::PhaseOut { .. }))
    );
    assert!(
        ir3.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::Goad { .. }))
    );
    assert!(ir3.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::Investigate {
            count: EffectAmount::Fixed(1)
        }
    )));
    assert!(ir3.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreatePredefinedToken {
            kind: PredefinedTokenKind::Treasure,
            ..
        }
    )));
    assert!(
        ir3.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::MoveZone { to, .. } if to == "library_bottom"))
    );
    assert!(
        ir3.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ChooseColor))
    );
    assert!(
        ir3.spell_effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::ChooseCreatureType))
    );

    let ir4 = synth(
        "Chained Spell",
        "Sorcery",
        "You may sacrifice a creature. If you do, draw two cards. Otherwise, lose 2 life. Where X is the number of artifacts you control.",
    );
    assert!(ir4.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::Conditional {
            condition,
            then_effects,
            else_effects,
        } if condition == "if you do" && !then_effects.is_empty() && !else_effects.is_empty()
    )));
    assert!(ir4.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::Conditional { condition, .. } if condition.to_ascii_lowercase().contains("x is the number of")
    )));
}

#[test]
fn static_effects_participate_in_digest_node_count_telemetry_and_serde() {
    let cards = vec![
        OracleCardInput::new(
            "Taxer",
            "Creature",
            "Noncreature spells cost {1} more to cast.",
        ),
        OracleCardInput::new("Bloat", "Creature", "Flying"),
    ];
    let r1 = synthesize_batch_report(&cards);
    let r2 = synthesize_batch_report(&cards);
    assert_eq!(r1.batch_digest, r2.batch_digest);
    assert!(r1.mechanic_histogram.contains_key("static_cost_mod"));

    let ir = synth(
        "Taxer",
        "Creature",
        "Noncreature spells cost {1} more to cast.",
    );
    let json = serde_json::to_string(&ir).expect("ser");
    let dec: ef_oracle_ability_synthesizer::CompiledAbilityIr =
        serde_json::from_str(&json).expect("de");
    assert_eq!(dec, ir);
    assert!(count_compiled_ir_nodes(&ir).expect("count") >= 2);
}

#[test]
fn m2_node_budget_counts_nested_conditional_effects_and_l1_attacks_or_blocks() {
    let cond = synth(
        "Nested Cond",
        "Sorcery",
        "You may sacrifice a creature. If you do, draw two cards. Otherwise, lose 2 life.",
    );
    let top_level_only = 1 + cond.spell_effects.len() as u64;
    let counted = count_compiled_ir_nodes(&cond).expect("count");
    assert!(
        counted > top_level_only,
        "count_compiled_ir_nodes ({counted}) must include nested Conditional branch effects (> {top_level_only})"
    );
    assert!(
        ef_oracle_ability_synthesizer::validate_compiled_ir_node_budget(&cond, counted - 1)
            .is_err(),
        "budget below recursive node count must fail closed"
    );

    let atk_blk = synth(
        "Vigilant Guard",
        "Creature",
        "Whenever this creature attacks or blocks, draw a card.",
    );
    assert_eq!(atk_blk.triggers.len(), 1);
    assert_eq!(atk_blk.triggers[0].event, TriggerEvent::Attacks);
}
