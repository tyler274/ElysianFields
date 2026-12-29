//! Offline Browser WASM QA tests for the Tabletop `Combat/Stack Demo` toolbar button,
//! live declared combat/stack pill counts, and CSS/asset hygiene.

#![forbid(unsafe_code)]

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn combat_stack_demo_button_dispatches_showcase_and_enables_arrows() {
    assert!(APP_JS.contains("id=\"act-combat-stack-demo\""));
    assert!(APP_JS.contains("Combat/Stack Demo"));
    assert_eq!(APP_JS.matches("id=\"act-combat-stack-demo\"").count(), 1);
    assert!(APP_JS.contains("cmd: \"load_combat_stack_showcase\", seed: 42"));
    assert!(APP_JS.contains("if (!state.targeting_overlay?.enabled)"));
    assert!(APP_JS.contains("dispatch({ cmd: \"ToggleTargetingArrows\" });"));
}

#[test]
fn stack_combat_pill_reflects_declared_attackers_and_blockers() {
    assert!(APP_JS.contains("snap?.combat?.attackers"));
    assert!(APP_JS.contains("snap?.combat?.blockers"));
    assert!(APP_JS.contains("id=\"tabletop-stack-combat-pill\""));
    assert!(APP_JS.contains("Stack: ${stackCount} | Atk: ${atkCount} | Blk: ${blkCount}"));
}

#[test]
fn preserves_css_balance_reduced_motion_and_clean_room_assets() {
    assert!(STYLES_CSS.contains(".btn-demo-showcase {"));
    assert!(STYLES_CSS.contains("html[data-reduced-motion=\"true\"] .btn-demo-showcase"));
    let lap_start = STYLES_CSS
        .find(".lapidary-keyart-banner {")
        .expect("missing .lapidary-keyart-banner");
    let lap_block = &STYLES_CSS[lap_start..lap_start + STYLES_CSS[lap_start..].find('}').unwrap()];
    assert!(
        lap_block.contains("flex-shrink: 0;"),
        ".lapidary-keyart-banner must set flex-shrink: 0;"
    );
    assert_eq!(
        STYLES_CSS.matches('{').count(),
        STYLES_CSS.matches('}').count(),
        "unbalanced braces in styles.css"
    );
    for id in [
        "act-arrows-toggle",
        "tabletop-stack-combat-pill",
        "db-format-deck-pill",
        "lobby-banlist-overrides-caption",
        "settings-motion-badge",
        "lobby-privacy-caption",
        "lobby-readiness-strip",
        "settings-toggle-reduced-motion",
        "lapidary-keyart-banner",
    ] {
        let needle = format!("id=\"{id}\"");
        assert!(
            INDEX_HTML.contains(&needle) || APP_JS.contains(&needle),
            "missing required QA id: {id}"
        );
    }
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
        assert!(
            !doc.contains("https://cdn.") && !doc.contains("http://cdn."),
            "{name} references external CDN"
        );
        assert!(
            !doc.contains(concat!("/", "home/")),
            "{name} leaks local home path"
        );
    }
}
