//! Integration tests for `ef-card-art-audio-pipeline` covering SHA-256 mirror resolution,
//! fail-closed vs procedural fallback, WUBRG/Path foil & hosiery material recipes,
//! HOYO-MiX OST phase-transition crossfades, voice licensing gates, Git-LFS manifest
//! determinism, and JSON round-trip serialization.

use ef_card_art_audio_pipeline::{
    AssetKind, AssetPipelineError, AudioTriggerKind, BossPhaseCrossfadeSpec,
    CANONICAL_NARRATOR_VOICE_ID, CardAssetPipeline, CardMaterialInput, DistributionProfile,
    FoilTreatment, FrameKind, GIT_LFS_POINTER_VERSION, HosieryStyle, HsrPath, LicenseTag,
    LocalMirrorManifest, ManaColor, MirrorAssetEntry, MirrorResolutionMode, ResolvedMirrorAsset,
    StemBus, StemLayer, VoiceCueRequest, VoiceEngine, VoiceLicenseSpec, build_boss_phase_crossfade,
    build_card_material_recipe, canonical_belobog_cocolia_bundle, generate_git_lfs_manifest,
    resolve_foil_params, resolve_frame_descriptor, resolve_hosiery_binding, route_voice_cue,
    sha256_hex, showcase_card_art_audio_pipeline,
};

fn make_entry(id: &str, kind: AssetKind, sha: &str, byte_len: u64, path: &str) -> MirrorAssetEntry {
    MirrorAssetEntry {
        asset_id: id.to_owned(),
        kind,
        sha256: sha.to_owned(),
        byte_len,
        logical_path: path.to_owned(),
        mime_type: "application/octet-stream".to_owned(),
        sample_rate_hz: None,
        dimensions: None,
        license_tag: LicenseTag::CommercialCleared,
    }
}

#[test]
fn sha256_matches_nist_empty_vector() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn sha256_matches_nist_abc_vector() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn mirror_rejects_invalid_sha256_digest() {
    let mut mirror = LocalMirrorManifest::new("local_mirror").expect("valid mirror root");
    let err = mirror
        .register(make_entry(
            "art.bad",
            AssetKind::CardArtCg,
            "NOT_HEX",
            1024,
            "local_mirror/art/bad.png",
        ))
        .expect_err("must reject invalid sha256");
    assert!(matches!(err, AssetPipelineError::InvalidSha256 { .. }));
}

#[test]
fn mirror_rejects_path_traversal_and_absolute_paths() {
    assert!(LocalMirrorManifest::new("/abs/path").is_err());
    assert!(LocalMirrorManifest::new("local_mirror/../escape").is_err());
    let mut mirror = LocalMirrorManifest::new("local_mirror").expect("valid root");
    let err = mirror
        .register(make_entry(
            "art.escape",
            AssetKind::CardArtCg,
            &sha256_hex(b"ok"),
            1024,
            "local_mirror/../../secret.png",
        ))
        .expect_err("must reject traversal");
    assert!(matches!(err, AssetPipelineError::InvalidPath { .. }));
}

#[test]
fn mirror_rejects_duplicate_asset_id() {
    let mut mirror = LocalMirrorManifest::new("local_mirror").expect("valid root");
    let sha = sha256_hex(b"dup");
    mirror
        .register(make_entry(
            "art.dup",
            AssetKind::CardArtCg,
            &sha,
            2048,
            "local_mirror/art/dup.png",
        ))
        .expect("first insert succeeds");
    let err = mirror
        .register(make_entry(
            "art.dup",
            AssetKind::CardArtCg,
            &sha,
            2048,
            "local_mirror/art/dup2.png",
        ))
        .expect_err("duplicate must fail");
    assert!(matches!(
        err,
        AssetPipelineError::DuplicateAssetEntry { .. }
    ));
}

