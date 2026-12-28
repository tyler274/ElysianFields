#![forbid(unsafe_code)]
//! Audit QA tests for `ef-hsr-set-herta-belobog` v4.x Spoiler Firewall
//! obfuscation hardening, collector number bounds, and rarity conservation.

use ef_hsr_set_herta_belobog::{
    BPS_SCALE, CollectorBoundsError, MAX_SET_COLLECTOR_SIZE, RarityDistribution,
    belobog_jarilo_pack, contains_no_gated_v4_token_pure, herta_space_station_pack,
    parse_collector_number_pure, rarity_share_bps_pure, validate_collector_number_in_bounds_pure,
    validate_sequential_collector_numbers,
};

#[test]
fn gated_v4_token_filter_blocks_control_soft_hyphen_and_math_operators() {
    let base = concat!("ni", "hilux");
    assert!(contains_no_gated_v4_token_pure("Astral Express"));
    assert!(!contains_no_gated_v4_token_pure(base));
    assert!(!contains_no_gated_v4_token_pure(
        "ni\u{00AD}\u{061C}\u{180E}hi\u{2060}\u{2061}\u{0085}\0lux"
    ));
    assert!(!contains_no_gated_v4_token_pure(
        "xu\u{202E}li\u{200B}h\u{00AD}in"
    ));

    // Verify both packs contain zero gated v4.x tokens across card names & rules text.
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        for card in &pack.cards {
            assert!(
                contains_no_gated_v4_token_pure(&card.name),
                "spoiler leak in card name {}",
                card.name
            );
            assert!(
                contains_no_gated_v4_token_pure(&card.rules_text),
                "spoiler leak in rules_text for {}",
                card.name
            );
        }
    }
}

#[test]
fn collector_numbers_and_rarity_conservation_fail_closed() {
    assert_eq!(parse_collector_number_pure("001"), Ok(1));
    assert_eq!(
        parse_collector_number_pure("0"),
        Err(CollectorBoundsError::InvalidCollectorNumber)
    );
    assert_eq!(
        parse_collector_number_pure(""),
        Err(CollectorBoundsError::InvalidCollectorNumber)
    );
    assert!(!validate_collector_number_in_bounds_pure(
        1,
        MAX_SET_COLLECTOR_SIZE + 1
    ));
    assert_eq!(validate_sequential_collector_numbers(&[1, 2, 3], 3), Ok(3));
    assert!(matches!(
        validate_sequential_collector_numbers(&[1, 3, 2], 3),
        Err(CollectorBoundsError::NonSequentialCollectorNumber { .. })
    ));

    let dist = RarityDistribution::new(u32::MAX, 1, 0, 0);
    assert_eq!(
        dist.validate_conservation_pure(u32::MAX),
        Err(CollectorBoundsError::RarityCountOverflow)
    );
    assert_eq!(rarity_share_bps_pure(50, 0), 0);
    assert_eq!(rarity_share_bps_pure(999, 10), BPS_SCALE);
}
