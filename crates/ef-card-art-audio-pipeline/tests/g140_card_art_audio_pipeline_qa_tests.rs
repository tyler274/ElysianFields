//! Integration QA tests for `ef-card-art-audio-pipeline` covering card
//! art/audio bundle pairing, commercial voice fallback fail-closed gating,
//! mirror path/SHA-256 checks, and deterministic showcase output.

#![forbid(unsafe_code)]

use ef_card_art_audio_pipeline::{
    AssetPipelineError, AudioTriggerKind, CANONICAL_NARRATOR_VOICE_ID, COMMERCIAL_ART_FALLBACK_ID,
    CardAssetPipeline, CardMaterialInput, DistributionProfile, FoilTreatment, FrameKind,
    GIT_LFS_MANIFEST_SCHEMA_VERSION, HosieryStyle, HsrPath, LicenseTag, LocalMirrorManifest,
    MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT, MirrorGateAssetInput, MirrorGateOutcome,
    MirrorResolutionMode, VoiceCueRequest, VoiceEngine, VoiceLicenseSpec,
    canonical_belobog_cocolia_bundle, check_mirror_gate_pure, route_voice_cue, sha256_hex,
    showcase_card_art_audio_pipeline, validate_relative_path, validate_sha256_hex,
    verify_and_gate_mirror_asset,
};

#[test]
fn card_bundle_pairing_art_portrait_material_audio_and_lfs_manifest() {
    const {
        assert!(MIRROR_COMMERCIAL_GATE_KANI_HARNESS_COUNT == 2);
    }

    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let audio_comm = canonical_belobog_cocolia_bundle(DistributionProfile::Commercial)
        .expect("commercial audio bundle");
    let pipeline = CardAssetPipeline::new(
        mirror.clone(),
        MirrorResolutionMode::ProceduralFallback,
        DistributionProfile::Commercial,
    );

    let bundle = pipeline
        .build_card_bundle(
            CardMaterialInput {
                card_id: "hsr.qa.pairing".to_owned(),
                card_name: "Pairing QA Card".to_owned(),
                frame_kind: FrameKind::HsrPath(HsrPath::Preservation),
                foil_treatment: FoilTreatment::AnisotropicHolographic,
                hosiery_style: HosieryStyle::SheerBlack20D,
                art_asset_id: "art.missing.qa".to_owned(),
                portrait_asset_id: "portrait.missing.qa".to_owned(),
                emissive_pulse_hz: 1.0,
            },
            audio_comm,
        )
        .expect("build paired bundle with procedural fallback");

    assert_eq!(bundle.card_id, "hsr.qa.pairing");
    assert_eq!(bundle.material_recipe.card_id, "hsr.qa.pairing");
    assert_eq!(
        bundle.lfs_manifest.schema_version,
        GIT_LFS_MANIFEST_SCHEMA_VERSION
    );
    assert!(
        bundle
            .audio_bundle
            .voice_cues
            .iter()
            .all(|c| !c.non_commercial_only)
    );

    let fail_fast = CardAssetPipeline::new(
        mirror,
        MirrorResolutionMode::FailClosed,
        DistributionProfile::Commercial,
    );
    let err = fail_fast.build_card_bundle(
        CardMaterialInput {
            card_id: "hsr.qa.missing".to_owned(),
            card_name: "Missing".to_owned(),
            frame_kind: FrameKind::HsrPath(HsrPath::Hunt),
            foil_treatment: FoilTreatment::PathPrismatic,
            hosiery_style: HosieryStyle::FishnetMicro,
            art_asset_id: "art.missing.qa".to_owned(),
            portrait_asset_id: "portrait.missing.qa".to_owned(),
            emissive_pulse_hz: 0.5,
        },
        canonical_belobog_cocolia_bundle(DistributionProfile::Commercial).expect("audio"),
    );
    assert!(err.is_err());
}

