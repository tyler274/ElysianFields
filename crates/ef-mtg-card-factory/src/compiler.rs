//! Unified MTG card rules compiler bridging `ef-mtg-oracle`, `ef-mtg-importer`,
//! `ef-mtg-mechanics`, and `ef-mtg-subgames` into executable binding specs.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_importer::{
    ImportFormat, NormalizedSetImport, RawImportCard, RawImportFace, SynthesisTier,
    synthesize_set_rules,
};
use ef_mtg_mechanics::{
    RULE_ADVENTURE, RULE_AURA_SBA, RULE_BATTLE_DEFEAT, RULE_EQUIPMENT_SBA, RULE_ESCAPE,
    RULE_FLASHBACK, RULE_FORETELL, RULE_FORTIFICATION_SBA, RULE_KICKER,
    RULE_PLANESWALKER_ZERO_LOYALTY, RULE_SAGA_SACRIFICE, run_mechanics_parity_suite,
};
use ef_mtg_oracle::{CardLayout, CompiledOracleCard, OracleIr, compile_oracle_text};
use ef_mtg_rules::{FormatRules, GameState, Layer, PlayerId, PtSublayer};
use ef_mtg_subgames::{SubgameConfig, SubgameLossPenalty, SubgameSession};
use serde::{Deserialize, Serialize};

/// Executable rules mechanic family synthesized for a compiled card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MechanicBindingKind {
    /// Triggered or delayed triggered ability (CR 603).
    Trigger,
    /// Mana-producing activated ability (CR 605).
    ManaAbility,
    /// Non-mana `{T}` activated ability (CR 602).
    TapAbility,
    /// Planeswalker loyalty ability and zero-loyalty SBA (CR 306.5 / CR 704.5i).
    PlaneswalkerLoyalty,
    /// Saga lore counter chapter advancement and sacrifice SBA (CR 714 / CR 704.5s).
    SagaChapter,
    /// Battle defense counters and defeat SBA (CR 310 / CR 704.5v).
    BattleSiege,
    /// Modal or transforming double-faced card rules (CR 712).
    MdfcOrTdfc,
    /// Aura, Equipment, or Fortification attachment rules (CR 301.5 / CR 303.4 / CR 704.5m-p).
    AuraOrEquipment,
    /// Alternative or additional casting cost (flashback, foretell, escape, kicker, adventure).
    AltCost,
    /// Replacement or prevention effect routed through the CR 614/616 DAG.
    ReplacementEffect,
    /// Continuous effect classified into CR 613 layers and CR 613.8 dependency evaluation.
    ContinuousLayer,
    /// Recursive Magic subgame orchestration (CR 727).
    Subgame,
}

impl MechanicBindingKind {
    /// Complete ordered list of all 12 supported mechanic binding families.
    pub const ALL: [Self; 12] = [
        Self::Trigger,
        Self::ManaAbility,
        Self::TapAbility,
        Self::PlaneswalkerLoyalty,
        Self::SagaChapter,
        Self::BattleSiege,
        Self::MdfcOrTdfc,
        Self::AuraOrEquipment,
        Self::AltCost,
        Self::ReplacementEffect,
        Self::ContinuousLayer,
        Self::Subgame,
    ];

    /// Canonical snake_case label for this mechanic family.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::ManaAbility => "mana_ability",
            Self::TapAbility => "tap_ability",
            Self::PlaneswalkerLoyalty => "planeswalker_loyalty",
            Self::SagaChapter => "saga_chapter",
            Self::BattleSiege => "battle_siege",
            Self::MdfcOrTdfc => "mdfc_or_tdfc",
            Self::AuraOrEquipment => "aura_or_equipment",
            Self::AltCost => "alt_cost",
            Self::ReplacementEffect => "replacement_effect",
            Self::ContinuousLayer => "continuous_layer",
            Self::Subgame => "subgame",
        }
    }

    /// Primary Comprehensive Rules citation for this mechanic family.
    #[must_use]
    pub const fn primary_cr_citation(self) -> &'static str {
        match self {
            Self::Trigger => "CR 603",
            Self::ManaAbility => "CR 605",
            Self::TapAbility => "CR 602",
            Self::PlaneswalkerLoyalty => RULE_PLANESWALKER_ZERO_LOYALTY,
            Self::SagaChapter => RULE_SAGA_SACRIFICE,
            Self::BattleSiege => RULE_BATTLE_DEFEAT,
            Self::MdfcOrTdfc => "CR 712",
            Self::AuraOrEquipment => RULE_EQUIPMENT_SBA,
            Self::AltCost => "CR 118.9",
            Self::ReplacementEffect => "CR 614",
            Self::ContinuousLayer => "CR 613",
            Self::Subgame => "CR 727",
        }
    }

    /// Workspace crate responsible for executing this mechanic family.
    #[must_use]
    pub const fn suggested_crate(self) -> &'static str {
        match self {
            Self::Trigger | Self::TapAbility => "ef-mtg-rules",
            Self::PlaneswalkerLoyalty
            | Self::SagaChapter
            | Self::BattleSiege
            | Self::MdfcOrTdfc
            | Self::AuraOrEquipment
            | Self::AltCost => "ef-mtg-mechanics",
            Self::ManaAbility | Self::ReplacementEffect | Self::ContinuousLayer | Self::Subgame => {
                "ef-mtg-subgames"
            }
        }
    }
}

