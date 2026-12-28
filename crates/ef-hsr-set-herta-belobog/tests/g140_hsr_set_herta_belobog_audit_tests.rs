#![forbid(unsafe_code)]
//! Regression tests for ef-hsr-set-herta-belobog audit fixes and spoiler hygiene.

use ef_hsr_set_herta_belobog::{
    RarityDistribution, belobog_jarilo_pack, contains_no_gated_v4_token_pure,
    herta_space_station_pack, showcase_herta_belobog_sets, validate_sequential_collector_strings,
};

#[test]
fn gated_v4_token_filter_blocks_obfuscated_and_reversed_forms() {
    let base = concat!("ni", "hilux");
    let mixed = concat!("Ni", "HiLuX");
    let zwsp_split = concat!("ni\u{200B}hi", "\u{200D}lux");
    let bom_split = concat!("ni\u{FEFF}hil", "ux");
    let reversed = concat!("\u{202E}", "xu", "lihin");

    assert!(!contains_no_gated_v4_token_pure(base));
    assert!(!contains_no_gated_v4_token_pure(mixed));
    assert!(!contains_no_gated_v4_token_pure(zwsp_split));
    assert!(!contains_no_gated_v4_token_pure(bom_split));
    assert!(!contains_no_gated_v4_token_pure(reversed));

    // Benign HSR terms and punctuation pass cleanly.
    assert!(contains_no_gated_v4_token_pure("Path of Nihility"));
    assert!(contains_no_gated_v4_token_pure(
        "Herta \u{2014} Puppet Genius"
    ));
    assert!(contains_no_gated_v4_token_pure(""));
}

#[test]
fn both_packs_pass_spoiler_collector_rarity_and_runtime_name_checks() {
    for pack in [herta_space_station_pack(), belobog_jarilo_pack()] {
        assert!(contains_no_gated_v4_token_pure(&pack.header.title));
        assert!(contains_no_gated_v4_token_pure(&pack.header.planet_arc));

        let nums: Vec<&str> = pack
            .cards
            .iter()
            .map(|c| c.collector_number.as_str())
            .collect();
        let expected_count = pack.cards.len() as u32;
        assert_eq!(
            validate_sequential_collector_strings(&nums, expected_count),
            Ok(expected_count)
        );

        let dist = RarityDistribution::from_rarities_pure(
            pack.cards.iter().map(|c| c.rarity),
            expected_count,
        )
        .expect("rarity conservation");
        assert_eq!(dist.total_checked(), Some(expected_count));

        for card in &pack.cards {
            assert!(contains_no_gated_v4_token_pure(&card.name));
            assert!(contains_no_gated_v4_token_pure(&card.rules_text));
            assert!(contains_no_gated_v4_token_pure(&card.flavor_text));
            assert!(contains_no_gated_v4_token_pure(&card.art_prompt));
            for kw in &card.keywords {
                assert!(contains_no_gated_v4_token_pure(kw));
            }
            for st in &card.subtypes {
                assert!(contains_no_gated_v4_token_pure(st));
            }
        }
        for precon in &pack.precons {
            assert!(contains_no_gated_v4_token_pure(&precon.title));
            assert!(contains_no_gated_v4_token_pure(&precon.strategy_guide));
            for cmd in &precon.commanders {
                assert!(contains_no_gated_v4_token_pure(cmd));
            }
        }
        for enc in &pack.encounters {
            assert!(contains_no_gated_v4_token_pure(&enc.title));
            assert!(contains_no_gated_v4_token_pure(&enc.boss_name));
            for phase in &enc.phases {
                assert!(contains_no_gated_v4_token_pure(&phase.title));
                assert!(contains_no_gated_v4_token_pure(&phase.modifier_summary));
            }
        }
        for relic in &pack.relics {
            assert!(contains_no_gated_v4_token_pure(&relic.title));
            assert!(contains_no_gated_v4_token_pure(&relic.effect_summary));
            assert!(contains_no_gated_v4_token_pure(&relic.flavor_text));
        }
    }

    // Confirm escaping source em-dashes preserved exact runtime strings.
    let hss = herta_space_station_pack();
    assert_eq!(hss.cards[0].name, "Herta \u{2014} Puppet Genius");

    let showcase = showcase_herta_belobog_sets();
    assert!(showcase.merge_valid);
    assert_eq!(showcase.total_cards, 60);
}
