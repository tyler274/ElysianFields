//! **Elysian Fields Core DFC, Saga & Planeswalker Expansion (`EFX`)**.
//!
//! Exports a single conflict-free, balance-validated [`DesignPack`] containing:
//! - 48 distinct [`ef_design_workbench::CardBlueprint`]s (4 Double-Faced Transform
//!   Commander pairs, 3 Planeswalker Commanders, 4 iconic lore Sagas, 4 modal
//!   Commands & ultimatum spells, 6 dual lands, 5 Path artifacts & Light Cone
//!   Equipment, 9 Mardu Superbreak cards, and 9 Grixis Stellaron cards).
//! - 2 validated 100-card Commander precons (`SAM's Superbreak Burn` and
//!   `Kafka's Stellaron Control`).
//! - 2 multi-phase boss encounters (`SAM, Molten Knight` and
//!   `Stellaron Hunter Ambush`).
//! - 6 Roguelike / Simulated Universe relics and equations.

#![forbid(unsafe_code)]

mod builders;
mod cards_dfc_pw_sagas;
mod cards_support;
pub mod dfc_transform_and_saga_chapter_bounds;

pub use dfc_transform_and_saga_chapter_bounds::{
    DEFAULT_SAGA_FINAL_CHAPTER, DFC_SAGA_BOUNDS_KANI_HARNESS_COUNT, DfcCardState, DfcFace,
    DfcSagaBoundsError, MAX_SAGA_FINAL_CHAPTER, MIN_SAGA_CHAPTER, SagaProgressState,
    advance_saga_lore_pure, clamp_saga_final_chapter_pure, transform_dfc_face_pure,
};

use std::collections::{BTreeMap, BTreeSet};

use ef_design_workbench::{
    AbilitySpec, CardBlueprint, DesignBalanceReport, DesignPack, EncounterBlueprint,
    EncounterPhase, PackHeader, PreconBlueprint, PreconCardSlot, RelicBlueprint, RelicKind,
    SpoilerPolicy, merge_design_packs,
};
use ef_format_ruleset_engine::FormatId;
use ef_hsr_sets::{CardRarity, PathIdentity};
use ef_mtg_rules::CommanderLegality;
use serde::{Deserialize, Serialize};

/// Globally unique pack identifier for the `EFX` expansion.
pub const EFX_PACK_ID: &str = "efx-dfc-saga-expansion";
/// Uppercase set code for the `EFX` expansion.
pub const EFX_SET_CODE: &str = "EFX";
/// Precon ID for `SAM's Superbreak Burn` (Mardu).
pub const EFX_PRECON_SAM_ID: &str = "precon-efx-sams-superbreak-burn";
/// Precon ID for `Kafka's Stellaron Control` (Grixis).
pub const EFX_PRECON_KAFKA_ID: &str = "precon-efx-kafkas-stellaron-control";
/// Encounter ID for `SAM, Molten Knight`.
pub const EFX_ENCOUNTER_SAM_ID: &str = "enc-efx-sam-molten-knight";
/// Encounter ID for `Stellaron Hunter Ambush`.
pub const EFX_ENCOUNTER_HUNTERS_ID: &str = "enc-efx-stellaron-hunter-ambush";

