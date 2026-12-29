//! Regression tests for Cast/Wait mana affordability (hand + Command Zone with tax),
//! bottom-right toast clearance, right-docked Inspector drawer, and inline clean-room
//! SVG kinetic emblems.

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn cast_wait_affordability_covers_hand_and_command_zone_with_tax() {
    assert!(APP_JS.contains("function landProducesColors("));
    assert!(APP_JS.contains("function parseManaCostSpec("));
    assert!(APP_JS.contains("function canAffordManaCost("));
    assert!(APP_JS.contains("humanSeat.commander_tax"));
    assert!(
        APP_JS.contains(
            "const cmdHint = isMulligan ? \"Keep First\" : canCast ? \"Cast\" : \"Wait\";"
        )
    );
    assert!(APP_JS.contains(
        "const cmdDisabled = isMulligan || !canCast ? `disabled aria-disabled=\"true\"` : \"\";"
    ));
    assert!(APP_JS.contains("const isCastableGlow ="));
    assert!(APP_JS.contains("visual?.playability_glow === \"CastSorcery\""));
    assert!(APP_JS.contains("visual?.playability_glow === \"CastSorceryMain\""));
    assert!(APP_JS.contains("visual?.playability_glow === \"CastInstantPriority\""));
    assert!(
        APP_JS.contains("playableIds.has(Number(card.object_id)) || (!isLand && isCastableGlow)")
    );
    assert!(APP_JS.contains("castableCommanderIds.has(Number(cmd.object_id)) && affordable"));
    assert!(APP_JS.contains("action: \"CastSpell\", object_id: objectId, auto_tap: true"));
}

#[test]
fn toast_bottom_right_and_inspector_docked_without_overlap() {
    assert!(STYLES_CSS.contains("bottom: 18px;"));
    assert!(STYLES_CSS.contains("right: 18px;"));
    assert!(STYLES_CSS.contains("top: auto;"));
    assert!(STYLES_CSS.contains("width: min(340px, 26vw);"));
    assert!(STYLES_CSS.contains("right: 12px;"));
    assert!(!STYLES_CSS.contains("top: 132px;"));
    assert!(
        !STYLES_CSS
            .contains("body.inspector-open .tabletop-layout {\n    grid-template-columns: 1fr;")
    );
    assert!(STYLES_CSS.contains("body.inspector-open .tabletop-banner,"));
    assert!(STYLES_CSS.contains("body.inspector-open .phase-banner,"));
    assert!(STYLES_CSS.contains("body.inspector-open .phase-rail,"));
    assert!(STYLES_CSS.contains("body.inspector-open .combat-quick-bar"));
    assert!(STYLES_CSS.contains("margin-right: min(352px, 27vw);"));
    assert!(
        STYLES_CSS.contains("grid-template-columns: minmax(0, 1fr) max(290px, min(352px, 27vw));")
    );
}

#[test]
fn inline_clean_room_svg_emblems_present_without_external_urls() {
    assert!(INDEX_HTML.contains("class=\"ef-emblem-brand\""));
    assert!(APP_JS.contains("SVG_EMBLEM_COMMANDER"));
    assert!(APP_JS.contains("SVG_EMBLEM_DECKBUILDER"));
    assert!(APP_JS.contains("SVG_EMBLEM_MANA_WHEEL"));
    assert!(APP_JS.contains("SVG_EMBLEM_AUTOPASS"));
    assert!(STYLES_CSS.contains(".ef-emblem-sm"));
    assert!(STYLES_CSS.contains(".ef-emblem-bolt"));
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        assert!(!doc.contains("<script src=\"http"));
        assert!(!doc.contains("xlink:href=\"http"));
    }
    assert_eq!(APP_JS.matches("addEventListener(\"mouseenter\"").count(), 1);
    assert_eq!(APP_JS.matches("addEventListener(\"mouseleave\"").count(), 1);
    assert!(APP_JS.contains("\"Play Land\""));
}

#[test]
fn keyword_tooltip_suppressed_while_inspector_drawer_open() {
    assert!(STYLES_CSS.contains("body.inspector-open #card-keyword-tooltip"));
    assert!(STYLES_CSS.contains("display: none !important;"));
    assert!(
        STYLES_CSS.contains(
            "body:not(.inspector-open):has(#card-keyword-tooltip:not([hidden]):not([aria-hidden=\"true\"])) .toast-stack"
        )
    );
    assert!(
        APP_JS
            .matches("if (document.body.classList.contains(\"inspector-open\"))")
            .count()
            >= 3
    );
    assert!(APP_JS.contains("window.__efRenderKeywordInspectorTooltip(null);"));
}
