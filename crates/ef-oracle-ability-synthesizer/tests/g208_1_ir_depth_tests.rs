#![forbid(unsafe_code)]

use ef_oracle_ability_synthesizer::{
    AtomicEffect, CompilationGrade, CostAtom, EffectAmount, KeywordAbility, ManaKind,
    OracleAbilitySynthesizer, OracleCardInput, PredefinedTokenKind, ReplacementEffectIr,
    TriggerEvent, classify_predefined_token, compute_ir_digest, parse_cost_reductions,
    parse_enters_tapped_unless, parse_intervening_if, parse_keyword_grants, parse_lord_buffs,
    parse_mana_production, parse_token_specs, synthesize_batch_report,
    validate_compiled_ir_node_budget,
};

fn synth(
    name: &str,
    type_line: &str,
    oracle_text: &str,
) -> ef_oracle_ability_synthesizer::CompiledAbilityIr {
    OracleAbilitySynthesizer::new().synthesize(&OracleCardInput::new(name, type_line, oracle_text))
}

#[test]
fn triggers_etb_dies_attacks_cast_upkeep_end_step_ltb_and_intervening_if() {
    let etb = synth(
        "Mulldrifter",
        "Creature - Elemental",
        "Flying\nWhen Mulldrifter enters the battlefield, draw two cards.",
    );
    assert_eq!(etb.grade, CompilationGrade::Full);
    assert_eq!(etb.triggers[0].event, TriggerEvent::EntersBattlefield);
    assert_eq!(etb.triggers[0].intervening_if(), None);

    let dies = synth(
        "Blood Artist",
        "Creature - Vampire",
        "Whenever Blood Artist or another creature dies, target player loses 1 life and you gain 1 life.",
    );
    assert_eq!(dies.grade, CompilationGrade::Full);
    assert_eq!(dies.triggers[0].event, TriggerEvent::Dies);

    let attacks = synth(
        "Audacious Thief",
        "Creature - Human Rogue",
        "Whenever Audacious Thief attacks, you draw a card and you lose 1 life.",
    );
    assert_eq!(attacks.grade, CompilationGrade::Full);
    assert_eq!(attacks.triggers[0].event, TriggerEvent::Attacks);

    let cast_passive = synth(
        "Eldrazi Titan",
        "Legendary Creature - Eldrazi",
        "When Eldrazi Titan is cast, draw four cards.",
    );
    assert_eq!(cast_passive.grade, CompilationGrade::Full);
    assert_eq!(cast_passive.triggers[0].event, TriggerEvent::CastSpell);

    let upkeep = synth(
        "Felidar Sovereign",
        "Creature - Cat Beast",
        "At the beginning of your upkeep, if you have 40 or more life, you win the game.",
    );
    assert_eq!(upkeep.grade, CompilationGrade::Full);
    assert_eq!(upkeep.triggers[0].event, TriggerEvent::Upkeep);
    assert_eq!(
        upkeep.triggers[0].intervening_if().as_deref(),
        Some("you have 40 or more life")
    );
    assert_eq!(
        parse_intervening_if(
            "At the beginning of your upkeep, if you have 40 or more life, you win the game."
        )
        .as_deref(),
        Some("you have 40 or more life")
    );

    let end_step = synth(
        "Revolt Engine",
        "Enchantment",
        "At the beginning of your end step, if a creature died this turn, create a Treasure token.",
    );
    assert_eq!(end_step.grade, CompilationGrade::Full);
    assert_eq!(end_step.triggers[0].event, TriggerEvent::EndStep);
    assert_eq!(
        end_step.triggers[0].intervening_if().as_deref(),
        Some("a creature died this turn")
    );
    assert!(
        end_step.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::CreateTokens { .. }))
    );

    // Intervening-if must NOT leak effects from the condition phrase into resolution effects.
    let no_cond_leak = synth(
        "Condition Guard",
        "Enchantment",
        "At the beginning of your end step, if you sacrificed a permanent this turn, draw a card.",
    );
    assert_eq!(no_cond_leak.grade, CompilationGrade::Full);
    assert!(
        no_cond_leak.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::DrawCards { .. }))
    );
    assert!(
        !no_cond_leak.triggers[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::SacrificePermanent { .. })),
        "condition phrase must not synthesize a SacrificePermanent effect: {:?}",
        no_cond_leak.triggers[0].effects
    );

    let ltb = synth(
        "Thragtusk",
        "Creature - Beast",
        "When Thragtusk leaves the battlefield, create a 3/3 green Beast creature token.",
    );
    assert_eq!(ltb.grade, CompilationGrade::Full);
    assert!(ltb.has_ltb_trigger());
    assert_eq!(ltb.triggers[0].event, TriggerEvent::LeavesBattlefield);
    assert_eq!(ltb.triggers[0].event.metric_key(), "trigger_ltb");

    // Trailing "if" after an effect is NOT an intervening-if clause.
    assert_eq!(
        parse_intervening_if("When ~ enters, destroy target creature if it's tapped."),
        None
    );
}

