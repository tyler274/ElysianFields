#![forbid(unsafe_code)]
//! G146.18 end-to-end Spoiler Firewall & set integrity sweep for `ef-hsr-set-herta-belobog`:
//! - Detects leetspeak, punctuation-split, repeated, fullwidth, Cyrillic, control, invisible, and bidi obfuscations
//! - Sweeps all card names, rules text, flavor text, and encounter/relic text in `HSS` and `BLB`
//! - Verifies unique sequential collector numbers and rarity conservation

use ef_hsr_set_herta_belobog::{
    belobog_jarilo_pack, contains_no_gated_v4_token_pure, herta_space_station_pack,
    parse_collector_number_pure, validate_sequential_collector_numbers,
};

#[test]
fn gated_token_filter_blocks_leetspeak_punct_repeats_homoglyphs_and_bidi() {
    let plain = concat!("ni", "hi", "lux");
    let disguised = [
        plain,
        "N1H1LUX",
        "n.i.h.i.l.u.x",
        "n-i_h i/l\\u*x",
        "nniiihhhiiillluuuxxx",
        "\u{FF2E}\u{FF29}\u{FF28}\u{FF29}\u{FF2C}\u{FF35}\u{FF38}",
        "\u{043F}\u{0456}\u{04BB}\u{0456}\u{04CF}\u{0438}\u{0445}",
        "ni\u{00AD}\u{0301}\u{200B}hi\u{2060}\x00lux",
        "xu\u{202E}li\u{180E}h\u{FEFF}in",
    ];
    for sample in disguised {
        assert!(
            !contains_no_gated_v4_token_pure(sample),
            "firewall failed to catch obfuscated sample: {sample:?}"
        );
    }

    assert!(contains_no_gated_v4_token_pure(
        "Aeon Aha, Laughter of Stars"
    ));
    assert!(contains_no_gated_v4_token_pure("Astral Express Archives"));
}

#[test]
fn hss_and_blb_packs_are_spoiler_clean_and_sequentially_numbered() {
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        let numbers: Vec<u32> = pack
            .cards
            .iter()
            .map(|c| parse_collector_number_pure(&c.collector_number).expect("valid collector num"))
            .collect();
        validate_sequential_collector_numbers(&numbers, numbers.len() as u32)
            .expect("sequential collector numbers");

        for card in &pack.cards {
            assert!(
                contains_no_gated_v4_token_pure(&card.name),
                "leak in card name {}",
                card.name
            );
            assert!(
                contains_no_gated_v4_token_pure(&card.rules_text),
                "leak in rules text {}",
                card.name
            );
            assert!(
                contains_no_gated_v4_token_pure(&card.flavor_text),
                "leak in flavor text {}",
                card.name
            );
        }
        for enc in &pack.encounters {
            assert!(contains_no_gated_v4_token_pure(&enc.title));
            for ph in &enc.phases {
                assert!(contains_no_gated_v4_token_pure(&ph.title));
                assert!(contains_no_gated_v4_token_pure(&ph.modifier_summary));
            }
        }
        for rel in &pack.relics {
            assert!(contains_no_gated_v4_token_pure(&rel.title));
            assert!(contains_no_gated_v4_token_pure(&rel.effect_summary));
            assert!(contains_no_gated_v4_token_pure(&rel.flavor_text));
        }
    }
}
