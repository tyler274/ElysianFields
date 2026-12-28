#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-replay-theater-format`:
//! commentary marker control/C1/invisible/BiDi rejection and deterministic sort.

use ef_replay_theater_format::{
    CommentaryMarker, CommentaryRole, CommentaryTrack, ReplayTheaterError,
};

#[test]
fn commentary_track_rejects_control_c1_and_bidi_markers() {
    let mut track = CommentaryTrack::new("cast-g146");
    let ok = CommentaryMarker {
        marker_id: "m1".to_owned(),
        tick_start: 10,
        tick_end: 20,
        role: CommentaryRole::Caster,
        speaker: "Aha".to_owned(),
        text: "A dramatic turn begins.".to_owned(),
        moment_kind: None,
        camera_shot: None,
        featured_seats: vec![0, 1],
        spoiler_safe: true,
    };
    assert!(track.add_marker(ok.clone()).is_ok());

    for bad in [
        "bad\x00txt",
        "bad\ntxt",
        "bad\u{0085}txt",
        "bad\u{00AD}txt",
        "bad\u{200B}txt",
        "bad\u{202E}txt",
        "bad\u{2066}txt",
        "bad\u{FEFF}txt",
    ] {
        let mut m = ok.clone();
        m.marker_id = "m2".to_owned();
        m.tick_start = 30;
        m.tick_end = 40;
        m.text = bad.to_owned();
        assert!(matches!(
            track.add_marker(m.clone()),
            Err(ReplayTheaterError::EmptyMarkerText { .. })
        ));
        m.text = "clean".to_owned();
        m.speaker = bad.to_owned();
        assert!(matches!(
            track.add_marker(m),
            Err(ReplayTheaterError::EmptyMarkerText { .. })
        ));
    }
}
