#![forbid(unsafe_code)]
//! Tests for zero-restart card-art style/resolution selectors in `ef-wasm-web-client`.

use ef_wasm_web_client::{
    BrowserCardArtResolution, BrowserCardArtStyle, BrowserLiveSettingsAdapter,
};

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");

#[test]
fn browser_live_settings_adapter_switches_card_art_live_without_restart() {
    let mut adapter = BrowserLiveSettingsAdapter::default();
    assert_eq!(
        adapter.card_art_style,
        BrowserCardArtStyle::HybridHsrWithFallback
    );
    assert_eq!(
        adapter.card_art_resolution,
        BrowserCardArtResolution::Normal
    );
    assert_eq!(adapter.restarts_required, 0);

    adapter.set_card_art_style(BrowserCardArtStyle::HsrGenerated);
    adapter.set_card_art_resolution(BrowserCardArtResolution::Large);
    assert_eq!(adapter.card_art_style, BrowserCardArtStyle::HsrGenerated);
    assert_eq!(adapter.card_art_resolution, BrowserCardArtResolution::Large);
    assert_eq!(adapter.restarts_required, 0);
    assert_eq!(adapter.hot_swap_count, 2);

    // Backward-compatible JSON missing new fields deserializes cleanly.
    let mut val = serde_json::to_value(&adapter).expect("serialize");
    let obj = val.as_object_mut().expect("object");
    let _ = obj.remove("card_art_style");
    let _ = obj.remove("card_art_resolution");
    let _ = obj.remove("card_art_cache_coverage_pct");
    let decoded: BrowserLiveSettingsAdapter =
        serde_json::from_value(val).expect("backward compat deserialize");
    assert_eq!(
        decoded.card_art_style,
        BrowserCardArtStyle::HybridHsrWithFallback
    );
    assert_eq!(
        decoded.card_art_resolution,
        BrowserCardArtResolution::Normal
    );
}

#[test]
fn web_settings_modal_exposes_card_art_selectors_and_stays_pure_ascii() {
    assert!(INDEX_HTML.contains(
        "data-card-art-styles=\"hsr_generated,cached_reference,hybrid_hsr_with_fallback,procedural_offline\""
    ));
    assert!(APP_JS.contains("id=\"settings-card-art-strip\""));
    assert!(APP_JS.contains("id=\"settings-card-art-coverage\""));
    assert!(APP_JS.contains("data-settings-art-style="));
    assert!(APP_JS.contains("data-settings-art-res="));
    assert!(APP_JS.contains("id=\"settings-toggle-art-fallback\""));
    assert!(APP_JS.contains("document.body.dataset.cardArtStyle"));
    assert!(APP_JS.contains("document.body.dataset.cardArtResolution"));
    assert!(INDEX_HTML.is_ascii());
    assert!(APP_JS.is_ascii());
}
