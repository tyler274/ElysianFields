//! G141 QA suite for `ef-live-release-gate`.
//!
//! Covers non-short-circuit multi-domain blocker aggregation, Commercial vs
//! NonCommercial voice licensing matrix, packaging deep payload replay and SBOM
//! failure modes, quorum overflow conservation, and pure-ASCII scorecard tamper
//! checks.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, GateOutcome, GateVerdict, PackagingFindingKind,
    ReleaseBlockerKind, ReleaseGateAccounting, ReleaseGateBoundsError, VoiceAssetRecord,
    VoiceDistributionMode, VoiceFindingKind, VoiceSourceKind, canonical_packaging_input,
    canonical_release_gate_input, canonical_voice_cast_baseline, combine_quorum_with_verdict,
    evaluate_packaging_gate, evaluate_quorum_pure, evaluate_release_gate,
    evaluate_voice_licensing_gate, run_live_release_gate_showcase_json,
};
use ef_release_packager::{
    ArtifactKind, BundleArtifactInput, BundleManifest, Platform, WASM_STATIC_MOUNT_PATH,
    audit_sbom, format_checksums_file, render_cyclonedx_json, sha256_hex,
};

#[test]
fn g141_all_domain_regressions_aggregate_without_short_circuit() {
    let mut input = canonical_release_gate_input();
    input.release_version = "../bad".to_owned();
    input.monotonic_counts.pillars = 0;
    input.monotonic_counts.mcp_tools = 0;
    input.monotonic_counts.ci_gates = 0;
    input.formal_proofs.kani_harnesses = 0;
    input.formal_proofs.escapes = 1;
    input.corpus.uncovered_outliers = 1;
    input.corpus.singleton_violations = 1;
    input.packaging.nist_sha256_vectors_ok = false;
    input
        .packaging
        .manifests
        .retain(|m| m.platform != Platform::Windows);
    input.voice_cast.push(VoiceAssetRecord {
        speaker_id: "leaked_clone".to_owned(),
        display_name: "Leaked Clone".to_owned(),
        source_kind: VoiceSourceKind::ClonedWikiOgg,
        non_commercial_only: true,
        shipped_in_bundle: true,
        omnivoice_design_prompt: Some("prompt".to_owned()),
        fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
    });

    let card = evaluate_release_gate(&input);
    assert!(!card.decision.is_approved());
    assert!(card.verify_digest());

    let domains_with_blockers: BTreeSet<&str> = card
        .decision
        .blockers()
        .iter()
        .map(|b| b.domain.as_str())
        .collect();
    for expected in [
        "release",
        "monotonic_counts",
        "formal_proofs",
        "corpus",
        "packaging",
        "voice_licensing",
    ] {
        assert!(
            domains_with_blockers.contains(expected),
            "missing blockers from domain `{expected}`"
        );
    }
    assert!(card.domains.iter().all(|d| !d.passed));

    let kinds: BTreeSet<ReleaseBlockerKind> =
        card.decision.blockers().iter().map(|b| b.kind).collect();
    assert!(kinds.contains(&ReleaseBlockerKind::InvalidReleaseVersion));
    assert!(kinds.contains(&ReleaseBlockerKind::PillarCountRegression));
    assert!(kinds.contains(&ReleaseBlockerKind::FormalProofEscape));
    assert!(kinds.contains(&ReleaseBlockerKind::CorpusLegalityViolation));
    assert!(kinds.contains(&ReleaseBlockerKind::PackagingPlatformMissing));
    assert!(kinds.contains(&ReleaseBlockerKind::CommercialVoiceLeak));

    // Blockers are canonically sorted.
    let mut sorted = card.decision.blockers().to_vec();
    sorted.sort_by(|a, b| {
        a.kind
            .cmp(&b.kind)
            .then_with(|| a.domain.cmp(&b.domain))
            .then_with(|| a.id.cmp(&b.id))
            .then_with(|| a.detail.cmp(&b.detail))
    });
    assert_eq!(card.decision.blockers(), sorted.as_slice());
}

