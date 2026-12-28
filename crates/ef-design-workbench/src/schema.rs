//! Modular per-pack game-design manifest schema for conflict-free parallel authoring.

use std::collections::BTreeMap;

use ef_format_ruleset_engine::{FormatId, LobbyRulesetOverride};
use ef_hsr_sets::{CardRarity, ElementalType, PathIdentity};
use ef_mtg_deckbuilder::{
    CatalogCardEntry, DeckEntry, DeckList, LandKind, export_decklist, is_basic_land_name,
};
use ef_mtg_rules::{CardDefId, ColorIdentity, CommanderLegality, ManaCost, ManaSymbol};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors raised during design-pack serialization or structural parsing.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DesignWorkbenchError {
    /// JSON serialization or deserialization failed.
    #[error("design pack JSON error: {0}")]
    Json(String),
    /// Ruleset override application failed while validating a precon.
    #[error("ruleset override error: {0}")]
    RulesetOverride(String),
}

/// Identifying metadata for an isolated parallel design pack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackHeader {
    /// Globally unique pack identifier (e.g., `planet-jarilo-lane-a`).
    pub pack_id: String,
    /// Uppercase 2..=6 character alphanumeric set code (e.g., `JRL`, `PNC`, `AMP`).
    pub set_code: String,
    /// Human-readable pack title.
    pub title: String,
    /// Planetary arc or expansion grouping label.
    pub planet_arc: String,
    /// Semantic version string (e.g., `0.1.0`).
    pub version: String,
    /// Isolated design lane identifier (e.g., `lane-01-creatures`).
    pub author_lane: String,
}

/// Card supertype flags matching MTG type lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardSupertype {
    /// Basic supertype (e.g., Basic Land).
    Basic,
    /// Legendary supertype.
    Legendary,
    /// Snow supertype.
    Snow,
    /// World supertype.
    World,
    /// Ongoing supertype (schemes/events).
    Ongoing,
}

impl CardSupertype {
    /// Canonical printed supertype label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Basic => "Basic",
            Self::Legendary => "Legendary",
            Self::Snow => "Snow",
            Self::World => "World",
            Self::Ongoing => "Ongoing",
        }
    }
}

/// Primary card type categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardType {
    /// Creature permanent.
    Creature,
    /// Instant spell.
    Instant,
    /// Sorcery spell.
    Sorcery,
    /// Enchantment permanent.
    Enchantment,
    /// Artifact permanent.
    Artifact,
    /// Planeswalker permanent.
    Planeswalker,
    /// Land permanent.
    Land,
    /// Battle permanent.
    Battle,
    /// Saga enchantment subtype marker promoted for fast validation.
    Saga,
}

impl CardType {
    /// Canonical printed card type label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Creature => "Creature",
            Self::Instant => "Instant",
            Self::Sorcery => "Sorcery",
            Self::Enchantment => "Enchantment",
            Self::Artifact => "Artifact",
            Self::Planeswalker => "Planeswalker",
            Self::Land => "Land",
            Self::Battle => "Battle",
            Self::Saga => "Saga",
        }
    }
}

/// Timing category for spell-effect ability hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellEffectTiming {
    /// Instant-speed resolution.
    Instant,
    /// Sorcery-speed resolution.
    Sorcery,
}

/// Structured mechanical hook attached to a [`CardBlueprint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AbilitySpec {
    /// Enters-the-battlefield trigger hook.
    Etb {
        /// Human-readable effect summary.
        summary: String,
        /// Machine-readable tags (e.g., `draw`, `token`, `ramp`).
        #[serde(default)]
        effect_tags: Vec<String>,
    },
    /// Generic triggered ability hook.
    Triggered {
        /// Trigger condition text (e.g., `Whenever you attack`).
        trigger: String,
        /// Effect summary.
        summary: String,
        /// Machine-readable effect tags.
        #[serde(default)]
        effect_tags: Vec<String>,
    },
    /// Activated ability hook.
    Activated {
        /// Activation cost string (e.g., `{1}{U}, {T}`).
        cost: String,
        /// Effect summary.
        summary: String,
        /// Machine-readable effect tags.
        #[serde(default)]
        effect_tags: Vec<String>,
    },
    /// Continuous static effect hook.
    Static {
        /// Effect summary.
        summary: String,
        /// Optional CR layer hint (`1..=7`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_hint: Option<u8>,
    },
    /// Modal spell or ability hook.
    Modal {
        /// Number of modes chosen.
        choose_count: u8,
        /// Available mode descriptions.
        modes: Vec<String>,
    },
    /// Primary spell resolution effect hook.
    SpellEffect {
        /// Cast timing hint.
        timing: SpellEffectTiming,
        /// Effect summary.
        summary: String,
        /// Machine-readable effect tags.
        #[serde(default)]
        effect_tags: Vec<String>,
    },
}

