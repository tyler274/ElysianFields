//! Integration tests verifying collector number bounds, rarity conservation,
//! and v4.x spoiler hygiene on synthetic inputs and the live `HSS`/`BLB` packs.

use ef_hsr_set_herta_belobog::{
    BPS_SCALE, CollectorBoundsError, MAX_SET_COLLECTOR_SIZE, RarityDistribution,
    SET_BOUNDS_KANI_HARNESS_COUNT, belobog_jarilo_pack, contains_no_gated_v4_token_pure,
    herta_space_station_pack, parse_collector_number_pure, rarity_share_bps_pure,
    validate_collector_number_in_bounds_pure, validate_sequential_collector_numbers,
    validate_sequential_collector_strings,
};
use ef_hsr_sets::CardRarity;

#[test]
fn collector_number_bounds_and_sequential_validation_enforce_invariants() {
    assert_eq!(SET_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert!(validate_collector_number_in_bounds_pure(1, 30));
    assert!(validate_collector_number_in_bounds_pure(30, 30));
    assert!(!validate_collector_number_in_bounds_pure(0, 30));
    assert!(!validate_collector_number_in_bounds_pure(31, 30));
    assert!(!validate_collector_number_in_bounds_pure(1, 0));
    assert!(!validate_collector_number_in_bounds_pure(
        1,
        MAX_SET_COLLECTOR_SIZE + 1
    ));

    assert_eq!(parse_collector_number_pure("001"), Ok(1));
    assert_eq!(parse_collector_number_pure("030"), Ok(30));
    assert_eq!(
        parse_collector_number_pure(""),
        Err(CollectorBoundsError::InvalidCollectorNumber)
    );
    assert_eq!(
        parse_collector_number_pure("000"),
        Err(CollectorBoundsError::InvalidCollectorNumber)
    );
    assert_eq!(
        parse_collector_number_pure("01a"),
        Err(CollectorBoundsError::InvalidCollectorNumber)
    );

    assert_eq!(validate_sequential_collector_numbers(&[1, 2, 3], 3), Ok(3));
    assert_eq!(
        validate_sequential_collector_numbers(&[1, 3, 2], 3),
        Err(CollectorBoundsError::NonSequentialCollectorNumber {
            expected: 2,
            found: 3,
        })
    );
    assert_eq!(
        validate_sequential_collector_numbers(&[1, 2, 2], 3),
        Err(CollectorBoundsError::NonSequentialCollectorNumber {
            expected: 3,
            found: 2,
        })
    );
    assert_eq!(
        validate_sequential_collector_numbers(&[1, 2], 3),
        Err(CollectorBoundsError::IncompleteSetCount {
            actual: 2,
            expected: 3,
        })
    );
    assert_eq!(
        validate_sequential_collector_numbers(&[1, 4, 3], 3),
        Err(CollectorBoundsError::CollectorNumberOutOfRange {
            number: 4,
            set_size: 3,
        })
    );
}

#[test]
fn rarity_conservation_and_basis_point_shares_hold() {
    let rarities = [
        CardRarity::Common,
        CardRarity::Common,
        CardRarity::Uncommon,
        CardRarity::Rare,
        CardRarity::Mythic,
    ];
    let dist = RarityDistribution::from_rarities_pure(rarities, 5).expect("exact sum");
    assert_eq!(dist.count_for(CardRarity::Common), 2);
    assert_eq!(dist.count_for(CardRarity::Uncommon), 1);
    assert_eq!(dist.count_for(CardRarity::Rare), 1);
    assert_eq!(dist.count_for(CardRarity::Mythic), 1);
    assert_eq!(dist.total_checked(), Some(5));
    assert_eq!(
        dist.validate_conservation_pure(4),
        Err(CollectorBoundsError::RarityTotalMismatch {
            sum: 5,
            expected_total: 4,
        })
    );

    assert_eq!(rarity_share_bps_pure(0, 0), 0);
    assert_eq!(rarity_share_bps_pure(10, 0), 0);
    assert_eq!(rarity_share_bps_pure(2, 5), 4_000);
    assert_eq!(rarity_share_bps_pure(5, 5), BPS_SCALE);
    assert_eq!(rarity_share_bps_pure(99, 5), BPS_SCALE);

    let overflow_dist = RarityDistribution::new(u32::MAX, 0, 0, 0);
    assert_eq!(
        overflow_dist.record_pure(CardRarity::Common),
        Err(CollectorBoundsError::RarityCountOverflow)
    );
}

#[test]
fn live_hss_and_blb_packs_satisfy_bounds_and_spoiler_firewall() {
    let gated = format!("{}{}", "Ni", "hilux");
    assert!(!contains_no_gated_v4_token_pure(&gated));
    assert!(contains_no_gated_v4_token_pure(
        "Herta Space Station and Jarilo-VI / Belobog"
    ));

    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        let count = u32::try_from(pack.cards.len()).expect("pack fits u32");
        let raw_numbers: Vec<&str> = pack
            .cards
            .iter()
            .map(|c| c.collector_number.as_str())
            .collect();
        assert_eq!(
            validate_sequential_collector_strings(&raw_numbers, count),
            Ok(count),
            "pack {} collector numbers must be sequential 1..={count}",
            pack.header.pack_id
        );

        let dist =
            RarityDistribution::from_rarities_pure(pack.cards.iter().map(|c| c.rarity), count)
                .expect("pack rarity sum must conserve card count");
        let bps_sum = rarity_share_bps_pure(dist.common, count)
            + rarity_share_bps_pure(dist.uncommon, count)
            + rarity_share_bps_pure(dist.rare, count)
            + rarity_share_bps_pure(dist.mythic, count);
        assert!(bps_sum <= BPS_SCALE);

        for card in &pack.cards {
            assert!(
                contains_no_gated_v4_token_pure(&card.name)
                    && contains_no_gated_v4_token_pure(&card.rules_text)
                    && contains_no_gated_v4_token_pure(&card.flavor_text),
                "spoiler firewall violated on {}",
                card.name
            );
        }
    }
}