fn sam_superbreak_precon() -> PreconBlueprint {
    // 1 commander + 22 EFX Mardu/colorless cards + 14 staples + 63 basics = 100 cards.
    let mut mainboard = Vec::with_capacity(40);
    for (num, name) in [
        ("007", "Aventurine, All or Nothing"),
        ("010", "The Watchmaker's Legacy"),
        ("016", "Stellaron Foundry"),
        ("017", "Golden Hour Promenade"),
        ("021", "Penacony Grand Crossroads"),
        ("022", "Whereabouts Should Dreams Rest"),
        ("023", "Patience Is All You Need"),
        ("024", "Astral Warp Compass"),
        ("025", "Memory Zone Prism"),
        ("026", "Superbreak Igniter"),
        ("027", "Iron Cavalry Vanguard"),
        ("028", "Glamoth Skybreaker"),
        ("029", "Firefly's Ember Echo"),
        ("030", "Molten Complete Combustion"),
        ("031", "Cavalry Breakpoint Strike"),
        ("032", "Scorched Horizon Charger"),
        ("033", "Silver Shield of Glamoth"),
        ("034", "Superbreak Detonation"),
        ("035", "Ashborn Remembrance"),
        ("038", "Blade, Mara-Struck Duelist"),
        ("042", "Boom! Finale"),
        ("043", "Stellaron Whisperer"),
    ] {
        mainboard.push(PreconCardSlot::with_printing(1, name, EFX_SET_CODE, num));
    }

    for staple in [
        "Sol Ring",
        "Arcane Signet",
        "Command Tower",
        "Swords to Plowshares",
        "Path to Exile",
        "Lightning Bolt",
        "Dark Ritual",
        "Serra Angel",
        "Gray Merchant of Asphodel",
        "Monastery Swiftspear",
        "Alesha, Who Smiles at Death",
        "Syr Konrad, the Grim",
        "Liliana of the Veil",
        "Chandra, Torch of Defiance",
    ] {
        mainboard.push(PreconCardSlot::new(1, staple));
    }

    for basic in ["Plains", "Mountain", "Swamp"] {
        mainboard.push(PreconCardSlot::new(21, basic));
    }

    PreconBlueprint {
        precon_id: EFX_PRECON_SAM_ID.to_owned(),
        title: "SAM's Superbreak Burn".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Firefly, Dreamscape Stowaway".to_owned()],
        mainboard,
        archetype_tag: "mardu-transform-burn".to_owned(),
        strategy_guide: "Ramp with Treasure tokens and Astral Warp Compass, transform Firefly into SAM, Scorched Earth Armor, equip Whereabouts Should Dreams Rest, and push Superbreak burn damage with Molten Complete Combustion."
            .to_owned(),
        rule0_custom_override: None,
    }
}

fn kafka_stellaron_precon() -> PreconBlueprint {
    // 1 planeswalker commander + 22 EFX Grixis/colorless cards + 17 staples + 60 basics = 100 cards.
    let mut mainboard = Vec::with_capacity(43);
    for (num, name) in [
        ("005", "Welt Yang, Sovereign of Black Holes"),
        ("013", "Stellaron Hunters' Ultimatum"),
        ("014", "Simulated Universe Reroll"),
        ("016", "Stellaron Foundry"),
        ("018", "Astral Archive Sanctum"),
        ("022", "Whereabouts Should Dreams Rest"),
        ("023", "Patience Is All You Need"),
        ("024", "Astral Warp Compass"),
        ("025", "Memory Zone Prism"),
        ("027", "Iron Cavalry Vanguard"),
        ("031", "Cavalry Breakpoint Strike"),
        ("032", "Scorched Horizon Charger"),
        ("034", "Superbreak Detonation"),
        ("036", "Elio's Destiny Weaver"),
        ("037", "Silver Wolf, Reality Hacker"),
        ("038", "Blade, Mara-Struck Duelist"),
        ("039", "Spirit Whisper Directive"),
        ("040", "String of Fate Unwound"),
        ("041", "Lunar Net Intrusion"),
        ("042", "Boom! Finale"),
        ("043", "Stellaron Whisperer"),
        ("044", "Scripted Collapse"),
    ] {
        mainboard.push(PreconCardSlot::with_printing(1, name, EFX_SET_CODE, num));
    }

    for staple in [
        "Sol Ring",
        "Arcane Signet",
        "Command Tower",
        "Counterspell",
        "Brainstorm",
        "Lightning Bolt",
        "Dark Ritual",
        "Rhystic Study",
        "Gray Merchant of Asphodel",
        "Monastery Swiftspear",
        "Urza, Lord High Artificer",
        "Tetsuko Umezawa, Fugitive",
        "Syr Konrad, the Grim",
        "Jace, the Mind Sculptor",
        "Liliana of the Veil",
        "Chandra, Torch of Defiance",
        "Ashiok, Dream Render",
    ] {
        mainboard.push(PreconCardSlot::new(1, staple));
    }

    for basic in ["Island", "Swamp", "Mountain"] {
        mainboard.push(PreconCardSlot::new(20, basic));
    }

    PreconBlueprint {
        precon_id: EFX_PRECON_KAFKA_ID.to_owned(),
        title: "Kafka's Stellaron Control".to_owned(),
        format: FormatId::Commander,
        commanders: vec!["Kafka, Thread of Elio's Script".to_owned()],
        mainboard,
        archetype_tag: "grixis-planeswalker-control".to_owned(),
        strategy_guide: "Sculpt draws with surveil and Spirit Whisper Directive, lock opposing threats behind Welt Yang, Sovereign of Black Holes and Lunar Net Intrusion, then copy Boom! Finale or close with Stellaron Hunters' Ultimatum."
            .to_owned(),
        rule0_custom_override: None,
    }
}

