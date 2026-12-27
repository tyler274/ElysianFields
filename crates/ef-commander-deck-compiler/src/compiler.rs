//! Playable Commander deck compiler targeting `ef-commander-live-session`.

use std::collections::BTreeMap;

use ef_commander_live_session::{CommanderLiveSession, OPENING_HAND_SIZE, fnv1a_64};
use ef_decklist_import::{DecklistFormat, ImportedDecklist, import_decklist};
use ef_format_ruleset_engine::{
    CardIssue, DeckIssue, DetailedLegalityReport, EffectiveRuleset, FormatId, LobbyRulesetOverride,
    apply_ruleset_override, builtin_ruleset, normalize_card_name, validate_deck_against_ruleset,
};
use ef_mtg_bot_ai::DeckArchetype;
use ef_mtg_deckbuilder::{CatalogCardEntry, DeckEntry, DeckList};
use ef_mtg_rules::{Color, ColorIdentity, CommanderStatus, ObjectId, PlayerId, ZoneKind};
use serde::Serialize;

use crate::resolver::{CardCatalogResolver, ResolvedCard};
use crate::types::{
    CardEffectTag, CompiledCardSpec, CompiledDeckPayload, CompiledPlayableDeck, CompilerDeckInput,
    CompilerDiagnostic, CompilerError, CompilerOptions, DeckAnalyticsSummary, DeckCardInput,
    DeckCompilerShowcase, DiagnosticSeverity, PartnerCompatibility, PartnerKind, ResolutionTier,
    parse_basic_lines,
};

/// Default title applied when an imported decklist does not carry an explicit deck name.
const DEFAULT_IMPORTED_DECK_NAME: &str = "Imported Commander Deck";

/// Hard upper bound on quantity per decklist line to prevent expansion OOM.
pub const MAX_CARD_QUANTITY_PER_LINE: u32 = 250;

/// Hard upper bound on expanded compiled cards per deck section to prevent OOM.
pub const MAX_TOTAL_COMPILED_CARDS: usize = 512;

/// Converts a canonical [`ImportedDecklist`] from `ef-decklist-import` into a [`CompilerDeckInput`],
/// preserving set code and collector number provenance across every playable section.
///
/// Entries in `maybeboard` are intentionally excluded from compilation.
#[must_use]
pub fn imported_to_compiler_input(imported: &ImportedDecklist) -> CompilerDeckInput {
    let map_entries = |entries: &[ef_decklist_import::DeckEntry]| -> Vec<DeckCardInput> {
        entries
            .iter()
            .map(|entry| {
                let name = if entry.normalized_name.is_empty() {
                    entry.raw_name.clone()
                } else {
                    entry.normalized_name.clone()
                };
                DeckCardInput::new(entry.quantity, name)
                    .with_printing(entry.set_code.clone(), entry.collector_number.clone())
            })
            .collect()
    };

    let deck_name = imported
        .deck_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_IMPORTED_DECK_NAME);

    CompilerDeckInput {
        deck_name: deck_name.to_owned(),
        commanders: map_entries(&imported.commanders),
        companions: map_entries(&imported.companions),
        mainboard: map_entries(&imported.mainboard),
        sideboard: map_entries(&imported.sideboard),
        format: None,
        ruleset_override: None,
    }
}

/// Compiles a pre-parsed [`ImportedDecklist`] using the default offline card catalog resolver.
///
/// # Errors
///
/// Returns [`CompilerError`] when unknown cards fail strict resolution or legality checks fail.
pub fn compile_from_imported_decklist(
    imported: &ImportedDecklist,
    options: &CompilerOptions,
) -> Result<CompiledPlayableDeck, CompilerError> {
    let resolver = CardCatalogResolver::default_offline();
    compile_from_imported_decklist_with_resolver(imported, &resolver, options)
}

/// Compiles a pre-parsed [`ImportedDecklist`] using a caller-supplied [`CardCatalogResolver`].
///
/// # Errors
///
/// Returns [`CompilerError`] when unknown cards fail strict resolution or legality checks fail.
pub fn compile_from_imported_decklist_with_resolver(
    imported: &ImportedDecklist,
    resolver: &CardCatalogResolver,
    options: &CompilerOptions,
) -> Result<CompiledPlayableDeck, CompilerError> {
    let input = imported_to_compiler_input(imported);
    compile_commander_deck(&input, resolver, options)
}

