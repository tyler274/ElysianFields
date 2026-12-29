//! Built-in 100-card MTG archetype benchmark corpus and deterministic synthetic scale generator.

use std::collections::BTreeMap;

use ef_mtg_importer::{ImportFormat, NormalizedSetImport, RawImportCard, RawImportFace};
use ef_mtg_oracle::{AtomicCardEntry, AtomicCardsDoc, CardLayout, wild_showcase_catalog};

/// Helper descriptor for a single face in the built-in archetype corpus.
struct ArchetypeFace<'a> {
    face_name: Option<&'a str>,
    mana_cost: Option<&'a str>,
    type_line: &'a str,
    text: &'a str,
    power: Option<&'a str>,
    toughness: Option<&'a str>,
    loyalty: Option<&'a str>,
    defense: Option<&'a str>,
    keywords: &'a [&'a str],
}

/// Helper descriptor for a single card in the built-in archetype corpus.
struct ArchetypeCard<'a> {
    name: &'a str,
    layout: &'a str,
    color_identity: &'a [&'a str],
    faces: &'a [ArchetypeFace<'a>],
}

fn single_face_entry(card: &ArchetypeCard<'_>, face: &ArchetypeFace<'_>) -> AtomicCardEntry {
    AtomicCardEntry {
        name: card.name.to_owned(),
        face_name: face.face_name.map(ToOwned::to_owned),
        layout: Some(card.layout.to_owned()),
        mana_cost: face.mana_cost.map(ToOwned::to_owned),
        type_line: face.type_line.to_owned(),
        text: Some(face.text.to_owned()),
        color_identity: card
            .color_identity
            .iter()
            .map(|c| (*c).to_owned())
            .collect(),
        power: face.power.map(ToOwned::to_owned),
        toughness: face.toughness.map(ToOwned::to_owned),
        loyalty: face.loyalty.map(ToOwned::to_owned),
        defense: face.defense.map(ToOwned::to_owned),
        keywords: face.keywords.iter().map(|k| (*k).to_owned()).collect(),
    }
}

fn insert_archetype(data: &mut BTreeMap<String, Vec<AtomicCardEntry>>, card: &ArchetypeCard<'_>) {
    let entries = card
        .faces
        .iter()
        .map(|face| single_face_entry(card, face))
        .collect();
    let _ = data.insert(card.name.to_owned(), entries);
}

#[allow(clippy::too_many_arguments)]
fn push_simple(
    data: &mut BTreeMap<String, Vec<AtomicCardEntry>>,
    name: &str,
    mana_cost: Option<&str>,
    type_line: &str,
    text: &str,
    color_identity: &[&str],
    pt: Option<(&str, &str)>,
    keywords: &[&str],
) {
    let (power, toughness) = match pt {
        Some((p, t)) => (Some(p.to_owned()), Some(t.to_owned())),
        None => (None, None),
    };
    let entry = AtomicCardEntry {
        name: name.to_owned(),
        face_name: None,
        layout: Some("normal".to_owned()),
        mana_cost: mana_cost.map(ToOwned::to_owned),
        type_line: type_line.to_owned(),
        text: Some(text.to_owned()),
        color_identity: color_identity.iter().map(|c| (*c).to_owned()).collect(),
        power,
        toughness,
        loyalty: None,
        defense: None,
        keywords: keywords.iter().map(|k| (*k).to_owned()).collect(),
    };
    let _ = data.insert(name.to_owned(), vec![entry]);
}

