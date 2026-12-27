//! Integration tests for `ef-mtg-corpus-verifier` and `ef-corpus-cli`.

use std::process::Command;

use ef_decklist_import::{CommanderPairingVerdict, UniversalDeckFormat};
use ef_mtg_corpus_verifier::{
    CommanderArchetype, CorpusFormat, CoverageMatrix, MechanicBucket, PermutationMatrix,
    RedactedDeckView, build_coverage_matrix, builtin_corpus_fixtures, run_permutation_matrix,
    run_verification, sha256_hex,
};
use ef_mtg_deckbuilder::{DeckEntry, DeckList, DecklistVisibility};

#[test]
fn sha256_matches_standard_fips_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn all_builtin_fixtures_verify_cleanly() {
    let report = run_verification(None);
    if !report.all_passed {
        for r in &report.results {
            if !r.passed {
                eprintln!("FAIL {}: {:?}", r.id, r.failures);
            }
        }
    }
    assert!(
        report.all_passed,
        "expected all fixtures to pass, got {} failures out of {}",
        report.failed_fixtures, report.total_fixtures
    );
    assert_eq!(report.failed_fixtures, 0);
    assert_eq!(report.coverage.positive_fixtures_count, 13);
    assert_eq!(report.coverage.negative_fixtures_count, 10);
}

#[test]
fn commander_ten_archetypes_and_deck_counts_pass() {
    let report = run_verification(Some(CorpusFormat::Commander));
    assert!(report.all_passed, "commander fixtures failed");

    for arch in CommanderArchetype::ALL {
        assert!(
            report.coverage.archetypes_covered.contains(arch.as_str()),
            "missing commander archetype {}",
            arch.as_str()
        );
    }

    let positives: Vec<_> = report.results.iter().filter(|r| !r.is_negative).collect();
    assert_eq!(positives.len(), 10);
    for res in positives {
        assert_eq!(
            res.commander_count + res.mainboard_count,
            100,
            "commander deck {} must have exactly 100 playable cards",
            res.id
        );
        assert_eq!(res.import_warnings, 0, "warnings in {}", res.id);
    }

    let partner = report
        .results
        .iter()
        .find(|r| r.id == "cmd-partner-pairing")
        .expect("partner fixture");
    assert_eq!(
        partner.pairing_verdict,
        Some(CommanderPairingVerdict::ValidPartnerPair)
    );

    let bg = report
        .results
        .iter()
        .find(|r| r.id == "cmd-choose-a-background")
        .expect("background fixture");
    assert_eq!(
        bg.pairing_verdict,
        Some(CommanderPairingVerdict::ValidBackgroundPair)
    );

    let doc = report
        .results
        .iter()
        .find(|r| r.id == "cmd-doctors-companion")
        .expect("doctor fixture");
    assert_eq!(
        doc.pairing_verdict,
        Some(CommanderPairingVerdict::ValidDoctorsCompanionPair)
    );
}

#[test]
fn coverage_matrix_hits_required_formats_and_mechanics() {
    let matrix = build_coverage_matrix(None);
    assert!(
        matrix.unique_card_count >= 75,
        "expected >= 75 unique cards, got {}",
        matrix.unique_card_count
    );

    for fmt in CorpusFormat::ALL {
        assert!(
            matrix.formats_covered.contains_key(fmt.slug()),
            "missing format {}",
            fmt.slug()
        );
    }

    for importer in [
        UniversalDeckFormat::MtgaText,
        UniversalDeckFormat::MoxfieldText,
        UniversalDeckFormat::ArchidektText,
        UniversalDeckFormat::MtggoldfishText,
        UniversalDeckFormat::EdhrecText,
        UniversalDeckFormat::TappedOutText,
        UniversalDeckFormat::MtgoText,
    ] {
        assert!(
            matrix
                .importer_formats_covered
                .contains_key(importer.as_str()),
            "missing importer format {}",
            importer.as_str()
        );
    }

    for bucket in [
        MechanicBucket::CommanderSolo,
        MechanicBucket::CommanderPartner,
        MechanicBucket::CommanderChooseABackground,
        MechanicBucket::CommanderDoctorsCompanion,
        MechanicBucket::DualFacedSplitSaga,
        MechanicBucket::FoilMarker,
        MechanicBucket::EtchedMarker,
        MechanicBucket::Sideboard,
        MechanicBucket::Companion,
        MechanicBucket::ColorIdentityUnion,
        MechanicBucket::StandardBanlistViolation,
        MechanicBucket::HouseBanOverride,
        MechanicBucket::PauperRarityGate,
        MechanicBucket::StarterAnteBlocked,
    ] {
        assert!(
            matrix
                .mechanic_buckets
                .get(bucket.as_str())
                .copied()
                .unwrap_or(0)
                > 0,
            "mechanic bucket {} was never hit",
            bucket.as_str()
        );
    }

    // Coverage digest must be deterministic across invocations.
    let again = build_coverage_matrix(None);
    assert_eq!(matrix.fnv1a_digest, again.fnv1a_digest);
    assert_eq!(matrix.sha256_digest, again.sha256_digest);
    assert_eq!(matrix.sha256_digest.len(), 64);
}

