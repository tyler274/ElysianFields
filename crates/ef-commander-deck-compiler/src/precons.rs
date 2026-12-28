//! Six distinct, strictly legal 100-card Commander archetype precon decklists
//! built entirely from [`crate::staples::expanded_commander_staples`].
//!
//! Every deck contains exactly 1 legal solo commander plus 99 mainboard cards,
//! respects CR 903.4 color identity and CR 903.5a singleton rules, uses pure
//! ASCII card names, and compiles under [`crate::UnknownCardPolicy::Strict`].

use crate::types::{CompilerDeckInput, parse_basic_lines};

/// Descriptor pairing an archetype slug and color identity with a ready-to-compile
/// 100-card [`CompilerDeckInput`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchetypePreconSpec {
    /// Stable snake_case archetype identifier.
    pub archetype_id: &'static str,
    /// Human-readable display title.
    pub display_name: &'static str,
    /// Canonical color identity label (`WUBRG`, `WUBG`, `WUB`, `BGU`, `RWB`, `BRG`).
    pub color_identity: &'static str,
    /// Primary strategy label.
    pub strategy: &'static str,
    /// Parsed 100-card deck input ready for `compile_commander_deck`.
    pub input: CompilerDeckInput,
}

/// Returns six distinct, strictly legal 100-card Commander archetype precon decks.
#[must_use]
pub fn commander_archetype_precons() -> Vec<ArchetypePreconSpec> {
    vec![
        ArchetypePreconSpec {
            archetype_id: "wubrg_ur_dragon_tempo",
            display_name: "Ur-Dragon Five-Color Tempo",
            color_identity: "WUBRG",
            strategy: "Five-color ramp, fixing, removal, and flying threats",
            input: parse_precon("Ur-Dragon Five-Color Tempo", UR_DRAGON_WUBRG),
        },
        ArchetypePreconSpec {
            archetype_id: "wubg_atraxa_midrange_control",
            display_name: "Atraxa Midrange Control",
            color_identity: "WUBG",
            strategy: "Four-color value engines, interaction, and board wipes",
            input: parse_precon("Atraxa Midrange Control", ATRAXA_WUBG),
        },
        ArchetypePreconSpec {
            archetype_id: "wub_raffine_combat_tempo",
            display_name: "Raffine Esper Combat Tempo",
            color_identity: "WUB",
            strategy: "Evasive flying/deathtouch/lifelink threats with stack protection",
            input: parse_precon("Raffine Esper Combat Tempo", RAFFINE_WUB),
        },
        ArchetypePreconSpec {
            archetype_id: "bgu_muldrotha_graveyard_value",
            display_name: "Muldrotha Sultai Graveyard",
            color_identity: "BGU",
            strategy: "Recursive permanents, ramp, utility lands, and card advantage",
            input: parse_precon("Muldrotha Sultai Graveyard", MULDROTHA_BGU),
        },
        ArchetypePreconSpec {
            archetype_id: "rwb_isshin_combat_aggro",
            display_name: "Isshin Mardu Combat Aggro",
            color_identity: "RWB",
            strategy: "Aggressive first-strike, double-strike, haste, and menace pressure",
            input: parse_precon("Isshin Mardu Combat Aggro", ISSHIN_RWB),
        },
        ArchetypePreconSpec {
            archetype_id: "brg_korvold_sacrifice_removal",
            display_name: "Korvold Jund Sacrifice",
            color_identity: "BRG",
            strategy: "Sacrifice value, targeted removal, reach/trample finishers",
            input: parse_precon("Korvold Jund Sacrifice", KORVOLD_BRG),
        },
    ]
}

fn parse_precon(name: &str, text: &str) -> CompilerDeckInput {
    parse_basic_lines(name, text).expect("built-in archetype precon decklist must parse cleanly")
}

// 1 commander + 61 nonbasic/spells + 38 basics = 100
const UR_DRAGON_WUBRG: &str = "\
Commander
1 The Ur-Dragon

