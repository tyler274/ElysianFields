#![forbid(unsafe_code)]
//! G146 Browser WASM parity checks for Lobby Rule-0 banlist preset picker
//! and Mulligan Coach keep/ship probability breakdown strip.

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn g146_lobby_rule0_banlist_presets_wire_live_state_and_diff_summary() {
    assert!(APP_JS.contains("const LOBBY_RULE0_BANLIST_PRESETS = ["));
    assert!(APP_JS.contains("function applyLobbyRule0BanlistPreset(presetId)"));
    assert!(APP_JS.contains("id=\"lobby-rule0-preset-bar\""));
    assert!(APP_JS.contains("id=\"lobby-rule0-preset-diff\""));
    assert!(APP_JS.contains("data-rule0-preset="));
    for (id, label) in [
        ("official_commander", "Official Commander"),
        ("casual_no_fast_mana", "Casual No-Fast-Mana"),
        ("kitchen_unbanned", "Kitchen Unbanned"),
    ] {
        assert!(APP_JS.contains(id), "missing preset id {id}");
        assert!(APP_JS.contains(label), "missing preset label {label}");
    }

    assert!(STYLES_CSS.contains(".rule0-preset-bar {"));
    assert!(STYLES_CSS.contains(".rule0-preset-btn {"));
    assert!(STYLES_CSS.contains(".rule0-preset-diff {"));
    let start = STYLES_CSS
        .find(".rule0-preset-bar {")
        .expect("missing .rule0-preset-bar");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("min-height: max-content;"));
    assert!(block.contains("overflow: visible;"));
}

#[test]
fn g146_mulligan_probability_strip_shows_lands_verdict_and_london_bottoms() {
    assert!(APP_JS.contains("function computeMulliganBreakdown(hand, stats)"));
    assert!(APP_JS.contains("id=\"mulligan-prob-strip\""));
    assert!(APP_JS.contains("id=\"mulligan-verdict-chip\""));
    assert!(APP_JS.contains("id=\"mulligan-land-odds\""));
    assert!(APP_JS.contains("id=\"mulligan-london-bottoms\""));
    assert!(APP_JS.contains("id=\"mulligan-prob-summary\""));
    assert!(APP_JS.contains("London Bottom:"));
    assert!(APP_JS.contains("Math.max(0, mulligans - 1)"));

    for cls in [
        ".mulligan-prob-strip {",
        ".mull-verdict-chip,",
        ".mull-rec-keep {",
        ".mull-rec-borderline {",
        ".mull-rec-ship {",
        ".mull-prob-summary {",
    ] {
        assert!(STYLES_CSS.contains(cls), "missing style {cls}");
    }
    let start = STYLES_CSS
        .find(".mulligan-prob-strip {")
        .expect("missing .mulligan-prob-strip");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("flex-wrap: wrap;"));
    assert!(block.contains("overflow: visible;"));
}

#[test]
fn g146_web_assets_preserve_ascii_offline_and_no_console_error_invariants() {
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
    assert!(
        STYLES_CSS.contains(".modal-header"),
        "missing .modal-header style"
    );
}
