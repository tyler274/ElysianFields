//! Double-Faced Transform Commanders (`001a`–`004b`), Planeswalker Commanders
//! (`005`–`007`), Iconic Lore Sagas (`008`–`011`), and Modal Commands & Spells
//! (`012`–`015`) for the `EFX` expansion.

use ef_design_workbench::{AbilitySpec, CardBlueprint, CardSupertype, CardType};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{Color, CommanderLegality, ManaSymbol};

use crate::builders::{CardSeed, id_of, mana, mana_symbols};

/// Returns the 19 flagship blueprints (`001a`–`004b` DFC pairs, `005`–`007`
/// Planeswalker Commanders, `008`–`011` Lore Sagas, `012`–`015` Modal Commands).
pub(crate) fn flagship_cards() -> Vec<CardBlueprint> {
    vec![
        // ---- Double-Faced Transform Commanders (4 pairs = 8 blueprints) ----
        CardSeed {
            num: "001a",
            id: "efx-001a",
            name: "Stelle, Galactic Trailblazer",
            mana_cost: mana(1, &[Color::Green, Color::White]),
            color_identity: id_of(&[Color::Green, Color::White]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Trailblazer"],
            rarity: CardRarity::Mythic,
            stats: Some((2, 3)),
            loyalty: None,
            keywords: &["Vigilance"],
            abilities: vec![
                AbilitySpec::Etb {
                    summary: "Scry 2 and draw a card if you control a nonbasic land.".to_owned(),
                    effect_tags: vec!["scry".to_owned(), "draw".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "At the beginning of your end step, if you control four or more permanent types".to_owned(),
                    summary: "Transform Stelle, Galactic Trailblazer into Stelle, Harmony Resonant.".to_owned(),
                    effect_tags: vec!["transform".to_owned(), "dfc".to_owned()],
                },
            ],
            rules_text: "Vigilance. When Stelle enters, scry 2, then draw a card if you control a nonbasic land. At the beginning of your end step, if you control four or more permanent types, transform Stelle into Stelle, Harmony Resonant. (Front face of Stelle, Galactic Trailblazer // Stelle, Harmony Resonant.)"
                .to_owned(),
            flavor_text: "Rules are made to be broken—right after we see which ones stop us from reaching the station."
                .to_owned(),
            art_prompt: "Trailblazer holding a silver bat atop an Astral Express platform with golden harmonic threads unfurling behind her."
                .to_owned(),
            vfx_cue: Some("vfx:efx:stelle_trailblazer_front"),
            path: Some(PathIdentity::Harmony),
            element: Some(ElementalType::Physical),
            commander: CommanderLegality::Single,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "001b",
            id: "efx-001b",
            name: "Stelle, Harmony Resonant",
            mana_cost: mana(1, &[Color::Green, Color::White]),
            color_identity: id_of(&[Color::Green, Color::White]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Trailblazer", "Bard"],
            rarity: CardRarity::Mythic,
            stats: Some((3, 4)),
            loyalty: None,
            keywords: &["Vigilance"],
            abilities: vec![
                AbilitySpec::Static {
                    summary: "Other creatures you control get +1/+1 and have vigilance.".to_owned(),
                    layer_hint: Some(7),
                },
                AbilitySpec::Triggered {
                    trigger: "Whenever you cast your second spell each turn".to_owned(),
                    summary: "Create a 1/1 Clockie Construct token and deal 2 damage split via break counters.".to_owned(),
                    effect_tags: vec!["token".to_owned(), "harmony".to_owned()],
                },
            ],
            rules_text: "Vigilance. Other creatures you control get +1/+1 and have vigilance. Whenever you cast your second spell each turn, create a 1/1 white Construct creature token and put a +1/+1 counter on each creature you control with vigilance. (Back face of Stelle, Galactic Trailblazer // Stelle, Harmony Resonant.)"
                .to_owned(),
            flavor_text: "She raises the feathered hat, and the whole brass band answers on beat."
                .to_owned(),
            art_prompt: "Trailblazer in golden Penacony harmony fedora directing a radiant chorus of spectral brass instruments."
                .to_owned(),
            vfx_cue: Some("vfx:efx:stelle_harmony_transform"),
            path: Some(PathIdentity::Harmony),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "002a",
            id: "efx-002a",
            name: "Firefly, Dreamscape Stowaway",
            mana_cost: mana(0, &[Color::Red, Color::White, Color::Black]),
            color_identity: id_of(&[Color::Red, Color::White, Color::Black]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Scout"],
            rarity: CardRarity::Mythic,
            stats: Some((2, 3)),
            loyalty: None,
            keywords: &["Lifelink"],
            abilities: vec![
                AbilitySpec::Etb {
                    summary: "Create a tapped Treasure token representing stolen Oak Cake funds.".to_owned(),
                    effect_tags: vec!["treasure".to_owned(), "ramp".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "{R}{W}{B}".to_owned(),
                    summary: "Ignite Complete Combustion and transform Firefly into SAM, Scorched Earth Armor.".to_owned(),
                    effect_tags: vec!["transform".to_owned(), "dfc".to_owned(), "superbreak".to_owned()],
                },
            ],
            rules_text: "Lifelink. When Firefly enters, create a Treasure token. {R}{W}{B}: Activate only as a sorcery or during your declare attackers step. Transform Firefly, Dreamscape Stowaway into SAM, Scorched Earth Armor. (Front face of Firefly, Dreamscape Stowaway // SAM, Scorched Earth Armor.)"
                .to_owned(),
            flavor_text: "For one quiet evening in the Golden Hour, she wanted only to watch the fireworks."
                .to_owned(),
            art_prompt: "Young woman in silver-green jacket leaning over a neon balcony above Penacony's golden skyline."
                .to_owned(),
            vfx_cue: Some("vfx:efx:firefly_stowaway_front"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::Single,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "002b",
            id: "efx-002b",
            name: "SAM, Scorched Earth Armor",
            mana_cost: mana(0, &[Color::Red, Color::White, Color::Black]),
            color_identity: id_of(&[Color::Red, Color::White, Color::Black]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Artifact, CardType::Creature],
            subtypes: &["Knight", "Armor"],
            rarity: CardRarity::Mythic,
            stats: Some((4, 4)),
            loyalty: None,
            keywords: &["Flying", "Haste"],
            abilities: vec![
                AbilitySpec::Triggered {
                    trigger: "Whenever SAM attacks".to_owned(),
                    summary: "Deal 2 Superbreak damage to each opponent and each defending planeswalker.".to_owned(),
                    effect_tags: vec!["burn".to_owned(), "superbreak".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "At the beginning of your end step, if you dealt 6 or more combat damage this turn".to_owned(),
                    summary: "Untap SAM and gain 3 life; otherwise transform it back if it has no ember counters.".to_owned(),
                    effect_tags: vec!["superbreak".to_owned(), "lifegain".to_owned()],
                },
            ],
            rules_text: "Flying, haste. Whenever SAM attacks, it deals 2 damage to each opponent and each planeswalker they control. At the beginning of your end step, draw a card if an opponent lost 4 or more life this turn. (Back face of Firefly, Dreamscape Stowaway // SAM, Scorched Earth Armor.)"
                .to_owned(),
            flavor_text: "Executing scorched-earth operation. Leave nothing behind but embers and dawn."
                .to_owned(),
            art_prompt: "Colossal white-and-emerald mech knight descending in a pillar of searing crimson-gold flame."
                .to_owned(),
            vfx_cue: Some("vfx:efx:sam_scorched_earth_transform"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "003a",
            id: "efx-003a",
            name: "Dan Heng, Quiet Archivist",
            mana_cost: mana(1, &[Color::Green, Color::Blue]),
            color_identity: id_of(&[Color::Green, Color::Blue]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Scout"],
            rarity: CardRarity::Mythic,
            stats: Some((2, 4)),
            loyalty: None,
            keywords: &["Reach"],
            abilities: vec![
                AbilitySpec::Triggered {
                    trigger: "Whenever you draw your second card each turn".to_owned(),
                    summary: "Put a tide counter on Dan Heng, then transform him if he has two or more tide counters.".to_owned(),
                    effect_tags: vec!["transform".to_owned(), "dfc".to_owned(), "draw".to_owned()],
                },
            ],
            rules_text: "Reach. Whenever you draw your second card each turn, put a tide counter on Dan Heng, Quiet Archivist. If he has two or more tide counters, transform him into Imbibitor Lunae, Azure Sovereign. (Front face of Dan Heng, Quiet Archivist // Imbibitor Lunae, Azure Sovereign.)"
                .to_owned(),
            flavor_text: "He kept the spear leaning beside the bookshelves, hoping the ink would outweigh the sea."
                .to_owned(),
            art_prompt: "Spear-wielding archivist amidst drifting cyan star-charts inside a quiet train library."
                .to_owned(),
            vfx_cue: Some("vfx:efx:dan_heng_archivist_front"),
            path: Some(PathIdentity::Hunt),
            element: Some(ElementalType::Wind),
            commander: CommanderLegality::Single,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "003b",
            id: "efx-003b",
            name: "Imbibitor Lunae, Azure Sovereign",
            mana_cost: mana(1, &[Color::Green, Color::Blue]),
            color_identity: id_of(&[Color::Green, Color::Blue]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Dragon", "Noble"],
            rarity: CardRarity::Mythic,
            stats: Some((4, 5)),
            loyalty: None,
            keywords: &["Flying", "Trample"],
            abilities: vec![
                AbilitySpec::Activated {
                    cost: "{1}{G}{U}".to_owned(),
                    summary: "Spend up to three additional mana to fire a cascading water-dragon burst.".to_owned(),
                    effect_tags: vec!["pump".to_owned(), "draw".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Whenever Imbibitor Lunae attacks".to_owned(),
                    summary: "Scry 2 and tap up to one target creature defending player controls.".to_owned(),
                    effect_tags: vec!["tempo".to_owned(), "scry".to_owned()],
                },
            ],
            rules_text: "Flying, trample. Whenever Imbibitor Lunae attacks, scry 2 and tap up to one target creature defending player controls. {1}{G}{U}: Imbibitor Lunae gets +2/+2 until end of turn. (Back face of Dan Heng, Quiet Archivist // Imbibitor Lunae, Azure Sovereign.)"
                .to_owned(),
            flavor_text: "The deep remembers the vow even when the mortal chooses a new road."
                .to_owned(),
            art_prompt: "Horned Vidyadhara sovereign suspended over parted emerald seas ringed by coiled jade water dragons."
                .to_owned(),
            vfx_cue: Some("vfx:efx:imbibitor_lunae_transform"),
            path: Some(PathIdentity::Destruction),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 2,
        }
        .build(),
        CardSeed {
            num: "004a",
            id: "efx-004a",
            name: "March 7th, Six-Phased Scout",
            mana_cost: mana(1, &[Color::White, Color::Blue]),
            color_identity: id_of(&[Color::White, Color::Blue]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Archer"],
            rarity: CardRarity::Mythic,
            stats: Some((2, 3)),
            loyalty: None,
            keywords: &["Vigilance"],
            abilities: vec![
                AbilitySpec::Etb {
                    summary: "Create a Shield counter on target creature you control and investigate.".to_owned(),
                    effect_tags: vec!["shield".to_owned(), "clue".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "{2}{W}{U}".to_owned(),
                    summary: "Draw a card and transform March 7th into March 7th, Swordmaster Prodigy.".to_owned(),
                    effect_tags: vec!["transform".to_owned(), "dfc".to_owned()],
                },
            ],
            rules_text: "Vigilance. When March 7th enters, put a shield counter on target creature you control. {2}{W}{U}: Draw a card, then transform March 7th, Six-Phased Scout into March 7th, Swordmaster Prodigy. (Front face of March 7th, Six-Phased Scout // March 7th, Swordmaster Prodigy.)"
                .to_owned(),
            flavor_text: "One quick snapshot for the album—okay, two, because the ice shards caught the light!"
                .to_owned(),
            art_prompt: "Cheerful archer drawing a crystalline six-phased ice bow surrounded by drifting Polaroid frames."
                .to_owned(),
            vfx_cue: Some("vfx:efx:march_scout_front"),
            path: Some(PathIdentity::Preservation),
            element: Some(ElementalType::Ice),
            commander: CommanderLegality::Single,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "004b",
            id: "efx-004b",
            name: "March 7th, Swordmaster Prodigy",
            mana_cost: mana(1, &[Color::White, Color::Blue]),
            color_identity: id_of(&[Color::White, Color::Blue]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Creature],
            subtypes: &["Human", "Warrior"],
            rarity: CardRarity::Mythic,
            stats: Some((3, 4)),
            loyalty: None,
            keywords: &["Double Strike"],
            abilities: vec![
                AbilitySpec::Etb {
                    summary: "Choose a Shifu creature you control; whenever it attacks, March 7th gains +1/+0 until end of turn.".to_owned(),
                    effect_tags: vec!["mentor".to_owned(), "aggro".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Whenever March 7th deals combat damage to a player".to_owned(),
                    summary: "Tap up to one creature that player controls and scry 1.".to_owned(),
                    effect_tags: vec!["tempo".to_owned(), "scry".to_owned()],
                },
            ],
            rules_text: "Double strike. Whenever another creature you control with the greatest power attacks, March 7th gets +1/+0 until end of turn. Whenever March 7th deals combat damage to a player, scry 1. (Back face of March 7th, Six-Phased Scout // March 7th, Swordmaster Prodigy.)"
                .to_owned(),
            flavor_text: "Two blades, six lessons, and zero intention of letting the duel end before dessert."
                .to_owned(),
            art_prompt: "Twin-blade swordmistress leaping between plum blossoms and crystalline frost arcs in Xianzhou robes."
                .to_owned(),
            vfx_cue: Some("vfx:efx:march_swordmaster_transform"),
            path: Some(PathIdentity::Hunt),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 2,
        }
        .build(),
        // ---- Planeswalker Commanders (3 cards = 005..=007) ----
        CardSeed {
            num: "005",
            id: "efx-005",
            name: "Welt Yang, Sovereign of Black Holes",
            mana_cost: mana(2, &[Color::Blue, Color::Black]),
            color_identity: id_of(&[Color::Blue, Color::Black]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Planeswalker],
            subtypes: &["Welt"],
            rarity: CardRarity::Mythic,
            stats: None,
            loyalty: Some(4),
            keywords: &[],
            abilities: vec![
                AbilitySpec::Activated {
                    cost: "+1".to_owned(),
                    summary: "Put a stun counter on up to one target creature and draw a card if it was tapped.".to_owned(),
                    effect_tags: vec!["control".to_owned(), "stun".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "-2".to_owned(),
                    summary: "Return target nonland permanent to its owner's hand; that player mills two cards.".to_owned(),
                    effect_tags: vec!["bounce".to_owned(), "mill".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "-7".to_owned(),
                    summary: "You get an emblem: Creatures opponents control enter tapped and lose haste.".to_owned(),
                    effect_tags: vec!["emblem".to_owned(), "lock".to_owned()],
                },
            ],
            rules_text: "+1: Put a stun counter on up to one target creature. If it was already tapped, draw a card. -2: Return target nonland permanent to its owner's hand. Its controller mills two cards. -7: You get an emblem with \"Creatures your opponents control enter tapped.\" Welt Yang, Sovereign of Black Holes can be your commander."
                .to_owned(),
            flavor_text: "Survive or be destroyed. There is no other choice when gravity closes its fist."
                .to_owned(),
            art_prompt: "Bespectacled sovereign raising an obsidian cane as a miniature ringed singularity warps the surrounding starfield."
                .to_owned(),
            vfx_cue: Some("vfx:efx:welt_black_hole_ult"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::Single,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "006",
            id: "efx-006",
            name: "Kafka, Thread of Elio's Script",
            mana_cost: mana(1, &[Color::Blue, Color::Black, Color::Red]),
            color_identity: id_of(&[Color::Blue, Color::Black, Color::Red]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Planeswalker],
            subtypes: &["Kafka"],
            rarity: CardRarity::Mythic,
            stats: None,
            loyalty: Some(4),
            keywords: &[],
            abilities: vec![
                AbilitySpec::Activated {
                    cost: "+1".to_owned(),
                    summary: "Surveil 2, then up to one target creature an opponent controls is goaded until your next turn.".to_owned(),
                    effect_tags: vec!["surveil".to_owned(), "goad".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "-2".to_owned(),
                    summary: "Deal 2 damage to each opponent. Whenever you cast an instant or sorcery this turn, copy it if it targets a single creature.".to_owned(),
                    effect_tags: vec!["burn".to_owned(), "copy".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "-7".to_owned(),
                    summary: "You get an emblem: Whenever you cast your first instant or sorcery each turn, copy it and choose new targets.".to_owned(),
                    effect_tags: vec!["emblem".to_owned(), "spellslinger".to_owned()],
                },
            ],
            rules_text: "+1: Surveil 2. Goad up to one target creature an opponent controls. -2: Kafka deals 2 damage to each opponent. Copy the next instant or sorcery spell you cast this turn if it has a single target. -7: You get an emblem with \"Whenever you cast your first instant or sorcery spell each turn, copy it.\" Kafka, Thread of Elio's Script can be your commander."
                .to_owned(),
            flavor_text: "Listen carefully. Every note in this concerto was written before we met."
                .to_owned(),
            art_prompt: "Poised puppeteer amid cascading crimson-and-violet spiderweb filaments under an eclipse sky."
                .to_owned(),
            vfx_cue: Some("vfx:efx:kafka_spirit_whisper_ult"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Lightning),
            commander: CommanderLegality::Single,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "007",
            id: "efx-007",
            name: "Aventurine, All or Nothing",
            mana_cost: mana(1, &[Color::White, Color::Black]),
            color_identity: id_of(&[Color::White, Color::Black]),
            supertypes: &[CardSupertype::Legendary],
            card_types: &[CardType::Planeswalker],
            subtypes: &["Aventurine"],
            rarity: CardRarity::Mythic,
            stats: None,
            loyalty: Some(4),
            keywords: &[],
            abilities: vec![
                AbilitySpec::Activated {
                    cost: "+1".to_owned(),
                    summary: "Create a Treasure token and put a shield counter on up to one creature you control.".to_owned(),
                    effect_tags: vec!["treasure".to_owned(), "shield".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "-2".to_owned(),
                    summary: "Draw two cards and lose 2 life; each opponent may draw a card if they give you a Treasure.".to_owned(),
                    effect_tags: vec!["draw".to_owned(), "politics".to_owned()],
                },
                AbilitySpec::Activated {
                    cost: "-6".to_owned(),
                    summary: "You get an emblem: Sacrifice three Treasures to deal 6 damage to any target and draw a card.".to_owned(),
                    effect_tags: vec!["emblem".to_owned(), "payoff".to_owned()],
                },
            ],
            rules_text: "+1: Create a Treasure token. Put a shield counter on up to one target creature you control. -2: You draw two cards and lose 2 life. -6: You get an emblem with \"Sacrifice three Treasures: This emblem deals 6 damage to any target and you draw a card.\" Aventurine, All or Nothing can be your commander."
                .to_owned(),
            flavor_text: "I never leave the table while the house still thinks it owns the dice."
                .to_owned(),
            art_prompt: "Smiling strategist tossing three obsidian-and-gold dice through a hail of luminous emerald casino chips."
                .to_owned(),
            vfx_cue: Some("vfx:efx:aventurine_all_in_ult"),
            path: Some(PathIdentity::Preservation),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::Single,
            min_book: 3,
        }
        .build(),
        // ---- Iconic Lore Sagas (4 cards = 008..=011) ----
        CardSeed {
            num: "008",
            id: "efx-008",
            name: "The Fall of Eternal Belobog",
            mana_cost: mana(2, &[Color::White, Color::Blue]),
            color_identity: id_of(&[Color::White, Color::Blue]),
            supertypes: &[],
            card_types: &[CardType::Enchantment, CardType::Saga],
            subtypes: &["Saga"],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Triggered {
                    trigger: "Chapter I".to_owned(),
                    summary: "Tap up to two target creatures opponents control and put stun counters on them.".to_owned(),
                    effect_tags: vec!["stun".to_owned(), "saga".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter II".to_owned(),
                    summary: "Put a shield counter on each creature you control.".to_owned(),
                    effect_tags: vec!["shield".to_owned(), "saga".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter III".to_owned(),
                    summary: "Create a 4/4 white and blue Construct artifact creature token with vigilance.".to_owned(),
                    effect_tags: vec!["token".to_owned(), "saga".to_owned()],
                },
            ],
            rules_text: "I — Tap up to two target creatures and put a stun counter on each. II — Put a shield counter on each creature you control. III — Create a 4/4 white and blue Construct artifact creature token with vigilance."
                .to_owned(),
            flavor_text: "When the Eternal Freeze took the outer gates, the architects forged warmth out of memory and steel."
                .to_owned(),
            art_prompt: "Triptych stained-glass frieze showing Belobog's frost wall cracking around a radiant golden Engine of Creation."
                .to_owned(),
            vfx_cue: Some("vfx:efx:saga_belobog_frost"),
            path: Some(PathIdentity::Preservation),
            element: Some(ElementalType::Ice),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "009",
            id: "efx-009",
            name: "The Ambrosial Arbor Awakening",
            mana_cost: mana(2, &[Color::Black, Color::Green]),
            color_identity: id_of(&[Color::Black, Color::Green]),
            supertypes: &[],
            card_types: &[CardType::Enchantment, CardType::Saga],
            subtypes: &["Saga"],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Triggered {
                    trigger: "Chapter I".to_owned(),
                    summary: "Mill three cards, then return a creature or land card from your graveyard to your hand.".to_owned(),
                    effect_tags: vec!["graveyard".to_owned(), "saga".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter II".to_owned(),
                    summary: "Put two +1/+1 counters on up to one target creature and you gain 2 life.".to_owned(),
                    effect_tags: vec!["counters".to_owned(), "lifegain".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter III".to_owned(),
                    summary: "Create two 1/1 black and green Plant Saproling tokens with deathtouch.".to_owned(),
                    effect_tags: vec!["token".to_owned(), "saga".to_owned()],
                },
            ],
            rules_text: "I — Mill three cards, then return a creature or land card from your graveyard to your hand. II — Put two +1/+1 counters on target creature you control and you gain 2 life. III — Create two 1/1 black and green Saproling creature tokens with deathtouch."
                .to_owned(),
            flavor_text: "Its golden boughs promise eternity to every hand willing to lose its shape."
                .to_owned(),
            art_prompt: "Colossal luminous jade-and-amber tree bursting upward through classical Xianzhou stone courtyards."
                .to_owned(),
            vfx_cue: Some("vfx:efx:saga_arbor_bloom"),
            path: Some(PathIdentity::Abundance),
            element: Some(ElementalType::Wind),
            commander: CommanderLegality::NotEligible,
            min_book: 2,
        }
        .build(),
        CardSeed {
            num: "010",
            id: "efx-010",
            name: "The Watchmaker's Legacy",
            mana_cost: mana(2, &[Color::White, Color::Black]),
            color_identity: id_of(&[Color::White, Color::Black]),
            supertypes: &[],
            card_types: &[CardType::Enchantment, CardType::Saga],
            subtypes: &["Saga"],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Triggered {
                    trigger: "Chapter I".to_owned(),
                    summary: "Each player loses 1 life and you create a Treasure token.".to_owned(),
                    effect_tags: vec!["treasure".to_owned(), "drain".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter II".to_owned(),
                    summary: "Draw two cards and discard a card.".to_owned(),
                    effect_tags: vec!["draw".to_owned(), "saga".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter III".to_owned(),
                    summary: "Return target creature card with mana value 3 or less from your graveyard to the battlefield.".to_owned(),
                    effect_tags: vec!["reanimate".to_owned(), "saga".to_owned()],
                },
            ],
            rules_text: "I — Each opponent loses 1 life and you create a Treasure token. II — Draw two cards, then discard a card. III — Return target creature card with mana value 3 or less from your graveyard to the battlefield."
                .to_owned(),
            flavor_text: "People dream because they fear waking; the Trailblaze wakes because others still dream."
                .to_owned(),
            art_prompt: "Brass pocket watch opening over a golden dreamscape train station with silver compass needles spiraling outward."
                .to_owned(),
            vfx_cue: Some("vfx:efx:saga_watchmaker_chime"),
            path: Some(PathIdentity::Harmony),
            element: Some(ElementalType::Imaginary),
            commander: CommanderLegality::NotEligible,
            min_book: 3,
        }
        .build(),
        CardSeed {
            num: "011",
            id: "efx-011",
            name: "The Flame-Chase Prophecy",
            mana_cost: mana(2, &[Color::Red, Color::Green]),
            color_identity: id_of(&[Color::Red, Color::Green]),
            supertypes: &[],
            card_types: &[CardType::Enchantment, CardType::Saga],
            subtypes: &["Saga"],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![
                AbilitySpec::Triggered {
                    trigger: "Chapter I".to_owned(),
                    summary: "Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.".to_owned(),
                    effect_tags: vec!["ramp".to_owned(), "saga".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter II".to_owned(),
                    summary: "Creatures you control gain haste and +1/+0 until end of turn.".to_owned(),
                    effect_tags: vec!["aggro".to_owned(), "saga".to_owned()],
                },
                AbilitySpec::Triggered {
                    trigger: "Chapter III".to_owned(),
                    summary: "Exile the top two cards of your library; you may play them until the end of your next turn.".to_owned(),
                    effect_tags: vec!["impulse".to_owned(), "saga".to_owned()],
                },
            ],
            rules_text: "I — Search your library for a basic land card, put it onto the battlefield tapped, then shuffle. II — Creatures you control get +1/+0 and gain haste until end of turn. III — Exile the top two cards of your library. You may play them until the end of your next turn."
                .to_owned(),
            flavor_text: "Twelve coreflames named before the dusk fell, each burning brighter than its heir."
                .to_owned(),
            art_prompt: "Marble amphitheater frieze illuminated by twelve soaring crimson-gold braziers beneath an endless star ocean."
                .to_owned(),
            vfx_cue: Some("vfx:efx:saga_flamechase_brazier"),
            path: Some(PathIdentity::Elation),
            element: Some(ElementalType::Fire),
            commander: CommanderLegality::NotEligible,
            min_book: 4,
        }
        .build(),
        // ---- Modal Commands & Iconic Spells (4 cards = 012..=015) ----
        CardSeed {
            num: "012",
            id: "efx-012",
            name: "Trailblaze Command",
            mana_cost: mana(1, &[Color::White, Color::Blue]),
            color_identity: id_of(&[Color::White, Color::Blue]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Modal {
                choose_count: 2,
                modes: vec![
                    "Counter target noncreature spell unless its controller pays {2}.".to_owned(),
                    "Tap target creature and put a stun counter on it.".to_owned(),
                    "Exile target creature you control, then return it under its owner's control."
                        .to_owned(),
                    "Scry 2, then draw a card.".to_owned(),
                ],
            }],
            rules_text: "Choose two — Counter target noncreature spell unless its controller pays {2}; or tap target creature and put a stun counter on it; or blink target creature you control; or scry 2, then draw a card."
                .to_owned(),
            flavor_text: "Every destination has two doors: the one marked on the ticket and the one the Express carves."
                .to_owned(),
            art_prompt: "Luminous silver rail track curving through constellations as three Express crew silhouettes leap forward."
                .to_owned(),
            vfx_cue: Some("vfx:efx:trailblaze_command_arc"),
            path: Some(PathIdentity::Preservation),
            element: Some(ElementalType::Ice),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "013",
            id: "efx-013",
            name: "Stellaron Hunters' Ultimatum",
            mana_cost: mana_symbols(&[
                ManaSymbol::Colored(Color::Blue),
                ManaSymbol::Colored(Color::Blue),
                ManaSymbol::Colored(Color::Black),
                ManaSymbol::Colored(Color::Black),
                ManaSymbol::Colored(Color::Red),
                ManaSymbol::Colored(Color::Red),
            ]),
            color_identity: id_of(&[Color::Blue, Color::Black, Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Sorcery],
            subtypes: &[],
            rarity: CardRarity::Mythic,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Modal {
                choose_count: 3,
                modes: vec![
                    "Deal 4 damage to each opponent and each planeswalker they control.".to_owned(),
                    "Target opponent discards two cards.".to_owned(),
                    "Draw three cards, then discard one card.".to_owned(),
                    "Gain control of target creature until end of turn; untap it and it gains haste.".to_owned(),
                ],
            }],
            rules_text: "Choose three — Stellaron Hunters' Ultimatum deals 4 damage to each opponent and each planeswalker they control; target opponent discards two cards; draw three cards, then discard a card; or gain control of target creature until end of turn, untap it, and it gains haste."
                .to_owned(),
            flavor_text: "Elio gave them one page. They signed it in thunder, ember, and borrowed steel."
                .to_owned(),
            art_prompt: "Dramatic triangular eclipse framing purple lightning filaments, a digital glitch sigil, and a burning iron lance."
                .to_owned(),
            vfx_cue: Some("vfx:efx:hunters_ultimatum_boom"),
            path: Some(PathIdentity::Nihility),
            element: Some(ElementalType::Lightning),
            commander: CommanderLegality::NotEligible,
            min_book: 2,
        }
        .build(),
        CardSeed {
            num: "014",
            id: "efx-014",
            name: "Simulated Universe Reroll",
            mana_cost: mana(1, &[Color::Blue, Color::Red]),
            color_identity: id_of(&[Color::Blue, Color::Red]),
            supertypes: &[],
            card_types: &[CardType::Instant],
            subtypes: &[],
            rarity: CardRarity::Uncommon,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Modal {
                choose_count: 1,
                modes: vec![
                    "Discard your hand, then draw that many cards plus one.".to_owned(),
                    "Scry 3 and create a Treasure token.".to_owned(),
                ],
            }],
            rules_text: "Choose one — Discard your hand, then draw cards equal to the number discarded; or scry 3 and create a Treasure token."
                .to_owned(),
            flavor_text: "Bad blessing roll? Spend fifty Cosmic Fragments and pretend this timeline never compiled."
                .to_owned(),
            art_prompt: "Rotating holographic polyhedral die spilling golden blessing cards and cyan code fragments."
                .to_owned(),
            vfx_cue: Some("vfx:efx:sim_uni_reroll"),
            path: Some(PathIdentity::Erudition),
            element: Some(ElementalType::Quantum),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
        CardSeed {
            num: "015",
            id: "efx-015",
            name: "Astral Express Boarding",
            mana_cost: mana(2, &[Color::Green, Color::White]),
            color_identity: id_of(&[Color::Green, Color::White]),
            supertypes: &[],
            card_types: &[CardType::Sorcery],
            subtypes: &[],
            rarity: CardRarity::Rare,
            stats: None,
            loyalty: None,
            keywords: &[],
            abilities: vec![AbilitySpec::Modal {
                choose_count: 2,
                modes: vec![
                    "Search your library for a basic land card and put it onto the battlefield tapped.".to_owned(),
                    "Put a +1/+1 counter on each creature you control.".to_owned(),
                    "Create two 1/1 white Passenger creature tokens.".to_owned(),
                    "Return target permanent card with mana value 3 or less from your graveyard to your hand.".to_owned(),
                ],
            }],
            rules_text: "Choose two — Search your library for a basic land card and put it onto the battlefield tapped; put a +1/+1 counter on each creature you control; create two 1/1 white Passenger tokens; or return target permanent card with mana value 3 or less from your graveyard to your hand."
                .to_owned(),
            flavor_text: "All aboard! Pom-Pom checked the tickets twice, and the cosmos doesn't wait."
                .to_owned(),
            art_prompt: "Open gold-trimmed vestibule door of a starbound train pouring warm amber light onto a starry boarding platform."
                .to_owned(),
            vfx_cue: Some("vfx:efx:express_boarding_chime"),
            path: Some(PathIdentity::Harmony),
            element: Some(ElementalType::Physical),
            commander: CommanderLegality::NotEligible,
            min_book: 1,
        }
        .build(),
    ]
}