/// Parses a raw decklist string via `ef-decklist-import` and compiles it directly into a
/// playable [`CompiledPlayableDeck`] using the default offline catalog resolver.
///
/// When `hint` is `None`, the input format is auto-detected.
///
/// # Errors
///
/// Returns [`CompilerError::Import`] if parsing fails, or resolution/legality errors from
/// [`compile_commander_deck`].
pub fn import_and_compile_decklist(
    raw: &str,
    hint: Option<DecklistFormat>,
    options: &CompilerOptions,
) -> Result<CompiledPlayableDeck, CompilerError> {
    let imported = import_decklist(raw, hint)?;
    compile_from_imported_decklist(&imported, options)
}

/// Compiles a [`CompilerDeckInput`] into a playable [`CompiledPlayableDeck`].
///
/// Steps:
/// 1. Resolve target [`FormatId`] (default [`FormatId::Commander`]) and apply any
///    [`LobbyRulesetOverride`] via `ef-format-ruleset-engine`.
/// 2. Resolve every card across all sections using [`CardCatalogResolver`]
///    (Tier 1 exact/normalized, Tier 2 fuzzy `did_you_mean`, Tier 3 optional synthesis).
/// 3. Evaluate Partner / Background commander compatibility.
/// 4. Validate the resolved canonical decklist against the [`EffectiveRuleset`].
/// 5. Compute mana curve, color/type/role analytics, infer archetype, and compute
///    a deterministic FNV-1a digest.
///
/// # Errors
///
/// Returns [`CompilerError`] when the Rule-0 override is unauthorized/invalid,
/// unknown cards appear in strict mode, or legality fails with `allow_illegal_output == false`.
pub fn compile_commander_deck(
    input: &CompilerDeckInput,
    resolver: &CardCatalogResolver,
    options: &CompilerOptions,
) -> Result<CompiledPlayableDeck, CompilerError> {
    let format_id = input.format.unwrap_or(FormatId::Commander);
    let base_ruleset = builtin_ruleset(format_id);
    let effective_ruleset = match &input.ruleset_override {
        Some(ov) => {
            apply_ruleset_override(&base_ruleset, ov, options.admin_seat, options.actor_seat)?
        }
        None => EffectiveRuleset::from_base(base_ruleset),
    };

    let mut diagnostics = Vec::new();
    let mut unknown_cards = Vec::new();
    let mut synthesized_entries: Vec<CatalogCardEntry> = Vec::new();
    let mut synthesized_names = Vec::new();

    for section in [
        &input.commanders,
        &input.companions,
        &input.mainboard,
        &input.sideboard,
    ] {
        let mut total_qty = 0_usize;
        for entry in section {
            if entry.quantity > MAX_CARD_QUANTITY_PER_LINE {
                return Err(CompilerError::InvalidDeckLine {
                    line_number: 0,
                    text: format!(
                        "quantity {} for `{}` exceeds cap {MAX_CARD_QUANTITY_PER_LINE}",
                        entry.quantity, entry.name
                    ),
                });
            }
            total_qty = total_qty.saturating_add(entry.quantity as usize);
            if total_qty > MAX_TOTAL_COMPILED_CARDS {
                return Err(CompilerError::InvalidDeckLine {
                    line_number: 0,
                    text: format!("section total exceeds cap {MAX_TOTAL_COMPILED_CARDS} cards"),
                });
            }
        }
    }

    let commanders = resolve_section(
        &input.commanders,
        resolver,
        options,
        true,
        true,
        &mut diagnostics,
        &mut unknown_cards,
        &mut synthesized_entries,
        &mut synthesized_names,
    );
    let companions = resolve_section(
        &input.companions,
        resolver,
        options,
        false,
        false,
        &mut diagnostics,
        &mut unknown_cards,
        &mut synthesized_entries,
        &mut synthesized_names,
    );
    let mainboard = resolve_section(
        &input.mainboard,
        resolver,
        options,
        false,
        false,
        &mut diagnostics,
        &mut unknown_cards,
        &mut synthesized_entries,
        &mut synthesized_names,
    );
    let sideboard = resolve_section(
        &input.sideboard,
        resolver,
        options,
        false,
        false,
        &mut diagnostics,
        &mut unknown_cards,
        &mut synthesized_entries,
        &mut synthesized_names,
    );

    if !unknown_cards.is_empty() {
        return Err(CompilerError::UnknownCards {
            unknown_cards,
            diagnostics,
        });
    }

    let partner_compatibility = analyze_partner_compatibility(&commanders, &effective_ruleset);
    if !partner_compatibility.is_compatible() {
        diagnostics.push(CompilerDiagnostic {
            severity: DiagnosticSeverity::Error,
            code: "incompatible_commanders".to_owned(),
            message: format!("Commander pairing check failed: {partner_compatibility:?}"),
            card_name: None,
            did_you_mean: Vec::new(),
        });
    }

    // Build canonical DeckList for ef-format-ruleset-engine validation.
    let mut decklist = DeckList::new();
    for spec in &commanders {
        decklist
            .commander
            .push(DeckEntry::new(1, spec.name.clone()));
    }
    for spec in &companions {
        decklist
            .companion
            .push(DeckEntry::new(1, spec.name.clone()));
    }
    for spec in &mainboard {
        decklist.deck.push(DeckEntry::new(1, spec.name.clone()));
    }
    for spec in &sideboard {
        decklist
            .sideboard
            .push(DeckEntry::new(1, spec.name.clone()));
    }

    let snapshot = resolver.snapshot_with_extra(&synthesized_entries);
    let legality = validate_deck_against_ruleset(&decklist, &effective_ruleset, &snapshot);

    emit_legality_diagnostics(&legality, &mut diagnostics);

    let partner_ok = partner_compatibility.is_compatible()
        || !effective_ruleset.ruleset.commander.requires_commander();

    if !options.allow_illegal_output && (!legality.is_legal || !partner_ok) {
        let issue_count = legality
            .deck_issues
            .len()
            .saturating_add(legality.card_issues.len())
            .saturating_add(usize::from(!partner_ok));
        return Err(CompilerError::LegalityFailed {
            deck_name: input.deck_name.clone(),
            format_id,
            issue_count,
            report: Box::new(legality),
            diagnostics,
        });
    }

    let commander_identity = commanders
        .iter()
        .fold(ColorIdentity::EMPTY, |acc, c| acc.union(c.color_identity));
    let analytics = build_deck_analytics(&commanders, &mainboard);
    let archetype = options
        .archetype_override
        .unwrap_or_else(|| infer_archetype(&analytics));

    let digest = compute_deck_digest(
        &input.deck_name,
        format_id,
        effective_ruleset.effective_ruleset_hash,
        &commanders,
        &companions,
        &mainboard,
        &sideboard,
    );

    Ok(CompiledPlayableDeck {
        deck_name: input.deck_name.clone(),
        format_id,
        effective_ruleset_hash: effective_ruleset.effective_ruleset_hash,
        archetype,
        color_identity: commander_identity,
        partner_compatibility,
        commanders,
        companions,
        mainboard,
        sideboard,
        legality,
        diagnostics,
        synthesized_cards: synthesized_names,
        analytics,
        digest,
    })
}