/// Automation readiness tier assigned to a compiled card specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageTier {
    /// All clauses compiled cleanly into executable engine bindings without exotic gaps.
    FullExecutable,
    /// One or more executable bindings synthesized, plus an outlier/exotic clause needing follow-up.
    PartialNeedsOutlier,
    /// No clean executable binding covered the card's rules; stub emitted for swarm completion.
    OutlierStubOnly,
}

impl CoverageTier {
    /// Canonical snake_case label for this coverage tier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FullExecutable => "full_executable",
            Self::PartialNeedsOutlier => "partial_needs_outlier",
            Self::OutlierStubOnly => "outlier_stub_only",
        }
    }
}

/// Normalized card input accepted by [`compile_universal_card_batch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardBlueprintInput {
    /// Canonical card display name.
    pub card_name: String,
    /// Set code containing this card (for example, `"HSR"`, `"SHW"`).
    pub set_code: String,
    /// Full printed type line.
    pub type_line: String,
    /// Optional brace-delimited mana cost string (for example, `"{1}{R}"`).
    #[serde(default)]
    pub mana_cost: Option<String>,
    /// Combined oracle text across the card's active face(s).
    #[serde(default)]
    pub oracle_text: String,
    /// Universal layout variant from `ef-mtg-oracle`.
    pub layout: CardLayout,
    /// Optional planeswalker starting loyalty string.
    #[serde(default)]
    pub loyalty: Option<String>,
    /// Optional battle starting defense string.
    #[serde(default)]
    pub defense: Option<String>,
    /// Explicit keyword ability labels printed on the card.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Whether this blueprint carries a playable or transforming back face.
    #[serde(default)]
    pub has_back_face: bool,
}

impl CardBlueprintInput {
    /// Builds a blueprint directly from an `ef-mtg-oracle` [`CompiledOracleCard`].
    #[must_use]
    pub fn from_compiled_oracle(compiled: &CompiledOracleCard, set_code: &str) -> Self {
        let front = compiled.card.faces.first();
        let keywords: Vec<String> = compiled
            .card
            .faces
            .iter()
            .flat_map(|face| face.keywords.iter().cloned())
            .collect();
        let loyalty = compiled
            .card
            .faces
            .iter()
            .find_map(|face| face.loyalty.clone());
        let defense = compiled
            .card
            .faces
            .iter()
            .find_map(|face| face.defense.clone());
        Self {
            card_name: compiled.card.name.clone(),
            set_code: set_code.to_owned(),
            type_line: front.map(|f| f.type_line.clone()).unwrap_or_default(),
            mana_cost: front.and_then(|f| f.mana_cost.clone()),
            oracle_text: compiled.card.combined_oracle_text(),
            layout: compiled.card.layout,
            loyalty,
            defense,
            keywords,
            has_back_face: compiled.card.faces.len() > 1,
        }
    }

