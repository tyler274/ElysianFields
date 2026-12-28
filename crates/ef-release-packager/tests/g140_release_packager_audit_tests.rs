#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-release-packager`.

use ef_release_packager::{
    ALLOWED_SPDX_LICENSES, CloudArtifactEntry, CloudManifestError, CloudTargetPlatform,
    WasmDeliveryConfig, build_cloud_distribution_manifest, evaluate_spdx_expression,
    evaluate_wasm_delivery, sha256_hex, validate_download_base_url,
    verify_cloud_distribution_manifest,
};

#[test]
fn spdx_parser_rejects_excessive_parenthesis_nesting() {
    let deep = format!("{}MIT{}", "(".repeat(64), ")".repeat(64));
    let err = evaluate_spdx_expression(&deep, ALLOWED_SPDX_LICENSES)
        .expect_err("deeply nested SPDX expression must fail closed");
    assert!(err.contains("depth"));

    assert_eq!(
        evaluate_spdx_expression("((MIT OR Apache-2.0) AND Zlib)", ALLOWED_SPDX_LICENSES),
        Ok(true)
    );
}

#[test]
fn cloud_manifest_rejects_encoded_traversal_and_schema_mismatch() {
    for bad_url in [
        "https://cdn.example.com/%2e%2e/secret",
        "/elysianfields/%2E%2E/admin",
        "https://cdn.example.com/a%2fb",
        "https://cdn.example.com/a%5cb",
    ] {
        assert!(
            matches!(
                validate_download_base_url(bad_url),
                Err(CloudManifestError::InvalidBaseUrl(_))
            ),
            "expected encoded traversal rejection for `{bad_url}`"
        );
    }

    let entry = CloudArtifactEntry {
        platform: CloudTargetPlatform::LinuxX86_64,
        relative_path: "bin/app.tar.gz".to_owned(),
        size_bytes: 3,
        sha256: sha256_hex(b"abc"),
    };
    let mut manifest =
        build_cloud_distribution_manifest("1.0.0", "https://cdn.example.com/rel", &[entry], false)
            .expect("valid manifest");
    manifest.schema_version = 99;
    assert!(matches!(
        verify_cloud_distribution_manifest(&manifest, false),
        Err(CloudManifestError::InvalidVersion(_))
    ));
}

#[test]
fn wasm_delivery_blocks_data_and_javascript_urls() {
    let mut cfg = WasmDeliveryConfig::compliant_default();
    cfg.referenced_urls.push("javascript:alert(1)".to_owned());
    cfg.referenced_urls
        .push("data:text/html,<script>alert(1)</script>".to_owned());
    let checklist = evaluate_wasm_delivery(&cfg);
    assert!(!checklist.all_passed);
    assert_eq!(checklist.external_cdn_urls.len(), 2);
}