#[allow(clippy::too_many_arguments)]
fn resolve_section(
    entries: &[DeckCardInput],
    resolver: &CardCatalogResolver,
    options: &CompilerOptions,
    is_commander_slot: bool,
    mark_commander_status: bool,
    diagnostics: &mut Vec<CompilerDiagnostic>,
    unknown_cards: &mut Vec<String>,
    synthesized_entries: &mut Vec<CatalogCardEntry>,
    synthesized_names: &mut Vec<String>,
) -> Vec<CompiledCardSpec> {
    let mut out = Vec::new();
    for entry in entries {
        if entry.quantity == 0 {
            continue;
        }
        match resolver.resolve_with_policy(
            &entry.name,
            options.unknown_card_policy,
            is_commander_slot,
            options.max_suggestions,
        ) {
            Ok(resolved) => {
                if resolved.tier == ResolutionTier::Normalized {
                    diagnostics.push(CompilerDiagnostic {
                        severity: DiagnosticSeverity::Info,
                        code: "normalized_match".to_owned(),
                        message: format!(
                            "Resolved `{}` to canonical card `{}`",
                            resolved.source_name, resolved.record.catalog_entry.name
                        ),
                        card_name: Some(resolved.record.catalog_entry.name.clone()),
                        did_you_mean: Vec::new(),
                    });
                } else if resolved.tier == ResolutionTier::Synthesized {
                    diagnostics.push(CompilerDiagnostic {
                        severity: DiagnosticSeverity::Warning,
                        code: "synthesized_card".to_owned(),
                        message: format!(
                            "Synthesized placeholder card for unknown `{}`",
                            resolved.record.catalog_entry.name
                        ),
                        card_name: Some(resolved.record.catalog_entry.name.clone()),
                        did_you_mean: Vec::new(),
                    });
                    if !synthesized_names
                        .iter()
                        .any(|n| n == &resolved.record.catalog_entry.name)
                    {
                        synthesized_names.push(resolved.record.catalog_entry.name.clone());
                        synthesized_entries.push(resolved.record.catalog_entry.clone());
                    }
                }

                let spec = to_compiled_spec(&resolved, entry, mark_commander_status);
                for _ in 0..entry.quantity {
                    out.push(spec.clone());
                }
            }
            Err(suggestions) => {
                let message = if suggestions.is_empty() {
                    format!("Unknown card `{}` not found in offline catalog", entry.name)
                } else {
                    format!(
                        "Unknown card `{}` not found; did you mean: {}?",
                        entry.name,
                        suggestions.join(", ")
                    )
                };
                diagnostics.push(CompilerDiagnostic {
                    severity: DiagnosticSeverity::Error,
                    code: "unknown_card".to_owned(),
                    message,
                    card_name: Some(entry.name.clone()),
                    did_you_mean: suggestions,
                });
                unknown_cards.push(entry.name.clone());
            }
        }
    }
    out
}

