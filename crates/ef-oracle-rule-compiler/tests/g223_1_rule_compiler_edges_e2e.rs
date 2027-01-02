#![forbid(unsafe_code)]

//! Wave G223.1 E2E edge-case suite for `ef-oracle-rule-compiler`.
//! Covers all 7 modules (`ast`, `audit`, `compiler`, `error`, `lib`, `report`,
//! `rule_bytecode_and_op_cap_bounds`), CR 728/730 citations, counter vs Layer 7c
//! disambiguation, non-overlapping target selectors, multi-digit Unicode minus
//! P/T tokens, tokenizer/normalizer guards, and bytecode/fuel bounds.

use ef_mtg_card_factory::CardBlueprintInput;
use ef_mtg_cr::{ComprehensiveRules, RuleNumber, RuleSection};
use ef_mtg_oracle::{CardLayout, wild_showcase_catalog};
use ef_oracle_rule_compiler::{
    ActivatedCostKind, BytecodeBoundsError, CARDNAME_TOKEN, CompilationStatus, CompiledRule,
    ControllerScope, CrCitation, DEFAULT_BYTECODE_INSTRUCTION_CAP, DEFAULT_EXECUTION_FUEL,
    DurationKind, ExecutionBudgetState, MAX_BYTECODE_INSTRUCTIONS, MAX_EXECUTION_FUEL,
    MIN_EXECUTION_FUEL, ManaSymbolIr, OracleCompilerError, OracleRuleCompilerReport, OracleToken,
    RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT, ReplacementKind, TapCostKind, TargetCount, TargetKind,
    TriggerKind, UnsupportedReason, audit_blueprints, audit_catalog_chunks,
    audit_catalog_scale_corpus, clamp_fuel_budget_pure, clamp_instruction_cap_pure,
    combined_reference_corpus, compile_card_rules, compile_oracle_card, consume_fuel_step_pure,
    find_missing_cr_citations, normalize_self_name, run_oracle_rule_compiler_showcase,
    run_oracle_rule_compiler_showcase_json, template_showcase_blueprints, tokenize_oracle_line,
    tokenize_oracle_line_strict, validate_compiled_card_rule_count,
    validate_instruction_count_pure, validate_jump_target_pure, validate_jump_targets_slice,
};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

