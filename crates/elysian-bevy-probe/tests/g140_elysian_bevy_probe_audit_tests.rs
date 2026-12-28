//! Security, bounds, and determinism regression tests for `elysian-bevy-probe`.

#![forbid(unsafe_code)]

use elysian_bevy_probe::{MAX_TRANSCRIPT_BYTES, TranscriptModel, is_valid_probe_route};
use elysian_smoke::{BuildTarget, WEB_SUBPATH};

#[test]
fn probe_route_rejects_control_backslash_and_encoded_traversal() {
    let invalid_routes = [
        "/elysianfields/probe\r\nX-Injected: 1",
        "/elysianfields/probe\0tail",
        "/elysianfields/with space",
        "/elysianfields/tab\there",
        "/elysianfields/..\\secret",
        "/elysianfields/%2e%2e/secret",
        "/elysianfields/%2E%2E/secret",
        "/elysianfields/a%2fb",
        "/elysianfields/a%5cb",
        "/elysianfields/..?",
        "/elysianfields/..#",
        "/elysianfields/../secret",
        "/other/probe",
    ];

    for route in invalid_routes {
        assert!(
            !is_valid_probe_route(route),
            "route must be rejected: {route:?}"
        );
    }

    assert!(is_valid_probe_route(WEB_SUBPATH));
    assert!(is_valid_probe_route("/elysianfields/probe"));
    assert!(is_valid_probe_route("/elysianfields/probe?view=compact"));
}

#[test]
fn transcript_model_bounds_bytes_on_utf8_char_boundaries() {
    let mut model = TranscriptModel::new(BuildTarget::BrowserWasm);
    let prefix = "a".repeat(MAX_TRANSCRIPT_BYTES - 2);
    model.push_chunk(&prefix);
    assert_eq!(model.latest_line().len(), MAX_TRANSCRIPT_BYTES - 2);

    // A 4-byte scalar does not fit in the remaining 2 bytes, so it must not split.
    let four_byte = "\u{1F600}";
    assert_eq!(four_byte.len(), 4);
    model.push_chunk(four_byte);
    assert_eq!(model.latest_line().len(), MAX_TRANSCRIPT_BYTES - 2);

    // A 2-byte scalar fits exactly, bringing length to MAX_TRANSCRIPT_BYTES.
    let two_byte = "\u{00E9}";
    assert_eq!(two_byte.len(), 2);
    model.push_chunk(two_byte);
    assert_eq!(model.latest_line().len(), MAX_TRANSCRIPT_BYTES);
    assert!(model.latest_line().ends_with(two_byte));

    // Additional chunks after reaching the cap are safely ignored.
    model.push_chunk("overflow");
    assert_eq!(model.latest_line().len(), MAX_TRANSCRIPT_BYTES);
    assert_eq!(model.chunks_received(), 4);
}
