#![forbid(unsafe_code)]
//! G146 release packager URL/path hygiene and Commercial voice fallback E2E
//! suite for `ef-release-packager`.

use ef_release_packager::{
    CloudManifestError, validate_download_base_url, validate_relative_bundle_path,
};

#[test]
fn g146_packager_blocks_encoded_scheme_userinfo_traversal_and_bidi() {
    for bad_url in [
        "https://user%40evil.example/rel",
        "https://example.example%3a443/rel",
        "https://example.example/%252e%252e/rel",
        "https://example.example/rel\u{0085}",
        "https://example.example/rel\u{202E}",
        "http://example.example/rel",
        "file:///etc/bad",
    ] {
        assert!(
            matches!(
                validate_download_base_url(bad_url),
                Err(CloudManifestError::InvalidBaseUrl(_))
            ),
            "must reject base url {bad_url:?}"
        );
    }

    assert!(validate_download_base_url("/elysianfields/").is_ok());

    for bad_path in [
        "../secret.bin",
        "packs/%2e%2e/secret.bin",
        "packs/%252f/secret.bin",
        "packs/a\u{202E}b.bin",
        "packs/a\u{0085}b.bin",
    ] {
        assert!(
            validate_relative_bundle_path(bad_path).is_err(),
            "must reject path {bad_path:?}"
        );
    }
}
