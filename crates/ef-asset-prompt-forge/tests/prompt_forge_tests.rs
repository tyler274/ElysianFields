use ef_asset_prompt_forge::{
    AssetDomain, AssetLifecycleRecord, AssetLifecycleRegistry, AssetOriginState,
    BuildDistributionMode, COMMERCIAL_NARRATOR_FALLBACK_UUID, DomainPromptSpec, GeneratorError,
    LifecycleError, StyleFusionEngine, StyleFusionError, StylePillar, StyleWeights,
    VoiceDesignPromptSpec, generate_prompt_pack, is_valid_sha256_hex, lint_prompt_pack,
    lint_text_clean_room, render_prompt_pack_json, render_prompt_pack_markdown, sha256_hex,
    starter_briefs_by_domain, starter_lifecycle_registry, starter_replacement_briefs,
};

fn sample_sha256() -> String {
    sha256_hex(b"clean-room-final-artifact")
}

#[test]
fn sha256_matches_nist_abc_vector() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(is_valid_sha256_hex(&sha256_hex(b"abc")));
    assert!(!is_valid_sha256_hex("BAD"));
    assert!(!is_valid_sha256_hex(&"A".repeat(64)));
}

#[test]
fn lifecycle_transitions_and_commercial_gate_fail_closed() {
    let mut registry = AssetLifecycleRegistry::new();
    registry
        .register(AssetLifecycleRecord {
            asset_id: "slot-a".to_owned(),
            title: "Original Slot A".to_owned(),
            domain: AssetDomain::CardArt2D,
            state: AssetOriginState::TemporaryMirror,
            temporary_source_ref: Some("mirror://dev/slot_a".to_owned()),
            candidate_artifact_ref: None,
            final_artifact_ref: None,
            final_sha256: None,
            prompt_pack_id: "pp-slot-a-v1".to_owned(),
            notes: "seeded".to_owned(),
        })
        .expect("register slot-a");

    // Dev mode allows temporary mirrors with advisory.
    let dev_eval = registry.evaluate_release_gate(BuildDistributionMode::Dev);
    assert!(dev_eval.allowed);
    assert!(!dev_eval.advisories.is_empty());
    assert_eq!(dev_eval.report.temporary_mirror_count, 1);

    // Commercial mode fails closed.
    let comm_err = registry
        .enforce_release_gate(BuildDistributionMode::Commercial)
        .expect_err("commercial gate must reject temporary mirror");
    assert!(matches!(
        comm_err,
        LifecycleError::CommercialGateFailed {
            blocking_count: 1,
            ..
        }
    ));

    // Skipping GeneratedCandidate is forbidden.
    let skip_err = registry
        .finalize_clean_room("slot-a", "final://slot_a.png", sample_sha256(), "skip")
        .expect_err("must not skip candidate review");
    assert!(matches!(
        skip_err,
        LifecycleError::InvalidTransition {
            from: AssetOriginState::TemporaryMirror,
            to: AssetOriginState::CleanRoomFinal,
            ..
        }
    ));

    // Promote to candidate: commercial still blocks unfinalized candidate.
    registry
        .promote_to_candidate("slot-a", "cand://slot_a_v1.png", "first pass")
        .expect("promote to candidate");
    let cand_eval = registry.evaluate_release_gate(BuildDistributionMode::Commercial);
    assert!(!cand_eval.allowed);
    assert_eq!(cand_eval.report.generated_candidate_count, 1);

    // Rejecting candidate returns cleanly to TemporaryMirror.
    registry
        .reject_candidate_to_mirror("slot-a", "silhouette drift")
        .expect("reject candidate");
    assert_eq!(
        registry.get("slot-a").expect("slot-a").state,
        AssetOriginState::TemporaryMirror
    );

    // Promote again and re-roll candidate.
    registry
        .promote_to_candidate("slot-a", "cand://slot_a_v2.png", "second pass")
        .expect("promote v2");
    registry
        .promote_to_candidate("slot-a", "cand://slot_a_v3.png", "re-roll")
        .expect("re-roll v3");

    // Invalid SHA-256 fails closed.
    let bad_hash = registry
        .finalize_clean_room("slot-a", "final://slot_a.png", "not-a-hash", "bad")
        .expect_err("invalid sha256 must fail");
    assert!(matches!(bad_hash, LifecycleError::InvalidSha256 { .. }));

    // Valid finalization clears temporary_source_ref and passes Commercial gate.
    registry
        .finalize_clean_room("slot-a", "final://slot_a.png", sample_sha256(), "approved")
        .expect("finalize clean room");
    let final_record = registry.get("slot-a").expect("slot-a");
    assert_eq!(final_record.state, AssetOriginState::CleanRoomFinal);
    assert!(final_record.temporary_source_ref.is_none());

    let ok_report = registry
        .enforce_release_gate(BuildDistributionMode::Commercial)
        .expect("commercial gate passes once finalized");
    assert!(ok_report.ready_for_commercial);
    assert_eq!(ok_report.clean_room_final_count, 1);
    assert!((ok_report.swap_completion_ratio - 1.0).abs() < 1e-9);

    // Finalized asset cannot regress back to mirror.
    let regress_err = registry
        .reject_candidate_to_mirror("slot-a", "nope")
        .expect_err("cannot reject clean room final");
    assert!(matches!(
        regress_err,
        LifecycleError::InvalidTransition { .. }
    ));
}

