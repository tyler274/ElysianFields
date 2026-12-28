#![forbid(unsafe_code)]

//! Regression tests for G140 deep audit of `ef-hsr-set-amphoreus-cosmos`.

use ef_design_workbench::AbilitySpec;
use ef_hsr_set_amphoreus_cosmos::{
    AMPHOREUS_SET_CODE, COSMIC_PATHS_SET_CODE, RarityDistribution, SetCollectorBoundError,
    amphoreus_flamechase_pack, cosmic_paths_pack, showcase_amphoreus_cosmos_sets_json,
    validate_sequential_collector_numbers_pure, validate_set_rarity_summary_pure,
};
use ef_hsr_sets::CardRarity;

#[test]
fn both_packs_and_showcase_json_are_strictly_pure_ascii() {
    let assert_ascii = |label: &str, value: &str| {
        assert!(
            value.is_ascii(),
            "non-ASCII character in {label}: {value:?}"
        );
    };

    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        assert_ascii("header.pack_id", &pack.header.pack_id);
        assert_ascii("header.set_code", &pack.header.set_code);
        assert_ascii("header.title", &pack.header.title);
        assert_ascii("header.planet_arc", &pack.header.planet_arc);
        assert_ascii("header.author_lane", &pack.header.author_lane);

        for card in &pack.cards {
            assert_ascii("card.collector_number", &card.collector_number);
            assert_ascii("card.card_id", card.card_id.as_str());
            assert_ascii("card.name", &card.name);
            assert_ascii("card.rules_text", &card.rules_text);
            assert_ascii("card.flavor_text", &card.flavor_text);
            assert_ascii("card.art_prompt", &card.art_prompt);
            for kw in &card.keywords {
                assert_ascii("card.keyword", kw);
            }
            for st in &card.subtypes {
                assert_ascii("card.subtype", st);
            }
            for ab in &card.abilities {
                match ab {
                    AbilitySpec::Etb { summary, .. }
                    | AbilitySpec::Static { summary, .. }
                    | AbilitySpec::SpellEffect { summary, .. } => {
                        assert_ascii("ability.summary", summary);
                    }
                    AbilitySpec::Activated { cost, summary, .. } => {
                        assert_ascii("ability.cost", cost);
                        assert_ascii("ability.summary", summary);
                    }
                    AbilitySpec::Triggered {
                        trigger, summary, ..
                    } => {
                        assert_ascii("ability.trigger", trigger);
                        assert_ascii("ability.summary", summary);
                    }
                    AbilitySpec::Modal { modes, .. } => {
                        for m in modes {
                            assert_ascii("ability.mode", m);
                        }
                    }
                }
            }
        }

        for enc in &pack.encounters {
            assert_ascii("enc.title", &enc.title);
            assert_ascii("enc.boss_name", &enc.boss_name);
            for ph in &enc.phases {
                assert_ascii("phase.title", &ph.title);
                assert_ascii("phase.modifier_summary", &ph.modifier_summary);
            }
        }

        for relic in &pack.relics {
            assert_ascii("relic.title", &relic.title);
            assert_ascii("relic.effect_summary", &relic.effect_summary);
            assert_ascii("relic.flavor_text", &relic.flavor_text);
        }

        for precon in &pack.precons {
            assert_ascii("precon.title", &precon.title);
            assert_ascii("precon.strategy_guide", &precon.strategy_guide);
        }
    }

    assert_ascii("showcase_json", &showcase_amphoreus_cosmos_sets_json());
}

#[test]
fn pack_rarity_distributions_collector_numbers_and_spoiler_gates_hold() {
    let banned = ["ni", "hilux"].concat();
    for (pack, expected_code, min_book_floor) in [
        (amphoreus_flamechase_pack(), AMPHOREUS_SET_CODE, 4_u8),
        (cosmic_paths_pack(), COSMIC_PATHS_SET_CODE, 3_u8),
    ] {
        assert_eq!(pack.header.set_code, expected_code);
        let mut dist = RarityDistribution::default();
        let mut parsed_nums = Vec::with_capacity(pack.cards.len());

        for card in &pack.cards {
            let num: u32 = card
                .collector_number
                .parse()
                .expect("collector_number must parse as u32");
            parsed_nums.push(num);
            assert!(
                card.min_spoiler_book
                    .is_some_and(|book| book >= min_book_floor),
                "card {} spoiler book below floor {min_book_floor}",
                card.card_id.as_str()
            );
            assert!(!card.rules_text.trim().is_empty());
            assert!(!card.art_prompt.trim().is_empty());

            match card.rarity {
                CardRarity::Common => dist.common += 1,
                CardRarity::Uncommon => dist.uncommon += 1,
                CardRarity::Rare => dist.rare += 1,
                CardRarity::Mythic => dist.mythic += 1,
            }
        }

        let size = u32::try_from(pack.cards.len()).expect("fits u32");
        assert_eq!(
            validate_sequential_collector_numbers_pure(&parsed_nums, size),
            Ok(size)
        );
        assert_eq!(validate_set_rarity_summary_pure(dist, size), Ok(size));

        let json_norm: String = pack
            .to_json_pretty()
            .expect("serialize")
            .chars()
            .filter(
                |c| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{feff}'),
            )
            .collect::<String>()
            .to_ascii_lowercase();
        assert!(!json_norm.contains(&banned));
    }
}

#[test]
fn oversized_duplicate_collector_slice_rejects_immediately() {
    let dups = vec![1_u32; 10_000];
    assert_eq!(
        validate_sequential_collector_numbers_pure(&dups, 28),
        Err(SetCollectorBoundError::DuplicateCollectorNumber {
            collector_number: 1
        })
    );
}
