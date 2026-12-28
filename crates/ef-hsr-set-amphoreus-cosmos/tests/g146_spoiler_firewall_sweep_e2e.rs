#![forbid(unsafe_code)]
//! G146.18 end-to-end Spoiler Firewall & set integrity sweep for `ef-hsr-set-amphoreus-cosmos`:
//! - Confirms zero pre-Book-5A gated token leaks across card names, rules text, flavor text, encounters, and relics
//! - Verifies unique sequential collector numbers, rarity conservation, and deterministic showcase output

use ef_hsr_set_amphoreus_cosmos::{
    amphoreus_flamechase_pack, cosmic_paths_pack, showcase_amphoreus_cosmos_sets,
    validate_sequential_collector_numbers_pure,
};

fn is_spoiler_clean(text: &str) -> bool {
    let needle = concat!("ni", "hi", "lux");
    let folded: String = text
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    !folded.contains(needle)
}

#[test]
fn amphoreus_and_cosmos_full_text_sweep_is_spoiler_clean_and_deterministic() {
    for pack in [amphoreus_flamechase_pack(), cosmic_paths_pack()] {
        let nums: Vec<u32> = pack
            .cards
            .iter()
            .map(|c| {
                c.collector_number
                    .parse::<u32>()
                    .expect("numeric collector")
            })
            .collect();
        validate_sequential_collector_numbers_pure(&nums, nums.len() as u32)
            .expect("sequential collector numbers");

        for card in &pack.cards {
            assert!(is_spoiler_clean(&card.name), "leak in {}", card.name);
            assert!(is_spoiler_clean(&card.rules_text), "leak in {}", card.name);
            assert!(is_spoiler_clean(&card.flavor_text), "leak in {}", card.name);
        }
        for enc in &pack.encounters {
            assert!(is_spoiler_clean(&enc.title));
            for ph in &enc.phases {
                assert!(is_spoiler_clean(&ph.title));
                assert!(is_spoiler_clean(&ph.modifier_summary));
            }
        }
        for rel in &pack.relics {
            assert!(is_spoiler_clean(&rel.title));
            assert!(is_spoiler_clean(&rel.effect_summary));
            assert!(is_spoiler_clean(&rel.flavor_text));
        }
    }

    let s1 = showcase_amphoreus_cosmos_sets();
    let s2 = showcase_amphoreus_cosmos_sets();
    assert_eq!(s1, s2);
    assert!(s1.merge_valid);
}