#[test]
fn starter_catalog_covers_all_domains_and_passes_clean_room_lint() {
    let briefs = starter_replacement_briefs();
    assert!(briefs.len() >= 12);

    for domain in AssetDomain::ALL {
        let matching = starter_briefs_by_domain(domain);
        assert!(
            !matching.is_empty(),
            "starter catalog missing domain {domain}"
        );
    }

    let engine = StyleFusionEngine::default();
    for brief in &briefs {
        let pack = generate_prompt_pack(brief, &engine)
            .unwrap_or_else(|err| panic!("brief '{}' failed: {err}", brief.asset_id));
        assert!(pack.clean_room_lint_passed);
        assert!(is_valid_sha256_hex(&pack.determinism_digest));
        assert!(lint_prompt_pack(&pack).passed);

        let json = render_prompt_pack_json(&pack).expect("json render");
        let md = render_prompt_pack_markdown(&pack);
        assert!(
            json.is_ascii(),
            "JSON for '{}' must be ASCII",
            brief.asset_id
        );
        assert!(
            md.is_ascii(),
            "Markdown for '{}' must be ASCII",
            brief.asset_id
        );
        assert!(lint_text_clean_room("json", &json).is_empty());
        assert!(lint_text_clean_room("md", &md).is_empty());
    }

    let registry = starter_lifecycle_registry().expect("seed registry");
    assert_eq!(registry.len(), briefs.len());
    assert!(
        registry
            .evaluate_release_gate(BuildDistributionMode::Dev)
            .allowed
    );
    assert!(
        !registry
            .evaluate_release_gate(BuildDistributionMode::Commercial)
            .allowed
    );
}

#[test]
fn determinism_digest_is_stable_across_repeated_emits() {
    let engine = StyleFusionEngine::default();
    for brief in starter_replacement_briefs() {
        let first = generate_prompt_pack(&brief, &engine).expect("first emit");
        let second = generate_prompt_pack(&brief, &engine).expect("second emit");
        assert_eq!(first.determinism_digest, second.determinism_digest);
        assert_eq!(
            render_prompt_pack_json(&first).expect("json 1"),
            render_prompt_pack_json(&second).expect("json 2")
        );
        assert_eq!(
            render_prompt_pack_markdown(&first),
            render_prompt_pack_markdown(&second)
        );
    }
}

