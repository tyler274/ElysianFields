#![forbid(unsafe_code)]

use ef_release_packager::{
    CloudArtifactEntry, CloudTargetPlatform, MAX_SINGLE_CLOUD_ARTIFACT_BYTES, Platform,
    WASM_STATIC_MOUNT_PATH, build_cloud_distribution_manifest, check_cloud_size_caps_pure,
    render_canonical_cloud_manifest_json, sha256_hex, validate_download_base_url,
    validate_mount_path, validate_relative_bundle_path, verify_cloud_distribution_manifest,
    verify_nist_vectors,
};

#[test]
fn release_path_and_url_validators_block_bidi_and_percent_encoding() {
    assert!(validate_relative_bundle_path("bin/elysian-fields").is_ok());
    for bad in [
        "",
        "/abs/path",
        "a/../b",
        "a\\b",
        "a\u{202E}b",
        "a\u{200B}b",
        "a%2eb",
        "a%2fb",
        "a%5cb",
        "a%00b",
        "a%25b",
        "a%3ab",
        "a%40b",
        "http:evil",
    ] {
        assert!(
            validate_relative_bundle_path(bad).is_err(),
            "expected rejection for path: {bad:?}"
        );
    }

    assert!(validate_download_base_url("https://releases.example.com/v1").is_ok());
    assert!(validate_download_base_url("javascript:alert(1)").is_err());
    assert!(validate_download_base_url("https://user%40host.example/v1").is_err());
    assert!(validate_download_base_url("https://host.example/v1\u{202E}").is_err());
    assert!(validate_mount_path(Platform::Wasm, Some(WASM_STATIC_MOUNT_PATH)).is_ok());
    assert!(validate_mount_path(Platform::Wasm, Some("/wrong")).is_err());
}

#[test]
fn cloud_manifest_sha256_and_size_caps_are_deterministic_and_overflow_safe() {
    assert!(verify_nist_vectors());
    assert!(check_cloud_size_caps_pure(1, MAX_SINGLE_CLOUD_ARTIFACT_BYTES + 1, 0).is_none());
    assert!(check_cloud_size_caps_pure(1, 1, u64::MAX).is_none());

    let artifacts: Vec<CloudArtifactEntry> = CloudTargetPlatform::ALL
        .into_iter()
        .map(|platform| CloudArtifactEntry {
            platform,
            relative_path: format!("{}/app.bin", platform.slug()),
            size_bytes: 64,
            sha256: sha256_hex(platform.slug().as_bytes()),
        })
        .collect();
    let m1 =
        build_cloud_distribution_manifest("1.0.0", "https://cdn.example.com/ef", &artifacts, true)
            .expect("manifest build");
    let m2 =
        build_cloud_distribution_manifest("1.0.0", "https://cdn.example.com/ef", &artifacts, true)
            .expect("manifest rebuild");
    assert_eq!(m1.manifest_sha256, m2.manifest_sha256);
    assert!(verify_cloud_distribution_manifest(&m1, true).is_ok());
    let json1 = render_canonical_cloud_manifest_json(&m1).expect("canonical json");
    let json2 = render_canonical_cloud_manifest_json(&m2).expect("canonical json");
    assert_eq!(json1, json2);
}