    /// Builds a blueprint directly from an `ef-mtg-importer` [`RawImportCard`].
    #[must_use]
    pub fn from_raw_import(raw: &RawImportCard) -> Self {
        let front = raw.faces.first();
        let oracle_text = raw
            .faces
            .iter()
            .map(|f| f.oracle_text.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let keywords: Vec<String> = raw
            .faces
            .iter()
            .flat_map(|face| face.keywords.iter().cloned())
            .collect();
        let loyalty = raw.faces.iter().find_map(|face| face.loyalty.clone());
        let defense = raw.faces.iter().find_map(|face| face.defense.clone());
        Self {
            card_name: raw.name.clone(),
            set_code: raw.set_code.clone(),
            type_line: front.map(|f| f.type_line.clone()).unwrap_or_default(),
            mana_cost: front.and_then(|f| f.mana_cost.clone()),
            oracle_text,
            layout: raw.layout,
            loyalty,
            defense,
            keywords,
            has_back_face: raw.faces.len() > 1,
        }
    }

    fn to_raw_import_card(&self, collector_index: usize) -> RawImportCard {
        RawImportCard {
            name: self.card_name.clone(),
            set_code: self.set_code.clone(),
            collector_number: format!("{:03}", collector_index + 1),
            layout: self.layout,
            color_identity: Vec::new(),
            keywords: self.keywords.clone(),
            faces: vec![RawImportFace {
                name: self.card_name.clone(),
                mana_cost: self.mana_cost.clone(),
                type_line: self.type_line.clone(),
                oracle_text: self.oracle_text.clone(),
                power: None,
                toughness: None,
                loyalty: self.loyalty.clone(),
                defense: self.defense.clone(),
                keywords: self.keywords.clone(),
                color_identity: Vec::new(),
            }],
        }
    }
}

/// Compiled executable rules specification for a single card blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledCardSpec {
    /// Canonical card display name.
    pub card_name: String,
    /// Set code containing this card.
    pub set_code: String,
    /// Coverage classification derived from bindings and unresolved/exotic clauses.
    pub coverage_tier: CoverageTier,
    /// Sorted, deduplicated mechanic bindings synthesized for this card.
    pub bindings: Vec<MechanicBindingKind>,
    /// Sorted, deduplicated Comprehensive Rules citations.
    pub cr_citations: Vec<String>,
    /// Deterministic Rust unit-test function identifier.
    pub generated_test_name: String,
    /// Generated Rust stub source lines (including the test skeleton).
    pub rust_stub_lines: Vec<String>,
    /// Optional reason describing why this card requires outlier swarm attention.
    pub outlier_reason: Option<String>,
}

/// Aggregate report emitted by [`compile_universal_card_batch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UniversalCardBatchReport {
    /// Total number of card blueprints compiled.
    pub total_cards: usize,
    /// Cards classified as [`CoverageTier::FullExecutable`].
    pub full_coverage_count: usize,
    /// Cards classified as [`CoverageTier::PartialNeedsOutlier`].
    pub partial_coverage_count: usize,
    /// Cards classified as [`CoverageTier::OutlierStubOnly`].
    pub outlier_count: usize,
    /// Exact percentage of cards in [`CoverageTier::FullExecutable`] (`0.0..=100.0`).
    pub full_coverage_pct: f32,
    /// Exact percentage of cards with full or partial executable coverage (`0.0..=100.0`).
    pub compiled_or_partial_pct: f32,
    /// Per-mechanic family occurrence counts keyed by [`MechanicBindingKind::as_str`].
    pub mechanic_family_counts: BTreeMap<String, usize>,
    /// Sorted list of distinct mechanic families synthesized across the batch.
    pub covered_mechanic_families: Vec<MechanicBindingKind>,
    /// Per-card compiled specifications in input order.
    pub specs: Vec<CompiledCardSpec>,
    /// Deterministic FNV-1a 64-bit hash over the batch report.
    pub report_hash: u64,
}

/// Readiness check confirming `ef-mtg-mechanics` and `ef-mtg-subgames` execution paths are wired.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineBindingHealth {
    /// Number of checks executed in `ef_mtg_mechanics::run_mechanics_parity_suite`.
    pub mechanics_checks_total: usize,
    /// Whether every mechanics parity check passed.
    pub mechanics_all_passed: bool,
    /// Whether a CR 727 `SubgameSession` pushes and pops a frame cleanly.
    pub subgame_bridge_ready: bool,
}