#[test]
fn clean_room_linter_rejects_trademarked_and_blocked_tokens() {
    let spoiler = ["nih", "ilux"].concat();
    let blocked_samples = [
        "Honkai inspired costume",
        "Genshin style cel shader",
        "Zenless Zone Zero jacket",
        "Wuthering Waves silhouette",
        "Silver Palace lace trim",
        "HoYoverse material look",
        "miHoYo render pass",
        "Kafka coat",
        "Firefly mecha wings",
        "Herta puppet dress",
        "Bronya drill hair",
        "Skirk void cloak",
        "Escoffier apron",
        "Sandrone automaton",
        "Anastasya crown",
        "Yixuan ribbons",
    ];

    for sample in blocked_samples {
        let hits = lint_text_clean_room("positive_prompt", sample);
        assert!(!hits.is_empty(), "expected violation for '{sample}'");
    }

    let spoiler_hits = lint_text_clean_room("positive_prompt", &format!("echo of {spoiler}"));
    assert!(!spoiler_hits.is_empty(), "expected blocked spoiler hit");

    // Ensure negative prompt injection is also rejected by generate_prompt_pack.
    let engine = StyleFusionEngine::default();
    let mut tainted = starter_replacement_briefs().remove(0);
    tainted
        .extra_negative_clauses
        .push("no Kafka aesthetic".to_owned());
    let err = generate_prompt_pack(&tainted, &engine).expect_err("must reject tainted negative");
    assert!(matches!(err, GeneratorError::CleanRoomViolation { .. }));

    // All built-in pillar descriptors are strictly clean-room safe.
    for pillar in StylePillar::ALL {
        assert!(lint_text_clean_room("display_name", pillar.display_name()).is_empty());
        assert!(lint_text_clean_room("visual", pillar.visual_descriptor()).is_empty());
        assert!(lint_text_clean_room("material", pillar.material_descriptor()).is_empty());
        assert!(lint_text_clean_room("lighting", pillar.lighting_descriptor()).is_empty());
        assert!(lint_text_clean_room("audio", pillar.audio_descriptor()).is_empty());
    }
}

#[test]
fn style_fusion_validates_weights_and_normalizes_cleanly() {
    let err_zero = StyleWeights::new(0.0, 0.0, 0.0, 0.0, 0.0).expect_err("zero weight");
    assert_eq!(err_zero, StyleFusionError::ZeroTotalWeight);

    let err_neg = StyleWeights::new(-0.1, 0.5, 0.2, 0.2, 0.2).expect_err("negative weight");
    assert!(matches!(err_neg, StyleFusionError::NegativeWeight { .. }));

    let err_nan = StyleWeights::new(f32::NAN, 0.5, 0.2, 0.2, 0.1).expect_err("NaN weight");
    assert!(matches!(err_nan, StyleFusionError::NonFiniteWeight { .. }));

    let err_thresh = StyleFusionEngine::with_min_active_weight(1.5).expect_err("bad threshold");
    assert!(matches!(err_thresh, StyleFusionError::InvalidThreshold(_)));

    let custom = StyleWeights::new(2.0, 1.0, 0.0, 1.0, 0.0).expect("valid weights");
    let normalized = custom.normalized().expect("normalize");
    assert!((normalized.sum() - 1.0).abs() < 1e-6);
    assert!((normalized.cosmic_rail - 0.5).abs() < 1e-6);

    let engine = StyleFusionEngine::default();
    let profile = engine.blend(&custom).expect("blend");
    assert_eq!(
        profile.ranked_pillars[0].pillar,
        StylePillar::CosmicRailElegance
    );
    assert_eq!(profile.ranked_pillars.len(), 3);
}

#[test]
fn voice_profiles_preserve_commercial_narrator_fallback_uuid() {
    let engine = StyleFusionEngine::default();
    let voice_briefs = starter_briefs_by_domain(AssetDomain::VoiceDesignProfile);
    assert!(!voice_briefs.is_empty());

    for brief in &voice_briefs {
        let pack = generate_prompt_pack(brief, &engine).expect("voice pack");
        match pack.spec {
            DomainPromptSpec::VoiceDesignProfile(spec) => {
                assert_eq!(
                    spec.commercial_narrator_fallback_uuid,
                    COMMERCIAL_NARRATOR_FALLBACK_UUID
                );
                assert!(!spec.non_commercial_clone_allowed);
            }
            other => panic!("unexpected spec variant: {other:?}"),
        }
    }

    // Tampered UUID fails closed.
    let mut bad_voice = voice_briefs[0].clone();
    bad_voice.spec = DomainPromptSpec::VoiceDesignProfile(VoiceDesignPromptSpec {
        character_archetype: "test".to_owned(),
        perceived_age_range: "20s".to_owned(),
        timbre_keywords: vec!["clear".to_owned()],
        cadence_wpm: 140,
        accent_texture: "neutral".to_owned(),
        omnivoice_design_prompt: "Original neutral studio voice.".to_owned(),
        commercial_narrator_fallback_uuid: "11111111-1111-1111-1111-111111111111".to_owned(),
        non_commercial_clone_allowed: false,
    });
    let err = generate_prompt_pack(&bad_voice, &engine).expect_err("must fail on wrong UUID");
    assert!(matches!(
        err,
        GeneratorError::InvalidNarratorFallbackUuid { .. }
    ));
}
