#![forbid(unsafe_code)]

const APP_JS: &str = include_str!("../web/app.js");
const STYLES_CSS: &str = include_str!("../web/styles.css");

#[test]
fn chat_guard_strip_wires_isolation_spoiler_badges_and_bidi_stripping() {
    assert!(APP_JS.contains("const CHAT_INVISIBLE_BIDI_RE ="));
    assert!(APP_JS.contains("function computeChatGuardState(c)"));
    assert!(APP_JS.contains("id=\"chat-guard-strip\""));
    assert!(APP_JS.contains("id=\"chat-whisper-isolated-badge\""));
    assert!(APP_JS.contains("[WHISPER ISOLATED]"));
    assert!(APP_JS.contains("id=\"chat-spoiler-firewall-badge\""));
    assert!(APP_JS.contains("[SPOILER FIREWALL: ACTIVE]"));
    assert!(APP_JS.contains("id=\"chat-guard-readout\""));
    assert!(APP_JS.contains("Leak Audit: ${leakLabel} | Stripped Invisible/Bidi: ${strippedTotal} | Rate Limit: ${rateUsed}/${CHAT_RATE_LIMIT_MAX} (${rateState})"));
    assert!(APP_JS.contains("e.text.replace(CHAT_INVISIBLE_BIDI_RE, \"\")"));
}

#[test]
fn chat_guard_styles_prevent_collapse_wrap_readout_and_stay_pure_ascii() {
    assert!(STYLES_CSS.contains(".chat-guard-strip {"));
    assert!(STYLES_CSS.contains("flex-shrink: 0;"));
    assert!(STYLES_CSS.contains("min-height: max-content;"));
    assert!(STYLES_CSS.contains("overflow: visible;"));
    assert!(STYLES_CSS.contains(".chat-guard-strip:focus-visible,"));
    assert!(STYLES_CSS.contains("outline: 2px solid var(--gold-bright);"));
    let start = STYLES_CSS
        .find(".chat-guard-readout {")
        .expect("missing .chat-guard-readout");
    let block = &STYLES_CSS[start..start + STYLES_CSS[start..].find('}').unwrap()];
    assert!(block.contains("white-space: normal;"));
    assert!(block.contains("overflow-wrap: anywhere;"));
    assert!(!block.contains("text-overflow: ellipsis;"));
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
