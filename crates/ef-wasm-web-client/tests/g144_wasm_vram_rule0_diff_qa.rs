#![forbid(unsafe_code)]

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn settings_modal_implements_seven_tier_vram_parity_and_live_bar() {
    assert!(INDEX_HTML.contains("data-vram-tiers=\"2g,4g,6g,8g,12g,16g,24g\""));
    assert!(APP_JS.contains(
        "const VRAM_TIER_ORDER = [\"2g\", \"4g\", \"6g\", \"8g\", \"12g\", \"16g\", \"24g\"];"
    ));
    for (tier, budget) in [
        ("\"2g\": 1844", "2g"),
        ("\"4g\": 3687", "4g"),
        ("\"6g\": 5530", "6g"),
        ("\"8g\": 7373", "8g"),
        ("\"12g\": 11060", "12g"),
        ("\"16g\": 14746", "16g"),
        ("\"24g\": 22119", "24g"),
    ] {
        assert!(APP_JS.contains(tier), "missing budget entry for {budget}");
    }
    assert!(!APP_JS.contains("\"32g\":"));
    assert!(APP_JS.contains("data-vram-tier-count=\"${tiers.length}\""));
    assert!(APP_JS.contains("id=\"settings-vram-summary\""));
    assert!(APP_JS.contains("rawPct >= 95 ? \"over\" : rawPct >= 85 ? \"warn\" : \"safe\""));
    assert!(STYLES_CSS.contains(".vram-tier-btn"));
}

#[test]
fn lobby_and_deckbuilder_render_live_rule0_instant_diff_and_starters_safe_pill() {
    assert!(APP_JS.contains("function computeRule0InstantDiff("));
    assert!(APP_JS.contains("function refreshRule0InstantDiffPreview()"));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("[CHECK STARTERS]"));
    assert!(APP_JS.contains("id=\"r0-instant-diff-pill\""));
    assert!(APP_JS.contains("id=\"r0-pending-diff-preview\""));
    assert!(APP_JS.contains("id=\"lobby-rule0-status-pill\""));
    assert!(APP_JS.contains("id=\"lobby-rule0-diff-count\""));
    assert!(APP_JS.contains("refreshRule0InstantDiffPreview"));
    assert!(STYLES_CSS.contains(".rule0-pill-safe"));
    assert!(STYLES_CSS.contains(".rule0-pill-warn"));
    assert!(STYLES_CSS.contains(".rule0-pending-preview"));
}

#[test]
fn web_assets_are_pure_ascii_and_free_of_console_errors_or_warnings() {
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
    }
}
