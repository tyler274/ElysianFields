#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn deckbuilder_precons_strip_wires_three_archetypes_and_starters_safe_badge() {
    assert!(APP_JS.contains("const DECKBUILDER_ARCHETYPES = ["));
    for (id, label) in [
        ("midrange_ramp", "Midrange Ramp"),
        ("tempo_control", "Tempo Control"),
        ("rule0_showcase", "Rule-0 Showcase"),
    ] {
        assert!(
            APP_JS.contains(&format!("id: \"{id}\"")),
            "missing archetype id {id}"
        );
        assert!(
            APP_JS.contains(&format!("label: \"{label}\"")),
            "missing archetype label {label}"
        );
    }
    assert!(APP_JS.contains("function computeDeckArchetypeReadout()"));
    assert!(APP_JS.contains("id=\"db-precons-strip\""));
    assert!(APP_JS.contains("id=\"db-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"db-precons-readout\""));
    assert!(APP_JS.contains("data-archetype-load=\"${escapeHtml(a.id)}\""));
    assert!(APP_JS.contains("cmd: \"ImportDecklist\""));
    assert!(APP_JS.contains("id=\"db-pips-badge\""));
    assert!(APP_JS.contains("id=\"db-curve-summary\""));
}

#[test]
fn deckbuilder_precons_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".deck-precons-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".deck-precon-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".deck-precons-readout {")
        .expect("missing .deck-precons-readout");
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