#[test]
fn mana_abilities_single_multi_choice_any_color_each_chosen_and_colorless() {
    let single = synth("Llanowar Elves", "Creature - Elf Druid", "{T}: Add {G}.");
    assert_eq!(single.grade, CompilationGrade::Full);
    assert!(single.activated[0].is_tap_mana_ability());
    let single_spec = parse_mana_production("Add {G}.").expect("single mana spec");
    assert_eq!(single_spec.kind, ManaKind::Single("{G}".to_owned()));
    assert_eq!(single_spec.amount, EffectAmount::Fixed(1));

    let colorless = synth(
        "Worn Powerstone",
        "Artifact",
        "Worn Powerstone enters tapped.\n{T}: Add {C}{C}.",
    );
    assert_eq!(colorless.grade, CompilationGrade::Full);
    assert!(colorless.activated[0].is_tap_mana_ability());
    let c_spec = parse_mana_production("Add {C}{C}.").expect("colorless mana spec");
    assert_eq!(
        c_spec.kind,
        ManaKind::Colorless {
            count: EffectAmount::Fixed(2)
        }
    );

    let multi = synth("Rakdos Carnarium", "Land", "{T}: Add {B}{R}.");
    assert_eq!(multi.grade, CompilationGrade::Full);
    let multi_spec = parse_mana_production("Add {B}{R}.").expect("multi mana spec");
    assert_eq!(
        multi_spec.kind,
        ManaKind::Multi(vec!["{B}".to_owned(), "{R}".to_owned()])
    );

    let choice = synth("Sulfurous Springs", "Land", "{T}: Add {B} or {R}.");
    assert_eq!(choice.grade, CompilationGrade::Full);
    let choice_spec = parse_mana_production("Add {B} or {R}.").expect("choice mana spec");
    assert_eq!(
        choice_spec.kind,
        ManaKind::Choice(vec!["{B}".to_owned(), "{R}".to_owned()])
    );

    let any_one = synth(
        "Gilded Lotus",
        "Artifact",
        "{T}: Add three mana of any one color.",
    );
    assert_eq!(any_one.grade, CompilationGrade::Full);
    assert!(any_one.activated[0].is_tap_mana_ability());
    let any_one_spec =
        parse_mana_production("Add three mana of any one color.").expect("any one color spec");
    assert_eq!(
        any_one_spec.kind,
        ManaKind::AnyColor {
            count: EffectAmount::Fixed(3),
            same_color: true,
        }
    );

    let any_combo = synth(
        "Chromatic Orrery",
        "Legendary Artifact",
        "{T}: Add five mana of any color.",
    );
    assert_eq!(any_combo.grade, CompilationGrade::Full);
    assert!(
        any_combo.activated[0]
            .effects
            .iter()
            .any(|e| matches!(e, AtomicEffect::AddMana { symbols } if symbols == "ANY"))
    );

    let each_color = synth(
        "Timeless Lotus",
        "Legendary Artifact",
        "{T}: Add one mana of each color.",
    );
    assert_eq!(each_color.grade, CompilationGrade::Full);
    let each_spec = parse_mana_production("Add one mana of each color.").expect("each color spec");
    assert_eq!(each_spec.kind, ManaKind::EachColor);
    assert_eq!(each_spec.amount, EffectAmount::Fixed(5));

    let chosen = synth(
        "Thriving Moor",
        "Land",
        "{T}: Add one mana of the chosen color. Spend this mana only to cast Vampire spells.",
    );
    assert_eq!(chosen.grade, CompilationGrade::Full);
    let chosen_spec = parse_mana_production(
        "Add one mana of the chosen color. Spend this mana only to cast Vampire spells.",
    )
    .expect("chosen color spec");
    assert_eq!(chosen_spec.kind, ManaKind::ChosenColor);
    assert_eq!(
        chosen_spec.restriction.as_deref(),
        Some("Spend this mana only to cast Vampire spells")
    );

    let amount_of = synth(
        "Nykthos Sample",
        "Land",
        "{2}, {T}: Add an amount of {G} equal to your devotion to green.",
    );
    assert_eq!(amount_of.grade, CompilationGrade::Full);
    assert!(amount_of.activated[0].is_mana_ability);
    assert!(amount_of.activated[0].costs.contains(&CostAtom::Tap));
    let dyn_spec = parse_mana_production("Add an amount of {G} equal to your devotion to green.")
        .expect("dynamic mana spec");
    assert!(matches!(dyn_spec.kind, ManaKind::Dynamic(_)));
    assert!(matches!(dyn_spec.amount, EffectAmount::EachMatching(_)));

    let multi_choice =
        parse_mana_production("Add {G}{G} or {W}{W}.").expect("grouped multi-mana choice spec");
    assert_eq!(
        multi_choice.kind,
        ManaKind::Choice(vec!["{G}{G}".to_owned(), "{W}{W}".to_owned()])
    );
    assert_eq!(multi_choice.amount, EffectAmount::Fixed(2));
}