fn to_compiled_spec(
    resolved: &ResolvedCard,
    input: &DeckCardInput,
    mark_commander_status: bool,
) -> CompiledCardSpec {
    let rec = &resolved.record;
    let cat = &rec.catalog_entry;
    CompiledCardSpec {
        card_def_id: cat.id.clone(),
        name: cat.name.clone(),
        source_name: resolved.source_name.clone(),
        resolution_tier: resolved.tier,
        kind: rec.kind,
        timing: rec.timing,
        type_line: cat.type_line.clone(),
        mana_cost: rec.mana_cost.clone(),
        mana_value: cat.mana_value,
        mana_production: rec.mana_production.clone(),
        color_identity: cat.color_identity,
        power_toughness: rec.power_toughness,
        keywords: rec.keywords.clone(),
        target_requirement: rec.target_requirement,
        spell_effect: rec.spell_effect.clone(),
        abilities: Vec::new(),
        effect_tags: rec.effect_tags.clone(),
        is_legendary: cat.is_legendary,
        is_basic_land: cat.is_basic_land(),
        commander_status: if mark_commander_status {
            CommanderStatus::Commander
        } else {
            CommanderStatus::Standard
        },
        commander_legality: cat.commander_legality,
        partner_kind: rec.partner_kind.clone(),
        set_code: input
            .set_code
            .clone()
            .or_else(|| Some(cat.set_code.clone())),
        collector_number: input
            .collector_number
            .clone()
            .or_else(|| cat.collector_number.clone()),
        oracle_text: cat.oracle_text.clone(),
    }
}

/// Checks commander pairing compatibility including Partner, Choose a Background,
/// Partner with, and Rule-0 relaxations.
#[must_use]
pub fn analyze_partner_compatibility(
    commanders: &[CompiledCardSpec],
    ruleset: &EffectiveRuleset,
) -> PartnerCompatibility {
    match commanders.len() {
        0 => PartnerCompatibility::NoCommander,
        1 => {
            let cmd = &commanders[0];
            if matches!(cmd.partner_kind, PartnerKind::Background)
                && !ruleset.ruleset.commander.allow_any_creature_commander
                && ruleset.ruleset.commander.requires_commander()
            {
                PartnerCompatibility::InvalidBackgroundSolo {
                    card_name: cmd.name.clone(),
                }
            } else {
                PartnerCompatibility::SingleCommander
            }
        }
        2 => {
            let a = &commanders[0];
            let b = &commanders[1];
            match (&a.partner_kind, &b.partner_kind) {
                (PartnerKind::Partner, PartnerKind::Partner) => {
                    PartnerCompatibility::CompatiblePartnerPair {
                        first: a.name.clone(),
                        second: b.name.clone(),
                    }
                }
                (PartnerKind::ChooseABackground, PartnerKind::Background) => {
                    PartnerCompatibility::CompatibleBackgroundPair {
                        commander: a.name.clone(),
                        background: b.name.clone(),
                    }
                }
                (PartnerKind::Background, PartnerKind::ChooseABackground) => {
                    PartnerCompatibility::CompatibleBackgroundPair {
                        commander: b.name.clone(),
                        background: a.name.clone(),
                    }
                }
                (PartnerKind::PartnerWith(target_a), PartnerKind::PartnerWith(target_b))
                    if normalize_card_name(target_a) == normalize_card_name(&b.name)
                        && normalize_card_name(target_b) == normalize_card_name(&a.name) =>
                {
                    PartnerCompatibility::CompatiblePartnerWithPair {
                        first: a.name.clone(),
                        second: b.name.clone(),
                    }
                }
                (PartnerKind::MultiSlot, PartnerKind::MultiSlot) => {
                    PartnerCompatibility::CompatibleMultiSlotPair {
                        first: a.name.clone(),
                        second: b.name.clone(),
                    }
                }
                _ if !ruleset.ruleset.commander.requires_commander()
                    || ruleset.ruleset.commander.allow_any_creature_commander =>
                {
                    PartnerCompatibility::Rule0RelaxedPair {
                        commanders: vec![a.name.clone(), b.name.clone()],
                    }
                }
                _ => PartnerCompatibility::Incompatible {
                    first: a.name.clone(),
                    second: b.name.clone(),
                    reason: format!(
                        "`{}` ({:?}) cannot legally pair with `{}` ({:?})",
                        a.name, a.partner_kind, b.name, b.partner_kind
                    ),
                },
            }
        }
        count => {
            if !ruleset.ruleset.commander.requires_commander() {
                PartnerCompatibility::Rule0RelaxedPair {
                    commanders: commanders.iter().map(|c| c.name.clone()).collect(),
                }
            } else {
                PartnerCompatibility::TooManyCommanders { count }
            }
        }
    }
}

