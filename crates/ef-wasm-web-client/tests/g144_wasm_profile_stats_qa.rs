#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn profile_stats_strip_wires_badges_format_filters_and_readout() {
    assert!(APP_JS.contains("const PROFILE_FORMAT_FILTERS = ["));
    for id in ["all", "commander", "solo_pod", "rule0"] {
        assert!(
            APP_JS.contains(&format!("id: \"{id}\"")),
            "missing profile filter {id}"
        );
    }
    assert!(APP_JS.contains("function computeProfileStatsSummary(p)"));
    assert!(APP_JS.contains("id=\"profile-stats-strip\""));
    assert!(APP_JS.contains("id=\"profile-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"profile-closed-decklists-badge\""));
    assert!(APP_JS.contains("[CLOSED DECKLISTS]"));
    assert!(APP_JS.contains("id=\"profile-stats-readout\""));
    assert!(APP_JS.contains("data-profile-filter=\"${escapeHtml(f.id)}\""));
    assert!(APP_JS.contains("Games: ${games} | Win Rate: ${winRatePct}% (${winRateBps} bps) | Favorite: ${favorite} | Filter: ${mode} | Privacy: ${visLabel}"));
}

#[test]
fn profile_stats_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".profile-stats-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".profile-filter-btn:focus-visible,"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".profile-stats-readout {")
        .expect("missing .profile-stats-readout");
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
