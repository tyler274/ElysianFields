//! Deterministic showcase payload for MCP/CLI inspection of `ef-design-workbench`.

use ef_format_ruleset_engine::FormatId;
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};
use serde::{Deserialize, Serialize};

use crate::balance::DesignBalanceReport;
use crate::lint::SpoilerPolicy;
use crate::schema::{
    AbilitySpec, CardBlueprint, CardSupertype, CardType, DesignPack, EncounterBlueprint,
    EncounterPhase, PackHeader, PreconBlueprint, PreconCardSlot, RelicBlueprint, RelicKind,
    SpellEffectTiming,
};
use crate::validator::merge_design_packs;

/// Deterministic showcase snapshot exercising parallel pack merge, validation, and balance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignWorkbenchShowcase {
    /// Number of parallel design packs merged.
    pub sample_pack_count: usize,
    /// Total custom card blueprints across merged packs.
    pub merged_card_count: usize,
    /// Total precon decks validated.
    pub precon_count: usize,
    /// Total boss encounters validated.
    pub encounter_count: usize,
    /// Total Roguelike relics/equations validated.
    pub relic_count: usize,
    /// `true` iff merged validation reported zero blocking errors.
    pub merge_valid: bool,
    /// Line count of the sample precon MTGA export.
    pub sample_precon_mtga_export_lines: usize,
    /// Deterministic balance analytics report.
    pub balance_report: DesignBalanceReport,
    /// Rendered Markdown summary of the balance report.
    pub markdown_summary: String,
}

fn id_of(colors: &[Color]) -> ColorIdentity {
    colors.iter().copied().fold(ColorIdentity::EMPTY, |acc, c| {
        acc.union(ColorIdentity::from_color(c))
    })
}

fn sample_lane_a() -> DesignPack {
    let cards = vec![
        CardBlueprint {
            collector_number: "001".to_owned(),
            card_id: CardDefId::new("frt-001-frost-captain"),
            name: "Belobog Shield Captain".to_owned(),
            mana_cost: ManaCost::new(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::White),
                ManaSymbol::Colored(Color::Blue),
            ]),
            color_identity: id_of(&[Color::White, Color::Blue]),
            supertypes: vec![CardSupertype::Legendary],
            card_types: vec![CardType::Creature],
            subtypes: vec!["Human".to_owned(), "Soldier".to_owned()],
            rarity: CardRarity::Rare,
            power: Some(2),
            toughness: Some(4),
            loyalty: None,
            keywords: vec!["Vigilance".to_owned()],
            abilities: vec![AbilitySpec::Etb {
                summary: "create a 1/1 Silvermane Guard token.".to_owned(),
                effect_tags: vec!["token".to_owned()],
            }],
            rules_text: "Vigilance. When Belobog Shield Captain enters, create a 1/1 Silvermane Guard token.".to_owned(),
            flavor_text: "Hold the rampart until the dawn bell rings.".to_owned(),
            art_prompt: "armored winter captain on icy bastion banner fluttering".to_owned(),
            summon_vfx_cue_id: Some("vfx.frt.shield_captain.bastion_rise".to_owned()),
            path_tag: Some(PathIdentity::Preservation),
            element_tag: Some(ElementalType::Physical),
            commander_legality: CommanderLegality::Single,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        },
        CardBlueprint {
            collector_number: "002".to_owned(),
            card_id: CardDefId::new("frt-002-winter-barricade"),
            name: "Winter Barricade".to_owned(),
            mana_cost: ManaCost::new(vec![ManaSymbol::Generic(1), ManaSymbol::Colored(Color::White)]),
            color_identity: id_of(&[Color::White]),
            supertypes: Vec::new(),
            card_types: vec![CardType::Instant],
            subtypes: Vec::new(),
            rarity: CardRarity::Common,
            power: None,
            toughness: None,
            loyalty: None,
            keywords: Vec::new(),
            abilities: vec![AbilitySpec::SpellEffect {
                timing: SpellEffectTiming::Instant,
                summary: "Prevent the next 4 damage dealt to target permanent.".to_owned(),
                effect_tags: vec!["shield".to_owned()],
            }],
            rules_text: "Prevent the next 4 damage that would be dealt to target permanent this turn.".to_owned(),
            flavor_text: "Frost hardens faster than iron.".to_owned(),
            art_prompt: "crystalline snow shield stopping cannon shells".to_owned(),
            summon_vfx_cue_id: Some("vfx.frt.winter_barricade.shimmer".to_owned()),
            path_tag: Some(PathIdentity::Preservation),
            element_tag: Some(ElementalType::Ice),
            commander_legality: CommanderLegality::NotEligible,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        },
        CardBlueprint {
            collector_number: "003".to_owned(),
            card_id: CardDefId::new("frt-003-hearth-engine"),
            name: "Geomarrow Hearth Engine".to_owned(),
            mana_cost: ManaCost::new(vec![ManaSymbol::Generic(2)]),
            color_identity: ColorIdentity::EMPTY,
            supertypes: Vec::new(),
            card_types: vec![CardType::Artifact],
            subtypes: vec!["Relic".to_owned()],
            rarity: CardRarity::Uncommon,
            power: None,
            toughness: None,
            loyalty: None,
            keywords: Vec::new(),
            abilities: vec![AbilitySpec::Activated {
                cost: "{T}".to_owned(),
                summary: "Add {C}.".to_owned(),
                effect_tags: vec!["ramp".to_owned()],
            }],
            rules_text: "{T}: Add {C}.".to_owned(),
            flavor_text: "Warmth measured in steady embers.".to_owned(),
            art_prompt: "brass geothermal furnace glowing amber in snow".to_owned(),
            summon_vfx_cue_id: None,
            path_tag: None,
            element_tag: Some(ElementalType::Fire),
            commander_legality: CommanderLegality::NotEligible,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        },
    ];

    let mut mainboard = vec![
        PreconCardSlot::with_printing(1, "Winter Barricade", "FRT", "002"),
        PreconCardSlot::with_printing(1, "Geomarrow Hearth Engine", "FRT", "003"),
        PreconCardSlot::new(1, "Sol Ring"),
    ];
    mainboard.push(PreconCardSlot::new(48, "Plains"));
    mainboard.push(PreconCardSlot::new(48, "Island"));

    let precon = PreconBlueprint {
        precon_id: "precon-frt-bastion".to_owned(),
        title: "Iron Bastion Shieldwall".to_owned(),
        format: FormatId::HsrPlanarCommander,
        commanders: vec!["Belobog Shield Captain".to_owned()],
        mainboard,
        archetype_tag: "preservation-control".to_owned(),
        strategy_guide: "Fortify with shields and generate guard tokens until endgame.".to_owned(),
        rule0_custom_override: None,
    };

    DesignPack {
        header: PackHeader {
            pack_id: "frt-lane-a".to_owned(),
            set_code: "FRT".to_owned(),
            title: "Frozen Rampart Core".to_owned(),
            planet_arc: "Winter Frontier".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "lane-a-preservation".to_owned(),
        },
        cards,
        precons: vec![precon],
        encounters: Vec::new(),
        relics: Vec::new(),
    }
}

