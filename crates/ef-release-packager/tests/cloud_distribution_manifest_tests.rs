//! Integration tests for deterministic 5-platform cloud distribution manifests.

use ef_release_packager::{
    CloudArtifactEntry, CloudManifestError, CloudTargetPlatform, MAX_CLOUD_ARTIFACTS,
    MAX_SINGLE_CLOUD_ARTIFACT_BYTES, build_cloud_distribution_manifest,
    render_canonical_cloud_manifest_json, sha256_hex, validate_download_base_url,
    verify_cloud_artifact_bytes, verify_cloud_distribution_manifest,
};

fn sample_entries() -> Vec<CloudArtifactEntry> {
    let specs = [
        (
            CloudTargetPlatform::AndroidApk,
            "android-apk/elysianfields-android.apk",
            b"android-bytes".as_slice(),
        ),
        (
            CloudTargetPlatform::WasmWeb,
            "wasm-web/elysianfields-wasm-web.tar.gz",
            b"wasm-bytes".as_slice(),
        ),
        (
            CloudTargetPlatform::LinuxX86_64,
            "linux-x86_64/elysianfields-linux-x86_64.tar.gz",
            b"linux-bytes".as_slice(),
        ),
        (
            CloudTargetPlatform::MacOsArm64,
            "macos-arm64/elysianfields-macos-arm64.tar.gz",
            b"macos-bytes".as_slice(),
        ),
        (
            CloudTargetPlatform::WindowsX86_64,
            "windows-x86_64/elysianfields-windows-x86_64.zip",
            b"windows-bytes".as_slice(),
        ),
    ];
    specs
        .into_iter()
        .map(|(platform, path, payload)| CloudArtifactEntry {
            platform,
            relative_path: path.to_owned(),
            size_bytes: payload.len() as u64,
            sha256: sha256_hex(payload),
        })
        .collect()
}

#[test]
fn five_platform_manifest_is_deterministic_across_input_order() {
    let entries_a = sample_entries();
    let mut entries_b = entries_a.clone();
    entries_b.reverse();

    let m_a = build_cloud_distribution_manifest(
        "1.2.3",
        "https://downloads.example.invalid/releases/v1.2.3/",
        &entries_a,
        true,
    )
    .expect("valid manifest A");
    let m_b = build_cloud_distribution_manifest(
        "1.2.3",
        "https://downloads.example.invalid/releases/v1.2.3",
        &entries_b,
        true,
    )
    .expect("valid manifest B");

    assert_eq!(m_a.artifacts.len(), 5);
    assert_eq!(m_a, m_b);
    assert_eq!(
        render_canonical_cloud_manifest_json(&m_a).expect("json A"),
        render_canonical_cloud_manifest_json(&m_b).expect("json B")
    );
    assert!(verify_cloud_distribution_manifest(&m_a, true).is_ok());

    // Tampered manifest digest fails closed.
    let mut tampered = m_a;
    tampered.manifest_sha256 = "0".repeat(64);
    assert!(matches!(
        verify_cloud_distribution_manifest(&tampered, true),
        Err(CloudManifestError::ManifestDigestMismatch { .. })
    ));
}

#[test]
fn verifies_artifact_bytes_and_rejects_sha256_mismatch() {
    let entries = sample_entries();
    let wasm = entries
        .iter()
        .find(|e| e.platform == CloudTargetPlatform::WasmWeb)
        .expect("wasm entry");
    assert!(verify_cloud_artifact_bytes(wasm, b"wasm-bytes").is_ok());
    assert!(matches!(
        verify_cloud_artifact_bytes(wasm, b"wasm-BYTeS"),
        Err(CloudManifestError::Sha256Mismatch { .. })
    ));
}

#[test]
fn rejects_unsafe_urls_traversal_and_incomplete_or_duplicate_platforms() {
    for bad_url in [
        "",
        "javascript:alert(1)",
        "http://example.invalid/releases",
        "https://user:pass@example.invalid/releases",
        "https://example.invalid/releases?token=secret",
        "https://example.invalid/releases/../secret",
        "https://example.invalid/releases\r\nX-Injected: 1",
        "/releases/../secret",
        "//evil.invalid/releases",
    ] {
        assert!(
            validate_download_base_url(bad_url).is_err(),
            "expected rejection for {bad_url:?}"
        );
    }
    assert!(validate_download_base_url("/releases/v1.0.0").is_ok());
    assert!(validate_download_base_url("http://127.0.0.1:8080/releases").is_ok());

    let mut entries = sample_entries();
    entries[0].relative_path = "../escape.apk".to_owned();
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", "https://example.invalid/r", &entries, true),
        Err(CloudManifestError::InvalidArtifactPath(_))
    ));

    let missing = &sample_entries()[..4];
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", "https://example.invalid/r", missing, true),
        Err(CloudManifestError::IncompletePlatforms { .. })
    ));

    let mut dup = sample_entries();
    dup[1].platform = dup[0].platform;
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", "https://example.invalid/r", &dup, false),
        Err(CloudManifestError::DuplicatePlatform { .. })
    ));
}

#[test]
fn rejects_artifact_count_and_size_cap_violations() {
    let mut entries = sample_entries();
    entries[0].size_bytes = MAX_SINGLE_CLOUD_ARTIFACT_BYTES + 1;
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", "https://example.invalid/r", &entries, true),
        Err(CloudManifestError::ArtifactTooLarge { .. })
    ));

    let mut too_many = Vec::new();
    for i in 0..=MAX_CLOUD_ARTIFACTS {
        too_many.push(CloudArtifactEntry {
            platform: CloudTargetPlatform::LinuxX86_64,
            relative_path: format!("linux-x86_64/part-{i}.tar.gz"),
            size_bytes: 1,
            sha256: sha256_hex(b"a"),
        });
    }
    assert!(matches!(
        build_cloud_distribution_manifest("1.0.0", "https://example.invalid/r", &too_many, false),
        Err(CloudManifestError::TooManyArtifacts { .. })
    ));
}
