#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn deckbuilder_renders_live_color_pips_and_mana_curve_summary_strip() {
    assert!(APP_JS.contains("function computeDeckPipsAndCurveSummary(analytics)"));
    assert!(
        APP_JS.contains("const pipsText = `Pips: W:${w} U:${u} B:${b} R:${r} G:${g} | C:${c}`;")
    );
    assert!(APP_JS.contains(
        "const curveText = `Curve: 0:${curve[0]} 1:${curve[1]} 2:${curve[2]} 3:${curve[3]} 4:${curve[4]} 5:${curve[5]} 6:${curve[6]} 7+:${curve[7]}`;"
    ));
    assert!(APP_JS.contains("id=\"db-pips-curve-strip\""));
    assert!(APP_JS.contains("id=\"db-pips-badge\""));
    assert!(APP_JS.contains("id=\"db-curve-summary\""));
    assert!(APP_JS.contains("computeDeckPipsAndCurveSummary(db.analytics)"));
}

#[test]
fn pips_curve_strip_styles_prevent_overflow_and_clipping() {
    assert!(STYLES_CSS.contains(".deck-pips-curve-strip {"));
    assert!(STYLES_CSS.contains("flex-wrap: wrap;"));
    assert!(STYLES_CSS.contains("max-width: 100%;"));
    assert!(STYLES_CSS.contains("min-width: 0;"));
    assert!(STYLES_CSS.contains(".deck-pips-badge,"));
    assert!(STYLES_CSS.contains(".deck-curve-summary {"));
    assert!(STYLES_CSS.contains("text-overflow: ellipsis;"));
}

#[test]
fn deckbuilder_assets_are_pure_ascii_and_free_of_console_warnings_or_errors() {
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