fn sample_lane_b() -> DesignPack {
    let cards = vec![
        CardBlueprint {
            collector_number: "004".to_owned(),
            card_id: CardDefId::new("frt-004-cinder-scout"),
            name: "Underworld Cinder Scout".to_owned(),
            mana_cost: ManaCost::new(vec![
                ManaSymbol::Generic(1),
                ManaSymbol::Colored(Color::Red),
            ]),
            color_identity: id_of(&[Color::Red]),
            supertypes: Vec::new(),
            card_types: vec![CardType::Creature],
            subtypes: vec!["Human".to_owned(), "Scout".to_owned()],
            rarity: CardRarity::Common,
            power: Some(2),
            toughness: Some(1),
            loyalty: None,
            keywords: vec!["Haste".to_owned()],
            abilities: vec![AbilitySpec::Triggered {
                trigger: "Whenever this attacks".to_owned(),
                summary: "Scry 1.".to_owned(),
                effect_tags: vec!["scry".to_owned()],
            }],
            rules_text: "Haste. Whenever Underworld Cinder Scout attacks, scry 1.".to_owned(),
            flavor_text: "First across the drift, last to thaw.".to_owned(),
            art_prompt: "miner scout lantern darting across ice tunnel".to_owned(),
            summon_vfx_cue_id: Some("vfx.frt.cinder_scout.spark_dash".to_owned()),
            path_tag: Some(PathIdentity::Hunt),
            element_tag: Some(ElementalType::Fire),
            commander_legality: CommanderLegality::NotEligible,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        },
        CardBlueprint {
            collector_number: "005".to_owned(),
            card_id: CardDefId::new("frt-005-void-analyst"),
            name: "Archive Cipher Analyst".to_owned(),
            mana_cost: ManaCost::new(vec![
                ManaSymbol::Generic(2),
                ManaSymbol::Colored(Color::Black),
            ]),
            color_identity: id_of(&[Color::Black]),
            supertypes: Vec::new(),
            card_types: vec![CardType::Creature],
            subtypes: vec!["Human".to_owned(), "Scholar".to_owned()],
            rarity: CardRarity::Uncommon,
            power: Some(2),
            toughness: Some(3),
            loyalty: None,
            keywords: Vec::new(),
            abilities: vec![AbilitySpec::Etb {
                summary: "Draw a card and lose 1 life.".to_owned(),
                effect_tags: vec!["draw".to_owned()],
            }],
            rules_text: "When Archive Cipher Analyst enters, draw a card and lose 1 life."
                .to_owned(),
            flavor_text: "Every ledger leaves an echo.".to_owned(),
            art_prompt: "scholar reading dark ledger beneath pale frost lamp".to_owned(),
            summon_vfx_cue_id: None,
            path_tag: Some(PathIdentity::Nihility),
            element_tag: Some(ElementalType::Quantum),
            commander_legality: CommanderLegality::NotEligible,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        },
        CardBlueprint {
            collector_number: "006".to_owned(),
            card_id: CardDefId::new("frt-006-grove-warden"),
            name: "Subterranean Grove Warden".to_owned(),
            mana_cost: ManaCost::new(vec![
                ManaSymbol::Generic(2),
                ManaSymbol::Colored(Color::Green),
            ]),
            color_identity: id_of(&[Color::Green]),
            supertypes: Vec::new(),
            card_types: vec![CardType::Creature],
            subtypes: vec!["Elemental".to_owned(), "Warden".to_owned()],
            rarity: CardRarity::Rare,
            power: Some(3),
            toughness: Some(3),
            loyalty: None,
            keywords: vec!["Vigilance".to_owned()],
            abilities: vec![AbilitySpec::Static {
                summary: "Other creatures you control get +0/+1.".to_owned(),
                layer_hint: Some(7),
            }],
            rules_text: "Vigilance. Other creatures you control get +0/+1.".to_owned(),
            flavor_text: "Roots remember the green season.".to_owned(),
            art_prompt: "mossy crystal guardian inside warm cavern greenhouse".to_owned(),
            summon_vfx_cue_id: Some("vfx.frt.grove_warden.bloom".to_owned()),
            path_tag: Some(PathIdentity::Abundance),
            element_tag: Some(ElementalType::Wind),
            commander_legality: CommanderLegality::NotEligible,
            rule0_custom: false,
            min_spoiler_book: Some(1),
        },
    ];

    let encounter = EncounterBlueprint {
        encounter_id: "enc-frt-automaton".to_owned(),
        title: "Automaton Direwolf Siege".to_owned(),
        boss_name: "Direwolf Unit VII".to_owned(),
        phases: vec![
            EncounterPhase {
                phase_number: 1,
                title: "Patrol Calibration".to_owned(),
                trigger_hp_bps: 10_000,
                modifier_summary: "Boss gains +1 shield counter at end step.".to_owned(),
                music_stem_cue: "ost.frt.direwolf.phase1".to_owned(),
            },
            EncounterPhase {
                phase_number: 2,
                title: "Overclocked Purge".to_owned(),
                trigger_hp_bps: 5_000,
                modifier_summary: "Boss deals 1 damage to each attacking creature.".to_owned(),
                music_stem_cue: "ost.frt.direwolf.phase2".to_owned(),
            },
        ],
        starting_emblems: vec!["Permafrost Gale".to_owned()],
        deck_ref: Some("precon-frt-bastion".to_owned()),
        arena_cue_id: Some("stage.frt.snowfield_gate".to_owned()),
    };

    let relic = RelicBlueprint {
        relic_id: "rel-frt-amber-prism".to_owned(),
        title: "Geomarrow Prism".to_owned(),
        kind: RelicKind::Equation,
        rarity: CardRarity::Rare,
        path_tag: Some(PathIdentity::Preservation),
        effect_summary: "Whenever a shield absorbs damage, gain 1 charge counter.".to_owned(),
        hook_id: "hook.equation.prism_charge".to_owned(),
        flavor_text: "A sliver of heat caught forever in quartz.".to_owned(),
    };

    DesignPack {
        header: PackHeader {
            pack_id: "frt-lane-b".to_owned(),
            set_code: "FRT".to_owned(),
            title: "Frozen Rampart Expansion".to_owned(),
            planet_arc: "Winter Frontier".to_owned(),
            version: "0.1.0".to_owned(),
            author_lane: "lane-b-encounters".to_owned(),
        },
        cards,
        precons: Vec::new(),
        encounters: vec![encounter],
        relics: vec![relic],
    }
}

