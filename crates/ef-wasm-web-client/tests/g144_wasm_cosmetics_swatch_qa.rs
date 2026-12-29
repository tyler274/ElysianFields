#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn cosmetics_swatch_strip_syncs_bidirectionally_with_topbar_theme_switcher() {
    assert!(APP_JS.contains("const KINETIC_THEME_SWATCHES = ["));
    for theme in ["punk-cutout", "painterly-serif", "sticker-orbit"] {
        assert!(
            APP_JS.contains(&format!("id: \"{theme}\"")),
            "missing kinetic theme swatch {theme}"
        );
    }
    assert!(APP_JS.contains("function computeCosmeticsThemeReadout()"));
    assert!(APP_JS.contains("id=\"cosmetics-theme-swatch-strip\""));
    assert!(APP_JS.contains("id=\"cosmetics-theme-readout\""));
    assert!(APP_JS.contains("data-theme-preset=\"${escapeHtml(t.id)}\""));
    assert!(APP_JS.contains("data-cosmetics-swatch=\"${escapeHtml(t.id)}\""));
    assert!(APP_JS.contains("body.querySelectorAll(\"[data-cosmetics-swatch]\")"));
    assert!(
        APP_JS.contains("const readoutEl = document.getElementById(\"cosmetics-theme-readout\");")
    );
    assert!(APP_JS.contains("writeStorageSafe(STORAGE_THEME_KEY, next);"));
}

#[test]
fn cosmetics_swatch_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".cosmetics-swatch-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".cosmetics-swatch-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".cosmetics-theme-readout {")
        .expect("missing .cosmetics-theme-readout");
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
