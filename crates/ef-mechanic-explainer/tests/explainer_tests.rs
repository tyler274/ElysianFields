//! Comprehensive unit and integration tests for `ef-mechanic-explainer`.

use std::collections::BTreeSet;

use ef_mechanic_explainer::{
    CardExplainRequest, CardTooltipStack, DEFAULT_MAX_TOOLTIPS, ExplainDepth, MechanicCategory,
    MechanicEntry, MechanicExplainer, RejectionCode, RejectionExplanation, all_interaction_tips,
    all_rejection_codes, mechanic_count, showcase_mechanic_explainer,
    showcase_mechanic_explainer_json,
};

#[test]
fn catalog_has_at_least_80_distinct_mechanics() {
    let explainer = MechanicExplainer::new();
    let entries = explainer.entries();
    assert!(
        entries.len() >= 80,
        "expected >= 80 mechanics, got {}",
        entries.len()
    );
    assert_eq!(entries.len(), mechanic_count());

    let unique_ids: BTreeSet<&str> = entries.iter().map(|e| e.id.as_str()).collect();
    assert_eq!(
        unique_ids.len(),
        entries.len(),
        "duplicate mechanic IDs found"
    );
}

#[test]
fn all_entries_have_non_empty_fields_and_three_distinct_depths() {
    let explainer = MechanicExplainer::new();
    for entry in explainer.entries() {
        assert!(!entry.id.trim().is_empty());
        assert!(!entry.name.trim().is_empty());
        assert!(!entry.cr_citation.trim().is_empty());
        assert!(
            !entry.beginner.trim().is_empty(),
            "empty beginner for {}",
            entry.id
        );
        assert!(
            !entry.standard.trim().is_empty(),
            "empty standard for {}",
            entry.id
        );
        assert!(
            !entry.comprehensive_rules.trim().is_empty(),
            "empty CR for {}",
            entry.id
        );
        assert_ne!(
            entry.beginner, entry.standard,
            "same beginner/standard for {}",
            entry.id
        );
        assert_ne!(
            entry.standard, entry.comprehensive_rules,
            "same standard/CR for {}",
            entry.id
        );
        for rel in &entry.related_ids {
            assert!(
                explainer.get(rel).is_some(),
                "mechanic {} references unknown related_id {}",
                entry.id,
                rel
            );
        }
    }
}

#[test]
fn all_four_categories_are_populated() {
    let explainer = MechanicExplainer::new();
    assert_eq!(
        explainer
            .by_category(MechanicCategory::EvergreenCombat)
            .len(),
        25
    );
    assert!(
        explainer
            .by_category(MechanicCategory::CommanderCoreRules)
            .len()
            >= 35
    );
    assert!(
        explainer
            .by_category(MechanicCategory::NonEvergreenCommander)
            .len()
            >= 25
    );
    assert_eq!(explainer.by_category(MechanicCategory::ElysianHsr).len(), 9);
}

#[test]
fn evergreen_keywords_present() {
    let explainer = MechanicExplainer::new();
    for id in [
        "flying",
        "reach",
        "first_strike",
        "double_strike",
        "deathtouch",
        "trample",
        "lifelink",
        "vigilance",
        "menace",
        "haste",
        "defender",
        "flash",
        "hexproof",
        "shroud",
        "ward",
        "indestructible",
        "protection",
        "intimidate",
        "fear",
        "skulk",
        "prowess",
        "equip",
        "crew",
        "vehicle",
        "enchant_aura",
    ] {
        assert!(
            explainer.get(id).is_some(),
            "missing evergreen keyword {id}"
        );
    }
}

#[test]
fn commander_and_core_rules_present() {
    let explainer = MechanicExplainer::new();
    for id in [
        "commander",
        "command_zone",
        "commander_tax",
        "commander_damage",
        "color_identity",
        "singleton",
        "partner",
        "partner_with",
        "choose_a_background",
        "companion",
        "command_zone_replacement",
        "the_stack",
        "priority",
        "apnap_ordering",
        "state_based_actions",
        "fizzle",
        "summoning_sickness",
        "mulligan",
        "replacement_effect",
        "triggered_ability",
        "activated_ability",
        "mana_ability",
        "split_second",
        "layers",
        "subgame",
        "monarch",
        "initiative",
        "poison_toxic",
        "goad",
        "phasing",
        "blink_flicker",
        "mill",
        "scry",
        "surveil",
        "exile",
        "token",
        "sacrifice",
        "counterspell",
        "board_wipe",
    ] {
        assert!(explainer.get(id).is_some(), "missing core mechanic {id}");
    }
}

