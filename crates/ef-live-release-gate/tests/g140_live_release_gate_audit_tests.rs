#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-live-release-gate`.

use ef_live_release_gate::{
    CANONICAL_NARRATOR_FALLBACK_UUID, ReleaseBlockerKind, VoiceAssetRecord, VoiceDistributionMode,
    VoiceSourceKind, canonical_release_gate_input, evaluate_release_gate,
};
use ef_release_packager::{ArtifactKind, Platform, sha256_hex};

#[test]
fn duplicate_narrator_or_missing_narrator_prompt_blocks_release() {
    let mut dup_input = canonical_release_gate_input();
    dup_input.voice_cast.push(VoiceAssetRecord {
        speaker_id: "narrator".to_owned(),
        display_name: "Shadow Narrator".to_owned(),
        source_kind: VoiceSourceKind::ClonedWikiOgg,
        non_commercial_only: true,
        shipped_in_bundle: false,
        omnivoice_design_prompt: Some("prompt".to_owned()),
        fallback_voice_id: Some("bad-uuid".to_owned()),
    });
    let dup_card = evaluate_release_gate(&dup_input);
    assert!(!dup_card.decision.is_approved());
    assert!(!dup_card.voice_report.narrator_lock_ok);
    assert!(
        dup_card
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::NarratorLockBroken)
    );

    let mut prompt_input = canonical_release_gate_input();
    let narrator = prompt_input
        .voice_cast
        .iter_mut()
        .find(|v| v.speaker_id == "narrator")
        .expect("narrator");
    narrator.omnivoice_design_prompt = Some("   ".to_owned());
    narrator.fallback_voice_id = Some(CANONICAL_NARRATOR_FALLBACK_UUID.to_owned());
    let prompt_card = evaluate_release_gate(&prompt_input);
    assert!(!prompt_card.decision.is_approved());
    assert!(!prompt_card.voice_report.narrator_lock_ok);
    assert_eq!(
        prompt_card.voice_report.mode,
        VoiceDistributionMode::Commercial
    );
}

#[test]
fn manifest_version_mismatch_and_second_tampered_sbom_block_release() {
    let mut ver_input = canonical_release_gate_input();
    if let Some(linux) = ver_input
        .packaging
        .manifests
        .iter_mut()
        .find(|m| m.platform == Platform::Linux)
    {
        linux.version = "0.0.9".to_owned();
    }
    let ver_card = evaluate_release_gate(&ver_input);
    assert!(!ver_card.decision.is_approved());
    assert!(
        ver_card
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::PackagingManifestInvalid && b.id == "linux")
    );

    let mut sbom_input = canonical_release_gate_input();
    if let Some(linux) = sbom_input
        .packaging
        .manifests
        .iter_mut()
        .find(|m| m.platform == Platform::Linux)
    {
        let mut second_sbom = linux
            .entries
            .iter()
            .find(|e| e.kind == ArtifactKind::Sbom)
            .expect("existing sbom")
            .clone();
        second_sbom.path = "sbom/evil.cdx.json".to_owned();
        second_sbom.sha256 = sha256_hex(b"tampered-second-sbom");
        linux.entries.push(second_sbom);
    }
    let sbom_card = evaluate_release_gate(&sbom_input);
    assert!(!sbom_card.decision.is_approved());
    assert!(
        sbom_card
            .decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::SbomDigestMismatch && b.id == "linux")
    );
}

#[test]
fn corpus_bps_above_10000_fails_closed() {
    let mut input = canonical_release_gate_input();
    input.corpus.catalog_clean_parse_bps = 10_001;
    input.corpus.catalog_synthesized_bps = 15_000;
    let card = evaluate_release_gate(&input);
    assert!(!card.decision.is_approved());
    assert!(
        card.decision
            .blockers()
            .iter()
            .any(|b| b.kind == ReleaseBlockerKind::CorpusRatchetViolation
                && b.id == "catalog_scale_ratchet")
    );
}