fn efx_encounters() -> Vec<EncounterBlueprint> {
    vec![
        EncounterBlueprint {
            encounter_id: EFX_ENCOUNTER_SAM_ID.to_owned(),
            title: "SAM, Molten Knight".to_owned(),
            boss_name: "SAM, Scorched Earth Armor".to_owned(),
            phases: vec![
                EncounterPhase {
                    phase_number: 1,
                    title: "Thermal Entry".to_owned(),
                    trigger_hp_bps: 10_000,
                    modifier_summary: "At the beginning of each player's upkeep, SAM deals 1 ember damage unless that player tapped an untapped land.".to_owned(),
                    music_stem_cue: "ost:efx:sam_phase_1_ignition".to_owned(),
                },
                EncounterPhase {
                    phase_number: 2,
                    title: "Secondary Combustion".to_owned(),
                    trigger_hp_bps: 6_500,
                    modifier_summary: "Boss creatures gain haste and deal +1 bonus damage to players without shield counters.".to_owned(),
                    music_stem_cue: "ost:efx:sam_phase_2_combustion".to_owned(),
                },
                EncounterPhase {
                    phase_number: 3,
                    title: "Scorched Earth Operation".to_owned(),
                    trigger_hp_bps: 3_000,
                    modifier_summary: "End steps deal 2 damage to every player; transforming a permanent grants 3 life and shields against the next burst.".to_owned(),
                    music_stem_cue: "ost:efx:sam_phase_3_superbreak".to_owned(),
                },
            ],
            starting_emblems: vec!["Emblem: Molten Armor Plating".to_owned()],
            deck_ref: Some(EFX_PRECON_SAM_ID.to_owned()),
            arena_cue_id: Some("arena:efx:penacony_scorched_stage".to_owned()),
        },
        EncounterBlueprint {
            encounter_id: EFX_ENCOUNTER_HUNTERS_ID.to_owned(),
            title: "Stellaron Hunter Ambush".to_owned(),
            boss_name: "Kafka, Thread of Elio's Script".to_owned(),
            phases: vec![
                EncounterPhase {
                    phase_number: 1,
                    title: "Opening Concerto".to_owned(),
                    trigger_hp_bps: 10_000,
                    modifier_summary: "Each turn, the first noncreature spell cast by the boss triggers surveil 1 and goads a creature.".to_owned(),
                    music_stem_cue: "ost:efx:hunters_phase_1_strings".to_owned(),
                },
                EncounterPhase {
                    phase_number: 2,
                    title: "Aether Hack Override".to_owned(),
                    trigger_hp_bps: 6_000,
                    modifier_summary: "Silver Wolf projects weakness markers; attacking creatures take 1 damage unless their controller pays {1}.".to_owned(),
                    music_stem_cue: "ost:efx:hunters_phase_2_glitch".to_owned(),
                },
                EncounterPhase {
                    phase_number: 3,
                    title: "Final Script Execution".to_owned(),
                    trigger_hp_bps: 2_500,
                    modifier_summary: "Boss copies its first instant or sorcery each turn and Blade gains +2/+0 whenever the boss loses life.".to_owned(),
                    music_stem_cue: "ost:efx:hunters_phase_3_finale".to_owned(),
                },
            ],
            starting_emblems: vec!["Emblem: Elio's First Draft".to_owned()],
            deck_ref: Some(EFX_PRECON_KAFKA_ID.to_owned()),
            arena_cue_id: Some("arena:efx:stellaron_theatre_stage".to_owned()),
        },
    ]
}

