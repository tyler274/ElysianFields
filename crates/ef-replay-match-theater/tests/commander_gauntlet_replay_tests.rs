use ef_replay_match_theater::commander_gauntlet_replay::{
    model_frame_exposes_zone, model_verify_replay_integrity,
};
use ef_replay_match_theater::{
    CommanderGauntletReplay, GauntletHighlightKind, GauntletMetaEvent, ReplayTheaterError,
    run_and_verify_commander_gauntlet, verify_commander_gauntlet_archive,
};

#[test]
fn four_player_commander_gauntlet_replay_verifies_digest_and_fog_of_war() {
    let meta_events = vec![
        GauntletMetaEvent::AnteWagerLock {
            turn_number: 1,
            frame_idx: 4,
            session_id: 700,
            enforcement_label: "player_negotiated".to_owned(),
            seat_count: 4,
        },
        GauntletMetaEvent::WeatherThunderCue {
            turn_number: 2,
            frame_idx: 12,
            preset_label: "heavy_storm".to_owned(),
            thunder_delay_ms: 874,
        },
    ];

    let replay = run_and_verify_commander_gauntlet(
        0xDEAD_BEEF_CAFE_2026,
        "gauntlet-4p-01",
        180,
        &meta_events,
        1,
    )
    .expect("gauntlet replay should run and verify cleanly");

    assert_eq!(replay.header.seats.len(), 4);
    assert!(replay.footer.total_commands > 20);
    assert!(replay.integrity.matches_bit_identically);
    assert_eq!(
        replay.integrity.recorded_final_digest,
        replay.integrity.resimulated_final_digest
    );
    assert!(replay.fog_of_war_audit.is_clean());
    assert_eq!(
        replay.fog_of_war_audit.frames_audited,
        replay.footer.total_commands + 1
    );
    // 4 seats + 1 spectator = 5 views audited per frame.
    assert_eq!(
        replay.fog_of_war_audit.views_checked,
        replay.fog_of_war_audit.frames_audited * 5
    );
    assert!(
        replay
            .highlights
            .iter()
            .any(|bm| bm.kind == GauntletHighlightKind::AnteWagerLock)
    );
    assert!(
        replay
            .highlights
            .iter()
            .any(|bm| bm.kind == GauntletHighlightKind::WeatherThunderCue)
    );

    // Deterministic repeatability with the same seed.
    let replay2 = run_and_verify_commander_gauntlet(
        0xDEAD_BEEF_CAFE_2026,
        "gauntlet-4p-01",
        180,
        &meta_events,
        4,
    )
    .expect("repeat gauntlet run");
    assert_eq!(
        replay.integrity.recorded_final_digest,
        replay2.integrity.recorded_final_digest
    );
    assert_eq!(
        replay.integrity.jsonl_fnv1a_digest,
        replay2.integrity.jsonl_fnv1a_digest
    );
    assert_eq!(
        replay.integrity.analytics_digest,
        replay2.integrity.analytics_digest
    );

    // Serde JSON round-trip.
    let json = serde_json::to_string(&replay).expect("serialize archive");
    let decoded: CommanderGauntletReplay =
        serde_json::from_str(&json).expect("deserialize archive");
    assert_eq!(decoded, replay);

    println!(
        "GAUNTLET_4P: cmds={} turns={} frames_audited={} views_checked={} highlights={} final_digest={:#018x} jsonl_fnv1a={:#018x} analytics_digest={:#018x}",
        replay.footer.total_commands,
        replay.total_turns,
        replay.fog_of_war_audit.frames_audited,
        replay.fog_of_war_audit.views_checked,
        replay.highlights.len(),
        replay.integrity.recorded_final_digest,
        replay.integrity.jsonl_fnv1a_digest,
        replay.integrity.analytics_digest
    );
}

#[test]
fn archive_verifier_fails_closed_on_digest_mismatch() {
    let replay = run_and_verify_commander_gauntlet(42, "gauntlet-tamper", 40, &[], 2)
        .expect("initial gauntlet run");

    let (proof, fog) =
        verify_commander_gauntlet_archive(&replay.jsonl, replay.integrity.recorded_final_digest, 2)
            .expect("valid archive passes verification");
    assert!(proof.matches_bit_identically);
    assert!(fog.is_clean());

    let wrong_digest = replay.integrity.recorded_final_digest ^ 1;
    let err = verify_commander_gauntlet_archive(&replay.jsonl, wrong_digest, 2)
        .expect_err("wrong expected digest must fail closed");
    assert!(matches!(err, ReplayTheaterError::DigestMismatch { .. }));
}

#[test]
fn pure_formal_models_hold_over_all_combinations() {
    for p in 0u8..6 {
        for owner in 0u8..4 {
            for zone in 0u8..3 {
                let exposed = model_frame_exposes_zone(p, owner, zone);
                if zone == 2 || p == 5 {
                    assert!(exposed);
                } else if p == 4 || zone == 1 || p != owner {
                    assert!(!exposed);
                } else {
                    assert!(exposed);
                }
            }
        }
    }

    for (d1, d2, c1, c2) in [
        (10, 10, 5, 5),
        (10, 11, 5, 5),
        (10, 10, 5, 6),
        (0, u64::MAX, 0, u32::MAX),
    ] {
        assert_eq!(
            model_verify_replay_integrity(d1, d2, c1, c2),
            d1 == d2 && c1 == c2
        );
    }
}
