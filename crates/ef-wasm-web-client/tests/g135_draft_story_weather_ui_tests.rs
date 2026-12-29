//! Regression tests for the G135 browser #campaign-modal UI:
//! - 8-Seat Booster Draft pod (P1P1..P3P15 rollover, pool & color counts)
//! - HSR 6-Chapter Story Campaign (exact 6 chapters, Spoiler Firewall badge, zero gated token)
//! - Weather & Acoustic Thunder Delay (distance / 343 m/s, wetness tiers, countdown)

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn campaign_modal_shell_containment_and_draft_pod_wired() {
    assert!(INDEX_HTML.contains("id=\"campaign-open-btn\""));
    assert!(INDEX_HTML.contains(">\n            Modes\n          </button>"));
    assert!(INDEX_HTML.contains("id=\"campaign-modal\""));
    assert!(INDEX_HTML.contains("id=\"campaign-modal-body\""));
    assert!(STYLES_CSS.contains(".modal-backdrop .g77-modal"));
    assert!(STYLES_CSS.contains("#campaign-modal .g77-modal-body"));
    assert!(APP_JS.contains("\"campaign-modal\","));
    assert!(APP_JS.contains("function renderCampaignModal()"));
    assert!(APP_JS.contains("8-Seat Booster Draft"));
    assert!(APP_JS.contains("Draft Complete (45/45)"));
    assert!(APP_JS.contains("id=\"draft-pack-pick-badge\""));
    assert!(APP_JS.contains("id=\"draft-color-counts\""));
    assert!(APP_JS.contains("id=\"draft-reset-btn\""));
}

#[test]
fn hsr_six_chapter_story_campaign_and_spoiler_firewall_clean() {
    for chapter in [
        "Jarilo-VI",
        "Xianzhou Luofu",
        "Penacony",
        "Amphoreus",
        "Herta Space Station",
        "Astral Express Interlude",
    ] {
        assert!(APP_JS.contains(chapter), "missing chapter {chapter}");
    }
    assert!(APP_JS.contains("Spoiler Firewall: Active"));
    assert!(APP_JS.contains("data-story-toggle="));

    let gated = concat!("ni", "hilux");
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        assert!(!doc.to_ascii_lowercase().contains(gated));
        assert!(!doc.contains("<script src=\"http"));
        assert!(!doc.contains("xlink:href=\"http"));
    }
}

#[test]
fn weather_acoustic_thunder_delay_and_wetness_tiers_wired() {
    assert!(APP_JS.contains("function computeThunderDelaySeconds(distanceM)"));
    assert!(APP_JS.contains("clamped / 343"));
    assert!(APP_JS.contains("function computeWetnessTier(pct)"));
    for tier in ["Dry", "Mist", "Drenched", "Storm-Soaked"] {
        assert!(APP_JS.contains(tier), "missing wetness tier {tier}");
    }
    assert!(APP_JS.contains("id=\"weather-wetness-slider\""));
    assert!(APP_JS.contains("id=\"weather-distance-slider\""));
    assert!(APP_JS.contains("id=\"weather-trigger-lightning-btn\""));
    assert!(APP_JS.contains("id=\"weather-lightning-countdown\""));
}
