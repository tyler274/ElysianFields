//! Integration tests for `ef-oracle-rule-compiler`.

use ef_mtg_card_factory::{CardBlueprintInput, MechanicBindingKind};
use ef_mtg_cr::{ComprehensiveRules, RuleNumber, RuleSection};
use ef_mtg_oracle::{CardLayout, wild_showcase_catalog};
use ef_oracle_rule_compiler::{
    ActivatedCostKind, CARDNAME_TOKEN, CompilationStatus, CompiledRule, ControllerScope,
    CrCitation, DurationKind, ManaSymbolIr, OracleCompilerError, OracleRuleCompilerReport,
    OracleToken, ReplacementKind, TapCostKind, TargetCount, TargetKind, TriggerKind,
    UnsupportedReason, audit_blueprints, audit_catalog_chunks, audit_catalog_scale_corpus,
    compile_card_rules, compile_oracle_card, find_missing_cr_citations, normalize_self_name,
    run_oracle_rule_compiler_showcase, run_oracle_rule_compiler_showcase_json,
    tokenize_oracle_line, tokenize_oracle_line_strict,
};

fn bp(name: &str, type_line: &str, mana_cost: Option<&str>, oracle: &str) -> CardBlueprintInput {
    CardBlueprintInput {
        card_name: name.to_owned(),
        set_code: "TST".to_owned(),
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

#[test]
fn compiles_etb_trigger_with_cr_603_6a_citation() {
    let input = bp(
        "Solar Envoy",
        "Creature — Angel",
        Some("{2}{W}"),
        "When Solar Envoy enters, draw a card.",
    );
    let compiled = compile_card_rules(&input).expect("compile ETB");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert_eq!(compiled.rules.len(), 1);
    match &compiled.rules[0] {
        CompiledRule::Triggered {
            trigger,
            effect,
            citations,
            ..
        } => {
            assert_eq!(trigger.kind, TriggerKind::EntersTheBattlefield);
            assert_eq!(trigger.subject, CARDNAME_TOKEN);
            assert!(!trigger.delayed);
            assert!(effect.draw_cards.is_some());
            assert!(citations.iter().any(|c| c.label == "CR 603.2"));
            assert!(citations.iter().any(|c| c.label == "CR 603.6a"));
        }
        other => panic!("expected Triggered rule, got {other:?}"),
    }
}

#[test]
fn compiles_dies_and_attack_triggers() {
    let input = bp(
        "Ashen Vanguard",
        "Creature — Knight",
        Some("{1}{B}{R}"),
        "When Ashen Vanguard attacks, it deals 2 damage to any target.\nWhen Ashen Vanguard dies, each player discards a card.",
    );
    let compiled = compile_card_rules(&input).expect("compile dies/attack");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert_eq!(compiled.rules.len(), 2);

    match &compiled.rules[0] {
        CompiledRule::Triggered {
            trigger,
            effect,
            citations,
            ..
        } => {
            assert_eq!(trigger.kind, TriggerKind::Attacks);
            assert!(effect.deal_damage.is_some());
            assert!(
                effect
                    .targets
                    .iter()
                    .any(|t| t.kind == TargetKind::AnyTarget)
            );
            assert!(citations.iter().any(|c| c.label == "CR 508.1m"));
        }
        other => panic!("expected attacks trigger, got {other:?}"),
    }

    match &compiled.rules[1] {
        CompiledRule::Triggered {
            trigger,
            effect,
            citations,
            ..
        } => {
            assert_eq!(trigger.kind, TriggerKind::Dies);
            assert!(
                effect
                    .targets
                    .iter()
                    .any(|t| t.kind == TargetKind::EachPlayer
                        && t.controller_scope == ControllerScope::Each)
            );
            assert!(citations.iter().any(|c| c.label == "CR 700.4"));
        }
        other => panic!("expected dies trigger, got {other:?}"),
    }
}

#[test]
fn compiles_upkeep_and_delayed_triggers() {
    let input = bp(
        "Chronos Pendulum",
        "Artifact",
        Some("{3}"),
        "At the beginning of your upkeep, draw a card.\nAt the beginning of the next end step, sacrifice Chronos Pendulum.",
    );
    let compiled = compile_card_rules(&input).expect("compile upkeep/delayed");
    assert_eq!(compiled.rules.len(), 2);
    assert!(matches!(
        &compiled.rules[0],
        CompiledRule::Triggered { trigger, .. }
            if trigger.kind == TriggerKind::BeginningOfUpkeep && !trigger.delayed
    ));
    assert!(matches!(
        &compiled.rules[1],
        CompiledRule::Triggered { trigger, citations, .. }
            if trigger.kind == TriggerKind::Delayed
                && trigger.delayed
                && citations.iter().any(|c| c.label == "CR 603.7")
    ));
}

#[test]
fn compiles_saga_chapters_with_mechanics_citation() {
    let mut input = bp(
        "Song of Belobog",
        "Enchantment — Saga",
        Some("{1}{W}"),
        "I, II — Search your library for a Plains card.\nIII — Create a 2/2 Knight token.",
    );
    input.layout = CardLayout::Saga;
    let compiled = compile_card_rules(&input).expect("compile saga");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert_eq!(compiled.rules.len(), 2);
    match &compiled.rules[0] {
        CompiledRule::Triggered {
            trigger, citations, ..
        } => {
            assert_eq!(trigger.kind, TriggerKind::SagaChapter);
            assert_eq!(trigger.chapter_spec.as_deref(), Some("I, II"));
            assert!(citations.iter().any(|c| c.label == "CR 704.5s"));
        }
        other => panic!("expected Saga chapter trigger, got {other:?}"),
    }
}

#[test]
fn classifies_mana_ability_and_complex_activated_cost() {
    let input = bp(
        "Astral Conduit",
        "Artifact",
        Some("{2}"),
        "{T}: Add {U}{R}.\n{2}{R}, {T}, Sacrifice Astral Conduit, Pay 2 life: Astral Conduit deals 3 damage to any target.",
    );
    let compiled = compile_card_rules(&input).expect("compile activated");
    assert_eq!(compiled.status, CompilationStatus::Compiled);

    match &compiled.rules[0] {
        CompiledRule::Activated {
            cost,
            effect,
            is_mana_ability,
            citations,
            ..
        } => {
            assert!(*is_mana_ability);
            assert_eq!(cost.kind, ActivatedCostKind::ManaAbility);
            assert_eq!(cost.tap_action, TapCostKind::Tap);
            assert_eq!(
                effect.mana_added,
                vec![ManaSymbolIr::Colored('U'), ManaSymbolIr::Colored('R')]
            );
            assert!(citations.iter().any(|c| c.label == "CR 605.1"));
        }
        other => panic!("expected mana ability, got {other:?}"),
    }

    match &compiled.rules[1] {
        CompiledRule::Activated {
            cost,
            is_mana_ability,
            ..
        } => {
            assert!(!*is_mana_ability);
            assert_eq!(cost.kind, ActivatedCostKind::Standard);
            assert_eq!(cost.tap_action, TapCostKind::Tap);
            assert_eq!(cost.pay_life, Some(2));
            assert!(cost.sacrifice.is_some());
            assert!(cost.mana_symbols.contains(&ManaSymbolIr::Generic(2)));
            assert!(cost.mana_symbols.contains(&ManaSymbolIr::Colored('R')));
        }
        other => panic!("expected standard activated ability, got {other:?}"),
    }
}

#[test]
fn compiles_planeswalker_loyalty_and_unicode_minus() {
    let mut input = bp(
        "Bronya, Supreme Guardian",
        "Legendary Planeswalker — Bronya",
        Some("{2}{W}{U}"),
        "+1: Scry 1.\n\u{2212}3: Draw two cards.",
    );
    input.layout = CardLayout::Planeswalker;
    input.loyalty = Some("4".to_owned());
    let compiled = compile_card_rules(&input).expect("compile planeswalker");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert!(compiled.citations.iter().any(|c| c.label == "CR 704.5i"));
    assert!(compiled.citations.iter().any(|c| c.label == "CR 704.5j"));

    match &compiled.rules[1] {
        CompiledRule::Activated { cost, .. } => {
            assert_eq!(cost.kind, ActivatedCostKind::Loyalty);
            assert_eq!(cost.loyalty_delta.as_deref(), Some("-3"));
        }
        other => panic!("expected loyalty ability, got {other:?}"),
    }
}

#[test]
fn compiles_static_layer_pt_delta_and_keyword_grant() {
    let input = bp(
        "Starlight Greaves",
        "Artifact — Equipment",
        Some("{2}"),
        "Equipped creature gets +2/+1 and has haste.\nEquip {2}",
    );
    let compiled = compile_card_rules(&input).expect("compile equipment");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert_eq!(compiled.rules.len(), 2);

    match &compiled.rules[0] {
        CompiledRule::StaticLayer {
            effect, citations, ..
        } => {
            assert_eq!(effect.layer, 7);
            assert_eq!(effect.sublayer.as_deref(), Some("7c"));
            assert_eq!(effect.pt_delta, Some((2, 1)));
            assert!(effect.granted_keywords.contains(&"haste".to_owned()));
            assert_eq!(effect.target.kind, TargetKind::AttachedCreature);
            assert_eq!(effect.duration, DurationKind::Permanent);
            assert!(citations.iter().any(|c| c.label == "CR 613.4c"));
            assert!(citations.iter().any(|c| c.label == "CR 613.1f"));
        }
        other => panic!("expected StaticLayer, got {other:?}"),
    }

    match &compiled.rules[1] {
        CompiledRule::Activated {
            cost, citations, ..
        } => {
            assert_eq!(cost.kind, ActivatedCostKind::Equip);
            assert_eq!(cost.mana_symbols, vec![ManaSymbolIr::Generic(2)]);
            assert!(citations.iter().any(|c| c.label == "CR 702.6"));
        }
        other => panic!("expected Equip activated ability, got {other:?}"),
    }
}

#[test]
fn compiles_static_layer_base_pt_and_ability_removal() {
    let input = bp(
        "Quiet Chamber",
        "Enchantment",
        Some("{2}{W}{W}"),
        "All creatures lose all abilities and have base power and toughness 1/1.",
    );
    let compiled = compile_card_rules(&input).expect("compile humility-like");
    match &compiled.rules[0] {
        CompiledRule::StaticLayer {
            effect, citations, ..
        } => {
            assert_eq!(effect.layer, 7);
            assert_eq!(effect.sublayer.as_deref(), Some("7b"));
            assert_eq!(effect.base_pt, Some((1, 1)));
            assert!(effect.removes_all_abilities);
            assert!(citations.iter().any(|c| c.label == "CR 613.4b"));
            assert!(citations.iter().any(|c| c.label == "CR 613.1f"));
        }
        other => panic!("expected StaticLayer, got {other:?}"),
    }
}

#[test]
fn classifies_static_layers_1_2_4_and_5() {
    let cases = [
        ("Mirage enters as a copy of target creature.", 1u8),
        ("You control enchanted creature.", 2u8),
        ("Nonbasic lands are Mountains.", 4u8),
        ("All creatures are the chosen color.", 5u8),
    ];
    for (text, expected_layer) in cases {
        let input = bp("Mirage", "Enchantment", Some("{3}{U}"), text);
        let compiled = compile_card_rules(&input).expect("compile layer");
        match &compiled.rules[0] {
            CompiledRule::StaticLayer { effect, .. } => {
                assert_eq!(effect.layer, expected_layer, "text={text}");
            }
            other => panic!("expected StaticLayer for `{text}`, got {other:?}"),
        }
    }
}

#[test]
fn compiles_replacement_and_prevention_templates() {
    let input = bp(
        "Sanctum Gate",
        "Enchantment",
        Some("{2}{W}"),
        "Sanctum Gate enters tapped.\nIf damage would be dealt to enchanted creature, prevent that damage instead.\nIf a creature would be put into a graveyard from the battlefield, exile it instead.",
    );
    let compiled = compile_card_rules(&input).expect("compile replacements");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert_eq!(compiled.rules.len(), 3);

    match &compiled.rules[0] {
        CompiledRule::Replacement { template, .. } => {
            assert_eq!(template.kind, ReplacementKind::EntersTapped);
            assert!(!template.is_prevention);
        }
        other => panic!("expected EntersTapped replacement, got {other:?}"),
    }
    match &compiled.rules[1] {
        CompiledRule::Replacement {
            template,
            citations,
            ..
        } => {
            assert_eq!(template.kind, ReplacementKind::PreventDamage);
            assert!(template.is_prevention);
            assert!(citations.iter().any(|c| c.label == "CR 615.1"));
        }
        other => panic!("expected PreventDamage replacement, got {other:?}"),
    }
    match &compiled.rules[2] {
        CompiledRule::Replacement {
            template,
            citations,
            ..
        } => {
            assert_eq!(template.kind, ReplacementKind::ZoneChangeRedirect);
            assert!(citations.iter().any(|c| c.label == "CR 614.1"));
            assert!(citations.iter().any(|c| c.label == "CR 616.1"));
        }
        other => panic!("expected ZoneChangeRedirect replacement, got {other:?}"),
    }
}

#[test]
fn compiles_multiline_and_single_line_modal_spells() {
    let multi = bp(
        "Astral Command",
        "Instant",
        Some("{1}{U}{R}"),
        "Choose one or both —\n• Draw two cards.\n• Astral Command deals 3 damage to any target.",
    );
    let compiled_multi = compile_card_rules(&multi).expect("compile multiline modal");
    assert_eq!(compiled_multi.status, CompilationStatus::Compiled);
    match &compiled_multi.rules[0] {
        CompiledRule::Modal {
            modal, citations, ..
        } => {
            assert_eq!(modal.min_picks, 1);
            assert_eq!(modal.max_picks, 2);
            assert_eq!(modal.modes.len(), 2);
            assert!(modal.modes[0].compiled_effect.draw_cards.is_some());
            assert!(modal.modes[1].compiled_effect.deal_damage.is_some());
            assert!(citations.iter().any(|c| c.label == "CR 700.2"));
        }
        other => panic!("expected Modal rule, got {other:?}"),
    }

    let single = bp(
        "Twin Charm",
        "Instant",
        Some("{W}{U}"),
        "Choose one — Draw a card; Destroy target enchantment",
    );
    let compiled_single = compile_card_rules(&single).expect("compile single modal");
    match &compiled_single.rules[0] {
        CompiledRule::Modal { modal, .. } => {
            assert_eq!(modal.min_picks, 1);
            assert_eq!(modal.max_picks, 1);
            assert_eq!(modal.modes.len(), 2);
        }
        other => panic!("expected single-line Modal rule, got {other:?}"),
    }
}

#[test]
fn compiles_x_costs_across_mana_activated_and_effect() {
    let input = bp(
        "Supernova Beam",
        "Sorcery",
        Some("{X}{R}{R}"),
        "Supernova Beam deals X damage to each player. X can't be 0.\n{X}{T}: Draw X cards.",
    );
    let compiled = compile_card_rules(&input).expect("compile X cost");
    let x_spec = compiled.x_cost.expect("expected XCostSpec");
    assert!(x_spec.in_mana_cost);
    assert!(x_spec.in_activated_cost);
    assert_eq!(x_spec.effect_x_references, 2);
    assert_eq!(x_spec.constraint.as_deref(), Some("X can't be 0"));
}

#[test]
fn normalizes_self_names_with_word_boundaries_and_split_faces() {
    let normalized = normalize_self_name(
        "Jace, the Mind Sculptor",
        "When Jace, the Mind Sculptor enters, Jace draws a card. Adjacent Jaceful stays intact.",
    );
    assert!(normalized.contains("When CARDNAME enters, CARDNAME draws a card."));
    assert!(normalized.contains("Jaceful"));

    let split_norm = normalize_self_name(
        "Cinderframe Pilot // Complete Ignition",
        "When Cinderframe Pilot attacks, transform Complete Ignition or ~.",
    );
    assert_eq!(
        split_norm,
        "When CARDNAME attacks, transform CARDNAME or CARDNAME."
    );
}

#[test]
fn strict_tokenizer_errors_on_malformed_braces() {
    let tokens = tokenize_oracle_line("{T}: Creatures get +2/+1.");
    assert!(tokens.contains(&OracleToken::Symbol("T".to_owned())));
    assert!(tokens.contains(&OracleToken::PtModifier {
        power: "+2".to_owned(),
        toughness: "+1".to_owned(),
    }));

    assert!(matches!(
        tokenize_oracle_line_strict("{T: Add {R}"),
        Err(OracleCompilerError::MalformedSymbolBrace { .. })
    ));
    assert!(matches!(
        tokenize_oracle_line_strict("Pay {2}} : Draw a card."),
        Err(OracleCompilerError::UnexpectedClosingBrace { .. })
    ));
}

#[test]
fn malformed_and_unrecognized_clauses_emit_structured_diagnostics() {
    let input = bp(
        "Glitch Relic",
        "Artifact",
        Some("{1}"),
        "{T: Add {C}\n(Reminder text only.)\nZorblax the hypergraph sideways.",
    );
    let compiled = compile_card_rules(&input).expect("tolerant compile");
    assert_eq!(compiled.status, CompilationStatus::Fallback);
    assert_eq!(compiled.unsupported_clauses.len(), 3);
    assert_eq!(
        compiled.unsupported_clauses[0].reason,
        UnsupportedReason::MalformedSymbolBrace
    );
    assert_eq!(
        compiled.unsupported_clauses[1].reason,
        UnsupportedReason::EmptyAfterNormalization
    );
    assert_eq!(
        compiled.unsupported_clauses[2].reason,
        UnsupportedReason::UnrecognizedClause
    );
    assert!(compiled.confidence_bps < 5_000);
}

#[test]
fn empty_card_name_returns_typed_error() {
    let input = bp("   ", "Instant", Some("{R}"), "Draw a card.");
    assert!(matches!(
        compile_card_rules(&input),
        Err(OracleCompilerError::EmptyCardName)
    ));
}

#[test]
fn compiles_alternative_costs_with_mechanics_citations() {
    let input = bp(
        "Echoing Blaze",
        "Instant",
        Some("{1}{R}"),
        "Echoing Blaze deals 2 damage to any target.\nFlashback {3}{R}\nKicker {1}{R}",
    );
    let compiled = compile_card_rules(&input).expect("compile alt costs");
    assert_eq!(compiled.status, CompilationStatus::Compiled);
    assert!(compiled.citations.iter().any(|c| c.label == "CR 702.34"));
    assert!(compiled.citations.iter().any(|c| c.label == "CR 702.33"));
    assert!(
        compiled
            .card_factory_bindings
            .contains(&MechanicBindingKind::AltCost)
    );
}

#[test]
fn parses_and_validates_cr_citations_against_parsed_rules() {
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
    let parsed = ComprehensiveRules::parse(sample_cr).expect("parse sample CR");
    let valid = CrCitation::parse("CR 603.2").expect("parse CR 603.2");
    let missing = CrCitation::from_rule(RuleNumber::sub(999, 9));
    assert_eq!(valid.section, RuleSection::SpellsAbilitiesAndEffects);
    let unfound = find_missing_cr_citations(&[valid, missing], &parsed);
    assert_eq!(unfound, vec!["CR 999.9".to_owned()]);
}

#[test]
fn target_selector_captures_up_to_and_qualifiers() {
    let input = bp(
        "Tempest Pulse",
        "Instant",
        Some("{1}{U}"),
        "Return up to one target creature you control that is tapped to its owner's hand.",
    );
    let compiled = compile_card_rules(&input).expect("compile target");
    match &compiled.rules[0] {
        CompiledRule::SpellEffect { effect, .. } => {
            let sel = effect
                .targets
                .iter()
                .find(|t| {
                    t.kind == TargetKind::Creature && t.controller_scope == ControllerScope::You
                })
                .expect("expected creature you control target");
            assert_eq!(sel.count, TargetCount::UpTo(1));
            assert!(sel.qualifiers.iter().any(|q| q == "tapped"));
        }
        other => panic!("expected SpellEffect, got {other:?}"),
    }
}

#[test]
fn batch_reference_corpus_audit_covers_all_layouts_and_families() {
    let audit = audit_catalog_scale_corpus().expect("corpus audit");
    assert_eq!(audit.layouts_covered, 23);
    assert_eq!(audit.factory_families_covered, 12);
    assert_eq!(
        audit.compiled_cards + audit.partial_cards + audit.fallback_cards,
        audit.total_cards
    );
    assert_eq!(
        audit.compiled_clauses + audit.unsupported_clauses,
        audit.total_clauses
    );
    assert!(audit.clause_compiled_bps > 0);
    assert_eq!(audit.digest_hex.len(), 16);
}

#[test]
fn batch_chunk_audit_is_deterministic() {
    let a = audit_catalog_chunks(2, 64).expect("chunk audit a");
    let b = audit_catalog_chunks(2, 64).expect("chunk audit b");
    assert_eq!(a, b);
    assert_eq!(a.digest_hex, b.digest_hex);
    assert_eq!(a.total_cards, 128);

    let empty = audit_blueprints("empty", &[]).expect("empty audit");
    assert_eq!(empty.total_cards, 0);
    assert_eq!(empty.compiled_bps, 0);
}

#[test]
fn bridges_all_26_oracle_wild_showcase_cards() {
    let catalog = wild_showcase_catalog();
    assert_eq!(catalog.len(), 26);
    for card in &catalog {
        let compiled = compile_oracle_card(card, "ORC").expect("compile wild card");
        assert!(!compiled.card_name.is_empty());
        assert_eq!(compiled.oracle_ir_clause_count, card.ir.len());
    }
}

#[test]
fn showcase_report_and_json_round_trip_deterministically() {
    let a = run_oracle_rule_compiler_showcase();
    let b = run_oracle_rule_compiler_showcase();
    assert_eq!(a, b);
    assert_eq!(a.digest_hex, a.corpus_audit.digest_hex);
    assert_eq!(a.corpus_audit.layouts_covered, 23);
    assert_eq!(a.corpus_audit.factory_families_covered, 12);
    assert!(a.showcase_clean_count >= 6);

    let json = run_oracle_rule_compiler_showcase_json().expect("showcase json");
    let decoded: OracleRuleCompilerReport = serde_json::from_str(&json).expect("decode json");
    assert_eq!(a, decoded);
    println!(
        "showcase_metrics total_cards={} total_clauses={} compiled_cards={} partial_cards={} fallback_cards={} compiled_bps={} partial_bps={} fallback_bps={} clause_compiled_bps={} clause_fallback_bps={} layouts={} families={} showcase_clean={}/{} digest={}",
        a.corpus_audit.total_cards,
        a.corpus_audit.total_clauses,
        a.corpus_audit.compiled_cards,
        a.corpus_audit.partial_cards,
        a.corpus_audit.fallback_cards,
        a.corpus_audit.compiled_bps,
        a.corpus_audit.partial_bps,
        a.corpus_audit.fallback_bps,
        a.corpus_audit.clause_compiled_bps,
        a.corpus_audit.clause_fallback_bps,
        a.corpus_audit.layouts_covered,
        a.corpus_audit.factory_families_covered,
        a.showcase_clean_count,
        a.showcase_cards.len(),
        a.digest_hex
    );
}