fn emit_legality_diagnostics(
    report: &DetailedLegalityReport,
    diagnostics: &mut Vec<CompilerDiagnostic>,
) {
    for hit in &report.rule0_unbanned_hits {
        diagnostics.push(CompilerDiagnostic {
            severity: DiagnosticSeverity::Warning,
            code: "rule0_unbanned".to_owned(),
            message: format!("Allowed by Rule-0 override: `{hit}`"),
            card_name: Some(hit.clone()),
            did_you_mean: Vec::new(),
        });
    }
    for hit in &report.rule0_relaxed_hits {
        diagnostics.push(CompilerDiagnostic {
            severity: DiagnosticSeverity::Warning,
            code: "rule0_color_relaxed".to_owned(),
            message: format!("Color identity relaxed by Rule-0 for `{hit}`"),
            card_name: Some(hit.clone()),
            did_you_mean: Vec::new(),
        });
    }
    for issue in &report.deck_issues {
        diagnostics.push(CompilerDiagnostic {
            severity: DiagnosticSeverity::Error,
            code: "deck_issue".to_owned(),
            message: format_deck_issue(issue),
            card_name: None,
            did_you_mean: Vec::new(),
        });
    }
    for issue in &report.card_issues {
        let (card_name, message) = format_card_issue(issue);
        diagnostics.push(CompilerDiagnostic {
            severity: DiagnosticSeverity::Error,
            code: "card_issue".to_owned(),
            message,
            card_name,
            did_you_mean: Vec::new(),
        });
    }
}

fn format_deck_issue(issue: &DeckIssue) -> String {
    match issue {
        DeckIssue::DeckSizeTooSmall { min, actual } => {
            format!("Deck size {actual} is below minimum {min}")
        }
        DeckIssue::DeckSizeTooLarge { max, actual } => {
            format!("Deck size {actual} exceeds maximum {max}")
        }
        DeckIssue::SideboardTooLarge { max, actual } => {
            format!("Sideboard size {actual} exceeds maximum {max}")
        }
        DeckIssue::MissingCommander => "Missing required commander".to_owned(),
        DeckIssue::TooManyCommanders { max, actual } => {
            format!("Too many commanders ({actual}; max {max})")
        }
        DeckIssue::IneligibleCommander { card_name, reason } => {
            format!("Ineligible commander `{card_name}`: {reason}")
        }
        DeckIssue::IncompatibleCommanders { first, second } => {
            format!("Incompatible commanders `{first}` and `{second}`")
        }
        DeckIssue::MissingSignatureSpell => "Oathbreaker deck missing Signature Spell".to_owned(),
        DeckIssue::IneligibleSignatureSpell { card_name } => {
            format!("Ineligible Signature Spell `{card_name}`")
        }
        DeckIssue::ManaValueCapExceeded {
            max_mv,
            card_name,
            actual_mv,
        } => format!("`{card_name}` MV {actual_mv} exceeds format cap {max_mv}"),
    }
}

fn format_card_issue(issue: &CardIssue) -> (Option<String>, String) {
    match issue {
        CardIssue::Banned { card_name } => (
            Some(card_name.clone()),
            format!("`{card_name}` is banned in this format"),
        ),
        CardIssue::HouseBanned { card_name } => (
            Some(card_name.clone()),
            format!("`{card_name}` is house-banned by Lobby Admin Rule-0"),
        ),
        CardIssue::RestrictedExceeded {
            card_name,
            actual_copies,
            house_rule,
        } => (
            Some(card_name.clone()),
            format!(
                "`{card_name}` is restricted to 1 copy (found {actual_copies}, house_rule={house_rule})"
            ),
        ),
        CardIssue::ColorIdentityViolation {
            card_name,
            card_identity,
            commander_identity,
        } => (
            Some(card_name.clone()),
            format!(
                "`{card_name}` color identity {card_identity} exceeds commander identity {commander_identity}"
            ),
        ),
        CardIssue::CopyLimitExceeded {
            card_name,
            max_copies,
            actual_copies,
        } => (
            Some(card_name.clone()),
            format!("`{card_name}` exceeds copy limit ({actual_copies}/{max_copies})"),
        ),
        CardIssue::RarityDisallowed { card_name, rarity } => (
            Some(card_name.clone()),
            format!("`{card_name}` rarity {rarity:?} disallowed by format"),
        ),
        CardIssue::UnknownCard { card_name } => (
            Some(card_name.clone()),
            format!("`{card_name}` not found in catalog"),
        ),
    }
}

