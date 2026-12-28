#![forbid(unsafe_code)]

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, GateVerdict, VoiceDistributionMode, VoiceFindingKind,
    canonical_voice_cast_baseline, downgrade_pure, evaluate_quorum_pure,
    evaluate_voice_licensing_gate, run_live_release_gate_showcase,
};

#[test]
fn voice_gate_rejects_invisible_only_design_prompt_and_cloned_leaks() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let mut cast = canonical_voice_cast_baseline();
    cast[2].omnivoice_design_prompt = Some("\u{200b}\u{202e}\u{feff}".to_owned());
    let bad_prompt = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &cast);
    assert!(!bad_prompt.passed);
    assert!(
        bad_prompt
            .findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::VoiceFallbackInvalid)
    );

    let mut narr_cast = canonical_voice_cast_baseline();
    narr_cast[0].omnivoice_design_prompt = Some("\u{200b}\u{00ad}".to_owned());
    let bad_narr = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &narr_cast);
    assert!(!bad_narr.passed);
    assert!(!bad_narr.narrator_lock_ok);
}

#[test]
fn quorum_verdict_downgrade_and_showcase_are_deterministic_and_fail_closed() {
    assert_eq!(
        downgrade_pure(GateVerdict::Pass, GateVerdict::Reject),
        GateVerdict::Reject
    );
    assert_eq!(
        downgrade_pure(GateVerdict::Reject, GateVerdict::Pass),
        GateVerdict::Reject
    );
    assert_eq!(
        evaluate_quorum_pure(0, 0, 0, 0, 0),
        (false, GateVerdict::Hold)
    );
    assert_eq!(
        evaluate_quorum_pure(4, 3, 1, 0, 0),
        (false, GateVerdict::Reject)
    );

    let s1 = run_live_release_gate_showcase();
    let s2 = run_live_release_gate_showcase();
    assert_eq!(s1.decision, s2.decision);
    assert!(s1.verify_digest());
    assert!(s2.verify_digest());
}
