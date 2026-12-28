//! G141 integration QA tests for `ef-asset-prompt-forge` covering lifecycle
//! Commercial/Dev release gates, SHA-256 validation, commercial replacement
//! pack tamper rejection, malformed prompt specs, and deterministic generation.

#![forbid(unsafe_code)]

use ef_asset_prompt_forge::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState,
    BuildDistributionMode, COMMERCIAL_NARRATOR_FALLBACK_UUID, DomainPromptSpec, GeneratorError,
    LifecycleError, MusicStemPromptSpec, ReplacementBrief, ReplacementPackError, StemLayerSpec,
    StyleFusionEngine, StyleWeights, VoiceDesignPromptSpec, build_commercial_replacement_pack,
    generate_prompt_pack, render_prompt_pack_json, render_prompt_pack_markdown,
    verify_commercial_replacement_pack,
};

fn valid_sha(ch: char) -> String {
    std::iter::repeat_n(ch, 64).collect()
}

fn sample_mirror_record(asset_id: &str) -> AssetLifecycleRecord {
    AssetLifecycleRecord {
        asset_id: asset_id.to_owned(),
        title: "Lantern Emblem".to_owned(),
        domain: AssetDomain::CardArt2D,
        state: AssetOriginState::TemporaryMirror,
        temporary_source_ref: Some("mirror://placeholder/lantern.png".to_owned()),
        candidate_artifact_ref: None,
        final_artifact_ref: None,
        final_sha256: None,
        prompt_pack_id: "pp-lantern-v1".to_owned(),
        notes: "initial mirror".to_owned(),
    }
}

#[test]
fn lifecycle_registry_enforces_commercial_gate_and_sha256_integrity() {
    let mut reg = AssetLifecycleRegistry::new();

    let mut empty_id = sample_mirror_record("");
    empty_id.asset_id = "  ".to_owned();
    assert_eq!(reg.register(empty_id), Err(LifecycleError::EmptyAssetId));

    let mut empty_pp = sample_mirror_record("asset.no_pp");
    empty_pp.prompt_pack_id = " ".to_owned();
    assert!(matches!(
        reg.register(empty_pp),
        Err(LifecycleError::EmptyPromptPackId(_))
    ));

    reg.register(sample_mirror_record("asset.a"))
        .expect("register mirror asset");
    assert!(matches!(
        reg.register(sample_mirror_record("asset.a")),
        Err(LifecycleError::DuplicateAssetId(_))
    ));

    // Mirror -> CleanRoomFinal direct jump must fail closed.
    assert!(matches!(
        reg.finalize_clean_room("asset.a", "final/a.png", valid_sha('a'), "skip"),
        Err(LifecycleError::InvalidTransition { .. })
    ));

    // Dev allows mirror; Commercial fails closed.
    assert!(
        reg.evaluate_release_gate(BuildDistributionMode::Dev)
            .allowed
    );
    assert!(matches!(
        reg.enforce_release_gate(BuildDistributionMode::Commercial),
        Err(LifecycleError::CommercialGateFailed {
            blocking_count: 1,
            ..
        })
    ));

    // Promote -> reject -> promote -> bad SHA rejected -> valid finalize clears mirror ref.
    reg.promote_to_candidate("asset.a", "cand/a.png", "roll 1")
        .expect("promote candidate");
    reg.reject_candidate_to_mirror("asset.a", "needs polish")
        .expect("reject candidate");
    assert_eq!(
        reg.get("asset.a").expect("exists").state,
        AssetOriginState::TemporaryMirror
    );
    reg.promote_to_candidate("asset.a", "cand/a_v2.png", "roll 2")
        .expect("re-promote candidate");
    assert!(matches!(
        reg.finalize_clean_room("asset.a", "final/a.png", valid_sha('A'), "upper sha"),
        Err(LifecycleError::InvalidSha256 { .. })
    ));
    reg.finalize_clean_room("asset.a", "final/a.png", valid_sha('b'), "approved")
        .expect("finalize clean room");
    let finalized = reg.get("asset.a").expect("finalized");
    assert_eq!(finalized.temporary_source_ref, None);
    assert!(
        reg.enforce_release_gate(BuildDistributionMode::Commercial)
            .is_ok()
    );

    // Manually registering a CleanRoomFinal record with lingering temporary_source_ref still blocks Commercial.
    reg.register(AssetLifecycleRecord {
        asset_id: "asset.tainted".to_owned(),
        title: "Tainted Relic".to_owned(),
        domain: AssetDomain::CardArt2D,
        state: AssetOriginState::CleanRoomFinal,
        temporary_source_ref: Some("mirror://stale.png".to_owned()),
        candidate_artifact_ref: Some("cand/t.png".to_owned()),
        final_artifact_ref: Some("final/t.png".to_owned()),
        final_sha256: Some(valid_sha('c')),
        prompt_pack_id: "pp-tainted-v1".to_owned(),
        notes: "tainted probe".to_owned(),
    })
    .expect("register tainted final");
    let report = reg.readiness_report();
    assert_eq!(report.lingering_mirror_ref_count, 1);
    assert!(!report.ready_for_commercial);
    assert!(matches!(
        reg.enforce_release_gate(BuildDistributionMode::Commercial),
        Err(LifecycleError::CommercialGateFailed {
            blocking_count: 1,
            ..
        })
    ));
}

