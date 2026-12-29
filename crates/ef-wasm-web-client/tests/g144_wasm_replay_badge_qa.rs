#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn replay_progress_badge_reports_event_seed_and_determinism() {
    assert!(APP_JS.contains("seed: \"0xEF136001\","));
    assert!(APP_JS.contains("function computeReplayProgressBadge(idx)"));
    assert!(APP_JS.contains("Event ${eventNum} / ${total} | Seed: ${seed} | Deterministic"));
    assert!(APP_JS.contains("id=\"replay-progress-badge\""));
    assert!(APP_JS.contains("computeReplayProgressBadge(idx)"));
    assert!(
        APP_JS.contains(
            "const keepFocus = document.activeElement?.id === \"replay-scrubber-input\";"
        )
    );
    assert!(APP_JS.contains("document.getElementById(\"replay-scrubber-input\")?.focus();"));
    assert!(APP_JS.contains("scrubberEl?.addEventListener(\"input\", handleReplayScrubberEvent);"));
    assert!(
        APP_JS.contains("scrubberEl?.addEventListener(\"change\", handleReplayScrubberEvent);")
    );
}

#[test]
fn modal_readouts_wrap_without_ellipsis_and_replay_badge_is_accessible() {
    assert!(STYLES_CSS.contains(".replay-section {"));
    assert!(STYLES_CSS.contains(".replay-progress-badge {"));
    assert!(STYLES_CSS.contains(".replay-progress-badge:focus-visible,"));
    assert!(STYLES_CSS.contains("#replay-scrubber-input:focus-visible {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    for selector in [
        ".lapidary-preview-readout {",
        ".mixer-thunder-readout {",
        ".politics-ante-ledger-readout {",
    ] {
        let start = STYLES_CSS
            .find(selector)
            .unwrap_or_else(|| panic!("missing selector {selector}"));
        let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
        assert!(
            block.contains("white-space: normal;"),
            "{selector} missing white-space: normal"
        );
        assert!(
            block.contains("overflow-wrap: anywhere;"),
            "{selector} missing overflow-wrap: anywhere"
        );
        assert!(
            !block.contains("text-overflow: ellipsis;"),
            "{selector} should not truncate with ellipsis"
        );
    }
    for (name, doc) in [("app.js", APP_JS), ("styles.css", STYLES_CSS)] {
        assert!(doc.is_ascii(), "{name} contains non-ASCII byte");
        assert!(
            !doc.contains(concat!("console.", "error(")),
            "{name} calls console error"
        );
        assert!(
            !doc.contains(concat!("console.", "warn(")),
            "{name} calls console warn"
        );
    }
}
