//! Deterministic 28,000-card full-layout scale generator covering all 23 MTG
//! card layouts and all 12 `ef-mtg-card-factory` mechanic binding families.

use ef_mtg_bulk::archetype_100_atomic_json;
use ef_mtg_importer::{
    ImportFormat, NormalizedSetImport, RawImportCard, RawImportFace, parse_set_import,
};
use ef_mtg_oracle::CardLayout;

/// Canonical scale-audit cardinality required by the G38.1 ratchet.
pub const CANONICAL_AUDIT_CARD_COUNT: usize = 28_000;

/// Default bounded chunk size used to keep peak memory flat during scale audits.
pub const CANONICAL_CHUNK_SIZE: usize = 512;

/// Declarative template covering a `(CardLayout, MechanicBindingKind)` slice.
#[derive(Debug, Clone, Copy)]
struct LayoutTemplate {
    layout: CardLayout,
    stem: &'static str,
    type_line: &'static str,
    mana_cost: Option<&'static str>,
    oracle_text: &'static str,
    back_face: Option<(&'static str, &'static str, &'static str)>,
    power: Option<&'static str>,
    toughness: Option<&'static str>,
    loyalty: Option<&'static str>,
    defense: Option<&'static str>,
    keywords: &'static [&'static str],
}

/// Ordered template bank covering all 23 official [`CardLayout`] variants and
/// all 12 `MechanicBindingKind` families (including intentional P0-P3 outliers).
const LAYOUT_TEMPLATES: &[LayoutTemplate] = &[
    // 1. Normal - Trigger + ManaAbility
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Astral Relay Beacon",
        type_line: "Artifact",
        mana_cost: Some("{2}"),
        oracle_text: "{T}: Add {C}.\nWhen this artifact enters, draw a card.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 2. Normal - TapAbility + Trigger
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Starchart Surveyor",
        type_line: "Creature \u{2014} Human Scout",
        mana_cost: Some("{1}{U}"),
        oracle_text: "{T}: Draw a card, then discard a card.\nWhenever you draw your second card each turn, put a +1/+1 counter on this creature.",
        back_face: None,
        power: Some("1"),
        toughness: Some("3"),
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 3. Normal - AuraOrEquipment + ContinuousLayer
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Starlight Greaves",
        type_line: "Artifact \u{2014} Equipment",
        mana_cost: Some("{2}"),
        oracle_text: "Equipped creature gets +2/+1 and has haste.\nEquip {2}",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &["Equip"],
    },
    // 4. Normal - AltCost (Flashback)
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Echoing Recall",
        type_line: "Instant",
        mana_cost: Some("{1}{R}"),
        oracle_text: "Deal 2 damage to any target.\nFlashback {3}{R}",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &["Flashback"],
    },
    // 5. Normal - ReplacementEffect + AuraOrEquipment
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Aegis Veil Ward",
        type_line: "Enchantment \u{2014} Aura",
        mana_cost: Some("{1}{W}"),
        oracle_text: "If damage would be dealt to enchanted creature, prevent that damage instead.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &["Enchant"],
    },
    // 6. Normal - P2 Subgame outlier
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Infinite Tale",
        type_line: "Sorcery",
        mana_cost: Some("{W}{W}"),
        oracle_text: "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 7. Normal - P0 Restart game outlier
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Temporal Reset Engine",
        type_line: "Sorcery",
        mana_cost: Some("{7}"),
        oracle_text: "Restart the game, leaving in exile all non-Aura permanent cards exiled with this spell.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 8. Normal - P3 Coin flip outlier
    LayoutTemplate {
        layout: CardLayout::Normal,
        stem: "Tidebreaker Wager",
        type_line: "Sorcery",
        mana_cost: Some("{2}{R}"),
        oracle_text: "Flip a coin. If you win the flip, draw two cards.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 9. Split
    LayoutTemplate {
        layout: CardLayout::Split,
        stem: "Dawn // Duskfall",
        type_line: "Sorcery",
        mana_cost: Some("{1}{W}"),
        oracle_text: "Gain 3 life.",
        back_face: Some(("Duskfall", "Instant", "Destroy target tapped creature.")),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 10. Fuse
    LayoutTemplate {
        layout: CardLayout::Fuse,
        stem: "Wax // Wane",
        type_line: "Instant",
        mana_cost: Some("{G}"),
        oracle_text: "Target creature gets +2/+2 until end of turn.\nFuse",
        back_face: Some(("Wane", "Instant", "Destroy target enchantment.")),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &["Fuse"],
    },
    // 11. Flip
    LayoutTemplate {
        layout: CardLayout::Flip,
        stem: "Lantern Fox",
        type_line: "Creature \u{2014} Fox Monk",
        mana_cost: Some("{2}{W}"),
        oracle_text: "Whenever you cast a Spirit spell, gain 1 life.",
        back_face: Some((
            "Lantern Ascendant",
            "Legendary Creature \u{2014} Fox Spirit",
            "Flying\n{T}: Add {W}.",
        )),
        power: Some("2"),
        toughness: Some("2"),
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 12. TransformDfc
    LayoutTemplate {
        layout: CardLayout::TransformDfc,
        stem: "Cinderframe Pilot // Complete Ignition",
        type_line: "Legendary Creature \u{2014} Soldier",
        mana_cost: Some("{2}{R}"),
        oracle_text: "When this creature attacks, transform it.",
        back_face: Some((
            "Complete Ignition",
            "Legendary Creature \u{2014} Elemental",
            "Haste\nDeal 2 damage to each opponent.",
        )),
        power: Some("3"),
        toughness: Some("2"),
        loyalty: None,
        defense: None,
        keywords: &["Transform"],
    },
    // 13. ModalDfc
    LayoutTemplate {
        layout: CardLayout::ModalDfc,
        stem: "Skyline Spires // Skyline Study",
        type_line: "Land",
        mana_cost: None,
        oracle_text: "{T}: Add {U}.",
        back_face: Some(("Skyline Study", "Sorcery", "Draw two cards.")),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 14. Adventure
    LayoutTemplate {
        layout: CardLayout::Adventure,
        stem: "Trailhead Knight // Quick Survey",
        type_line: "Creature \u{2014} Human Knight",
        mana_cost: Some("{1}{W}"),
        oracle_text: "Vigilance\nFirst strike",
        back_face: Some((
            "Quick Survey",
            "Instant \u{2014} Adventure",
            "Scry 2, then draw a card.",
        )),
        power: Some("2"),
        toughness: Some("2"),
        loyalty: None,
        defense: None,
        keywords: &["Vigilance", "First strike"],
    },
    // 15. Meld
    LayoutTemplate {
        layout: CardLayout::Meld,
        stem: "Fragment of Concord",
        type_line: "Artifact Creature \u{2014} Construct",
        mana_cost: Some("{3}"),
        oracle_text: "At the beginning of your upkeep, you gain 1 life.",
        back_face: Some((
            "Lattice Sovereign",
            "Legendary Artifact Creature \u{2014} Construct",
            "Flying\nVigilance",
        )),
        power: Some("2"),
        toughness: Some("3"),
        loyalty: None,
        defense: None,
        keywords: &["Meld"],
    },
    // 16. Leveler
    LayoutTemplate {
        layout: CardLayout::Leveler,
        stem: "Academy Initiate",
        type_line: "Creature \u{2014} Human Wizard",
        mana_cost: Some("{1}{U}"),
        oracle_text: "Level up {2}\n{T}: Draw a card.",
        back_face: None,
        power: Some("1"),
        toughness: Some("2"),
        loyalty: None,
        defense: None,
        keywords: &["Level up"],
    },
    // 17. Saga
    LayoutTemplate {
        layout: CardLayout::Saga,
        stem: "Chronicle of Jarilo",
        type_line: "Enchantment \u{2014} Saga",
        mana_cost: Some("{1}{W}"),
        oracle_text: "I \u{2014} Search your library for a Plains card.\nII \u{2014} Creatures you control get +1/+1 until end of turn.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 18. Class
    LayoutTemplate {
        layout: CardLayout::Class,
        stem: "Scholar Class",
        type_line: "Enchantment \u{2014} Class",
        mana_cost: Some("{1}{U}"),
        oracle_text: "Whenever you draw a card, gain 1 life.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 19. Case
    LayoutTemplate {
        layout: CardLayout::Case,
        stem: "Case of the Brass Lock",
        type_line: "Enchantment \u{2014} Case",
        mana_cost: Some("{2}{B}"),
        oracle_text: "When this Case enters, draw a card.\nAt the beginning of your end step, you lose 1 life.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 20. Room
    LayoutTemplate {
        layout: CardLayout::Room,
        stem: "Observatory // Vault",
        type_line: "Enchantment \u{2014} Room",
        mana_cost: Some("{1}{U}"),
        oracle_text: "When you unlock this door, scry 2.",
        back_face: Some(("Vault", "Enchantment \u{2014} Room", "{T}: Add {C}.")),
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 21. Prototype
    LayoutTemplate {
        layout: CardLayout::Prototype,
        stem: "Clockwork Behemoth",
        type_line: "Artifact Creature \u{2014} Construct",
        mana_cost: Some("{7}"),
        oracle_text: "Prototype {2}{G}\nTrample",
        back_face: None,
        power: Some("6"),
        toughness: Some("6"),
        loyalty: None,
        defense: None,
        keywords: &["Prototype", "Trample"],
    },
    // 22. Mutate
    LayoutTemplate {
        layout: CardLayout::Mutate,
        stem: "Reef Symbiote",
        type_line: "Creature \u{2014} Beast",
        mana_cost: Some("{3}{G}"),
        oracle_text: "Mutate {1}{G}{U}\nWhenever this creature mutates, destroy target artifact.",
        back_face: None,
        power: Some("4"),
        toughness: Some("4"),
        loyalty: None,
        defense: None,
        keywords: &["Mutate"],
    },
    // 23. Planeswalker
    LayoutTemplate {
        layout: CardLayout::Planeswalker,
        stem: "Trailblaze Archivist",
        type_line: "Legendary Planeswalker \u{2014} Archivist",
        mana_cost: Some("{2}{U}{W}"),
        oracle_text: "+1: Scry 1.\n-2: Draw a card.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: Some("3"),
        defense: None,
        keywords: &[],
    },
    // 24. Battle
    LayoutTemplate {
        layout: CardLayout::Battle,
        stem: "Invasion of Belobog",
        type_line: "Battle \u{2014} Siege",
        mana_cost: Some("{3}{R}"),
        oracle_text: "When this Battle enters, it deals 3 damage to any target.",
        back_face: Some((
            "Bastion Reclaimed",
            "Enchantment",
            "Whenever a creature attacks, draw a card.",
        )),
        power: None,
        toughness: None,
        loyalty: None,
        defense: Some("5"),
        keywords: &[],
    },
    // 25. Emblem
    LayoutTemplate {
        layout: CardLayout::Emblem,
        stem: "Banner of Equilibrium",
        type_line: "Emblem",
        mana_cost: None,
        oracle_text: "Creatures you control get +1/+1.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 26. Scheme
    LayoutTemplate {
        layout: CardLayout::Scheme,
        stem: "The Iron Decree",
        type_line: "Scheme",
        mana_cost: None,
        oracle_text: "When you set this scheme in motion, draw two cards.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 27. Plane
    LayoutTemplate {
        layout: CardLayout::Plane,
        stem: "Fields of Glass",
        type_line: "Plane \u{2014} Mirror",
        mana_cost: None,
        oracle_text: "Whenever a player casts a spell, that player gains 1 life.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 28. Phenomenon
    LayoutTemplate {
        layout: CardLayout::Phenomenon,
        stem: "Harmonic Tide",
        type_line: "Phenomenon",
        mana_cost: None,
        oracle_text: "When you encounter this phenomenon, each player draws a card.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 29. Conspiracy
    LayoutTemplate {
        layout: CardLayout::Conspiracy,
        stem: "Compact of Quiet Gears",
        type_line: "Conspiracy",
        mana_cost: None,
        oracle_text: "Creatures you control have haste.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
    // 30. Vanguard
    LayoutTemplate {
        layout: CardLayout::Vanguard,
        stem: "Astral Marshal",
        type_line: "Vanguard",
        mana_cost: None,
        oracle_text: "At the beginning of your upkeep, draw a card.",
        back_face: None,
        power: None,
        toughness: None,
        loyalty: None,
        defense: None,
        keywords: &[],
    },
];

const COLORS: &[&str] = &["W", "U", "B", "R", "G"];

/// Returns the deterministic 100-card archetype seed loaded directly from
/// [`ef_mtg_bulk::archetype_100_atomic_json`].
#[must_use]
pub fn seed_archetype_cards() -> Vec<RawImportCard> {
    let json = archetype_100_atomic_json();
    parse_set_import(ImportFormat::MtgJsonAtomic, &json)
        .map(|parsed| parsed.cards)
        .unwrap_or_default()
}

/// Generates a bounded chunk of deterministic scale-audit cards starting at `start_index`.
///
/// The first 100 ordinals (`0..100`) come from `ef_mtg_bulk::archetype_100_atomic_json()`,
/// while ordinals `>= 100` cycle deterministically over [`LAYOUT_TEMPLATES`] so all 23
/// official layouts and all 12 mechanic families are guaranteed to be represented.
#[must_use]
pub fn generate_catalog_chunk(
    seed: &[RawImportCard],
    start_index: usize,
    count: usize,
) -> NormalizedSetImport {
    let mut cards = Vec::with_capacity(count);
    for offset in 0..count {
        let ordinal = start_index + offset;
        if ordinal < seed.len() {
            cards.push(seed[ordinal].clone());
        } else {
            cards.push(synthesize_template_card(ordinal));
        }
    }

    NormalizedSetImport {
        set_code: "CAT".to_owned(),
        set_name: format!(
            "Catalog Scale Audit Chunk ({start_index}..{})",
            start_index + count
        ),
        source_format: ImportFormat::MtgJsonAtomic,
        cards,
    }
}

/// Returns a deterministic showcase sample covering every template in [`LAYOUT_TEMPLATES`],
/// guaranteeing all 23 official layouts and all 12 mechanic families appear at least once.
#[must_use]
pub fn all_layouts_sample() -> Vec<RawImportCard> {
    (0..LAYOUT_TEMPLATES.len())
        .map(|idx| synthesize_template_card(100 + idx))
        .collect()
}

fn synthesize_template_card(ordinal: usize) -> RawImportCard {
    let template = &LAYOUT_TEMPLATES[ordinal.saturating_sub(100) % LAYOUT_TEMPLATES.len()];
    let color = COLORS[ordinal % COLORS.len()];
    let color_identity = vec![color.to_owned()];
    let card_name = format!("{} #{:05}", template.stem, ordinal);
    let keywords: Vec<String> = template.keywords.iter().map(|&k| k.to_owned()).collect();

    let mut faces = Vec::with_capacity(if template.back_face.is_some() { 2 } else { 1 });
    faces.push(RawImportFace {
        name: card_name.clone(),
        mana_cost: template.mana_cost.map(ToOwned::to_owned),
        type_line: template.type_line.to_owned(),
        oracle_text: template.oracle_text.to_owned(),
        power: template.power.map(ToOwned::to_owned),
        toughness: template.toughness.map(ToOwned::to_owned),
        loyalty: template.loyalty.map(ToOwned::to_owned),
        defense: template.defense.map(ToOwned::to_owned),
        keywords: keywords.clone(),
        color_identity: color_identity.clone(),
    });

    if let Some((back_name, back_type, back_text)) = template.back_face {
        faces.push(RawImportFace {
            name: format!("{back_name} #{ordinal:05}"),
            mana_cost: None,
            type_line: back_type.to_owned(),
            oracle_text: back_text.to_owned(),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            keywords: Vec::new(),
            color_identity: color_identity.clone(),
        });
    }

    RawImportCard {
        name: card_name,
        set_code: "CAT".to_owned(),
        collector_number: format!("{ordinal:05}"),
        layout: template.layout,
        color_identity,
        keywords,
        faces,
    }
}

/// Returns the number of templates in the generator bank (for diagnostics and tests).
#[must_use]
pub const fn template_count() -> usize {
    LAYOUT_TEMPLATES.len()
}
