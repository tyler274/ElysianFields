//! Integration tests for `ef-live-release-gate`.

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, ReleaseBlockerKind, ReleaseDecision, ReleaseGateThresholds,
    VoiceAssetRecord, VoiceDistributionMode, VoiceSourceKind, canonical_release_gate_input,
    evaluate_release_gate, run_live_release_gate_showcase, run_live_release_gate_showcase_json,
};
use ef_release_packager::{ArtifactKind, BundleManifest, Platform, SbomComponent, sha256_hex};

#[test]
fn approved_baseline_showcase_passes_all_domains() {
    let scorecard = run_live_release_gate_showcase();
    assert_eq!(scorecard.decision, ReleaseDecision::Approved);
    assert!(scorecard.decision.is_approved());
    assert!(scorecard.decision.blockers().is_empty());
    assert_eq!(scorecard.domains.len(), 5);
    assert!(scorecard.domains.iter().all(|d| d.passed));
    assert_eq!(scorecard.packaging_report.verified_platform_count, 4);
    assert_eq!(scorecard.packaging_report.sbom_spec_version, "1.5");
    assert!(scorecard.packaging_report.nist_sha256_vectors_ok);
    assert!(scorecard.voice_report.passed);
    assert_eq!(scorecard.voice_report.cloned_shipped_in_bundle_count, 0);
    assert!(scorecard.verify_digest());
    assert!(scorecard.clone().require_approved().is_ok());
}

#[test]
fn showcase_json_is_byte_for_byte_deterministic() {
    let json_a = run_live_release_gate_showcase_json();
    let json_b = run_live_release_gate_showcase_json();
    assert_eq!(json_a, json_b);
    let parsed: serde_json::Value = serde_json::from_str(&json_a).expect("valid JSON");
    assert_eq!(parsed["decision"]["status"], "approved");
    assert_eq!(parsed["signature"]["algorithm"], "sha256+fnv1a64");
    assert_eq!(
        parsed["signature"]["payload_fnv1a64_hex"]
            .as_str()
            .expect("hex")
            .len(),
        16
    );
    assert_eq!(
        parsed["signature"]["payload_sha256_hex"]
            .as_str()
            .expect("sha256")
            .len(),
        64
    );
}

#[test]
fn digest_replay_rejects_tampered_scorecard() {
    let mut scorecard = run_live_release_gate_showcase();
    assert!(scorecard.verify_digest());

    scorecard.monotonic_counts.pillars += 1;
    assert!(!scorecard.verify_digest());

    let mut scorecard2 = run_live_release_gate_showcase();
    scorecard2.signature.payload_fnv1a64_hex = "0000000000000000".to_owned();
    assert!(!scorecard2.verify_digest());
}

#[test]
fn invalid_release_version_blocks_fail_closed() {
    let mut input = canonical_release_gate_input();
    input.release_version = "../0.1.0".to_owned();
    let scorecard = evaluate_release_gate(&input);
    assert!(!scorecard.decision.is_approved());
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::InvalidReleaseVersion)
    );
}

#[test]
fn pillar_count_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.monotonic_counts.pillars = 38;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::PillarCountRegression)
    );
    assert!(scorecard.require_approved().is_err());
}

#[test]
fn mcp_tool_count_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.monotonic_counts.mcp_tools = 157;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::McpToolCountRegression)
    );
}

#[test]
fn ci_gate_count_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.monotonic_counts.ci_gates = 136;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CiGateCountRegression)
    );
}

#[test]
fn custom_elevated_thresholds_block_baseline() {
    let mut input = canonical_release_gate_input();
    input.thresholds = ReleaseGateThresholds {
        min_pillars: 40,
        min_mcp_tools: 162,
        min_ci_gates: 141,
        ..ReleaseGateThresholds::default()
    };
    let scorecard = evaluate_release_gate(&input);
    let kinds: Vec<ReleaseBlockerKind> = scorecard
        .decision
        .blockers()
        .iter()
        .map(|b| b.kind)
        .collect();
    assert!(kinds.contains(&ReleaseBlockerKind::PillarCountRegression));
    assert!(kinds.contains(&ReleaseBlockerKind::McpToolCountRegression));
    assert!(kinds.contains(&ReleaseBlockerKind::CiGateCountRegression));
}

