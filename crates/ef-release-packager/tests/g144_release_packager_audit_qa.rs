#![forbid(unsafe_code)]
//! Audit QA tests for `ef-release-packager` path-traversal rejection,
//! percent-encoded NUL blocking, and manifest header integrity verification.

use ef_release_packager::{
    ArtifactKind, BundleArtifactInput, BundleManifest, Platform, WASM_STATIC_MOUNT_PATH,
    validate_download_base_url, validate_relative_bundle_path,
};

#[test]
fn path_and_url_validators_reject_traversal_and_encoded_nul() {
    for bad_path in [
        "",
        "/abs/path",
        "dir/",
        "../escape",
        "dir/../escape",
        "dir/./file",
        "dir\\file",
        "C:file",
        "dir/file%2e%2e",
        "dir/file%2fname",
        "dir/file%5cname",
        "dir/file%00.wasm",
        "dir/file\0.wasm",
    ] {
        assert!(
            validate_relative_bundle_path(bad_path).is_err(),
            "expected path rejection for {bad_path:?}"
        );
    }
    assert!(validate_relative_bundle_path("pkg/elysian_fields.wasm").is_ok());

    for bad_url in [
        "",
        "javascript:alert(1)",
        "data:text/plain,abc",
        "http://example.com/releases",
        "https://user:pass@example.com/releases",
        "https://example.com/releases/../secret",
        "https://example.com/releases%00/bin",
        "https://example.com/releases%2e%2e/bin",
        "https://example.com/releases?token=1",
        "https://example.com/releases#frag",
        "//evil.example.com/releases",
        "/",
    ] {
        assert!(
            validate_download_base_url(bad_url).is_err(),
            "expected URL rejection for {bad_url:?}"
        );
    }
    assert!(validate_download_base_url("https://cdn.example.com/releases/v1").is_ok());
    assert!(validate_download_base_url("http://127.0.0.1:8080/releases").is_ok());
    assert!(validate_download_base_url("/elysianfields/releases").is_ok());
}

#[test]
fn bundle_manifest_verify_integrity_rejects_tampered_header_fields() {
    let manifest = BundleManifest::build(
        "1.0.0",
        Platform::Wasm,
        Some(WASM_STATIC_MOUNT_PATH),
        &[BundleArtifactInput {
            path: "pkg/elysian_fields.wasm".to_owned(),
            kind: ArtifactKind::WasmModule,
            contents: b"wasm-bytes".to_vec(),
            executable: false,
        }],
    )
    .expect("valid manifest");
    assert!(manifest.verify_integrity().is_ok());

    let mut bad_schema = manifest.clone();
    bad_schema.schema_version = 999;
    assert!(
        bad_schema.verify_integrity().is_err(),
        "tampered schema_version must be rejected"
    );

    let mut bad_app = manifest.clone();
    bad_app.app_name = "tampered-app".to_owned();
    assert!(
        bad_app.verify_integrity().is_err(),
        "tampered app_name must be rejected"
    );

    let mut bad_triple = manifest.clone();
    bad_triple.target_triple = "wrong-triple".to_owned();
    assert!(
        bad_triple.verify_integrity().is_err(),
        "tampered target_triple must be rejected"
    );

    let mut bad_archive = manifest;
    bad_archive.archive_name = "wrong-archive.tar.gz".to_owned();
    assert!(
        bad_archive.verify_integrity().is_err(),
        "tampered archive_name must be rejected"
    );
}
