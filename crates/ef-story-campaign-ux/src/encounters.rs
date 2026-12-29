//! Curated HSR story duel encounters across all five playable worlds with real
//! `ef-hsr-sets` starter decks and single-fire Boss Phase 2 triggers.

use std::collections::BTreeMap;

use ef_campaign_meta::WorldArc;
use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckEntry, DeckList, LandKind, Rarity,
};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

use crate::guidance::GuidanceLevel;

/// Phase lifecycle state for a story encounter boss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BossPhaseState {
    /// Boss is still fighting in its opening phase.
    #[default]
    Phase1,
    /// Boss Phase 2 has fired and cannot trigger a second time.
    Phase2Triggered,
}

/// Definition of a story boss's Phase 2 escalation trigger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseTrigger {
    /// Boss HP threshold at or below which Phase 2 triggers.
    pub hp_threshold: i32,
    /// Optional elapsed turn threshold at or above which Phase 2 triggers even if above HP.
    pub turn_threshold: Option<u32>,
    /// Display title for Phase 2 (e.g., `"Dawn of Disaster"`).
    pub phase2_title: String,
    /// HOYO-MiX music cue identifier emitted upon transition.
    pub music_track_id: String,
    /// VFX summon cut-in cue identifier emitted upon transition.
    pub vfx_cutin_cue_id: String,
    /// Power modifier applied to the boss during Phase 2.
    pub power_bonus: i32,
    /// Toughness modifier applied to the boss during Phase 2.
    pub toughness_bonus: i32,
    /// Concise rules/ability shift note displayed to the player.
    pub granted_ability_note: String,
}

impl BossPhaseTrigger {
    /// Evaluates whether the supplied HP and turn cross this trigger threshold.
    #[must_use]
    pub const fn should_trigger(&self, boss_hp: i32, turn_number: u32) -> bool {
        if boss_hp <= self.hp_threshold {
            return true;
        }
        if let Some(turn_limit) = self.turn_threshold
            && turn_number >= turn_limit
        {
            return true;
        }
        false
    }
}

/// Event emitted exactly once when a boss escalates from Phase 1 to Phase 2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BossPhaseTransitionEvent {
    /// Encounter identifier emitting the transition.
    pub encounter_id: String,
    /// Boss display name.
    pub boss_name: String,
    /// Phase 2 title.
    pub phase2_title: String,
    /// HOYO-MiX music cue identifier.
    pub music_track_id: String,
    /// VFX summon cut-in cue identifier.
    pub vfx_cutin_cue_id: String,
    /// Power shift applied upon transition.
    pub power_bonus: i32,
    /// Toughness shift applied upon transition.
    pub toughness_bonus: i32,
    /// Concise ability shift summary.
    pub granted_ability_note: String,
    /// Plain-language trigger cause (`"hp_threshold"` or `"turn_threshold"`).
    pub trigger_reason: String,
}

/// Complete descriptor for a playable HSR story duel encounter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryEncounterSpec {
    /// Stable encounter identifier linked from campaign hubs.
    pub encounter_id: String,
    /// Reader-facing duel title.
    pub title: String,
    /// Planetary world arc from `ef-campaign-meta`.
    pub world: WorldArc,
    /// Canonical campaign chapter identifier linked from `ef-campaign-meta`.
    pub chapter_id: String,
    /// Encounter boss display name.
    pub boss_name: String,
    /// Real `ef-hsr-sets` `CardDefId` representing the encounter boss.
    pub boss_card_id: String,
    /// Starting life total for the boss seat.
    pub boss_starting_life: i32,
    /// Starting life total for the player seat.
    pub player_starting_life: i32,
    /// Default adaptive guidance tier recommended for this encounter.
    pub recommended_guidance: GuidanceLevel,
    /// Legal 40-card player starter deck built from real `ef-hsr-sets` cards + basic lands.
    pub player_deck: DeckList,
    /// Legal 40-card boss deck built from real `ef-hsr-sets` cards + basic lands.
    pub boss_deck: DeckList,
    /// Single-fire Phase 2 escalation trigger.
    pub boss_phase_trigger: BossPhaseTrigger,
    /// Experience points awarded on completing the encounter.
    pub xp_reward: u32,
    /// Real `ef-hsr-sets` card IDs unlocked on victory.
    pub card_unlocks: Vec<String>,
    /// Concise spoiler-safe encounter briefing.
    pub synopsis: String,
}