#[test]
fn voice_cue_commercial_fallback_fails_closed_without_prompt_or_narrator() {
    let make_req = |id: &str| VoiceCueRequest {
        cue_id: id.to_owned(),
        trigger: AudioTriggerKind::NarratorLine,
        text: "Step forward.".to_owned(),
        non_verbal_tags: vec!["measured".to_owned()],
        asset_id: Some("voice.clone.qa".to_owned()),
    };

    let no_prompt = VoiceLicenseSpec {
        speaker_id: "qa_speaker".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some("   ".to_owned()),
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    assert!(route_voice_cue(make_req("c1"), &no_prompt, DistributionProfile::Commercial).is_err());

    let no_fallback = VoiceLicenseSpec {
        speaker_id: "qa_speaker".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some("Calm contralto narrator".to_owned()),
        fallback_voice_id: None,
        sample_rate_hz: 24_000,
    };
    assert!(
        route_voice_cue(
            make_req("c2"),
            &no_fallback,
            DistributionProfile::Commercial
        )
        .is_err()
    );

    let full_spec = VoiceLicenseSpec {
        speaker_id: "qa_speaker".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some("Calm contralto narrator".to_owned()),
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    let comm = route_voice_cue(make_req("c3"), &full_spec, DistributionProfile::Commercial)
        .expect("commercial fallback");
    assert!(comm.fallback_applied);
    assert!(!comm.non_commercial_only);
    assert_eq!(
        comm.effective_engine,
        VoiceEngine::CanonicalNarratorFallback
    );
    assert_eq!(comm.effective_voice_id, CANONICAL_NARRATOR_VOICE_ID);

    let nc = route_voice_cue(
        make_req("c4"),
        &full_spec,
        DistributionProfile::NonCommercial,
    )
    .expect("non-commercial direct");
    assert!(!nc.fallback_applied);
    assert_eq!(nc.effective_engine, VoiceEngine::WikiOggClone);

    let nc_bundle =
        canonical_belobog_cocolia_bundle(DistributionProfile::NonCommercial).expect("nc bundle");
    let comm_bundle =
        canonical_belobog_cocolia_bundle(DistributionProfile::Commercial).expect("comm bundle");
    assert_eq!(nc_bundle.voice_cues.len(), comm_bundle.voice_cues.len());
    for cue in &comm_bundle.voice_cues {
        if cue.requested_engine == VoiceEngine::WikiOggClone {
            assert!(cue.fallback_applied);
            assert_eq!(cue.effective_voice_id, CANONICAL_NARRATOR_VOICE_ID);
        }
    }
}

#[test]
fn mirror_commercial_gate_sha256_path_safety_and_showcase_determinism() {
    assert!(validate_relative_path("art/cards/sample.png").is_ok());
    assert!(matches!(
        validate_relative_path("../escape.png"),
        Err(AssetPipelineError::InvalidPath { .. })
    ));
    assert!(matches!(
        validate_relative_path("/abs/path.png"),
        Err(AssetPipelineError::InvalidPath { .. })
    ));
    assert!(matches!(
        validate_relative_path(""),
        Err(AssetPipelineError::InvalidPath { .. })
    ));

    let digest = sha256_hex(b"qa-mirror-payload");
    assert!(validate_sha256_hex("art.qa.nc", &digest).is_ok());
    assert!(validate_sha256_hex("art.qa.nc", "deadbeef").is_err());

    for profile in [
        DistributionProfile::Commercial,
        DistributionProfile::NonCommercial,
    ] {
        for license in [
            LicenseTag::FirstPartyProcedural,
            LicenseTag::NonCommercialOnly,
            LicenseTag::CommercialCleared,
        ] {
            assert_eq!(
                check_mirror_gate_pure(profile, license, false),
                MirrorGateOutcome::RejectedHashMismatch
            );
            let ok_outcome = check_mirror_gate_pure(profile, license, true);
            if profile == DistributionProfile::Commercial
                && license == LicenseTag::NonCommercialOnly
            {
                assert_eq!(ok_outcome, MirrorGateOutcome::CommercialFallbackRerouted);
            } else {
                assert_eq!(ok_outcome, MirrorGateOutcome::AllowedDirect);
            }
        }
    }

    let art = MirrorGateAssetInput {
        asset_id: "art.qa.nc".to_owned(),
        is_audio_asset: false,
        license_tag: LicenseTag::NonCommercialOnly,
        expected_sha256_hex: digest,
    };
    let decision =
        verify_and_gate_mirror_asset(&art, b"qa-mirror-payload", DistributionProfile::Commercial);
    assert_eq!(
        decision.resolved_target.as_deref(),
        Some(COMMERCIAL_ART_FALLBACK_ID)
    );
    assert!(!decision.direct_asset_allowed);

    let a = showcase_card_art_audio_pipeline();
    let b = showcase_card_art_audio_pipeline();
    assert_eq!(a, b);
    assert_eq!(a.material_recipes.len(), 2);
    assert_eq!(a.fallback_preview_count, 1);
    let json = serde_json::to_string_pretty(&a).expect("serialize showcase");
    assert!(json.is_ascii());
}