#[test]
fn g141_commercial_vs_noncommercial_voice_gate_matrix() {
    let mut cast = canonical_voice_cast_baseline();
    // Mark a cloned voice as shipped in bundle.
    let dan = cast
        .iter_mut()
        .find(|v| v.speaker_id == "dan_heng")
        .expect("dan_heng");
    dan.shipped_in_bundle = true;

    let comm = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &cast);
    assert!(!comm.passed);
    assert_eq!(comm.cloned_shipped_in_bundle_count, 1);
    assert!(
        comm.findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::CommercialVoiceLeak && f.speaker_id == "dan_heng")
    );

    let non_comm = evaluate_voice_licensing_gate(VoiceDistributionMode::NonCommercial, &cast);
    assert!(non_comm.passed);
    assert_eq!(non_comm.attribution_required_count, 1);

    // Non-cloned source tagged non_commercial_only still leaks under Commercial.
    let mut tagged_preset = canonical_voice_cast_baseline();
    tagged_preset.push(VoiceAssetRecord {
        speaker_id: "tagged_preset".to_owned(),
        display_name: "Tagged Preset".to_owned(),
        source_kind: VoiceSourceKind::Preset,
        non_commercial_only: true,
        shipped_in_bundle: true,
        omnivoice_design_prompt: Some("neutral tone".to_owned()),
        fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
    });
    assert!(
        !evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &tagged_preset).passed
    );

    // Missing narrator triggers NarratorLockBroken.
    let no_narrator: Vec<VoiceAssetRecord> = canonical_voice_cast_baseline()
        .into_iter()
        .filter(|v| v.speaker_id != "narrator")
        .collect();
    let missing_report =
        evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &no_narrator);
    assert!(!missing_report.narrator_lock_ok);
    assert!(
        missing_report
            .findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::NarratorLockBroken)
    );

    // Narrator marked non_commercial_only triggers NarratorLockBroken.
    let mut nc_narrator = canonical_voice_cast_baseline();
    nc_narrator
        .iter_mut()
        .find(|v| v.speaker_id == "narrator")
        .expect("narrator")
        .non_commercial_only = true;
    assert!(
        !evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &nc_narrator)
            .narrator_lock_ok
    );
}

#[test]
fn g141_packaging_gate_payload_replay_and_sbom_failure_modes() {
    let mut pkg = canonical_packaging_input();
    let sbom_report =
        audit_sbom(&pkg.release_version, &pkg.sbom_components).expect("canonical sbom audit");
    let sbom_json = render_cyclonedx_json(&sbom_report).expect("cyclonedx json");
    let sbom_bytes = sbom_json.as_bytes().to_vec();

    let mut manifests = Vec::new();
    let mut payloads: BTreeMap<Platform, BTreeMap<String, Vec<u8>>> = BTreeMap::new();
    for platform in Platform::ALL {
        let bin_path = format!("bin/{}", platform.bundle_slug());
        let bin_bytes = format!("bin-{}", platform.bundle_slug()).into_bytes();
        let sums_text = format_checksums_file(&[
            (bin_path.clone(), sha256_hex(&bin_bytes)),
            (
                "sbom/elysian-fields.cdx.json".to_owned(),
                sha256_hex(&sbom_bytes),
            ),
        ])
        .expect("checksums");
        let sums_bytes = sums_text.into_bytes();
        let mount = if platform == Platform::Wasm {
            Some(WASM_STATIC_MOUNT_PATH)
        } else {
            None
        };
        let arts = vec![
            BundleArtifactInput {
                path: bin_path.clone(),
                kind: ArtifactKind::Binary,
                contents: bin_bytes.clone(),
                executable: true,
            },
            BundleArtifactInput {
                path: "sbom/elysian-fields.cdx.json".to_owned(),
                kind: ArtifactKind::Sbom,
                contents: sbom_bytes.clone(),
                executable: false,
            },
            BundleArtifactInput {
                path: "SHA256SUMS".to_owned(),
                kind: ArtifactKind::Checksum,
                contents: sums_bytes.clone(),
                executable: false,
            },
        ];
        manifests.push(
            BundleManifest::build(&pkg.release_version, platform, mount, &arts)
                .expect("build manifest"),
        );
        let mut pmap = BTreeMap::new();
        pmap.insert(bin_path, bin_bytes);
        pmap.insert(
            "sbom/elysian-fields.cdx.json".to_owned(),
            sbom_bytes.clone(),
        );
        pmap.insert("SHA256SUMS".to_owned(), sums_bytes);
        payloads.insert(platform, pmap);
    }

    pkg.manifests = manifests;
    pkg.platform_payloads = payloads;
    let clean = evaluate_packaging_gate(&pkg, 10);
    assert!(clean.passed, "findings: {:?}", clean.findings);
    assert_eq!(clean.verified_platform_count, 4);

    // Flip 1 byte in macOS payload -> ManifestInvalid.
    let mut bad_payload = pkg.clone();
    bad_payload
        .platform_payloads
        .get_mut(&Platform::MacOs)
        .expect("macos")
        .get_mut("bin/macos-arm64")
        .expect("macos bin")[0] ^= 0x01;
    let bad_rep = evaluate_packaging_gate(&bad_payload, 10);
    assert!(!bad_rep.passed);
    assert!(
        bad_rep
            .findings
            .iter()
            .any(|f| f.kind == PackagingFindingKind::ManifestInvalid && f.scope == "macos")
    );

    // Expected SBOM digest mismatch -> SbomDigestMismatch.
    let mut bad_sbom_digest = pkg.clone();
    bad_sbom_digest.expected_sbom_sha256 = Some("0".repeat(64));
    assert!(
        evaluate_packaging_gate(&bad_sbom_digest, 10)
            .findings
            .iter()
            .any(|f| f.kind == PackagingFindingKind::SbomDigestMismatch)
    );

    // Higher min_sbom_components -> SbomIncomplete.
    assert!(
        evaluate_packaging_gate(&pkg, 999)
            .findings
            .iter()
            .any(|f| f.kind == PackagingFindingKind::SbomIncomplete)
    );

    // Duplicate platform manifest -> PlatformMissing.
    let mut dup_plat = pkg.clone();
    let extra = dup_plat.manifests[0].clone();
    dup_plat.manifests.push(extra);
    assert!(
        evaluate_packaging_gate(&dup_plat, 10)
            .findings
            .iter()
            .any(|f| f.kind == PackagingFindingKind::PlatformMissing)
    );

    // Desktop manifest with Wasm mount path -> WasmMountInvalid.
    let mut bad_mount = pkg;
    let linux = bad_mount
        .manifests
        .iter_mut()
        .find(|m| m.platform == Platform::Linux)
        .expect("linux");
    linux.static_mount_path = Some(WASM_STATIC_MOUNT_PATH.to_owned());
    assert!(
        evaluate_packaging_gate(&bad_mount, 10)
            .findings
            .iter()
            .any(|f| f.kind == PackagingFindingKind::WasmMountInvalid && f.scope == "linux")
    );
}

