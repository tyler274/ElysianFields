//! Offline Browser WASM QA tests for inline vector MTG mana symbols and card frame polish.

#![forbid(unsafe_code)]

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn offline_inline_vector_mana_renderer_covers_all_symbol_families() {
    assert!(APP_JS.contains("const MTG_MANA_PALETTE = {"));
    assert!(APP_JS.contains("function renderManaPipSvg(rawToken)"));
    assert!(APP_JS.contains("function renderManaTextHtml(text)"));
    assert!(APP_JS.contains("ef-mana-phyrexian"));
    assert!(APP_JS.contains("ef-mana-hybrid"));
    assert!(APP_JS.contains("renderManaTextHtml(c.mana_cost)"));
    assert!(APP_JS.contains("renderManaTextHtml(mana)"));
    assert!(APP_JS.contains("renderManaTextHtml(shortRules)"));
    assert!(APP_JS.contains("renderManaTextHtml(inspected.render_model.mana_cost)"));

    for key in [
        "W: {", "U: {", "B: {", "R: {", "G: {", "C: {", "T: {", "Q: {", "S: {",
    ] {
        assert!(APP_JS.contains(key), "missing palette entry {key}");
    }
    for branch in [
        "sym === \"W\"",
        "sym === \"U\"",
        "sym === \"B\"",
        "sym === \"R\"",
        "sym === \"G\"",
        "sym === \"C\"",
        "sym === \"T\"",
        "sym === \"Q\"",
        "sym === \"S\"",
        "b === \"P\"",
    ] {
        assert!(APP_JS.contains(branch), "missing glyph branch {branch}");
    }
}

#[test]
fn preserves_card_frame_css_kinetic_assets_and_reduced_motion_settle() {
    assert!(STYLES_CSS.contains(".ef-mana-pip {"));
    assert!(STYLES_CSS.contains(".ef-mana-cost-row {"));
    assert!(STYLES_CSS.contains(".search-hit-card {"));
    assert!(STYLES_CSS.contains("html[data-reduced-motion=\"true\"] .ef-mana-pip"));
    assert_eq!(
        STYLES_CSS.matches('{').count(),
        STYLES_CSS.matches('}').count(),
        "unbalanced braces in styles.css"
    );
    assert!(APP_JS.contains("assets/art/p5_main_menu_hero_keyart.jpg"));
    assert!(APP_JS.contains("id=\"lapidary-keyart-banner\""));
    assert!(APP_JS.contains("id=\"db-format-deck-pill\""));
    assert!(APP_JS.contains("id=\"lobby-banlist-overrides-caption\""));
    assert!(APP_JS.contains("id=\"settings-motion-badge\""));
    assert!(APP_JS.contains("id=\"tabletop-stack-combat-pill\""));
}

#[test]
fn web_assets_are_pure_ascii_offline_and_free_of_cdn_fonts() {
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
            !doc.contains("fonts.googleapis.com"),
            "{name} references external font CDN"
        );
        assert!(
            !doc.contains(concat!("/", "home/")),
            "{name} leaks local home path"
        );
    }
}
