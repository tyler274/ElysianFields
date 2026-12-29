#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn modes_summary_strip_wires_five_filters_and_offline_safety_badges() {
    assert!(APP_JS.contains("const MODE_FILTER_CATALOG = ["));
    for (id, label) in [
        ("all", "All"),
        ("commander", "Commander"),
        ("roguelike", "Roguelike"),
        ("story", "Story"),
        ("pvpve", "PvPvE"),
    ] {
        assert!(
            APP_JS.contains(&format!("id: \"{id}\", label: \"{label}\"")),
            "missing mode filter {id}/{label}"
        );
    }
    assert!(APP_JS.contains("function computeModesSummaryState()"));
    assert!(APP_JS.contains("id=\"modes-summary-strip\""));
    assert!(APP_JS.contains("id=\"modes-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"modes-no-cloud-badge\""));
    assert!(APP_JS.contains("[NO CLOUD REQUIRED]"));
    assert!(APP_JS.contains("id=\"modes-summary-readout\""));
    assert!(APP_JS.contains("data-mode-filter=\"${escapeHtml(m.id)}\""));
    assert!(APP_JS.contains("body.querySelectorAll(\"[data-mode-filter]\")"));
}

#[test]
fn modes_summary_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".modes-summary-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".modes-filter-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".modes-summary-readout {")
        .expect("missing .modes-summary-readout");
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
