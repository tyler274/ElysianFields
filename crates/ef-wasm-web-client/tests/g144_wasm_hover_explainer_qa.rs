#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn hover_explainer_pill_binds_hover_and_focus_without_overlapping_weather_or_hand() {
    assert!(APP_JS.contains("id=\"card-hover-explainer-pill\""));
    assert!(APP_JS.contains("function updateCardHoverExplainer(cardEl)"));
    assert!(APP_JS.contains("function clearCardHoverExplainer()"));
    assert!(APP_JS.contains("data-card-mana="));
    assert!(APP_JS.contains("data-card-type="));
    assert!(APP_JS.contains("tabindex=\"0\" data-perm-id="));
    assert!(APP_JS.contains("updateCardHoverExplainer(cardEl);"));
    assert!(APP_JS.contains("clearCardHoverExplainer();"));
    assert!(APP_JS.contains("document.addEventListener(\"mouseover\""));
    assert!(APP_JS.contains("document.addEventListener(\"focusin\""));
    assert!(APP_JS.contains("document.addEventListener(\"mouseout\""));
    assert!(APP_JS.contains("document.addEventListener(\"focusout\""));
    assert!(APP_JS.contains("document.body.classList.contains(\"inspector-open\")"));
    assert_eq!(APP_JS.matches("addEventListener(\"mouseenter\"").count(), 1);
    assert_eq!(APP_JS.matches("addEventListener(\"mouseleave\"").count(), 1);
    assert!(APP_JS.contains("hover-explainer-mana"));
    assert!(APP_JS.contains("hover-explainer-name"));
    assert!(APP_JS.contains("hover-explainer-type"));
    assert!(APP_JS.contains("hover-explainer-keywords"));
    assert!(APP_JS.contains("hover-explainer-rules"));
    assert!(APP_JS.contains("id=\"act-weather-cycle-btn\""));
    assert!(APP_JS.contains("id=\"act-weather-readout\""));
    // QA-W17-01: populate mana/type/keywords/rules from visual.render_model.
    assert!(APP_JS.contains("function extractCardHoverAttrs(card, visual, fallbackType)"));
    assert!(APP_JS.contains("const rm = visual?.render_model || {};"));
    assert!(APP_JS.contains("typeof rm.mana_cost === \"string\""));
    assert!(APP_JS.contains("typeof rm.oracle_text === \"string\""));
    assert!(APP_JS.contains("extractCardHoverAttrs(card, visual, \"\")"));
    assert!(APP_JS.contains("extractCardHoverAttrs(cmd, visual, \"Commander\")"));
    assert!(APP_JS.contains("extractCardHoverAttrs(perm, visual, \"\")"));
    // QA-W17-02: resolve child hover/focus targets to nearest [data-card-name].
    assert!(
        APP_JS.contains(
            "return target.closest(\"[data-card-name]\") || target.closest(CARD_SELECTOR);"
        )
    );
    // QA-W17-03: no-keyword deferred fallback must not clear #card-hover-explainer-pill.
    assert!(APP_JS.contains("function hideKeywordTooltipOnly()"));
    assert!(APP_JS.contains("hideKeywordTooltipOnly();"));
    // QA-W17-04: Escape dismissal suppresses reopen until leaving/blurring the card.
    assert!(APP_JS.contains("let dismissedCardEl = null;"));
    assert!(APP_JS.contains("dismissedCardEl = activeCardEl;"));
    assert!(APP_JS.contains("if (cardEl === dismissedCardEl) return;"));
}

#[test]
fn hover_explainer_styles_support_focus_visible_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".card-hover-explainer-pill {"));
    assert!(STYLES_CSS.contains("min-height: 1.9rem;"));
    assert!(STYLES_CSS.contains("visibility: hidden;"));
    assert!(STYLES_CSS.contains("pointer-events: none;"));
    assert!(STYLES_CSS.contains("body.inspector-open .card-hover-explainer-pill {"));
    assert!(STYLES_CSS.contains(".perm-tile:focus-visible,"));
    assert!(STYLES_CSS.contains(".hand-card-btn:focus-visible {"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    assert!(STYLES_CSS.contains("text-overflow: ellipsis;"));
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
