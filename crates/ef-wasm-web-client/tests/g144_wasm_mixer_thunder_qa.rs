#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn mixer_thunder_slider_and_woodworth_itd_match_binaural_dsp_constants() {
    assert!(APP_JS.contains("const BINAURAL_SPEED_OF_SOUND_MPS = 343;"));
    assert!(APP_JS.contains("const BINAURAL_DEFAULT_HEAD_RADIUS_M = 0.0875;"));
    assert!(APP_JS.contains("const BINAURAL_MIN_HEAD_RADIUS_M = 0.04;"));
    assert!(APP_JS.contains("const BINAURAL_MAX_HEAD_RADIUS_M = 0.15;"));
    assert!(APP_JS.contains("const MIXER_MAX_THUNDER_DISTANCE_M = 3430;"));
    assert!(APP_JS.contains("function computeWoodworthItdSeconds(azimuthDeg, headRadiusM)"));
    assert!(
        APP_JS
            .contains("return (radius / BINAURAL_SPEED_OF_SOUND_MPS) * (theta + Math.sin(theta));")
    );
    assert!(APP_JS.contains("function computeWoodworthItdPair(azimuthDeg, headRadiusM)"));
    assert!(APP_JS.contains("function computeMixerThunderState()"));
    assert!(APP_JS.contains("id=\"mixer-thunder-strip\""));
    assert!(APP_JS.contains("id=\"mixer-thunder-distance-slider\""));
    assert!(APP_JS.contains("min=\"0\" max=\"3430\""));
    assert!(APP_JS.contains("id=\"mixer-azimuth-slider\""));
    assert!(APP_JS.contains("min=\"-90\" max=\"90\""));
    assert!(APP_JS.contains("id=\"mixer-head-radius-slider\""));
    assert!(APP_JS.contains("min=\"0.04\" max=\"0.15\""));
    assert!(APP_JS.contains("id=\"mixer-thunder-readout\""));
    assert!(APP_JS.contains("localCampaignState.lightningDistanceM = dist;"));
    assert!(
        APP_JS
            .contains("localMixerThunder.distanceM = clampMixerThunderDistance(nextWx.distanceM);")
    );
    assert!(APP_JS.contains("localMixerThunder.distanceM = clampMixerThunderDistance(dist);"));
    assert!(
        APP_JS
            .contains("if (wxEl) wxEl.textContent = `Wx: ${preset.id} | Thunder: ${t.delayMs}ms`;")
    );
}

#[test]
fn mixer_thunder_styles_support_focus_visible_no_overflow_and_pure_ascii() {
    assert!(STYLES_CSS.contains(".mixer-thunder-slider:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    assert!(STYLES_CSS.contains(".mixer-thunder-strip {"));
    assert!(STYLES_CSS.contains(".mixer-thunder-grid {"));
    assert!(STYLES_CSS.contains(".mixer-thunder-readout {"));
    assert!(STYLES_CSS.contains("white-space: normal;"));
    assert!(STYLES_CSS.contains("overflow-wrap: anywhere;"));
    assert!(STYLES_CSS.contains("overflow: hidden;"));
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