fn efx_relics() -> Vec<RelicBlueprint> {
    vec![
        RelicBlueprint {
            relic_id: "relic-efx-01".to_owned(),
            title: "Firefly's Oak Cake Coupon".to_owned(),
            kind: RelicKind::Curio,
            rarity: CardRarity::Common,
            path_tag: Some(PathIdentity::Destruction),
            effect_summary: "Whenever you transform a double-faced commander, create a Treasure token and gain 2 life.".to_owned(),
            hook_id: "hook:efx:oak_cake_transform".to_owned(),
            flavor_text: "Still warm from a stand on the edge of the Golden Hour.".to_owned(),
        },
        RelicBlueprint {
            relic_id: "relic-efx-02".to_owned(),
            title: "Equation: Molten Superbreak".to_owned(),
            kind: RelicKind::Equation,
            rarity: CardRarity::Mythic,
            path_tag: Some(PathIdentity::Destruction),
            effect_summary: "Combines Destruction and Harmony: whenever a creature with vigilance or haste hits an opponent with no untapped blockers, deal 2 bonus damage.".to_owned(),
            hook_id: "hook:efx:eq_molten_superbreak".to_owned(),
            flavor_text: "Rhythm turns impact into wildfire.".to_owned(),
        },
        RelicBlueprint {
            relic_id: "relic-efx-03".to_owned(),
            title: "Equation: Scripted Resonance".to_owned(),
            kind: RelicKind::Equation,
            rarity: CardRarity::Rare,
            path_tag: Some(PathIdentity::Nihility),
            effect_summary: "Combines Nihility and Erudition: your first surveil each turn triggers a ping for 1 damage to each opponent.".to_owned(),
            hook_id: "hook:efx:eq_scripted_resonance".to_owned(),
            flavor_text: "Read one line ahead and every ambush turns into choreography.".to_owned(),
        },
        RelicBlueprint {
            relic_id: "relic-efx-04".to_owned(),
            title: "Weighted Curio: Broken Dice Set".to_owned(),
            kind: RelicKind::WeightedCurio,
            rarity: CardRarity::Rare,
            path_tag: Some(PathIdentity::Preservation),
            effect_summary: "Double Treasure tokens you create on your turn; you lose 1 life whenever a Treasure leaves the battlefield.".to_owned(),
            hook_id: "hook:efx:broken_dice_set".to_owned(),
            flavor_text: "Every wager pays twice if you survive the edge.".to_owned(),
        },
        RelicBlueprint {
            relic_id: "relic-efx-05".to_owned(),
            title: "Chronicle Bookmark".to_owned(),
            kind: RelicKind::Curio,
            rarity: CardRarity::Uncommon,
            path_tag: Some(PathIdentity::Remembrance),
            effect_summary: "When a Saga enters the battlefield under your control, you may scry 2 before its first chapter resolves.".to_owned(),
            hook_id: "hook:efx:chronicle_bookmark".to_owned(),
            flavor_text: "Folded pages still hold echoes of old frost and fire.".to_owned(),
        },
        RelicBlueprint {
            relic_id: "relic-efx-06".to_owned(),
            title: "Blessing: Sovereign Momentum".to_owned(),
            kind: RelicKind::Blessing,
            rarity: CardRarity::Rare,
            path_tag: Some(PathIdentity::Hunt),
            effect_summary: "Your Planeswalker commanders enter with one additional loyalty counter and may activate a loyalty ability during combat once per game.".to_owned(),
            hook_id: "hook:efx:blessing_sovereign_momentum".to_owned(),
            flavor_text: "When the conductor raises the baton, time itself steps aside.".to_owned(),
        },
    ]
}

/// Returns the complete, validated `EFX` Double-Faced Card, Saga & Planeswalker [`DesignPack`].
#[must_use]
pub fn efx_dfc_sagas_pack() -> DesignPack {
    let mut cards = cards_dfc_pw_sagas::flagship_cards();
    cards.extend(cards_support::support_cards());

    DesignPack {
        header: PackHeader {
            pack_id: EFX_PACK_ID.to_owned(),
            set_code: EFX_SET_CODE.to_owned(),
            title: "Elysian Fields Core DFC, Saga & Planeswalker Expansion".to_owned(),
            planet_arc: "Cross-Cosmic Expansion".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "lane-efx-dfc-sagas".to_owned(),
        },
        cards,
        precons: vec![sam_superbreak_precon(), kafka_stellaron_precon()],
        encounters: efx_encounters(),
        relics: efx_relics(),
    }
}

