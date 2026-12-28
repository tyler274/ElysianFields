#![forbid(unsafe_code)]

use ef_release_packager::{
    ArtifactKind, BundleArtifactInput, BundleManifest, Platform, WASM_STATIC_MOUNT_PATH, fnv1a64,
    fnv1a64_hex, sha256_bytes, sha256_hex, validate_relative_bundle_path, validate_version,
};

#[test]
fn packager_delegates_digests_and_rejects_encoded_nul_or_traversal_paths() {
    let sample = b"release-packager-digest-check";
    assert_eq!(sha256_bytes(sample), ef_core::digest::sha256(sample));
    assert_eq!(sha256_hex(sample), ef_core::digest::sha256_hex(sample));
    assert_eq!(fnv1a64(sample), ef_core::digest::fnv1a_64(sample));
    assert_eq!(
        fnv1a64_hex(sample),
        format!("{:016x}", ef_core::digest::fnv1a_64(sample))
    );

    for bad in [
        "",
        "/abs/bin",
        "dir/trailing/",
        "dir\\file",
        "dir/%2e%2e/escape",
        "dir/%2f/escape",
        "dir/%5c/escape",
        "dir/file%00.bin",
        "dir/./file",
        "dir/../file",
        "C:/file.exe",
    ] {
        assert!(
            validate_relative_bundle_path(bad).is_err(),
            "expected bundle path rejection for {bad:?}"
        );
    }

    assert!(validate_version("1.0.0-rc.1").is_ok());
    assert!(validate_version("1..0").is_err());
    assert!(validate_version("").is_err());
}

#[test]
fn bundle_manifest_is_order_independent_and_detects_single_byte_tamper() {
    let a = BundleArtifactInput {
        path: "bin/elysian-fields.wasm".to_owned(),
        kind: ArtifactKind::WasmModule,
        contents: b"wasm-payload-v1".to_vec(),
        executable: false,
    };
    let b = BundleArtifactInput {
        path: "web/index.html".to_owned(),
        kind: ArtifactKind::WebAsset,
        contents: b"<!doctype html>".to_vec(),
        executable: false,
    };

    let m1 = BundleManifest::build(
        "0.1.0",
        Platform::Wasm,
        Some(WASM_STATIC_MOUNT_PATH),
        &[a.clone(), b.clone()],
    )
    .expect("build m1");
    let m2 = BundleManifest::build(
        "0.1.0",
        Platform::Wasm,
        Some(WASM_STATIC_MOUNT_PATH),
        &[b, a],
    )
    .expect("build m2");
    assert_eq!(m1, m2);
    assert_eq!(m1.manifest_sha256, m2.manifest_sha256);

    let mut tampered = m1;
    tampered.entries[0].size_bytes += 1;
    assert!(tampered.verify_integrity().is_err());
}
