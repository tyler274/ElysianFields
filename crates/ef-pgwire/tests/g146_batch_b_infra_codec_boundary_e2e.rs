//! G146 Batch B E2E coverage for `ef-pgwire`: invisible/BiDi/control rejection
//! across connection URL fields and backend frame length bounds.

#![forbid(unsafe_code)]

use ef_pgwire::config::PgConnectionConfig;
use ef_pgwire::protocol::{MAX_BACKEND_FRAME_BYTES, validate_backend_frame_len};

#[test]
fn pgwire_rejects_invisible_bidi_url_fields_and_oversized_frames() {
    for bad_url in [
        "postgres://user\u{200B}:pw@127.0.0.1:5432/db",
        "postgres://user:pw@127.0.0.1:5432/db\u{202E}",
        "postgres://user:pw@127.0.0.1:5432/db?application_name=app\u{FEFF}",
        "postgres://user:pw@127.0.0.1:5432/db?application_name=app\u{00AD}",
    ] {
        assert!(
            PgConnectionConfig::parse_url(bad_url).is_err(),
            "expected rejection for {bad_url:?}"
        );
    }

    assert!(validate_backend_frame_len(0).is_err());
    assert!(validate_backend_frame_len(3).is_err());
    assert!(validate_backend_frame_len(MAX_BACKEND_FRAME_BYTES + 1).is_err());
    assert_eq!(validate_backend_frame_len(4).expect("min frame"), 0);
}
