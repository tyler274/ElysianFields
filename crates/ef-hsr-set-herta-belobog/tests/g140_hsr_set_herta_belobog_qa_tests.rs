//! Integration QA tests for `ef-hsr-set-herta-belobog` covering `HSS` and
//! `BLB` catalog bounds, sequential collector numbers, rarity conservation,
//! spoiler-firewall hygiene, and deterministic showcase/export snapshots.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_hsr_set_herta_belobog::{
    BPS_SCALE, CollectorBoundsError, HertaBelobogShowcase, MAX_SET_COLLECTOR_SIZE,
    RarityDistribution, SET_BOUNDS_KANI_HARNESS_COUNT, belobog_jarilo_pack,
    contains_no_gated_v4_token_pure, export_precons_moxfield, export_precons_mtga,
    herta_space_station_pack, parse_collector_number_pure, rarity_share_bps_pure,
    showcase_herta_belobog_sets, showcase_herta_belobog_sets_json,
    validate_collector_number_in_bounds_pure, validate_sequential_collector_strings,
};

#[test]
fn hss_and_blb_catalog_bounds_collector_sequence_and_rarity_conservation() {
    const {
        assert!(SET_BOUNDS_KANI_HARNESS_COUNT == 2);
        assert!(BPS_SCALE == 10_000);
        assert!(MAX_SET_COLLECTOR_SIZE == 1_024);
    }

    assert!(!validate_collector_number_in_bounds_pure(0, 10));
    assert!(!validate_collector_number_in_bounds_pure(11, 10));
    assert!(validate_collector_number_in_bounds_pure(
        1,
        MAX_SET_COLLECTOR_SIZE
    ));
    assert_eq!(
        parse_collector_number_pure("99999999999999"),
        Err(CollectorBoundsError::InvalidCollectorNumber)
    );

    let mut seen_ids = BTreeSet::new();
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        assert!(!pack.cards.is_empty());
        let count = u32::try_from(pack.cards.len()).expect("pack size fits u32");
        let collector_strs: Vec<&str> = pack
            .cards
            .iter()
            .map(|c| c.collector_number.as_str())
            .collect();
        assert_eq!(
            validate_sequential_collector_strings(&collector_strs, count),
            Ok(count)
        );

        let dist =
            RarityDistribution::from_rarities_pure(pack.cards.iter().map(|c| c.rarity), count)
                .expect("rarity conservation");
        let share_sum = rarity_share_bps_pure(dist.common, count)
            + rarity_share_bps_pure(dist.uncommon, count)
            + rarity_share_bps_pure(dist.rare, count)
            + rarity_share_bps_pure(dist.mythic, count);
        assert!(share_sum <= BPS_SCALE);

        for card in &pack.cards {
            assert!(
                seen_ids.insert(card.card_id.clone()),
                "duplicate card_id across HSS/BLB packs: {}",
                card.card_id
            );
            assert!(!card.name.trim().is_empty());
        }
    }
}

#[test]
fn spoiler_firewall_blocks_gated_token_across_all_pack_text() {
    let probe = concat!("ni", "hi", "lux");
    assert!(!contains_no_gated_v4_token_pure(probe));
    assert!(!contains_no_gated_v4_token_pure(
        &probe.to_ascii_uppercase()
    ));
    assert!(!contains_no_gated_v4_token_pure(&format!(
        "prefix {probe} suffix"
    )));
    assert!(contains_no_gated_v4_token_pure("Belobog Trailblazer"));

    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        for card in &pack.cards {
            assert!(contains_no_gated_v4_token_pure(&card.name));
            assert!(contains_no_gated_v4_token_pure(&card.rules_text));
            assert!(contains_no_gated_v4_token_pure(&card.flavor_text));
        }
        for precon in &pack.precons {
            assert!(contains_no_gated_v4_token_pure(&precon.title));
            assert!(contains_no_gated_v4_token_pure(&precon.export_mtga()));
            assert!(contains_no_gated_v4_token_pure(&precon.export_moxfield()));
        }
    }
}

#[test]
fn merged_showcase_exports_and_json_roundtrip_determinism() {
    let mtga = export_precons_mtga();
    let mox = export_precons_moxfield();
    assert!(!mtga.is_empty());
    assert_eq!(mtga.len(), mox.len());
    for (id, body) in &mtga {
        assert!(id.is_ascii() && !body.is_empty());
        let mox_body = mox.get(id).expect("matching moxfield precon");
        assert!(!mox_body.is_empty());
    }

    let s1 = showcase_herta_belobog_sets();
    let s2 = showcase_herta_belobog_sets();
    assert_eq!(s1, s2);
    assert!(s1.merge_valid);
    assert_eq!(s1.pack_ids.len(), 2);
    assert!(s1.total_cards > 0);
    assert!(s1.precon_count >= 2);
    assert!(s1.markdown_summary.is_ascii());

    let j1 = showcase_herta_belobog_sets_json();
    let j2 = showcase_herta_belobog_sets_json();
    assert_eq!(j1, j2);
    assert!(!j1.is_empty());
    let decoded: HertaBelobogShowcase = serde_json::from_str(&j1).expect("deserialize showcase");
    assert_eq!(decoded, s1);
}