/// Computes mana curve, color breakdown, type breakdown, and effect-tag summary.
#[must_use]
pub fn build_deck_analytics(
    commanders: &[CompiledCardSpec],
    mainboard: &[CompiledCardSpec],
) -> DeckAnalyticsSummary {
    let mut land_count = 0usize;
    let mut nonland_count = 0usize;
    let mut mv_sum = 0u64;
    let mut mana_curve = [0u32; 8];
    let mut color_pip_breakdown = BTreeMap::new();
    let mut color_identity_breakdown = BTreeMap::new();
    let mut type_breakdown = BTreeMap::new();
    let mut effect_tag_breakdown = BTreeMap::new();

    for card in commanders.iter().chain(mainboard.iter()) {
        let type_key = format!("{:?}", card.kind);
        *type_breakdown.entry(type_key).or_insert(0) += 1;

        let ci_label = if card.color_identity.is_empty() {
            "C".to_owned()
        } else {
            card.color_identity.to_string()
        };
        *color_identity_breakdown.entry(ci_label).or_insert(0) += 1;

        for &tag in &card.effect_tags {
            *effect_tag_breakdown
                .entry(tag.label().to_owned())
                .or_insert(0) += 1;
        }

        if card.kind == ef_mtg_rules::CardKind::Land {
            land_count += 1;
            continue;
        }

        nonland_count += 1;
        mv_sum = mv_sum.saturating_add(u64::from(card.mana_value));
        let bucket = usize::try_from(card.mana_value.min(7)).unwrap_or(7);
        mana_curve[bucket] = mana_curve[bucket].saturating_add(1);

        for sym in &card.mana_cost.symbols {
            match sym {
                ef_mtg_rules::ManaSymbol::Colored(c) | ef_mtg_rules::ManaSymbol::Phyrexian(c) => {
                    *color_pip_breakdown.entry(c.code().to_string()).or_insert(0) += 1;
                }
                ef_mtg_rules::ManaSymbol::Hybrid(a, b) => {
                    *color_pip_breakdown.entry(a.code().to_string()).or_insert(0) += 1;
                    *color_pip_breakdown.entry(b.code().to_string()).or_insert(0) += 1;
                }
                ef_mtg_rules::ManaSymbol::Generic(_)
                | ef_mtg_rules::ManaSymbol::Colorless
                | ef_mtg_rules::ManaSymbol::VariableX => {}
            }
        }
    }

    let average_mana_value = if nonland_count == 0 {
        0.0
    } else {
        #[allow(clippy::cast_precision_loss)]
        {
            (mv_sum as f64) / (nonland_count as f64)
        }
    };

    DeckAnalyticsSummary {
        total_cards: commanders.len().saturating_add(mainboard.len()),
        land_count,
        nonland_count,
        mana_curve,
        average_mana_value,
        color_pip_breakdown,
        color_identity_breakdown,
        type_breakdown,
        effect_tag_breakdown,
    }
}

fn infer_archetype(analytics: &DeckAnalyticsSummary) -> DeckArchetype {
    let wipes = analytics
        .effect_tag_breakdown
        .get(CardEffectTag::BoardWipe.label())
        .copied()
        .unwrap_or(0);
    let recursion = analytics
        .effect_tag_breakdown
        .get(CardEffectTag::Recursion.label())
        .copied()
        .unwrap_or(0);
    let burn = analytics
        .effect_tag_breakdown
        .get(CardEffectTag::Burn.label())
        .copied()
        .unwrap_or(0);
    if recursion >= 4 {
        DeckArchetype::GraveyardReanimator
    } else if wipes >= 3 {
        DeckArchetype::CedhMidrangeValue
    } else if burn >= 5 {
        DeckArchetype::VoltronCommanderDamage
    } else {
        DeckArchetype::CedhMidrangeValue
    }
}

