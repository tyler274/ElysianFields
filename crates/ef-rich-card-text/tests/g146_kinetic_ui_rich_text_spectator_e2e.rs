#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-rich-card-text`:
//! XML control/C1/invisible/BiDi escaping and pure-ASCII fallback rendering.

use ef_rich_card_text::escape_xml;

#[test]
fn rich_card_text_escape_xml_strips_controls_c1_and_bidi() {
    let raw = "Tap&Pay<1>\"W\"'U'\x00\x0b\x1b\x7f\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF}";
    assert_eq!(
        escape_xml(raw),
        "Tap&amp;Pay&lt;1&gt;&quot;W&quot;&#39;U&#39;"
    );
}