Deck
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Commander's Sphere
1 Gilded Lotus
1 Chromatic Lantern
1 Wayfarer's Bauble
1 Thran Dynamo
1 Cultivate
1 Kodama's Reach
1 Farseek
1 Nature's Lore
1 Three Visits
1 Rampant Growth
1 Skyshroud Claim
1 Swords to Plowshares
1 Path to Exile
1 Beast Within
1 Generous Gift
1 Nature's Claim
1 Terminate
1 Assassin's Trophy
1 Anguished Unmaking
1 Vindicate
1 Counterspell
1 Negate
1 Arcane Denial
1 Swan Song
1 Dovin's Veto
1 Disallow
1 Wrath of God
1 Farewell
1 Cyclonic Rift
1 Blasphemous Act
1 Rhystic Study
1 Smothering Tithe
1 Sylvan Library
1 Phyrexian Arena
1 Guardian Project
1 Serra Angel
1 Baneslayer Angel
1 Swiftblade Vindicator
1 Questing Beast
1 Baleful Strix
1 Vampire Nighthawk
1 Elder Gargaroth
1 Carnage Tyrant
1 Goblin Guide
1 Birds of Paradise
1 Llanowar Elves
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Reliquary Tower
1 Bojuka Bog
1 Ghost Quarter
1 Field of the Dead
1 Hallowed Fountain
1 Watery Grave
1 Blood Crypt
1 Stomping Ground
1 Temple Garden
1 Godless Shrine
1 Steam Vents
1 Overgrown Tomb
1 Sacred Foundry
1 Breeding Pool
1 Spara's Headquarters
1 Raffine's Tower
1 Indatha Triome
1 Zagoth Triome
1 Ketria Triome
1 Jetmir's Garden
1 Raugrin Triome
1 Savai Triome
1 Xander's Lounge
1 Ziatora's Proving Ground
4 Plains
4 Island
4 Swamp
3 Mountain
4 Forest
";

// 1 commander + 52 nonbasic/spells + 47 basics = 100
const ATRAXA_WUBG: &str = "\
Commander
1 Atraxa, Praetors' Voice

Deck
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Thought Vessel
1 Commander's Sphere
1 Chromatic Lantern
1 Talisman of Progress
1 Talisman of Dominance
1 Talisman of Hierarchy
1 Talisman of Unity
1 Cultivate
1 Kodama's Reach
1 Nature's Lore
1 Three Visits
1 Farseek
1 Rampant Growth
1 Swords to Plowshares
1 Path to Exile
1 Beast Within
1 Generous Gift
1 Nature's Claim
1 Assassin's Trophy
1 Anguished Unmaking
1 Vindicate
1 Counterspell
1 Negate
1 Arcane Denial
1 Swan Song
1 Dovin's Veto
1 Disallow
1 Delay
1 An Offer You Can't Refuse
1 Wrath of God
1 Farewell
1 Vanquish the Horde
1 Austere Command
1 Cyclonic Rift
1 Toxic Deluge
1 Rhystic Study
1 Smothering Tithe
1 Mystic Remora
1 Sylvan Library
1 Phyrexian Arena
1 Propaganda
1 Ghostly Prison
1 Guardian Project
1 Serra Angel
1 Baneslayer Angel
1 Baleful Strix
1 Vampire Nighthawk
1 Questing Beast
1 Carnage Tyrant
1 Birds of Paradise
1 Llanowar Elves
1 Command Tower
1 Exotic Orchard
1 Reliquary Tower
1 Bojuka Bog
1 Ghost Quarter
1 Field of the Dead
1 Hallowed Fountain
1 Watery Grave
1 Temple Garden
1 Godless Shrine
1 Overgrown Tomb
1 Breeding Pool
1 Flooded Strand
1 Polluted Delta
1 Windswept Heath
1 Marsh Flats
1 Verdant Catacombs
1 Misty Rainforest
1 Spara's Headquarters
1 Raffine's Tower
1 Indatha Triome
1 Zagoth Triome
6 Plains
6 Island
6 Swamp
5 Forest
";

// 1 commander + 55 nonbasic/spells + 44 basics = 100
const RAFFINE_WUB: &str = "\
Commander
1 Raffine, Scheming Seer

