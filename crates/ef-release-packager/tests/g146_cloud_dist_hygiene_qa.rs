#![forbid(unsafe_code)]

use ef_release_packager::{
    AssetLicenseMeta, BundleArtifactInput, BundleManifest, CloudArtifactEntry, CloudManifestError,
    CloudTargetPlatform, DistributionProfile, Platform, ReleaseArtifactSpec, ReleasePackager,
    ReleaseTarget, WASM_STATIC_MOUNT_PATH, WasmDeliveryConfig, build_cloud_distribution_manifest,
    evaluate_wasm_delivery, sha256_hex, validate_download_base_url, validate_relative_bundle_path,
    verify_cloud_artifact_bytes, verify_cloud_distribution_manifest,
};

const CANONICAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn cloud_url_and_path_validators_block_encoded_userinfo_scheme_and_bidi() {
    for bad_url in [
        "https://user%40evil.example/rel",
        "https://example.example%3a8443/rel",
        "https://example.example/%252e%252e/rel",
        "https://example.example/rel\u{202E}",
        "https://example.example/rel\u{0085}",
        "http://evil.example/rel",
        "javascript:alert(1)",
    ] {
        assert!(
            matches!(
                validate_download_base_url(bad_url),
                Err(CloudManifestError::InvalidBaseUrl(_))
            ),
            "expected URL rejection for `{bad_url:?}`"
        );
    }

    assert_eq!(
        validate_download_base_url("https://downloads.example.invalid/v1/"),
        Ok("https://downloads.example.invalid/v1".to_owned())
    );
    assert_eq!(
        validate_download_base_url("/elysianfields/"),
        Ok("/elysianfields".to_owned())
    );

    for bad_path in [
        "../secret.ogg",
        "assets/%2e%2e/secret.zip",
        "assets/%252f/secret.zip",
        "assets/file\u{202E}.zip",
        "assets/file\x07.zip",
    ] {
        assert!(validate_relative_bundle_path(bad_path).is_err());
    }
}

#[test]
fn cloud_manifest_covers_all_five_platforms_with_exact_sha256_and_size() {
    let payloads: Vec<(CloudTargetPlatform, &str, &[u8])> = vec![
        (
            CloudTargetPlatform::WindowsX86_64,
            "desktop/windows-x86_64.zip",
            b"win-bundle-bytes",
        ),
        (
            CloudTargetPlatform::MacOsArm64,
            "desktop/macos-arm64.tar.gz",
            b"mac-bundle-bytes",
        ),
        (
            CloudTargetPlatform::LinuxX86_64,
            "desktop/linux-x86_64.tar.gz",
            b"linux-bundle-bytes",
        ),
        (
            CloudTargetPlatform::WasmWeb,
            "wasm/elysianfields.tar.gz",
            b"wasm-bundle-bytes",
        ),
        (
            CloudTargetPlatform::AndroidApk,
            "android/elysian-fields.apk",
            b"android-apk-bytes",
        ),
    ];

    let entries: Vec<CloudArtifactEntry> = payloads
        .iter()
        .map(|(platform, rel, bytes)| CloudArtifactEntry {
            platform: *platform,
            relative_path: (*rel).to_owned(),
            size_bytes: bytes.len() as u64,
            sha256: sha256_hex(bytes),
        })
        .collect();

    let manifest = build_cloud_distribution_manifest(
        "1.0.0",
        "https://downloads.example.invalid/releases/v1.0.0",
        &entries,
        true,
    )
    .expect("complete 5-platform manifest");
    verify_cloud_distribution_manifest(&manifest, true).expect("manifest verifies");

    for (entry, (_, _, bytes)) in entries.iter().zip(payloads.iter()) {
        verify_cloud_artifact_bytes(entry, bytes).expect("exact sha256 and size");
        assert!(verify_cloud_artifact_bytes(entry, b"tampered").is_err());
    }

    // Core Wasm bundle preserves the /elysianfields static mount contract.
    let wasm_bundle = BundleManifest::build(
        "1.0.0",
        Platform::Wasm,
        Some(WASM_STATIC_MOUNT_PATH),
        &[BundleArtifactInput {
            path: "pkg/elysian_fields.wasm".to_owned(),
            kind: ef_release_packager::ArtifactKind::WasmModule,
            contents: b"wasm".to_vec(),
            executable: false,
        }],
    )
    .expect("wasm bundle manifest");
    wasm_bundle.verify_integrity().expect("wasm integrity");
}

#[test]
fn commercial_packager_blocks_non_commercial_wiki_ogg_and_wasm_checklist_blocks_schemes() {
    let packager = ReleasePackager::new("1.0.0", DistributionProfile::Commercial);
    let artifacts = vec![
        ReleaseArtifactSpec {
            path: "bin/elysian-fields".to_owned(),
            bytes: b"bin".to_vec(),
            license: AssetLicenseMeta::first_party("MIT"),
            offline_self_contained: true,
        },
        ReleaseArtifactSpec {
            path: "audio/wiki_clone_sample.ogg".to_owned(),
            bytes: b"ogg".to_vec(),
            license: AssetLicenseMeta::non_commercial_cloned_voice(
                "CC-BY-NC-4.0",
                "Non-commercial wiki voice clone",
                CANONICAL_NARRATOR_UUID,
            ),
            offline_self_contained: true,
        },
    ];

    let report = packager.evaluate_licenses(&artifacts);
    assert!(!report.passed);
    assert_eq!(report.violations.len(), 1);
    assert!(
        packager
            .package_target(ReleaseTarget::DesktopLinux, &artifacts, None)
            .is_err()
    );

    let mut cfg = WasmDeliveryConfig::compliant_default();
    cfg.referenced_urls
        .push("s3://bucket/pkg/game.wasm".to_owned());
    cfg.referenced_urls.push("file:///etc/passwd".to_owned());
    cfg.referenced_urls
        .push("blob:https://evil.example/x".to_owned());
    cfg.referenced_urls.push("./good\u{202E}.js".to_owned());
    let checklist = evaluate_wasm_delivery(&cfg);
    assert!(!checklist.all_passed);
    assert_eq!(checklist.external_cdn_urls.len(), 4);
}
