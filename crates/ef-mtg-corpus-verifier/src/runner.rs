//! End-to-end corpus verification runner integrating `ef-decklist-import`,
//! `ef-mtg-deckbuilder` Rule-0 validation, and `ef-format-ruleset-engine`.

use ef_decklist_import::{
    CommanderPairingVerdict, ImportError, UniversalDeckFormat, import_universal_decklist,
};
use ef_format_ruleset_engine::{
    CardIssue, DeckIssue, EffectiveRuleset, builtin_ruleset, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{
    DeckList, DecklistVisibility, Rule0DiagnosticCode, Rule0DiagnosticSeverity,
    validate_deck_with_rule0,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::corpus::{
    CorpusFixture, CorpusFormat, NegativeExpectation, builtin_corpus_fixtures, corpus_card_catalog,
};
use crate::coverage::{CoverageMatrix, MechanicBucket};
use crate::permutations::{PermutationMatrix, evaluate_permutation_matrix, to_deckbuilder_list};

/// Typed errors emitted by the corpus verifier harness.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CorpusError {
    #[error("unknown format '{0}' (expected: commander, standard, modern, pauper)")]
    UnknownFormat(String),
    #[error("corpus verification failed: {failed} of {total} fixture(s) failed invariants")]
    InvariantFailure { failed: usize, total: usize },
    #[error("serialization error: {0}")]
    Serialization(String),
}

/// Compact summary row returned by the `list` subcommand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureSummary {
    pub id: String,
    pub title: String,
    pub format: CorpusFormat,
    pub archetype: Option<String>,
    pub importer_format: UniversalDeckFormat,
    pub is_negative: bool,
    pub expected_cards: usize,
}

/// Verification outcome for a single corpus fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixtureVerificationResult {
    pub id: String,
    pub format: CorpusFormat,
    pub importer_format: UniversalDeckFormat,
    pub detected_format: Option<UniversalDeckFormat>,
    pub detected_confidence: u8,
    pub is_negative: bool,
    pub passed: bool,
    pub deck_digest: u64,
    pub ruleset_hash: u64,
    pub commander_count: usize,
    pub mainboard_count: usize,
    pub sideboard_count: usize,
    pub companion_count: usize,
    pub pairing_verdict: Option<CommanderPairingVerdict>,
    pub rule0_errors: usize,
    pub rule0_warnings: usize,
    pub import_warnings: usize,
    pub failures: Vec<String>,
}

/// Aggregate corpus verification report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusVerificationReport {
    pub total_fixtures: usize,
    pub passed_fixtures: usize,
    pub failed_fixtures: usize,
    pub all_passed: bool,
    pub results: Vec<FixtureVerificationResult>,
    pub coverage: CoverageMatrix,
}

fn select_fixtures(format_filter: Option<CorpusFormat>) -> Vec<CorpusFixture> {
    builtin_corpus_fixtures()
        .into_iter()
        .filter(|f| format_filter.is_none_or(|fmt| f.format == fmt))
        .collect()
}

/// Returns compact fixture summaries optionally filtered by MTG format.
#[must_use]
pub fn list_fixture_summaries(format_filter: Option<CorpusFormat>) -> Vec<FixtureSummary> {
    select_fixtures(format_filter)
        .into_iter()
        .map(|f| FixtureSummary {
            id: f.id.clone(),
            title: f.title.clone(),
            format: f.format,
            archetype: f.archetype.map(|a| a.as_str().to_owned()),
            importer_format: f.importer_format,
            is_negative: f.is_negative(),
            expected_cards: f
                .expected_commanders
                .saturating_add(f.expected_mainboard)
                .saturating_add(f.expected_sideboard)
                .saturating_add(f.expected_companions),
        })
        .collect()
}

/// Runs full import, slot detection, Rule-0, and ruleset verification across matching fixtures.
#[must_use]
pub fn run_verification(format_filter: Option<CorpusFormat>) -> CorpusVerificationReport {
    let fixtures = select_fixtures(format_filter);
    let catalog = corpus_card_catalog();
    let mut coverage = CoverageMatrix::empty();
    let mut results = Vec::with_capacity(fixtures.len());
    let mut fixture_digests = Vec::with_capacity(fixtures.len());

    for fixture in &fixtures {
        let res = verify_single_fixture(fixture, &catalog, &mut coverage);
        fixture_digests.push((res.id.clone(), res.deck_digest));
        results.push(res);
    }

    coverage.finalize(&fixture_digests);
    let passed_fixtures = results.iter().filter(|r| r.passed).count();
    let failed_fixtures = results.len().saturating_sub(passed_fixtures);

    CorpusVerificationReport {
        total_fixtures: results.len(),
        passed_fixtures,
        failed_fixtures,
        all_passed: failed_fixtures == 0 && !results.is_empty(),
        results,
        coverage,
    }
}