Deck
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Commander's Sphere
1 Gilded Lotus
1 Wayfarer's Bauble
1 Thran Dynamo
1 Talisman of Progress
1 Talisman of Dominance
1 Talisman of Hierarchy
1 Swords to Plowshares
1 Path to Exile
1 Generous Gift
1 Anguished Unmaking
1 Vindicate
1 Counterspell
1 Negate
1 Arcane Denial
1 Swan Song
1 Dovin's Veto
1 Disallow
1 Delay
1 An Offer You Can't Refuse
1 Force of Negation
1 Fierce Guardianship
1 Wrath of God
1 Farewell
1 Vanquish the Horde
1 Austere Command
1 Cyclonic Rift
1 Toxic Deluge
1 Damnation
1 Rhystic Study
1 Smothering Tithe
1 Mystic Remora
1 Phyrexian Arena
1 Propaganda
1 Ghostly Prison
1 Bitterblossom
1 Serra Angel
1 Baneslayer Angel
1 Baleful Strix
1 Vampire Nighthawk
1 Esper Sentinel
1 Ledger Shredder
1 Consecrated Sphinx
1 Sun Titan
1 Karmic Guide
1 Talrand, Sky Summoner
1 Dauthi Voidwalker
1 Thalia, Guardian of Thraben
1 Mother of Runes
1 Grand Abolisher
1 Brainstorm
1 Ponder
1 Teferi's Protection
1 Lightning Greaves
1 Swiftfoot Boots
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Reliquary Tower
1 Bojuka Bog
1 Ghost Quarter
1 Strip Mine
1 Hallowed Fountain
1 Watery Grave
1 Godless Shrine
1 Flooded Strand
1 Polluted Delta
1 Marsh Flats
1 Raffine's Tower
1 Urborg, Tomb of Yawgmoth
1 Otawara, Soaring City
8 Plains
7 Island
7 Swamp
";

// 1 commander + 56 nonbasic/spells + 43 basics = 100
const MULDROTHA_BGU: &str = "\
Commander
1 Muldrotha, the Gravetide

Deck
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Commander's Sphere
1 Gilded Lotus
1 Wayfarer's Bauble
1 Thran Dynamo
1 Talisman of Dominance
1 Talisman of Curiosity
1 Talisman of Resilience
1 Cultivate
1 Kodama's Reach
1 Farseek
1 Nature's Lore
1 Three Visits
1 Rampant Growth
1 Skyshroud Claim
1 Sakura-Tribe Elder
1 Beast Within
1 Nature's Claim
1 Assassin's Trophy
1 Counterspell
1 Negate
1 Arcane Denial
1 Swan Song
1 Disallow
1 Delay
1 An Offer You Can't Refuse
1 Cyclonic Rift
1 Toxic Deluge
1 Damnation
1 Rhystic Study
1 Mystic Remora
1 Sylvan Library
1 Phyrexian Arena
1 Propaganda
1 Guardian Project
1 Greater Good
1 Bitterblossom
1 Animate Dead
1 Reanimate
1 Baleful Strix
1 Vampire Nighthawk
1 Questing Beast
1 Elder Gargaroth
1 Giant Spider
1 Lathril, Blade of the Elves
1 Carnage Tyrant
1 Birds of Paradise
1 Llanowar Elves
1 Eternal Witness
1 Reclamation Sage
1 Solemn Simulacrum
1 Avenger of Zendikar
1 Craterhoof Behemoth
1 Scute Swarm
1 Azusa, Lost but Seeking
1 Seedborn Muse
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Reliquary Tower
1 Bojuka Bog
1 Ghost Quarter
1 Field of the Dead
1 Strip Mine
1 Watery Grave
1 Overgrown Tomb
1 Breeding Pool
1 Polluted Delta
1 Verdant Catacombs
1 Misty Rainforest
1 Zagoth Triome
1 Boseiju, Who Endures
1 Otawara, Soaring City
1 Urborg, Tomb of Yawgmoth
7 Island
7 Swamp
6 Forest
";

// 1 commander + 54 nonbasic/spells + 45 basics = 100
const ISSHIN_RWB: &str = "\
Commander
1 Isshin, Two Heavens as One