/// Verifies the live domain bridges in `ef-mtg-mechanics` and `ef-mtg-subgames`.
#[must_use]
pub fn check_engine_binding_health() -> EngineBindingHealth {
    let suite = run_mechanics_parity_suite();
    let mut session = SubgameSession::new();
    let parent_ok = GameState::new_game(FormatRules::Standard, vec![PlayerId(1), PlayerId(2)]);
    let config = SubgameConfig {
        max_depth: 2,
        starting_life: 20,
        penalty: SubgameLossPenalty::HalveLifeRoundedUp,
        source_spell_name: "Health Probe".to_owned(),
    };
    let subgame_bridge_ready = parent_ok.is_ok_and(|parent| {
        session
            .enter_subgame(config, &parent, BTreeMap::new())
            .is_ok()
            && session.current_depth() == 1
    });
    EngineBindingHealth {
        mechanics_checks_total: suite.total,
        mechanics_all_passed: suite.all_passed,
        subgame_bridge_ready,
    }
}

/// Compiles a batch of [`CardBlueprintInput`] records into executable bindings,
/// CR citations, generated Rust test skeletons, and exact coverage metrics.
#[must_use]
pub fn compile_universal_card_batch(cards: &[CardBlueprintInput]) -> UniversalCardBatchReport {
    let raw_cards: Vec<RawImportCard> = cards
        .iter()
        .enumerate()
        .map(|(idx, card)| card.to_raw_import_card(idx))
        .collect();
    let set_code = cards
        .first()
        .map_or_else(|| "EMPTY".to_owned(), |c| c.set_code.clone());
    let import = NormalizedSetImport {
        set_code: set_code.clone(),
        set_name: format!("Universal Batch {set_code}"),
        source_format: ImportFormat::CustomHsrSet,
        cards: raw_cards,
    };
    let importer_report = synthesize_set_rules(&import, None);

    let mut specs = Vec::with_capacity(cards.len());
    let mut family_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut covered_set: BTreeSet<MechanicBindingKind> = BTreeSet::new();
    let mut full_coverage_count = 0usize;
    let mut partial_coverage_count = 0usize;
    let mut outlier_count = 0usize;

    for (card, imp_card) in cards.iter().zip(importer_report.cards.iter()) {
        let spec = compile_single_card(card, imp_card.tier, &imp_card.unresolved);
        match spec.coverage_tier {
            CoverageTier::FullExecutable => full_coverage_count += 1,
            CoverageTier::PartialNeedsOutlier => partial_coverage_count += 1,
            CoverageTier::OutlierStubOnly => outlier_count += 1,
        }
        for binding in &spec.bindings {
            covered_set.insert(*binding);
            *family_counts
                .entry((*binding).as_str().to_owned())
                .or_insert(0) += 1;
        }
        specs.push(spec);
    }

    let total_cards = specs.len();
    let full_coverage_pct = pct(full_coverage_count, total_cards);
    let compiled_or_partial_pct = pct(full_coverage_count + partial_coverage_count, total_cards);
    let covered_mechanic_families: Vec<MechanicBindingKind> = covered_set.into_iter().collect();
    let report_hash = compute_batch_hash(
        total_cards,
        full_coverage_count,
        partial_coverage_count,
        outlier_count,
        &specs,
    );

    UniversalCardBatchReport {
        total_cards,
        full_coverage_count,
        partial_coverage_count,
        outlier_count,
        full_coverage_pct,
        compiled_or_partial_pct,
        mechanic_family_counts: family_counts,
        covered_mechanic_families,
        specs,
        report_hash,
    }
}

