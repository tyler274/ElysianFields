#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn tabletop_shortcut_strip_wires_legend_and_live_active_phase() {
    assert!(APP_JS.contains("id=\"tabletop-shortcut-strip\""));
    assert!(APP_JS.contains("id=\"tabletop-active-phase-badge\""));
    assert!(APP_JS.contains("Phase: ${escapeHtml(formatPhaseLabel(snap.phase))}"));
    assert!(APP_JS.contains("id=\"tabletop-shortcut-readout\""));
    assert!(APP_JS.contains("Space Pass | Q Full Control | Z Zones | G Glossary | Esc Close"));
    // Preserve non-overlapping neighbors and single mouseenter/mouseleave listener invariant.
    assert!(APP_JS.contains("id=\"act-weather-cycle-btn\""));
    assert!(APP_JS.contains("id=\"card-hover-explainer-pill\""));
    assert_eq!(APP_JS.matches("addEventListener(\"mouseenter\"").count(), 1);
    assert_eq!(APP_JS.matches("addEventListener(\"mouseleave\"").count(), 1);
}

#[test]
fn tabletop_shortcut_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".tabletop-shortcut-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".tabletop-shortcut-strip:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".tabletop-shortcut-readout {")
        .expect("missing .tabletop-shortcut-readout");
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
