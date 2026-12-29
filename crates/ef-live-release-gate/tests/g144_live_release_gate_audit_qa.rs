#![forbid(unsafe_code)]
//! G144 audit QA tests for `ef-live-release-gate` covering Commercial narrator
//! fallback UUID enforcement, monotonic verdict downgrade, and quorum fail-closed checks.

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, GateVerdict, VoiceDistributionMode, VoiceFindingKind,
    canonical_voice_cast_baseline, downgrade_pure, evaluate_quorum_pure,
    evaluate_voice_licensing_gate, run_live_release_gate_showcase,
};

#[test]
fn commercial_voice_gate_enforces_narrator_uuid_and_blocks_cloned_assets() {
    let mut cast = canonical_voice_cast_baseline();
    let baseline = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &cast);
    assert!(baseline.passed);
    assert!(baseline.narrator_lock_ok);
    assert_eq!(baseline.cloned_shipped_in_bundle_count, 0);

    // Shipping a cloned wiki .ogg voice in Commercial must fail closed.
    cast[2].shipped_in_bundle = true;
    let leaked = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &cast);
    assert!(!leaked.passed);
    assert!(
        leaked
            .findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::CommercialVoiceLeak)
    );

    // Breaking the canonical narrator fallback UUID must fail closed.
    cast[2].shipped_in_bundle = false;
    cast[0].fallback_voice_id = Some("00000000-0000-0000-0000-000000000000".to_owned());
    let bad_narrator = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &cast);
    assert!(!bad_narrator.passed);
    assert!(!bad_narrator.narrator_lock_ok);
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
}

#[test]
fn release_gate_quorum_and_scorecard_digest_hold_fail_closed() {
    assert_eq!(
        evaluate_quorum_pure(0, 0, 0, 0, 0),
        (false, GateVerdict::Hold)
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
    assert_eq!(
        evaluate_quorum_pure(4, 4, 0, 0, 0),
        (true, GateVerdict::Pass)
    );
    assert_eq!(
        downgrade_pure(GateVerdict::Reject, GateVerdict::Pass),
        GateVerdict::Reject
    );

    let scorecard = run_live_release_gate_showcase();
    assert!(scorecard.decision.is_approved());
    assert!(scorecard.verify_digest());
}
