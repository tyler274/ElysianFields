#![forbid(unsafe_code)]

use ef_mechanic_explainer::{
    CardExplainRequest, ExplainDepth, MechanicExplainer, sanitize_explainer_text_ascii,
};

#[test]
fn sanitize_explainer_text_strips_controls_and_bidi_overrides() {
    let dirty = "Safe\x1b[31m\x00\x07\x7F\u{202B}\u{202E}\u{2067}\u{200B}\u{FEFF} Text\n\tLine2";
    let clean = sanitize_explainer_text_ascii(dirty);
    assert!(clean.is_ascii());
    assert!(!clean.contains('\x1b'));
    assert!(!clean.contains('\x00'));
    assert!(!clean.contains('\x07'));
    assert!(!clean.contains('\x7F'));
    assert!(!clean.contains('?'));
    assert_eq!(clean, "Safe[31m Text\n\tLine2");
}

#[test]
fn explain_card_handles_multibyte_utf8_oracle_text_without_panicking() {
    let explainer = MechanicExplainer::new();
    let req = CardExplainRequest {
        card_name: "Unicode Stress".to_owned(),
        keywords: vec!["Flying".to_owned()],
        oracle_text: "C\u{00E9}line \u{2014} Dandan\u{202E} gains Ward {2}, Trample, and Deathtouch. \u{2605} Vigilance!".to_owned(),
        depth: ExplainDepth::Standard,
        max_tooltips: Some(8),
    };
    let stack = explainer.explain_card(&req);
    assert!(!stack.tooltips.is_empty());
    let ascii = explainer.explain_card_ascii_snapshot(&req);
    assert!(ascii.is_pure_ascii());
}

#[test]
fn catalog_digest_is_deterministic_after_ascii_escaping() {
    let a = MechanicExplainer::new();
    let b = MechanicExplainer::new();
    assert_eq!(a.catalog_digest(), b.catalog_digest());
    assert!(a.entries().len() >= 90);
}
