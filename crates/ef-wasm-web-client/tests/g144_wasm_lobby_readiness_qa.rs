#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn lobby_readiness_strip_wires_offline_badges_and_seat_summary() {
    assert!(APP_JS.contains("function computeLobbyReadinessState(mp, diffCount)"));
    assert!(APP_JS.contains("id=\"lobby-readiness-strip\""));
    assert!(APP_JS.contains("id=\"lobby-local-ready-badge\""));
    assert!(APP_JS.contains("[LOCAL POD READY]"));
    assert!(APP_JS.contains("id=\"lobby-closed-decklists-badge\""));
    assert!(APP_JS.contains("[CLOSED DECKLISTS]"));
    assert!(APP_JS.contains("id=\"lobby-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"lobby-readiness-readout\""));
    assert!(APP_JS.contains("OFFLINE / LOCAL"));
    assert!(APP_JS.contains("WS Endpoint: ${wsLabel}"));
    assert!(APP_JS.contains("Seats: 1 Human + ${bots} AI (${seatsTotal}/4 Pod)"));
}

#[test]
fn lobby_readiness_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".lobby-readiness-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".lobby-readiness-strip:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".lobby-readiness-readout {")
        .expect("missing .lobby-readiness-readout");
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