#[test]
fn mirror_resolves_found_asset_with_content_addressed_path_and_verified_bytes() {
    let payload = b"offline-card-cg-bytes";
    let digest = sha256_hex(payload);
    let mut mirror = LocalMirrorManifest::new("local_mirror").expect("valid root");
    mirror
        .register(make_entry(
            "art.sample.card",
            AssetKind::CardArtCg,
            &digest,
            payload.len() as u64,
            "local_mirror/art/sample_card.png",
        ))
        .expect("insert succeeds");

    let resolved = mirror
        .resolve(
            "art.sample.card",
            AssetKind::CardArtCg,
            Some(&digest),
            MirrorResolutionMode::FailClosed,
            Some(payload),
        )
        .expect("asset resolves");

    match resolved {
        ResolvedMirrorAsset::Found {
            mirror_path,
            hash_verified_bytes,
            entry,
        } => {
            assert!(hash_verified_bytes);
            assert_eq!(entry.sha256, digest);
            assert_eq!(
                mirror_path,
                format!("local_mirror/sha256/{}/{digest}", &digest[..2])
            );
        }
        ResolvedMirrorAsset::Fallback { .. } => panic!("expected found asset"),
    }
}

#[test]
fn mirror_detects_sha256_mismatch_on_corrupted_bytes() {
    let expected = sha256_hex(b"expected-bytes");
    let mut mirror = LocalMirrorManifest::new("local_mirror").expect("valid root");
    mirror
        .register(make_entry(
            "art.corrupt",
            AssetKind::CardArtCg,
            &expected,
            14,
            "local_mirror/art/corrupt.png",
        ))
        .expect("insert succeeds");

    let err = mirror
        .resolve(
            "art.corrupt",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::ProceduralFallback,
            Some(b"tampered-bytes"),
        )
        .expect_err("hash mismatch must error even in fallback mode");
    assert!(matches!(err, AssetPipelineError::Sha256Mismatch { .. }));
}

#[test]
fn mirror_missing_asset_fails_closed_when_configured() {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let expected = sha256_hex(b"absent");
    let err = mirror
        .resolve(
            "art.missing.release_card",
            AssetKind::CardArtCg,
            Some(&expected),
            MirrorResolutionMode::FailClosed,
            None,
        )
        .expect_err("fail-closed must error on missing asset");
    assert!(matches!(
        err,
        AssetPipelineError::MissingOfflineAsset { .. }
    ));
}

#[test]
fn mirror_missing_visual_asset_emits_deterministic_procedural_svg_placeholder() {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let first = mirror
        .resolve(
            "art.missing.preview",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::ProceduralFallback,
            None,
        )
        .expect("fallback succeeds");
    let second = mirror
        .resolve(
            "art.missing.preview",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::ProceduralFallback,
            None,
        )
        .expect("fallback succeeds");

    assert_eq!(first, second);
    match first {
        ResolvedMirrorAsset::Fallback { placeholder, .. } => {
            assert_eq!(placeholder.gradient_stops.len(), 3);
            let svg = placeholder
                .svg_markup
                .expect("visual placeholder includes SVG");
            assert!(svg.contains("<svg"));
            assert!(svg.contains("linearGradient"));
        }
        ResolvedMirrorAsset::Found { .. } => panic!("expected procedural fallback"),
    }
}

#[test]
fn mirror_missing_audio_asset_omits_svg_markup_in_placeholder() {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let resolved = mirror
        .resolve(
            "ost.missing.stem",
            AssetKind::OstStem,
            None,
            MirrorResolutionMode::ProceduralFallback,
            None,
        )
        .expect("fallback succeeds");
    match resolved {
        ResolvedMirrorAsset::Fallback { placeholder, .. } => {
            assert!(placeholder.svg_markup.is_none());
            assert!(placeholder.fallback_label.contains("ost-stems"));
        }
        ResolvedMirrorAsset::Found { .. } => panic!("expected procedural fallback"),
    }
}

