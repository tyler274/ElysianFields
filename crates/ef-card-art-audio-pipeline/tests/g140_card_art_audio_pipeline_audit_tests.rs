//! Focused audit regression tests for `ef-card-art-audio-pipeline` covering
//! traversal/control-byte path rejection, panic-free `content_addressed_path`,
//! saturating byte totals, non-finite material pulse clamping, commercial gate
//! enforcement, and pure-ASCII source hygiene.
#![forbid(unsafe_code)]

use ef_card_art_audio_pipeline::audio::{CANONICAL_NARRATOR_VOICE_ID, DistributionProfile};
use ef_card_art_audio_pipeline::lfs::generate_git_lfs_manifest;
use ef_card_art_audio_pipeline::material::{
    CardMaterialInput, FoilTreatment, FrameKind, HosieryStyle, ManaColor,
    build_card_material_recipe,
};
use ef_card_art_audio_pipeline::mirror::{
    AssetKind, LicenseTag, LocalMirrorManifest, MirrorAssetEntry, validate_relative_path,
};
use ef_card_art_audio_pipeline::mirror_commercial_gate::{
    MirrorGateAssetInput, MirrorGateOutcome, verify_and_gate_mirror_asset,
};
use ef_core::digest::sha256_hex;

#[test]
fn mirror_path_guards_and_content_addressed_prefix_are_panic_free() {
    for bad in [
        "",
        "/abs/path.png",
        "../escape.png",
        "a/../b.png",
        r"win\path.png",
        "bad\0name.png",
        "bad\nline.png",
        "bad\rreturn.png",
        "bad\ttab.png",
    ] {
        assert!(
            validate_relative_path(bad).is_err(),
            "expected reject: {bad:?}"
        );
    }
    assert!(validate_relative_path("local_mirror/art/ok.png").is_ok());

    let short = MirrorAssetEntry {
        asset_id: "short".to_owned(),
        kind: AssetKind::CardArtCg,
        sha256: "a".to_owned(),
        byte_len: 1,
        logical_path: "local_mirror/art/short.png".to_owned(),
        mime_type: "image/png".to_owned(),
        sample_rate_hz: None,
        dimensions: None,
        license_tag: LicenseTag::FirstPartyProcedural,
    };
    assert_eq!(
        short.content_addressed_path("local_mirror"),
        "local_mirror/sha256/00/a"
    );
}

#[test]
fn mirror_and_lfs_totals_saturate_without_overflow() {
    let mut manifest = LocalMirrorManifest::new("local_mirror").expect("manifest");
    for (id, digest_src) in [("a", b"one".as_slice()), ("b", b"two".as_slice())] {
        manifest
            .register(MirrorAssetEntry {
                asset_id: id.to_owned(),
                kind: AssetKind::OstStem,
                sha256: sha256_hex(digest_src),
                byte_len: u64::MAX,
                logical_path: format!("local_mirror/audio/ost/{id}.ogg"),
                mime_type: "audio/ogg".to_owned(),
                sample_rate_hz: Some(48_000),
                dimensions: None,
                license_tag: LicenseTag::CommercialCleared,
            })
            .expect("register");
    }
    assert_eq!(manifest.total_bytes(), u64::MAX);
    let lfs = generate_git_lfs_manifest(&manifest, 0);
    assert_eq!(lfs.total_deduplicated_bytes, u64::MAX);
    assert_eq!(lfs.packs[0].total_bytes, u64::MAX);
}

#[test]
fn material_emissive_pulse_clamps_non_finite_and_commercial_gate_routes_uuid() {
    let recipe = build_card_material_recipe(CardMaterialInput {
        card_id: "c1".to_owned(),
        card_name: "Card".to_owned(),
        frame_kind: FrameKind::Mono(ManaColor::Blue),
        foil_treatment: FoilTreatment::AnisotropicHolographic,
        hosiery_style: HosieryStyle::SheerBlack20D,
        art_asset_id: "art.1".to_owned(),
        portrait_asset_id: "portrait.1".to_owned(),
        emissive_pulse_hz: f32::NAN,
    });
    assert_eq!(recipe.emissive_pulse_hz, 0.0);

    let recipe_inf = build_card_material_recipe(CardMaterialInput {
        card_id: "c2".to_owned(),
        card_name: "Card 2".to_owned(),
        frame_kind: FrameKind::Colorless,
        foil_treatment: FoilTreatment::Matte,
        hosiery_style: HosieryStyle::None,
        art_asset_id: "art.2".to_owned(),
        portrait_asset_id: "portrait.2".to_owned(),
        emissive_pulse_hz: f32::INFINITY,
    });
    assert_eq!(recipe_inf.emissive_pulse_hz, 0.0);

    let payload = b"ogg-reference-bytes";
    let decision = verify_and_gate_mirror_asset(
        &MirrorGateAssetInput {
            asset_id: "voice.stelle.ogg".to_owned(),
            is_audio_asset: true,
            license_tag: LicenseTag::NonCommercialOnly,
            expected_sha256_hex: sha256_hex(payload),
        },
        payload,
        DistributionProfile::Commercial,
    );
    assert_eq!(
        decision.outcome,
        MirrorGateOutcome::CommercialFallbackRerouted
    );
    assert!(!decision.direct_asset_allowed);
    assert_eq!(
        decision.resolved_target.as_deref(),
        Some(CANONICAL_NARRATOR_VOICE_ID)
    );
}

#[test]
fn card_art_audio_pipeline_source_tree_is_pure_ascii() {
    let sources = [
        ("audio.rs", include_str!("../src/audio.rs")),
        ("bevy_plugin.rs", include_str!("../src/bevy_plugin.rs")),
        ("error.rs", include_str!("../src/error.rs")),
        ("lfs.rs", include_str!("../src/lfs.rs")),
        ("lib.rs", include_str!("../src/lib.rs")),
        ("material.rs", include_str!("../src/material.rs")),
        ("mirror.rs", include_str!("../src/mirror.rs")),
        (
            "mirror_commercial_gate.rs",
            include_str!("../src/mirror_commercial_gate.rs"),
        ),
    ];
    for (name, src) in sources {
        assert!(src.is_ascii(), "non-ASCII byte in src/{name}");
    }
}
