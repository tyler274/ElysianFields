#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn a11y_palette_strip_wires_all_five_modes_and_html_attribute_sync() {
    assert!(APP_JS.contains("const A11Y_COLORBLIND_PALETTES = ["));
    for mode in [
        "default",
        "protanopia",
        "deuteranopia",
        "tritanopia",
        "high-contrast",
    ] {
        assert!(
            APP_JS.contains(&format!("id: \"{mode}\"")),
            "missing colorblind mode {mode}"
        );
    }
    assert!(APP_JS.contains("function normalizeColorblindMode(raw)"));
    assert!(APP_JS.contains("function applyColorblindMode(rawMode)"));
    assert!(
        APP_JS.contains("document.documentElement.setAttribute(\"data-colorblind-mode\", norm);")
    );
    assert!(APP_JS.contains("id=\"a11y-palette-strip\""));
    assert!(APP_JS.contains("id=\"a11y-wubrg-preview\""));
    assert!(APP_JS.contains("id=\"a11y-palette-readout\""));
    assert!(APP_JS.contains("data-a11y-palette=\"${escapeHtml(p.id)}\""));
}

#[test]
fn a11y_palette_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".a11y-palette-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".a11y-palette-btn:focus-visible,"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    assert!(STYLES_CSS.contains("html[data-colorblind-mode=\"high-contrast\"] .a11y-wubrg-dot {"));
    let start = STYLES_CSS
        .find(".a11y-palette-readout {")
        .expect("missing .a11y-palette-readout");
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
