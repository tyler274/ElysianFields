#![forbid(unsafe_code)]

use ef_replicon_transport::auth::{MAX_CLIENT_LABEL_BYTES, sanitize_client_label};

#[test]
fn replicon_client_label_strips_c1_invisible_bidi_and_bounds_length() {
    let hostile = "Stelle\u{0000}\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2060}\u{2065}\u{2066}\u{2069}\u{FEFF}!";
    assert_eq!(sanitize_client_label(hostile), "Stelle!");

    let huge = "a".repeat(MAX_CLIENT_LABEL_BYTES * 3);
    assert_eq!(sanitize_client_label(&huge).len(), MAX_CLIENT_LABEL_BYTES);
}