#[test]
fn g141_quorum_accounting_overflow_and_verdict_downgrade_matrix() {
    // Unconserved mandatory count rejects fail-closed.
    assert_eq!(
        evaluate_quorum_pure(5, 4, 0, 0, 0),
        (false, GateVerdict::Reject)
    );

    // Passing quorum never upgrades Hold or Reject back to Pass.
    let passing = ReleaseGateAccounting::default()
        .step_checked(GateOutcome::Pass, true)
        .expect("pass");
    assert_eq!(
        combine_quorum_with_verdict(GateVerdict::Hold, passing, 0),
        GateVerdict::Hold
    );
    assert_eq!(
        combine_quorum_with_verdict(GateVerdict::Reject, passing, 0),
        GateVerdict::Reject
    );

    // u32::MAX overflow guards on Fail, Skip, and mandatory required_total.
    let fail_max = ReleaseGateAccounting {
        fail: u32::MAX,
        ..ReleaseGateAccounting::default()
    };
    assert_eq!(
        fail_max.step_checked(GateOutcome::Fail, false),
        Err(ReleaseGateBoundsError::CounterOverflow)
    );
    let skip_max = ReleaseGateAccounting {
        skip: u32::MAX,
        ..ReleaseGateAccounting::default()
    };
    assert_eq!(
        skip_max.step_checked(GateOutcome::Skip, true),
        Err(ReleaseGateBoundsError::CounterOverflow)
    );
    let req_max = ReleaseGateAccounting {
        required_total: u32::MAX,
        ..ReleaseGateAccounting::default()
    };
    assert_eq!(
        req_max.step_checked(GateOutcome::Pass, true),
        Err(ReleaseGateBoundsError::CounterOverflow)
    );
}

#[test]
fn g141_showcase_json_is_pure_ascii_and_scorecard_tamper_fails_digest() {
    let json = run_live_release_gate_showcase_json();
    assert!(json.is_ascii());
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));

    let mut card = evaluate_release_gate(&canonical_release_gate_input());
    assert!(card.verify_digest());

    card.release_version = "9.9.9".to_owned();
    assert!(!card.verify_digest());

    let mut domain_tamper = evaluate_release_gate(&canonical_release_gate_input());
    domain_tamper.domains[0].summary = "forged".to_owned();
    assert!(!domain_tamper.verify_digest());
}
