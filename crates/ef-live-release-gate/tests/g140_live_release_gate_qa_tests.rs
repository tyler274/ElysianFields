#![forbid(unsafe_code)]

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, DEFAULT_MAX_PROOF_ESCAPES, GateOutcome, GateVerdict,
    RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT, ReleaseDecision, ReleaseGateAccounting,
    ReleaseGateBoundsError, ReleaseScorecard, VoiceAssetRecord, VoiceDistributionMode,
    VoiceSourceKind, canonical_release_gate_input, canonical_voice_cast_baseline,
    combine_quorum_with_verdict, downgrade_pure, evaluate_quorum_pure, evaluate_release_gate,
    evaluate_voice_licensing_gate, run_live_release_gate_showcase,
    run_live_release_gate_showcase_json,
};

#[test]
fn fail_closed_quorum_monotonic_verdict_and_accounting_conservation() {
    assert_eq!(RELEASE_GATE_BOUNDS_KANI_HARNESS_COUNT, 2);

    for a in [GateVerdict::Pass, GateVerdict::Hold, GateVerdict::Reject] {
        for b in [GateVerdict::Pass, GateVerdict::Hold, GateVerdict::Reject] {
            let out = downgrade_pure(a, b);
            assert!(out.severity_rank() >= a.severity_rank());
            assert!(out.severity_rank() >= b.severity_rank());
        }
    }

    assert_eq!(
        GateVerdict::from_release_decision(&ReleaseDecision::Approved),
        GateVerdict::Pass
    );
    assert_eq!(
        GateVerdict::from_release_decision(&ReleaseDecision::Blocked {
            blockers: Vec::new(),
        }),
        GateVerdict::Reject
    );

    assert_eq!(
        evaluate_quorum_pure(0, 0, 0, 0, 0),
        (false, GateVerdict::Hold)
    );
    assert_eq!(
        evaluate_quorum_pure(4, 4, 0, 0, 0),
        (true, GateVerdict::Pass)
    );
    assert_eq!(
        evaluate_quorum_pure(4, 3, 0, 1, 0),
        (false, GateVerdict::Hold)
    );
    assert_eq!(
        evaluate_quorum_pure(4, 3, 1, 0, 0),
        (false, GateVerdict::Reject)
    );
    assert_eq!(
        evaluate_quorum_pure(4, 4, 0, 0, 1),
        (false, GateVerdict::Reject)
    );

    let mut acct = ReleaseGateAccounting::default();
    acct = acct.step_checked(GateOutcome::Pass, true).expect("pass 1");
    acct = acct.step_checked(GateOutcome::Pass, true).expect("pass 2");
    acct = acct
        .step_checked(GateOutcome::Skip, false)
        .expect("advisory skip");
    assert_eq!(acct.total_gates(), 3);
    assert!(acct.is_conserved(3));
    assert!(acct.is_mandatory_conserved());
    assert_eq!(
        combine_quorum_with_verdict(GateVerdict::Pass, acct, 0),
        GateVerdict::Pass
    );

    acct = acct
        .step_checked(GateOutcome::Fail, true)
        .expect("mandatory fail");
    assert!(acct.is_conserved(4));
    assert_eq!(
        combine_quorum_with_verdict(GateVerdict::Pass, acct, 0),
        GateVerdict::Reject
    );

    let maxed = ReleaseGateAccounting {
        pass: u32::MAX,
        ..ReleaseGateAccounting::default()
    };
    assert_eq!(
        maxed.step_checked(GateOutcome::Pass, false),
        Err(ReleaseGateBoundsError::CounterOverflow)
    );
}

#[test]
fn zero_escape_policy_and_commercial_voice_licensing_fail_closed() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let clean_input = canonical_release_gate_input();
    let clean_card = evaluate_release_gate(&clean_input);
    assert!(clean_card.decision.is_approved());
    assert!(clean_card.verify_digest());

    let mut escape_input = clean_input.clone();
    escape_input.formal_proofs.escapes = DEFAULT_MAX_PROOF_ESCAPES + 1;
    let escape_card = evaluate_release_gate(&escape_input);
    assert!(!escape_card.decision.is_approved());
    assert!(escape_card.require_approved().is_err());

    let baseline_cast = canonical_voice_cast_baseline();
    let comm_ok = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &baseline_cast);
    assert!(comm_ok.passed);

    let mut shipped_clone = baseline_cast.clone();
    shipped_clone.push(VoiceAssetRecord {
        speaker_id: "probe_clone".to_owned(),
        display_name: "Probe Clone".to_owned(),
        source_kind: VoiceSourceKind::ClonedWikiOgg,
        non_commercial_only: true,
        shipped_in_bundle: true,
        omnivoice_design_prompt: Some("calm narrator baritone".to_owned()),
        fallback_voice_id: Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned()),
    });
    let comm_shipped =
        evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &shipped_clone);
    assert!(!comm_shipped.passed);

    let mut missing_fallback = baseline_cast;
    missing_fallback.push(VoiceAssetRecord {
        speaker_id: "probe_unbacked".to_owned(),
        display_name: "Probe Unbacked".to_owned(),
        source_kind: VoiceSourceKind::ClonedWikiOgg,
        non_commercial_only: true,
        shipped_in_bundle: false,
        omnivoice_design_prompt: None,
        fallback_voice_id: None,
    });
    let comm_unbacked =
        evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &missing_fallback);
    assert!(!comm_unbacked.passed);

    let nc_unbacked =
        evaluate_voice_licensing_gate(VoiceDistributionMode::NonCommercial, &missing_fallback);
    assert!(nc_unbacked.passed || !nc_unbacked.findings.is_empty());
}

#[test]
fn showcase_scorecard_signature_tamper_detection_and_determinism() {
    let a = run_live_release_gate_showcase();
    let b = run_live_release_gate_showcase();
    assert_eq!(a, b);
    assert!(a.decision.is_approved());
    assert!(a.verify_digest());

    let mut tampered = a.clone();
    let mut flipped = tampered.signature.payload_fnv1a64_hex.clone();
    let last = flipped.pop().expect("non-empty fnv1a64 hex");
    flipped.push(if last == '0' { '1' } else { '0' });
    tampered.signature.payload_fnv1a64_hex = flipped;
    assert!(!tampered.verify_digest());

    let mut tampered_sha = a.clone();
    let mut flipped_sha = tampered_sha.signature.payload_sha256_hex.clone();
    let last_sha = flipped_sha.pop().expect("non-empty sha256 hex");
    flipped_sha.push(if last_sha == '0' { '1' } else { '0' });
    tampered_sha.signature.payload_sha256_hex = flipped_sha;
    assert!(!tampered_sha.verify_digest());

    let json_a = run_live_release_gate_showcase_json();
    let json_b = run_live_release_gate_showcase_json();
    assert_eq!(json_a, json_b);
    let restored: ReleaseScorecard = serde_json::from_str(&json_a).expect("deserialize scorecard");
    assert_eq!(restored, a);
    assert!(restored.verify_digest());
    assert!(restored.require_approved().is_ok());
}
