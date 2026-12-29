//! Intra-pack and cross-pack schema validation, collision detection, and
//! Commander precon legality verification via `ef-format-ruleset-engine`.

use std::collections::{BTreeMap, BTreeSet};

use ef_format_ruleset_engine::{
    CardIssue, DeckIssue, EffectiveRuleset, FormatId, LobbyRulesetOverride, apply_ruleset_override,
    builtin_ruleset, default_extended_catalog, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::CardCatalogSnapshot;
use ef_mtg_rules::CardDefId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::balance::{DesignBalanceReport, analyze_balance};
use crate::lint::{LintSeverity, SpoilerPolicy, lint_design_pack_text};
use crate::schema::{
    CardBlueprint, DesignPack, EncounterBlueprint, PreconBlueprint, RelicBlueprint,
};

/// Specific validation failure or warning category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValidationIssueKind {
    /// Required identifier or text field was empty.
    EmptyRequiredField,
    /// Set code failed uppercase 2..=6 ASCII alphanumeric validation.
    InvalidSetCode,
    /// Two packs shared the same `pack_id`.
    DuplicatePackId,
    /// Duplicate `card_id` within a pack or across merged packs.
    DuplicateCardId,
    /// Duplicate `(set_code, collector_number)` printing slot collision.
    DuplicateCollectorSlot,
    /// Duplicate `precon_id`.
    DuplicatePreconId,
    /// Duplicate `encounter_id`.
    DuplicateEncounterId,
    /// Duplicate `relic_id`.
    DuplicateRelicId,
    /// Declared `color_identity` does not cover `mana_cost.color_identity()`.
    ColorIdentityMismatch,
    /// Creature card is missing printed power or toughness.
    MissingCreatureStats,
    /// Non-creature card unexpectedly specified power or toughness.
    UnexpectedCreatureStats,
    /// Planeswalker card is missing starting loyalty.
    MissingPlaneswalkerLoyalty,
    /// Encounter phase list or thresholds are invalid.
    InvalidEncounterPhase,
    /// Encounter references a `deck_ref` not present in the merged precon set.
    UnknownDeckReference,
    /// Precon commander count or deck size failed structural checks.
    PreconSizeInvalid,
    /// Precon failed `ef-format-ruleset-engine` legality validation.
    PreconLegalityFailure,
    /// Creature stat budget exceeded thresholds.
    PowerBudgetViolation,
    /// Spoiler-firewall or clean-room text violation.
    SpoilerOrCleanRoomViolation,
}

/// Structured validation finding tied to a pack and entity ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationIssue {
    /// Error (blocking) or Warning (advisory).
    pub severity: LintSeverity,
    /// Finding classification.
    pub kind: ValidationIssueKind,
    /// Owning pack ID.
    pub pack_id: String,
    /// Owning card/precon/encounter/relic/pack ID.
    pub entity_id: String,
    /// Human-readable diagnostic message.
    pub message: String,
}

/// Detailed Commander/constructed legality summary for one [`PreconBlueprint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreconValidationSummary {
    /// Precon identifier.
    pub precon_id: String,
    /// Precon display title.
    pub title: String,
    /// Validated format ID.
    pub format: FormatId,
    /// Total card count across commander + mainboard.
    pub total_cards: usize,
    /// Number of commander slots.
    pub commander_count: usize,
    /// Number of mainboard cards.
    pub mainboard_count: usize,
    /// `true` iff deck passed all format legality checks.
    pub is_legal: bool,
    /// `true` iff a Rule-0 override or Rule-0 custom card exemption was applied.
    pub rule0_applied: bool,
    /// Deck-level legality issues from `ef-format-ruleset-engine`.
    pub deck_issues: Vec<DeckIssue>,
    /// Card-level legality issues from `ef-format-ruleset-engine`.
    pub card_issues: Vec<CardIssue>,
}