/// Executes a deterministic showcase merging two conflict-free parallel design packs.
#[must_use]
pub fn showcase_design_workbench() -> DesignWorkbenchShowcase {
    let packs = vec![sample_lane_a(), sample_lane_b()];
    let policy = SpoilerPolicy::default();
    let merged = merge_design_packs(&packs, &policy)
        .expect("built-in showcase design packs must merge without collisions");

    let mtga_lines = merged
        .precons
        .first()
        .map_or(0, |p| p.export_mtga().lines().count());
    let markdown_summary = merged.report.balance.to_markdown();

    DesignWorkbenchShowcase {
        sample_pack_count: merged.pack_ids.len(),
        merged_card_count: merged.cards.len(),
        precon_count: merged.precons.len(),
        encounter_count: merged.encounters.len(),
        relic_count: merged.relics.len(),
        merge_valid: merged.report.is_valid,
        sample_precon_mtga_export_lines: mtga_lines,
        balance_report: merged.report.balance,
        markdown_summary,
    }
}

/// Returns [`showcase_design_workbench`] serialized as deterministic pretty JSON.
#[must_use]
pub fn showcase_design_workbench_json() -> String {
    serde_json::to_string_pretty(&showcase_design_workbench())
        .expect("showcase payload must serialize cleanly")
}
