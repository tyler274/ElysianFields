use ef_hsr_set_luofu_penacony::{
    LUOFU_PENACONY_PACK_CARD_COUNT, MAX_SET_COLLECTOR_SIZE, RarityDistribution,
    SET_BOUNDS_KANI_HARNESS_COUNT, SetBoundsError, clamp_set_size_pure,
    parse_collector_number_ascii, penacony_reverie_pack, validate_collector_number_pure,
    validate_pack_collector_and_rarity, xianzhou_luofu_pack,
};

#[test]
fn real_luofu_and_penacony_packs_are_sequential_and_rarity_conserved() {
    assert_eq!(SET_BOUNDS_KANI_HARNESS_COUNT, 2);
    assert_eq!(clamp_set_size_pure(0), 1);
    assert_eq!(clamp_set_size_pure(u16::MAX), MAX_SET_COLLECTOR_SIZE);

    for pack in [xianzhou_luofu_pack(), penacony_reverie_pack()] {
        let dist = validate_pack_collector_and_rarity(&pack)
            .expect("pack collector numbers and rarity counts must validate");
        assert_eq!(dist.total_u32(), u32::from(LUOFU_PENACONY_PACK_CARD_COUNT));
        assert_eq!(
            dist.validate_conservation_pure(u32::from(LUOFU_PENACONY_PACK_CARD_COUNT)),
            Ok(u32::from(LUOFU_PENACONY_PACK_CARD_COUNT))
        );
    }
}

#[test]
fn malformed_duplicate_and_out_of_range_inputs_fail_closed() {
    assert_eq!(parse_collector_number_ascii("001"), Ok(1));
    assert_eq!(parse_collector_number_ascii("028"), Ok(28));
    assert_eq!(
        parse_collector_number_ascii("000"),
        Err(SetBoundsError::InvalidCollectorString)
    );
    assert_eq!(
        parse_collector_number_ascii("12A"),
        Err(SetBoundsError::InvalidCollectorString)
    );
    assert_eq!(
        validate_collector_number_pure(1, 0),
        Err(SetBoundsError::EmptySet)
    );
    assert_eq!(
        validate_collector_number_pure(29, 28),
        Err(SetBoundsError::CollectorOutOfRange {
            number: 29,
            set_size: 28,
        })
    );

    let mut dup_pack = xianzhou_luofu_pack();
    dup_pack.cards[1].collector_number = dup_pack.cards[0].collector_number.clone();
    assert_eq!(
        validate_pack_collector_and_rarity(&dup_pack),
        Err(SetBoundsError::DuplicateCollectorNumber { number: 1 })
    );

    let dist = RarityDistribution {
        common: 10,
        uncommon: 8,
        rare: 7,
        mythic: 3,
    };
    assert_eq!(
        dist.validate_conservation_pure(29),
        Err(SetBoundsError::RaritySumMismatch {
            rarity_sum: 28,
            total_cards: 29,
        })
    );
}
