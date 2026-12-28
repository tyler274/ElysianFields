#![forbid(unsafe_code)]

use ef_public_site::{
    PUBLIC_MAX_BODY_BYTES, PublicIngressGuard, RobotsPolicy, escape_html, render_semantic_page,
    sha256_hex,
};

#[test]
fn escape_html_strips_control_invisible_and_bidi_chars_and_escapes_markup() {
    let raw = "<script>\u{202E}\u{200B}\u{0085}\u{00AD}\u{FEFF}alert('x') & \"y\"</script>";
    let escaped = escape_html(raw);
    assert!(!escaped.contains('<'));
    assert!(!escaped.contains('>'));
    assert!(!escaped.contains('\u{202E}'));
    assert!(!escaped.contains('\u{200B}'));
    assert!(!escaped.contains('\u{0085}'));
    assert!(!escaped.contains('\u{00AD}'));
    assert!(!escaped.contains('\u{FEFF}'));
    assert!(escaped.contains("&lt;script&gt;"));
    assert!(escaped.contains("&#39;x&#39;"));
    assert!(escaped.contains("&amp;"));
    assert!(escaped.contains("&quot;y&quot;"));
}

#[test]
fn semantic_page_ingress_guard_and_sha256_vector_hold() {
    let page = render_semantic_page(
        "Title\u{202E}",
        "Desc\u{200B}",
        "/safe",
        RobotsPolicy::IndexFollow,
        "<p>Hello</p>",
    );
    assert!(!page.contains("<canvas"));
    assert!(!page.contains('\u{202E}'));
    assert!(!page.contains('\u{200B}'));

    let mut guard = PublicIngressGuard::new(2, 10_000);
    assert_eq!(
        guard.check("127.0.0.1", PUBLIC_MAX_BODY_BYTES + 1, 0),
        Err(413)
    );
    assert!(guard.check("127.0.0.1", 128, 0).is_ok());
    assert!(guard.check("127.0.0.1", 128, 100).is_ok());
    assert_eq!(guard.check("127.0.0.1", 128, 200), Err(429));

    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
