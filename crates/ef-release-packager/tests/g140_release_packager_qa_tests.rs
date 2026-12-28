//! Integration QA tests for `ef-release-packager` covering FIPS 180-4 SHA-256
//! integrity checks, zero-traversal/no-absolute-path bundle validation, 5-platform
//! target manifest determinism, and clean-room showcase JSON output.

#![forbid(unsafe_code)]

use ef_release_packager::{
    ALL_CLOUD_PLATFORMS_MASK, CloudArtifactEntry, CloudManifestError, CloudTargetPlatform,
    MAX_SINGLE_CLOUD_ARTIFACT_BYTES, MAX_TOTAL_CLOUD_ARTIFACT_BYTES, NIST_SHA256_ABC,
    NIST_SHA256_EMPTY, PackagerError, Platform, WASM_STATIC_MOUNT_PATH,
    build_cloud_distribution_manifest, check_cloud_size_caps_pure, is_platform_mask_complete,
    render_canonical_cloud_manifest_json, run_release_packager_showcase,
    run_release_packager_showcase_json, sha256_hex, validate_download_base_url,
    validate_mount_path, validate_relative_bundle_path, validate_sha256_hex, validate_version,
    verify_cloud_artifact_bytes, verify_cloud_distribution_manifest, verify_nist_vectors,
    verify_sha256,
};

fn five_platform_entries() -> Vec<CloudArtifactEntry> {
    [
        (
            CloudTargetPlatform::LinuxX86_64,
            "linux-x86_64/app-linux.tar.gz",
            b"linux-payload".as_slice(),
        ),
        (
            CloudTargetPlatform::MacOsArm64,
            "macos-arm64/app-macos.tar.gz",
            b"macos-payload".as_slice(),
        ),
        (
            CloudTargetPlatform::WindowsX86_64,
            "windows-x86_64/app-windows.zip",
            b"windows-payload".as_slice(),
        ),
        (
            CloudTargetPlatform::AndroidApk,
            "android-apk/app-android.apk",
            b"android-payload".as_slice(),
        ),
        (
            CloudTargetPlatform::WasmWeb,
            "wasm-web/app-wasm.tar.gz",
            b"wasm-payload".as_slice(),
        ),
    ]
    .into_iter()
    .map(|(platform, path, bytes)| CloudArtifactEntry {
        platform,
        relative_path: path.to_owned(),
        size_bytes: u64::try_from(bytes.len()).expect("fits in u64"),
        sha256: sha256_hex(bytes),
    })
    .collect()
}

#[test]
fn digest_vectors_checksum_validation_and_size_caps_hold() {
    assert!(verify_nist_vectors());
    assert_eq!(sha256_hex(b""), NIST_SHA256_EMPTY);
    assert_eq!(sha256_hex(b"abc"), NIST_SHA256_ABC);

    assert!(validate_sha256_hex(NIST_SHA256_ABC).is_ok());
    assert!(matches!(
        validate_sha256_hex(&NIST_SHA256_ABC.to_ascii_uppercase()),
        Err(PackagerError::InvalidSha256Hex(_))
    ));
    assert!(matches!(
        validate_sha256_hex("deadbeef"),
        Err(PackagerError::InvalidSha256Hex(_))
    ));

    assert!(verify_sha256("abc.bin", b"abc", NIST_SHA256_ABC).is_ok());
    assert!(matches!(
        verify_sha256("abc.bin", b"abd", NIST_SHA256_ABC),
        Err(PackagerError::ChecksumMismatch { .. })
    ));

    assert!(is_platform_mask_complete(ALL_CLOUD_PLATFORMS_MASK));
    assert!(!is_platform_mask_complete(ALL_CLOUD_PLATFORMS_MASK ^ 1));
    assert_eq!(check_cloud_size_caps_pure(1, 1024, 2048), Some(3072));
    assert_eq!(
        check_cloud_size_caps_pure(1, MAX_SINGLE_CLOUD_ARTIFACT_BYTES + 1, 0),
        None
    );
    assert_eq!(
        check_cloud_size_caps_pure(1, 1, MAX_TOTAL_CLOUD_ARTIFACT_BYTES),
        None
    );
}

#[test]
fn relative_path_guards_block_absolute_and_traversal_leaks() {
    assert!(validate_relative_bundle_path("bin/elysianfields").is_ok());
    assert!(validate_relative_bundle_path("assets/manifest.json").is_ok());

    for unsafe_path in [
        "",
        "/etc/passwd",
        "/usr/local/bin/app",
        "../secret.bin",
        "assets/../../escape",
        "assets\\windows\\path.bin",
        "C:\\Windows\\System32\\cmd.exe",
        "C:/Program Files/app.exe",
        "null\0byte",
    ] {
        assert!(
            matches!(
                validate_relative_bundle_path(unsafe_path),
                Err(PackagerError::PathTraversal { .. })
            ),
            "expected rejection for {unsafe_path:?}"
        );
    }

    assert!(validate_version("1.4.0").is_ok());
    assert!(validate_version("").is_err());
    assert!(validate_version("../1.0.0").is_err());

    assert!(validate_mount_path(Platform::Wasm, Some(WASM_STATIC_MOUNT_PATH)).is_ok());
    assert!(matches!(
        validate_mount_path(Platform::Wasm, Some("/wrong-mount")),
        Err(PackagerError::InvalidWasmMount { .. })
    ));
}

#[test]
fn cloud_manifest_target_validation_and_showcase_determinism() {
    let entries = five_platform_entries();
    let mut reversed = entries.clone();
    reversed.reverse();

    let m_a = build_cloud_distribution_manifest(
        "2.0.0",
        "https://downloads.example.invalid/releases/v2.0.0/",
        &entries,
        true,
    )
    .expect("manifest a");
    let m_b = build_cloud_distribution_manifest(
        "2.0.0",
        "https://downloads.example.invalid/releases/v2.0.0",
        &reversed,
        true,
    )
    .expect("manifest b");
    assert_eq!(m_a, m_b);
    assert_eq!(
        render_canonical_cloud_manifest_json(&m_a).expect("json a"),
        render_canonical_cloud_manifest_json(&m_b).expect("json b")
    );
    assert!(verify_cloud_distribution_manifest(&m_a, true).is_ok());
    assert!(verify_cloud_artifact_bytes(&entries[0], b"linux-payload").is_ok());
    assert!(matches!(
        verify_cloud_artifact_bytes(&entries[0], b"linux-tampered"),
        Err(CloudManifestError::Sha256Mismatch { .. })
    ));

    // Unsafe base URLs and missing platform fail closed.
    assert!(validate_download_base_url("http://insecure.example.invalid/dl").is_err());
    assert!(matches!(
        build_cloud_distribution_manifest(
            "2.0.0",
            "https://downloads.example.invalid/releases/v2.0.0",
            &entries[..4],
            true
        ),
        Err(CloudManifestError::IncompletePlatforms { .. })
    ));

    let mut tampered = m_a;
    tampered.manifest_sha256 = "f".repeat(64);
    assert!(matches!(
        verify_cloud_distribution_manifest(&tampered, true),
        Err(CloudManifestError::ManifestDigestMismatch { .. })
    ));

    // Showcase report and JSON are deterministic, pure ASCII, and free of absolute home/tmp paths.
    let rep_a = run_release_packager_showcase();
    let rep_b = run_release_packager_showcase();
    assert_eq!(rep_a, rep_b);
    let json = run_release_packager_showcase_json();
    assert!(json.is_ascii());
    assert!(!json.contains(concat!("/", "ho", "me/")));
    assert!(!json.contains(concat!("/", "t", "mp/")));
}