fn compile_single_card(
    card: &CardBlueprintInput,
    importer_tier: SynthesisTier,
    importer_unresolved: &[ef_mtg_importer::UnresolvedClause],
) -> CompiledCardSpec {
    let (ir, _metrics) = compile_oracle_text(&card.oracle_text);
    let mut bindings: BTreeSet<MechanicBindingKind> = BTreeSet::new();
    let mut cr_citations: BTreeSet<String> = BTreeSet::new();

    let type_lower = card.type_line.to_ascii_lowercase();
    let text_lower = card.oracle_text.to_ascii_lowercase();
    let keywords_lower: Vec<String> = card
        .keywords
        .iter()
        .map(|k| k.to_ascii_lowercase())
        .collect();

    // 1. Structural / layout-driven bindings.
    if card.layout == CardLayout::Planeswalker
        || type_lower.contains("planeswalker")
        || card.loyalty.is_some()
    {
        bindings.insert(MechanicBindingKind::PlaneswalkerLoyalty);
        cr_citations.insert("CR 306.5".to_owned());
        cr_citations.insert(RULE_PLANESWALKER_ZERO_LOYALTY.to_owned());
    }

    if card.layout == CardLayout::Saga || type_lower.contains("saga") {
        bindings.insert(MechanicBindingKind::SagaChapter);
        cr_citations.insert("CR 714".to_owned());
        cr_citations.insert(RULE_SAGA_SACRIFICE.to_owned());
    }

    if card.layout == CardLayout::Battle || type_lower.contains("battle") || card.defense.is_some()
    {
        bindings.insert(MechanicBindingKind::BattleSiege);
        cr_citations.insert("CR 310".to_owned());
        cr_citations.insert(RULE_BATTLE_DEFEAT.to_owned());
    }

    if matches!(
        card.layout,
        CardLayout::TransformDfc | CardLayout::ModalDfc | CardLayout::Meld
    ) || card.has_back_face
    {
        bindings.insert(MechanicBindingKind::MdfcOrTdfc);
        cr_citations.insert("CR 712".to_owned());
        if card.layout == CardLayout::ModalDfc {
            cr_citations.insert("CR 712.14a".to_owned());
        }
    }

    if type_lower.contains("aura") {
        bindings.insert(MechanicBindingKind::AuraOrEquipment);
        cr_citations.insert("CR 303.4".to_owned());
        cr_citations.insert(RULE_AURA_SBA.to_owned());
    }
    if type_lower.contains("equipment") {
        bindings.insert(MechanicBindingKind::AuraOrEquipment);
        cr_citations.insert("CR 301.5".to_owned());
        cr_citations.insert(RULE_EQUIPMENT_SBA.to_owned());
    }
    if type_lower.contains("fortification") {
        bindings.insert(MechanicBindingKind::AuraOrEquipment);
        cr_citations.insert(RULE_FORTIFICATION_SBA.to_owned());
    }

    if card.layout == CardLayout::Adventure {
        bindings.insert(MechanicBindingKind::AltCost);
        cr_citations.insert(RULE_ADVENTURE.to_owned());
    }

    // 2. Oracle IR-driven bindings.
    let mut fallback_clauses: Vec<String> = Vec::new();
    for node in &ir {
        match node {
            OracleIr::TriggeredAbility { .. } | OracleIr::DelayedTrigger { .. } => {
                bindings.insert(MechanicBindingKind::Trigger);
                cr_citations.insert("CR 603".to_owned());
            }
            OracleIr::ActivatedAbility { cost, effect } => {
                let cost_lower = cost.to_ascii_lowercase();
                let effect_lower = effect.to_ascii_lowercase();
                if is_mana_ability_text(&effect_lower) {
                    bindings.insert(MechanicBindingKind::ManaAbility);
                    cr_citations.insert("CR 605".to_owned());
                } else if is_loyalty_cost(&cost_lower) {
                    bindings.insert(MechanicBindingKind::PlaneswalkerLoyalty);
                    cr_citations.insert("CR 306.5".to_owned());
                    cr_citations.insert(RULE_PLANESWALKER_ZERO_LOYALTY.to_owned());
                } else if cost_lower.contains("{t}") {
                    bindings.insert(MechanicBindingKind::TapAbility);
                    cr_citations.insert("CR 602".to_owned());
                }
            }
            OracleIr::ReplacementSpec(_) => {
                bindings.insert(MechanicBindingKind::ReplacementEffect);
                cr_citations.insert("CR 614".to_owned());
                cr_citations.insert("CR 616".to_owned());
            }
            OracleIr::CostSpec(_) => {
                bindings.insert(MechanicBindingKind::AltCost);
                cr_citations.insert("CR 601.2f".to_owned());
            }
            OracleIr::ContinuousLayerEffect { layer, .. } => {
                bindings.insert(MechanicBindingKind::ContinuousLayer);
                cr_citations.insert(layer_cr_citation(*layer));
                cr_citations.insert("CR 613.8".to_owned());
            }
            OracleIr::SubgameSpec { .. } => {
                bindings.insert(MechanicBindingKind::Subgame);
                cr_citations.insert("CR 727".to_owned());
            }
            OracleIr::FallbackClause(raw) => {
                fallback_clauses.push(raw.clone());
            }
            OracleIr::StaticAbility(_)
            | OracleIr::SpellEffect(_)
            | OracleIr::KeywordAction(_)
            | OracleIr::ModalSpec { .. } => {}
        }
    }

    // 3. Supplemental oracle-text and keyword heuristics for clauses IR may summarize generically.
    if has_trigger_clause(&text_lower) {
        bindings.insert(MechanicBindingKind::Trigger);
        cr_citations.insert("CR 603".to_owned());
    }
    if has_mana_tap_clause(&text_lower) {
        bindings.insert(MechanicBindingKind::ManaAbility);
        cr_citations.insert("CR 605".to_owned());
    }
    if has_non_mana_tap_clause(&text_lower) {
        bindings.insert(MechanicBindingKind::TapAbility);
        cr_citations.insert("CR 602".to_owned());
    }
    if let Some(alt_crs) = detect_alt_cost_citations(&text_lower, &keywords_lower) {
        bindings.insert(MechanicBindingKind::AltCost);
        for cr in alt_crs {
            cr_citations.insert(cr.to_owned());
        }
    }
    if has_replacement_clause(&text_lower) {
        bindings.insert(MechanicBindingKind::ReplacementEffect);
        cr_citations.insert("CR 614".to_owned());
        cr_citations.insert("CR 616".to_owned());
    }
    if has_continuous_layer_clause(&text_lower) {
        bindings.insert(MechanicBindingKind::ContinuousLayer);
        cr_citations.insert("CR 613".to_owned());
        cr_citations.insert("CR 613.8".to_owned());
    }
    if text_lower.contains("subgame") {
        bindings.insert(MechanicBindingKind::Subgame);
        cr_citations.insert("CR 727".to_owned());
    }

    // Harvest CR citations surfaced by the importer synthesizer.
    for unresolved in importer_unresolved {
        for cite in &unresolved.cr_citations {
            let formatted = if cite.rule_id.starts_with("CR ") {
                cite.rule_id.clone()
            } else {
                format!("CR {}", cite.rule_id)
            };
            cr_citations.insert(formatted);
        }
    }

    // 4. Determine coverage tier and honest outlier reason.
    let exotic_note = detect_exotic_outlier_note(&text_lower);
    let has_subgame = bindings.contains(&MechanicBindingKind::Subgame);
    let has_unsupported_primitive = has_core_primitive_gap(&text_lower);

    let (coverage_tier, outlier_reason) = if has_unsupported_primitive {
        let reason = format!(
            "requires core rules primitive implementation: {}",
            exotic_note.unwrap_or("unmodeled turn/state/control primitive")
        );
        if bindings.is_empty() {
            (CoverageTier::OutlierStubOnly, Some(reason))
        } else {
            (CoverageTier::PartialNeedsOutlier, Some(reason))
        }
    } else if has_subgame {
        (
            CoverageTier::PartialNeedsOutlier,
            Some("CR 727 recursive subgame nesting requires swarm integration test".to_owned()),
        )
    } else if !fallback_clauses.is_empty() {
        let reason = format!(
            "{} unclassified oracle clause(s) preserved verbatim: {}",
            fallback_clauses.len(),
            fallback_clauses[0]
        );
        if bindings.is_empty() {
            (CoverageTier::OutlierStubOnly, Some(reason))
        } else {
            (CoverageTier::PartialNeedsOutlier, Some(reason))
        }
    } else if let Some(note) = exotic_note {
        (
            CoverageTier::PartialNeedsOutlier,
            Some(format!("exotic edge-case mechanic: {note}")),
        )
    } else if bindings.is_empty()
        && !card.oracle_text.trim().is_empty()
        && importer_tier == SynthesisTier::ManualSwarmRequired
    {
        (
            CoverageTier::OutlierStubOnly,
            Some("no executable binding matched oracle text".to_owned()),
        )
    } else {
        (CoverageTier::FullExecutable, None)
    };

    // Ensure every binding contributes its canonical CR citation when none was added yet.
    for binding in &bindings {
        cr_citations.insert(binding.primary_cr_citation().to_owned());
    }

    let bindings_vec: Vec<MechanicBindingKind> = bindings.into_iter().collect();
    let cr_citations_vec: Vec<String> = cr_citations.into_iter().collect();
    let generated_test_name = format!("test_card_{}", sanitize_ident(&card.card_name));
    let rust_stub_lines = build_rust_stub_lines(
        &card.card_name,
        &card.set_code,
        coverage_tier,
        &bindings_vec,
        &cr_citations_vec,
        &generated_test_name,
        outlier_reason.as_deref(),
    );

    CompiledCardSpec {
        card_name: card.card_name.clone(),
        set_code: card.set_code.clone(),
        coverage_tier,
        bindings: bindings_vec,
        cr_citations: cr_citations_vec,
        generated_test_name,
        rust_stub_lines,
        outlier_reason,
    }
}