/// Returns a deterministic, valid MTGJSON v5 `AtomicCards` JSON document containing
/// exactly **100** unique representative Magic archetypes.
///
/// The corpus embeds all 26 notorious/edge-case cards from `ef_mtg_oracle::wild_showcase_catalog`
/// (including *Shahrazad*, *Humility*, *Opalescence*, *Blood Moon*, *Urborg, Tomb of Yawgmoth*,
/// *Doubling Season*, *Hardened Scales*, *Trinisphere*, *Panglacial Wurm*, *Painter's Servant*,
/// *Rest in Peace*, *Teferi's Protection*, *Urza's Saga*, *Gemrazer*, *Willbender*, *Clone*, and
/// multi-face showcases) plus 74 staple, modal, Fuse, Room, Saga, Adventure, Battle,
/// Planeswalker, Morph/Disguise/Cloak, Day/Night, and Phasing archetypes.
#[must_use]
pub fn archetype_100_atomic_json() -> String {
    let mut data: BTreeMap<String, Vec<AtomicCardEntry>> = BTreeMap::new();

    // 1..=26: Embed all wild showcase cards directly from ef-mtg-oracle.
    for compiled in wild_showcase_catalog() {
        let color_identity: Vec<String> = compiled
            .card
            .color_identity
            .colors()
            .map(|c| c.code().to_string())
            .collect();
        let layout_str = match compiled.card.layout {
            CardLayout::TransformDfc => "transform",
            other => other.as_str(),
        };
        let multi_face = compiled.card.faces.len() > 1;
        let entries = compiled
            .card
            .faces
            .into_iter()
            .map(|face| {
                let (power, toughness) = match face.power_toughness {
                    Some((p, t)) => (Some(p.to_string()), Some(t.to_string())),
                    None => (None, None),
                };
                AtomicCardEntry {
                    name: compiled.card.name.clone(),
                    face_name: if multi_face { Some(face.name) } else { None },
                    layout: Some(layout_str.to_owned()),
                    mana_cost: face.mana_cost,
                    type_line: face.type_line,
                    text: Some(face.oracle_text),
                    color_identity: color_identity.clone(),
                    power,
                    toughness,
                    loyalty: face.loyalty,
                    defense: face.defense,
                    keywords: face.keywords,
                }
            })
            .collect();
        let _ = data.insert(compiled.card.name, entries);
    }

    // 27..=32: Burn / bolts (6)
    push_simple(
        &mut data,
        "Lightning Bolt",
        Some("{R}"),
        "Instant",
        "Lightning Bolt deals 3 damage to any target.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Shock",
        Some("{R}"),
        "Instant",
        "Shock deals 2 damage to any target.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Lava Spike",
        Some("{R}"),
        "Sorcery \u{2014} Arcane",
        "Lava Spike deals 3 damage to target player or planeswalker.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Lightning Helix",
        Some("{R}{W}"),
        "Instant",
        "Lightning Helix deals 3 damage to any target and you gain 3 life.",
        &["R", "W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Chain Lightning",
        Some("{R}"),
        "Sorcery",
        "Chain Lightning deals 3 damage to any target.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Flame Slash",
        Some("{R}"),
        "Sorcery",
        "Flame Slash deals 4 damage to target creature.",
        &["R"],
        None,
        &[],
    );

    // 33..=38: Counterspells (6)
    push_simple(
        &mut data,
        "Counterspell",
        Some("{U}{U}"),
        "Instant",
        "Counter target spell.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Negate",
        Some("{1}{U}"),
        "Instant",
        "Counter target noncreature spell.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Mana Leak",
        Some("{1}{U}"),
        "Instant",
        "Counter target spell unless its controller pays {3}.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Force of Will",
        Some("{3}{U}{U}"),
        "Instant",
        "You may pay 1 life and exile a blue card from your hand rather than pay this spell's mana cost.\nCounter target spell.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Arcane Denial",
        Some("{1}{U}"),
        "Instant",
        "Counter target spell. Its controller may draw up to two cards at the beginning of the next turn's upkeep.\nYou draw a card at the beginning of the next turn's upkeep.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Swan Song",
        Some("{U}"),
        "Instant",
        "Counter target enchantment, instant, or sorcery spell. Its controller creates a 2/2 blue Bird creature token with flying.",
        &["U"],
        None,
        &[],
    );

    // 39..=46: Ramp & mana producers (8)
    push_simple(
        &mut data,
        "Llanowar Elves",
        Some("{G}"),
        "Creature \u{2014} Elf Druid",
        "{T}: Add {G}.",
        &["G"],
        Some(("1", "1")),
        &[],
    );
    push_simple(
        &mut data,
        "Birds of Paradise",
        Some("{G}"),
        "Creature \u{2014} Bird",
        "Flying\n{T}: Add one mana of any color.",
        &["G"],
        Some(("0", "1")),
        &["Flying"],
    );
    push_simple(
        &mut data,
        "Elvish Mystic",
        Some("{G}"),
        "Creature \u{2014} Elf Druid",
        "{T}: Add {G}.",
        &["G"],
        Some(("1", "1")),
        &[],
    );
    push_simple(
        &mut data,
        "Rampant Growth",
        Some("{1}{G}"),
        "Sorcery",
        "Search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
        &["G"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Cultivate",
        Some("{2}{G}"),
        "Sorcery",
        "Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.",
        &["G"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Kodama's Reach",
        Some("{2}{G}"),
        "Sorcery \u{2014} Arcane",
        "Search your library for up to two basic land cards, reveal those cards, put one onto the battlefield tapped and the other into your hand, then shuffle.",
        &["G"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Arcane Signet",
        Some("{2}"),
        "Artifact",
        "{T}: Add one mana of any color.",
        &[],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Dark Ritual",
        Some("{B}"),
        "Instant",
        "Add {B}{B}{B}.",
        &["B"],
        None,
        &[],
    );

    // 47..=56: Board wipes & targeted removal (10)
    push_simple(
        &mut data,
        "Wrath of God",
        Some("{2}{W}{W}"),
        "Sorcery",
        "Destroy all creatures. They can't be regenerated.",
        &["W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Day of Judgment",
        Some("{2}{W}{W}"),
        "Sorcery",
        "Destroy all creatures.",
        &["W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Damnation",
        Some("{2}{B}{B}"),
        "Sorcery",
        "Destroy all creatures. They can't be regenerated.",
        &["B"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Swords to Plowshares",
        Some("{W}"),
        "Instant",
        "Exile target creature. Its controller gains life equal to its power.",
        &["W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Path to Exile",
        Some("{W}"),
        "Instant",
        "Exile target creature. Its controller may search their library for a basic land card, put that card onto the battlefield tapped, then shuffle.",
        &["W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Doom Blade",
        Some("{1}{B}"),
        "Instant",
        "Destroy target nonblack creature.",
        &["B"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Go for the Throat",
        Some("{1}{B}"),
        "Instant",
        "Destroy target nonartifact creature.",
        &["B"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Murder",
        Some("{1}{B}{B}"),
        "Instant",
        "Destroy target creature.",
        &["B"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Shatterstorm",
        Some("{2}{R}{R}"),
        "Sorcery",
        "Destroy all artifacts and enchantments.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Planar Cleansing",
        Some("{3}{W}{W}{W}"),
        "Sorcery",
        "Destroy all nonland permanents.",
        &["W"],
        None,
        &[],
    );

    // 57..=63: Cantrips & card draw (7)
    push_simple(
        &mut data,
        "Opt",
        Some("{U}"),
        "Instant",
        "Scry 1.\nDraw a card.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Ponder",
        Some("{U}"),
        "Sorcery",
        "Look at the top three cards of your library, then put them back in any order. You may shuffle.\nDraw a card.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Preordain",
        Some("{U}"),
        "Sorcery",
        "Scry 2, then draw a card.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Brainstorm",
        Some("{U}"),
        "Instant",
        "Draw three cards, then put two cards from your hand on top of your library in any order.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Ancestral Recall",
        Some("{U}"),
        "Instant",
        "Target player draws three cards.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Divination",
        Some("{2}{U}"),
        "Sorcery",
        "Draw two cards.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Harmonize",
        Some("{2}{G}{G}"),
        "Sorcery",
        "Draw three cards.",
        &["G"],
        None,
        &[],
    );

    // 64..=72: Tokens, lifegain & buffs (9)
    push_simple(
        &mut data,
        "Raise the Alarm",
        Some("{1}{W}"),
        "Instant",
        "Create two 1/1 white Soldier creature tokens.",
        &["W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Dragon Fodder",
        Some("{1}{R}"),
        "Sorcery",
        "Create two 1/1 red Goblin creature tokens.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Krenko's Command",
        Some("{1}{R}"),
        "Sorcery",
        "Create two 1/1 red Goblin creature tokens.",
        &["R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Lingering Souls",
        Some("{2}{W}"),
        "Sorcery",
        "Create two 1/1 white Spirit creature tokens with flying.\nFlashback {1}{B}",
        &["W", "B"],
        None,
        &["Flashback"],
    );
    push_simple(
        &mut data,
        "Healing Salve",
        Some("{W}"),
        "Instant",
        "You gain 3 life.",
        &["W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Giant Growth",
        Some("{G}"),
        "Instant",
        "Target creature gets +3/+3 until end of turn.",
        &["G"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Titanic Growth",
        Some("{1}{G}"),
        "Instant",
        "Target creature gets +4/+4 until end of turn.",
        &["G"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Soul Warden",
        Some("{W}"),
        "Creature \u{2014} Human Cleric",
        "Whenever another creature enters, you gain 1 life.",
        &["W"],
        Some(("1", "1")),
        &[],
    );
    push_simple(
        &mut data,
        "Feed the Clan",
        Some("{1}{G}"),
        "Instant",
        "You gain 5 life.",
        &["G"],
        None,
        &[],
    );

    // 73..=79: Evergreen keyword creatures (7)
    push_simple(
        &mut data,
        "Serra Angel",
        Some("{3}{W}{W}"),
        "Creature \u{2014} Angel",
        "Flying, vigilance",
        &["W"],
        Some(("4", "4")),
        &["Flying", "Vigilance"],
    );
    push_simple(
        &mut data,
        "Vampire Nighthawk",
        Some("{1}{B}{B}"),
        "Creature \u{2014} Vampire Shaman",
        "Flying, deathtouch, lifelink",
        &["B"],
        Some(("2", "3")),
        &["Flying", "Deathtouch", "Lifelink"],
    );
    push_simple(
        &mut data,
        "Baneslayer Angel",
        Some("{3}{W}{W}"),
        "Creature \u{2014} Angel",
        "Flying, first strike, lifelink",
        &["W"],
        Some(("5", "5")),
        &["Flying", "First strike", "Lifelink"],
    );
    push_simple(
        &mut data,
        "Baleful Strix",
        Some("{U}{B}"),
        "Artifact Creature \u{2014} Bird",
        "Flying, deathtouch\nWhen Baleful Strix enters, draw a card.",
        &["U", "B"],
        Some(("1", "1")),
        &["Flying", "Deathtouch"],
    );
    push_simple(
        &mut data,
        "Questing Beast",
        Some("{2}{G}{G}"),
        "Legendary Creature \u{2014} Beast",
        "Vigilance, deathtouch, haste",
        &["G"],
        Some(("4", "4")),
        &["Vigilance", "Deathtouch", "Haste"],
    );
    push_simple(
        &mut data,
        "Goblin Guide",
        Some("{R}"),
        "Creature \u{2014} Goblin Scout",
        "Haste",
        &["R"],
        Some(("2", "2")),
        &["Haste"],
    );
    push_simple(
        &mut data,
        "Thragtusk",
        Some("{4}{G}"),
        "Creature \u{2014} Beast",
        "When Thragtusk enters, you gain 5 life.\nWhen Thragtusk leaves the battlefield, create a 3/3 green Beast creature token.",
        &["G"],
        Some(("5", "3")),
        &[],
    );

    // 80..=83: Modal spells (4)
    push_simple(
        &mut data,
        "Cryptic Command",
        Some("{1}{U}{U}{U}"),
        "Instant",
        "Choose two \u{2014}\n\u{2022} Counter target spell.\n\u{2022} Return target permanent to its owner's hand.\n\u{2022} Tap all creatures your opponents control.\n\u{2022} Draw a card.",
        &["U"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Kolaghan's Command",
        Some("{1}{B}{R}"),
        "Instant",
        "Choose two \u{2014}\n\u{2022} Return target creature card from your graveyard to your hand.\n\u{2022} Target player discards a card.\n\u{2022} Destroy target artifact.\n\u{2022} Kolaghan's Command deals 2 damage to any target.",
        &["B", "R"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Boros Charm",
        Some("{R}{W}"),
        "Instant",
        "Choose one \u{2014}\n\u{2022} Boros Charm deals 4 damage to target player or planeswalker.\n\u{2022} Permanents you control gain indestructible until end of turn.\n\u{2022} Target creature gains double strike until end of turn.",
        &["R", "W"],
        None,
        &[],
    );
    push_simple(
        &mut data,
        "Abrade",
        Some("{1}{R}"),
        "Instant",
        "Choose one \u{2014}\n\u{2022} Abrade deals 3 damage to target creature.\n\u{2022} Destroy target artifact or enchantment.",
        &["R"],
        None,
        &[],
    );

    // 84..=85: Split / Fuse (2)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Wear // Tear",
            layout: "fuse",
            color_identity: &["R", "W"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Wear"),
                    mana_cost: Some("{1}{R}"),
                    type_line: "Instant",
                    text: "Destroy target artifact.\nFuse",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &["Fuse"],
                },
                ArchetypeFace {
                    face_name: Some("Tear"),
                    mana_cost: Some("{W}"),
                    type_line: "Instant",
                    text: "Destroy target enchantment.\nFuse",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &["Fuse"],
                },
            ],
        },
    );
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Beck // Call",
            layout: "fuse",
            color_identity: &["G", "U", "W"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Beck"),
                    mana_cost: Some("{G}{U}"),
                    type_line: "Sorcery",
                    text: "Whenever a creature enters this turn, you may draw a card.\nFuse",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &["Fuse"],
                },
                ArchetypeFace {
                    face_name: Some("Call"),
                    mana_cost: Some("{4}{W}{U}"),
                    type_line: "Sorcery",
                    text: "Create four 1/1 white Bird creature tokens with flying.\nFuse",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &["Fuse"],
                },
            ],
        },
    );

    // 86..=87: Rooms (2)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Dazzling Theater // Prop Room",
            layout: "room",
            color_identity: &["W"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Dazzling Theater"),
                    mana_cost: Some("{3}{W}"),
                    type_line: "Enchantment \u{2014} Room",
                    text: "Creature spells you cast have convoke.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
                ArchetypeFace {
                    face_name: Some("Prop Room"),
                    mana_cost: Some("{2}{W}"),
                    type_line: "Enchantment \u{2014} Room",
                    text: "Untap creatures you control during each other player's untap step.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
            ],
        },
    );
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Roaring Furnace // Steaming Sauna",
            layout: "room",
            color_identity: &["R", "U"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Roaring Furnace"),
                    mana_cost: Some("{1}{R}"),
                    type_line: "Enchantment \u{2014} Room",
                    text: "When you unlock this door, deal damage equal to the number of cards in your hand to target creature an opponent controls.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
                ArchetypeFace {
                    face_name: Some("Steaming Sauna"),
                    mana_cost: Some("{3}{U}{U}"),
                    type_line: "Enchantment \u{2014} Room",
                    text: "At the beginning of your end step, draw a card.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
            ],
        },
    );

    // 88..=89: Sagas (2)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Fable of the Mirror-Breaker // Reflection of Kiki-Jiki",
            layout: "saga",
            color_identity: &["R"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Fable of the Mirror-Breaker"),
                    mana_cost: Some("{2}{R}"),
                    type_line: "Enchantment \u{2014} Saga",
                    text: "I \u{2014} Create a 2/2 red Goblin Shaman creature token.\nII \u{2014} You may discard up to two cards. If you do, draw that many cards.\nIII \u{2014} Exile this Saga, then return it to the battlefield transformed under your control.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &["Transform"],
                },
                ArchetypeFace {
                    face_name: Some("Reflection of Kiki-Jiki"),
                    mana_cost: None,
                    type_line: "Enchantment Creature \u{2014} Goblin Shaman",
                    text: "{1}, {T}: Create a token that's a copy of another target nonlegendary creature you control.",
                    power: Some("2"),
                    toughness: Some("2"),
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
            ],
        },
    );
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "The Eldest Reborn",
            layout: "saga",
            color_identity: &["B"],
            faces: &[ArchetypeFace {
                face_name: None,
                mana_cost: Some("{4}{B}"),
                type_line: "Enchantment \u{2014} Saga",
                text: "I \u{2014} Each opponent sacrifices a creature or planeswalker.\nII \u{2014} Each opponent discards a card.\nIII \u{2014} Put target creature or planeswalker card from a graveyard onto the battlefield under your control.",
                power: None,
                toughness: None,
                loyalty: None,
                defense: None,
                keywords: &[],
            }],
        },
    );

    // 90..=91: Adventures (2)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Brazen Borrower // Petty Theft",
            layout: "adventure",
            color_identity: &["U"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Brazen Borrower"),
                    mana_cost: Some("{1}{U}{U}"),
                    type_line: "Creature \u{2014} Faerie Rogue",
                    text: "Flash, flying",
                    power: Some("3"),
                    toughness: Some("1"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Flash", "Flying"],
                },
                ArchetypeFace {
                    face_name: Some("Petty Theft"),
                    mana_cost: Some("{1}{U}"),
                    type_line: "Instant \u{2014} Adventure",
                    text: "Return target nonland permanent an opponent controls to its owner's hand.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
            ],
        },
    );
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Murderous Rider // Swift End",
            layout: "adventure",
            color_identity: &["B"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Murderous Rider"),
                    mana_cost: Some("{1}{B}{B}"),
                    type_line: "Creature \u{2014} Zombie Knight",
                    text: "Lifelink",
                    power: Some("2"),
                    toughness: Some("3"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Lifelink"],
                },
                ArchetypeFace {
                    face_name: Some("Swift End"),
                    mana_cost: Some("{1}{B}{B}"),
                    type_line: "Instant \u{2014} Adventure",
                    text: "Destroy target creature or planeswalker. You lose 2 life.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: None,
                    keywords: &[],
                },
            ],
        },
    );

    // 92: Battle (1)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Invasion of Zendikar // Awakened Skyclave",
            layout: "battle",
            color_identity: &["G"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Invasion of Zendikar"),
                    mana_cost: Some("{3}{G}"),
                    type_line: "Battle \u{2014} Siege",
                    text: "When Invasion of Zendikar enters, search your library for up to two basic land cards, put them onto the battlefield tapped, then shuffle.",
                    power: None,
                    toughness: None,
                    loyalty: None,
                    defense: Some("3"),
                    keywords: &[],
                },
                ArchetypeFace {
                    face_name: Some("Awakened Skyclave"),
                    mana_cost: None,
                    type_line: "Creature \u{2014} Elemental",
                    text: "Vigilance, haste\n{T}: Add one mana of any color.",
                    power: Some("4"),
                    toughness: Some("4"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Vigilance", "Haste"],
                },
            ],
        },
    );

    // 93..=94: Planeswalkers (2)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Liliana of the Veil",
            layout: "planeswalker",
            color_identity: &["B"],
            faces: &[ArchetypeFace {
                face_name: None,
                mana_cost: Some("{1}{B}{B}"),
                type_line: "Legendary Planeswalker \u{2014} Liliana",
                text: "+1: Each player discards a card.\n\u{2212}2: Target player sacrifices a creature.\n\u{2212}6: Separate all permanents target player controls into two piles.",
                power: None,
                toughness: None,
                loyalty: Some("3"),
                defense: None,
                keywords: &[],
            }],
        },
    );
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Teferi, Time Raveler",
            layout: "planeswalker",
            color_identity: &["W", "U"],
            faces: &[ArchetypeFace {
                face_name: None,
                mana_cost: Some("{1}{W}{U}"),
                type_line: "Legendary Planeswalker \u{2014} Teferi",
                text: "Each opponent can cast spells only any time they could cast a sorcery.\n+1: Until your next turn, you may cast sorcery spells as though they had flash.\n\u{2212}3: Return up to one target artifact, creature, or enchantment to its owner's hand. Draw a card.",
                power: None,
                toughness: None,
                loyalty: Some("4"),
                defense: None,
                keywords: &[],
            }],
        },
    );

    // 95..=97: Morph / Disguise / Cloak (3)
    push_simple(
        &mut data,
        "Den Protector",
        Some("{1}{G}"),
        "Creature \u{2014} Human Warrior",
        "Megamorph {1}{G}\nWhen Den Protector is turned face up, return target card from your graveyard to your hand.",
        &["G"],
        Some(("2", "1")),
        &["Megamorph"],
    );
    push_simple(
        &mut data,
        "Pyrotechnic Performer",
        Some("{1}{R}"),
        "Creature \u{2014} Lizard Assassin",
        "Disguise {R}\nWhenever this creature or another creature you control is turned face up, it deals damage equal to its power to each opponent.",
        &["R"],
        Some(("3", "2")),
        &["Disguise"],
    );
    push_simple(
        &mut data,
        "Cryptic Coat",
        Some("{2}{U}"),
        "Artifact \u{2014} Equipment",
        "When Cryptic Coat enters, cloak the top card of your library, then attach Cryptic Coat to it.\nEquipped creature gets +1/+0 and can't be blocked.",
        &["U"],
        None,
        &["Cloak"],
    );

    // 98..=99: Day / Night (2)
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Brutal Cathar // Moonrage Brute",
            layout: "transform",
            color_identity: &["W", "R"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Brutal Cathar"),
                    mana_cost: Some("{2}{W}"),
                    type_line: "Creature \u{2014} Human Soldier Werewolf",
                    text: "Daybound\nWhen Brutal Cathar enters or transforms into Brutal Cathar, exile target creature an opponent controls until this creature leaves the battlefield.",
                    power: Some("2"),
                    toughness: Some("2"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Daybound"],
                },
                ArchetypeFace {
                    face_name: Some("Moonrage Brute"),
                    mana_cost: None,
                    type_line: "Creature \u{2014} Werewolf",
                    text: "Nightbound\nFirst strike, ward {3 life}",
                    power: Some("3"),
                    toughness: Some("3"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Nightbound", "First strike", "Ward"],
                },
            ],
        },
    );
    insert_archetype(
        &mut data,
        &ArchetypeCard {
            name: "Tovolar, Dire Overlord // Tovolar, the Midnight Scourge",
            layout: "transform",
            color_identity: &["R", "G"],
            faces: &[
                ArchetypeFace {
                    face_name: Some("Tovolar, Dire Overlord"),
                    mana_cost: Some("{1}{R}{G}"),
                    type_line: "Legendary Creature \u{2014} Human Werewolf",
                    text: "Daybound\nAt the beginning of your upkeep, if you control three or more Wolves and/or Werewolves, it becomes night.",
                    power: Some("3"),
                    toughness: Some("3"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Daybound"],
                },
                ArchetypeFace {
                    face_name: Some("Tovolar, the Midnight Scourge"),
                    mana_cost: None,
                    type_line: "Legendary Creature \u{2014} Werewolf",
                    text: "Nightbound\n{X}{R}{G}: Target Wolf or Werewolf you control gets +X/+0 and gains trample until end of turn.",
                    power: Some("4"),
                    toughness: Some("4"),
                    loyalty: None,
                    defense: None,
                    keywords: &["Nightbound"],
                },
            ],
        },
    );

    // 100: Phasing (1)
    push_simple(
        &mut data,
        "Vanishing",
        Some("{U}"),
        "Enchantment \u{2014} Aura",
        "Enchant creature\n{U}{U}: Enchanted creature phases out.",
        &["U"],
        None,
        &["Phasing"],
    );

    debug_assert_eq!(
        data.len(),
        100,
        "archetype corpus must contain exactly 100 unique cards"
    );

    let doc = AtomicCardsDoc {
        meta: Some(serde_json::json!({
            "version": "5.2.2",
            "corpus": "archetype_100",
            "cardCount": data.len(),
        })),
        data,
    };

    serde_json::to_string(&doc)
        .expect("serializing built-in 100-card AtomicCards corpus cannot fail")
}

