//! G146.32 E2E QA suite for `ef-live-ai-director`:
//! - Commercial narrator fallback UUID contract and spoiler scrubbing
//! - Thunder propagation delay clamping at 343 m/s

#![forbid(unsafe_code)]

use ef_live_ai_director::weather_reactions_and_privacy::{
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DIRECTOR_MAX_THUNDER_DISTANCE_M, director_line_has_spoiler,
    director_thunder_propagation_ms, scrub_director_line_ascii,
};

#[test]
fn director_narrator_uuid_thunder_delay_and_spoiler_scrub_hold() {
    assert_eq!(
        DIRECTOR_COMMERCIAL_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );
    assert_eq!(director_thunder_propagation_ms(0), 0);
    assert_eq!(director_thunder_propagation_ms(343), 1_000);
    assert_eq!(
        director_thunder_propagation_ms(u32::MAX),
        director_thunder_propagation_ms(DIRECTOR_MAX_THUNDER_DISTANCE_M)
    );

    let obfuscated = format!("{}\u{200b}{}\u{202e}{}", "ni", "hi", "lux");
    assert!(director_line_has_spoiler(&obfuscated, 1));
    let (clean, redacted) = scrub_director_line_ascii(&obfuscated, 1);
    assert!(redacted);
    assert!(!director_line_has_spoiler(&clean, 1));
    assert!(clean.is_ascii());
}