#[test]
fn non_evergreen_commander_mechanics_present() {
    let explainer = MechanicExplainer::new();
    for id in [
        "kicker",
        "multikicker",
        "flashback",
        "overload",
        "madness",
        "cascade",
        "storm",
        "dredge",
        "affinity",
        "convoke",
        "delve",
        "cycling",
        "unearth",
        "landfall",
        "constellation",
        "annihilator",
        "infect",
        "saga",
        "planeswalker_loyalty",
        "double_faced_card",
        "adventure",
        "morph_disguise",
        "ninjutsu",
        "treasure",
        "clue",
        "food",
    ] {
        assert!(
            explainer.get(id).is_some(),
            "missing non-evergreen mechanic {id}"
        );
    }
}

#[test]
fn hsr_mechanics_present() {
    let explainer = MechanicExplainer::new();
    for id in [
        "path_resonance",
        "divergent_equation",
        "weighted_curio",
        "cosmic_fragments",
        "trash_panda_betrayal",
        "bounty_pool",
        "loyalist_rally",
        "boss_phase_transition",
        "rule0_override",
    ] {
        assert!(explainer.get(id).is_some(), "missing HSR mechanic {id}");
    }
}

#[test]
fn alias_and_parameterized_keyword_lookup() {
    let explainer = MechanicExplainer::new();
    assert_eq!(explainer.get("Ward {2}").unwrap().id, "ward");
    assert_eq!(explainer.get("Crew 3").unwrap().id, "crew");
    assert_eq!(explainer.get("Annihilator 4").unwrap().id, "annihilator");
    assert_eq!(explainer.get("DFC").unwrap().id, "double_faced_card");
    assert_eq!(explainer.get("CR 903.9a").map(|e| e.id.as_str()), None);
    assert_eq!(
        explainer.get("903.9a").unwrap().id,
        "command_zone_replacement"
    );
    assert_eq!(explainer.get("Wrath").unwrap().id, "board_wipe");
    assert_eq!(explainer.get("flicker").unwrap().id, "blink_flicker");
}

#[test]
fn explain_returns_correct_depth_text() {
    let explainer = MechanicExplainer::new();
    let entry = explainer.get("deathtouch").unwrap();
    for depth in ExplainDepth::ALL {
        let card = explainer.explain("Deathtouch", depth).unwrap();
        assert_eq!(card.depth, depth);
        assert_eq!(card.body, entry.text_for(depth));
        assert_eq!(card.cr_citation, "CR 702.2");
    }
}

#[test]
fn card_tooltip_stack_deduplicates_and_orders_explicit_first() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Apex Scout",
        &["Flying", "flying", "Deathtouch"],
        "Flying, Deathtouch. When Apex Scout enters, Scry 2, then Surveil 1.",
        ExplainDepth::Standard,
    );
    let ids: Vec<&str> = stack
        .tooltips
        .iter()
        .map(|t| t.mechanic_id.as_str())
        .collect();
    assert_eq!(ids, vec!["flying", "deathtouch", "scry", "surveil"]);
    assert_eq!(stack.omitted_count, 0);
}

#[test]
fn card_tooltip_stack_caps_at_max_tooltips() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card(&CardExplainRequest {
        card_name: "Keyword Soup".to_owned(),
        keywords: vec![
            "Flying".to_owned(),
            "First Strike".to_owned(),
            "Deathtouch".to_owned(),
            "Trample".to_owned(),
            "Lifelink".to_owned(),
            "Vigilance".to_owned(),
            "Menace".to_owned(),
            "Haste".to_owned(),
            "Hexproof".to_owned(),
            "Indestructible".to_owned(),
        ],
        oracle_text: String::new(),
        depth: ExplainDepth::Standard,
        max_tooltips: None,
    });
    assert_eq!(stack.tooltips.len(), DEFAULT_MAX_TOOLTIPS);
    assert_eq!(stack.omitted_count, 2);
}

#[test]
fn custom_tooltip_cap_still_detects_interaction_tips_from_full_set() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card(&CardExplainRequest {
        card_name: "Compact Tooltip".to_owned(),
        keywords: vec!["Deathtouch".to_owned(), "Trample".to_owned()],
        oracle_text: String::new(),
        depth: ExplainDepth::Beginner,
        max_tooltips: Some(1),
    });
    assert_eq!(stack.tooltips.len(), 1);
    assert_eq!(stack.omitted_count, 1);
    assert!(
        stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "deathtouch_trample")
    );
}