/// Full authoring blueprint for a single custom or expansion card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardBlueprint {
    /// Set-unique collector number (e.g., `001`, `042a`).
    pub collector_number: String,
    /// Globally unique card definition identifier.
    pub card_id: CardDefId,
    /// Printed display name.
    pub name: String,
    /// Structured mana cost.
    pub mana_cost: ManaCost,
    /// Declared color identity (must be a superset of `mana_cost.color_identity()`).
    pub color_identity: ColorIdentity,
    /// Card supertypes (`Legendary`, `Basic`, etc.).
    #[serde(default)]
    pub supertypes: Vec<CardSupertype>,
    /// Card types (`Creature`, `Artifact`, etc.).
    pub card_types: Vec<CardType>,
    /// Card subtypes (e.g., `Human`, `Soldier`, `Relic`).
    #[serde(default)]
    pub subtypes: Vec<String>,
    /// Print rarity tier.
    pub rarity: CardRarity,
    /// Printed power (required for creatures).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub power: Option<i32>,
    /// Printed toughness (required for creatures).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toughness: Option<i32>,
    /// Starting loyalty (required for planeswalkers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loyalty: Option<u32>,
    /// Keyword abilities (e.g., `Flying`, `Haste`, `Vigilance`).
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Structured mechanical ability hooks.
    #[serde(default)]
    pub abilities: Vec<AbilitySpec>,
    /// Printed rules text.
    #[serde(default)]
    pub rules_text: String,
    /// Flavor text line.
    #[serde(default)]
    pub flavor_text: String,
    /// Art direction prompt.
    #[serde(default)]
    pub art_prompt: String,
    /// Optional 3D stage summon VFX/animation cue ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summon_vfx_cue_id: Option<String>,
    /// Optional HSR Path identity tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_tag: Option<PathIdentity>,
    /// Optional HSR Elemental type tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element_tag: Option<ElementalType>,
    /// Commander slot eligibility.
    #[serde(default)]
    pub commander_legality: CommanderLegality,
    /// Marks a custom Rule-0 card exempt from default banlist restrictions.
    #[serde(default)]
    pub rule0_custom: bool,
    /// Optional minimum story book index for spoiler-firewall gating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_spoiler_book: Option<u8>,
}

impl CardBlueprint {
    /// Total mana value derived from `mana_cost`.
    #[must_use]
    pub fn mana_value(&self) -> u32 {
        self.mana_cost.mana_value()
    }

    /// Returns `true` when this card includes the `Creature` type.
    #[must_use]
    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }

    /// Returns `true` when this card includes the `Planeswalker` type.
    #[must_use]
    pub fn is_planeswalker(&self) -> bool {
        self.card_types.contains(&CardType::Planeswalker)
    }

    /// Returns `true` when this card includes the `Land` type.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.card_types.contains(&CardType::Land)
    }

    /// Returns `true` when this card is a basic land.
    #[must_use]
    pub fn is_basic_land(&self) -> bool {
        self.is_land() && self.supertypes.contains(&CardSupertype::Basic)
            || is_basic_land_name(&self.name)
    }

    /// Returns `true` when this card has the `Legendary` supertype.
    #[must_use]
    pub fn is_legendary(&self) -> bool {
        self.supertypes.contains(&CardSupertype::Legendary)
    }

    /// Returns the classified [`LandKind`].
    #[must_use]
    pub fn land_kind(&self) -> LandKind {
        if self.is_basic_land() {
            LandKind::BasicLand
        } else if self.is_land() {
            LandKind::NonBasicLand
        } else {
            LandKind::NonLand
        }
    }

    /// Formats the canonical MTG type line (e.g., `Legendary Creature - Human Soldier`).
    #[must_use]
    pub fn type_line(&self) -> String {
        let mut left: Vec<&str> = self.supertypes.iter().map(|s| s.label()).collect();
        left.extend(self.card_types.iter().map(|t| t.label()));
        let base = left.join(" ");
        if self.subtypes.is_empty() {
            base
        } else {
            format!("{base} \u{2014} {}", self.subtypes.join(" "))
        }
    }

    /// Computes colored mana pip counts from `mana_cost`.
    #[must_use]
    pub fn color_pips(&self) -> BTreeMap<ef_mtg_rules::Color, u32> {
        let mut pips: BTreeMap<ef_mtg_rules::Color, u32> = BTreeMap::new();
        for sym in &self.mana_cost.symbols {
            match *sym {
                ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                    let count = pips.entry(c).or_insert(0);
                    *count = count.saturating_add(1);
                }
                ManaSymbol::Hybrid(a, b) => {
                    let count_a = pips.entry(a).or_insert(0);
                    *count_a = count_a.saturating_add(1);
                    let count_b = pips.entry(b).or_insert(0);
                    *count_b = count_b.saturating_add(1);
                }
                ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => {}
            }
        }
        pips
    }

    /// Converts this blueprint into a [`CatalogCardEntry`] for format-engine validation.
    #[must_use]
    pub fn to_catalog_entry(&self, set_code: &str) -> CatalogCardEntry {
        let oracle_text = if self.rules_text.is_empty() {
            self.abilities
                .iter()
                .map(summarize_ability)
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            self.rules_text.clone()
        };

        CatalogCardEntry {
            id: self.card_id.clone(),
            name: self.name.clone(),
            set_code: set_code.to_owned(),
            collector_number: Some(self.collector_number.clone()),
            color_identity: self.color_identity,
            colors: self.mana_cost.color_identity(),
            mana_value: self.mana_value(),
            color_pips: self.color_pips(),
            rarity: self.rarity,
            type_line: self.type_line(),
            oracle_text,
            path_tag: self.path_tag.map(|p| p.label().to_owned()),
            land_kind: self.land_kind(),
            is_legendary: self.is_legendary(),
            commander_legality: self.commander_legality,
        }
    }
}

