#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn settings_diagnostic_strip_wires_hot_reload_summary_and_reset_defaults() {
    assert!(APP_JS.contains("const DEFAULT_LIVE_SETTINGS = {"));
    assert!(APP_JS.contains("function resetLiveSettingsToDefaults()"));
    assert!(APP_JS.contains("id=\"settings-diagnostic-strip\""));
    assert!(APP_JS.contains("id=\"settings-diagnostic-readout\""));
    assert!(APP_JS.contains(
        "Zero-Restart Hot-Reload: ACTIVE | VRAM Tiers: 2G..24G (10% OS Reserve) | Cloud Calls: 0"
    ));
    assert!(APP_JS.contains("id=\"settings-reset-defaults-btn\""));
    assert!(APP_JS.contains("Reset Defaults"));
    assert!(APP_JS.contains("resetLiveSettingsToDefaults();"));
}

#[test]
fn settings_diagnostic_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".settings-diagnostic-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".settings-reset-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".settings-diagnostic-readout {")
        .expect("missing .settings-diagnostic-readout");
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