/// Looks up a card in `catalog` by exact name or its ASCII-normalized display equivalent,
/// preserving compatibility with canonical `ef-hsr-sets` names such as `xlu-002`.
#[must_use]
pub fn find_story_card_by_name<'a>(
    catalog: &'a CardCatalogSnapshot,
    name: &str,
) -> Option<&'a CatalogCardEntry> {
    let trimmed = name.trim();
    if let Some(exact) = catalog.find_by_name(trimmed) {
        return Some(exact);
    }
    let normalized = ef_hsr_sets::ascii_safe_display_text(trimmed);
    if normalized != trimmed
        && let Some(found) = catalog.find_by_name(normalized.as_ref())
    {
        return Some(found);
    }
    catalog.cards().iter().find(|card| {
        ef_hsr_sets::ascii_safe_display_text(&card.name).eq_ignore_ascii_case(&normalized)
    })
}

/// Builds the full offline card catalog combining all `ef-hsr-sets` cards with basic lands.
///
/// Display fields (`name`, `type_line`, `oracle_text`) are normalized to clean ASCII so
/// Bevy's default embedded font renders zero tofu boxes.
#[must_use]
pub fn story_campaign_catalog() -> CardCatalogSnapshot {
    let mut cards: Vec<CatalogCardEntry> = CardCatalogSnapshot::from_hsr_catalog()
        .cards()
        .iter()
        .cloned()
        .map(|mut card| {
            card.name = ef_hsr_sets::ascii_safe_display_text(&card.name).into_owned();
            card.type_line = ef_hsr_sets::ascii_safe_display_text(&card.type_line).into_owned();
            card.oracle_text = ef_hsr_sets::ascii_safe_display_text(&card.oracle_text).into_owned();
            card
        })
        .collect();
    for (id, name, color) in [
        ("basic-plains", "Plains", Color::White),
        ("basic-island", "Island", Color::Blue),
        ("basic-swamp", "Swamp", Color::Black),
        ("basic-mountain", "Mountain", Color::Red),
        ("basic-forest", "Forest", Color::Green),
    ] {
        if !cards
            .iter()
            .any(|card| card.name.eq_ignore_ascii_case(name))
        {
            let cid = ColorIdentity::from_color(color);
            cards.push(CatalogCardEntry {
                id: CardDefId::new(id),
                name: name.to_owned(),
                set_code: "BAS".to_owned(),
                collector_number: None,
                color_identity: cid,
                colors: ColorIdentity::EMPTY,
                mana_value: 0,
                color_pips: BTreeMap::new(),
                rarity: Rarity::Common,
                type_line: format!("Basic Land - {name}"),
                oracle_text: format!("Tap: Add one {color:?} mana."),
                path_tag: None,
                land_kind: LandKind::BasicLand,
                is_legendary: false,
                commander_legality: CommanderLegality::NotEligible,
            });
        }
    }
    CardCatalogSnapshot::new(cards)
}

fn build_deck(entries: &[(&str, u32)]) -> DeckList {
    let mut deck = DeckList::new();
    for &(name, qty) in entries {
        deck.deck.push(DeckEntry::new(qty, name));
    }
    deck
}

