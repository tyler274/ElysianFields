//! Deterministic showcase dataset and report for CLI / MCP inspection.

use serde::{Deserialize, Serialize};

use crate::engine::search_cards;
use crate::facets::FacetCounts;
use crate::types::{CardLayout, ColorSet, Rarity, SearchCard, SortOrder};

/// Summary emitted by [`showcase_card_search_filter`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSearchShowcase {
    pub catalog_size: usize,
    pub sample_query: String,
    pub matched_names: Vec<String>,
    pub facets: FacetCounts,
    pub digest: String,
}

/// Builds a compact, deterministic catalog covering every supported predicate and `is:` flag.
#[must_use]
pub fn sample_catalog() -> Vec<SearchCard> {
    vec![
        SearchCard::new("c1", "Lightning Bolt", "{R}", 1, ColorSet::RED, "Instant")
            .with_printing("M11", Rarity::Common)
            .with_oracle("Lightning Bolt deals 3 damage to any target."),
        SearchCard::new("c2", "Counterspell", "{U}{U}", 2, ColorSet::BLUE, "Instant")
            .with_printing("MH2", Rarity::Uncommon)
            .with_oracle("Counter target spell."),
        SearchCard::new("c3", "Sol Ring", "{1}", 1, ColorSet::EMPTY, "Artifact")
            .with_printing("CMD", Rarity::Uncommon)
            .with_oracle("{T}: Add {C}{C}."),
        SearchCard::new(
            "c4",
            "Llanowar Elves",
            "{G}",
            1,
            ColorSet::GREEN,
            "Creature — Elf Druid",
        )
        .with_printing("DOM", Rarity::Common)
        .with_oracle("{T}: Add {G}.")
        .with_pt("1", "1"),
        SearchCard::new(
            "c5",
            "Teferi, Hero of Dominaria",
            "{3}{W}{U}",
            5,
            ColorSet::WHITE.union(ColorSet::BLUE),
            "Legendary Planeswalker — Teferi",
        )
        .with_printing("DOM", Rarity::Mythic)
        .with_oracle(
            "+1: Draw a card. At the beginning of the next end step, untap up to two lands.",
        ),
        SearchCard::new(
            "c6",
            "Alesha, Who Smiles at Death",
            "{2}{R}",
            3,
            ColorSet::RED,
            "Legendary Creature — Human Warrior",
        )
        .with_printing("FRF", Rarity::Rare)
        .with_color_identity(ColorSet::from_bits(
            ColorSet::WHITE.bits() | ColorSet::BLACK.bits() | ColorSet::RED.bits(),
        ))
        .with_oracle(
            "Whenever Alesha attacks, you may pay {W/B}{W/B}. Return target creature card with power 2 or less.",
        )
        .with_pt("3", "2"),
        SearchCard::new(
            "c7",
            "Fable of the Mirror-Breaker",
            "{2}{R}",
            3,
            ColorSet::RED,
            "Enchantment — Saga",
        )
        .with_printing("NEO", Rarity::Rare)
        .with_oracle("I — Create a 2/2 red Goblin Shaman creature token.")
        .with_layout(CardLayout::Transform),
        SearchCard::new("c8", "Command Tower", "", 0, ColorSet::EMPTY, "Land")
            .with_printing("CMD", Rarity::Common)
            .with_oracle("{T}: Add one mana of any color in your commander's color identity."),
        SearchCard::new("c9", "Wrath of God", "{2}{W}{W}", 4, ColorSet::WHITE, "Sorcery")
            .with_printing("M11", Rarity::Rare)
            .with_oracle("Destroy all creatures. They can't be regenerated."),
        SearchCard::new(
            "c10",
            "Nicol Bolas, the Ravager",
            "{1}{U}{B}{R}",
            4,
            ColorSet::from_bits(
                ColorSet::BLUE.bits() | ColorSet::BLACK.bits() | ColorSet::RED.bits(),
            ),
            "Legendary Creature — Elder Dragon",
        )
        .with_printing("M19", Rarity::Mythic)
        .with_oracle("Flying. When Nicol Bolas enters, each opponent discards a card.")
        .with_pt("4", "4")
        .with_layout(CardLayout::Transform),
        SearchCard::new(
            "c11",
            "Tarmogoyf",
            "{1}{G}",
            2,
            ColorSet::GREEN,
            "Creature — Lhurgoyf",
        )
        .with_printing("MH2", Rarity::Mythic)
        .with_oracle(
            "Tarmogoyf's power is equal to the number of card types among cards in all graveyards.",
        )
        .with_pt("*", "1+*"),
        SearchCard::new(
            "c12",
            "Ugin, the Spirit Dragon",
            "{8}",
            8,
            ColorSet::EMPTY,
            "Legendary Planeswalker — Ugin",
        )
        .with_printing("FRF", Rarity::Mythic)
        .with_oracle("+2: Ugin deals 3 damage to any target.")
        .with_can_be_commander(true),
    ]
}

/// Runs a representative multi-clause Scryfall-syntax query over [`sample_catalog`].
#[must_use]
pub fn showcase_card_search_filter() -> CardSearchShowcase {
    let catalog = sample_catalog();
    let sample_query = "(is:commander OR is:saga) mv<=4 -c:g";
    let result = search_cards(&catalog, sample_query, SortOrder::ManaValueAsc)
        .expect("showcase query must always parse cleanly");

    CardSearchShowcase {
        catalog_size: catalog.len(),
        sample_query: sample_query.to_owned(),
        matched_names: result.matches.iter().map(|c| c.name.clone()).collect(),
        facets: result.facets.clone(),
        digest: result.digest(),
    }
}

/// Returns [`showcase_card_search_filter`] formatted as pretty JSON.
#[must_use]
pub fn showcase_card_search_filter_json() -> String {
    serde_json::to_string_pretty(&showcase_card_search_filter()).unwrap_or_default()
}