/// Exports both `EFX` Commander precons in canonical MTGA plain-text format,
/// keyed deterministically by `precon_id`.
#[must_use]
pub fn export_precons_mtga() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for precon in efx_dfc_sagas_pack().precons {
        out.insert(precon.precon_id.clone(), precon.export_mtga());
    }
    out
}

/// Exports both `EFX` Commander precons in canonical Moxfield plain-text format,
/// keyed deterministically by `precon_id`.
#[must_use]
pub fn export_precons_moxfield() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for precon in efx_dfc_sagas_pack().precons {
        out.insert(precon.precon_id.clone(), precon.export_moxfield());
    }
    out
}

/// Deterministic showcase summary for the `EFX` expansion pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HsrDfcSagasShowcase {
    /// Set code (`EFX`).
    pub set_code: String,
    /// Pack identifier.
    pub pack_id: String,
    /// Total authored card blueprints (`48`).
    pub card_count: usize,
    /// Number of DFC face blueprints (`8` = 4 transform commander pairs).
    pub dfc_face_count: usize,
    /// Number of Planeswalker commanders (`3`).
    pub planeswalker_count: usize,
    /// Number of Saga enchantments (`4`).
    pub saga_count: usize,
    /// Number of validated 100-card Commander precons (`2`).
    pub precon_count: usize,
    /// Number of multi-phase boss encounters (`2`).
    pub encounter_count: usize,
    /// Number of Roguelike relics and equations (`6`).
    pub relic_count: usize,
    /// `true` iff single-pack validation succeeded with zero blocking errors.
    pub pack_valid: bool,
    /// Number of validation issues emitted (expected `0`).
    pub issue_count: usize,
    /// MTGA export line counts keyed by `precon_id`.
    pub mtga_line_counts: BTreeMap<String, usize>,
    /// Moxfield export line counts keyed by `precon_id`.
    pub moxfield_line_counts: BTreeMap<String, usize>,
    /// Deterministic balance analytics report.
    pub balance_report: DesignBalanceReport,
    /// Rendered Markdown summary of the balance report.
    pub markdown_summary: String,
}

/// Builds a deterministic showcase summary for the `EFX` expansion for MCP/CLI consumers.
#[must_use]
pub fn showcase_hsr_dfc_sagas() -> HsrDfcSagasShowcase {
    let pack = efx_dfc_sagas_pack();
    let dfc_face_count = pack
        .cards
        .iter()
        .filter(|c| c.collector_number.ends_with('a') || c.collector_number.ends_with('b'))
        .count();
    let planeswalker_count = pack.cards.iter().filter(|c| c.is_planeswalker()).count();
    let saga_count = pack
        .cards
        .iter()
        .filter(|c| c.card_types.contains(&ef_design_workbench::CardType::Saga))
        .count();

    let policy = SpoilerPolicy::default();
    let merged = merge_design_packs(std::slice::from_ref(&pack), &policy)
        .expect("EFX design pack must merge cleanly with zero collisions");

    let mtga_line_counts = merged
        .precons
        .iter()
        .map(|p| (p.precon_id.clone(), p.export_mtga().lines().count()))
        .collect();
    let moxfield_line_counts = merged
        .precons
        .iter()
        .map(|p| (p.precon_id.clone(), p.export_moxfield().lines().count()))
        .collect();
    let markdown_summary = merged.report.balance.to_markdown();

    HsrDfcSagasShowcase {
        set_code: pack.header.set_code,
        pack_id: pack.header.pack_id,
        card_count: merged.cards.len(),
        dfc_face_count,
        planeswalker_count,
        saga_count,
        precon_count: merged.precons.len(),
        encounter_count: merged.encounters.len(),
        relic_count: merged.relics.len(),
        pack_valid: merged.report.is_valid,
        issue_count: merged.report.issues.len(),
        mtga_line_counts,
        moxfield_line_counts,
        balance_report: merged.report.balance,
        markdown_summary,
    }
}

/// Returns [`showcase_hsr_dfc_sagas`] serialized as deterministic pretty-printed JSON.
#[must_use]
pub fn showcase_hsr_dfc_sagas_json() -> String {
    serde_json::to_string_pretty(&showcase_hsr_dfc_sagas())
        .expect("EFX showcase payload must serialize cleanly")
}

