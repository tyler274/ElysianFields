//! Offline Browser WASM parity QA tests for stack/combat counts, lobby privacy caption,
//! and Deckbuilder 1-click `Clear Kind` chip.
//!
//! 1. Tabletop phase strip renders `#tabletop-stack-combat-pill` backed by
//!    `computeTabletopStackCombatCounts(snap, tt)` (`Stack: <n> | Atk: <n> | Blk: <n>`).
//! 2. Lobby readiness strip renders `#lobby-privacy-caption` backed by
//!    `formatLobbyPrivacyCaption(visOpen)` (`Host Validation Only` vs `Open Decklists`).
//! 3. Deckbuilder `#db-kind-filter-row` renders `#db-clear-kind-btn` (`data-deck-kind-filter="all"`)
//!    only when `localDeckKindFilter !== "all"`.

#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const INDEX_HTML: &str = include_str!("../web/index.html");

#[test]
fn tabletop_phase_bar_renders_stack_atk_blk_counts_pill() {
    assert!(APP_JS.contains("function computeTabletopStackCombatCounts(snap, tt)"));
    assert!(APP_JS.contains("id=\"tabletop-stack-combat-pill\""));
    assert!(APP_JS.contains("Stack: ${stackCount} | Atk: ${atkCount} | Blk: ${blkCount}"));
    assert!(APP_JS.contains("la.action_kind === \"declare_attackers\""));
    assert!(APP_JS.contains("la.action_kind === \"declare_blockers\""));
    assert_eq!(
        APP_JS.matches("id=\"tabletop-stack-combat-pill\"").count(),
        1
    );

    let start = STYLES_CSS
        .find(".tabletop-stack-combat-pill {")
        .expect("missing .tabletop-stack-combat-pill");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("white-space: nowrap;"));
    assert!(STYLES_CSS.contains(".tabletop-stack-combat-pill.has-stack {"));
    assert!(STYLES_CSS.contains(".tabletop-stack-combat-pill.has-combat {"));
}

#[test]
fn lobby_renders_closed_and_open_privacy_rule_caption() {
    assert!(APP_JS.contains("function formatLobbyPrivacyCaption(visOpen)"));
    assert!(APP_JS.contains("id=\"lobby-privacy-caption\""));
    assert!(APP_JS.contains(
        "Privacy: Host Validation Only - opponent decklists, hands, and libraries stay hidden."
    ));
    assert!(APP_JS.contains("Privacy: Open Decklists - submitted decklists are visible; hands and libraries stay hidden."));
    assert_eq!(APP_JS.matches("id=\"lobby-privacy-caption\"").count(), 1);

    let start = STYLES_CSS
        .find(".lobby-privacy-caption {")
        .expect("missing .lobby-privacy-caption");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("white-space: normal;"));
    assert!(block.contains("overflow-wrap: anywhere;"));
    assert!(STYLES_CSS.contains(".lobby-privacy-caption.is-closed {"));
    assert!(STYLES_CSS.contains(".lobby-privacy-caption.is-open {"));
}

#[test]
fn deckbuilder_clear_kind_button_is_conditional_and_resets_to_all() {
    assert!(APP_JS.contains("localDeckKindFilter !== \"all\""));
    assert!(APP_JS.contains("id=\"db-clear-kind-btn\""));
    assert!(APP_JS.contains("data-deck-kind-filter=\"all\""));
    assert!(APP_JS.contains(">Clear Kind</button>"));
    assert_eq!(APP_JS.matches("id=\"db-clear-kind-btn\"").count(), 1);

    let start = STYLES_CSS
        .find(".db-clear-kind-btn {")
        .expect("missing .db-clear-kind-btn");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("white-space: nowrap;"));
}

#[test]
fn web_assets_preserve_ascii_offline_and_no_console_errors() {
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
    }
}
