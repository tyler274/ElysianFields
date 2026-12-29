#![forbid(unsafe_code)]

use ef_spectator_broadcast_ui::{
    OVERLAY_SPOILER_BOOK_5A_INDEX, OVERLAY_TICKER_REDACTED, scrub_overlay_ticker_ascii,
    simulate_spectator_broadcast_showcase,
};

#[test]
fn spectator_ticker_scrubs_extended_invisible_and_rtl_bidi_spoilers() {
    let word = concat!("ni", "hilux");
    let rev: String = word.chars().rev().collect();

    for bidi in ['\u{061C}', '\u{200F}', '\u{202B}', '\u{202E}', '\u{2067}'] {
        let hostile = format!("{bidi}{rev}");
        let (out, hit) = scrub_overlay_ticker_ascii(&hostile, OVERLAY_SPOILER_BOOK_5A_INDEX - 1);
        assert!(hit, "expected ticker scrub for U+{:04X}", bidi as u32);
        assert_eq!(out, OVERLAY_TICKER_REDACTED);
    }

    let invisible = "ni\u{00AD}\u{180E}hi\u{2060}\u{2063}\u{2065}lux";
    let (out_inv, hit_inv) =
        scrub_overlay_ticker_ascii(invisible, OVERLAY_SPOILER_BOOK_5A_INDEX - 1);
    assert!(hit_inv);
    assert_eq!(out_inv, OVERLAY_TICKER_REDACTED);
}

#[test]
fn spectator_broadcast_showcase_enforces_delay_gating_and_zero_live_leaks() {
    let report = simulate_spectator_broadcast_showcase();
    assert!(report.redaction_gate_verified);
    assert!(report.caster_reveal_verified);
    assert!(report.zero_live_leak_verified);
    assert!(report.frames_rendered > 0);
}