fn summarize_ability(spec: &AbilitySpec) -> String {
    match spec {
        AbilitySpec::Etb { summary, .. } => format!("When this enters, {summary}"),
        AbilitySpec::Triggered {
            trigger, summary, ..
        } => format!("{trigger}: {summary}"),
        AbilitySpec::Activated { cost, summary, .. } => format!("{cost}: {summary}"),
        AbilitySpec::Static { summary, .. } => summary.clone(),
        AbilitySpec::Modal {
            choose_count,
            modes,
        } => format!("Choose {choose_count} \u{2014} {}", modes.join("; ")),
        AbilitySpec::SpellEffect { summary, .. } => summary.clone(),
    }
}

/// One card slot inside a [`PreconBlueprint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreconCardSlot {
    /// Number of copies in the deck.
    pub quantity: u32,
    /// Card display name.
    pub card_name: String,
    /// Optional set code for printing-pinned export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_code: Option<String>,
    /// Optional collector number for printing-pinned export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
}

impl PreconCardSlot {
    /// Creates a basic quantity + card name slot.
    #[must_use]
    pub fn new(quantity: u32, card_name: impl Into<String>) -> Self {
        Self {
            quantity,
            card_name: card_name.into(),
            set_code: None,
            collector_number: None,
        }
    }

    /// Creates a slot pinned to a specific set code and collector number.
    #[must_use]
    pub fn with_printing(
        quantity: u32,
        card_name: impl Into<String>,
        set_code: impl Into<String>,
        collector_number: impl Into<String>,
    ) -> Self {
        Self {
            quantity,
            card_name: card_name.into(),
            set_code: Some(set_code.into()),
            collector_number: Some(collector_number.into()),
        }
    }
}

/// 100-card Commander (or constructed) precon deck manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreconBlueprint {
    /// Globally unique precon identifier.
    pub precon_id: String,
    /// Display title of the preconstructed deck.
    pub title: String,
    /// Target format ruleset (typically `Commander` or `HsrPlanarCommander`).
    #[serde(default = "default_precon_format")]
    pub format: FormatId,
    /// 1-2 designated commander card names.
    pub commanders: Vec<String>,
    /// Remaining 98-99 mainboard card slots.
    pub mainboard: Vec<PreconCardSlot>,
    /// Archetype tag (e.g., `spellslinger`, `tokens`, `break-tempo`).
    pub archetype_tag: String,
    /// Strategy guide summary for pilots.
    pub strategy_guide: String,
    /// Optional Rule-0 override for custom/house-rule precons.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule0_custom_override: Option<LobbyRulesetOverride>,
}

const fn default_precon_format() -> FormatId {
    FormatId::Commander
}