#[test]
fn kani_floor_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.formal_proofs.kani_harnesses = 37;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::FormalProofFloorRegression
                && b.id == "kani_floor")
    );
}

#[test]
fn verus_floor_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.formal_proofs.verus_proof_fns = 75;
    let scorecard = evaluate_release_gate(&input);
    assert!(scorecard.decision.blockers().iter().any(|b| {
        b.kind == ReleaseBlockerKind::FormalProofFloorRegression && b.id == "verus_floor"
    }));
}

#[test]
fn lean_floor_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.formal_proofs.lean_theorems = 122;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::FormalProofFloorRegression
                && b.id == "lean_floor")
    );
}

#[test]
fn loom_floor_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.formal_proofs.loom_models = 14;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::FormalProofFloorRegression
                && b.id == "loom_floor")
    );
}

#[test]
fn formal_proof_escape_blocks() {
    let mut input = canonical_release_gate_input();
    input.formal_proofs.escapes = 1;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::FormalProofEscape)
    );
}

#[test]
fn corpus_unique_card_coverage_gap_blocks() {
    let mut input = canonical_release_gate_input();
    input.corpus.total_unique_cards_covered = 27_999;
    input.corpus.unique_coverage_bps = 9_999;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CorpusCoverageGap)
    );
}

#[test]
fn corpus_pairwise_and_permutation_gap_blocks() {
    let mut input = canonical_release_gate_input();
    input.corpus.pairwise_pairs_covered = 363;
    input.corpus.pairwise_coverage_bps = 9_972;
    input.corpus.permutation_pass_bps = 9_999;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CorpusPairwiseGap)
    );
}

#[test]
fn corpus_uncovered_outlier_blocks() {
    let mut input = canonical_release_gate_input();
    input.corpus.uncovered_outliers = 1;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CorpusOutlierDetected)
    );
}

#[test]
fn corpus_legality_violation_blocks() {
    let mut input = canonical_release_gate_input();
    input.corpus.singleton_violations = 1;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CorpusLegalityViolation)
    );
}

#[test]
fn corpus_layout_ratchet_regression_blocks() {
    let mut input = canonical_release_gate_input();
    input.corpus.layouts_covered = 22;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CorpusRatchetViolation)
    );
}

#[test]
fn missing_release_platform_blocks() {
    let mut input = canonical_release_gate_input();
    input
        .packaging
        .manifests
        .retain(|m| m.platform != Platform::Wasm);
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::PackagingPlatformMissing && b.id == "wasm")
    );
}

#[test]
fn invalid_wasm_mount_path_blocks() {
    let mut input = canonical_release_gate_input();
    if let Some(wasm) = input
        .packaging
        .manifests
        .iter_mut()
        .find(|m| m.platform == Platform::Wasm)
    {
        wasm.static_mount_path = Some("/".to_owned());
    }
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::PackagingWasmMountInvalid)
    );
}

#[test]
fn tampered_manifest_digest_blocks() {
    let mut input = canonical_release_gate_input();
    if let Some(linux) = input
        .packaging
        .manifests
        .iter_mut()
        .find(|m| m.platform == Platform::Linux)
    {
        linux.manifest_sha256 = sha256_hex(b"tampered");
    }
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::PackagingManifestInvalid && b.id == "linux")
    );
}

#[test]
fn missing_checksum_artifact_blocks() {
    let mut input = canonical_release_gate_input();
    let macos: &mut BundleManifest = input
        .packaging
        .manifests
        .iter_mut()
        .find(|m| m.platform == Platform::MacOs)
        .expect("macos manifest");
    macos.entries.retain(|e| e.kind != ArtifactKind::Checksum);
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::PackagingArtifactMissing && b.id == "macos")
    );
}

#[test]
fn sbom_copyleft_license_blocks() {
    let mut input = canonical_release_gate_input();
    input.packaging.sbom_components.push(SbomComponent::cargo(
        "copyleft-dep",
        "1.0.0",
        Some("GPL-3.0-only"),
        None,
        false,
    ));
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::SbomAuditFailed)
    );
}

