#![forbid(unsafe_code)]

use ef_release_packager::{
    DistributionProfile, ReleasePackager, ReleaseTarget, sha256_hex, synthetic_target_artifacts,
    validate_download_base_url, validate_relative_bundle_path, validate_sha256_hex,
};

#[test]
fn bundle_paths_and_cloud_urls_reject_c1_invisible_bidi_and_double_encoding() {
    assert!(validate_relative_bundle_path("pkg/app.wasm").is_ok());
    for bad in [
        "pkg/../secret.wasm",
        "pkg/%2e%2e/secret.wasm",
        "pkg/%252e%252e/secret.wasm",
        "pkg/%2f/evil.wasm",
        "pkg/%5c/evil.wasm",
        "pkg/%00.wasm",
        "pkg/app\u{0085}.wasm",
        "pkg/app\u{00AD}.wasm",
        "pkg/app\u{061C}.wasm",
        "pkg/app\u{180E}.wasm",
        "pkg/app\u{2060}.wasm",
        "pkg/app\u{2063}.wasm",
        "pkg/app\u{202E}.wasm",
        "pkg/app\u{FEFF}.wasm",
    ] {
        assert!(
            validate_relative_bundle_path(bad).is_err(),
            "expected rejection for path {bad:?}"
        );
    }

    assert!(validate_download_base_url("https://cdn.example.invalid/releases/v1").is_ok());
    for bad_url in [
        "https://cdn.example.invalid/%252e%252e/v1",
        "https://cdn.example.invalid/v1\u{0085}",
        "https://cdn.example.invalid/v1\u{00AD}",
        "https://cdn.example.invalid/v1\u{061C}",
        "https://cdn.example.invalid/v1\u{180E}",
        "https://cdn.example.invalid/v1\u{2060}",
        "https://cdn.example.invalid/v1\u{202E}",
        "http://example.invalid/v1",
        "javascript:alert(1)",
    ] {
        assert!(
            validate_download_base_url(bad_url).is_err(),
            "expected rejection for URL {bad_url:?}"
        );
    }
}

#[test]
fn digest_validation_and_commercial_packager_license_gate_hold() {
    let digest = sha256_hex(b"abc");
    assert!(validate_sha256_hex(&digest).is_ok());
    assert!(validate_sha256_hex("deadbeef").is_err());

    let packager = ReleasePackager::new("0.1.0", DistributionProfile::Commercial);
    let artifacts = synthetic_target_artifacts(ReleaseTarget::BrowserWasm, "0.1.0");
    let report = packager.evaluate_licenses(&artifacts);
    assert!(report.passed);
}