/// Computes a deterministic FNV-1a 64-bit digest over a compiled deck and its ruleset hash.
#[must_use]
pub fn compute_deck_digest(
    deck_name: &str,
    format_id: FormatId,
    ruleset_hash: u64,
    commanders: &[CompiledCardSpec],
    companions: &[CompiledCardSpec],
    mainboard: &[CompiledCardSpec],
    sideboard: &[CompiledCardSpec],
) -> u64 {
    #[derive(Serialize)]
    struct DigestInput<'a> {
        deck_name: &'a str,
        format: &'a str,
        ruleset_hash: u64,
        commanders: Vec<&'a str>,
        companions: Vec<&'a str>,
        mainboard: Vec<&'a str>,
        sideboard: Vec<&'a str>,
    }

    let mut cmd_names: Vec<&str> = commanders.iter().map(|c| c.name.as_str()).collect();
    cmd_names.sort_unstable();
    let mut comp_names: Vec<&str> = companions.iter().map(|c| c.name.as_str()).collect();
    comp_names.sort_unstable();
    let mut main_names: Vec<&str> = mainboard.iter().map(|c| c.name.as_str()).collect();
    main_names.sort_unstable();
    let mut side_names: Vec<&str> = sideboard.iter().map(|c| c.name.as_str()).collect();
    side_names.sort_unstable();

    let payload = DigestInput {
        deck_name,
        format: format_id.slug(),
        ruleset_hash,
        commanders: cmd_names,
        companions: comp_names,
        mainboard: main_names,
        sideboard: side_names,
    };
    let bytes = serde_json::to_vec(&payload).unwrap_or_default();
    fnv1a_64(&bytes)
}

/// Loads a [`CompiledDeckPayload`] into an existing [`CommanderLiveSession`] seat,
/// replacing that seat's commander(s), library, and opening hand deterministically.
///
/// # Errors
///
/// Returns [`CompilerError::UnknownSessionSeat`] when `seat` is not in the session.
pub fn load_payload_into_session(
    payload: &CompiledDeckPayload,
    session: &mut CommanderLiveSession,
    seat: PlayerId,
    seed: u64,
) -> Result<Vec<ObjectId>, CompilerError> {
    if session.seat_config(seat).is_none() {
        return Err(CompilerError::UnknownSessionSeat { seat: seat.0 });
    }

    let engine = session.engine_mut();

    // Remove existing seat-owned objects from Hand, Library, and Command zones.
    let mut removed_ids = Vec::new();
    for zone in engine.state.game.zones.values_mut() {
        match (zone.kind(), zone.owner()) {
            (ZoneKind::Hand | ZoneKind::Library, Some(owner)) if owner == seat => {
                while let Some(id) = zone.pop_top() {
                    removed_ids.push(id);
                }
            }
            (ZoneKind::Command, None) => {
                let to_remove: Vec<ObjectId> = zone
                    .objects()
                    .iter()
                    .copied()
                    .filter(|id| {
                        engine
                            .state
                            .objects
                            .get(id)
                            .is_some_and(|meta| meta.owner == seat)
                    })
                    .collect();
                for id in to_remove {
                    let _ = zone.remove(id);
                    removed_ids.push(id);
                }
            }
            _ => {}
        }
    }
    for id in &removed_ids {
        let _ = engine.state.objects.remove(id);
        let _ = engine.state.game.permanents.remove(id);
    }
    engine
        .state
        .replacements
        .retain(|eff| !removed_ids.contains(&eff.target));

    let mut next_obj_id = engine
        .state
        .objects
        .keys()
        .map(|id| id.0)
        .max()
        .unwrap_or(0)
        .saturating_add(1)
        .max(engine.state.next_stack_item_id.saturating_add(1));

    let mut commander_ids = Vec::with_capacity(payload.commanders.len());
    for tpl in &payload.commanders {
        let obj_id = ObjectId(next_obj_id);
        next_obj_id = next_obj_id.saturating_add(1);
        let meta = tpl.instantiate(obj_id, seat);
        engine.register_card_in_zone(meta, ZoneKind::Command, None);
        commander_ids.push(obj_id);
    }

    let mut library_metas: Vec<_> = payload
        .main_deck
        .iter()
        .map(|tpl| {
            let obj_id = ObjectId(next_obj_id);
            next_obj_id = next_obj_id.saturating_add(1);
            tpl.instantiate(obj_id, seat)
        })
        .collect();
    shuffle_deterministic(&mut library_metas, seed);

    for meta in library_metas {
        engine.register_card_in_zone(meta, ZoneKind::Library, Some(seat));
    }

    // Draw opening hand matching CommanderLiveSession startup behavior.
    let draw_count = OPENING_HAND_SIZE.min(payload.main_deck.len());
    let mut drawn_ids = Vec::with_capacity(draw_count);
    if let Some(lib) = engine
        .state
        .game
        .zones
        .values_mut()
        .find(|z| z.kind() == ZoneKind::Library && z.owner() == Some(seat))
    {
        for _ in 0..draw_count {
            if let Some(id) = lib.pop_top() {
                drawn_ids.push(id);
            }
        }
    }
    if let Some(hand) = engine
        .state
        .game
        .zones
        .values_mut()
        .find(|z| z.kind() == ZoneKind::Hand && z.owner() == Some(seat))
    {
        for id in drawn_ids {
            hand.push_top(id);
        }
    }

    Ok(commander_ids)
}

