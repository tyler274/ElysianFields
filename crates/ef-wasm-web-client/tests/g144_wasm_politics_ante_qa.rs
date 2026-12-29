#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn politics_ante_ledger_wires_wager_toggle_and_guarantee_badges() {
    assert!(APP_JS.contains("function computePoliticsAnteLedgerState()"));
    assert!(APP_JS.contains("id=\"politics-ante-ledger\""));
    assert!(APP_JS.contains("id=\"politics-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"politics-designs-permanent-badge\""));
    assert!(APP_JS.contains("[DESIGNS PERMANENT]"));
    assert!(APP_JS.contains("id=\"politics-ante-toggle-btn\""));
    assert!(APP_JS.contains("id=\"politics-ante-wager-select\""));
    assert!(APP_JS.contains("id=\"politics-ante-ledger-readout\""));
    assert!(
        APP_JS.contains("Ledger: ${statusLabel} | Starters: IMMUNE | Learned Designs: PERMANENT")
    );
    assert!(APP_JS.contains("document.getElementById(\"politics-ante-wager-select\")"));
}

#[test]
fn politics_ante_ledger_styles_prevent_collapse_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".politics-section {"));
    assert!(STYLES_CSS.contains(".politics-ante-ledger {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".politics-ante-ledger-readout {"));
    assert!(STYLES_CSS.contains("white-space: normal;"));
    assert!(STYLES_CSS.contains("overflow-wrap: anywhere;"));
    assert!(STYLES_CSS.contains("#politics-ante-wager-select:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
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
