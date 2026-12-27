#![forbid(unsafe_code)]

use m1_web_delivery::csp::{
    CspSurface, CspViolation, MV3_POPUP_CSP, WEB_APP_CSP, parse_and_verify_csp,
};
use m1_web_delivery::subpath::{MOUNT_PREFIX, NormalizedOrigin, SubpathError, SubpathMount};
use m1_web_delivery::{
    COEP_HEADER_NAME, COEP_REQUIRE_CORP, COOP_HEADER_NAME, COOP_SAME_ORIGIN, CORP_HEADER_NAME,
    CORP_SAME_ORIGIN, CrossOriginIsolationViolation, DEFAULT_BUNDLE_CHUNK_BYTES,
    DEFAULT_CACHE_TTL_SECONDS, DEFAULT_WASM_BUNDLE_BUDGET_BYTES, MAX_BUNDLE_CHUNK_BYTES,
    MAX_CACHE_TTL_SECONDS, MAX_WASM_BUNDLE_BYTES, MIN_BUNDLE_CHUNK_BYTES, MIN_CACHE_TTL_SECONDS,
    WEB_DELIVERY_BOUNDS_KANI_HARNESS_COUNT, WEB_DELIVERY_MOUNT_PREFIX, WebDeliveryBoundsError,
    build_isolation_headers, clamp_bundle_chunk_bytes_pure, clamp_cache_ttl_seconds_pure,
    clamp_wasm_bundle_bytes_pure, compute_bundle_chunk_count_checked_pure,
    compute_bundle_chunk_count_clamped_pure, validate_cache_ttl_seconds_pure,
    validate_wasm_bundle_bytes_pure, verify_isolation_headers,
};