#[test]
fn wubrg_multicolor_colorless_and_artifact_frames_resolve_distinct_palettes() {
    let mono_blue = resolve_frame_descriptor(&FrameKind::Mono(ManaColor::Blue));
    let mono_red = resolve_frame_descriptor(&FrameKind::Mono(ManaColor::Red));
    let multi = resolve_frame_descriptor(&FrameKind::Multicolor(vec![
        ManaColor::White,
        ManaColor::Black,
    ]));
    let colorless = resolve_frame_descriptor(&FrameKind::Colorless);
    let artifact = resolve_frame_descriptor(&FrameKind::Artifact);

    assert_ne!(mono_blue.primary_hex, mono_red.primary_hex);
    assert_eq!(multi.primary_hex, "#b99346");
    assert_ne!(colorless.primary_hex, artifact.primary_hex);
    assert!(mono_blue.path_emblem_key.is_none());
}

#[test]
fn all_eight_hsr_paths_emit_emblem_keys_and_palettes() {
    let paths = [
        HsrPath::Destruction,
        HsrPath::Hunt,
        HsrPath::Erudition,
        HsrPath::Harmony,
        HsrPath::Nihility,
        HsrPath::Preservation,
        HsrPath::Abundance,
        HsrPath::Remembrance,
    ];
    for path in paths {
        let desc = resolve_frame_descriptor(&FrameKind::HsrPath(path));
        assert!(
            desc.path_emblem_key
                .as_deref()
                .is_some_and(|k| k.starts_with("path."))
        );
        assert!(desc.primary_hex.starts_with('#'));
        assert!(desc.accent_hex.starts_with('#'));
        assert!(desc.bevel_width_px >= 14);
    }
}

#[test]
fn anisotropic_foil_params_scale_above_matte_baseline() {
    let matte = resolve_foil_params(FoilTreatment::Matte);
    let holo = resolve_foil_params(FoilTreatment::AnisotropicHolographic);
    let prismatic = resolve_foil_params(FoilTreatment::PathPrismatic);
    let gold = resolve_foil_params(FoilTreatment::StellarGoldEtched);

    assert_eq!(matte.grating_pitch_nm, 0.0);
    assert!(holo.anisotropy > 0.7);
    assert!(holo.sheen_intensity > matte.sheen_intensity);
    assert!(prismatic.clearcoat > holo.clearcoat);
    assert!(gold.specular_tint_rgb[0] > gold.specular_tint_rgb[2]);
}

#[test]
fn hosiery_bindings_model_sheer_fresnel_and_two_sided_fishnet_lattices() {
    let none = resolve_hosiery_binding(HosieryStyle::None);
    let sheer20 = resolve_hosiery_binding(HosieryStyle::SheerBlack20D);
    let sheer40 = resolve_hosiery_binding(HosieryStyle::SheerTinted40D);
    let ombre = resolve_hosiery_binding(HosieryStyle::GradientOmbreSheer);
    let fishnet_micro = resolve_hosiery_binding(HosieryStyle::FishnetMicro);
    let fishnet_wide = resolve_hosiery_binding(HosieryStyle::FishnetDiamondWide);
    let lace = resolve_hosiery_binding(HosieryStyle::LaceTrimSheer);

    assert_eq!(none.denier, 0);
    assert!(sheer20.base_opacity < sheer40.base_opacity);
    assert!(sheer20.fresnel_opacity_boost > sheer40.fresnel_opacity_boost);
    assert!(ombre.shader_entry.contains("ombre"));
    assert!(fishnet_micro.two_sided);
    assert!(fishnet_wide.two_sided);
    assert!(fishnet_micro.grid_line_width > fishnet_wide.grid_line_width);
    assert!(fishnet_micro.weave_scale_uv[0] > fishnet_wide.weave_scale_uv[0]);
    assert!(lace.alpha_mask_asset_id.is_some());
}

#[test]
fn card_material_recipe_clamps_negative_pulse_rate() {
    let recipe = build_card_material_recipe(CardMaterialInput {
        card_id: "hsr.test.card".to_owned(),
        card_name: "Test Card".to_owned(),
        frame_kind: FrameKind::Mono(ManaColor::Green),
        foil_treatment: FoilTreatment::TraditionalRainbow,
        hosiery_style: HosieryStyle::SheerTinted40D,
        art_asset_id: "art.test".to_owned(),
        portrait_asset_id: "portrait.test".to_owned(),
        emissive_pulse_hz: -3.5,
    });
    assert_eq!(recipe.emissive_pulse_hz, 0.0);
    assert!(recipe.roughness_floor > 0.0);
}