#[test]
fn tokens_treasure_food_clue_blood_compound_and_generic_pt() {
    assert_eq!(
        classify_predefined_token("a Treasure token"),
        Some(PredefinedTokenKind::Treasure)
    );
    assert_eq!(
        classify_predefined_token("two Food tokens"),
        Some(PredefinedTokenKind::Food)
    );
    assert_eq!(
        classify_predefined_token("a Clue artifact token"),
        Some(PredefinedTokenKind::Clue)
    );
    assert_eq!(
        classify_predefined_token("three Blood tokens"),
        Some(PredefinedTokenKind::Blood)
    );
    assert!(PredefinedTokenKind::Treasure.is_mana_source());
    assert!(!PredefinedTokenKind::Food.is_mana_source());
    assert_eq!(PredefinedTokenKind::Blood.artifact_type(), "Blood");

    let compound = synth(
        "Academy Feast",
        "Sorcery",
        "Create a Treasure token, a Food token, a Clue token, and a Blood token.",
    );
    assert_eq!(compound.grade, CompilationGrade::Full);
    let token_count = compound
        .spell_effects
        .iter()
        .filter(|e| matches!(e, AtomicEffect::CreateTokens { .. }))
        .count();
    assert_eq!(
        token_count, 4,
        "expected 4 CreateTokens effects, got {:?}",
        compound.spell_effects
    );

    let specs = parse_token_specs(
        "Create a tapped 2/2 black Zombie creature token with decayed and a 1/1 white Spirit creature token with flying.",
    );
    assert_eq!(specs.len(), 2);
    assert_eq!(specs[0].power, Some(2));
    assert_eq!(specs[0].toughness, Some(2));
    assert!(specs[0].tapped);
    assert_eq!(specs[0].colors, vec!["black".to_owned()]);
    assert_eq!(specs[0].keywords, vec!["decayed".to_owned()]);
    assert_eq!(specs[1].power, Some(1));
    assert_eq!(specs[1].toughness, Some(1));
    assert!(!specs[1].tapped);
    assert_eq!(specs[1].keywords, vec!["flying".to_owned()]);

    // Punctuation after P/T must still parse.
    let punct = synth("Punct Token", "Sorcery", "Create a 4/4, then draw a card.");
    assert_eq!(punct.grade, CompilationGrade::Full);
    assert!(punct.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreateTokens {
            power: Some(4),
            toughness: Some(4),
            ..
        }
    )));

    // Investigate twice produces Fixed(2) Clue tokens.
    let inv2 = synth("Double Clue", "Instant", "Investigate twice.");
    assert_eq!(inv2.grade, CompilationGrade::Full);
    assert!(inv2.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::CreateTokens {
            count: EffectAmount::Fixed(2),
            name_or_types,
            ..
        } if name_or_types == "Clue artifact token"
    )));
    let inv_specs = parse_token_specs("Investigate X times.");
    assert_eq!(inv_specs.len(), 1);
    assert_eq!(inv_specs[0].predefined, Some(PredefinedTokenKind::Clue));
    assert_eq!(inv_specs[0].count, EffectAmount::VariableX);
}

