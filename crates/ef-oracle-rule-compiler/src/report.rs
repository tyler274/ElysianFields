//! Showcase report builder and deterministic JSON emitter for `ef-oracle-rule-compiler`.

use ef_mtg_card_factory::{CardBlueprintInput, canonical_showcase_batch};
use ef_mtg_oracle::CardLayout;
use serde::{Deserialize, Serialize};

use crate::ast::CompiledCardRules;
use crate::audit::{BatchCompilationAudit, audit_catalog_scale_corpus};
use crate::compiler::compile_card_rules;
use crate::error::OracleCompilerError;

/// Top-level showcase report returned by [`run_oracle_rule_compiler_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleRuleCompilerReport {
    /// Showcase schema version.
    pub schema_version: u32,
    /// Batch coverage audit over the combined `ef-mtg-card-factory` / `ef-mtg-oracle` / `ef-mtg-catalog-scale` corpus.
    pub corpus_audit: BatchCompilationAudit,
    /// Representative compiled cards highlighting triggers, activations, layers, replacements, modals, and X-costs.
    pub showcase_cards: Vec<CompiledCardRules>,
    /// Count of showcase cards that compiled cleanly without fallback clauses.
    pub showcase_clean_count: usize,
    /// Deterministic FNV-1a digest propagated from `corpus_audit`.
    pub digest_hex: String,
}

/// Curated representative blueprints exercising every major compiler template family.
#[must_use]
pub fn template_showcase_blueprints() -> Vec<CardBlueprintInput> {
    let mut cards = vec![
        CardBlueprintInput {
            card_name: "Jace, Astral Tactician".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Legendary Planeswalker \u{2014} Jace".to_owned(),
            mana_cost: Some("{2}{U}{U}".to_owned()),
            oracle_text: "+1: Draw a card.\n-2: Return target creature to its owner's hand.".to_owned(),
            layout: CardLayout::Planeswalker,
            loyalty: Some("4".to_owned()),
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Helios Flare".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Instant".to_owned(),
            mana_cost: Some("{X}{R}".to_owned()),
            oracle_text: "Helios Flare deals X damage to any target.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Triune Command".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Sorcery".to_owned(),
            mana_cost: Some("{1}{W}{U}".to_owned()),
            oracle_text: "Choose one \u{2014}\n\u{2022} Draw two cards.\n\u{2022} Destroy target artifact.\n\u{2022} Create a 1/1 Spirit token.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
        CardBlueprintInput {
            card_name: "Vault of Silent Gears".to_owned(),
            set_code: "SHW".to_owned(),
            type_line: "Artifact".to_owned(),
            mana_cost: Some("{3}".to_owned()),
            oracle_text: "Vault of Silent Gears enters tapped.\n{T}, Sacrifice Vault of Silent Gears: Add {C}{C}.\nIf a creature would be put into a graveyard from the battlefield, exile it instead.".to_owned(),
            layout: CardLayout::Normal,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            has_back_face: false,
        },
    ];
    cards.extend(canonical_showcase_batch().into_iter().take(4));
    cards
}

/// Runs the deterministic showcase and combined reference-corpus audit.
#[must_use]
pub fn run_oracle_rule_compiler_showcase() -> OracleRuleCompilerReport {
    let corpus_audit = audit_catalog_scale_corpus().unwrap_or_else(|err| BatchCompilationAudit {
        corpus_label: format!("audit-error:{err}"),
        total_cards: 0,
        total_clauses: 0,
        compiled_cards: 0,
        partial_cards: 0,
        fallback_cards: 0,
        compiled_bps: 0,
        partial_bps: 0,
        fallback_bps: 0,
        compiled_clauses: 0,
        unsupported_clauses: 0,
        clause_compiled_bps: 0,
        clause_fallback_bps: 0,
        layouts_covered: 0,
        factory_families_covered: 0,
        rule_kind_counts: Default::default(),
        cr_section_counts: Default::default(),
        sample_unsupported: Vec::new(),
        digest_hex: "0000000000000000".to_owned(),
    });

    let showcase_cards: Vec<CompiledCardRules> = template_showcase_blueprints()
        .iter()
        .filter_map(|bp| compile_card_rules(bp).ok())
        .collect();
    let showcase_clean_count = showcase_cards
        .iter()
        .filter(|c| c.unsupported_clauses.is_empty())
        .count();
    let digest_hex = corpus_audit.digest_hex.clone();

    OracleRuleCompilerReport {
        schema_version: 1,
        corpus_audit,
        showcase_cards,
        showcase_clean_count,
        digest_hex,
    }
}

/// Serializes [`run_oracle_rule_compiler_showcase`] as deterministic pretty-printed JSON.
pub fn run_oracle_rule_compiler_showcase_json() -> Result<String, OracleCompilerError> {
    let report = run_oracle_rule_compiler_showcase();
    Ok(serde_json::to_string_pretty(&report)?)
}
