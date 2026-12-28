#![forbid(unsafe_code)]
//! G146.18 end-to-end Spoiler Firewall & set integrity sweep for `ef-hsr-set-luofu-penacony`:
//! - Confirms zero pre-Book-5A gated token leaks across card names, rules text, flavor text, encounters, and relics
//! - Verifies unique sequential collector numbers, rarity conservation, and deterministic showcase output

use ef_hsr_set_luofu_penacony::{
    LUOFU_PENACONY_PACK_CARD_COUNT, all_luofu_penacony_packs, showcase_luofu_penacony_sets,
    validate_pack_collector_and_rarity,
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
fn luofu_and_penacony_full_text_sweep_is_spoiler_clean_and_deterministic() {
    let packs = all_luofu_penacony_packs();
    assert_eq!(packs.len(), 2);

    for pack in &packs {
        let dist = validate_pack_collector_and_rarity(pack).expect("valid collector & rarity");
        assert_eq!(dist.total_u32(), u32::from(LUOFU_PENACONY_PACK_CARD_COUNT));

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

    let s1 = showcase_luofu_penacony_sets();
    let s2 = showcase_luofu_penacony_sets();
    assert_eq!(s1, s2);
    assert!(s1.merge_valid);
    assert!(s1.all_precons_legal);
}