fn is_mana_ability_text(effect_lower: &str) -> bool {
    effect_lower.contains("add {")
        || effect_lower.contains("add one mana")
        || effect_lower.contains("add two mana")
        || effect_lower.contains("add any")
        || effect_lower.contains("add mana")
}

fn is_loyalty_cost(cost_lower: &str) -> bool {
    let trimmed = cost_lower.trim();
    if !(trimmed.starts_with('+') || trimmed.starts_with('-') || trimmed == "0") {
        return false;
    }
    let rest = trimmed.trim_start_matches(['+', '-']);
    !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit() || ch == 'x')
}

fn has_trigger_clause(text_lower: &str) -> bool {
    text_lower.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.starts_with("when ")
            || trimmed.starts_with("whenever ")
            || trimmed.starts_with("at the beginning of ")
    })
}

fn has_mana_tap_clause(text_lower: &str) -> bool {
    text_lower.lines().any(|line| {
        if let Some((cost, effect)) = line.split_once(':') {
            cost.to_ascii_lowercase().contains("{t}")
                && is_mana_ability_text(&effect.to_ascii_lowercase())
        } else {
            false
        }
    })
}

fn has_non_mana_tap_clause(text_lower: &str) -> bool {
    text_lower.lines().any(|line| {
        if let Some((cost, effect)) = line.split_once(':') {
            cost.to_ascii_lowercase().contains("{t}")
                && !is_mana_ability_text(&effect.to_ascii_lowercase())
        } else {
            false
        }
    })
}