/// Deterministic archetype/synergy metadata entry for a single `EFX` card blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EfxCardMeta {
    /// Card definition ID (e.g., `efx-001a`).
    pub card_id: String,
    /// Collector slot within `EFX`.
    pub collector_number: String,
    /// Pure-ASCII display name.
    pub name: String,
    /// Total mana value (CR 202.3; `0` for lands; matches front face for DFC back faces).
    pub mana_value: u32,
    /// Canonical WUBRG color-identity code (`"C"` when colorless).
    pub color_identity: String,
    /// Whether this blueprint can legally serve as a Commander (CR 903.3).
    pub commander_eligible: bool,
    /// Optional HSR Path identity label.
    pub path_tag: Option<String>,
    /// Minimum narrative book required under the Spoiler Firewall (`1..=4`).
    pub min_spoiler_book: u8,
    /// Sorted, deduplicated archetype and synergy tags derived from card structure.
    pub synergy_tags: Vec<String>,
}

fn canonical_color_identity_code(card: &CardBlueprint) -> String {
    let mut out = String::new();
    for color in card.color_identity.colors() {
        out.push(color.code());
    }
    if out.is_empty() { "C".to_owned() } else { out }
}

fn derive_synergy_tags(card: &CardBlueprint) -> Vec<String> {
    let mut tags: BTreeSet<String> = BTreeSet::new();
    for ability in &card.abilities {
        match ability {
            AbilitySpec::Etb { effect_tags, .. } => {
                tags.insert("etb".to_owned());
                for tag in effect_tags {
                    tags.insert(tag.to_ascii_lowercase());
                }
            }
            AbilitySpec::Triggered { effect_tags, .. } => {
                tags.insert("triggered".to_owned());
                for tag in effect_tags {
                    tags.insert(tag.to_ascii_lowercase());
                }
            }
            AbilitySpec::Activated { effect_tags, .. } => {
                tags.insert("activated".to_owned());
                for tag in effect_tags {
                    tags.insert(tag.to_ascii_lowercase());
                }
            }
            AbilitySpec::Static { .. } => {
                tags.insert("static".to_owned());
            }
            AbilitySpec::Modal { .. } => {
                tags.insert("modal".to_owned());
            }
            AbilitySpec::SpellEffect { effect_tags, .. } => {
                for tag in effect_tags {
                    tags.insert(tag.to_ascii_lowercase());
                }
            }
        }
    }
    if card.collector_number.ends_with('a') || card.collector_number.ends_with('b') {
        tags.insert("dfc".to_owned());
    }
    if card.is_planeswalker() {
        tags.insert("planeswalker".to_owned());
    }
    if card
        .card_types
        .contains(&ef_design_workbench::CardType::Saga)
    {
        tags.insert("saga".to_owned());
    }
    if card.subtypes.iter().any(|s| s == "Equipment") {
        tags.insert("equipment".to_owned());
    }
    if card.is_land() {
        tags.insert("land".to_owned());
    }
    if let Some(path) = card.path_tag {
        tags.insert(format!("path:{}", path.label().to_ascii_lowercase()));
    }
    tags.into_iter().collect()
}

/// Returns the deterministic archetype and synergy metadata index for all `EFX` blueprints.
#[must_use]
pub fn efx_metadata_index() -> Vec<EfxCardMeta> {
    let mut index: Vec<EfxCardMeta> = efx_dfc_sagas_pack()
        .cards
        .iter()
        .map(|card| EfxCardMeta {
            card_id: card.card_id.as_str().to_owned(),
            collector_number: card.collector_number.clone(),
            name: card.name.clone(),
            mana_value: card.mana_value(),
            color_identity: canonical_color_identity_code(card),
            commander_eligible: card.commander_legality == CommanderLegality::Single,
            path_tag: card.path_tag.map(|p| p.label().to_owned()),
            min_spoiler_book: card.min_spoiler_book.unwrap_or(1),
            synergy_tags: derive_synergy_tags(card),
        })
        .collect();
    index.sort_by(|a, b| a.collector_number.cmp(&b.collector_number));
    index
}

/// Aggregates synergy-tag counts across all `EFX` blueprints in deterministic key order.
#[must_use]
pub fn efx_synergy_counts() -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for meta in efx_metadata_index() {
        for tag in meta.synergy_tags {
            *counts.entry(tag).or_insert(0) += 1;
        }
    }
    counts
}
