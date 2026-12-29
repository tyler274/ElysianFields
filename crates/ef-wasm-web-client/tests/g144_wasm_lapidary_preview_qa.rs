#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn lapidary_preview_strip_wires_material_selector_relief_stats_and_glint_toggle() {
    assert!(APP_JS.contains("id=\"lapidary-preview-strip\""));
    assert!(APP_JS.contains("id=\"lapidary-material-select\""));
    assert!(APP_JS.contains("id=\"lapidary-preview-readout\""));
    assert!(APP_JS.contains("id=\"lapidary-glint-toggle\""));
    assert!(APP_JS.contains("RI: ${optics.ri} | Disp: ${optics.dispersion} | Cut: ${optics.gradePct}% (${escapeHtml(optics.tier)}) | Relief: ${escapeHtml(optics.reliefLabel)}"));
    assert!(APP_JS.contains(
        "const glintActive = Boolean(localLapidaryState.glintEnabled && !reducedMotionEnabled);"
    ));
    assert!(APP_JS.contains("1800 um (Reverse)"));
    assert!(APP_JS.contains("950 um (Front)"));
    assert!(APP_JS.contains("0 um (None)"));
    assert!(APP_JS.contains("document.getElementById(\"lapidary-material-select\")"));
    assert!(APP_JS.contains("document.getElementById(\"lapidary-glint-toggle\")"));
    assert!(APP_JS.contains("if (reducedMotionEnabled) return;"));
}

#[test]
fn lapidary_preview_styles_handle_focus_visible_reduced_motion_and_pure_ascii() {
    assert!(STYLES_CSS.contains(".lapidary-preview-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".lapidary-material-select:focus-visible,"));
    assert!(STYLES_CSS.contains(".lapidary-glint-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    assert!(STYLES_CSS.contains(".lapidary-preview-readout {"));
    assert!(STYLES_CSS.contains("white-space: normal;"));
    assert!(STYLES_CSS.contains("overflow-wrap: anywhere;"));
    assert!(STYLES_CSS.contains(".lapidary-gem-preview-svg.glint-active {"));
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