fn fnv1a_str(mut hash: u64, value: &str) -> u64 {
    for &byte in &(value.len() as u64).to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    for &byte in value.as_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn bp(name: &str, type_line: &str, mana_cost: Option<&str>, oracle: &str) -> CardBlueprintInput {
    CardBlueprintInput {
        card_name: name.to_owned(),
        set_code: "G23".to_owned(),
        type_line: type_line.to_owned(),
        mana_cost: mana_cost.map(ToOwned::to_owned),
        oracle_text: oracle.to_owned(),
        layout: CardLayout::Normal,
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        has_back_face: false,
    }
}

fn bp_layout(
    name: &str,
    type_line: &str,
    mana_cost: Option<&str>,
    oracle: &str,
    layout: CardLayout,
) -> CardBlueprintInput {
    let mut card = bp(name, type_line, mana_cost, oracle);
    card.layout = layout;
    card
}

fn s01_unicode_minus_multidigit_pt_pair() -> String {
    let tokens =
        tokenize_oracle_line("Target creature gets \u{2212}10/\u{2212}10 until end of turn.");
    assert!(tokens.iter().any(|t| matches!(
        t,
        OracleToken::PtModifier { power, toughness } if power == "-10" && toughness == "-10"
    )));
    let compiled = compile_card_rules(&bp(
        "Abyssal Crush",
        "Instant",
        Some("{3}{B}{B}"),
        "Target creature gets \u{2212}10/\u{2212}10 until end of turn.",
    ))
    .expect("compile");
    assert!(matches!(
        &compiled.rules[0],
        CompiledRule::StaticLayer { effect, .. }
            if effect.layer == 7
                && effect.sublayer.as_deref() == Some("7c")
                && effect.pt_delta == Some((-10, -10))
                && effect.duration == DurationKind::UntilEndOfTurn
    ));
    "s01:unicode_minus_10".to_owned()
}

fn s02_counter_spell_not_miscompiled_as_static_layer() -> String {
    let plus = compile_card_rules(&bp(
        "Bolster Mark",
        "Sorcery",
        Some("{1}{G}"),
        "Put a +1/+1 counter on target creature.",
    ))
    .expect("plus counter");
    assert!(matches!(
        &plus.rules[0],
        CompiledRule::SpellEffect { effect, .. }
            if effect.counters.is_some() && effect.targets.len() == 1
    ));
    let minus = compile_card_rules(&bp(
        "Blight Mark",
        "Sorcery",
        Some("{1}{B}"),
        "Put two -1/-1 counters on target creature.",
    ))
    .expect("minus counters");
    assert!(matches!(
        &minus.rules[0],
        CompiledRule::SpellEffect { effect, .. } if effect.counters.is_some()
    ));
    "s02:counter_is_spell_effect".to_owned()
}

fn s03_target_selector_no_overlapping_duplicate() -> String {
    let single = compile_card_rules(&bp(
        "Swift Bounce",
        "Instant",
        Some("{1}{U}"),
        "Return up to one target creature you control that is tapped to its owner's hand.",
    ))
    .expect("single target");
    match &single.rules[0] {
        CompiledRule::SpellEffect { effect, .. } => {
            assert_eq!(effect.targets.len(), 1);
            let t = &effect.targets[0];
            assert_eq!(t.kind, TargetKind::Creature);
            assert_eq!(t.controller_scope, ControllerScope::You);
            assert_eq!(t.count, TargetCount::UpTo(1));
            assert!(t.qualifiers.iter().any(|q| q == "tapped"));
        }
        other => panic!("expected SpellEffect, got {other:?}"),
    }
    let fight = compile_card_rules(&bp(
        "Dual Clash",
        "Sorcery",
        Some("{1}{G}"),
        "Target creature you control fights target creature an opponent controls.",
    ))
    .expect("fight");
    match &fight.rules[0] {
        CompiledRule::SpellEffect { effect, .. } => {
            assert_eq!(effect.targets.len(), 2);
            assert!(
                effect
                    .targets
                    .iter()
                    .any(|t| t.controller_scope == ControllerScope::You)
            );
            assert!(
                effect
                    .targets
                    .iter()
                    .any(|t| t.controller_scope == ControllerScope::Any)
            );
        }
        other => panic!("expected SpellEffect, got {other:?}"),
    }
    "s03:target_no_dup".to_owned()
}

fn s04_restart_game_cites_cr_728() -> String {
    let compiled = compile_card_rules(&bp(
        "Cycle Reset",
        "Sorcery",
        Some("{6}"),
        "Restart the game.",
    ))
    .expect("restart");
    match &compiled.rules[0] {
        CompiledRule::SpellEffect {
            citations,
            confidence_bps,
            ..
        } => {
            assert!(citations.iter().any(|c| c.label == "CR 728"));
            assert!(!citations.iter().any(|c| c.label == "CR 726"));
            assert_eq!(*confidence_bps, 7_500);
        }
        other => panic!("expected SpellEffect, got {other:?}"),
    }
    "s04:restart_cr_728".to_owned()
}

fn s05_subgame_cites_cr_730() -> String {
    let compiled = compile_card_rules(&bp(
        "Mirror Match",
        "Sorcery",
        Some("{W}{W}"),
        "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.",
    ))
    .expect("subgame");
    match &compiled.rules[0] {
        CompiledRule::Subgame {
            citations,
            confidence_bps,
            ..
        } => {
            assert!(citations.iter().any(|c| c.label == "CR 730"));
            assert!(!citations.iter().any(|c| c.label == "CR 727"));
            assert_eq!(*confidence_bps, 7_000);
            assert_eq!(compiled.rules[0].kind_label(), "subgame");
        }
        other => panic!("expected Subgame, got {other:?}"),
    }
    "s05:subgame_cr_730".to_owned()
}

fn s06_static_lord_still_layer_7c() -> String {
    let compiled = compile_card_rules(&bp(
        "Grove Marshall",
        "Creature - Elf",
        Some("{1}{G}{G}"),
        "Creatures you control get +1/+1 and have vigilance.",
    ))
    .expect("lord");
    match &compiled.rules[0] {
        CompiledRule::StaticLayer {
            effect, citations, ..
        } => {
            assert_eq!(effect.layer, 7);
            assert_eq!(effect.sublayer.as_deref(), Some("7c"));
            assert_eq!(effect.pt_delta, Some((1, 1)));
            assert!(effect.granted_keywords.iter().any(|k| k == "vigilance"));
            assert!(citations.iter().any(|c| c.label == "CR 613.1f"));
        }
        other => panic!("expected StaticLayer, got {other:?}"),
    }
    "s06:lord_7c".to_owned()
}

fn s07_strict_and_tolerant_tokenizer_braces() -> String {
    assert!(matches!(
        tokenize_oracle_line_strict("Add {R"),
        Err(OracleCompilerError::MalformedSymbolBrace { offset: 4, .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("Add {R}}"),
        Err(OracleCompilerError::UnexpectedClosingBrace { offset: 7, .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("{{T}}"),
        Err(OracleCompilerError::MalformedSymbolBrace { offset: 0, .. })
    ));
    let tol = tokenize_oracle_line("{T\u{200B}\u{FEFF}}: Add {W/U} {G/P}.");
    assert!(tol.contains(&OracleToken::Symbol("T".to_owned())));
    assert!(tol.contains(&OracleToken::Symbol("W/U".to_owned())));
    assert!(tol.contains(&OracleToken::Symbol("G/P".to_owned())));
    "s07:tokenizer_braces".to_owned()
}

fn s08_self_name_normalization_variants() -> String {
    let split = normalize_self_name(
        "Dawn // Dusk",
        "When Dawn enters, ~ deals 1 damage. If Dusk is cast, draw a card.",
    );
    assert!(!split.contains("Dawn") && !split.contains("Dusk"));
    assert_eq!(split.matches(CARDNAME_TOKEN).count(), 3);

    let leg = normalize_self_name("Kira, Great Glass-Spinner", "Kira has flying.");
    assert!(leg.starts_with(CARDNAME_TOKEN));

    let numbered = normalize_self_name(
        "Astral Relay Beacon #00123",
        "When Astral Relay Beacon enters, draw a card.",
    );
    assert!(numbered.contains(CARDNAME_TOKEN));
    assert_eq!(normalize_self_name("   ", "Draw a card."), "Draw a card.");
    "s08:self_name".to_owned()
}

fn s09_generic_short_name_not_shadowed() -> String {
    let norm = normalize_self_name("The, Wanderer", "The card says the answer.");
    assert!(!norm.contains(CARDNAME_TOKEN));
    "s09:generic_short_name".to_owned()
}

fn s10_mana_ability_cr_605_vs_targeted_vs_loyalty() -> String {
    let mana = compile_card_rules(&bp(
        "Verdant Rock",
        "Artifact",
        Some("{2}"),
        "{T}: Add {G}{U}.",
    ))
    .expect("mana rock");
    assert!(matches!(
        &mana.rules[0],
        CompiledRule::Activated { cost, is_mana_ability: true, effect, .. }
            if cost.kind == ActivatedCostKind::ManaAbility
                && cost.tap_action == TapCostKind::Tap
                && effect.mana_added == vec![ManaSymbolIr::Colored('G'), ManaSymbolIr::Colored('U')]
    ));

    let targeted = compile_card_rules(&bp(
        "Spark Rock",
        "Artifact",
        Some("{2}"),
        "{T}: Add {R} and deal 1 damage to any target.",
    ))
    .expect("targeted");
    assert!(matches!(
        &targeted.rules[0],
        CompiledRule::Activated { cost, is_mana_ability: false, .. }
            if cost.kind == ActivatedCostKind::Standard
    ));

    let loyalty = compile_card_rules(&bp_layout(
        "Pyre Sage",
        "Legendary Planeswalker - Pyre",
        Some("{3}{R}"),
        "0: Add {R}.",
        CardLayout::Planeswalker,
    ))
    .expect("loyalty");
    assert!(matches!(
        &loyalty.rules[0],
        CompiledRule::Activated { cost, is_mana_ability: false, .. }
            if cost.kind == ActivatedCostKind::Loyalty
                && cost.loyalty_delta.as_deref() == Some("0")
    ));
    "s10:mana_vs_targeted_loyalty".to_owned()
}

fn s11_activated_cost_components_parsed() -> String {
    let compiled = compile_card_rules(&bp(
        "Altar Engine",
        "Artifact",
        Some("{4}"),
        "{X}, {Q}, Sacrifice a creature, Discard a card, Exile a card, Remove a charge counter, Pay 2 life: Draw X cards.",
    ))
    .expect("altar");
    match &compiled.rules[0] {
        CompiledRule::Activated { cost, effect, .. } => {
            assert_eq!(cost.tap_action, TapCostKind::Untap);
            assert!(cost.has_x);
            assert!(cost.sacrifice.is_some());
            assert!(cost.discard.is_some());
            assert!(cost.exile.is_some());
            assert!(cost.remove_counters.is_some());
            assert_eq!(cost.pay_life, Some(2));
            assert!(effect.uses_x);
        }
        other => panic!("expected Activated, got {other:?}"),
    }
    assert!(
        compiled
            .x_cost
            .as_ref()
            .is_some_and(|x| x.in_activated_cost && x.effect_x_references == 1)
    );
    "s11:activated_costs".to_owned()
}

fn s12_equip_keyword_and_colon_forms() -> String {
    let kw = compile_card_rules(&bp(
        "Iron Blade",
        "Artifact - Equipment",
        Some("{1}"),
        "Equip {2}",
    ))
    .expect("equip kw");
    assert!(matches!(
        &kw.rules[0],
        CompiledRule::Activated { cost, is_mana_ability: false, .. }
            if cost.kind == ActivatedCostKind::Equip && cost.mana_symbols == vec![ManaSymbolIr::Generic(2)]
    ));
    assert!(kw.citations.iter().any(|c| c.label == "CR 702.6"));
    let col = compile_card_rules(&bp(
        "Gilt Mail",
        "Artifact - Equipment",
        Some("{2}"),
        "Equip {1}: Attach Gilt Mail.",
    ))
    .expect("equip colon");
    assert!(matches!(
        &col.rules[0],
        CompiledRule::Activated { cost, .. } if cost.kind == ActivatedCostKind::Equip
    ));
    "s12:equip_forms".to_owned()
}

fn s13_delayed_trigger_cr_603_7() -> String {
    let compiled = compile_card_rules(&bp(
        "Time Echo",
        "Instant",
        Some("{U}"),
        "At the beginning of the next end step, draw a card.",
    ))
    .expect("delayed");
    assert!(matches!(
        &compiled.rules[0],
        CompiledRule::Triggered { trigger, citations, .. }
            if trigger.kind == TriggerKind::Delayed
                && trigger.delayed
                && citations.iter().any(|c| c.label == "CR 603.7")
    ));
    "s13:delayed_trigger".to_owned()
}

fn s14_saga_chapters_and_layout_citations() -> String {
    let compiled = compile_card_rules(&bp_layout(
        "Song of Brass",
        "Enchantment - Saga",
        Some("{2}{W}"),
        "I, II \u{2014} Create a 1/1 Spirit token.\nIII \u{2014} Draw two cards.",
        CardLayout::Saga,
    ))
    .expect("saga");
    assert_eq!(compiled.rules.len(), 2);
    assert!(matches!(
        &compiled.rules[0],
        CompiledRule::Triggered { trigger, .. }
            if trigger.kind == TriggerKind::SagaChapter && trigger.chapter_spec.as_deref() == Some("I, II")
    ));
    assert!(compiled.citations.iter().any(|c| c.label == "CR 714"));
    "s14:saga_chapters".to_owned()
}

fn s15_trigger_kind_classification_matrix() -> String {
    let cases = [
        (
            "When CARDNAME enters, draw a card.",
            TriggerKind::EntersTheBattlefield,
        ),
        (
            "When CARDNAME leaves the battlefield, draw a card.",
            TriggerKind::LeavesTheBattlefield,
        ),
        ("When CARDNAME dies, draw a card.", TriggerKind::Dies),
        (
            "Whenever CARDNAME attacks, draw a card.",
            TriggerKind::Attacks,
        ),
        (
            "Whenever CARDNAME blocks, draw a card.",
            TriggerKind::Blocks,
        ),
        (
            "Whenever CARDNAME deals combat damage, draw a card.",
            TriggerKind::DealsCombatDamage,
        ),
        (
            "At the beginning of your upkeep, draw a card.",
            TriggerKind::BeginningOfUpkeep,
        ),
        (
            "At the beginning of combat, draw a card.",
            TriggerKind::BeginningOfCombat,
        ),
        (
            "At the beginning of your precombat main phase, draw a card.",
            TriggerKind::BeginningOfPrecombatMain,
        ),
        (
            "At the beginning of your end step, draw a card.",
            TriggerKind::BeginningOfEndStep,
        ),
        ("At the end of turn, draw a card.", TriggerKind::EndOfTurn),
        (
            "Whenever you draw a card, gain 1 life.",
            TriggerKind::YouDraw,
        ),
        (
            "Whenever you cast a spell, draw a card.",
            TriggerKind::YouCastSpell,
        ),
        (
            "Whenever a coin lands, draw a card.",
            TriggerKind::OtherEvent,
        ),
    ];
    for (text, expected) in cases {
        let c = compile_card_rules(&bp("Trig Probe", "Creature", Some("{1}"), text)).expect("trig");
        assert!(
            matches!(
                &c.rules[0],
                CompiledRule::Triggered { trigger, .. } if trigger.kind == expected
            ),
            "failed for {text}"
        );
    }
    "s15:trigger_matrix".to_owned()
}

fn s16_modal_multiline_and_inline() -> String {
    let multi = compile_card_rules(&bp(
        "Choice Rite",
        "Sorcery",
        Some("{2}{U}"),
        "Choose one or both \u{2014}\n\u{2022} Draw a card.\n\u{2022} Destroy target artifact.",
    ))
    .expect("multi modal");
    assert!(matches!(
        &multi.rules[0],
        CompiledRule::Modal { modal, .. }
            if modal.min_picks == 1 && modal.max_picks == 2 && modal.modes.len() == 2
    ));
    let inline = compile_card_rules(&bp(
        "Quick Modal",
        "Instant",
        Some("{1}{W}"),
        "Choose one or more - Draw a card; Exile target artifact; Destroy target enchantment.",
    ))
    .expect("inline modal");
    assert!(matches!(
        &inline.rules[0],
        CompiledRule::Modal { modal, .. }
            if modal.min_picks == 1 && modal.max_picks == 3 && modal.modes.len() == 3
    ));
    "s16:modal_variants".to_owned()
}

fn s17_modal_pick_counts_two_three_four() -> String {
    for (hdr, expected) in [
        ("Choose two", 2u8),
        ("Choose three", 3u8),
        ("Choose four", 4u8),
    ] {
        let text = format!("{hdr} -\n- Draw a card.\n- Scry 1.\n- Mill 1.\n- Investigate.");
        let c = compile_card_rules(&bp("Multi Pick", "Sorcery", Some("{3}"), &text)).expect("pick");
        assert!(matches!(
            &c.rules[0],
            CompiledRule::Modal { modal, .. } if modal.min_picks == expected && modal.max_picks == expected
        ));
    }
    "s17:modal_picks".to_owned()
}

fn s18_replacement_and_prevention_matrix() -> String {
    let cases = [
        (
            "Prevent the next 3 damage that would be dealt to any target.",
            ReplacementKind::PreventDamage,
            true,
        ),
        (
            "CARDNAME enters tapped.",
            ReplacementKind::EntersTapped,
            false,
        ),
        (
            "CARDNAME enters with two +1/+1 counters on it.",
            ReplacementKind::EntersWithCounters,
            false,
        ),
        (
            "If a creature would be put into a graveyard from anywhere, exile it instead.",
            ReplacementKind::ZoneChangeRedirect,
            false,
        ),
        (
            "If you would draw a card, mill two cards instead.",
            ReplacementKind::DrawReplacement,
            false,
        ),
        (
            "If one or more tokens would be created, twice that many are created instead.",
            ReplacementKind::TokenOrCounterMultiplier,
            false,
        ),
        (
            "Skip your draw step.",
            ReplacementKind::SkipStepOrPhase,
            false,
        ),
        (
            "CARDNAME can't be countered.",
            ReplacementKind::CantBeCountered,
            false,
        ),
        (
            "As CARDNAME enters, choose a color.",
            ReplacementKind::AsEntersChoice,
            false,
        ),
        (
            "If damage would be dealt to CARDNAME, double it instead.",
            ReplacementKind::ReplaceDamage,
            false,
        ),
        (
            "If a permanent would phase out, return it instead.",
            ReplacementKind::GenericInstead,
            false,
        ),
    ];
    for (text, kind, prev) in cases {
        let c =
            compile_card_rules(&bp("Repl Probe", "Enchantment", Some("{2}"), text)).expect("repl");
        assert!(
            matches!(
                &c.rules[0],
                CompiledRule::Replacement { template, .. }
                    if template.kind == kind && template.is_prevention == prev
            ),
            "failed for {text}"
        );
    }
    "s18:replacement_matrix".to_owned()
}

fn s19_static_layers_1_through_7() -> String {
    let l1 = compile_card_rules(&bp(
        "Clone",
        "Creature",
        Some("{3}{U}"),
        "CARDNAME enters as a copy of target creature.",
    ))
    .unwrap();
    assert!(matches!(&l1.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 1));
    let l2 = compile_card_rules(&bp(
        "Take",
        "Enchantment",
        Some("{2}{U}"),
        "You control enchanted creature.",
    ))
    .unwrap();
    assert!(matches!(&l2.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 2));
    let l3 = compile_card_rules(&bp(
        "Shift",
        "Enchantment",
        Some("{1}{U}"),
        "Each creature becomes the chosen creature type.",
    ))
    .unwrap();
    assert!(matches!(&l3.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 3));
    let l4 = compile_card_rules(&bp(
        "Moon",
        "Enchantment",
        Some("{2}{R}"),
        "Nonbasic lands are Mountains.",
    ))
    .unwrap();
    assert!(matches!(&l4.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 4));
    let l5 = compile_card_rules(&bp(
        "Hue",
        "Enchantment",
        Some("{1}{U}"),
        "All permanents are the chosen color.",
    ))
    .unwrap();
    assert!(matches!(&l5.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 5));
    let l6 = compile_card_rules(&bp(
        "Null",
        "Enchantment",
        Some("{2}{U}"),
        "Creatures lose all abilities.",
    ))
    .unwrap();
    assert!(
        matches!(&l6.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 6 && effect.removes_all_abilities)
    );
    let l7b = compile_card_rules(&bp(
        "Humble",
        "Enchantment",
        Some("{1}{W}"),
        "Creatures have base power and toughness 1/1.",
    ))
    .unwrap();
    assert!(
        matches!(&l7b.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 7 && effect.sublayer.as_deref() == Some("7b") && effect.base_pt == Some((1, 1)))
    );
    let l7d = compile_card_rules(&bp(
        "Twist",
        "Enchantment",
        Some("{1}{R}"),
        "Each creature's power and toughness are switched.",
    ))
    .unwrap();
    assert!(
        matches!(&l7d.rules[0], CompiledRule::StaticLayer { effect, .. } if effect.layer == 7 && effect.sublayer.as_deref() == Some("7d"))
    );
    "s19:layers_1_to_7".to_owned()
}

fn s20_alt_and_additional_costs() -> String {
    let cases = [
        ("Flashback {2}{R}", "flashback"),
        ("Foretell {1}{U}", "foretell"),
        (
            "Escape\u{2014}{2}{B}, Exile three other cards from your graveyard.",
            "escape",
        ),
        ("Kicker {1}{G}", "kicker"),
        (
            "As an additional cost to cast this spell, sacrifice a creature.",
            "additional_cost",
        ),
        ("This spell costs {1} less to cast.", "cost_modification"),
        ("Mutate {2}{G}{U}", "mutate"),
        ("Morph {3}", "morph"),
        ("Disguise {2}", "disguise"),
    ];
    for (text, kind) in cases {
        let c = compile_card_rules(&bp("Alt Probe", "Sorcery", Some("{2}"), text)).expect("alt");
        assert!(
            matches!(
                &c.rules[0],
                CompiledRule::AltOrAdditionalCost { kind: k, .. } if k == kind
            ),
            "failed for {text}"
        );
    }
    "s20:alt_costs".to_owned()
}

fn s21_x_cost_spec_and_constraint() -> String {
    let c = compile_card_rules(&bp(
        "Solar Nova",
        "Sorcery",
        Some("{X}{R}{R}"),
        "Solar Nova deals X damage to each player. X can't be 0.",
    ))
    .expect("x cost");
    let x = c.x_cost.expect("x_cost present");
    assert!(x.in_mana_cost);
    assert!(!x.in_activated_cost);
    assert_eq!(x.effect_x_references, 1);
    assert_eq!(x.constraint.as_deref(), Some("X can't be 0"));
    "s21:x_cost_spec".to_owned()
}

fn s22_unsupported_diagnostics_and_status() -> String {
    let c = compile_card_rules(&bp(
        "Edge Mix",
        "Sorcery",
        Some("{1}"),
        "Draw a card.\nAdd {G\n(Pure reminder.)\nFlip a coin.\nEach player antes the top card.\nZzyzx blurf.",
    ))
    .expect("edge mix");
    assert_eq!(c.status, CompilationStatus::Partial);
    assert_eq!(c.status.as_str(), "partial");
    assert!(
        c.unsupported_clauses
            .iter()
            .any(|u| u.reason == UnsupportedReason::MalformedSymbolBrace)
    );
    assert!(
        c.unsupported_clauses
            .iter()
            .any(|u| u.reason == UnsupportedReason::EmptyAfterNormalization)
    );
    assert!(
        c.unsupported_clauses
            .iter()
            .any(|u| u.reason == UnsupportedReason::ExternalOrMetaRule)
    );
    assert!(
        c.unsupported_clauses
            .iter()
            .any(|u| u.reason == UnsupportedReason::UnrecognizedClause)
    );
    assert!(c.rules[0].is_compiled() && !c.rules[0].is_unsupported());
    assert!(!c.rules[1].is_compiled() && c.rules[1].is_unsupported());
    "s22:unsupported_reasons".to_owned()
}

fn s23_vanilla_card_compiles_with_full_confidence() -> String {
    let c = compile_card_rules(&bp("Stone Bear", "Creature - Bear", Some("{1}{G}"), "")).unwrap();
    assert_eq!(c.status, CompilationStatus::Compiled);
    assert_eq!(c.status.as_str(), "compiled");
    assert!(c.rules.is_empty());
    assert_eq!(c.confidence_bps, 10_000);
    assert!(c.x_cost.is_none());
    "s23:vanilla".to_owned()
}

fn s24_cr_citation_parse_and_missing_check() -> String {
    let valid = CrCitation::parse("CR 603.2").expect("valid");
    assert_eq!(valid.section, RuleSection::SpellsAbilitiesAndEffects);
    assert!(CrCitation::parse("cr 704.5s").is_ok());
    assert!(matches!(
        CrCitation::parse("not-a-rule"),
        Err(OracleCompilerError::InvalidCrCitation { .. })
    ));
    assert!(CrCitation::from_mechanics_const("CR 613.4c").is_some());
    assert!(CrCitation::from_mechanics_const("bad").is_none());
    let sample_cr = "\
These rules are effective as of November 6, 2026

Contents
6. Spells, Abilities, and Effects

Credits

6. Spells, Abilities, and Effects
603. Handling Triggered Abilities
603.2. Whenever a game event matches a trigger condition, it triggers.

Glossary
Stack
A zone.

Credits
";
    let cr = ComprehensiveRules::parse(sample_cr).expect("parse cr");
    let missing = find_missing_cr_citations(
        &[valid, CrCitation::from_rule(RuleNumber::sub(999, 1))],
        &cr,
    );
    assert_eq!(missing, vec!["CR 999.1".to_owned()]);
    "s24:cr_citations".to_owned()
}

fn s25_compile_oracle_card_bridge() -> String {
    let oracle_card = wild_showcase_catalog()
        .into_iter()
        .next()
        .expect("showcase catalog has at least one card");
    let compiled = compile_oracle_card(&oracle_card, "TST").expect("bridge");
    assert_eq!(compiled.set_code, "TST");
    assert_eq!(compiled.card_name, oracle_card.card.name);
    assert!(!compiled.rules.is_empty());
    "s25:oracle_bridge".to_owned()
}

fn s26_layout_citations_battle_dfc_adventure_pw() -> String {
    let battle = compile_card_rules(&bp_layout(
        "Siege Gate",
        "Battle - Siege",
        Some("{2}{R}"),
        "When Siege Gate enters, draw a card.",
        CardLayout::Battle,
    ))
    .unwrap();
    assert!(battle.citations.iter().any(|c| c.label == "CR 310"));
    let dfc = compile_card_rules(&bp_layout(
        "Twin Soul",
        "Creature",
        Some("{1}{W}"),
        "Flying",
        CardLayout::TransformDfc,
    ))
    .unwrap();
    assert!(dfc.citations.iter().any(|c| c.label == "CR 712"));
    let mdfc = compile_card_rules(&bp_layout(
        "Split Path",
        "Land",
        None,
        "CARDNAME enters tapped.",
        CardLayout::ModalDfc,
    ))
    .unwrap();
    assert!(mdfc.citations.iter().any(|c| c.label == "CR 712"));
    let adv = compile_card_rules(&bp_layout(
        "Errant Knight",
        "Creature - Knight",
        Some("{2}{W}"),
        "Flying",
        CardLayout::Adventure,
    ))
    .unwrap();
    assert!(!adv.citations.is_empty());
    let pw = compile_card_rules(&bp_layout(
        "Star Seer",
        "Legendary Planeswalker - Seer",
        Some("{3}{U}"),
        "+1: Draw a card.",
        CardLayout::Planeswalker,
    ))
    .unwrap();
    assert!(pw.citations.iter().any(|c| c.label == "CR 306.5"));
    "s26:layout_citations".to_owned()
}

fn s27_keyword_parameters_and_mana_symbols() -> String {
    let ward =
        compile_card_rules(&bp("Glass Shield", "Artifact", Some("{1}"), "Ward {2}.")).unwrap();
    assert!(matches!(
        &ward.rules[0],
        CompiledRule::Keyword { keyword, parameter: Some(p), .. }
            if keyword == "ward" && p == "{2}"
    ));
    let tokens = tokenize_oracle_line("{X}{0}{C}{E}{S}{W/U}{B/P}{FOO}");
    assert_eq!(tokens.len(), 8);
    let c = compile_card_rules(&bp(
        "Weird Source",
        "Artifact",
        Some("{1}"),
        "{T}: Add {X}{0}{C}{E}{S}{W/U}{B/P}{FOO}.",
    ))
    .unwrap();
    assert!(matches!(
        &c.rules[0],
        CompiledRule::Activated { effect, .. }
            if effect.mana_added == vec![
                ManaSymbolIr::VariableX,
                ManaSymbolIr::Generic(0),
                ManaSymbolIr::Colorless,
                ManaSymbolIr::Energy,
                ManaSymbolIr::Snow,
                ManaSymbolIr::Hybrid("W/U".to_owned()),
                ManaSymbolIr::Phyrexian("B/P".to_owned()),
                ManaSymbolIr::Raw("FOO".to_owned()),
            ]
    ));
    "s27:keywords_and_symbols".to_owned()
}

fn s28_duration_kinds_matrix() -> String {
    let cases = [
        (
            "Target creature gets +1/+1 until end of turn.",
            DurationKind::UntilEndOfTurn,
        ),
        (
            "Target creature gets +1/+1 until your next turn.",
            DurationKind::UntilYourNextTurn,
        ),
        (
            "Target creature gets +1/+1 until end of combat.",
            DurationKind::UntilEndOfCombat,
        ),
        (
            "Target creature gets +1/+1 for as long as it remains exiled.",
            DurationKind::ForAsLongAsExiled,
        ),
        (
            "Target creature gets +1/+1 as long as you control an artifact.",
            DurationKind::AsLongAsControlled,
        ),
        (
            "Target creature gets +1/+1 this turn.",
            DurationKind::ThisTurn,
        ),
        (
            "Other creatures you control get +1/+1.",
            DurationKind::Permanent,
        ),
    ];
    for (text, expected) in cases {
        let c = compile_card_rules(&bp("Dur Probe", "Enchantment", Some("{1}"), text)).unwrap();
        assert!(
            matches!(
                &c.rules[0],
                CompiledRule::StaticLayer { effect, .. } if effect.duration == expected
            ),
            "failed for {text}"
        );
    }
    "s28:durations".to_owned()
}

fn s29_bytecode_bounds_and_execution_budget() -> String {
    assert_eq!(DEFAULT_BYTECODE_INSTRUCTION_CAP, 256);
    assert_eq!(DEFAULT_EXECUTION_FUEL, 1_024);
    assert_eq!(RULE_COMPILER_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_instruction_cap_pure(0), 1);
    assert_eq!(
        clamp_instruction_cap_pure(usize::MAX),
        MAX_BYTECODE_INSTRUCTIONS
    );
    assert_eq!(
        validate_instruction_count_pure(0, 8),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_instruction_count_pure(9, 8),
        Err(BytecodeBoundsError::InstructionCountExceeded { count: 9, cap: 8 })
    );
    assert_eq!(
        validate_jump_target_pure(0, 0),
        Err(BytecodeBoundsError::EmptyProgram)
    );
    assert_eq!(
        validate_jump_target_pure(3, 3),
        Err(BytecodeBoundsError::JumpTargetOutOfBounds { target: 3, len: 3 })
    );
    assert_eq!(validate_jump_targets_slice(&[0, 2], 3), Ok(2));
    assert_eq!(clamp_fuel_budget_pure(0), MIN_EXECUTION_FUEL);
    assert_eq!(clamp_fuel_budget_pure(u32::MAX), MAX_EXECUTION_FUEL);
    assert_eq!(
        consume_fuel_step_pure(2, 3),
        Err(BytecodeBoundsError::FuelExhausted {
            remaining: 2,
            cost: 3
        })
    );
    let st = ExecutionBudgetState::new(5, 1);
    let st2 = st.step_op_pure(5).expect("step ok");
    assert_eq!(
        st2.step_op_pure(0),
        Err(BytecodeBoundsError::OpBudgetExceeded {
            executed: 1,
            budget: 1
        })
    );
    let c = compile_card_rules(&bp("Cap Test", "Instant", Some("{R}"), "Draw a card.")).unwrap();
    assert_eq!(validate_compiled_card_rule_count(&c, 1), Ok(1));
    "s29:bytecode_bounds".to_owned()
}

fn s30_audit_blueprints_and_sample_cap() -> String {
    let mut cards = Vec::new();
    for i in 0..30 {
        cards.push(bp(
            &format!("Junk {i}"),
            "Sorcery",
            Some("{1}"),
            "Zzyzx unknown op.",
        ));
    }
    let audit = audit_blueprints("junk-30", &cards).expect("audit");
    assert_eq!(audit.total_cards, 30);
    assert_eq!(audit.fallback_cards, 30);
    assert_eq!(audit.sample_unsupported.len(), 25);
    assert_eq!(audit.fallback_bps, 10_000);
    let empty = audit_blueprints("empty", &[]).expect("empty");
    assert_eq!(empty.total_cards, 0);
    "s30:audit_cap".to_owned()
}

fn s31_corpus_and_chunk_audit_determinism() -> String {
    let ref_len = combined_reference_corpus().len();
    assert!(ref_len > 0);
    let a = audit_catalog_scale_corpus().expect("corpus");
    assert_eq!(a.total_cards, ref_len);
    assert_eq!(a.layouts_covered, 23);
    assert_eq!(a.factory_families_covered, 12);
    let c1 = audit_catalog_chunks(1, 16).expect("chunk 1");
    let c2 = audit_catalog_chunks(1, 16).expect("chunk 2");
    assert_eq!(c1.digest_hex, c2.digest_hex);
    assert_eq!(c1.total_cards, 16);
    "s31:corpus_determinism".to_owned()
}

fn s32_showcase_report_and_json_roundtrip() -> String {
    let templates = template_showcase_blueprints();
    assert!(!templates.is_empty());
    let report = run_oracle_rule_compiler_showcase();
    let json = run_oracle_rule_compiler_showcase_json().expect("json");
    let back: OracleRuleCompilerReport = serde_json::from_str(&json).expect("decode");
    assert_eq!(back, report);
    assert_eq!(back.digest_hex.len(), 16);
    "s32:showcase_roundtrip".to_owned()
}

#[test]
fn g223_1_rule_compiler_edges_suite() {
    type ScenarioEntry = (&'static str, fn() -> String);
    let scenarios: &[ScenarioEntry] = &[
        ("s01", s01_unicode_minus_multidigit_pt_pair),
        ("s02", s02_counter_spell_not_miscompiled_as_static_layer),
        ("s03", s03_target_selector_no_overlapping_duplicate),
        ("s04", s04_restart_game_cites_cr_728),
        ("s05", s05_subgame_cites_cr_730),
        ("s06", s06_static_lord_still_layer_7c),
        ("s07", s07_strict_and_tolerant_tokenizer_braces),
        ("s08", s08_self_name_normalization_variants),
        ("s09", s09_generic_short_name_not_shadowed),
        ("s10", s10_mana_ability_cr_605_vs_targeted_vs_loyalty),
        ("s11", s11_activated_cost_components_parsed),
        ("s12", s12_equip_keyword_and_colon_forms),
        ("s13", s13_delayed_trigger_cr_603_7),
        ("s14", s14_saga_chapters_and_layout_citations),
        ("s15", s15_trigger_kind_classification_matrix),
        ("s16", s16_modal_multiline_and_inline),
        ("s17", s17_modal_pick_counts_two_three_four),
        ("s18", s18_replacement_and_prevention_matrix),
        ("s19", s19_static_layers_1_through_7),
        ("s20", s20_alt_and_additional_costs),
        ("s21", s21_x_cost_spec_and_constraint),
        ("s22", s22_unsupported_diagnostics_and_status),
        ("s23", s23_vanilla_card_compiles_with_full_confidence),
        ("s24", s24_cr_citation_parse_and_missing_check),
        ("s25", s25_compile_oracle_card_bridge),
        ("s26", s26_layout_citations_battle_dfc_adventure_pw),
        ("s27", s27_keyword_parameters_and_mana_symbols),
        ("s28", s28_duration_kinds_matrix),
        ("s29", s29_bytecode_bounds_and_execution_budget),
        ("s30", s30_audit_blueprints_and_sample_cap),
        ("s31", s31_corpus_and_chunk_audit_determinism),
        ("s32", s32_showcase_report_and_json_roundtrip),
    ];

    let mut digest = FNV_OFFSET_BASIS;
    for (id, func) in scenarios {
        let label = func();
        digest = fnv1a_str(digest, id);
        digest = fnv1a_str(digest, &label);
    }

    println!(
        "G223_1_DIGEST=0x{digest:016x} SCENARIOS={}",
        scenarios.len()
    );
    assert_eq!(scenarios.len(), 32);
    assert_eq!(digest, 0x1ab9db9bd6d63543);
}