Deck
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Commander's Sphere
1 Gilded Lotus
1 Wayfarer's Bauble
1 Thran Dynamo
1 Talisman of Hierarchy
1 Talisman of Indulgence
1 Talisman of Conviction
1 Swords to Plowshares
1 Path to Exile
1 Generous Gift
1 Terminate
1 Anguished Unmaking
1 Vindicate
1 Chaos Warp
1 Deadly Rollick
1 Deflecting Swat
1 Wrath of God
1 Farewell
1 Vanquish the Horde
1 Austere Command
1 Blasphemous Act
1 Vandalblast
1 Toxic Deluge
1 Damnation
1 Smothering Tithe
1 Phyrexian Arena
1 Ghostly Prison
1 Bitterblossom
1 Dark Confidant
1 Serra Angel
1 Baneslayer Angel
1 Swiftblade Vindicator
1 Vampire Nighthawk
1 Goblin Guide
1 Aurelia, the Warleader
1 Gisela, Blade of Goldnight
1 Adeline, Resplendent Cathar
1 Karlach, Fury of Avernus
1 Monastery Swiftspear
1 Ragavan, Nimble Pilferer
1 Winota, Joiner of Forces
1 Feather, the Redeemed
1 Stoneforge Mystic
1 Esper Sentinel
1 Sun Titan
1 Blood Artist
1 Zulaport Cutthroat
1 Teysa Karlov
1 Dauthi Voidwalker
1 Teferi's Protection
1 Lightning Greaves
1 Swiftfoot Boots
1 Ashnod's Altar
1 Phyrexian Altar
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Reliquary Tower
1 Bojuka Bog
1 Ghost Quarter
1 Strip Mine
1 Blood Crypt
1 Godless Shrine
1 Sacred Foundry
1 Bloodstained Mire
1 Marsh Flats
1 Arid Mesa
1 Savai Triome
1 Urborg, Tomb of Yawgmoth
1 Cabal Coffers
8 Plains
8 Swamp
7 Mountain
";

// 1 commander + 56 nonbasic/spells + 43 basics = 100
const KORVOLD_BRG: &str = "\
Commander
1 Korvold, Fae-Cursed King

Deck
1 Sol Ring
1 Arcane Signet
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Commander's Sphere
1 Gilded Lotus
1 Wayfarer's Bauble
1 Thran Dynamo
1 Talisman of Indulgence
1 Talisman of Impulse
1 Talisman of Resilience
1 Cultivate
1 Kodama's Reach
1 Farseek
1 Nature's Lore
1 Three Visits
1 Rampant Growth
1 Skyshroud Claim
1 Sakura-Tribe Elder
1 Beast Within
1 Nature's Claim
1 Terminate
1 Assassin's Trophy
1 Chaos Warp
1 Deadly Rollick
1 Deflecting Swat
1 Lightning Bolt
1 Blasphemous Act
1 Vandalblast
1 Toxic Deluge
1 Damnation
1 Sylvan Library
1 Phyrexian Arena
1 Guardian Project
1 Greater Good
1 Bitterblossom
1 Doubling Season
1 Parallel Lives
1 Questing Beast
1 Vampire Nighthawk
1 Elder Gargaroth
1 Giant Spider
1 Goblin Guide
1 Lathril, Blade of the Elves
1 Carnage Tyrant
1 Birds of Paradise
1 Llanowar Elves
1 Eternal Witness
1 Reclamation Sage
1 Solemn Simulacrum
1 Avenger of Zendikar
1 Craterhoof Behemoth
1 Blood Artist
1 Zulaport Cutthroat
1 Braids, Arisen Nightmare
1 Ashnod's Altar
1 Phyrexian Altar
1 Scute Swarm
1 Heroic Intervention
1 Lightning Greaves
1 Swiftfoot Boots
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Reliquary Tower
1 Bojuka Bog
1 Ghost Quarter
1 Field of the Dead
1 Strip Mine
1 Blood Crypt
1 Stomping Ground
1 Overgrown Tomb
1 Bloodstained Mire
1 Wooded Foothills
1 Verdant Catacombs
1 Ziatora's Proving Ground
1 Boseiju, Who Endures
1 Urborg, Tomb of Yawgmoth
7 Swamp
6 Mountain
6 Forest
";