#[test]
fn bundle_budget_cache_ttl_and_chunk_sizing_bounds_fail_closed() {
    assert_eq!(WEB_DELIVERY_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(WEB_DELIVERY_MOUNT_PREFIX, MOUNT_PREFIX);
    assert_eq!(MIN_CACHE_TTL_SECONDS, 0);
    assert_eq!(DEFAULT_CACHE_TTL_SECONDS, 3_600);
    assert_eq!(MAX_CACHE_TTL_SECONDS, 31_536_000);
    assert_eq!(DEFAULT_WASM_BUNDLE_BUDGET_BYTES, 8 * 1024 * 1024);
    assert_eq!(MAX_WASM_BUNDLE_BYTES, 16 * 1024 * 1024);
    assert_eq!(MIN_BUNDLE_CHUNK_BYTES, 64 * 1024);
    assert_eq!(DEFAULT_BUNDLE_CHUNK_BYTES, 512 * 1024);
    assert_eq!(MAX_BUNDLE_CHUNK_BYTES, 4 * 1024 * 1024);

    assert_eq!(clamp_wasm_bundle_bytes_pure(0), 0);
    assert_eq!(
        clamp_wasm_bundle_bytes_pure(u64::MAX),
        MAX_WASM_BUNDLE_BYTES
    );
    assert_eq!(
        validate_wasm_bundle_bytes_pure(MAX_WASM_BUNDLE_BYTES),
        Ok(MAX_WASM_BUNDLE_BYTES)
    );
    assert_eq!(
        validate_wasm_bundle_bytes_pure(MAX_WASM_BUNDLE_BYTES + 1),
        Err(WebDeliveryBoundsError::BundleExceedsBudget {
            size_bytes: MAX_WASM_BUNDLE_BYTES + 1,
            max_bytes: MAX_WASM_BUNDLE_BYTES,
        })
    );

    assert_eq!(clamp_cache_ttl_seconds_pure(0), 0);
    assert_eq!(
        clamp_cache_ttl_seconds_pure(u32::MAX),
        MAX_CACHE_TTL_SECONDS
    );
    assert_eq!(
        validate_cache_ttl_seconds_pure(MAX_CACHE_TTL_SECONDS),
        Ok(MAX_CACHE_TTL_SECONDS)
    );
    assert_eq!(
        validate_cache_ttl_seconds_pure(MAX_CACHE_TTL_SECONDS + 1),
        Err(WebDeliveryBoundsError::InvalidCacheTtlSeconds {
            requested: MAX_CACHE_TTL_SECONDS + 1,
            max: MAX_CACHE_TTL_SECONDS,
        })
    );

    assert_eq!(clamp_bundle_chunk_bytes_pure(0), MIN_BUNDLE_CHUNK_BYTES);
    assert_eq!(
        clamp_bundle_chunk_bytes_pure(u64::MAX),
        MAX_BUNDLE_CHUNK_BYTES
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(0, DEFAULT_BUNDLE_CHUNK_BYTES),
        Ok(0)
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(
            DEFAULT_BUNDLE_CHUNK_BYTES + 1,
            DEFAULT_BUNDLE_CHUNK_BYTES
        ),
        Ok(2)
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(
            MAX_WASM_BUNDLE_BYTES + 1,
            DEFAULT_BUNDLE_CHUNK_BYTES
        ),
        Err(WebDeliveryBoundsError::BundleExceedsBudget {
            size_bytes: MAX_WASM_BUNDLE_BYTES + 1,
            max_bytes: MAX_WASM_BUNDLE_BYTES,
        })
    );
    assert_eq!(
        compute_bundle_chunk_count_checked_pure(1024, MIN_BUNDLE_CHUNK_BYTES - 1),
        Err(WebDeliveryBoundsError::InvalidChunkSizeBytes {
            requested: MIN_BUNDLE_CHUNK_BYTES - 1,
            min: MIN_BUNDLE_CHUNK_BYTES,
            max: MAX_BUNDLE_CHUNK_BYTES,
        })
    );
    assert_eq!(
        compute_bundle_chunk_count_clamped_pure(u64::MAX, u64::MAX),
        MAX_WASM_BUNDLE_BYTES / MAX_BUNDLE_CHUNK_BYTES
    );
    assert_eq!(
        compute_bundle_chunk_count_clamped_pure(u64::MAX, 0),
        MAX_WASM_BUNDLE_BYTES / MIN_BUNDLE_CHUNK_BYTES
    );
}

#[test]
fn strict_csp_verification_blocks_unsafe_and_duplicate_directives() {
    let web_a = parse_and_verify_csp(WEB_APP_CSP, CspSurface::WebApp).expect("canonical web CSP");
    let web_b = parse_and_verify_csp(WEB_APP_CSP, CspSurface::WebApp).expect("canonical web CSP");
    assert_eq!(web_a, web_b);
    assert_eq!(
        web_a.directive("script-src").map(|d| d.sources.as_slice()),
        Some(&["'self'".to_owned(), "'wasm-unsafe-eval'".to_owned()][..])
    );

    let mv3 =
        parse_and_verify_csp(MV3_POPUP_CSP, CspSurface::Mv3ExtensionPopup).expect("canonical MV3");
    assert_eq!(mv3.surface(), CspSurface::Mv3ExtensionPopup);

    assert_eq!(
        parse_and_verify_csp("   ;  ; ", CspSurface::WebApp)
            .expect_err("empty CSP")
            .violations,
        vec![CspViolation::EmptyPolicy]
    );

    let dup_err = parse_and_verify_csp(
        "default-src 'self'; default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; frame-ancestors 'none'",
        CspSurface::WebApp,
    )
    .expect_err("duplicate directive");
    assert!(
        dup_err
            .violations
            .contains(&CspViolation::DuplicateDirective {
                directive: "default-src".to_owned(),
            })
    );

    for bad_src in [
        "'unsafe-inline'",
        "'unsafe-eval'",
        "'unsafe-hashes'",
        "*",
        "data:",
        "https://evil.example",
        "http://evil.example",
    ] {
        let policy = format!(
            "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' {bad_src}; style-src 'self'; frame-ancestors 'none'"
        );
        let err = parse_and_verify_csp(&policy, CspSurface::WebApp).expect_err("forbidden source");
        assert!(
            err.violations
                .iter()
                .any(|v| matches!(v, CspViolation::ForbiddenSource { .. })),
            "expected ForbiddenSource for {bad_src}"
        );
    }

    let unexpected = parse_and_verify_csp(
        "default-src 'self'; script-src 'self' 'wasm-unsafe-eval' 'none'; style-src 'self'; frame-ancestors 'none'",
        CspSurface::WebApp,
    )
    .expect_err("unexpected source");
    assert!(
        unexpected
            .violations
            .contains(&CspViolation::UnexpectedSource {
                directive: "script-src",
                source: "'none'".to_owned(),
            })
    );
}

#[test]
fn subpath_mount_normalization_and_traversal_defense() {
    assert_eq!(
        NormalizedOrigin::parse("   "),
        Err(SubpathError::EmptyOrigin)
    );
    assert_eq!(
        NormalizedOrigin::parse("ftp://example.org"),
        Err(SubpathError::UnsupportedOriginScheme)
    );
    assert_eq!(
        NormalizedOrigin::parse("https://example.org/path"),
        Err(SubpathError::OriginContainsPathOrQuery)
    );
    assert_eq!(
        NormalizedOrigin::parse("https://example.org?q=1"),
        Err(SubpathError::OriginContainsPathOrQuery)
    );
    assert_eq!(
        NormalizedOrigin::parse("https://example.org#frag"),
        Err(SubpathError::OriginContainsPathOrQuery)
    );

    let mount = SubpathMount::from_origin("https://app.example.org/").expect("valid mount");
    assert!(SubpathMount::is_within_mount("/elysianfields"));
    assert!(SubpathMount::is_within_mount(
        "/elysianfields/assets/app.wasm"
    ));
    assert!(!SubpathMount::is_within_mount(
        "/elysianfields-evil/app.wasm"
    ));
    assert!(!SubpathMount::is_within_mount("/elysianfields2"));

    assert_eq!(
        SubpathMount::strip_mount_prefix("/elysianfields/assets/a.wasm?v=1"),
        Ok("/assets/a.wasm?v=1".to_owned())
    );
    assert_eq!(
        mount.resolve_asset_url("sprites/card.png"),
        Ok("https://app.example.org/elysianfields/assets/sprites/card.png".to_owned())
    );
    assert_eq!(
        mount.resolve_asset_url(""),
        Err(SubpathError::InvalidPathCharacter)
    );
    assert_eq!(
        mount.resolve_asset_url("assets/"),
        Ok("https://app.example.org/elysianfields/assets/assets".to_owned())
    );
    assert_eq!(
        mount.resolve_bundle_url("pkg/app%5csecret.wasm"),
        Err(SubpathError::PathTraversalDetected)
    );
    assert_eq!(
        mount.resolve_bundle_url("pkg\\secret.wasm"),
        Err(SubpathError::InvalidPathCharacter)
    );
    assert_eq!(
        mount.resolve_api_url("https://attacker.example/api"),
        Err(SubpathError::ExternalUrlNotAllowed)
    );
}

#[test]
fn coop_coep_corp_isolation_headers_build_and_verify_fail_closed() {
    let full = build_isolation_headers(true);
    assert_eq!(
        full,
        vec![
            (COOP_HEADER_NAME, COOP_SAME_ORIGIN),
            (COEP_HEADER_NAME, COEP_REQUIRE_CORP),
            (CORP_HEADER_NAME, CORP_SAME_ORIGIN),
        ]
    );
    let verified = verify_isolation_headers(&full, true).expect("canonical headers");
    assert!(verified.is_cross_origin_isolated());
    assert!(verified.includes_corp());

    // Unrelated headers are ignored cleanly; matching is case-insensitive.
    let mixed = [
        ("Cache-Control", "no-store"),
        ("cross-origin-opener-policy", "SAME-ORIGIN"),
        ("cross-origin-embedder-policy", "Require-Corp"),
    ];
    let verified_mixed = verify_isolation_headers(&mixed, false).expect("mixed case ok");
    assert!(!verified_mixed.includes_corp());

    let missing = verify_isolation_headers(&[("Cache-Control", "public")], true)
        .expect_err("all three missing");
    assert_eq!(missing.violations.len(), 3);
    assert!(
        missing
            .violations
            .contains(&CrossOriginIsolationViolation::MissingRequiredHeader {
                header: COOP_HEADER_NAME,
            })
    );
    assert!(
        missing
            .violations
            .contains(&CrossOriginIsolationViolation::MissingRequiredHeader {
                header: COEP_HEADER_NAME,
            })
    );
    assert!(
        missing
            .violations
            .contains(&CrossOriginIsolationViolation::MissingRequiredHeader {
                header: CORP_HEADER_NAME,
            })
    );
}