#[test]
fn oracle_scanner_respects_word_boundaries() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Plain Soldier",
        &[],
        "Looking backward across a million scared villagers with careful planning.",
        ExplainDepth::Standard,
    );
    assert!(
        stack.tooltips.is_empty(),
        "unexpected false positive matches: {:?}",
        stack
            .tooltips
            .iter()
            .map(|t| &t.mechanic_id)
            .collect::<Vec<_>>()
    );
}

#[test]
fn interaction_deathtouch_trample() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Questing Viper",
        &["Deathtouch", "Trample"],
        "",
        ExplainDepth::ComprehensiveRules,
    );
    assert!(
        stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "deathtouch_trample")
    );
}

#[test]
fn interaction_first_strike_deathtouch() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Glissa Blade",
        &["First Strike", "Deathtouch"],
        "",
        ExplainDepth::Standard,
    );
    assert!(
        stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "first_strike_deathtouch")
    );
}

#[test]
fn interaction_double_strike_lifelink_and_trample() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Solar Paladin",
        &["Double Strike", "Lifelink", "Trample"],
        "",
        ExplainDepth::Standard,
    );
    let tips: BTreeSet<&str> = stack
        .interaction_tips
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert!(tips.contains("double_strike_lifelink"));
    assert!(tips.contains("double_strike_trample"));
}

#[test]
fn interaction_indestructible_vs_minus_x_sacrifice_exile() {
    let explainer = MechanicExplainer::new();
    let by_oracle = explainer.explain_card_keywords(
        "God of Iron",
        &["Indestructible"],
        "Even when all creatures get -5/-5, this permanent stays relevant.",
        ExplainDepth::Standard,
    );
    assert!(
        by_oracle
            .interaction_tips
            .iter()
            .any(|t| t.id == "indestructible_vs_minus_x_sacrifice_exile")
    );

    let by_keyword = explainer.explain_card_keywords(
        "Banishing Relic",
        &["Indestructible"],
        "Sacrifice a creature or exile target permanent.",
        ExplainDepth::Standard,
    );
    assert!(
        by_keyword
            .interaction_tips
            .iter()
            .any(|t| t.id == "indestructible_vs_minus_x_sacrifice_exile")
    );
}

#[test]
fn interaction_hexproof_vs_shroud() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Veiled Lesson",
        &["Hexproof", "Shroud"],
        "",
        ExplainDepth::Standard,
    );
    assert!(
        stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "hexproof_vs_shroud")
    );
}

#[test]
fn interaction_menace_flying() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Dreadwing",
        &["Menace", "Flying"],
        "",
        ExplainDepth::Standard,
    );
    assert!(
        stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "menace_flying")
    );
}

#[test]
fn interaction_commander_tax_replacement() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Commander Rulebook",
        &["Commander Tax", "Command Zone Replacement"],
        "",
        ExplainDepth::ComprehensiveRules,
    );
    assert!(
        stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "commander_tax_replacement")
    );
}

#[test]
fn interaction_cascade_and_storm_vs_counterspell() {
    let explainer = MechanicExplainer::new();
    let cascade_stack = explainer.explain_card_keywords(
        "Cascading Bolt",
        &["Cascade"],
        "Counter target spell unless its controller pays {2}.",
        ExplainDepth::Standard,
    );
    assert!(
        cascade_stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "cascade_counterspell")
    );

    let storm_stack = explainer.explain_card_keywords(
        "Storm Counter",
        &["Storm", "Counterspell"],
        "",
        ExplainDepth::Standard,
    );
    assert!(
        storm_stack
            .interaction_tips
            .iter()
            .any(|t| t.id == "storm_counterspell")
    );
}

#[test]
fn interaction_tip_catalog_has_all_required_mechanics_valid() {
    let explainer = MechanicExplainer::new();
    let tips = all_interaction_tips();
    assert!(tips.len() >= 12);
    for tip in &tips {
        assert!(!tip.summary.is_empty());
        assert!(!tip.example.is_empty());
        for req in &tip.required_mechanics {
            assert!(
                explainer.get(req).is_some(),
                "interaction tip {} requires unknown mechanic {}",
                tip.id,
                req
            );
        }
    }
}

