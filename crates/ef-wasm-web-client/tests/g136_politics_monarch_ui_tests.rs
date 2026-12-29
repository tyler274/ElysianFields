//! Regression tests for the G136 browser #politics-modal UI:
//! - 4-Seat Commander Truce / Deal Ledger with monotonic countdown & auto-expiry
//! - Per-opponent Goad Status toggles
//! - Single-holder Monarch Crown transfer across Seats 1..=4
//! - Ante / Wager Escrow toggle with Starter Decks Protected badge

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn politics_modal_shell_containment_and_deal_ledger_wired() {
    assert!(INDEX_HTML.contains("id=\"politics-open-btn\""));
    assert!(INDEX_HTML.contains(">\n            Politics\n          </button>"));
    assert!(INDEX_HTML.contains("id=\"politics-modal\""));
    assert!(INDEX_HTML.contains("id=\"politics-modal-body\""));
    assert!(STYLES_CSS.contains("#politics-modal .g77-modal"));
    assert!(STYLES_CSS.contains("#politics-modal .g77-modal-body"));
    assert!(STYLES_CSS.contains("overflow-x: hidden;"));
    assert!(APP_JS.contains("\"politics-modal\","));
    assert!(APP_JS.contains("function renderPoliticsModal()"));
    assert!(APP_JS.contains("id=\"politics-create-deal-btn\""));
    assert!(APP_JS.contains("id=\"politics-advance-turn-btn\""));
    assert!(APP_JS.contains("Cannot create a truce between the same seat."));
    assert!(APP_JS.contains("Math.max(0, deal.remainingTurns - 1)"));
}

#[test]
fn goad_toggles_and_single_holder_monarch_crown_wired() {
    assert!(APP_JS.contains("id=\"politics-goad-section\""));
    assert!(APP_JS.contains("data-goad-toggle="));
    assert!(APP_JS.contains("Goaded"));
    assert!(APP_JS.contains("id=\"politics-monarch-section\""));
    assert!(APP_JS.contains("data-monarch-seat="));
    assert!(APP_JS.contains("Crown Holder: ${crownHolderLabel} (1/1 Active)"));
    assert!(STYLES_CSS.contains(".politics-goaded-pill"));
    assert!(STYLES_CSS.contains(".politics-monarch-active"));
}

#[test]
fn ante_escrow_protects_starter_decks_without_external_urls() {
    assert!(APP_JS.contains("id=\"politics-ante-section\""));
    assert!(APP_JS.contains("id=\"politics-ante-toggle-btn\""));
    assert!(APP_JS.contains("id=\"politics-starter-protected-badge\""));
    assert!(APP_JS.contains("Starter Decks Protected"));
    assert!(APP_JS.contains("Soulbound starter decks can never be staked or lost."));
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        assert!(!doc.contains("<script src=\"http"));
        assert!(!doc.contains("xlink:href=\"http"));
    }
}
