//! Regression tests guarding browser web UI fixes for empty modals, modal Escape/focus
//! trap, Lobby Rule-0 toggles, hand button disabled state, dynamic Auto-Tap strip,
//! non-squishing Inspector drawer, toast clearance, and above-the-fold hero layout.

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn modals_have_interactive_fallbacks_escape_and_focus_trap() {
    for fn_name in [
        "function renderProfileModal()",
        "function renderChatModal()",
        "function renderMixerModal()",
        "function renderShortcutsModal()",
    ] {
        assert!(APP_JS.contains(fn_name), "missing {fn_name}");
    }
    // Must not bail out silently when optional state slices are absent.
    assert!(!APP_JS.contains("if (!body || !state?.profile) return;"));
    assert!(!APP_JS.contains("if (!body || !state?.table_chat) return;"));
    assert!(!APP_JS.contains("if (!body || !state?.stem_mixer) return;"));
    assert!(!APP_JS.contains("if (!body || !state?.shortcuts_a11y) return;"));

    assert!(APP_JS.contains("function openModalDialog("));
    assert!(APP_JS.contains("function closeModalDialog("));
    assert!(APP_JS.contains("e.key === \"Tab\" && openModal"));
    assert!(APP_JS.contains("lastModalTrigger.focus()"));
    assert!(APP_JS.contains("ALL_MODAL_IDS"));
    assert!(INDEX_HTML.contains("id=\"profile-modal-body\""));
    assert!(INDEX_HTML.contains("id=\"chat-modal-body\""));
    assert!(INDEX_HTML.contains("id=\"mixer-modal-body\""));
    assert!(INDEX_HTML.contains("id=\"shortcuts-modal-body\""));
}

#[test]
fn lobby_rule0_toggles_hand_disabled_and_dynamic_autotap_wired() {
    assert!(APP_JS.contains("id=\"lobby-toggle-visibility\""));
    assert!(APP_JS.contains("id=\"lobby-toggle-banlist\""));
    assert!(APP_JS.contains("id=\"lobby-toggle-ante\""));
    assert!(APP_JS.contains("id=\"lobby-rule0-hash\""));
    assert!(APP_JS.contains("computeRule0SummaryTag"));

    // Uncastable hand cards must receive actual HTML disabled attribute.
    assert!(APP_JS.contains("isMulligan || !canPlay ? `disabled aria-disabled=\"true\"`"));

    // Dynamic Auto-Tap strip computed from actual untapped battlefield lands.
    assert!(APP_JS.contains("id=\"dynamic-autotapper-strip\""));
    assert!(APP_JS.contains("(humanSeat.battlefield || []).filter("));
    assert!(!APP_JS.contains("state.auto_tapper.highlighted_labels"));

    // Preserve single hover-tooltip listener and Play Land text.
    assert_eq!(APP_JS.matches("addEventListener(\"mouseenter\"").count(), 1);
    assert_eq!(APP_JS.matches("addEventListener(\"mouseleave\"").count(), 1);
    assert!(APP_JS.contains("\"Play Land\""));
}

#[test]
fn inspector_overlay_toast_clearance_and_kinetic_themes_present() {
    assert!(!STYLES_CSS.contains("width: calc(100% - 440px);"));
    assert!(STYLES_CSS.contains("bottom: 18px;"));
    assert!(STYLES_CSS.contains(".rule0-toggle-grid"));
    assert!(STYLES_CSS.contains("data-kinetic-theme=\"punk-cutout\""));
    assert!(STYLES_CSS.contains("data-kinetic-theme=\"painterly-serif\""));
    assert!(STYLES_CSS.contains("data-kinetic-theme=\"sticker-orbit\""));
    assert!(STYLES_CSS.contains("data-reduced-motion=\"true\""));
    assert!(INDEX_HTML.contains("data-kinetic-theme=\"punk-cutout\""));
}
