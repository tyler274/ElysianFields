#![forbid(unsafe_code)]
//! E2E integrity, mana/color-identity consistency, P&T bounds, and Book 1-4B Spoiler Firewall
//! verification for Herta Space Station (`HSS`) and Jarilo-VI / Belobog (`BLB`) card sets.

use std::collections::BTreeSet;

use ef_hsr_set_herta_belobog::{
    belobog_jarilo_pack, contains_no_gated_v4_token_pure, herta_space_station_pack,
    showcase_herta_belobog_sets,
};

fn is_clean_card_text(text: &str) -> bool {
    text.chars()
        .all(|c| (c.is_ascii() && !c.is_ascii_control()) || c == '\u{2014}')
}

#[test]
fn herta_belobog_cards_are_unique_ascii_valid_mana_pt_and_spoiler_clean() {
    let packs = [herta_space_station_pack(), belobog_jarilo_pack()];
    let mut seen_ids = BTreeSet::new();
    let mut seen_names = BTreeSet::new();

    for pack in &packs {
        assert!(!pack.cards.is_empty());
        for card in &pack.cards {
            assert!(
                seen_ids.insert(card.card_id.as_str()),
                "duplicate card_id: {}",
                card.card_id
            );
            assert!(
                seen_names.insert(card.name.as_str()),
                "duplicate card name: {}",
                card.name
            );
            assert!(card.card_id.0.is_ascii());
            assert!(is_clean_card_text(&card.name));
            assert!(!card.rules_text.trim().is_empty());
            assert!(is_clean_card_text(&card.rules_text));
            assert!(is_clean_card_text(&card.flavor_text));

            assert!(
                card.mana_cost
                    .color_identity()
                    .is_subset_of(card.color_identity),
                "mana color outside color_identity on {}",
                card.name
            );
            assert!(card.mana_cost.mana_value() <= 16);

            if let Some(p) = card.power {
                assert!((0..=30).contains(&p), "out-of-range power on {}", card.name);
            }
            if let Some(t) = card.toughness {
                assert!(
                    (0..=30).contains(&t),
                    "out-of-range toughness on {}",
                    card.name
                );
            }

            assert!(
                contains_no_gated_v4_token_pure(&card.name),
                "leak in {}",
                card.name
            );
            assert!(
                contains_no_gated_v4_token_pure(&card.rules_text),
                "leak in rules of {}",
                card.name
            );
            assert!(
                contains_no_gated_v4_token_pure(&card.flavor_text),
                "leak in flavor of {}",
                card.name
            );
        }
    }

    let s1 = showcase_herta_belobog_sets();
    let s2 = showcase_herta_belobog_sets();
    assert_eq!(s1, s2);
    assert!(s1.merge_valid);
    assert_eq!(s1.total_cards, seen_ids.len());
}