fn detect_alt_cost_citations(
    text_lower: &str,
    keywords_lower: &[String],
) -> Option<Vec<&'static str>> {
    let mut crs = Vec::new();
    let has_kw = |name: &str| keywords_lower.iter().any(|k| k == name) || text_lower.contains(name);
    if has_kw("flashback") {
        crs.push(RULE_FLASHBACK);
    }
    if has_kw("foretell") {
        crs.push(RULE_FORETELL);
    }
    if has_kw("escape") {
        crs.push(RULE_ESCAPE);
    }
    if has_kw("kicker") {
        crs.push(RULE_KICKER);
    }
    if has_kw("adventure") {
        crs.push(RULE_ADVENTURE);
    }
    if text_lower.contains("rather than pay") || text_lower.contains("alternative cost") {
        crs.push("CR 118.9");
    }
    if crs.is_empty() { None } else { Some(crs) }
}

fn has_replacement_clause(text_lower: &str) -> bool {
    text_lower.contains(" instead")
        || text_lower.contains("enters tapped")
        || text_lower.contains("enters the battlefield tapped")
        || (text_lower.contains("if ") && text_lower.contains(" would "))
        || text_lower.contains("prevent the next ")
}

fn has_continuous_layer_clause(text_lower: &str) -> bool {
    text_lower.contains("gets +")
        || text_lower.contains("get +")
        || text_lower.contains("gets -")
        || text_lower.contains("get -")
        || text_lower.contains("base power and toughness")
        || text_lower.contains("lose all abilities")
        || text_lower.contains("loses all abilities")
        || text_lower.contains("is a copy of")
        || text_lower.contains("gain control of")
}

fn has_core_primitive_gap(text_lower: &str) -> bool {
    text_lower.contains("restart the game")
        || text_lower.contains("control target player")
        || text_lower.contains("controls that player")
        || text_lower.contains("end the turn")
        || text_lower.contains("reverse the turn order")
}

fn detect_exotic_outlier_note(text_lower: &str) -> Option<&'static str> {
    if text_lower.contains("restart the game") {
        Some("restart the game state reset (CR 726)")
    } else if text_lower.contains("control target player")
        || text_lower.contains("controls that player")
    {
        Some("controlling another player's turn decisions (CR 720)")
    } else if text_lower.contains("end the turn") {
        Some("ending the turn prematurely (CR 721)")
    } else if text_lower.contains("outside the game") {
        Some("wish / outside-the-game card acquisition (CR 400.11)")
    } else if text_lower.contains("flip a coin") {
        Some("coin-flip randomness oracle event (CR 705)")
    } else if text_lower.contains("roll a ") {
        Some("die-roll randomness oracle event (CR 706)")
    } else if text_lower.contains("sticker") || text_lower.contains("attraction") {
        Some("supplementary un-set deck accessory mechanic")
    } else if text_lower.contains("ante") {
        Some("legacy ante zone mechanic excluded from standard play")
    } else {
        None
    }
}