/// Full validation report emitted for a single pack or merged set of packs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackValidationReport {
    /// `true` iff zero [`LintSeverity::Error`] issues are present.
    pub is_valid: bool,
    /// All collected errors and warnings.
    pub issues: Vec<ValidationIssue>,
    /// Per-precon legality summaries.
    pub precon_reports: Vec<PreconValidationSummary>,
    /// Deterministic balance analytics report.
    pub balance: DesignBalanceReport,
}

/// Conflict-free merged view across multiple parallel [`DesignPack`]s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedDesignSet {
    /// Sorted list of merged pack IDs.
    pub pack_ids: Vec<String>,
    /// Merged card blueprints paired with owning `set_code`.
    pub cards: Vec<(String, CardBlueprint)>,
    /// Merged precon manifests.
    pub precons: Vec<PreconBlueprint>,
    /// Merged boss encounters.
    pub encounters: Vec<EncounterBlueprint>,
    /// Merged Roguelike relics/equations.
    pub relics: Vec<RelicBlueprint>,
    /// Combined offline card catalog snapshot ready for `ef-format-ruleset-engine`.
    pub catalog_snapshot: CardCatalogSnapshot,
    /// Validation and balance report for the merged set.
    pub report: PackValidationReport,
}

/// Error returned by [`merge_design_packs`] when parallel packs collide or fail validation.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("failed to merge design packs: {collision_count} collision error(s)")]
pub struct MergeError {
    /// Number of collision-class errors detected.
    pub collision_count: usize,
    /// Full validation report containing every collision, balance, and legality finding.
    pub report: Box<PackValidationReport>,
}

fn is_valid_set_code(code: &str) -> bool {
    (2..=6).contains(&code.len())
        && code
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

fn build_combined_catalog(
    packs: &[DesignPack],
    base_catalog: &CardCatalogSnapshot,
) -> CardCatalogSnapshot {
    let mut seen: BTreeSet<CardDefId> = BTreeSet::new();
    let mut cards = Vec::new();

    // Custom pack cards take precedence so designers can iterate on new cards seamlessly.
    for pack in packs {
        for card in &pack.cards {
            if seen.insert(card.card_id.clone()) {
                cards.push(card.to_catalog_entry(&pack.header.set_code));
            }
        }
    }

    for entry in base_catalog.cards() {
        if seen.insert(entry.id.clone()) {
            cards.push(entry.clone());
        }
    }

    CardCatalogSnapshot::new(cards)
}

fn rule0_custom_card_names(packs: &[DesignPack]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for pack in packs {
        for card in &pack.cards {
            if card.rule0_custom {
                names.insert(card.name.clone());
            }
        }
    }
    names
}

fn is_collision_kind(kind: ValidationIssueKind) -> bool {
    matches!(
        kind,
        ValidationIssueKind::DuplicatePackId
            | ValidationIssueKind::DuplicateCardId
            | ValidationIssueKind::DuplicateCollectorSlot
            | ValidationIssueKind::DuplicatePreconId
            | ValidationIssueKind::DuplicateEncounterId
            | ValidationIssueKind::DuplicateRelicId
    )
}

fn validate_card(pack: &DesignPack, card: &CardBlueprint, issues: &mut Vec<ValidationIssue>) {
    let pack_id = &pack.header.pack_id;
    let entity_id = card.card_id.as_str();

    if card.card_id.as_str().trim().is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::EmptyRequiredField,
            pack_id: pack_id.clone(),
            entity_id: card.name.clone(),
            message: "card_id must not be empty".to_owned(),
        });
    }
    if card.name.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::EmptyRequiredField,
            pack_id: pack_id.clone(),
            entity_id: entity_id.to_owned(),
            message: "card name must not be empty".to_owned(),
        });
    }
    if card.collector_number.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::EmptyRequiredField,
            pack_id: pack_id.clone(),
            entity_id: entity_id.to_owned(),
            message: "collector_number must not be empty".to_owned(),
        });
    }
    if card.card_types.is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::EmptyRequiredField,
            pack_id: pack_id.clone(),
            entity_id: entity_id.to_owned(),
            message: "card_types must contain at least one type".to_owned(),
        });
    }

    let cost_identity = card.mana_cost.color_identity();
    if !cost_identity.is_subset_of(card.color_identity) {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::ColorIdentityMismatch,
            pack_id: pack_id.clone(),
            entity_id: entity_id.to_owned(),
            message: format!(
                "mana cost color identity `{cost_identity}` is not a subset of declared identity `{}`",
                card.color_identity
            ),
        });
    }

    if card.is_creature() {
        if card.power.is_none() || card.toughness.is_none() {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::MissingCreatureStats,
                pack_id: pack_id.clone(),
                entity_id: entity_id.to_owned(),
                message: format!(
                    "creature `{}` must specify both power and toughness",
                    card.name
                ),
            });
        }
    } else if card.power.is_some() || card.toughness.is_some() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Warning,
            kind: ValidationIssueKind::UnexpectedCreatureStats,
            pack_id: pack_id.clone(),
            entity_id: entity_id.to_owned(),
            message: format!(
                "non-creature `{}` unexpectedly carries power/toughness",
                card.name
            ),
        });
    }

    if card.is_planeswalker() && card.loyalty.is_none() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::MissingPlaneswalkerLoyalty,
            pack_id: pack_id.clone(),
            entity_id: entity_id.to_owned(),
            message: format!("planeswalker `{}` must specify starting loyalty", card.name),
        });
    }
}