#[test]
fn negative_fixtures_fail_closed() {
    let report = run_verification(None);
    let negatives: Vec<_> = report.results.iter().filter(|r| r.is_negative).collect();
    assert!(negatives.len() >= 9);
    for neg in negatives {
        assert!(
            neg.passed,
            "negative fixture {} did not fail closed as expected: {:?}",
            neg.id, neg.failures
        );
    }
    let fixtures = builtin_corpus_fixtures();
    assert_eq!(fixtures.len(), report.total_fixtures);
}

#[test]
fn permutation_matrix_is_deterministic_and_leak_free() {
    let first = run_permutation_matrix(None);
    let second = run_permutation_matrix(None);

    assert!(first.all_invariants_passed);
    assert_eq!(first.hidden_zone_leaks, 0);
    assert_eq!(first.color_identity_failures, 0);
    assert_eq!(first.pod_rotations.len(), 24);
    assert_eq!(first.pairwise_matchups.len(), 60);
    assert_eq!(first.total_permutations, 84);
    assert_eq!(first.fnv1a_digest, second.fnv1a_digest);
    assert_eq!(first.sha256_digest, second.sha256_digest);
    assert_eq!(first, second);

    // Closed visibility projection strictly redacts private zones.
    let mut secret_deck = DeckList::new();
    secret_deck.name = Some("Secret Combo".to_owned());
    secret_deck.deck.push(DeckEntry::new(1, "Sol Ring"));
    secret_deck.sideboard.push(DeckEntry::new(1, "Dispel"));
    secret_deck
        .companion
        .push(DeckEntry::new(1, "Zirda, the Dawnwaker"));

    let closed_view = RedactedDeckView::project(
        0,
        CorpusFormat::Commander,
        DecklistVisibility::Closed,
        true,
        &secret_deck,
    );
    assert!(closed_view.check_no_leak());
    assert!(closed_view.deck_name_exposed.is_none());
    assert!(closed_view.mainboard_exposed.is_empty());
    assert!(closed_view.sideboard_exposed.is_empty());
    assert!(closed_view.companion_exposed.is_empty());

    let open_view = RedactedDeckView::project(
        0,
        CorpusFormat::Commander,
        DecklistVisibility::Open,
        true,
        &secret_deck,
    );
    assert!(open_view.check_no_leak());
    assert!(open_view.library_order_hidden);
    assert_eq!(open_view.deck_name_exposed.as_deref(), Some("Secret Combo"));
}

#[test]
fn cli_subcommands_and_json_roundtrip() {
    let bin = env!("CARGO_BIN_EXE_ef-corpus-cli");

    let list_out = Command::new(bin)
        .args(["list", "--format", "commander", "--json"])
        .output()
        .expect("run list");
    assert!(list_out.status.success());
    let list_json: serde_json::Value =
        serde_json::from_slice(&list_out.stdout).expect("parse list json");
    assert!(list_json.as_array().is_some_and(|a| a.len() >= 10));

    let verify_out = Command::new(bin)
        .args(["verify", "--json"])
        .output()
        .expect("run verify");
    assert!(
        verify_out.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&verify_out.stderr)
    );
    let verify_json: serde_json::Value =
        serde_json::from_slice(&verify_out.stdout).expect("parse verify json");
    assert_eq!(verify_json["all_passed"], true);

    let cov_out = Command::new(bin)
        .args(["coverage", "--json"])
        .output()
        .expect("run coverage");
    assert!(cov_out.status.success());
    let cov: CoverageMatrix = serde_json::from_slice(&cov_out.stdout).expect("parse coverage json");
    assert!(cov.unique_card_count >= 75);

    let perm_out = Command::new(bin)
        .args(["permutations", "--json"])
        .output()
        .expect("run permutations");
    assert!(perm_out.status.success());
    let perm: PermutationMatrix =
        serde_json::from_slice(&perm_out.stdout).expect("parse permutations json");
    assert!(perm.all_invariants_passed);

    // Invalid format flag must fail closed with non-zero exit status.
    let bad_out = Command::new(bin)
        .args(["verify", "--format", "not-a-format"])
        .output()
        .expect("run bad format");
    assert!(!bad_out.status.success());
}
