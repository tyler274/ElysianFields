#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn hero_status_strip_wires_engine_badges_and_quick_verify() {
    assert!(APP_JS.contains("function computeHeroStatusReadout(verified)"));
    assert!(APP_JS.contains("id=\"hero-status-strip\""));
    assert!(APP_JS.contains("id=\"hero-engine-badge\""));
    assert!(APP_JS.contains("Bevy 0.20.1 / wgpu 30.0.2 / WASM Offline"));
    assert!(APP_JS.contains("id=\"hero-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"hero-zero-cloud-badge\""));
    assert!(APP_JS.contains("[0 CLOUD CALLS]"));
    assert!(APP_JS.contains("id=\"hero-quick-verify-btn\""));
    assert!(APP_JS.contains("Quick-Verify"));
    assert!(APP_JS.contains("id=\"hero-status-readout\""));
    assert!(APP_JS.contains("const reducedMotionLabel = reducedMotionEnabled ? \"ON\" : \"OFF\";"));
    assert!(APP_JS.contains(
        "Verified OK | WASM: ${ver} | Theme: ${theme} | Reduced Motion: ${reducedMotionLabel} | Cloud Calls: 0"
    ));
    assert!(APP_JS.contains(
        "Engine: Bevy 0.20.1 / wgpu 30.0.2 / WASM Offline | WASM: ${ver} | Theme: ${theme} | Reduced Motion: ${reducedMotionLabel}"
    ));
    assert!(
        APP_JS.contains("const heroReadoutEl = document.getElementById(\"hero-status-readout\");")
    );
    assert!(
        APP_JS.contains(
            "const nextHeroReadout = computeHeroStatusReadout(Boolean(heroVerifyResult));"
        )
    );
}

#[test]
fn hero_status_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".hero-status-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".hero-verify-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".hero-status-readout {")
        .expect("missing .hero-status-readout");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("white-space: normal;"));
    assert!(block.contains("overflow-wrap: anywhere;"));
    assert!(!block.contains("text-overflow: ellipsis;"));
    for (name, doc) in [("app.js", APP_JS), ("styles.css", STYLES_CSS)] {
        assert!(doc.is_ascii(), "{name} contains non-ASCII byte");
        assert!(
            !doc.contains(concat!("console.", "error(")),
            "{name} calls console error"
        );
        assert!(
            !doc.contains(concat!("console.", "warn(")),
            "{name} calls console warn"
        );
    }
}