#[test]
fn sbom_digest_mismatch_blocks() {
    let mut input = canonical_release_gate_input();
    input.packaging.expected_sbom_sha256 = Some(sha256_hex(b"mismatched-sbom"));
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::SbomDigestMismatch)
    );
}

#[test]
fn commercial_voice_leak_blocks() {
    let mut input = canonical_release_gate_input();
    let cloned = input
        .voice_cast
        .iter_mut()
        .find(|v| v.source_kind == VoiceSourceKind::ClonedWikiOgg)
        .expect("cloned voice");
    cloned.shipped_in_bundle = true;
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CommercialVoiceLeak)
    );
    assert_eq!(scorecard.voice_report.cloned_shipped_in_bundle_count, 1);
}

#[test]
fn voice_missing_design_prompt_and_bad_fallback_blocks() {
    let mut input = canonical_release_gate_input();
    input.voice_cast.push(VoiceAssetRecord {
        speaker_id: "himeko".to_owned(),
        display_name: "Himeko".to_owned(),
        source_kind: VoiceSourceKind::ClonedWikiOgg,
        non_commercial_only: true,
        shipped_in_bundle: false,
        omnivoice_design_prompt: Some("   ".to_owned()),
        fallback_voice_id: Some("wrong-uuid".to_owned()),
    });
    let scorecard = evaluate_release_gate(&input);
    let fallback_errors = scorecard
        .decision
        .blockers()
        .iter()
        .filter(|b| b.kind == ReleaseBlockerKind::VoiceFallbackInvalid && b.id == "himeko")
        .count();
    assert_eq!(fallback_errors, 2);
}

#[test]
fn broken_narrator_lock_blocks() {
    let mut input = canonical_release_gate_input();
    input.voice_cast.retain(|v| v.speaker_id != "narrator");
    let scorecard = evaluate_release_gate(&input);
    assert!(
        scorecard
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::NarratorLockBroken)
    );

    let mut input2 = canonical_release_gate_input();
    let narrator = input2
        .voice_cast
        .iter_mut()
        .find(|v| v.speaker_id == "narrator")
        .expect("narrator");
    narrator.non_commercial_only = true;
    narrator.fallback_voice_id = Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned());
    let scorecard2 = evaluate_release_gate(&input2);
    assert!(
        scorecard2
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::NarratorLockBroken)
    );
}

#[test]
fn non_commercial_mode_allows_attributed_cloned_voices() {
    let mut input = canonical_release_gate_input();
    input.voice_mode = VoiceDistributionMode::NonCommercial;
    for entry in &mut input.voice_cast {
        if entry.source_kind == VoiceSourceKind::ClonedWikiOgg {
            entry.shipped_in_bundle = true;
        }
    }
    let scorecard = evaluate_release_gate(&input);
    assert_eq!(scorecard.decision, ReleaseDecision::Approved);
    assert_eq!(scorecard.voice_report.attribution_required_count, 2);
}

#[test]
fn multiple_simultaneous_blockers_collect_in_deterministic_order() {
    let mut input = canonical_release_gate_input();
    input.monotonic_counts.pillars = 35;
    input.formal_proofs.escapes = 2;
    input.corpus.uncovered_outliers = 3;
    input.packaging.nist_sha256_vectors_ok = false;
    input.voice_cast[2].shipped_in_bundle = true;

    let report_a = evaluate_release_gate(&input);
    let report_b = evaluate_release_gate(&input);
    assert_eq!(report_a, report_b);
    let kinds: Vec<ReleaseBlockerKind> = report_a
        .decision
        .blockers()
        .iter()
        .map(|b| b.kind)
        .collect();
    assert_eq!(kinds.len(), 6);
    assert!(kinds.contains(&ReleaseBlockerKind::PillarCountRegression));
    assert!(kinds.contains(&ReleaseBlockerKind::FormalProofEscape));
    assert!(kinds.contains(&ReleaseBlockerKind::CorpusOutlierDetected));
    assert!(kinds.contains(&ReleaseBlockerKind::CorpusRatchetViolation));
    assert!(kinds.contains(&ReleaseBlockerKind::PackagingSha256Invalid));
    assert!(kinds.contains(&ReleaseBlockerKind::CommercialVoiceLeak));
    assert!(report_a.verify_digest());
    assert!(report_a.domains.iter().all(|d| !d.passed));
}
