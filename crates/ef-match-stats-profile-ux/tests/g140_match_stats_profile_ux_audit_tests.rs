#![forbid(unsafe_code)]

use ef_match_stats_profile_ux::{
    ArchetypeMatchEntry, CommanderArchetype, MatchMode, MatchRecord, PlayerProfileV1, ProfileError,
    ReplayRef, compute_archetype_analytics, compute_commander_archetype_rows, rate_bps,
};

fn valid_sha() -> String {
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_owned()
}

fn sample_record(match_id: &str, link: &str, turn_ended: u32) -> MatchRecord {
    MatchRecord {
        match_id: match_id.to_owned(),
        mode: MatchMode::Commander4p,
        deck_id: "deck-audit".to_owned(),
        commander_name: "Audit Captain".to_owned(),
        pod_size: 4,
        seat_index: 0,
        placement: 1,
        won: true,
        turn_ended,
        bracket: 3,
        auto_pass_count: 1,
        opponents: vec!["op-1".to_owned()],
        replay_ref: ReplayRef::new(link, valid_sha()),
        timestamp_epoch_s: 1_760_000_000,
    }
}

#[test]
fn rate_bps_clamps_to_ten_thousand_without_truncation() {
    assert_eq!(rate_bps(u32::MAX, 1), 10_000);
    assert_eq!(rate_bps(5, 2), 10_000);
    assert_eq!(rate_bps(1, 0), 0);
}

#[test]
fn profile_rejects_whitespace_padded_duplicate_match_ids() {
    let mut profile = PlayerProfileV1::new("p-audit", "Audit", "Audit Captain", 3);
    profile
        .record_match(sample_record("m-1", "ef://replay/m-1.efreplay", 8))
        .expect("initial match accepted");
    assert!(matches!(
        profile.record_match(sample_record(" m-1 ", "ef://replay/m-2.efreplay", 9)),
        Err(ProfileError::DuplicateMatchId(_))
    ));

    // Tampered deserialized profile with padded duplicate fails verify().
    profile
        .match_history
        .push(sample_record(" m-1 ", "ef://replay/m-2.efreplay", 9));
    profile.refresh_digest();
    assert!(matches!(
        profile.verify(),
        Err(ProfileError::DuplicateMatchId(_))
    ));
}

#[test]
fn replay_ref_rejects_traversal_whitespace_and_control_chars() {
    for bad_link in [
        "ef://replay/../secret.efreplay",
        "ef://replay/%2e%2e/secret.efreplay",
        "ef://replay/a%2e.b.efreplay",
        "ef://replay/a\\b.efreplay",
        "ef://replay/has space.efreplay",
        "ef://replay/bad\nline.efreplay",
    ] {
        let mut profile = PlayerProfileV1::new("p-link", "Audit", "Audit Captain", 3);
        assert!(
            matches!(
                profile.record_match(sample_record("m-bad", bad_link, 5)),
                Err(ProfileError::InvalidReplayRef(_))
            ),
            "expected InvalidReplayRef for {bad_link:?}"
        );
    }
}

#[test]
fn avg_turn_x100_saturates_instead_of_truncating_on_u32_max() {
    let mut profile = PlayerProfileV1::new("p-sat", "Audit", "Audit Captain", 3);
    profile
        .record_match(sample_record(
            "m-max",
            "ef://replay/m-max.efreplay",
            u32::MAX,
        ))
        .expect("record max turn");
    assert_eq!(profile.summary(None).avg_end_turn_x100, u32::MAX);
    assert_eq!(profile.deck_stats(None)[0].avg_end_turn_x100, u32::MAX);

    let entries = vec![ArchetypeMatchEntry {
        commander_name: "Audit Captain".to_owned(),
        archetype: CommanderArchetype::Control,
        pod_size: 4,
        placement: 1,
        won: true,
        turn_ended: u32::MAX,
    }];
    assert_eq!(
        compute_archetype_analytics(&entries)[0].avg_turn_x100,
        u32::MAX
    );
    assert_eq!(
        compute_commander_archetype_rows(&entries)[0].avg_turn_x100,
        u32::MAX
    );
}