/// Generates a deterministic synthetic [`NormalizedSetImport`] with exactly `count` cards
/// spanning auto-complete staples, partial-assist multi-clause spells, and manual-swarm
/// edge-case cards for throughput, batching, and sharding stress tests.
#[must_use]
pub fn generate_synthetic_scale_corpus(count: usize) -> NormalizedSetImport {
    const COLORS: [&str; 5] = ["W", "U", "B", "R", "G"];
    const EVERGREEN_PAIRS: [&str; 5] = [
        "Flying, vigilance",
        "Deathtouch, lifelink",
        "First strike, haste",
        "Trample, reach",
        "Hexproof, menace",
    ];

    let mut cards = Vec::with_capacity(count);
    for idx in 0..count {
        let ordinal = idx + 1;
        let color = COLORS[idx % COLORS.len()];
        let bucket = idx % 10;

        let (name, layout, mana_cost, type_line, oracle_text, power, toughness, keywords) =
            match bucket {
                0 => (
                    format!("Synthetic Bolt {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{{color}}}")),
                    "Instant".to_owned(),
                    "Deal 3 damage to any target.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                1 => (
                    format!("Synthetic Counter {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{1}}{{{color}}}")),
                    "Instant".to_owned(),
                    "Counter target spell.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                2 => (
                    format!("Synthetic Ramp {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{1}}{{{color}}}")),
                    "Sorcery".to_owned(),
                    "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                3 => (
                    format!("Synthetic Cantrip {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{{color}}}")),
                    "Sorcery".to_owned(),
                    "Draw two cards.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                4 => (
                    format!("Synthetic Wipe {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{2}}{{{color}}}{{{color}}}")),
                    "Sorcery".to_owned(),
                    "Destroy all creatures. They can't be regenerated.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                5 => {
                    let kw_line = EVERGREEN_PAIRS[idx % EVERGREEN_PAIRS.len()];
                    let kws = kw_line
                        .split(',')
                        .map(|s| s.trim().to_owned())
                        .collect::<Vec<_>>();
                    (
                        format!("Synthetic Striker {ordinal:05}"),
                        CardLayout::Normal,
                        Some(format!("{{2}}{{{color}}}")),
                        "Creature \u{2014} Construct".to_owned(),
                        kw_line.to_owned(),
                        Some("3".to_owned()),
                        Some("3".to_owned()),
                        kws,
                    )
                }
                6 => (
                    format!("Synthetic Command {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{2}}{{{color}}}")),
                    "Instant".to_owned(),
                    "Draw a card.\nIf an effect would create one or more tokens under your control, it creates twice that many instead.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                7 => (
                    format!("Synthetic Token Burst {ordinal:05}"),
                    CardLayout::Normal,
                    Some(format!("{{1}}{{{color}}}")),
                    "Sorcery".to_owned(),
                    "Create two 1/1 white Soldier creature tokens.\nYou gain 2 life.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                8 => (
                    format!("Synthetic Layer Relic {ordinal:05}"),
                    CardLayout::Saga,
                    Some(format!("{{3}}{{{color}}}")),
                    "Enchantment \u{2014} Saga".to_owned(),
                    "All creatures lose all abilities and have base power and toughness 1/1.\nAs long as this is untapped, each spell that would cost less than three mana to cast costs three mana to cast.".to_owned(),
                    None,
                    None,
                    Vec::new(),
                ),
                _ => (
                    format!("Synthetic Paradox {ordinal:05}"),
                    CardLayout::TransformDfc,
                    Some(format!("{{1}}{{{color}}}{{{color}}}")),
                    "Sorcery".to_owned(),
                    "Players play a Magic subgame, using their libraries as their decks. Each player who doesn't win the subgame loses half their life, rounded up.".to_owned(),
                    None,
                    None,
                    vec!["Transform".to_owned()],
                ),
            };

        let color_identity = vec![color.to_owned()];
        let face = RawImportFace {
            name: name.clone(),
            mana_cost,
            type_line,
            oracle_text,
            power,
            toughness,
            loyalty: None,
            defense: None,
            keywords: keywords.clone(),
            color_identity: color_identity.clone(),
        };

        cards.push(RawImportCard {
            name,
            set_code: "SYN".to_owned(),
            collector_number: ordinal.to_string(),
            layout,
            color_identity,
            keywords,
            faces: vec![face],
        });
    }

    NormalizedSetImport {
        set_code: "SYN".to_owned(),
        set_name: format!("Synthetic Scale Corpus ({count})"),
        source_format: ImportFormat::MtgJsonAtomic,
        cards,
    }
}
