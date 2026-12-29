//! G143.20 QA suite verifying top-nav ARIA/tooltip parity, keyboard focus-ring
//! visibility, and preserved G143.1 inactive-tab and tile-ellipsis fixes in
//! `ef-wasm-web-client`.

#![forbid(unsafe_code)]

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn top_nav_tabs_and_brand_have_pure_ascii_title_and_aria_labels() {
    assert!(INDEX_HTML.contains("<nav class=\"top-nav\" aria-label=\"Primary navigation\">"));

    for nav_id in ["MainMenu", "Deckbuilder", "Lobby", "Tabletop"] {
        let needle = format!("data-nav=\"{nav_id}\"");
        let line = INDEX_HTML
            .lines()
            .find(|l| l.contains(&needle) && l.contains("class=\"nav-btn\""))
            .unwrap_or_else(|| panic!("missing .nav-btn for {nav_id}"));
        assert!(line.is_ascii(), "nav line must be pure ASCII: {line}");
        assert!(line.contains("title=\""), "missing title on {nav_id}");
        assert!(
            line.contains("aria-label=\""),
            "missing aria-label on {nav_id}"
        );
    }

    let brand_line = INDEX_HTML
        .lines()
        .find(|l| l.contains("class=\"brand\""))
        .expect("brand element present");
    assert!(brand_line.is_ascii());
    assert!(brand_line.contains("role=\"button\""));
    assert!(brand_line.contains("tabindex=\"0\""));
    assert!(brand_line.contains("title=\""));
    assert!(brand_line.contains("aria-label=\""));
}

#[test]
fn render_topbar_syncs_aria_current_and_bind_nav_supports_keyboard() {
    assert!(APP_JS.contains("btn.setAttribute(\"aria-current\", \"page\");"));
    assert!(APP_JS.contains("btn.removeAttribute(\"aria-current\");"));
    assert!(APP_JS.contains("btn.blur();"));
    assert!(APP_JS.contains("el.tagName !== \"BUTTON\""));
    assert!(APP_JS.contains("ev.key === \"Enter\" || ev.key === \" \""));
    assert!(!APP_JS.contains("console.error("));
    assert!(!APP_JS.contains("console.warn("));
    assert!(!INDEX_HTML.contains("console.error("));
    assert!(!INDEX_HTML.contains("console.warn("));
}

#[test]
fn styles_provide_focus_visible_rings_and_preserve_g143_1_fixes() {
    assert!(STYLES_CSS.contains(".brand:focus-visible"));
    assert!(STYLES_CSS.contains(".nav-btn:focus-visible"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    assert!(STYLES_CSS.contains("outline-offset: 2px;"));
    assert!(STYLES_CSS.contains(".nav-btn:not(.active):not([aria-current=\"page\"])"));
    assert!(STYLES_CSS.contains(".perm-tile-name"));
    assert!(STYLES_CSS.contains("text-overflow: ellipsis;"));
}