#[test]
fn commercial_replacement_pack_rejects_licensing_uuid_and_spoiler_tampering() {
    let pack = build_commercial_replacement_pack();
    verify_commercial_replacement_pack(&pack).expect("canonical pack passes");
    assert_eq!(pack.entries.len(), 12);

    let mut non_comm = pack.clone();
    non_comm.entries[0].flags.non_commercial_only = true;
    assert!(matches!(
        verify_commercial_replacement_pack(&non_comm),
        Err(ReplacementPackError::NotCommercialSafe { .. })
    ));

    let mut not_safe = pack.clone();
    not_safe.entries[0].flags.commercial_safe = false;
    assert!(matches!(
        verify_commercial_replacement_pack(&not_safe),
        Err(ReplacementPackError::NotCommercialSafe { .. })
    ));

    let mut bad_uuid = pack.clone();
    bad_uuid.entries[1].narrator_fallback_uuid = "00000000-0000-0000-0000-000000000000".to_owned();
    assert!(matches!(
        verify_commercial_replacement_pack(&bad_uuid),
        Err(ReplacementPackError::MissingFallbackUuid { .. })
    ));

    let mut trademark = pack.clone();
    trademark.entries[2].prompt_text = "Stylized portrait referencing Star Rail."
        .to_ascii_lowercase()
        .to_owned();
    assert!(matches!(
        verify_commercial_replacement_pack(&trademark),
        Err(ReplacementPackError::CleanRoomViolation { .. })
    ));

    let mut empty_prompt = pack;
    empty_prompt.entries[3].prompt_text.clear();
    assert!(matches!(
        verify_commercial_replacement_pack(&empty_prompt),
        Err(ReplacementPackError::InvalidPromptLength { len: 0, .. })
    ));
}

