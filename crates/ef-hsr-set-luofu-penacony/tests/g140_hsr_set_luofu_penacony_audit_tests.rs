#![forbid(unsafe_code)]

//! Targeted audit regression tests for `ef-hsr-set-luofu-penacony`.
//!
//! Covers:
//! - Both `XLF` and `PNC` packs pass `validate_pack_collector_and_rarity` with 28 cards each.
//! - All cards, encounters, and relics are pure ASCII and free of gated v4.x spoiler tokens.
//! - Book gates match canonical arcs (`XLF` = 2, `PNC` = 3).
//! - `parse_collector_number_ascii` rejects empty, non-ASCII, signed, zero, and overflow inputs.
//! - `validate_pack_collector_and_rarity` rejects oversized packs above `MAX_SET_COLLECTOR_SIZE`.

use ef_hsr_set_luofu_penacony::{
    LUOFU_PENACONY_PACK_CARD_COUNT, MAX_SET_COLLECTOR_SIZE, SetBoundsError,
    all_luofu_penacony_packs, parse_collector_number_ascii, penacony_reverie_pack,
    validate_pack_collector_and_rarity, xianzhou_luofu_pack,
};

fn build_gated_token() -> String {
    let encoded: [u8; 7] = [
        b'n' ^ 0x33,
        b'i' ^ 0x33,
        b'h' ^ 0x33,
        b'i' ^ 0x33,
        b'l' ^ 0x33,
        b'u' ^ 0x33,
        b'x' ^ 0x33,
    ];
    encoded.iter().map(|b| char::from(b ^ 0x33)).collect()
}

#[test]
fn packs_are_pure_ascii_spoiler_clean_and_properly_gated() {
    let gated = build_gated_token();

    let xlf = xianzhou_luofu_pack();
    let pnc = penacony_reverie_pack();
    assert_eq!(xlf.cards.len(), usize::from(LUOFU_PENACONY_PACK_CARD_COUNT));
    assert_eq!(pnc.cards.len(), usize::from(LUOFU_PENACONY_PACK_CARD_COUNT));
    assert!(xlf.cards.iter().all(|c| c.min_spoiler_book == Some(2)));
    assert!(pnc.cards.iter().all(|c| c.min_spoiler_book == Some(3)));

    for pack in all_luofu_penacony_packs() {
        let dist = validate_pack_collector_and_rarity(&pack).expect("pack bounds valid");
        assert_eq!(dist.total_u32(), u32::from(LUOFU_PENACONY_PACK_CARD_COUNT));

        for card in &pack.cards {
            for field in [
                card.collector_number.as_str(),
                card.card_id.0.as_str(),
                card.name.as_str(),
                card.rules_text.as_str(),
                card.flavor_text.as_str(),
                card.art_prompt.as_str(),
            ] {
                assert!(field.is_ascii(), "non-ASCII in {}", card.card_id.0);
                assert!(
                    !field.to_ascii_lowercase().contains(&gated),
                    "spoiler leak in {}",
                    card.card_id.0
                );
            }
        }
        for relic in &pack.relics {
            for field in [
                relic.relic_id.as_str(),
                relic.title.as_str(),
                relic.effect_summary.as_str(),
                relic.flavor_text.as_str(),
            ] {
                assert!(field.is_ascii(), "non-ASCII in {}", relic.relic_id);
                assert!(
                    !field.to_ascii_lowercase().contains(&gated),
                    "spoiler leak in {}",
                    relic.relic_id
                );
            }
        }
    }
}

#[test]
fn collector_number_parser_and_max_set_size_fail_closed() {
    assert_eq!(parse_collector_number_ascii("001"), Ok(1));
    assert_eq!(parse_collector_number_ascii("028"), Ok(28));
    for bad in ["", "0", "000", "+1", "-1", "1a", "65536", "999999"] {
        assert_eq!(
            parse_collector_number_ascii(bad),
            Err(SetBoundsError::InvalidCollectorString),
            "expected error for {bad:?}"
        );
    }

    let mut oversized = xianzhou_luofu_pack();
    let sample = oversized.cards[0].clone();
    while oversized.cards.len() <= usize::from(MAX_SET_COLLECTOR_SIZE) {
        oversized.cards.push(sample.clone());
    }
    assert!(matches!(
        validate_pack_collector_and_rarity(&oversized),
        Err(SetBoundsError::CollectorOutOfRange {
            set_size: MAX_SET_COLLECTOR_SIZE,
            ..
        })
    ));
}