fn validate_encounter(
    pack: &DesignPack,
    enc: &EncounterBlueprint,
    all_precon_ids: &BTreeSet<String>,
    issues: &mut Vec<ValidationIssue>,
) {
    let pack_id = &pack.header.pack_id;
    let eid = &enc.encounter_id;

    if eid.trim().is_empty() || enc.title.trim().is_empty() || enc.boss_name.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::EmptyRequiredField,
            pack_id: pack_id.clone(),
            entity_id: eid.clone(),
            message: "encounter_id, title, and boss_name must be non-empty".to_owned(),
        });
    }

    if enc.phases.is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::InvalidEncounterPhase,
            pack_id: pack_id.clone(),
            entity_id: eid.clone(),
            message: "encounter must define at least one phase".to_owned(),
        });
    } else {
        let mut prev_phase = 0u8;
        for phase in &enc.phases {
            if phase.phase_number <= prev_phase {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::InvalidEncounterPhase,
                    pack_id: pack_id.clone(),
                    entity_id: eid.clone(),
                    message: format!(
                        "phase numbers must strictly increase (saw {} after {prev_phase})",
                        phase.phase_number
                    ),
                });
            }
            if phase.trigger_hp_bps > 10_000 {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::InvalidEncounterPhase,
                    pack_id: pack_id.clone(),
                    entity_id: eid.clone(),
                    message: format!(
                        "phase {} trigger_hp_bps {} exceeds 10000",
                        phase.phase_number, phase.trigger_hp_bps
                    ),
                });
            }
            if phase.music_stem_cue.trim().is_empty() {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Warning,
                    kind: ValidationIssueKind::EmptyRequiredField,
                    pack_id: pack_id.clone(),
                    entity_id: eid.clone(),
                    message: format!("phase {} is missing a music_stem_cue", phase.phase_number),
                });
            }
            prev_phase = phase.phase_number;
        }
    }

    if let Some(deck_ref) = &enc.deck_ref
        && !all_precon_ids.contains(deck_ref.trim())
    {
        issues.push(ValidationIssue {
            severity: LintSeverity::Warning,
            kind: ValidationIssueKind::UnknownDeckReference,
            pack_id: pack_id.clone(),
            entity_id: eid.clone(),
            message: format!("encounter deck_ref `{deck_ref}` was not found in merged precons"),
        });
    }
}

