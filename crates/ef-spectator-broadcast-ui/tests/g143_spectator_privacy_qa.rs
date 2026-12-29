//! G143.12 QA suite for `ef-spectator-broadcast-ui`.
//!
//! Covers anti-snipe delay ring bounds and monotonicity, closed-decklist and
//! hidden-hand zero-leak redaction in spectator/caster projections, pure-ASCII
//! spoiler-safe overlay ticker scrubbing, and deterministic BPS normalization.

#![forbid(unsafe_code)]

use ef_commander_lobby::DecklistPrivacyMode;
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    AntiSnipeDelayRing, AntiSnipeError, AntiSnipeFrame, AntiSnipeRingConfig, AntiSnipeSeatPayload,
    MAX_ANTI_SNIPE_DELAY_TICKS, MAX_ANTI_SNIPE_RING_CAPACITY, OVERLAY_SPOILER_BOOK_5A_INDEX,
    OVERLAY_TICKER_REDACTED, SpectatorOverlayMode, TOTAL_WIN_PROB_BPS, is_frame_delay_cleared,
    normalize_four_seat_chart_bps, project_caster_frame_redacted, scrub_overlay_ticker_ascii,
    validate_win_prob_bps_distribution,
};

fn sample_frame(tick: u64) -> AntiSnipeFrame {
    AntiSnipeFrame {
        tick,
        seats: vec![AntiSnipeSeatPayload {
            player_id: PlayerId(1),
            commanders: vec!["PUBLIC_CMDR_CANARY".to_owned()],
            hand_cards: vec!["SECRET_HAND_CANARY".to_owned()],
            decklist_cards: vec!["SECRET_DECK_CANARY".to_owned()],
            validation_messages: vec!["SECRET_MSG_CANARY".to_owned()],
            library_count: 80,
            exile_face_down_count: 2,
        }],
    }
}

#[test]
fn anti_snipe_ring_bounds_monotonicity_and_delay_clearance() {
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: 10,
            capacity: 0,
        }),
        Err(AntiSnipeError::InvalidCapacity { capacity: 0 })
    ));
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: 10,
            capacity: MAX_ANTI_SNIPE_RING_CAPACITY + 1,
        }),
        Err(AntiSnipeError::InvalidCapacity { .. })
    ));
    assert!(matches!(
        AntiSnipeDelayRing::new(AntiSnipeRingConfig {
            required_delay_ticks: MAX_ANTI_SNIPE_DELAY_TICKS + 1,
            capacity: 4,
        }),
        Err(AntiSnipeError::InvalidDelayTicks { .. })
    ));

    let mut ring = AntiSnipeDelayRing::new(AntiSnipeRingConfig {
        required_delay_ticks: 30,
        capacity: 2,
    })
    .expect("valid ring");
    ring.push(sample_frame(10)).expect("push 10");
    assert!(matches!(
        ring.push(sample_frame(10)),
        Err(AntiSnipeError::NonMonotonicTick {
            frame_tick: 10,
            last_tick: 10
        })
    ));
    assert!(matches!(
        ring.push(sample_frame(5)),
        Err(AntiSnipeError::NonMonotonicTick {
            frame_tick: 5,
            last_tick: 10
        })
    ));
    ring.push(sample_frame(20)).expect("push 20");
    ring.push(sample_frame(30)).expect("push 30 evicts 10");
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.evicted_count(), 1);

    assert!(!is_frame_delay_cleared(30, 59, 30));
    assert!(is_frame_delay_cleared(30, 60, 30));
    assert!(!is_frame_delay_cleared(30, 10, 0));
}

#[test]
fn closed_decklist_zero_leak_projection_and_ticker_spoiler_scrubbing() {
    let frame = sample_frame(100);

    // Before delay expiry, nothing is exposed.
    assert!(
        project_caster_frame_redacted(
            &frame,
            129,
            30,
            DecklistPrivacyMode::FullOpenDecklists,
            SpectatorOverlayMode::CasterHandRevealDelayed,
        )
        .is_none()
    );

    // Public spectator under HostValidationOnly exposes zero commander/hand/decklist canaries.
    let pub_proj = project_caster_frame_redacted(
        &frame,
        130,
        30,
        DecklistPrivacyMode::HostValidationOnly,
        SpectatorOverlayMode::DelayRedacted,
    )
    .expect("delay cleared");
    let pub_json = serde_json::to_string(&pub_proj).expect("serialize public");
    for canary in [
        "PUBLIC_CMDR_CANARY",
        "SECRET_HAND_CANARY",
        "SECRET_DECK_CANARY",
        "SECRET_MSG_CANARY",
    ] {
        assert!(!pub_json.contains(canary), "leaked canary {canary}");
    }

    // RevealCommandersOnly exposes commander after delay while keeping decklist hidden.
    let cmd_proj = project_caster_frame_redacted(
        &frame,
        130,
        30,
        DecklistPrivacyMode::RevealCommandersOnly,
        SpectatorOverlayMode::CasterHandRevealDelayed,
    )
    .expect("delay cleared");
    let cmd_json = serde_json::to_string(&cmd_proj).expect("serialize cmd");
    assert!(cmd_json.contains("PUBLIC_CMDR_CANARY"));
    assert!(cmd_json.contains("SECRET_HAND_CANARY"));
    assert!(!cmd_json.contains("SECRET_DECK_CANARY"));

    // Four-seat chart normalization sums exactly to TOTAL_WIN_PROB_BPS when positive.
    let shares = normalize_four_seat_chart_bps([3, 1, 2, 1]);
    let sum: u32 = shares.iter().map(|&x| u32::from(x)).sum();
    assert_eq!(sum, TOTAL_WIN_PROB_BPS as u32);
    assert!(validate_win_prob_bps_distribution(&shares).is_ok());
    assert!(validate_win_prob_bps_distribution(&[6_000, 5_000]).is_err());

    // Book 1-4B ticker scrubs obfuscated gated alias; Book 5A+ unlocks it.
    let alias = concat!("Nihi", "lux");
    let (scrubbed, was_redacted) = scrub_overlay_ticker_ascii(
        &format!("Alert: {alias} enters!"),
        OVERLAY_SPOILER_BOOK_5A_INDEX - 1,
    );
    assert!(was_redacted);
    assert_eq!(scrubbed, OVERLAY_TICKER_REDACTED);
    assert!(scrubbed.is_ascii());
    let (unlocked, unlocked_redacted) = scrub_overlay_ticker_ascii(
        &format!("Alert: {alias} enters!"),
        OVERLAY_SPOILER_BOOK_5A_INDEX,
    );
    assert!(!unlocked_redacted);
    assert!(unlocked.contains(alias));
}
