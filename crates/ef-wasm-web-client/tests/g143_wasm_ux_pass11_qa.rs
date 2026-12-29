#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn top_nav_syncs_aria_current_blurs_inactive_and_clears_red_fill() {
    assert!(APP_JS.contains("const isActive = btn.getAttribute(\"data-nav\") === state.screen;"));
    assert!(APP_JS.contains("btn.classList.toggle(\"active\", isActive);"));
    assert!(APP_JS.contains("btn.setAttribute(\"aria-current\", \"page\");"));
    assert!(APP_JS.contains("btn.removeAttribute(\"aria-current\");"));
    assert!(APP_JS.contains("btn.blur();"));

    assert!(STYLES_CSS.contains(".nav-btn:not(.active):not([aria-current=\"page\"])"));
    assert!(STYLES_CSS.contains(".nav-btn:not(.active):not([aria-current=\"page\"])::before"));
    assert!(STYLES_CSS.contains(
        "html[data-kinetic-theme=\"punk-cutout\"] .nav-btn:not(.active):not([aria-current=\"page\"]):not(:hover)"
    ));
    assert!(STYLES_CSS.contains("background: transparent;"));
    assert!(STYLES_CSS.contains("box-shadow: none;"));
    assert!(STYLES_CSS.contains("transition-property: transform, color, border-color;"));
    assert!(STYLES_CSS.contains("animation: none;"));
}

#[test]
fn compact_battlefield_tiles_use_flex_ellipsis_and_full_name_tooltips() {
    assert!(APP_JS.contains("data-card-name=\"${escapeHtml(perm.name)}\""));
    assert!(APP_JS.contains("data-rules-text=\"${escapeHtml(permRules)}\""));
    assert!(APP_JS.contains("data-keywords=\"${escapeHtml(permKeywords)}\""));
    assert!(
        APP_JS.contains(
            "<span class=\"perm-tile-name\" title=\"${escapeHtml(perm.name)}\">${escapeHtml(perm.name)}</span>"
        )
    );
    assert!(APP_JS.contains("<strong class=\"perm-tile-pt\">"));

    assert!(STYLES_CSS.contains(".perm-tile-name {"));
    assert!(STYLES_CSS.contains("min-width: 0;"));
    assert!(STYLES_CSS.contains("flex: 1 1 auto;"));
    assert!(STYLES_CSS.contains("overflow: hidden;"));
    assert!(STYLES_CSS.contains("text-overflow: ellipsis;"));
    assert!(STYLES_CSS.contains("white-space: nowrap;"));
    assert!(STYLES_CSS.contains(".perm-tile-pt {"));
    assert!(STYLES_CSS.contains("flex: 0 0 auto;"));
}

#[test]
fn web_assets_stay_free_of_console_errors_and_preserve_rule0_diffs() {
    assert!(!APP_JS.contains("console.error("));
    assert!(!APP_JS.contains("console.warn("));
    assert!(APP_JS.contains("Active Rule-0 Diffs"));
    assert!(APP_JS.contains("lobby-rule0-hash"));
    assert!(APP_JS.contains("combinedDiffs"));
}
