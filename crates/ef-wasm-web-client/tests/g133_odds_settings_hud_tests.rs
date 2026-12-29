//! Regression tests for the G133 browser HUD additions:
//! - Live Arena Draw-Odds overlay (viewer-only, Decklist Visibility badge)
//! - Zero-restart live Settings + VRAM Budget Estimator modal
//! - Toggleable single-line Character Banter strip

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn draw_odds_overlay_is_privacy_safe_and_shows_visibility_badge() {
    assert!(INDEX_HTML.contains("id=\"odds-modal\""));
    assert!(INDEX_HTML.contains("id=\"odds-modal-body\""));
    assert!(APP_JS.contains("\"odds-modal\","));
    assert!(APP_JS.contains("id=\"act-odds-btn\""));
    assert!(APP_JS.contains("function hypergeomAtLeastOnePct("));
    assert!(APP_JS.contains("function computeViewerDrawOdds("));
    assert!(APP_JS.contains("function renderOddsModal()"));
    assert!(APP_JS.contains("Decklist Visibility: ${odds.visibilityLabel}"));
    assert!(APP_JS.contains("viewer-only; zero opponent peeking"));
    assert!(STYLES_CSS.contains(".odds-privacy-badge"));
    assert!(STYLES_CSS.contains(".odds-grid"));
}

#[test]
fn zero_restart_settings_and_vram_estimator_modal_wired() {
    assert!(INDEX_HTML.contains("id=\"settings-open-btn\""));
    assert!(INDEX_HTML.contains("id=\"settings-modal\""));
    assert!(INDEX_HTML.contains("id=\"settings-modal-body\""));
    assert!(APP_JS.contains("\"settings-modal\","));
    assert!(APP_JS.contains("VRAM_TIER_BUDGET_MB"));
    assert!(APP_JS.contains("function computeVramBudgetMb()"));
    assert!(APP_JS.contains("function applyLiveSettingsToBody()"));
    assert!(APP_JS.contains("function renderSettingsModal()"));
    for toggle_id in [
        "id=\"settings-toggle-solari\"",
        "id=\"settings-toggle-rain\"",
        "id=\"settings-toggle-binaural\"",
        "id=\"settings-toggle-autopass\"",
        "id=\"settings-toggle-reduced-motion\"",
    ] {
        assert!(APP_JS.contains(toggle_id), "missing {toggle_id}");
    }
    assert!(APP_JS.contains("${vram.usedMb} MB / ${vram.budgetMb} MB (${vram.statusLabel})"));
    assert!(STYLES_CSS.contains(".vram-status-safe"));
    assert!(STYLES_CSS.contains(".vram-status-warn"));
    assert!(STYLES_CSS.contains(".vram-status-over"));
}

#[test]
fn banter_strip_toggle_single_line_and_inspector_clearance() {
    assert!(APP_JS.contains("id=\"act-banter-toggle\""));
    assert!(APP_JS.contains("id=\"character-banter-strip\""));
    assert!(APP_JS.contains("Banter: ${banterEnabled ? \"ON\" : \"OFF\"}"));
    assert!(APP_JS.contains("BANTER_LINES"));
    assert!(STYLES_CSS.contains(".character-banter-strip"));
    assert!(STYLES_CSS.contains("body.inspector-open .character-banter-strip"));
    assert!(STYLES_CSS.contains(
        "body.inspector-open .character-banter-strip {\n  margin-right: min(352px, 27vw);"
    ));
    assert!(STYLES_CSS.contains("white-space: nowrap;"));
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        assert!(!doc.contains("<script src=\"http"));
        assert!(!doc.contains("xlink:href=\"http"));
    }
}
