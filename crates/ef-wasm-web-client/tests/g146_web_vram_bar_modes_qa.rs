//! Offline Browser WASM parity QA tests for:
//!
//! 1. Live zero-restart VRAM budget bar + `[GREEN|YELLOW|RED]` tier badge inside Settings backed
//!    directly by `computeVramBudgetMb()` (zero duplicated math).
//! 2. Compact single-line Main Menu `Play Modes` summary strip (`1v1 | 4p Commander | Draft |
//!    Story | Roguelike | Stage3D`).
//! 3. Compact Tabletop `Auto-Pass [A]` hint badge inside `#tabletop-shortcut-strip`.

#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");
const INDEX_HTML: &str = include_str!("../web/index.html");

#[test]
fn settings_vram_meter_renders_live_tier_badge_and_preserves_summary() {
    assert!(APP_JS.contains("const tierBadge = status === \"over\" ? \"RED\" : status === \"warn\" ? \"YELLOW\" : \"GREEN\";"));
    assert!(APP_JS.contains("id=\"settings-vram-meter\""));
    assert!(APP_JS.contains("id=\"settings-vram-summary\""));
    assert!(APP_JS.contains("${vram.usedMb} MB / ${vram.budgetMb} MB (${vram.statusLabel})"));
    assert!(APP_JS.contains("id=\"settings-vram-tier-badge\""));
    assert!(APP_JS.contains("[${vram.tierBadge}] | Zero-Restart"));
    assert_eq!(APP_JS.matches("id=\"settings-vram-tier-badge\"").count(), 1);

    let start = STYLES_CSS
        .find(".vram-tier-badge {")
        .expect("missing .vram-tier-badge");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-shrink: 0;"));
    assert!(block.contains("white-space: nowrap;"));
    assert!(STYLES_CSS.contains(".vram-tier-badge.safe {"));
    assert!(STYLES_CSS.contains(".vram-tier-badge.warn {"));
    assert!(STYLES_CSS.contains(".vram-tier-badge.over {"));
}

#[test]
fn hero_renders_single_line_play_modes_summary_strip() {
    assert!(APP_JS.contains("id=\"hero-play-modes-strip\""));
    assert!(
        APP_JS.contains("Play Modes: 1v1 | 4p Commander | Draft | Story | Roguelike | Stage3D")
    );
    assert_eq!(APP_JS.matches("id=\"hero-play-modes-strip\"").count(), 1);

    let start = STYLES_CSS
        .find(".hero-play-modes-strip {")
        .expect("missing .hero-play-modes-strip");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("flex-wrap: nowrap;"));
    assert!(block.contains("white-space: nowrap;"));
    assert!(block.contains("flex-shrink: 0;"));
}

#[test]
fn tabletop_shortcut_strip_renders_autopass_hotkey_hint_badge() {
    assert!(APP_JS.contains("id=\"tabletop-autopass-hint-badge\""));
    assert!(APP_JS.contains(">Auto-Pass [A]</span>"));
    assert_eq!(
        APP_JS
            .matches("id=\"tabletop-autopass-hint-badge\"")
            .count(),
        1
    );

    let start = STYLES_CSS
        .find(".tabletop-autopass-hint-badge {")
        .expect("missing .tabletop-autopass-hint-badge");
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
