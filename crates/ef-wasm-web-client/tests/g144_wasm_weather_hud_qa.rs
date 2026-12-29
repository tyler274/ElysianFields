#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn tabletop_weather_hud_cycles_all_eight_presets_with_343ms_delay_and_flash_guard() {
    for preset in [
        "Clear",
        "Overcast",
        "Drizzle",
        "Downpour",
        "Thunderstorm",
        "DenseFog",
        "Blizzard",
        "AshStorm",
    ] {
        assert!(
            APP_JS.contains(&format!("id: \"{preset}\"")),
            "missing weather preset {preset}"
        );
    }
    assert!(APP_JS.contains("function computeTabletopWeatherState()"));
    assert!(APP_JS.contains("computeThunderDelaySeconds(preset.distanceM) * 1000"));
    assert!(APP_JS.contains("return clamped / 343;"));
    assert!(APP_JS.contains("const flash = reducedMotionEnabled ? 0 : preset.flash;"));
    assert!(APP_JS.contains("const readout = `Wx: ${preset.id} | Thunder: ${delayMs}ms`;"));
    assert!(APP_JS.contains("id=\"act-weather-cycle-btn\""));
    assert!(APP_JS.contains("id=\"act-weather-readout\""));
    assert!(APP_JS.contains("(activeWeatherPresetIndex + 1) % WEATHER_PRESETS.length"));
    assert!(APP_JS.contains("document.body.dataset.weatherPreset = nextWx.presetId;"));
    assert!(APP_JS.contains("document.body.dataset.weatherFlash = String(nextWx.flashIntensity);"));
}

#[test]
fn weather_hud_styles_prevent_overflow_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".weather-hud-btn {"));
    assert!(STYLES_CSS.contains(".weather-hud-readout {"));
    assert!(STYLES_CSS.contains("text-overflow: ellipsis;"));
    assert!(STYLES_CSS.contains("white-space: nowrap;"));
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
