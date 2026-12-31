//! Offline Browser WASM QA tests for DOM-anchored SVG targeting arrows and Tabletop toast clearance.

#![forbid(unsafe_code)]

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn tabletop_dom_nodes_expose_deterministic_anchor_attributes() {
    assert!(APP_JS.contains("data-obj-id=\"${perm.object_id}\""));
    assert!(APP_JS.contains("article class=\"seat-panel"));
    assert!(APP_JS.contains("data-seat-id=\"${seat.player}\""));
    assert!(APP_JS.contains("data-stack-idx=\"${item.position}\""));
    assert!(APP_JS.contains("data-stack-top-idx=\"${arr.length - 1 - idx}\""));
    assert!(APP_JS.contains("data-cleared="));
}

#[test]
fn targeting_arrows_anchor_via_get_bounding_client_rect_with_arena_colors() {
    assert!(APP_JS.contains("function resolveDomCenter(root, selector, layerRect)"));
    assert!(APP_JS.contains("function collectLiveDomArrowSpecs(snap)"));
    assert!(APP_JS.contains("function syncDomAnchoredArrows()"));
    assert!(APP_JS.contains("function scheduleDomAnchoredArrows()"));
    assert!(APP_JS.contains("getBoundingClientRect()"));
    assert!(APP_JS.contains("window.requestAnimationFrame"));
    assert!(APP_JS.contains("window.addEventListener(\"resize\", scheduleDomAnchoredArrows"));
    assert!(APP_JS.contains("window.addEventListener(\"scroll\", scheduleDomAnchoredArrows"));
    assert!(APP_JS.contains("id=\"ef-dom-anchored-arrows-svg\""));
    assert!(APP_JS.contains("if (!src || !dst) continue;"));
    assert!(APP_JS.contains("#f97316"));
    assert!(APP_JS.contains("#f59e0b"));
    assert!(APP_JS.contains("#38bdf8"));
    assert!(APP_JS.contains("if (reducedMotionEnabled)"));
}

#[test]
fn tabletop_toasts_clear_action_log_and_preserve_clean_room_hygiene() {
    assert!(STYLES_CSS.contains("body:has(.tabletop-layout) .toast-stack {"));
    let start = STYLES_CSS
        .find("body:has(.tabletop-layout) .toast-stack {")
        .expect("missing tabletop toast rule");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("bottom: 18px;"));
    assert!(block.contains("right: 18px;"));
    assert!(block.contains("left: auto;"));
    assert!(block.contains("top: auto;"));
    assert!(block.contains("max-width: 320px;"));
    assert!(block.contains("pointer-events: none;"));
    assert!(STYLES_CSS.contains("html[data-reduced-motion=\"true\"] .ef-dom-arrow"));
    assert_eq!(
        STYLES_CSS.matches('{').count(),
        STYLES_CSS.matches('}').count(),
        "unbalanced braces in styles.css"
    );
    for (name, doc) in [
        ("index.html", INDEX_HTML),
        ("app.js", APP_JS),
        ("styles.css", STYLES_CSS),
    ] {
        assert!(doc.is_ascii(), "{name} contains non-ASCII byte");
        assert!(
            !doc.contains(concat!("console.", "error(")),
            "{name} calls console error"
        );
        assert!(
            !doc.contains(concat!("console.", "warn(")),
            "{name} calls console warn"
        );
        assert!(
            !doc.contains("https://cdn.") && !doc.contains("http://cdn."),
            "{name} references external CDN"
        );
        assert!(
            !doc.contains(concat!("/", "home/")),
            "{name} leaks local home path"
        );
    }
}
