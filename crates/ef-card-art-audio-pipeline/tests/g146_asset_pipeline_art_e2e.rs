#![forbid(unsafe_code)]
//! G146.15 end-to-end offline QA tests for `ef-card-art-audio-pipeline`:
//! - Rejects invisible/bidi format chars, blob/file/javascript schemes, and nested encodings
//! - Content-addressed SHA-256 verification and fail-closed missing-asset rejection
//! - Procedural placeholder fallback produces pure-ASCII deterministic SVG and seeds

use ef_card_art_audio_pipeline::{
    AssetKind, AssetPipelineError, LicenseTag, LocalMirrorManifest, MirrorAssetEntry,
    MirrorResolutionMode, ResolvedMirrorAsset, sha256_hex, validate_relative_path,
};

#[test]
fn mirror_path_validator_blocks_bidi_invisible_and_extra_uri_schemes() {
    validate_relative_path("local_mirror/art/g146_plate.png").expect("clean path");

    for bad in [
        "local_mirror/a\u{202E}gnp.png",
        "local_mirror/a\u{200B}.png",
        "local_mirror/a\u{00AD}.png",
        "local_mirror/a\u{FEFF}.png",
        "blob:https://evil.invalid/x",
        "file:///etc/shadow",
        "javascript:alert(1)",
        "local_mirror/a%252e%252e/b.png",
        "local_mirror/a%252f/b.png",
    ] {
        assert!(
            matches!(
                validate_relative_path(bad),
                Err(AssetPipelineError::InvalidPath { .. })
            ),
            "expected InvalidPath for {bad:?}"
        );
    }
}

#[test]
fn content_addressed_manifest_verifies_bytes_and_fallback_is_deterministic() {
    let mut manifest = LocalMirrorManifest::new("local_mirror").expect("create manifest");
    let bytes = b"g146-offline-card-art-payload";
    let digest = sha256_hex(bytes);

    manifest
        .register(MirrorAssetEntry {
            asset_id: "art.g146.sample".to_owned(),
            kind: AssetKind::CardArtCg,
            sha256: digest.clone(),
            byte_len: bytes.len() as u64,
            logical_path: "local_mirror/art/g146_sample.png".to_owned(),
            mime_type: "image/png".to_owned(),
            sample_rate_hz: None,
            dimensions: Some([512, 712]),
            license_tag: LicenseTag::FirstPartyProcedural,
        })
        .expect("register entry");

    let found = manifest
        .resolve(
            "art.g146.sample",
            AssetKind::CardArtCg,
            Some(&digest),
            MirrorResolutionMode::FailClosed,
            Some(bytes),
        )
        .expect("resolve exact bytes");
    assert!(matches!(
        found,
        ResolvedMirrorAsset::Found {
            hash_verified_bytes: true,
            ..
        }
    ));

    let mismatch = manifest.resolve(
        "art.g146.sample",
        AssetKind::CardArtCg,
        Some(&digest),
        MirrorResolutionMode::FailClosed,
        Some(b"corrupted"),
    );
    assert!(matches!(
        mismatch,
        Err(AssetPipelineError::Sha256Mismatch { .. })
    ));

    let fb_a = manifest
        .resolve(
            "art.g146.missing",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::ProceduralFallback,
            None,
        )
        .expect("fallback a");
    let fb_b = manifest
        .resolve(
            "art.g146.missing",
            AssetKind::CardArtCg,
            None,
            MirrorResolutionMode::ProceduralFallback,
            None,
        )
        .expect("fallback b");
    assert_eq!(fb_a, fb_b);
    if let ResolvedMirrorAsset::Fallback { placeholder, .. } = fb_a {
        let svg = placeholder.svg_markup.expect("svg markup");
        assert!(svg.is_ascii());
    } else {
        panic!("expected fallback variant");
    }
}