fn shuffle_deterministic<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    for i in (1..items.len()).rev() {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^= z >> 31;
        let j = (z as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Runs a deterministic end-to-end showcase of the resolver, compiler, typo engine,
/// and Rule-0 unban override for CLI and MCP integration.
#[must_use]
pub fn showcase_deck_compiler() -> DeckCompilerShowcase {
    let resolver = CardCatalogResolver::default_offline();
    let sample_text = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Rhystic Study
1 Swords to Plowshares
1 Path to Exile
1 Counterspell
1 Cyclonic Rift
1 Cultivate
1 Kodama's Reach
1 Beast Within
1 Lightning Greaves
1 Swiftfoot Boots
1 Demonic Tutor
1 Vampiric Tutor
1 Wrath of God
1 Smothering Tithe
1 Mystic Remora
1 Sylvan Library
1 Nature's Lore
1 Three Visits
1 Farseek
1 Rampant Growth
1 Assassin's Trophy
1 Anguished Unmaking
1 Dovin's Veto
1 Swan Song
1 Fierce Guardianship
1 Brainstorm
1 Ponder
1 Esper Sentinel
1 Birds of Paradise
1 Llanowar Elves
1 Eternal Witness
1 Baleful Strix
1 Hallowed Fountain
1 Watery Grave
1 Temple Garden
1 Godless Shrine
1 Overgrown Tomb
1 Breeding Pool
1 Flooded Strand
1 Polluted Delta
1 Windswept Heath
1 Marsh Flats
1 Verdant Catacombs
1 Misty Rainforest
1 Spara's Headquarters
1 Raffine's Tower
1 Indatha Triome
1 Zagoth Triome
14 Plains
12 Island
11 Swamp
11 Forest
";
    let input = parse_basic_lines("Atraxa Midrange Showcase", sample_text)
        .expect("showcase deck text must parse");
    let compiled = compile_commander_deck(&input, &resolver, &CompilerOptions::default())
        .expect("showcase deck must compile legally");

    let typo_sample_suggestions = resolver.did_you_mean("Rhystik Stdy", 3);

    // Quick Rule-0 check proving banned card unlock works cleanly.
    let mut rule0_input = input;
    if let Some(last) = rule0_input.mainboard.last_mut()
        && last.quantity > 1
    {
        last.quantity -= 1;
    } else {
        rule0_input.mainboard.pop();
    }
    rule0_input
        .mainboard
        .push(DeckCardInput::new(1, "Mana Crypt"));
    let mut ov = LobbyRulesetOverride::default();
    ov.unbanned_cards.insert("Mana Crypt".to_owned());
    rule0_input.ruleset_override = Some(ov);
    let rule0_compiled =
        compile_commander_deck(&rule0_input, &resolver, &CompilerOptions::default())
            .expect("rule-0 deck must compile");

    let total_cards = compiled.total_cards();
    DeckCompilerShowcase {
        catalog_size: resolver.len(),
        staple_count: resolver.staple_count(),
        deck_name: compiled.deck_name,
        total_cards,
        color_identity: compiled.color_identity.to_string(),
        is_legal: compiled.legality.is_legal,
        average_mana_value: compiled.analytics.average_mana_value,
        digest: compiled.digest,
        typo_sample_suggestions,
        rule0_unbanned_hits: rule0_compiled.legality.rule0_unbanned_hits,
    }
}

/// Returns [`showcase_deck_compiler`] serialized as pretty JSON.
#[must_use]
pub fn showcase_deck_compiler_json() -> String {
    serde_json::to_string_pretty(&showcase_deck_compiler()).unwrap_or_else(|_| "{}".to_owned())
}

/// Helper summarizing color production across a compiled deck (for tests & HUD).
#[must_use]
pub fn mana_source_colors(deck: &CompiledPlayableDeck) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for card in deck.commanders.iter().chain(deck.mainboard.iter()) {
        for &c in &card.mana_production {
            let key = match c {
                Color::White => "W",
                Color::Blue => "U",
                Color::Black => "B",
                Color::Red => "R",
                Color::Green => "G",
            };
            *counts.entry(key.to_owned()).or_insert(0) += 1;
        }
    }
    counts
}