#[test]
fn prompt_generation_rejects_malformed_specs_and_is_byte_deterministic() {
    let engine = StyleFusionEngine::default();
    let base_layer = StemLayerSpec {
        layer_name: "exploration".to_owned(),
        instrumentation: vec!["felt piano".to_owned()],
        target_lufs: -16.0,
        mix_notes: "dry intimacy".to_owned(),
        transition_cue: "bar downbeat".to_owned(),
    };

    let music_brief = ReplacementBrief {
        asset_id: "music.clockwork_study".to_owned(),
        title: "Clockwork Study".to_owned(),
        archetype_tag: "chamber".to_owned(),
        domain: AssetDomain::MusicStemTrack,
        initial_state: AssetOriginState::GeneratedCandidate,
        temporary_source_ref: None,
        style_weights: StyleWeights::balanced_pentad(),
        spec: DomainPromptSpec::MusicStemTrack(MusicStemPromptSpec {
            bpm: 96,
            musical_key: "D minor".to_owned(),
            time_signature: "4/4".to_owned(),
            duration_bars: 32,
            loop_start_bar: 4,
            loop_end_bar: 32,
            exploration_layer: base_layer.clone(),
            combat_layer: StemLayerSpec {
                layer_name: "combat".to_owned(),
                target_lufs: -14.0,
                ..base_layer.clone()
            },
            climax_layer: StemLayerSpec {
                layer_name: "climax".to_owned(),
                target_lufs: -12.0,
                ..base_layer
            },
        }),
        extra_positive_clauses: Vec::new(),
        extra_negative_clauses: Vec::new(),
    };

    let p1 = generate_prompt_pack(&music_brief, &engine).expect("pack 1");
    let p2 = generate_prompt_pack(&music_brief, &engine).expect("pack 2");
    assert_eq!(p1, p2);
    assert_eq!(p1.determinism_digest, p2.determinism_digest);
    assert_eq!(
        render_prompt_pack_json(&p1).expect("json 1"),
        render_prompt_pack_json(&p2).expect("json 2")
    );
    let md = render_prompt_pack_markdown(&p1);
    assert!(md.is_ascii());
    assert_eq!(md, render_prompt_pack_markdown(&p2));

    let mut mismatch = music_brief.clone();
    mismatch.domain = AssetDomain::CardArt2D;
    assert!(matches!(
        generate_prompt_pack(&mismatch, &engine),
        Err(GeneratorError::DomainMismatch { .. })
    ));

    let mut bad_loop = music_brief.clone();
    if let DomainPromptSpec::MusicStemTrack(ref mut m) = bad_loop.spec {
        m.loop_start_bar = 16;
        m.loop_end_bar = 16;
    }
    assert!(matches!(
        generate_prompt_pack(&bad_loop, &engine),
        Err(GeneratorError::InvalidSpec { .. })
    ));

    let mut nan_lufs = music_brief;
    if let DomainPromptSpec::MusicStemTrack(ref mut m) = nan_lufs.spec {
        m.climax_layer.target_lufs = f32::NAN;
    }
    assert!(matches!(
        generate_prompt_pack(&nan_lufs, &engine),
        Err(GeneratorError::InvalidSpec { .. })
    ));

    let bad_uuid_voice = ReplacementBrief {
        asset_id: "voice.bad_uuid".to_owned(),
        title: "Archivist Voice".to_owned(),
        archetype_tag: "narrator".to_owned(),
        domain: AssetDomain::VoiceDesignProfile,
        initial_state: AssetOriginState::GeneratedCandidate,
        temporary_source_ref: None,
        style_weights: StyleWeights::balanced_pentad(),
        spec: DomainPromptSpec::VoiceDesignProfile(VoiceDesignPromptSpec {
            character_archetype: "archivist".to_owned(),
            perceived_age_range: "adult".to_owned(),
            timbre_keywords: vec!["dry".to_owned()],
            cadence_wpm: 135,
            accent_texture: "neutral".to_owned(),
            omnivoice_design_prompt: "Warm measured voice.".to_owned(),
            commercial_narrator_fallback_uuid: "bad-uuid".to_owned(),
            non_commercial_clone_allowed: false,
        }),
        extra_positive_clauses: Vec::new(),
        extra_negative_clauses: Vec::new(),
    };
    assert!(matches!(
        generate_prompt_pack(&bad_uuid_voice, &engine),
        Err(GeneratorError::InvalidNarratorFallbackUuid {
            expected: COMMERCIAL_NARRATOR_FALLBACK_UUID,
            ..
        })
    ));
}