/// Returns the five curated playable HSR story duel encounters, one per major world.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "declarative five-world encounter catalog"
)]
pub fn canonical_story_encounters() -> Vec<StoryEncounterSpec> {
    vec![
        StoryEncounterSpec {
            encounter_id: "hss-act-00-doomsday-beast".to_owned(),
            title: "Supply Zone Breach: Doomsday Beast".to_owned(),
            world: WorldArc::HertaSpaceStation,
            chapter_id: "hss-n0-1-awakening".to_owned(),
            boss_name: "Doomsday Beast, Star-Eater".to_owned(),
            boss_card_id: "hss-007".to_owned(),
            boss_starting_life: 30,
            player_starting_life: 20,
            recommended_guidance: GuidanceLevel::FullHandHolding,
            player_deck: build_deck(&[
                ("Stelle, Trailblazer of Destruction", 2),
                ("Herta, Station Puppet", 2),
                ("Asta, Lead Astronomer", 3),
                ("Arlan, Security Head", 3),
                ("Silver Wolf, Ether Breach", 1),
                ("Ruan Mei, Curio Patron", 1),
                ("Screwllum, Genius Observer", 2),
                ("Astral Express Boarding Pass", 3),
                ("Simulated Universe Portal", 2),
                ("Stellaron Awakening", 2),
                ("Herta Spacewalk Protocol", 3),
                ("Swamp", 5),
                ("Mountain", 6),
                ("Island", 5),
            ]),
            boss_deck: build_deck(&[
                ("Doomsday Beast, Star-Eater", 2),
                ("Kafka, Stellaron Prologue", 1),
                ("Antimatter Voidranger", 4),
                ("Baryon Reaver", 4),
                ("Laurel Crown of Planar Shifts", 3),
                ("Rating Pistol", 3),
                ("Space-Time Prism", 3),
                ("Stellaron Awakening", 2),
                ("Herta Curio Vault", 2),
                ("Swamp", 8),
                ("Mountain", 8),
            ]),
            boss_phase_trigger: BossPhaseTrigger {
                hp_threshold: 18,
                turn_threshold: Some(4),
                phase2_title: "Dawn of Disaster".to_owned(),
                music_track_id: "hoyo-dawn-of-disaster".to_owned(),
                vfx_cutin_cue_id: "vfx_hss_doomsday_phase2_cutin".to_owned(),
                power_bonus: 2,
                toughness_bonus: 2,
                granted_ability_note: "Doomsday core flares: gains +2/+2 and deals 1 blast damage each upkeep.".to_owned(),
            },
            xp_reward: 250,
            card_unlocks: vec!["hss-001".to_owned(), "hss-002".to_owned(), "hss-011".to_owned()],
            synopsis: "First guided duel aboard Herta Space Station as Stelle awakens to repel the Antimatter Legion's titan.".to_owned(),
        },
        StoryEncounterSpec {
            encounter_id: "jarilo-act-01-cocolia".to_owned(),
            title: "Everwinter Hill: Cocolia, Mother of Deception".to_owned(),
            world: WorldArc::JariloVI,
            chapter_id: "book-01-everwinter".to_owned(),
            boss_name: "Cocolia, Mother of Deception".to_owned(),
            boss_card_id: "jrl-011".to_owned(),
            boss_starting_life: 32,
            player_starting_life: 22,
            recommended_guidance: GuidanceLevel::ContextualTips,
            player_deck: build_deck(&[
                ("March 7th, Astral Photographer", 2),
                ("Dan Heng, Cloud-Piercer Guard", 2),
                ("Bronya, Silvermane Heir", 2),
                ("Seele, Underworld Butterfly", 2),
                ("Gepard, Wall of Belobog", 2),
                ("Clara & Svarog, Foundry Keepers", 2),
                ("Natasha, Boulder Clinic", 2),
                ("Serval, Neverwinter Workshop", 2),
                ("Underworld Wildfire", 2),
                ("Engine of Creation, Belobog", 1),
                ("Belobog Heater Core", 3),
                ("Silvermane Vanguard", 2),
                ("Plains", 6),
                ("Island", 5),
                ("Mountain", 5),
            ]),
            boss_deck: build_deck(&[
                ("Cocolia, Mother of Deception", 2),
                ("Cocolia, Supreme Guardian", 1),
                ("Pela, Archive Intelligence", 3),
                ("Sampo, Koski's Bargain", 2),
                ("Everwinter Hill", 4),
                ("Eternal Freeze", 4),
                ("Space-Time Prism", 3),
                ("Boulder Town Barricade", 3),
                ("Geomarrow Refinery", 2),
                ("Island", 8),
                ("Swamp", 8),
            ]),
            boss_phase_trigger: BossPhaseTrigger {
                hp_threshold: 20,
                turn_threshold: Some(5),
                phase2_title: "Stellaron Ascension".to_owned(),
                music_track_id: "hoyo-wildfire".to_owned(),
                vfx_cutin_cue_id: "vfx_jvi_cocolia_wildfire_cutin".to_owned(),
                power_bonus: 3,
                toughness_bonus: 2,
                granted_ability_note: "Wildfire breaks the Eternal Freeze: Cocolia gains +3/+2 and taps defending shields.".to_owned(),
            },
            xp_reward: 400,
            card_unlocks: vec!["jvi-003".to_owned(), "jvi-004".to_owned(), "jvi-014".to_owned()],
            synopsis: "Ascend Everwinter Hill with Belobog's defenders as the Engine of Creation answers the final frost.".to_owned(),
        },
        StoryEncounterSpec {
            encounter_id: "xlu-act-02-phantylia".to_owned(),
            title: "Scalegorge Waterscape: Phantylia, the Undying".to_owned(),
            world: WorldArc::XianzhouLuofu,
            chapter_id: "book-02-silken-star".to_owned(),
            boss_name: "Phantylia, the Undying".to_owned(),
            boss_card_id: "xlu-019".to_owned(),
            boss_starting_life: 36,
            player_starting_life: 24,
            recommended_guidance: GuidanceLevel::ContextualTips,
            player_deck: build_deck(&[
                ("Jing Yuan", 2),
                ("Dan Heng | Imbibitor Lunae", 2),
                ("Fu Xuan", 2),
                ("Jingliu", 1),
                ("Feixiao", 2),
                ("Lingsha", 2),
                ("Tingyun", 3),
                ("Yukong", 2),
                ("Sushang", 3),
                ("HuoHuo", 2),
                ("Ambrosial Arbor", 2),
                ("Hanya", 1),
                ("Plains", 6),
                ("Island", 5),
                ("Forest", 5),
            ]),
            boss_deck: build_deck(&[
                ("Phantylia, the Undying", 2),
                ("Blade", 2),
                ("Kafka", 2),
                ("Jiaoqiu", 3),
                ("Xueyi", 3),
                ("Bailu", 2),
                ("Qingque", 2),
                ("Ambrosial Arbor", 4),
                ("Space-Time Prism", 4),
                ("Swamp", 8),
                ("Forest", 8),
            ]),
            boss_phase_trigger: BossPhaseTrigger {
                hp_threshold: 22,
                turn_threshold: Some(5),
                phase2_title: "Vessel of Destruction".to_owned(),
                music_track_id: "hoyo-pedujara-even-immortality-ends".to_owned(),
                vfx_cutin_cue_id: "vfx_xlu_phantylia_lotus_cutin".to_owned(),
                power_bonus: 3,
                toughness_bonus: 3,
                granted_ability_note: "Abundance lotus meets Destruction flame: gains +3/+3 and drains 2 life on attack.".to_owned(),
            },
            xp_reward: 550,
            card_unlocks: vec!["xlu-001".to_owned(), "xlu-002".to_owned(), "xlu-003".to_owned()],
            synopsis: "Stand beside General Jing Yuan and the High Elder to sever Phantylia's hold on the Ambrosial Arbor.".to_owned(),
        },
        StoryEncounterSpec {
            encounter_id: "pnc-act-03-sunday-choir".to_owned(),
            title: "Grand Theater: Sunday, Harmonious Choir".to_owned(),
            world: WorldArc::Penacony,
            chapter_id: "book-03-watchmaker".to_owned(),
            boss_name: "Sunday, Harmonious Choir".to_owned(),
            boss_card_id: "pnc-001".to_owned(),
            boss_starting_life: 38,
            player_starting_life: 25,
            recommended_guidance: GuidanceLevel::MinimalReminders,
            player_deck: build_deck(&[
                ("Robin, Voice of Harmony", 2),
                ("Aventurine of Stratagems", 2),
                ("Firefly, the Stowaway", 2),
                ("Boothill, Galaxy Ranger Outlaw", 2),
                ("Acheron, Emanator of Nihility", 2),
                ("Sparkle, Masked Fool of Elation", 2),
                ("Gallagher, Hound of the Enigmata", 2),
                ("Clockie, Cartoon Mentor", 3),
                ("Aide's Golden Ticket", 3),
                ("SoulGlad Classic", 2),
                ("Origami Bird Flock", 2),
                ("Plains", 5),
                ("Mountain", 6),
                ("Swamp", 5),
            ]),
            boss_deck: build_deck(&[
                ("Sunday, Choir of Order", 2),
                ("Dominicus, Choir of Balance", 2),
                ("Jade, Ten Stonehearts Usurer", 2),
                ("Black Swan, Memokeeper of Remembrance", 2),
                ("Misha, Bellboy of the Reverie", 3),
                ("Dreamflux Reef", 3),
                ("Paperfold University Campus", 3),
                ("Sweet Dreams Troupe", 3),
                ("Scorchsand Audition", 4),
                ("Plains", 8),
                ("Island", 8),
            ]),
            boss_phase_trigger: BossPhaseTrigger {
                hp_threshold: 24,
                turn_threshold: Some(6),
                phase2_title: "Choir of the Threefold Vow".to_owned(),
                music_track_id: "hoyo-hope-is-the-thing-with-feathers".to_owned(),
                vfx_cutin_cue_id: "vfx_pnc_sunday_choir_cutin".to_owned(),
                power_bonus: 4,
                toughness_bonus: 3,
                granted_ability_note: "Order's grand cadence swells: gains +4/+3 and rallies synchronized ward shields.".to_owned(),
            },
            xp_reward: 700,
            card_unlocks: vec!["pe2-004".to_owned(), "pe2-005".to_owned(), "pe2-006".to_owned()],
            synopsis: "Shatter the gilded Dreamscape finale as the Astral Express conducts a counter-chorus against Order.".to_owned(),
        },
        StoryEncounterSpec {
            encounter_id: "amp-act-04-titan-cycle-guardian".to_owned(),
            title: "Castrum Kremnos: Titan-Cycle Guardian".to_owned(),
            world: WorldArc::Amphoreus,
            chapter_id: "book-04a-flame-chase".to_owned(),
            boss_name: "Nikador, Strife Titan".to_owned(),
            boss_card_id: "amp-014".to_owned(),
            boss_starting_life: 40,
            player_starting_life: 25,
            recommended_guidance: GuidanceLevel::MinimalReminders,
            player_deck: build_deck(&[
                ("Aglaea", 2),
                ("Tribbie", 2),
                ("Mydei", 2),
                ("Castorice", 2),
                ("Phainon", 2),
                ("Cyrene", 2),
                ("Trailblazer of Remembrance", 2),
                ("Mem, Whisper of Time", 2),
                ("Flame-Chase Oath", 3),
                ("Okhema, Holy City", 2),
                ("Coreflame of Worldbearing", 2),
                ("Tide of Time", 2),
                ("Plains", 5),
                ("Island", 5),
                ("Swamp", 5),
            ]),
            boss_deck: build_deck(&[
                ("Nikador, Strife Titan", 2),
                ("Pollux, Netherwing", 2),
                ("Anaxa", 2),
                ("Hyacine", 2),
                ("Cipher", 2),
                ("Hysilens", 2),
                ("Cerydra", 2),
                ("Vortex of Genesis", 3),
                ("Flame-Chase Oath", 3),
                ("Tide of Time", 4),
                ("Swamp", 8),
                ("Mountain", 8),
            ]),
            boss_phase_trigger: BossPhaseTrigger {
                hp_threshold: 24,
                turn_threshold: Some(6),
                phase2_title: "Conquest of Ten Thousand Blades".to_owned(),
                music_track_id: "hoyo-titan-fury-cadence".to_owned(),
                vfx_cutin_cue_id: "vfx_amp_nikador_war_armor_cutin".to_owned(),
                power_bonus: 4,
                toughness_bonus: 4,
                granted_ability_note: "Titan War Armor shatters into conquest form: gains +4/+4 and double-strikes broken foes.".to_owned(),
            },
            xp_reward: 900,
            card_unlocks: vec!["amp-001".to_owned(), "amp-008".to_owned(), "amp-011".to_owned()],
            synopsis: "Endure the Strife Titan's gauntlet across Amphoreus and carry the Coreflame into the next cycle.".to_owned(),
        },
    ]
}

/// Looks up one of the five canonical story encounters by `encounter_id`.
#[must_use]
pub fn find_encounter(encounter_id: &str) -> Option<StoryEncounterSpec> {
    canonical_story_encounters()
        .into_iter()
        .find(|enc| enc.encounter_id == encounter_id)
}

/// Looks up the canonical story encounter for `world`, if one is defined.
#[must_use]
pub fn encounter_for_world(world: WorldArc) -> Option<StoryEncounterSpec> {
    canonical_story_encounters()
        .into_iter()
        .find(|enc| enc.world == world)
}
