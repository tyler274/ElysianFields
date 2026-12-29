#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn onboarding_progress_strip_wires_wubrg_toggles_and_starters_safe_badge() {
    assert!(APP_JS.contains("const ONBOARDING_COLOR_CHALLENGES = ["));
    for code in ["W", "U", "B", "R", "G"] {
        assert!(
            APP_JS.contains(&format!("code: \"{code}\"")),
            "missing onboarding color {code}"
        );
    }
    assert!(APP_JS.contains("function computeOnboardingProgressState(ob)"));
    assert!(APP_JS.contains("id=\"onboarding-progress-strip\""));
    assert!(APP_JS.contains("id=\"onboarding-starters-safe-badge\""));
    assert!(APP_JS.contains("[STARTERS SAFE]"));
    assert!(APP_JS.contains("id=\"onboarding-progress-readout\""));
    assert!(
        APP_JS.contains("Completed ${completedCount} / 5 | Starters: IMMUNE | Skip Latency: 0 ms")
    );
    assert!(APP_JS.contains("data-onboarding-color=\"${escapeHtml(item.code)}\""));
    assert!(APP_JS.contains("body.querySelectorAll(\"[data-onboarding-color]\")"));
}

#[test]
fn onboarding_progress_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".onboarding-progress-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".onboarding-color-toggle:focus-visible,"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".onboarding-progress-readout {")
        .expect("missing .onboarding-progress-readout");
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
