//! Offline Browser WASM parity QA tests for:
//!
//! 1. Settings motion badge: `Motion: Full` / `Motion: Reduced (0ms)` beside the Reduced Motion
//!    toggle (`#settings-motion-badge`).
//! 2. Deckbuilder header format + deck count pill: `Format: <name> | Deck: <n>/<req>`
//!    (`#db-format-deck-pill`).
//! 3. Lobby banlist overrides caption: `House Bans: <n> | Unbans: <n> | Starters: IMMUNE`
//!    (`#lobby-banlist-overrides-caption`).

#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const INDEX_HTML: &str = include_str!("../web/index.html");

#[test]
fn settings_renders_live_motion_badge_beside_toggle() {
    assert!(APP_JS.contains("function formatSettingsMotionBadge(reducedMotion)"));
    assert!(APP_JS.contains("Motion: Reduced (0ms)"));
    assert!(APP_JS.contains("Motion: Full"));
    assert!(APP_JS.contains("id=\"settings-motion-badge\""));
    assert_eq!(APP_JS.matches("id=\"settings-motion-badge\"").count(), 1);

    let start = STYLES_CSS
        .find(".settings-motion-badge {")
        .expect("missing .settings-motion-badge");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("white-space: nowrap;"));
    assert!(STYLES_CSS.contains(".settings-motion-badge.is-full {"));
    assert!(STYLES_CSS.contains(".settings-motion-badge.is-reduced {"));
}

#[test]
fn deckbuilder_header_renders_format_and_deck_count_pill() {
    assert!(APP_JS.contains("function formatDeckbuilderFormatDeckPill(rule0, db)"));
    assert!(APP_JS.contains("Format: ${formatLabel} | Deck: ${totalCards}/${reqCards}"));
    assert!(APP_JS.contains("id=\"db-format-deck-pill\""));
    assert_eq!(APP_JS.matches("id=\"db-format-deck-pill\"").count(), 1);

    let start = STYLES_CSS
        .find(".db-format-deck-pill {")
        .expect("missing .db-format-deck-pill");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("white-space: nowrap;"));
}

#[test]
fn lobby_renders_banlist_override_counts_caption() {
    assert!(APP_JS.contains("function formatLobbyBanlistOverridesCaption(ov)"));
    assert!(APP_JS.contains("House Bans: ${houseBans} | Unbans: ${unbans} | Starters: IMMUNE"));
    assert!(APP_JS.contains("id=\"lobby-banlist-overrides-caption\""));
    assert_eq!(
        APP_JS
            .matches("id=\"lobby-banlist-overrides-caption\"")
            .count(),
        1
    );

    let start = STYLES_CSS
        .find(".lobby-banlist-overrides-caption {")
        .expect("missing .lobby-banlist-overrides-caption");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("white-space: normal;"));
    assert!(block.contains("overflow-wrap: anywhere;"));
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