#[test]
fn cost_reduction_cast_and_activation_clauses() {
    let medallion = synth(
        "Sapphire Medallion",
        "Artifact",
        "Blue spells you cast cost {1} less to cast.",
    );
    assert_eq!(medallion.grade, CompilationGrade::Full);
    let red = parse_cost_reductions("Blue spells you cast cost {1} less to cast.");
    assert_eq!(red.len(), 1);
    assert_eq!(red[0].subject, "Blue spells you cast");
    assert_eq!(red[0].amount, "{1}");
    assert!(!red[0].is_activation);

    let scaling = parse_cost_reductions(
        "This spell costs {1} less to cast for each creature you control. This effect can't reduce the mana in that cost to less than one mana.",
    );
    assert_eq!(scaling.len(), 1);
    assert_eq!(scaling[0].amount, "{1}");
    assert_eq!(
        scaling[0].per_each_clause.as_deref(),
        Some("for each creature you control")
    );
    assert_eq!(
        scaling[0].minimum_mana_note.as_deref(),
        Some("less than one mana")
    );

    let activation = synth(
        "Training Grounds",
        "Enchantment",
        "Activated abilities of creatures you control cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana.",
    );
    assert_eq!(activation.grade, CompilationGrade::Full);
    let act_red = parse_cost_reductions(
        "Activated abilities of creatures you control cost {2} less to activate.",
    );
    assert_eq!(act_red.len(), 1);
    assert!(act_red[0].is_activation);
    assert_eq!(act_red[0].amount, "{2}");

    let cond_red = parse_cost_reductions(
        "Dragon spells you cast cost {1} less to cast if you control a Mountain.",
    );
    assert_eq!(cond_red.len(), 1);
    assert_eq!(
        cond_red[0].condition.as_deref(),
        Some("if you control a Mountain")
    );
}

#[test]
fn replacement_effects_tapped_unless_keyword_counters_and_dies_exile_instead() {
    let shock = synth(
        "Steam Vents",
        "Land - Island Mountain",
        "Steam Vents enters tapped unless you pay 2 life.\n{T}: Add {U} or {R}.",
    );
    assert_eq!(shock.grade, CompilationGrade::Full);
    assert!(
        shock
            .replacements
            .contains(&ReplacementEffectIr::EntersTapped)
    );
    assert_eq!(
        parse_enters_tapped_unless("Steam Vents enters tapped unless you pay 2 life.").as_deref(),
        Some("you pay 2 life")
    );

    let kw_counter = synth(
        "Shielded Titan",
        "Creature - Giant",
        "Shielded Titan enters with a hexproof counter and two +1/+1 counters on it.",
    );
    assert_eq!(kw_counter.grade, CompilationGrade::Full);
    assert!(kw_counter.replacements.iter().any(|r| matches!(
        r,
        ReplacementEffectIr::EntersWithCounters { counter_type, .. } if counter_type == "hexproof"
    )));

    // Multi-sentence burn + dies-exile replacement must preserve BOTH DealDamage and DiesExileInstead!
    let pillar = synth(
        "Pillar of Flame",
        "Sorcery",
        "Pillar of Flame deals 2 damage to any target. If a creature dealt damage this way would die this turn, exile it instead.",
    );
    assert_eq!(pillar.grade, CompilationGrade::Full);
    assert!(
        pillar.has_dies_exile_replacement(),
        "expected DiesExileInstead replacement: {:?}",
        pillar.replacements
    );
    assert!(
        pillar.spell_effects.iter().any(|e| matches!(
            e,
            AtomicEffect::DealDamage {
                amount: EffectAmount::Fixed(2),
                ..
            }
        )),
        "expected DealDamage effect to survive alongside replacement: {:?}",
        pillar.spell_effects
    );

    let rip = synth(
        "Rest in Peace",
        "Enchantment",
        "If a card or token would be put into a graveyard from anywhere, exile it instead.",
    );
    assert_eq!(rip.grade, CompilationGrade::Full);
    assert!(rip.has_dies_exile_replacement());
    assert!(rip.replacements.iter().any(|r| matches!(
        r,
        ReplacementEffectIr::DiesExileInstead { scope } if scope == "a card or token"
    )));
}

