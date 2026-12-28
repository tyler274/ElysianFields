//! G146.32 E2E QA suite for `ef-mtg-bot-ai`:
//! - Hypergeometric draw-odds finite bounds (`0.0..=1.0`, zero NaN/Inf)
//! - Privacy-safe scoring and obfuscated spoiler scrubbing

#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BOT_BPS_SCALE, clamp_odds_bps_pure, contains_restricted_spoiler, hypergeom_pmf,
    hypergeom_survival, scrub_spoiler_text,
};

#[test]
fn draw_odds_and_bps_clamping_stay_finite_and_bounded() {
    assert_eq!(clamp_odds_bps_pure(u16::MAX), BOT_BPS_SCALE);
    assert_eq!(hypergeom_pmf(0, 0, 0, 0), 1.0);
    assert_eq!(hypergeom_pmf(60, 0, 7, 1), 0.0);
    assert_eq!(hypergeom_survival(60, 60, 7, 1), 1.0);

    for draws in 0..=10 {
        let s = hypergeom_survival(99, 37, draws, 1);
        assert!(s.is_finite() && (0.0..=1.0).contains(&s));
    }
}

#[test]
fn bot_spoiler_scrubber_blocks_bidi_and_leetspeak_aliases() {
    let bidi_alias = format!("{}\u{202e}{}\u{200b}{}", "n1", "h!", "lux");
    assert!(contains_restricted_spoiler(&bidi_alias));
    let scrubbed = scrub_spoiler_text(&bidi_alias);
    assert!(!contains_restricted_spoiler(&scrubbed));
    assert!(scrubbed.is_ascii());
}
