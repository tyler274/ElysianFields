//! G146.35 offline Browser WASM parity QA tests:
//!
//! 1. Mulligan Coach probability summary keeps inline single-line styling (`white-space: nowrap`,
//!    no `flex-basis: 100%` forced break) while preserving `.mulligan-prob-strip` wrap/overflow
//!    contract checked by `g146_web_rule0_mulligan_qa`.
//! 2. Deckbuilder renders `#db-quick-status-strip` backed directly by existing deck state
//!    (`db.is_legal`, `db.total_cards`, `pipsSummary.curveText`).
//! 3. Tabletop active-seat header renders `#active-seat-zone-badges` with `LIB:`, `GY:`, and `EX:`
//!    quick-count badges using pure ASCII and offline styling.

#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const INDEX_HTML: &str = include_str!("../web/index.html");

#[test]
fn mulligan_prob_summary_stays_inline_single_line() {
    let start = STYLES_CSS
        .find(".mull-prob-summary {")
        .expect("missing .mull-prob-summary");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex: 0 1 auto;"));
    assert!(block.contains("white-space: nowrap;"));
    assert!(!block.contains("flex-basis: 100%;"));

    let strip_start = STYLES_CSS
        .find(".mulligan-prob-strip {")
        .expect("missing .mulligan-prob-strip");
    let strip_block =
        &STYLES_CSS[strip_start..strip_start + STYLES_CSS[strip_start..].find('}').unwrap()];
    assert!(strip_block.contains("flex-shrink: 0;"));
    assert!(strip_block.contains("flex-wrap: wrap;"));
    assert!(strip_block.contains("overflow: visible;"));
}

#[test]
fn deckbuilder_quick_status_and_active_seat_zone_badges_are_wired() {
    assert!(APP_JS.contains("id=\"db-quick-status-strip\""));
    assert!(APP_JS.contains("id=\"db-quick-status-text\""));
    assert!(APP_JS.contains("pipsSummary.curveText"));
    assert!(APP_JS.contains("id=\"active-seat-zone-badges\""));
    assert!(APP_JS.contains("LIB:${Number(humanSeat.library_count ?? 0)}"));
    assert!(APP_JS.contains("GY:${Number(humanSeat.graveyard_count ?? 0)}"));
    assert!(APP_JS.contains("EX:${Number(humanSeat.exile_count ??"));

    for cls in [
        ".db-quick-status-strip {",
        ".db-quick-status-text {",
        ".active-seat-zone-badges {",
        ".zone-count-badge {",
    ] {
        assert!(STYLES_CSS.contains(cls), "missing style {cls}");
    }
}

#[test]
fn g146_35_web_assets_are_pure_ascii_and_offline() {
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
}