fn validate_precon(
    pack: &DesignPack,
    precon: &PreconBlueprint,
    catalog: &CardCatalogSnapshot,
    rule0_custom_names: &BTreeSet<String>,
    issues: &mut Vec<ValidationIssue>,
) -> PreconValidationSummary {
    let pack_id = &pack.header.pack_id;
    let deck = precon.to_deck_list();
    let total_cards = precon.total_cards();
    let commander_count = precon.commanders.len();
    let mainboard_count = deck.mainboard_count();

    if precon.precon_id.trim().is_empty() || precon.title.trim().is_empty() {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::EmptyRequiredField,
            pack_id: pack_id.clone(),
            entity_id: precon.precon_id.clone(),
            message: "precon_id and title must be non-empty".to_owned(),
        });
    }

    if precon.format.uses_command_zone() && !(1..=2).contains(&commander_count) {
        issues.push(ValidationIssue {
            severity: LintSeverity::Error,
            kind: ValidationIssueKind::PreconSizeInvalid,
            pack_id: pack_id.clone(),
            entity_id: precon.precon_id.clone(),
            message: format!(
                "command-zone precon must list 1-2 commanders, found {commander_count}"
            ),
        });
    }

    for cmd in &precon.commanders {
        if cmd.trim().is_empty() {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::EmptyRequiredField,
                pack_id: pack_id.clone(),
                entity_id: precon.precon_id.clone(),
                message: "precon commander name must be non-empty".to_owned(),
            });
        }
    }

    for slot in &precon.mainboard {
        if slot.quantity == 0 || slot.card_name.trim().is_empty() {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::EmptyRequiredField,
                pack_id: pack_id.clone(),
                entity_id: precon.precon_id.clone(),
                message: "precon mainboard slot must have quantity > 0 and non-empty card_name"
                    .to_owned(),
            });
        }
    }

    let base_ruleset = builtin_ruleset(precon.format);
    let mut effective_override: Option<LobbyRulesetOverride> = precon.rule0_custom_override.clone();

    // Auto-unban cards explicitly authored with `rule0_custom: true` so custom Rule-0
    // cards do not trigger base banlist failures unless house-banned.
    let mut deck_rule0_hits: BTreeSet<String> = BTreeSet::new();
    for name in &precon.commanders {
        if rule0_custom_names.contains(name) {
            deck_rule0_hits.insert(name.clone());
        }
    }
    for slot in &precon.mainboard {
        if rule0_custom_names.contains(&slot.card_name) {
            deck_rule0_hits.insert(slot.card_name.clone());
        }
    }
    if !deck_rule0_hits.is_empty() {
        let ovr = effective_override.get_or_insert_with(LobbyRulesetOverride::default);
        for name in deck_rule0_hits {
            if !ovr.house_banned_cards.contains(&name) {
                ovr.unbanned_cards.insert(name);
            }
        }
    }

    let rule0_applied = effective_override.is_some();
    let effective_ruleset = match &effective_override {
        Some(ovr) => match apply_ruleset_override(&base_ruleset, ovr, 0, 0) {
            Ok(eff) => eff,
            Err(err) => {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::PreconLegalityFailure,
                    pack_id: pack_id.clone(),
                    entity_id: precon.precon_id.clone(),
                    message: format!("invalid Rule-0 override: {err}"),
                });
                EffectiveRuleset::from_base(base_ruleset)
            }
        },
        None => EffectiveRuleset::from_base(base_ruleset),
    };

    let legality = validate_deck_against_ruleset(&deck, &effective_ruleset, catalog);
    if !legality.is_legal {
        for di in &legality.deck_issues {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::PreconLegalityFailure,
                pack_id: pack_id.clone(),
                entity_id: precon.precon_id.clone(),
                message: format!("precon deck issue: {di:?}"),
            });
        }
        for ci in &legality.card_issues {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::PreconLegalityFailure,
                pack_id: pack_id.clone(),
                entity_id: precon.precon_id.clone(),
                message: format!("precon card issue: {ci:?}"),
            });
        }
    }

    PreconValidationSummary {
        precon_id: precon.precon_id.clone(),
        title: precon.title.clone(),
        format: precon.format,
        total_cards,
        commander_count,
        mainboard_count,
        is_legal: legality.is_legal,
        rule0_applied,
        deck_issues: legality.deck_issues,
        card_issues: legality.card_issues,
    }
}