#[test]
fn all_14_rejection_codes_explain_clearly() {
    let explainer = MechanicExplainer::new();
    let codes = all_rejection_codes();
    assert_eq!(codes.len(), 14);

    for code in codes {
        let explanation = explainer.explain_rejection(code, None);
        assert_eq!(explanation.code, code);
        assert!(!explanation.title.trim().is_empty());
        assert!(!explanation.summary.trim().is_empty());
        assert!(!explanation.cr_citation.trim().is_empty());
        assert!(!explanation.actionable_next_step.trim().is_empty());
        for rel in &explanation.related_mechanic_ids {
            assert!(
                explainer.get(rel).is_some(),
                "rejection {:?} references unknown mechanic {}",
                code,
                rel
            );
        }
    }

    let with_ctx = explainer.explain_rejection(
        RejectionCode::InsufficientMana,
        Some("need {2}{U}{U}, have {1}{U}"),
    );
    assert!(with_ctx.summary.contains("need {2}{U}{U}, have {1}{U}"));
}

#[test]
fn search_mechanics_ranks_exact_and_filters_cr_and_hsr() {
    let explainer = MechanicExplainer::new();

    let all = explainer.search_mechanics("");
    assert_eq!(all.len(), explainer.entries().len());

    let exact = explainer.search_mechanics("trample");
    assert_eq!(exact[0].mechanic_id, "trample");

    let cr = explainer.search_mechanics("903.9a");
    assert!(
        cr.iter()
            .any(|r| r.mechanic_id == "command_zone_replacement")
    );

    let hsr = explainer.search_mechanics("trash-panda");
    assert_eq!(hsr[0].mechanic_id, "trash_panda_betrayal");

    let empty = explainer.search_mechanics("zzz_nonexistent_mechanic_zzz");
    assert!(empty.is_empty());
}

#[test]
fn deterministic_digests_match_across_instances() {
    let a = MechanicExplainer::new();
    let b = MechanicExplainer::new();
    assert_eq!(a.catalog_digest(), b.catalog_digest());

    let s1 = a.explain_card_keywords(
        "Trailblazer Vanguard",
        &["Vigilance", "Menace", "Flying"],
        "Create a Treasure token.",
        ExplainDepth::Beginner,
    );
    let s2 = b.explain_card_keywords(
        "Trailblazer Vanguard",
        &["Vigilance", "Menace", "Flying"],
        "Create a Treasure token.",
        ExplainDepth::Beginner,
    );
    assert_eq!(s1.digest, s2.digest);
    assert_ne!(s1.digest, 0);
}

#[test]
fn json_round_trip_for_entry_stack_and_rejection() {
    let explainer = MechanicExplainer::new();

    let entry = explainer.get("commander_tax").unwrap().clone();
    let entry_json = MechanicExplainer::to_json_pretty(&entry).unwrap();
    let entry_rt: MechanicEntry = MechanicExplainer::from_json(&entry_json).unwrap();
    assert_eq!(entry, entry_rt);

    let stack = explainer.explain_card_keywords(
        "Stormwing",
        &["Flying", "Deathtouch", "Trample"],
        "Whenever this attacks, create a Clue token.",
        ExplainDepth::ComprehensiveRules,
    );
    let stack_json = MechanicExplainer::to_json_pretty(&stack).unwrap();
    let stack_rt: CardTooltipStack = MechanicExplainer::from_json(&stack_json).unwrap();
    assert_eq!(stack, stack_rt);

    let rejection = explainer.explain_rejection(RejectionCode::SorcerySpeedOnly, None);
    let rej_json = MechanicExplainer::to_json_pretty(&rejection).unwrap();
    let rej_rt: RejectionExplanation = MechanicExplainer::from_json(&rej_json).unwrap();
    assert_eq!(rejection, rej_rt);
}

#[test]
fn showcase_helper_and_json_work() {
    let report = showcase_mechanic_explainer();
    assert!(report.total_mechanics >= 80);
    assert_eq!(report.rejection_code_count, 14);
    assert!(report.interaction_tip_count >= 12);
    assert_ne!(report.catalog_digest, 0);
    assert!(!report.sample_card_stack.tooltips.is_empty());
    assert!(!report.sample_card_stack.interaction_tips.is_empty());

    let json = showcase_mechanic_explainer_json().unwrap();
    assert!(json.contains("total_mechanics"));
    assert!(json.contains("Turn-1 Betrayal Blocked"));
}

#[test]
fn hsr_interactions_surface_correctly() {
    let explainer = MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Simulated Run Hub",
        &[
            "Path Resonance",
            "Divergent Equation",
            "Trash-Panda Betrayal",
            "Bounty Pool",
        ],
        "",
        ExplainDepth::Standard,
    );
    let tips: BTreeSet<&str> = stack
        .interaction_tips
        .iter()
        .map(|t| t.id.as_str())
        .collect();
    assert!(tips.contains("path_resonance_divergent_equation"));
    assert!(tips.contains("betrayal_bounty_pool"));
}
