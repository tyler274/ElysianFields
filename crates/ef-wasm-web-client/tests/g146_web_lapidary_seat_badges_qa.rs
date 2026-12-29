#![forbid(unsafe_code)]
//! G146 Browser WASM parity checks for Lapidary Forge quick-preset pills,
//! Deckbuilder legality/foil tier legend strip, and Tabletop opponent seat
//! identity and commander-tax badges.

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn g146_lapidary_quick_presets_include_intaglio_and_wire_live_readout() {
    assert!(APP_JS.contains("const LAPIDARY_QUICK_PRESETS = ["));
    assert!(APP_JS.contains("function applyLapidaryQuickPreset(presetId)"));
    assert!(APP_JS.contains("id=\"lapidary-preset-strip\""));
    assert!(APP_JS.contains("data-lapidary-preset="));
    for (id, cut) in [
        ("diamond_brilliant", "Standard Round Brilliant"),
        ("sapphire_intaglio", "Front Intaglio"),
        ("essex_reverse_intaglio", "Reverse Intaglio"),
        ("emerald_cushion", "Starlight Cushion"),
    ] {
        assert!(APP_JS.contains(id), "missing preset id {id}");
        assert!(APP_JS.contains(cut), "missing cut {cut}");
    }

    let start = STYLES_CSS
        .find(".lapidary-preset-strip {")
        .expect("missing .lapidary-preset-strip");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("flex-wrap: wrap;"));
    assert!(block.contains("overflow: visible;"));
}

#[test]
fn g146_deckbuilder_legend_and_opponent_seat_badges_preserve_layout_invariants() {
    assert!(APP_JS.contains("id=\"db-legality-foil-legend\""));
    assert!(APP_JS.contains("id=\"db-foil-tier-label\""));
    for tag in ["[LEGAL]", "[BANNED]", "[RULE-0]", "[STARTERS SAFE]"] {
        assert!(APP_JS.contains(tag), "missing legend badge {tag}");
    }
    assert!(APP_JS.contains("function computeSeatIdentityAndTax(seat)"));
    assert!(APP_JS.contains("class=\"seat-identity-badge\""));
    assert!(APP_JS.contains("class=\"seat-tax-badge\""));
    assert!(APP_JS.contains("data-seat-tax="));

    for cls in [
        ".db-legality-legend {",
        ".seat-header-badges {",
        ".seat-identity-badge,",
        ".seat-tax-badge {",
    ] {
        assert!(STYLES_CSS.contains(cls), "missing style {cls}");
    }
    let start = STYLES_CSS
        .find(".db-legality-legend {")
        .expect("missing .db-legality-legend");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("flex-wrap: wrap;"));
    assert!(block.contains("overflow: visible;"));
}

#[test]
fn g146_web_assets_stay_ascii_offline_and_clean() {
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
    }
    assert!(STYLES_CSS.contains(".modal-header"));
}