/// Validates one or more packs together against `base_catalog` and `policy`.
#[must_use]
pub fn validate_merged_packs(
    packs: &[DesignPack],
    base_catalog: &CardCatalogSnapshot,
    policy: &SpoilerPolicy,
) -> PackValidationReport {
    let mut issues = Vec::new();
    let mut seen_pack_ids: BTreeSet<String> = BTreeSet::new();
    let mut seen_card_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_collector_slots: BTreeMap<(String, String), String> = BTreeMap::new();
    let mut seen_precon_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_encounter_ids: BTreeMap<String, String> = BTreeMap::new();
    let mut seen_relic_ids: BTreeMap<String, String> = BTreeMap::new();

    for pack in packs {
        let pid = &pack.header.pack_id;
        if pid.trim().is_empty() || pack.header.title.trim().is_empty() {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::EmptyRequiredField,
                pack_id: pid.clone(),
                entity_id: pid.clone(),
                message: "pack_id and title must be non-empty".to_owned(),
            });
        }
        if !is_valid_set_code(&pack.header.set_code) {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::InvalidSetCode,
                pack_id: pid.clone(),
                entity_id: pid.clone(),
                message: format!(
                    "set_code `{}` must be 2-6 uppercase ASCII alphanumeric characters",
                    pack.header.set_code
                ),
            });
        }
        if !seen_pack_ids.insert(pid.trim().to_owned()) {
            issues.push(ValidationIssue {
                severity: LintSeverity::Error,
                kind: ValidationIssueKind::DuplicatePackId,
                pack_id: pid.clone(),
                entity_id: pid.clone(),
                message: format!("duplicate pack_id `{pid}` across merged packs"),
            });
        }

        for card in &pack.cards {
            let cid = card.card_id.as_str().trim().to_owned();
            if let Some(owner) = seen_card_ids.insert(cid.clone(), pid.clone()) {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::DuplicateCardId,
                    pack_id: pid.clone(),
                    entity_id: cid.clone(),
                    message: format!("card_id `{cid}` collides with pack `{owner}`"),
                });
            }

            let slot = (
                pack.header.set_code.trim().to_owned(),
                card.collector_number.trim().to_owned(),
            );
            if let Some(owner) = seen_collector_slots.insert(slot.clone(), pid.clone()) {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::DuplicateCollectorSlot,
                    pack_id: pid.clone(),
                    entity_id: cid.clone(),
                    message: format!(
                        "collector slot `{}-{}` collides with pack `{owner}`",
                        slot.0, slot.1
                    ),
                });
            }

            validate_card(pack, card, &mut issues);
        }

        for precon in &pack.precons {
            let trimmed_precon_id = precon.precon_id.trim().to_owned();
            if let Some(owner) = seen_precon_ids.insert(trimmed_precon_id, pid.clone()) {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::DuplicatePreconId,
                    pack_id: pid.clone(),
                    entity_id: precon.precon_id.clone(),
                    message: format!(
                        "precon_id `{}` collides with pack `{owner}`",
                        precon.precon_id
                    ),
                });
            }
        }

        for enc in &pack.encounters {
            let trimmed_enc_id = enc.encounter_id.trim().to_owned();
            if let Some(owner) = seen_encounter_ids.insert(trimmed_enc_id, pid.clone()) {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::DuplicateEncounterId,
                    pack_id: pid.clone(),
                    entity_id: enc.encounter_id.clone(),
                    message: format!(
                        "encounter_id `{}` collides with pack `{owner}`",
                        enc.encounter_id
                    ),
                });
            }
        }

        for relic in &pack.relics {
            if relic.relic_id.trim().is_empty() || relic.title.trim().is_empty() {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::EmptyRequiredField,
                    pack_id: pid.clone(),
                    entity_id: relic.relic_id.clone(),
                    message: "relic_id and title must be non-empty".to_owned(),
                });
            }
            let trimmed_relic_id = relic.relic_id.trim().to_owned();
            if let Some(owner) = seen_relic_ids.insert(trimmed_relic_id, pid.clone()) {
                issues.push(ValidationIssue {
                    severity: LintSeverity::Error,
                    kind: ValidationIssueKind::DuplicateRelicId,
                    pack_id: pid.clone(),
                    entity_id: relic.relic_id.clone(),
                    message: format!("relic_id `{}` collides with pack `{owner}`", relic.relic_id),
                });
            }
        }

        for finding in lint_design_pack_text(pack, policy) {
            issues.push(ValidationIssue {
                severity: finding.severity,
                kind: ValidationIssueKind::SpoilerOrCleanRoomViolation,
                pack_id: pid.clone(),
                entity_id: finding.entity_id,
                message: format!("[{}] {}", finding.code, finding.message),
            });
        }
    }

    let all_precon_ids: BTreeSet<String> = seen_precon_ids.keys().cloned().collect();
    for pack in packs {
        for enc in &pack.encounters {
            validate_encounter(pack, enc, &all_precon_ids, &mut issues);
        }
    }

    let combined_catalog = build_combined_catalog(packs, base_catalog);
    let rule0_custom_names = rule0_custom_card_names(packs);

    let mut precon_reports = Vec::new();
    for pack in packs {
        for precon in &pack.precons {
            precon_reports.push(validate_precon(
                pack,
                precon,
                &combined_catalog,
                &rule0_custom_names,
                &mut issues,
            ));
        }
    }

    let balance = analyze_balance(packs);
    for anomaly in &balance.power_budget_anomalies {
        issues.push(ValidationIssue {
            severity: anomaly.severity,
            kind: ValidationIssueKind::PowerBudgetViolation,
            pack_id: "balance".to_owned(),
            entity_id: anomaly.card_id.clone(),
            message: anomaly.reason.clone(),
        });
    }

    let is_valid = !issues.iter().any(|i| i.severity == LintSeverity::Error);

    PackValidationReport {
        is_valid,
        issues,
        precon_reports,
        balance,
    }
}

