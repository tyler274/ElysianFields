//! Regression QA suite for `ef-live-release-gate` covering Commercial voice
//! licensing and narrator fallback locks, proof-escape/corpus blockers, and
//! deterministic scorecard signatures.

#![forbid(unsafe_code)]

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, GateVerdict, ReleaseDecision, VoiceDistributionMode,
    VoiceFindingKind, VoiceSourceKind, canonical_release_gate_input, canonical_voice_cast_baseline,
    evaluate_release_gate, evaluate_voice_licensing_gate,
};

#[test]
fn voice_gate_commercial_blocks_cloned_narrator_and_missing_fallbacks() {
    assert_eq!(
        CANONICAL_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let baseline = canonical_voice_cast_baseline();
    let comm_ok = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &baseline);
    assert!(comm_ok.passed);
    assert!(comm_ok.narrator_lock_ok);
    assert_eq!(comm_ok.cloned_shipped_in_bundle_count, 0);

    let mut leaked = baseline.clone();
    leaked[2].shipped_in_bundle = true;
    let comm_leak = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &leaked);
    assert!(!comm_leak.passed);
    assert!(
        comm_leak
            .findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::CommercialVoiceLeak)
    );
    let nc_ok = evaluate_voice_licensing_gate(VoiceDistributionMode::NonCommercial, &leaked);
    assert!(nc_ok.passed);
    assert_eq!(nc_ok.attribution_required_count, 1);

    let mut bad_narrator = baseline.clone();
    bad_narrator[0].source_kind = VoiceSourceKind::ClonedWikiOgg;
    let nar_res = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &bad_narrator);
    assert!(!nar_res.passed);
    assert!(!nar_res.narrator_lock_ok);
    assert!(
        nar_res
            .findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::NarratorLockBroken)
    );

    let mut missing_fb = baseline;
    missing_fb[2].fallback_voice_id = None;
    let fb_res = evaluate_voice_licensing_gate(VoiceDistributionMode::Commercial, &missing_fb);
    assert!(!fb_res.passed);
    assert!(
        fb_res
            .findings
            .iter()
            .any(|f| f.kind == VoiceFindingKind::VoiceFallbackInvalid)
    );
}

#[test]
fn release_gate_blocks_clean_room_and_proof_regressions_deterministically() {
    let base = canonical_release_gate_input();
    let approved = evaluate_release_gate(&base);
    assert_eq!(approved.decision, ReleaseDecision::Approved);
    assert_eq!(
        GateVerdict::from_release_decision(&approved.decision),
        GateVerdict::Pass
    );

    let sig_a = approved.signature;
    let sig_b = evaluate_release_gate(&base).signature;
    assert_eq!(sig_a, sig_b);

    let mut escaped = base.clone();
    escaped.formal_proofs.escapes = 1;
    let r_escaped = evaluate_release_gate(&escaped);
    assert!(matches!(
        r_escaped.decision,
        ReleaseDecision::Blocked { .. }
    ));
    assert_eq!(
        GateVerdict::from_release_decision(&r_escaped.decision),
        GateVerdict::Reject
    );
    assert_ne!(r_escaped.signature, sig_a);

    let mut lean_drop = base.clone();
    lean_drop.formal_proofs.lean_theorems = 0;
    assert!(matches!(
        evaluate_release_gate(&lean_drop).decision,
        ReleaseDecision::Blocked { .. }
    ));

    let mut outlier = base.clone();
    outlier.corpus.catalog_outlier_groups = usize::MAX;
    assert!(matches!(
        evaluate_release_gate(&outlier).decision,
        ReleaseDecision::Blocked { .. }
    ));

    let mut voice_leak = base;
    voice_leak.voice_mode = VoiceDistributionMode::Commercial;
    voice_leak.voice_cast[2].shipped_in_bundle = true;
    assert!(matches!(
        evaluate_release_gate(&voice_leak).decision,
        ReleaseDecision::Blocked { .. }
    ));
}
