//! QA integration tests for `ef-public-site` verifying static route validation,
//! security/cache/robots header invariants, ingress guards, query escaping, and
//! deterministic asset manifest SHA-256 hashing.
#![forbid(unsafe_code)]

use ef_public_site::{
    DeiServiceWorkerCache, DeiStateShard, DeploymentMode, PUBLIC_MAX_BODY_BYTES,
    PublicIngressGuard, PublicRequest, PublicSiteRouter, RobotsPolicy, ServiceWorkerAssetPair,
    escape_html, render_semantic_page, sample_dei_shards, sha256_hex,
};

#[test]
fn static_routes_traversal_rejection_and_xss_escaping_fail_closed() {
    let mut prod = PublicSiteRouter::new(DeploymentMode::Production);
    let mut staging = PublicSiteRouter::new(DeploymentMode::Staging);

    // Core static routes succeed with semantic HTML and canonical nosniff headers.
    for (route, expected_cache, expected_type) in [
        ("/", "public, max-age=300", "text/html; charset=utf-8"),
        ("/mobile", "public, max-age=300", "text/html; charset=utf-8"),
        ("/invite", "no-store", "text/html; charset=utf-8"),
        ("/demo", "no-store", "text/html; charset=utf-8"),
        (
            "/robots.txt",
            "public, max-age=3600",
            "text/plain; charset=utf-8",
        ),
        (
            "/sitemap.xml",
            "public, max-age=3600",
            "application/xml; charset=utf-8",
        ),
        ("/health", "no-store", "application/json"),
        ("/healthz", "no-store", "application/json"),
        ("/readyz", "no-store", "application/json"),
        (
            "/metrics",
            "no-store",
            "text/plain; version=0.0.4; charset=utf-8",
        ),
    ] {
        let resp = prod.handle(&PublicRequest::get(route, "198.51.100.1"), 1_000);
        assert_eq!(resp.status, 200, "route={route}");
        assert_eq!(resp.content_type, expected_type, "route={route}");
        assert_eq!(
            resp.headers.get("Cache-Control").map(String::as_str),
            Some(expected_cache),
            "route={route}"
        );
        assert_eq!(
            resp.headers
                .get("X-Content-Type-Options")
                .map(String::as_str),
            Some("nosniff"),
            "route={route}"
        );
        assert_eq!(
            resp.headers
                .get("Content-Security-Policy")
                .map(String::as_str),
            Some(
                "default-src 'self'; base-uri 'none'; frame-ancestors 'none'; object-src 'none'; form-action 'self'"
            ),
            "route={route}"
        );
        assert_eq!(
            resp.headers.get("X-Frame-Options").map(String::as_str),
            Some("DENY"),
            "route={route}"
        );
        assert_eq!(
            resp.headers.get("Referrer-Policy").map(String::as_str),
            Some("strict-origin-when-cross-origin"),
            "route={route}"
        );
        if expected_cache.contains("no-store") {
            assert_eq!(
                resp.headers.get("CDN-Cache-Control").map(String::as_str),
                Some("no-store"),
                "route={route}"
            );
        } else {
            assert!(
                !resp.headers.contains_key("CDN-Cache-Control"),
                "public cacheable route {route} should not emit CDN no-store"
            );
        }
        assert!(
            resp.headers.contains_key("X-Request-Id"),
            "route={route} missing X-Request-Id"
        );
    }

    // Staging-only observability routes must 404 in production and 200 no-store in staging.
    for obs_route in ["/grafana", "/grafana/", "/grafana/d/abc"] {
        let p = prod.handle(&PublicRequest::get(obs_route, "198.51.100.2"), 1_100);
        assert_eq!(p.status, 404, "production must hide {obs_route}");
        assert_eq!(
            p.headers.get("Cache-Control").map(String::as_str),
            Some("no-store")
        );
        let s = staging.handle(&PublicRequest::get(obs_route, "198.51.100.2"), 1_100);
        assert_eq!(s.status, 200, "staging exposes {obs_route}");
        assert_eq!(
            s.headers.get("Cache-Control").map(String::as_str),
            Some("no-store")
        );
        assert_eq!(
            s.headers.get("CDN-Cache-Control").map(String::as_str),
            Some("no-store")
        );
    }

    // Traversal-like paths, wrong extensions, and wrong HTTP methods fail closed with 404.
    for bad_path in [
        "/recovery/../privacy",
        "/recovery/data/../wa.json",
        "/recovery/data/wa.txt",
        "/recovery/data/missing.json",
        "/dei/data/missing.json",
        "/nonexistent",
    ] {
        let resp = prod.handle(&PublicRequest::get(bad_path, "198.51.100.3"), 1_200);
        assert_eq!(resp.status, 404, "path={bad_path}");
        assert_eq!(
            resp.headers.get("Cache-Control").map(String::as_str),
            Some("no-store")
        );
        assert_eq!(
            resp.headers.get("CDN-Cache-Control").map(String::as_str),
            Some("no-store")
        );
        assert!(resp.body.contains("noindex, nofollow"));
        assert_eq!(
            resp.headers.get("X-Frame-Options").map(String::as_str),
            Some("DENY"),
            "path={bad_path}"
        );
        assert_eq!(
            resp.headers.get("Referrer-Policy").map(String::as_str),
            Some("strict-origin-when-cross-origin"),
            "path={bad_path}"
        );
        assert!(
            resp.headers.contains_key("Content-Security-Policy"),
            "path={bad_path} missing CSP"
        );
    }

    // Malformed percent-encoding in query strings must never panic.
    let weird_query = prod.handle(
        &PublicRequest::get("/recovery?q=%ZZ%20test%+&city=%", "198.51.100.3"),
        1_250,
    );
    assert_eq!(weird_query.status, 200);

    // XSS payload in 404 path and HTML helper must be escaped cleanly.
    let xss = prod.handle(
        &PublicRequest::get("/<script>alert('x')</script>", "198.51.100.4"),
        1_300,
    );
    assert_eq!(xss.status, 404);
    assert!(!xss.body.contains("<script>"));
    assert!(xss.body.contains("&lt;script&gt;"));

    assert_eq!(
        escape_html(r#"<a href="x">&'</a>"#),
        "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
    );
    let page = render_semantic_page(
        "Title <tag>",
        "Desc \"quoted\"",
        "/path?a=1&b=2",
        RobotsPolicy::NoIndexNoFollow,
        "    <p>Safe body</p>",
    );
    assert!(page.contains("<title>Title &lt;tag&gt;</title>"));
    assert!(page.contains("content=\"Desc &quot;quoted&quot;\""));
    assert!(page.contains("href=\"/path?a=1&amp;b=2\""));
    assert!(page.contains("content=\"noindex, nofollow\""));
    assert!(!page.to_ascii_lowercase().contains("<canvas"));
}

#[test]
fn header_invariants_ingress_body_cap_rate_limits_and_metrics_privacy() {
    let mut router = PublicSiteRouter::new(DeploymentMode::Production);
    router.set_ingress_guard(PublicIngressGuard::new(3, 10_000));

    // /invite emits both meta robots and X-Robots-Tag noindex, nofollow.
    let invite = router.handle(
        &PublicRequest::get("/invite", "198.51.100.20")
            .with_header("X-Request-Id", "req-custom-qa-01"),
        5_000,
    );
    assert_eq!(invite.status, 200);
    assert_eq!(
        invite.headers.get("X-Robots-Tag").map(String::as_str),
        Some("noindex, nofollow")
    );
    assert_eq!(
        invite.headers.get("X-Request-Id").map(String::as_str),
        Some("req-custom-qa-01")
    );

    // Exact PUBLIC_MAX_BODY_BYTES passes ingress limit (invalid JSON -> 400, not 413).
    let exact_body = vec![b' '; PUBLIC_MAX_BODY_BYTES];
    let exact = router.handle(
        &PublicRequest::post_json("/demo/turn", "198.51.100.20", exact_body),
        5_100,
    );
    assert_eq!(exact.status, 400);
    assert_eq!(
        exact.headers.get("Cache-Control").map(String::as_str),
        Some("no-store")
    );

    // One byte over limit fails closed with 413 without consuming rate-limit budget.
    let oversized = vec![b'a'; PUBLIC_MAX_BODY_BYTES + 1];
    let too_big = router.handle(
        &PublicRequest::post_json("/demo/turn", "198.51.100.20", oversized),
        5_200,
    );
    assert_eq!(too_big.status, 413);
    assert_eq!(
        too_big.headers.get("Cache-Control").map(String::as_str),
        Some("no-store")
    );
    assert_eq!(
        too_big.headers.get("X-Frame-Options").map(String::as_str),
        Some("DENY")
    );
    assert_eq!(
        too_big.headers.get("Referrer-Policy").map(String::as_str),
        Some("strict-origin-when-cross-origin")
    );
    assert!(too_big.headers.contains_key("Content-Security-Policy"));

    // Third valid request succeeds; fourth hits 429 with Retry-After: 60.
    assert_eq!(
        router
            .handle(&PublicRequest::get("/health", "198.51.100.20"), 5_300)
            .status,
        200
    );
    let limited = router.handle(&PublicRequest::get("/health", "198.51.100.20"), 5_400);
    assert_eq!(limited.status, 429);
    assert_eq!(
        limited.headers.get("Retry-After").map(String::as_str),
        Some("60")
    );
    assert_eq!(
        limited.headers.get("Cache-Control").map(String::as_str),
        Some("no-store")
    );

    // After the window advances, the client bucket resets cleanly.
    let reset = router.handle(&PublicRequest::get("/health", "198.51.100.20"), 15_500);
    assert_eq!(reset.status, 200);

    // Metrics endpoint counts status classes without leaking client IPs or paths.
    let metrics = router.handle_request(&PublicRequest::get("/metrics", "198.51.100.21"), 15_600);
    assert_eq!(metrics.status, 200);
    assert!(
        metrics
            .body
            .contains("ef_public_http_requests_total{status_class=\"2xx\"}")
    );
    assert!(
        metrics
            .body
            .contains("ef_public_http_requests_total{status_class=\"4xx\"}")
    );
    assert!(!metrics.body.contains("198.51.100.20"));
    assert!(!metrics.body.contains("/demo/turn"));
}

#[test]
fn deterministic_shard_manifest_hashing_etag_and_service_worker_retention() {
    let shards = sample_dei_shards();
    assert!(!shards.is_empty());
    let first: &DeiStateShard = &shards[0];
    let v1 = first.serialize_with_version();
    let v2 = first.serialize_with_version();
    assert_eq!(v1, v2);
    assert_eq!(v1.version_sha256.len(), 64);
    assert!(
        v1.version_sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_eq!(v1.version_sha256, sha256_hex(v1.json.as_bytes()));

    // Router serves shard JSON as immutable with quoted ETag matching version_sha256.
    let mut router = PublicSiteRouter::new(DeploymentMode::Production);
    let slug = first.state_code.to_ascii_lowercase();
    let route = format!("/recovery/data/{slug}.json");
    let alias_route = format!("/dei/data/{slug}.json");
    let r1 = router.handle(&PublicRequest::get(&route, "198.51.100.30"), 2_000);
    let r2 = router.handle(&PublicRequest::get(&alias_route, "198.51.100.30"), 2_001);
    assert_eq!(r1.status, 200);
    assert_eq!(r2.status, 200);
    assert_eq!(r1.body, v1.json);
    assert_eq!(r2.body, v1.json);
    assert_eq!(
        r1.headers.get("Cache-Control").map(String::as_str),
        Some("public, max-age=31536000, immutable")
    );
    let expected_etag = format!("\"{}\"", v1.version_sha256);
    assert_eq!(
        r1.headers.get("ETag").map(String::as_str),
        Some(expected_etag.as_str())
    );
    assert_eq!(
        r2.headers.get("ETag").map(String::as_str),
        Some(expected_etag.as_str())
    );

    // Mutating shard contents changes ETag and version hash deterministically.
    let mut updated = first.clone();
    updated.state_name = format!("{} (Updated)", updated.state_name);
    let updated_ver = updated.serialize_with_version();
    assert_ne!(updated_ver.version_sha256, v1.version_sha256);
    router.upsert_dei_shard(updated);
    let r3 = router.handle(&PublicRequest::get(&route, "198.51.100.30"), 2_002);
    assert_eq!(
        r3.headers.get("ETag").map(String::as_str),
        Some(format!("\"{}\"", updated_ver.version_sha256).as_str())
    );

    // Service worker cache retains JS+Wasm+CSS bundles referenced by cached pages
    // and prunes unreferenced older bundles deterministically.
    let mut sw = DeiServiceWorkerCache::new();
    let v1_pair = ServiceWorkerAssetPair {
        bundle_hash: sha256_hex(b"dei-bundle-v1"),
        js_url: "/dei/app.v1.js".to_owned(),
        wasm_url: "/dei/app.v1.wasm".to_owned(),
        css_url: "/dei/app.v1.css".to_owned(),
    };
    let v2_pair = ServiceWorkerAssetPair {
        bundle_hash: sha256_hex(b"dei-bundle-v2"),
        js_url: "/dei/app.v2.js".to_owned(),
        wasm_url: "/dei/app.v2.wasm".to_owned(),
        css_url: "/dei/app.v2.css".to_owned(),
    };
    sw.activate_bundle(v1_pair.clone());
    sw.cache_visited_page("/recovery/wa");
    sw.activate_bundle(v2_pair.clone());
    assert_eq!(
        sw.resolve_offline_page_bundle("/recovery/wa"),
        Some(&v1_pair)
    );
    assert_eq!(sw.retained_bundle_hashes().len(), 2);

    // Once the page rebinds to v2 and v3 activates, v1 is pruned.
    sw.cache_visited_page("/recovery/wa");
    let v3_pair = ServiceWorkerAssetPair {
        bundle_hash: sha256_hex(b"dei-bundle-v3"),
        js_url: "/dei/app.v3.js".to_owned(),
        wasm_url: "/dei/app.v3.wasm".to_owned(),
        css_url: "/dei/app.v3.css".to_owned(),
    };
    sw.activate_bundle(v3_pair);
    assert_eq!(
        sw.resolve_offline_page_bundle("/recovery/wa"),
        Some(&v2_pair)
    );
    assert!(
        !sw.retained_bundle_hashes()
            .contains(&v1_pair.bundle_hash.as_str())
    );
}