/// Computes only the coverage matrix for matching fixtures.
#[must_use]
pub fn build_coverage_matrix(format_filter: Option<CorpusFormat>) -> CoverageMatrix {
    run_verification(format_filter).coverage
}

/// Parses valid fixtures and executes the deterministic permutation matrix.
#[must_use]
pub fn run_permutation_matrix(format_filter: Option<CorpusFormat>) -> PermutationMatrix {
    let fixtures = select_fixtures(format_filter);
    let catalog = corpus_card_catalog();
    let mut parsed: Vec<(&CorpusFixture, DeckList)> = Vec::new();
    for fixture in &fixtures {
        if fixture.is_negative() {
            continue;
        }
        let hint = if fixture.expect_auto_detect {
            None
        } else {
            Some(fixture.importer_format)
        };
        if let Ok(imported) = import_universal_decklist(&fixture.raw_text, hint) {
            parsed.push((fixture, to_deckbuilder_list(&imported.deck)));
        }
    }
    evaluate_permutation_matrix(&parsed, &catalog)
}

fn verify_single_fixture(
    fixture: &CorpusFixture,
    catalog: &ef_mtg_deckbuilder::CardCatalogSnapshot,
    coverage: &mut CoverageMatrix,
) -> FixtureVerificationResult {
    let mut failures = Vec::new();

    let fmt_entry = coverage
        .formats_covered
        .entry(fixture.format.slug().to_owned())
        .or_insert(0);
    *fmt_entry = fmt_entry.saturating_add(1);
    let imp_entry = coverage
        .importer_formats_covered
        .entry(fixture.importer_format.as_str().to_owned())
        .or_insert(0);
    *imp_entry = imp_entry.saturating_add(1);
    if let Some(arch) = fixture.archetype {
        coverage.archetypes_covered.insert(arch.as_str().to_owned());
    }
    if fixture.is_negative() {
        coverage.negative_fixtures_count = coverage.negative_fixtures_count.saturating_add(1);
    } else {
        coverage.positive_fixtures_count = coverage.positive_fixtures_count.saturating_add(1);
    }

    let hint = if fixture.expect_auto_detect {
        None
    } else {
        Some(fixture.importer_format)
    };
    let import_res = import_universal_decklist(&fixture.raw_text, hint);

    // Handle EmptyInput negative case explicitly.
    if fixture.negative_expectation == Some(NegativeExpectation::EmptyInput) {
        let passed = matches!(import_res, Err(ImportError::EmptyInput));
        if !passed {
            failures.push("expected ImportError::EmptyInput".to_owned());
        }
        return FixtureVerificationResult {
            id: fixture.id.clone(),
            format: fixture.format,
            importer_format: fixture.importer_format,
            detected_format: None,
            detected_confidence: 0,
            is_negative: true,
            passed,
            deck_digest: 0,
            ruleset_hash: 0,
            commander_count: 0,
            mainboard_count: 0,
            sideboard_count: 0,
            companion_count: 0,
            pairing_verdict: None,
            rule0_errors: 0,
            rule0_warnings: 0,
            import_warnings: 0,
            failures,
        };
    }

    let imported = match import_res {
        Ok(val) => val,
        Err(err) => {
            failures.push(format!("unexpected import error: {err}"));
            return FixtureVerificationResult {
                id: fixture.id.clone(),
                format: fixture.format,
                importer_format: fixture.importer_format,
                detected_format: None,
                detected_confidence: 0,
                is_negative: fixture.is_negative(),
                passed: false,
                deck_digest: 0,
                ruleset_hash: 0,
                commander_count: 0,
                mainboard_count: 0,
                sideboard_count: 0,
                companion_count: 0,
                pairing_verdict: None,
                rule0_errors: 0,
                rule0_warnings: 0,
                import_warnings: 0,
                failures,
            };
        }
    };

    if fixture.expect_auto_detect && imported.format != fixture.importer_format {
        failures.push(format!(
            "auto-detect mismatch: expected {}, got {}",
            fixture.importer_format, imported.format
        ));
    }

    let cmd_count = usize::try_from(
        imported
            .deck
            .section_count(ef_decklist_import::DeckSection::Commander),
    )
    .unwrap_or(usize::MAX);
    let main_count = usize::try_from(
        imported
            .deck
            .section_count(ef_decklist_import::DeckSection::Mainboard),
    )
    .unwrap_or(usize::MAX);
    let side_count = usize::try_from(
        imported
            .deck
            .section_count(ef_decklist_import::DeckSection::Sideboard),
    )
    .unwrap_or(usize::MAX);
    let comp_count = usize::try_from(
        imported
            .deck
            .section_count(ef_decklist_import::DeckSection::Companion),
    )
    .unwrap_or(usize::MAX);

    if cmd_count != fixture.expected_commanders {
        failures.push(format!(
            "commander count mismatch: expected {}, got {cmd_count}",
            fixture.expected_commanders
        ));
    }
    if main_count != fixture.expected_mainboard {
        failures.push(format!(
            "mainboard count mismatch: expected {}, got {main_count}",
            fixture.expected_mainboard
        ));
    }
    if side_count != fixture.expected_sideboard {
        failures.push(format!(
            "sideboard count mismatch: expected {}, got {side_count}",
            fixture.expected_sideboard
        ));
    }
    if comp_count != fixture.expected_companions {
        failures.push(format!(
            "companion count mismatch: expected {}, got {comp_count}",
            fixture.expected_companions
        ));
    }

    // Track mechanic coverage from parsed entries and slots.
    let all_entries = imported
        .deck
        .commanders
        .iter()
        .chain(&imported.deck.companions)
        .chain(&imported.deck.mainboard)
        .chain(&imported.deck.sideboard);

    let mut saw_dfc_split = false;
    let mut saw_foil = false;
    let mut saw_etched = false;
    for entry in all_entries {
        if !fixture.is_negative() {
            coverage.unique_cards.insert(entry.normalized_name.clone());
        }
        if entry.normalized_name.contains(" // ")
            || entry
                .normalized_name
                .eq_ignore_ascii_case("The Eldest Reborn")
        {
            saw_dfc_split = true;
        }
        if entry.foil {
            saw_foil = true;
        }
        if entry.etched {
            saw_etched = true;
        }
    }
    if saw_dfc_split {
        coverage.record_bucket(MechanicBucket::DualFacedSplitSaga);
    }
    if saw_foil {
        coverage.record_bucket(MechanicBucket::FoilMarker);
    }
    if saw_etched {
        coverage.record_bucket(MechanicBucket::EtchedMarker);
    }
    if side_count > 0 {
        coverage.record_bucket(MechanicBucket::Sideboard);
    }
    if comp_count > 0 {
        coverage.record_bucket(MechanicBucket::Companion);
    }

    match &imported.slots.pairing_verdict {
        CommanderPairingVerdict::Solo => coverage.record_bucket(MechanicBucket::CommanderSolo),
        CommanderPairingVerdict::ValidPartnerPair
        | CommanderPairingVerdict::ValidPartnerWithPair => {
            coverage.record_bucket(MechanicBucket::CommanderPartner);
            coverage.record_bucket(MechanicBucket::ColorIdentityUnion);
        }
        CommanderPairingVerdict::ValidBackgroundPair => {
            coverage.record_bucket(MechanicBucket::CommanderChooseABackground);
            coverage.record_bucket(MechanicBucket::ColorIdentityUnion);
        }
        CommanderPairingVerdict::ValidDoctorsCompanionPair => {
            coverage.record_bucket(MechanicBucket::CommanderDoctorsCompanion);
            coverage.record_bucket(MechanicBucket::ColorIdentityUnion);
        }
        _ => {}
    }

    let base_ruleset = builtin_ruleset(fixture.format.to_format_id());
    let effective_ruleset = EffectiveRuleset::from_base(base_ruleset.clone());
    let deck = to_deckbuilder_list(&imported.deck);
    let rule0_cfg = fixture
        .rule0_template
        .to_rule0_config(&base_ruleset.banned_cards);
    let rule0_report =
        validate_deck_with_rule0(&deck, fixture.format.to_deck_format(), catalog, &rule0_cfg);
    let ruleset_report = validate_deck_against_ruleset(&deck, &effective_ruleset, catalog);

    if rule0_cfg.banlist.disable_banlist {
        coverage.record_bucket(MechanicBucket::BanlistDisabled);
    }

    if let Some(neg) = fixture.negative_expectation {
        let matched = match neg {
            NegativeExpectation::EmptyInput => false,
            NegativeExpectation::StandardBanlistViolation => {
                let r0_hit = rule0_report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == Rule0DiagnosticCode::StandardBanlistViolation);
                let rs_hit = ruleset_report
                    .card_issues
                    .iter()
                    .any(|i| matches!(i, CardIssue::Banned { .. }));
                if r0_hit || rs_hit {
                    coverage.record_bucket(MechanicBucket::StandardBanlistViolation);
                }
                r0_hit && rs_hit
            }
            NegativeExpectation::HouseBanOverridesUnban => {
                let warn_hit = rule0_report.diagnostics.iter().any(|d| {
                    d.code == Rule0DiagnosticCode::HouseBanOverridesUnban
                        && d.severity == Rule0DiagnosticSeverity::Warning
                });
                let err_hit = rule0_report.diagnostics.iter().any(|d| {
                    d.code == Rule0DiagnosticCode::HouseBannedCardViolation
                        && d.severity == Rule0DiagnosticSeverity::Error
                });
                if warn_hit && err_hit {
                    coverage.record_bucket(MechanicBucket::HouseBanOverride);
                }
                warn_hit && err_hit && !rule0_report.is_legal
            }
            NegativeExpectation::ColorIdentityViolation => ruleset_report
                .card_issues
                .iter()
                .any(|i| matches!(i, CardIssue::ColorIdentityViolation { .. })),
            NegativeExpectation::IncompatiblePairing => {
                matches!(
                    imported.slots.pairing_verdict,
                    CommanderPairingVerdict::IncompatiblePair { .. }
                ) && rule0_report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == Rule0DiagnosticCode::IncompatibleMultiCommanders)
            }
            NegativeExpectation::DeckSizeViolation => ruleset_report
                .deck_issues
                .iter()
                .any(|i| matches!(i, DeckIssue::DeckSizeTooSmall { .. })),
            NegativeExpectation::CopyLimitViolation => ruleset_report
                .card_issues
                .iter()
                .any(|i| matches!(i, CardIssue::CopyLimitExceeded { .. })),
            NegativeExpectation::RarityDisallowed => {
                let hit = ruleset_report
                    .card_issues
                    .iter()
                    .any(|i| matches!(i, CardIssue::RarityDisallowed { .. }));
                if hit {
                    coverage.record_bucket(MechanicBucket::PauperRarityGate);
                }
                hit
            }
            NegativeExpectation::StarterAnteBlocked => {
                let hit = rule0_report
                    .diagnostics
                    .iter()
                    .any(|d| d.code == Rule0DiagnosticCode::SoulboundStarterStakeBlocked);
                if hit {
                    coverage.record_bucket(MechanicBucket::StarterAnteBlocked);
                }
                hit
            }
        };
        if !matched {
            failures.push(format!("negative expectation {neg:?} was not triggered"));
        }
    } else {
        if !imported.deck.warnings.is_empty() {
            failures.push(format!(
                "unexpected import warning(s): {}",
                imported
                    .deck
                    .warnings
                    .iter()
                    .map(|w| w.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; ")
            ));
        }
        if let Some(expected_pairing) = &fixture.expected_pairing
            && &imported.slots.pairing_verdict != expected_pairing
        {
            failures.push(format!(
                "pairing mismatch: expected {expected_pairing:?}, got {:?}",
                imported.slots.pairing_verdict
            ));
        }
        if !rule0_report.is_legal {
            for diag in &rule0_report.diagnostics {
                if diag.severity == Rule0DiagnosticSeverity::Error {
                    failures.push(format!("rule0 error: {}", diag.message));
                }
            }
        }
        // Check ruleset report: allow only IncompatibleCommanders/IneligibleCommander
        // when Rule-0 already cleared a valid Background or Doctor's Companion pair.
        let rule0_cleared_multi_pair = matches!(
            imported.slots.pairing_verdict,
            CommanderPairingVerdict::ValidBackgroundPair
                | CommanderPairingVerdict::ValidDoctorsCompanionPair
        ) && rule0_report.is_legal;

        for issue in &ruleset_report.deck_issues {
            if rule0_cleared_multi_pair
                && matches!(
                    issue,
                    DeckIssue::IncompatibleCommanders { .. }
                        | DeckIssue::IneligibleCommander { .. }
                )
            {
                continue;
            }
            failures.push(format!("ruleset deck issue: {issue:?}"));
        }
        for issue in &ruleset_report.card_issues {
            failures.push(format!("ruleset card issue: {issue:?}"));
        }
        if fixture.rule0_template.decklist_visibility != DecklistVisibility::Closed {
            failures.push("positive fixture default visibility should remain Closed".to_owned());
        }
    }

    FixtureVerificationResult {
        id: fixture.id.clone(),
        format: fixture.format,
        importer_format: fixture.importer_format,
        detected_format: Some(imported.format),
        detected_confidence: imported.confidence,
        is_negative: fixture.is_negative(),
        passed: failures.is_empty(),
        deck_digest: imported.deck.digest,
        ruleset_hash: effective_ruleset.effective_ruleset_hash,
        commander_count: cmd_count,
        mainboard_count: main_count,
        sideboard_count: side_count,
        companion_count: comp_count,
        pairing_verdict: (fixture.format == CorpusFormat::Commander)
            .then(|| imported.slots.pairing_verdict.clone()),
        rule0_errors: rule0_report.error_count,
        rule0_warnings: rule0_report.warning_count,
        import_warnings: imported.deck.warnings.len(),
        failures,
    }
}
