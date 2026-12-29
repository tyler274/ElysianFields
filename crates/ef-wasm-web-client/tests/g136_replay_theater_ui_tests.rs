//! Regression tests for the G136 browser #replay-modal UI:
//! - Compact topbar Replay button and overflow-safe modal/scrubber containment
//! - Prominent Hidden Info Redacted privacy badge (zero hidden opponent hand cards)
//! - Deterministic T1..=T8 turn scrubber, Step Back/Next, Play/Pause, 1x/2x/4x speed
//! - Monotonic replay event log highlighting the current frame

const INDEX_HTML: &str = include_str!("../web/index.html");
const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn replay_modal_shell_containment_and_range_scrubber_wired() {
    assert!(INDEX_HTML.contains("id=\"replay-open-btn\""));
    assert!(INDEX_HTML.contains(">\n            Replay\n          </button>"));
    assert!(INDEX_HTML.contains("id=\"replay-modal\""));
    assert!(INDEX_HTML.contains("id=\"replay-modal-body\""));
    assert!(STYLES_CSS.contains("#replay-modal .g77-modal"));
    assert!(STYLES_CSS.contains("#replay-modal .g77-modal-body"));
    assert!(STYLES_CSS.contains("#replay-scrubber-input"));
    assert!(STYLES_CSS.contains("box-sizing: border-box;"));
    assert!(STYLES_CSS.contains("max-width: 100%;"));
    assert!(STYLES_CSS.contains("margin: 0;"));
    assert!(STYLES_CSS.contains("overflow-x: hidden;"));
    assert!(APP_JS.contains("\"replay-modal\","));
    assert!(APP_JS.contains("function renderReplayModal()"));
    assert!(APP_JS.contains("id=\"replay-scrubber-input\""));
}

#[test]
fn replay_privacy_badge_playback_controls_and_snapshot_wired() {
    assert!(APP_JS.contains("id=\"replay-privacy-badge\""));
    assert!(APP_JS.contains("Hidden Info Redacted"));
    assert!(APP_JS.contains("id=\"replay-step-back-btn\""));
    assert!(APP_JS.contains("id=\"replay-step-next-btn\""));
    assert!(APP_JS.contains("id=\"replay-play-toggle-btn\""));
    assert!(APP_JS.contains("data-replay-speed="));
    assert!(APP_JS.contains("id=\"replay-turn-value\""));
    assert!(APP_JS.contains("id=\"replay-active-seat-value\""));
    assert!(APP_JS.contains("id=\"replay-stack-depth-value\""));
    assert!(APP_JS.contains("id=\"replay-life-totals\""));
    assert!(APP_JS.contains("REPLAY_THEATER_FRAMES"));
    assert!(APP_JS.contains("turn: 8, activeSeat: 4"));
}

#[test]
fn replay_event_log_highlights_active_frame_without_external_urls() {
    assert!(APP_JS.contains("id=\"replay-event-log\""));
    assert!(APP_JS.contains("replay-event-active"));
    assert!(APP_JS.contains("aria-current=\"step\""));
    assert!(STYLES_CSS.contains(".replay-event-active"));
    for doc in [INDEX_HTML, APP_JS, STYLES_CSS] {
        assert!(!doc.contains("<script src=\"http"));
        assert!(!doc.contains("xlink:href=\"http"));
    }
}
