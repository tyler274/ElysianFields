//! Integration tests for deterministic 4-player Commander pod Elo ratings,
//! archetype win-rate + average-turn analytics, and strictly monotonic Lapidary trophy case.

use ef_match_stats_profile_ux::{
    ArchetypeMatchEntry, CommanderArchetype, DEFAULT_POD_K_FACTOR, DEFAULT_POD_RATING,
    LapidaryTrophyCase, MAX_POD_RATING, MIN_POD_RATING, TROPHY_BPS_FULL, TrophyEvent,
    apply_pod_rating_update, compute_archetype_analytics, compute_commander_archetype_rows,
    pairwise_expected_bps,
};

#[test]
fn pod_rating_updates_are_zero_sum_bounded_and_respect_floor_ceiling() {
    for (a, b) in [(1_200, 1_200), (1_000, 1_650), (100, 4_000), (2_500, 1_400)] {
        assert_eq!(
            pairwise_expected_bps(a, b) + pairwise_expected_bps(b, a),
            10_000
        );
    }

    let equal =
        apply_pod_rating_update([DEFAULT_POD_RATING; 4], [1, 2, 3, 4], DEFAULT_POD_K_FACTOR);
    assert_eq!(equal.raw_deltas.iter().sum::<i32>(), 0);
    assert!(equal.raw_deltas[0] > 0);
    assert!(equal.raw_deltas[3] < 0);
    assert!(equal.new_ratings[0] > equal.new_ratings[1]);
    assert!(equal.new_ratings[1] > equal.new_ratings[2]);
    assert!(equal.new_ratings[2] > equal.new_ratings[3]);

    // Floor >= 100 and ceiling <= 4_000 hold even under extreme rating gaps.
    let extreme = apply_pod_rating_update([100, 4_000, 100, 4_000], [4, 1, 3, 2], 64);
    assert_eq!(extreme.raw_deltas.iter().sum::<i32>(), 0);
    for r in extreme.new_ratings {
        assert!((MIN_POD_RATING..=MAX_POD_RATING).contains(&r));
    }

    // Ties split pairwise points cleanly and stay zero-sum.
    let tied = apply_pod_rating_update([1_200, 1_300, 1_100, 1_400], [1, 2, 2, 4], 32);
    assert_eq!(tied.raw_deltas.iter().sum::<i32>(), 0);
}

#[test]
fn archetype_and_commander_analytics_compute_exact_bps_and_avg_turn() {
    let entries = vec![
        ArchetypeMatchEntry {
            commander_name: "Seraphine, Tideweaver".to_owned(),
            archetype: CommanderArchetype::Control,
            pod_size: 4,
            placement: 1,
            won: true,
            turn_ended: 10,
        },
        ArchetypeMatchEntry {
            commander_name: "Seraphine, Tideweaver".to_owned(),
            archetype: CommanderArchetype::Control,
            pod_size: 4,
            placement: 2,
            won: false,
            turn_ended: 12,
        },
        ArchetypeMatchEntry {
            commander_name: "Kael, Stormblade".to_owned(),
            archetype: CommanderArchetype::Voltron,
            pod_size: 4,
            placement: 3,
            won: false,
            turn_ended: 8,
        },
        ArchetypeMatchEntry {
            commander_name: "Seraphine, Tideweaver".to_owned(),
            archetype: CommanderArchetype::Combo,
            pod_size: 4,
            placement: 1,
            won: true,
            turn_ended: 8,
        },
    ];

    let arch_rows = compute_archetype_analytics(&entries);
    assert_eq!(arch_rows.len(), 3);
    assert_eq!(arch_rows[0].archetype, CommanderArchetype::Combo);
    assert_eq!(arch_rows[0].win_rate_bps, 10_000);
    assert_eq!(arch_rows[0].delta_vs_fair_bps, 7_500);
    assert_eq!(arch_rows[0].avg_turn_x100, 800);

    let control = arch_rows
        .iter()
        .find(|r| r.archetype == CommanderArchetype::Control)
        .unwrap();
    assert_eq!(control.win_rate_bps, 5_000);
    assert_eq!(control.avg_turn_x100, 1_100);

    let cmd_rows = compute_commander_archetype_rows(&entries);
    assert_eq!(cmd_rows.len(), 2);
    assert_eq!(cmd_rows[0].commander_name, "Seraphine, Tideweaver");
    assert_eq!(cmd_rows[0].primary_archetype, CommanderArchetype::Control);
    assert_eq!(cmd_rows[0].matches, 3);
    assert_eq!(cmd_rows[0].wins, 2);
    assert_eq!(cmd_rows[0].avg_turn_x100, 1_000);
}

#[test]
fn lapidary_trophy_case_is_strictly_monotonic_and_roundtrips_serde() {
    let mut case = LapidaryTrophyCase::default();
    case.apply_event(&TrophyEvent::LearnDesign {
        design_id: "design-front-signet".to_owned(),
    });
    case.apply_event(&TrophyEvent::ForgeEssexMasterwork {
        optical_score_bps: 9_600,
    });
    case.apply_event(&TrophyEvent::ForgeEssexMasterwork {
        optical_score_bps: 8_400,
    });
    case.apply_event(&TrophyEvent::ForgeFrontSignet);
    case.apply_event(&TrophyEvent::ForgeReversePavilion);
    case.apply_event(&TrophyEvent::StormVictory);
    case.apply_event(&TrophyEvent::SevereRainVictory);
    case.apply_event(&TrophyEvent::ThunderFinisher);

    // Peak never drops below the highest achieved score.
    assert_eq!(case.peak_essex_cut_score_bps, 9_600);
    assert_eq!(case.essex_masterworks_forged, 2);
    assert_eq!(case.front_signet_carvings, 1);
    assert_eq!(case.reverse_pavilion_carvings, 1);
    assert_eq!(case.storm_victories, 1);
    assert_eq!(case.severe_rain_victories, 1);
    assert_eq!(case.thunder_finishers, 1);
    assert_eq!(case.learned_design_count(), 1);

    // Merging with a peer snapshot keeps union of designs and elementwise max.
    let mut other = LapidaryTrophyCase::default();
    other.apply_event(&TrophyEvent::LearnDesign {
        design_id: "design-essex-master".to_owned(),
    });
    other.apply_event(&TrophyEvent::ForgeEssexMasterwork {
        optical_score_bps: 12_000, // clamped to TROPHY_BPS_FULL
    });
    let merged = case.merge_monotonic(&other);
    assert_eq!(merged.learned_design_count(), 2);
    assert_eq!(merged.peak_essex_cut_score_bps, TROPHY_BPS_FULL);
    assert_eq!(merged.essex_masterworks_forged, 2);

    let json = serde_json::to_string(&merged).expect("serialize LapidaryTrophyCase");
    let decoded: LapidaryTrophyCase =
        serde_json::from_str(&json).expect("deserialize LapidaryTrophyCase");
    assert_eq!(merged, decoded);
}