#[test]
fn belobog_cocolia_bundle_configures_phase1_to_phase2_wildfire_vocal_drop() {
    let bundle = canonical_belobog_cocolia_bundle(DistributionProfile::NonCommercial)
        .expect("bundle builds");
    assert_eq!(bundle.stem_crossfades.len(), 1);
    let xfade = &bundle.stem_crossfades[0];
    assert!(xfade.beat_sync_quantize);
    assert_eq!(xfade.vocal_drop_offset_ms, Some(120));
    assert_eq!(xfade.ducking_db, -6.0);
    assert!(matches!(
        &xfade.trigger,
        AudioTriggerKind::BossPhaseTransition {
            from_phase: 1,
            to_phase: 2,
            motif,
        } if motif == "wildfire_vocal_drop"
    ));
    assert!(
        xfade
            .to_stems
            .iter()
            .any(|stem| stem.bus == StemBus::MusicVocal
                && stem.asset_id == "ost.belobog.wildfire.vocal_drop")
    );
}

#[test]
fn boss_phase_crossfade_rejects_non_advancing_or_zero_phase() {
    let stem = StemLayer {
        stem_id: "s".to_owned(),
        asset_id: "a".to_owned(),
        bus: StemBus::MusicBase,
        target_gain_db: 0.0,
        looping: true,
    };
    let err_zero = build_boss_phase_crossfade(BossPhaseCrossfadeSpec {
        transition_id: "bad-zero".to_owned(),
        from_phase: 0,
        to_phase: 1,
        motif: "m".to_owned(),
        from_stems: vec![stem.clone()],
        to_stems: vec![stem.clone()],
        fade_out_ms: 500,
        fade_in_ms: 500,
        vocal_drop_offset_ms: None,
    })
    .expect_err("phase 0 must fail");
    assert!(matches!(
        err_zero,
        AssetPipelineError::InvalidPhaseTransition { .. }
    ));

    let err_back = build_boss_phase_crossfade(BossPhaseCrossfadeSpec {
        transition_id: "bad-back".to_owned(),
        from_phase: 2,
        to_phase: 2,
        motif: "m".to_owned(),
        from_stems: vec![stem.clone()],
        to_stems: vec![stem],
        fade_out_ms: 500,
        fade_in_ms: 500,
        vocal_drop_offset_ms: None,
    })
    .expect_err("non-advancing phase must fail");
    assert!(matches!(
        err_back,
        AssetPipelineError::InvalidPhaseTransition { .. }
    ));
}

#[test]
fn non_commercial_profile_preserves_wiki_ogg_clone_voices() {
    let bundle = canonical_belobog_cocolia_bundle(DistributionProfile::NonCommercial)
        .expect("non-commercial bundle succeeds");
    assert_eq!(bundle.fallback_count, 0);
    let cloned = bundle
        .voice_cues
        .iter()
        .filter(|c| c.requested_engine == VoiceEngine::WikiOggClone)
        .collect::<Vec<_>>();
    assert!(!cloned.is_empty());
    for cue in cloned {
        assert_eq!(cue.effective_engine, VoiceEngine::WikiOggClone);
        assert!(cue.non_commercial_only);
        assert!(!cue.fallback_applied);
        assert!(cue.asset_id.is_some());
    }
}

#[test]
fn commercial_profile_reroutes_backed_cloned_voices_to_narrator_fallback() {
    let bundle = canonical_belobog_cocolia_bundle(DistributionProfile::Commercial)
        .expect("commercial bundle reroutes backed clones");
    assert_eq!(bundle.fallback_count, 3);
    for cue in &bundle.voice_cues {
        assert!(!cue.non_commercial_only);
        if cue.requested_engine == VoiceEngine::WikiOggClone {
            assert!(cue.fallback_applied);
            assert_eq!(cue.effective_engine, VoiceEngine::CanonicalNarratorFallback);
            assert_eq!(cue.effective_voice_id, CANONICAL_NARRATOR_VOICE_ID);
            assert!(cue.effective_design_prompt.is_some());
            assert!(cue.asset_id.is_none());
        }
    }
}

