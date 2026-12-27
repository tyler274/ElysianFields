#![forbid(unsafe_code)]
//! Regression tests for the G140 audit of `ef-spectator-broadcast-ui`.

use ef_commander_lobby::SeatZoneSnapshot;
use ef_mtg_rules::PlayerId;
use ef_spectator_broadcast_ui::{
    BroadcastClipReel, ClipBookmark, DelayedCasterFeed, MomentKind, MomentReelError,
    OVERLAY_SPOILER_BOOK_5A_INDEX, OVERLAY_TICKER_REDACTED, SeatBroadcastTelemetry,
    SpectatorOverlayMode, scrub_overlay_ticker_ascii,
};

fn sample_seat(player_id: PlayerId) -> SeatZoneSnapshot {
    SeatZoneSnapshot {
        player_id,
        battlefield: vec!["Sol Ring".to_owned()],
        graveyard: vec![],
        exile_face_up: vec![],
        command_zone: vec!["Stelle, Trailblazer".to_owned()],
        stack: vec!["Counterspell".to_owned()],
        hand: vec!["Force of Will".to_owned()],
        library_order: vec!["TopDeckSecret".to_owned()],
        exile_face_down: vec!["FaceDownSecret".to_owned()],
    }
}

fn sample_telemetry(player_id: PlayerId) -> SeatBroadcastTelemetry {
    SeatBroadcastTelemetry {
        player_id,
        display_name: "Stelle".to_owned(),
        life: 40,
        commander_damage_taken: 0,
        board_threat: 5,
    }
}

#[test]
fn exposes_card_name_rejects_empty_query_even_with_stack_highlight() {
    let mut feed = DelayedCasterFeed::new(5);
    let seats = vec![sample_seat(PlayerId(1))];
    let telemetry = vec![sample_telemetry(PlayerId(1))];
    feed.push_snapshot(
        10,
        &seats,
        &telemetry,
        PlayerId(1),
        Some("Counterspell -> Sol Ring".to_owned()),
        None,
    );

    let frame = feed
        .build_frame(15, SpectatorOverlayMode::DelayRedacted)
        .expect("frame cleared at tick 15");
    assert!(!frame.exposes_card_name(""));
    assert!(frame.exposes_card_name("Counterspell"));
    assert!(!frame.exposes_card_name("Force of Will"));
}

#[test]
fn delayed_caster_feed_handles_max_delay_without_overflow() {
    let mut feed = DelayedCasterFeed::new(u32::MAX);
    let seats = vec![sample_seat(PlayerId(1))];
    let telemetry = vec![sample_telemetry(PlayerId(1))];
    feed.push_snapshot(0, &seats, &telemetry, PlayerId(1), None, None);

    assert!(
        feed.build_frame(u64::from(u32::MAX) - 1, SpectatorOverlayMode::DelayRedacted)
            .is_none()
    );
    assert!(
        feed.build_frame(u64::from(u32::MAX), SpectatorOverlayMode::DelayRedacted)
            .is_some()
    );
}

#[test]
fn clip_reel_rejects_empty_and_whitespace_bookmark_ids() {
    let mut reel = BroadcastClipReel::new("audit-reel");
    for bad_id in ["", "   \t "] {
        let clip = ClipBookmark {
            bookmark_id: bad_id.to_owned(),
            kind: MomentKind::CounterWar,
            tick_start: 10,
            tick_end: 15,
            headline: "Valid headline".to_owned(),
            featured_players: vec![PlayerId(1)],
        };
        assert!(matches!(
            reel.pin_moment(clip),
            Err(MomentReelError::EmptyBookmarkId)
        ));
    }
    assert!(reel.is_empty());

    let valid = ClipBookmark {
        bookmark_id: "clip-01".to_owned(),
        kind: MomentKind::CounterWar,
        tick_start: 10,
        tick_end: 15,
        headline: "Valid headline".to_owned(),
        featured_players: vec![PlayerId(1)],
    };
    assert!(reel.pin_moment(valid).is_ok());
    assert_eq!(reel.len(), 1);
}

#[test]
fn ticker_firewall_redacts_rle_reversed_spoiler_before_book_5a() {
    let rle_rev = concat!("\u{202B}", "x", "u", "l", "i", "h", "i", "n");
    let (line, redacted) = scrub_overlay_ticker_ascii(rle_rev, OVERLAY_SPOILER_BOOK_5A_INDEX - 1);
    assert!(redacted);
    assert_eq!(line, OVERLAY_TICKER_REDACTED);

    let (allowed, redacted_5a) = scrub_overlay_ticker_ascii(rle_rev, OVERLAY_SPOILER_BOOK_5A_INDEX);
    assert!(!redacted_5a);
    assert!(allowed.is_ascii());
}