impl PreconBlueprint {
    /// Total number of cards across commander and mainboard sections.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        let main = self
            .mainboard
            .iter()
            .fold(0usize, |acc, s| acc.saturating_add(s.quantity as usize));
        self.commanders.len().saturating_add(main)
    }

    /// Converts this precon into an [`ef_mtg_deckbuilder::DeckList`].
    #[must_use]
    pub fn to_deck_list(&self) -> DeckList {
        let mut deck = DeckList::new();
        for name in &self.commanders {
            deck.commander.push(DeckEntry::new(1, name.clone()));
        }
        for slot in &self.mainboard {
            deck.deck.push(DeckEntry::with_printing(
                slot.quantity,
                slot.card_name.clone(),
                slot.set_code.clone(),
                slot.collector_number.clone(),
            ));
        }
        deck
    }

    /// Exports this precon in canonical MTGA plain-text decklist format.
    #[must_use]
    pub fn export_mtga(&self) -> String {
        export_decklist(&self.to_deck_list())
    }

    /// Exports this precon in canonical Moxfield plain-text format.
    #[must_use]
    pub fn export_moxfield(&self) -> String {
        let mut lines = Vec::with_capacity(self.commanders.len() + self.mainboard.len() + 4);
        if !self.commanders.is_empty() {
            lines.push("COMMANDER:".to_owned());
            for cmd in &self.commanders {
                lines.push(format!("1 {cmd}"));
            }
            if !self.mainboard.is_empty() {
                lines.push(String::new());
                lines.push("DECK:".to_owned());
            }
        }
        for slot in &self.mainboard {
            let entry = DeckEntry::with_printing(
                slot.quantity,
                slot.card_name.clone(),
                slot.set_code.clone(),
                slot.collector_number.clone(),
            );
            lines.push(entry.to_line());
        }
        lines.join("\n")
    }
}

/// One phase inside a multi-phase boss [`EncounterBlueprint`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterPhase {
    /// 1-based strictly increasing phase index.
    pub phase_number: u8,
    /// Display title for this boss phase.
    pub title: String,
    /// HP threshold in basis points (`0..=10_000`) triggering this phase.
    pub trigger_hp_bps: u32,
    /// Mechanical modifier active during this phase.
    pub modifier_summary: String,
    /// Music stem transition cue identifier.
    pub music_stem_cue: String,
}

/// Multi-phase boss encounter blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterBlueprint {
    /// Globally unique encounter identifier.
    pub encounter_id: String,
    /// Encounter display title.
    pub title: String,
    /// Named boss entity.
    pub boss_name: String,
    /// Ordered boss fight phases.
    pub phases: Vec<EncounterPhase>,
    /// Starting emblems or persistent modifiers.
    #[serde(default)]
    pub starting_emblems: Vec<String>,
    /// Optional reference to a `precon_id` used by the boss.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deck_ref: Option<String>,
    /// Optional 3D arena/stage cue identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arena_cue_id: Option<String>,
}

/// Classification for Roguelike / Simulated Universe relic blueprints.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelicKind {
    /// Standard curio artifact.
    Curio,
    /// Weighted curio with high-risk tradeoff.
    WeightedCurio,
    /// Dual-Path equation synergy hook.
    Equation,
    /// Path blessing modifier.
    Blessing,
}

/// Roguelike / Simulated Universe curio, equation, or blessing blueprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelicBlueprint {
    /// Globally unique relic identifier.
    pub relic_id: String,
    /// Display title.
    pub title: String,
    /// Relic classification.
    pub kind: RelicKind,
    /// Rarity tier.
    pub rarity: CardRarity,
    /// Optional associated Path identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path_tag: Option<PathIdentity>,
    /// Mechanical effect description.
    pub effect_summary: String,
    /// Engine hook identifier.
    pub hook_id: String,
    /// Flavor text.
    #[serde(default)]
    pub flavor_text: String,
}

/// Isolated, self-contained game-design pack owned by one parallel design lane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesignPack {
    /// Pack identity and lane ownership header.
    pub header: PackHeader,
    /// Card blueprints authored in this pack.
    #[serde(default)]
    pub cards: Vec<CardBlueprint>,
    /// Commander or constructed precon manifests authored in this pack.
    #[serde(default)]
    pub precons: Vec<PreconBlueprint>,
    /// Boss encounter blueprints authored in this pack.
    #[serde(default)]
    pub encounters: Vec<EncounterBlueprint>,
    /// Roguelike relic and equation blueprints authored in this pack.
    #[serde(default)]
    pub relics: Vec<RelicBlueprint>,
}

impl DesignPack {
    /// Serializes this pack to deterministic pretty-printed JSON.
    pub fn to_json_pretty(&self) -> Result<String, DesignWorkbenchError> {
        serde_json::to_string_pretty(self).map_err(|e| DesignWorkbenchError::Json(e.to_string()))
    }

    /// Parses a design pack from JSON.
    pub fn from_json(raw: &str) -> Result<Self, DesignWorkbenchError> {
        serde_json::from_str(raw).map_err(|e| DesignWorkbenchError::Json(e.to_string()))
    }
}