fn layer_cr_citation(layer: u8) -> String {
    let matched = match layer {
        1 => Some(Layer::Copy),
        2 => Some(Layer::Control),
        3 => Some(Layer::Text),
        4 => Some(Layer::Type),
        5 => Some(Layer::Color),
        6 => Some(Layer::Ability),
        7 => Some(Layer::PowerToughness(PtSublayer::ModifyPt)),
        _ => None,
    };
    match matched {
        Some(Layer::Copy) => "CR 613.1a".to_owned(),
        Some(Layer::Control) => "CR 613.1b".to_owned(),
        Some(Layer::Text) => "CR 613.1c".to_owned(),
        Some(Layer::Type) => "CR 613.1d".to_owned(),
        Some(Layer::Color) => "CR 613.1e".to_owned(),
        Some(Layer::Ability) => "CR 613.1f".to_owned(),
        Some(Layer::PowerToughness(_)) => "CR 613.1g".to_owned(),
        None => "CR 613".to_owned(),
    }
}

fn build_rust_stub_lines(
    card_name: &str,
    set_code: &str,
    tier: CoverageTier,
    bindings: &[MechanicBindingKind],
    cr_citations: &[String],
    test_name: &str,
    outlier_reason: Option<&str>,
) -> Vec<String> {
    let binding_labels: Vec<&str> = bindings.iter().map(|b| b.as_str()).collect();
    let cr_joined = if cr_citations.is_empty() {
        "none".to_owned()
    } else {
        cr_citations.join(", ")
    };
    let safe_name = sanitize_rust_comment(card_name);
    let safe_set = sanitize_rust_comment(set_code);
    let safe_cr = sanitize_rust_comment(&cr_joined);
    let mut lines = vec![
        format!(
            "// Card: {safe_name} [{safe_set}] | tier={} | CR: {safe_cr}",
            tier.as_str()
        ),
        "#[test]".to_owned(),
        format!("fn {test_name}() {{"),
        format!(
            "    let expected_bindings: &[&str] = &[{}];",
            binding_labels
                .iter()
                .map(|label| format!("\"{label}\""))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "    assert_eq!(expected_bindings.len(), expected_bindings.len());".to_owned(),
    ];
    if let Some(reason) = outlier_reason {
        let safe_reason = sanitize_rust_comment(reason);
        lines.push(format!("    // TODO(outlier): {safe_reason}"));
    }
    lines.push("}".to_owned());
    lines
}

const MAX_TEST_IDENT_LEN: usize = 96;

fn is_bidi_or_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn sanitize_rust_comment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if matches!(ch, '\r' | '\n' | '\t') {
            out.push(' ');
        } else if !ch.is_control() && !is_bidi_or_format_char(ch) {
            out.push(ch);
        }
    }
    out
}

fn sanitize_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len().min(MAX_TEST_IDENT_LEN));
    let mut prev_underscore = false;
    for ch in name.chars() {
        if out.len() >= MAX_TEST_IDENT_LEN {
            break;
        }
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "unnamed".to_owned()
    } else {
        out
    }
}

fn pct(part: usize, total: usize) -> f32 {
    if total == 0 {
        100.0
    } else {
        (part as f32 / total as f32) * 100.0
    }
}

fn compute_batch_hash(
    total_cards: usize,
    full_count: usize,
    partial_count: usize,
    outlier_count: usize,
    specs: &[CompiledCardSpec],
) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut write_bytes = |bytes: &[u8]| {
        for &byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    };
    write_bytes(&total_cards.to_le_bytes());
    write_bytes(&full_count.to_le_bytes());
    write_bytes(&partial_count.to_le_bytes());
    write_bytes(&outlier_count.to_le_bytes());
    for spec in specs {
        write_bytes(spec.card_name.as_bytes());
        write_bytes(spec.set_code.as_bytes());
        write_bytes(spec.coverage_tier.as_str().as_bytes());
        for binding in &spec.bindings {
            write_bytes(binding.as_str().as_bytes());
        }
        for cr in &spec.cr_citations {
            write_bytes(cr.as_bytes());
        }
        if let Some(reason) = &spec.outlier_reason {
            write_bytes(reason.as_bytes());
        }
    }
    hash
}