#[test]
fn static_lord_buffs_and_keyword_grants() {
    let lord = synth(
        "Supreme Phantom",
        "Creature - Spirit",
        "Flying\nOther Spirits you control get +1/+1.",
    );
    assert_eq!(lord.grade, CompilationGrade::Full);
    assert!(lord.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PumpCreature {
            power: 1,
            toughness: 1,
            until_end_of_turn: false,
            ..
        }
    )));

    let lords = parse_lord_buffs(
        "Other Spirits you control get +1/+1 and have flying.\nCreatures your opponents control get -2/-2.",
    );
    assert_eq!(lords.len(), 2);
    assert!(lords[0].excludes_self);
    assert_eq!(lords[0].power_delta, 1);
    assert_eq!(lords[0].toughness_delta, 1);
    assert_eq!(lords[0].granted_keywords, vec!["flying".to_owned()]);
    assert!(!lords[0].until_end_of_turn);
    assert!(!lords[1].excludes_self);
    assert_eq!(lords[1].power_delta, -2);
    assert_eq!(lords[1].toughness_delta, -2);

    let grant_card = synth(
        "Grant Banner",
        "Enchantment",
        "Creatures you control have flying and vigilance.",
    );
    assert_eq!(grant_card.grade, CompilationGrade::Full);
    assert!(grant_card.keywords.contains(&KeywordAbility::Flying));
    assert!(grant_card.keywords.contains(&KeywordAbility::Vigilance));

    let extra_kw_grant = synth(
        "Teferi Flash Grant",
        "Creature - Human Wizard",
        "Creatures you control have flash and persist.",
    );
    assert_eq!(extra_kw_grant.grade, CompilationGrade::Full);
    assert!(extra_kw_grant.keywords.contains(&KeywordAbility::Flash));
    assert!(extra_kw_grant.keywords.contains(&KeywordAbility::Persist));

    let grants = parse_keyword_grants(
        "Other Zombies you control have menace and undying.\nTarget creature gains indestructible until end of turn.",
    );
    assert_eq!(grants.len(), 2);
    assert!(grants[0].excludes_self);
    assert!(!grants[0].until_end_of_turn);
    assert!(grants[0].keywords.contains(&KeywordAbility::Menace));
    assert!(grants[0].keywords.contains(&KeywordAbility::Undying));
    assert!(grants[1].until_end_of_turn);
    assert!(grants[1].keywords.contains(&KeywordAbility::Indestructible));
}

#[test]
fn g208_1_batch_full_coverage_zero_fallback_and_determinism() {
    let cards = vec![
        OracleCardInput::new("Llanowar Elves", "Creature - Elf Druid", "{T}: Add {G}."),
        OracleCardInput::new(
            "Gilded Lotus",
            "Artifact",
            "{T}: Add three mana of any one color.",
        ),
        OracleCardInput::new(
            "Timeless Lotus",
            "Legendary Artifact",
            "{T}: Add one mana of each color.",
        ),
        OracleCardInput::new(
            "Thragtusk",
            "Creature - Beast",
            "When Thragtusk leaves the battlefield, create a 3/3 green Beast creature token.",
        ),
        OracleCardInput::new(
            "Felidar Sovereign",
            "Creature - Cat Beast",
            "At the beginning of your upkeep, if you have 40 or more life, you win the game.",
        ),
        OracleCardInput::new(
            "Sapphire Medallion",
            "Artifact",
            "Blue spells you cast cost {1} less to cast.",
        ),
        OracleCardInput::new(
            "Training Grounds",
            "Enchantment",
            "Activated abilities of creatures you control cost {2} less to activate.",
        ),
        OracleCardInput::new(
            "Pillar of Flame",
            "Sorcery",
            "Pillar of Flame deals 2 damage to any target. If a creature dealt damage this way would die this turn, exile it instead.",
        ),
        OracleCardInput::new(
            "Rest in Peace",
            "Enchantment",
            "If a card or token would be put into a graveyard from anywhere, exile it instead.",
        ),
        OracleCardInput::new(
            "Steam Vents",
            "Land - Island Mountain",
            "Steam Vents enters tapped unless you pay 2 life.\n{T}: Add {U} or {R}.",
        ),
        OracleCardInput::new(
            "Academy Feast",
            "Sorcery",
            "Create a Treasure token, a Food token, a Clue token, and a Blood token.",
        ),
        OracleCardInput::new(
            "Supreme Phantom",
            "Creature - Spirit",
            "Flying\nOther Spirits you control get +1/+1.",
        ),
    ];
    let r1 = synthesize_batch_report(&cards);
    let r2 = synthesize_batch_report(&cards);
    assert_eq!(r1.total_cards, 12);
    assert_eq!(r1.fully_compiled_count, 12);
    assert_eq!(r1.fallback_count, 0);
    assert_eq!(r1.coverage_bps, 10_000);
    assert_eq!(r1.batch_digest, r2.batch_digest);
    assert_eq!(*r1.mechanic_histogram.get("trigger_ltb").unwrap_or(&0), 1);

    for card in &cards {
        let ir = OracleAbilitySynthesizer::new().synthesize(card);
        assert_eq!(ir.ir_digest, compute_ir_digest(&ir));
        let _nodes = validate_compiled_ir_node_budget(&ir, 512).expect("within node budget");
        let json = serde_json::to_string(&ir).expect("serialize IR");
        let decoded: ef_oracle_ability_synthesizer::CompiledAbilityIr =
            serde_json::from_str(&json).expect("deserialize IR");
        assert_eq!(ir, decoded);
    }
}