#[test]
fn commercial_profile_fails_closed_when_design_prompt_or_fallback_id_missing() {
    let req = VoiceCueRequest {
        cue_id: "vo.unbacked".to_owned(),
        trigger: AudioTriggerKind::NarratorLine,
        text: "Test line.".to_owned(),
        non_verbal_tags: vec![],
        asset_id: Some("voice.clone.wav".to_owned()),
    };

    let no_prompt = VoiceLicenseSpec {
        speaker_id: "unbacked".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: None,
        fallback_voice_id: Some(CANONICAL_NARRATOR_VOICE_ID.to_owned()),
        sample_rate_hz: 24_000,
    };
    let err1 = route_voice_cue(req.clone(), &no_prompt, DistributionProfile::Commercial)
        .expect_err("must block missing design prompt");
    assert!(matches!(
        err1,
        AssetPipelineError::CommercialVoiceBlocked { .. }
    ));

    let no_fallback_id = VoiceLicenseSpec {
        speaker_id: "unbacked".to_owned(),
        engine: VoiceEngine::WikiOggClone,
        non_commercial_only: true,
        omni_voice_design_prompt: Some("calm alto voice".to_owned()),
        fallback_voice_id: None,
        sample_rate_hz: 24_000,
    };
    let err2 = route_voice_cue(req, &no_fallback_id, DistributionProfile::Commercial)
        .expect_err("must block missing fallback voice id");
    assert!(matches!(
        err2,
        AssetPipelineError::CommercialVoiceBlocked { .. }
    ));
}

#[test]
fn git_lfs_manifest_deduplicates_identical_sha256_and_formats_pointers() {
    let shared_sha = sha256_hex(b"shared-texture-payload");
    let unique_sha = sha256_hex(b"unique-stem-payload");

    let mut mirror_a = LocalMirrorManifest::new("local_mirror").expect("valid root");
    mirror_a
        .register(make_entry(
            "z.tex.copy_b",
            AssetKind::HosieryMask,
            &shared_sha,
            500_000,
            "local_mirror/materials/hosiery/copy_b.png",
        ))
        .expect("insert");
    mirror_a
        .register(make_entry(
            "a.tex.copy_a",
            AssetKind::HosieryMask,
            &shared_sha,
            500_000,
            "local_mirror/materials/hosiery/copy_a.png",
        ))
        .expect("insert");
    mirror_a
        .register(make_entry(
            "m.ost.theme",
            AssetKind::OstStem,
            &unique_sha,
            2_000_000,
            "local_mirror/audio/ost/theme.ogg",
        ))
        .expect("insert");

    let mut mirror_b = LocalMirrorManifest::new("local_mirror").expect("valid root");
    mirror_b
        .register(make_entry(
            "m.ost.theme",
            AssetKind::OstStem,
            &unique_sha,
            2_000_000,
            "local_mirror/audio/ost/theme.ogg",
        ))
        .expect("insert");
    mirror_b
        .register(make_entry(
            "a.tex.copy_a",
            AssetKind::HosieryMask,
            &shared_sha,
            500_000,
            "local_mirror/materials/hosiery/copy_a.png",
        ))
        .expect("insert");
    mirror_b
        .register(make_entry(
            "z.tex.copy_b",
            AssetKind::HosieryMask,
            &shared_sha,
            500_000,
            "local_mirror/materials/hosiery/copy_b.png",
        ))
        .expect("insert");

    let lfs_a = generate_git_lfs_manifest(&mirror_a, 1_024);
    let lfs_b = generate_git_lfs_manifest(&mirror_b, 1_024);
    assert_eq!(lfs_a, lfs_b);
    assert_eq!(lfs_a.pointers.len(), 3);
    assert_eq!(lfs_a.unique_object_count, 2);
    assert_eq!(lfs_a.total_raw_bytes, 3_000_000);
    assert_eq!(lfs_a.total_deduplicated_bytes, 2_500_000);
    assert_eq!(lfs_a.saved_bytes, 500_000);

    let pointer_text = lfs_a.pointers[0].format_pointer_file();
    assert!(pointer_text.starts_with(&format!("version {GIT_LFS_POINTER_VERSION}\n")));
    assert!(pointer_text.contains(&format!("oid sha256:{unique_sha}\n")));
    assert!(pointer_text.contains("size 2000000\n"));

    let gitattributes = lfs_a.render_gitattributes();
    assert!(gitattributes.contains("filter=lfs diff=lfs merge=lfs -text"));
}