/// Validates a single [`DesignPack`] against the default extended offline catalog.
#[must_use]
pub fn validate_design_pack(pack: &DesignPack, policy: &SpoilerPolicy) -> PackValidationReport {
    let catalog = default_extended_catalog();
    validate_merged_packs(std::slice::from_ref(pack), &catalog, policy)
}

/// Validates a single [`DesignPack`] against a caller-supplied offline catalog snapshot.
#[must_use]
pub fn validate_design_pack_with_catalog(
    pack: &DesignPack,
    extra_catalog: &CardCatalogSnapshot,
    policy: &SpoilerPolicy,
) -> PackValidationReport {
    validate_merged_packs(std::slice::from_ref(pack), extra_catalog, policy)
}

/// Merges multiple parallel [`DesignPack`]s, failing closed on any ID or collector-slot collision.
pub fn merge_design_packs(
    packs: &[DesignPack],
    policy: &SpoilerPolicy,
) -> Result<MergedDesignSet, MergeError> {
    let base_catalog = default_extended_catalog();
    let report = validate_merged_packs(packs, &base_catalog, policy);
    let collision_count = report
        .issues
        .iter()
        .filter(|i| is_collision_kind(i.kind))
        .count();

    if collision_count > 0 {
        return Err(MergeError {
            collision_count,
            report: Box::new(report),
        });
    }

    let mut pack_ids: Vec<String> = packs.iter().map(|p| p.header.pack_id.clone()).collect();
    pack_ids.sort();

    let mut cards = Vec::new();
    let mut precons = Vec::new();
    let mut encounters = Vec::new();
    let mut relics = Vec::new();
    for pack in packs {
        for card in &pack.cards {
            cards.push((pack.header.set_code.clone(), card.clone()));
        }
        precons.extend(pack.precons.iter().cloned());
        encounters.extend(pack.encounters.iter().cloned());
        relics.extend(pack.relics.iter().cloned());
    }
    cards.sort_by(|a, b| a.1.card_id.cmp(&b.1.card_id));

    let catalog_snapshot = build_combined_catalog(packs, &base_catalog);

    Ok(MergedDesignSet {
        pack_ids,
        cards,
        precons,
        encounters,
        relics,
        catalog_snapshot,
        report,
    })
}