#[test]
fn review_regressions_m1_through_l5() {
    // M3: Keyword counters match "<kind> counter" only; bare "flying" / "rad" inside prose must not win.
    let stun_on_flyer = synth(
        "Frost Guard",
        "Instant",
        "Put a stun counter on target creature with flying.",
    );
    assert_eq!(stun_on_flyer.grade, CompilationGrade::Full);
    assert!(stun_on_flyer.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PutCounters { counter_type, .. } if counter_type == "stun"
    )));
    let paradox_counter = synth(
        "Paradox Probe",
        "Instant",
        "Put a charge counter on Paradox Probe after you resolve a paradox trade.",
    );
    assert!(paradox_counter.spell_effects.iter().any(|e| matches!(
        e,
        AtomicEffect::PutCounters { counter_type, .. } if counter_type == "charge"
    )));

    // M4: Leaving graveyard must NOT classify as LeavesBattlefield.
    let gy_leave = synth(
        "Syr Konrad Sample",
        "Creature - Human Knight",
        "Whenever a card leaves your graveyard, each opponent loses 1 life.",
    );
    assert_eq!(gy_leave.grade, CompilationGrade::Full);
    assert_ne!(gy_leave.triggers[0].event, TriggerEvent::LeavesBattlefield);

    // L1: Relative clause "that has flying" must not become a grant; "As long as ...," strips prefix.
    let conditional_grants = parse_keyword_grants(
        "Each creature you control that has flying gets +1/+1.\nAs long as you control a Plains, ~ has vigilance.",
    );
    assert_eq!(conditional_grants.len(), 1);
    assert_eq!(conditional_grants[0].scope, "~");
    assert!(
        conditional_grants[0]
            .keywords
            .contains(&KeywordAbility::Vigilance)
    );

    // L2: Unrelated "less than" prose must NOT leak into CostReductionSpec.minimum_mana_note.
    let red_unrelated = parse_cost_reductions(
        "Creatures with power less than 3 can't block. Dragon spells you cast cost {1} less to cast.",
    );
    assert_eq!(red_unrelated.len(), 1);
    assert_eq!(red_unrelated[0].minimum_mana_note, None);

    // L3: Single-target temporary pump spells must NOT be returned by parse_lord_buffs.
    let single_pump = parse_lord_buffs(
        "Target creature gets +3/+3 until end of turn.\nOther Elves you control get +1/+1.",
    );
    assert_eq!(single_pump.len(), 1);
    assert_eq!(single_pump[0].scope, "Other Elves you control");

    // L4: Leading "toward " must NOT mask a real "ward {2}" grant later in the clause.
    let ward_grant = parse_keyword_grants("Creatures pointing toward you have ward {2}.");
    assert_eq!(ward_grant.len(), 1);
    assert!(
        ward_grant[0]
            .keywords
            .contains(&KeywordAbility::Ward("{2}".to_owned()))
    );

    // L5: Comma-lists inside intervening-if must stay in condition and NOT leak into effects.
    let list_if = synth(
        "Domain Check",
        "Enchantment",
        "At the beginning of your upkeep, if you control a Forest, a Plains, and an Island, draw a card.",
    );
    assert_eq!(list_if.grade, CompilationGrade::Full);
    assert_eq!(
        list_if.triggers[0].intervening_if().as_deref(),
        Some("you control a Forest, a Plains, and an Island")
    );
    assert_eq!(list_if.triggers[0].effects.len(), 1);
    assert!(matches!(
        list_if.triggers[0].effects[0],
        AtomicEffect::DrawCards {
            count: EffectAmount::Fixed(1),
            ..
        }
    ));
}