#[test]
fn git_lfs_manifest_respects_size_threshold() {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let all = generate_git_lfs_manifest(&mirror, 0);
    let large_only = generate_git_lfs_manifest(&mirror, 1_000_000);
    assert!(large_only.pointers.len() < all.pointers.len());
    assert!(
        large_only
            .pointers
            .iter()
            .all(|p| p.size_bytes >= 1_000_000)
    );
}

#[test]
fn pipeline_builds_end_to_end_card_bundle_and_respects_fail_closed() {
    let mirror = LocalMirrorManifest::sample_offline_catalog();
    let audio = canonical_belobog_cocolia_bundle(DistributionProfile::Commercial)
        .expect("commercial audio builds");
    let pipeline = CardAssetPipeline::new(
        mirror.clone(),
        MirrorResolutionMode::FailClosed,
        DistributionProfile::Commercial,
    );

    let bundle = pipeline
        .build_card_bundle(
            CardMaterialInput {
                card_id: "hsr.cocolia".to_owned(),
                card_name: "Cocolia".to_owned(),
                frame_kind: FrameKind::HsrPath(HsrPath::Preservation),
                foil_treatment: FoilTreatment::PathPrismatic,
                hosiery_style: HosieryStyle::FishnetMicro,
                art_asset_id: "art.belobog.cocolia.phase2".to_owned(),
                portrait_asset_id: "portrait.cocolia.mother_of_deception".to_owned(),
                emissive_pulse_hz: 1.0,
            },
            audio.clone(),
        )
        .expect("known offline assets succeed in fail-closed mode");

    assert!(matches!(
        bundle.art_resolution,
        ResolvedMirrorAsset::Found { .. }
    ));
    assert_eq!(bundle.audio_bundle.fallback_count, 3);

    let err = pipeline
        .build_card_bundle(
            CardMaterialInput {
                card_id: "hsr.missing".to_owned(),
                card_name: "Missing".to_owned(),
                frame_kind: FrameKind::Colorless,
                foil_treatment: FoilTreatment::Matte,
                hosiery_style: HosieryStyle::None,
                art_asset_id: "art.not.present".to_owned(),
                portrait_asset_id: "portrait.cocolia.mother_of_deception".to_owned(),
                emissive_pulse_hz: 0.0,
            },
            audio,
        )
        .expect_err("missing asset must fail closed");
    assert!(matches!(
        err,
        AssetPipelineError::MissingOfflineAsset { .. }
    ));
}

#[test]
fn showcase_is_deterministic_and_round_trips_through_json() {
    let report = showcase_card_art_audio_pipeline();
    let report2 = showcase_card_art_audio_pipeline();
    assert_eq!(report, report2);
    assert_eq!(report.mirror_entry_count, 12);
    assert_eq!(report.unique_digest_count, 12);
    assert_eq!(report.material_recipes.len(), 2);
    assert_eq!(report.non_commercial_audio.fallback_count, 0);
    assert_eq!(report.commercial_audio.fallback_count, 3);
    assert_eq!(report.fallback_preview_count, 1);

    let json = serde_json::to_string_pretty(&report).expect("serialize showcase");
    let decoded: ef_card_art_audio_pipeline::CardArtAudioShowcase =
        serde_json::from_str(&json).expect("deserialize showcase");
    assert_eq!(decoded, report);
}
