#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-match-stats-profile-ux`:
//! control/C1/invisible/BiDi rejection on match/deck IDs and percent-encoding
//! hardening on `.efreplay` launcher links.

use ef_match_stats_profile_ux::{MatchMode, MatchRecord, PlayerProfileV1, ProfileError, ReplayRef};

#[test]
fn match_record_and_replay_ref_reject_controls_bidi_and_double_encoding() {
    let mut profile = PlayerProfileV1::new("pilot_01", "Pilot One", "Herta", 3);
    let valid = MatchRecord {
        match_id: "m-001".to_owned(),
        mode: MatchMode::Commander4p,
        deck_id: "astral_express".to_owned(),
        commander_name: "Herta".to_owned(),
        pod_size: 4,
        seat_index: 0,
        placement: 1,
        won: true,
        turn_ended: 9,
        bracket: 3,
        auto_pass_count: 12,
        opponents: vec!["b".to_owned(), "c".to_owned(), "d".to_owned()],
        replay_ref: ReplayRef::new("replays/m-001.efreplay", "a".repeat(64)),
        timestamp_epoch_s: 1_700_000_000,
    };
    assert!(profile.record_match(valid.clone()).is_ok());

    for bad in [
        "bad\x00id",
        "bad\u{0085}id",
        "bad\u{200B}id",
        "bad\u{202E}id",
    ] {
        let mut r = valid.clone();
        r.match_id = bad.to_owned();
        assert!(matches!(
            profile.record_match(r),
            Err(ProfileError::EmptyMatchId)
        ));

        let mut d = valid.clone();
        d.match_id = format!("unique-{bad}");
        d.deck_id = bad.to_owned();
        assert!(matches!(
            profile.record_match(d),
            Err(ProfileError::EmptyMatchId | ProfileError::EmptyDeckId)
        ));
    }

    for bad_link in [
        "replays/a%25b.efreplay",
        "replays/a%3ab.efreplay",
        "replays/a%40b.efreplay",
    ] {
        let mut r = valid.clone();
        r.match_id = format!("enc-{bad_link}");
        r.replay_ref = ReplayRef::new(bad_link, "a".repeat(64));
        assert!(matches!(
            profile.record_match(r),
            Err(ProfileError::InvalidReplayRef(_))
        ));
    }
}
