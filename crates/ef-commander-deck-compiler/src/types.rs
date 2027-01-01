//! Core data types, input contracts, diagnostics, and showcase payloads for
//! `ef-commander-deck-compiler`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ef_commander_live_session::{CommanderDeckBlueprint, DeckCardTemplate};
use ef_format_ruleset_engine::{DetailedLegalityReport, FormatId, LobbyRulesetOverride};
use ef_mtg_bot_ai::DeckArchetype;
use ef_mtg_rules::{
    AbilityEffectKind, ActivatedAbilityDef, CardDef, CardDefId, CardKind, Color, ColorIdentity,
    CommanderDeckSpec, CommanderLegality, CommanderStatus, KeywordAbility, ManaCost, SpellTiming,
    TargetRequirement,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Single card quantity entry passed into the deck compiler.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCardInput {
    /// Number of copies in this section.
    pub quantity: u32,
    /// Card name as provided by the caller or decklist importer.
    pub name: String,
    /// Optional set code preserved for diagnostics and provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_code: Option<String>,
    /// Optional collector number preserved for provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
}

impl DeckCardInput {
    /// Creates a new card slot entry with quantity and name.
    #[must_use]
    pub fn new(quantity: u32, name: impl Into<String>) -> Self {
        Self {
            quantity,
            name: name.into(),
            set_code: None,
            collector_number: None,
        }
    }

    /// Attaches optional set code and collector number provenance.
    #[must_use]
    pub fn with_printing(
        mut self,
        set_code: Option<String>,
        collector_number: Option<String>,
    ) -> Self {
        self.set_code = set_code;
        self.collector_number = collector_number;
        self
    }
}

/// Generic deck input contract accepted by [`crate::compile_commander_deck`].
///
/// Designed so external decklist importers can map straight into it without coupling
/// to a single parser crate.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct CompilerDeckInput {
    /// Human-readable deck title.
    pub deck_name: String,
    /// Designated commander(s) (1 solo, 2 for Partner / Choose a Background).
    #[serde(default)]
    pub commanders: Vec<DeckCardInput>,
    /// Optional companion or Oathbreaker Signature Spell slot(s).
    #[serde(default)]
    pub companions: Vec<DeckCardInput>,
    /// Main library cards.
    #[serde(default)]
    pub mainboard: Vec<DeckCardInput>,
    /// Optional sideboard / wishboard cards.
    #[serde(default)]
    pub sideboard: Vec<DeckCardInput>,
    /// Optional format override (defaults to [`FormatId::Commander`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<FormatId>,
    /// Optional Lobby Admin Rule-0 override layered over the target format.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ruleset_override: Option<LobbyRulesetOverride>,
}

impl CompilerDeckInput {
    /// Creates an empty Commander input with the given deck name.
    #[must_use]
    pub fn new(deck_name: impl Into<String>) -> Self {
        Self {
            deck_name: deck_name.into(),
            ..Self::default()
        }
    }

    /// Returns the total card count across commanders and mainboard.
    #[must_use]
    pub fn commander_plus_mainboard_count(&self) -> usize {
        let cmd = self
            .commanders
            .iter()
            .fold(0_usize, |acc, c| acc.saturating_add(c.quantity as usize));
        let main = self
            .mainboard
            .iter()
            .fold(0_usize, |acc, c| acc.saturating_add(c.quantity as usize));
        cmd.saturating_add(main)
    }
}

/// Resolution policy controlling how unknown card names are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnknownCardPolicy {
    /// Fail compilation with actionable diagnostics and fuzzy typo suggestions.
    #[default]
    Strict,
    /// Synthesize playable placeholder card specs for homebrew / Rule-0 Sandbox testing.
    SynthesizeUnknownCards,
}

/// Configuration knobs for [`crate::compile_commander_deck`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilerOptions {
    /// How unknown card names should be handled.
    pub unknown_card_policy: UnknownCardPolicy,
    /// Maximum number of fuzzy `did_you_mean` suggestions per unknown card.
    pub max_suggestions: usize,
    /// Lobby seat designated as admin when applying `ruleset_override`.
    pub admin_seat: u8,
    /// Acting seat applying `ruleset_override`.
    pub actor_seat: u8,
    /// Allow compiling a deck whose legality report has errors (useful for UI previews).
    pub allow_illegal_output: bool,
    /// Optional deck archetype override (otherwise inferred from compiled cards).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archetype_override: Option<DeckArchetype>,
}

impl Default for CompilerOptions {
    fn default() -> Self {
        Self {
            unknown_card_policy: UnknownCardPolicy::Strict,
            max_suggestions: 3,
            admin_seat: 0,
            actor_seat: 0,
            allow_illegal_output: false,
            archetype_override: None,
        }
    }
}

/// Gameplay role / effect tags attached to compiled cards for AI heuristics and analytics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardEffectTag {
    /// Enters-the-battlefield trigger.
    Etb,
    /// Artifact or creature mana producer.
    ManaRock,
    /// Land/mana acceleration spell or creature.
    Ramp,
    /// Card draw or card selection engine.
    Draw,
    /// Single-target removal or bounce spell.
    Removal,
    /// Stack interaction / counterspell.
    Counterspell,
    /// Mass removal / board wipe.
    BoardWipe,
    /// Library search / tutor effect.
    Tutor,
    /// Protective spell or equipment (hexproof, shroud, phase out, indestructible).
    Protection,
    /// Graveyard recursion or reanimation.
    Recursion,
    /// Token generator.
    Tokens,
    /// Combat/burn finisher or direct damage.
    Burn,
    /// Mana fixing or utility land.
    Fixing,
    /// Custom synthesized placeholder card.
    Synthesized,
}

impl CardEffectTag {
    /// Short display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Etb => "ETB",
            Self::ManaRock => "Mana Rock",
            Self::Ramp => "Ramp",
            Self::Draw => "Draw",
            Self::Removal => "Removal",
            Self::Counterspell => "Counterspell",
            Self::BoardWipe => "Board Wipe",
            Self::Tutor => "Tutor",
            Self::Protection => "Protection",
            Self::Recursion => "Recursion",
            Self::Tokens => "Tokens",
            Self::Burn => "Burn",
            Self::Fixing => "Fixing",
            Self::Synthesized => "Synthesized",
        }
    }
}

/// Commander pairing mechanics recognized by the compiler.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartnerKind {
    /// Ordinary solo commander (or non-commander card).
    #[default]
    None,
    /// Classic `Partner` keyword (pairs with any other `Partner`).
    Partner,
    /// `Choose a Background` (pairs with one `Background` enchantment).
    ChooseABackground,
    /// `Background` enchantment (pairs with one `Choose a Background` commander).
    Background,
    /// `Partner with <name>` (pairs only with the named card).
    PartnerWith(String),
    /// Multi-slot HSR commander pairing.
    MultiSlot,
}

/// Outcome of validating commander pairing compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartnerCompatibility {
    /// No commander supplied.
    NoCommander,
    /// Single solo commander (valid).
    SingleCommander,
    /// Valid pair of classic `Partner` commanders.
    CompatiblePartnerPair {
        /// First commander name.
        first: String,
        /// Second commander name.
        second: String,
    },
    /// Valid `Choose a Background` + `Background` pairing.
    CompatibleBackgroundPair {
        /// Commander creature name.
        commander: String,
        /// Background enchantment name.
        background: String,
    },
    /// Valid `Partner with` named pairing.
    CompatiblePartnerWithPair {
        /// First commander name.
        first: String,
        /// Second commander name.
        second: String,
    },
    /// Valid multi-slot commander pairing.
    CompatibleMultiSlotPair {
        /// First commander name.
        first: String,
        /// Second commander name.
        second: String,
    },
    /// Multi-commander pairing allowed solely because of Rule-0 / Sandbox relaxation.
    Rule0RelaxedPair {
        /// Commanders seated together.
        commanders: Vec<String>,
    },
    /// Background enchantment cannot sit alone without a `Choose a Background` commander.
    InvalidBackgroundSolo {
        /// Background card name.
        card_name: String,
    },
    /// Two commanders cannot legally be paired.
    Incompatible {
        /// First commander name.
        first: String,
        /// Second commander name.
        second: String,
        /// Explanation of why the pair is incompatible.
        reason: String,
    },
    /// More than two commanders supplied.
    TooManyCommanders {
        /// Actual commander count.
        count: usize,
    },
}

impl PartnerCompatibility {
    /// Returns `true` when the commander slot configuration is compatible.
    #[must_use]
    pub const fn is_compatible(&self) -> bool {
        matches!(
            self,
            Self::SingleCommander
                | Self::CompatiblePartnerPair { .. }
                | Self::CompatibleBackgroundPair { .. }
                | Self::CompatiblePartnerWithPair { .. }
                | Self::CompatibleMultiSlotPair { .. }
                | Self::Rule0RelaxedPair { .. }
        )
    }
}

/// Resolution tier used when locating a card name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionTier {
    /// Exact name match (case-trimmed).
    Exact,
    /// Normalized match (case-insensitive, accents/quotes folded, DFC face or slash normalization).
    Normalized,
    /// Synthesized placeholder card created under [`UnknownCardPolicy::SynthesizeUnknownCards`].
    Synthesized,
}

/// Playable card specification emitted by the compiler, bridging directly to
/// [`DeckCardTemplate`] in `ef-commander-live-session`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledCardSpec {
    /// Stable card definition identifier.
    pub card_def_id: CardDefId,
    /// Canonical printed card name.
    pub name: String,
    /// Original query name from input.
    pub source_name: String,
    /// How this card was resolved.
    pub resolution_tier: ResolutionTier,
    /// Card kind used by the simulation engine.
    pub kind: CardKind,
    /// Casting speed timing.
    pub timing: SpellTiming,
    /// Full type line.
    pub type_line: String,
    /// Parsed mana cost.
    pub mana_cost: ManaCost,
    /// Mana value (converted mana cost).
    pub mana_value: u32,
    /// Colors this permanent can tap to produce.
    pub mana_production: Vec<Color>,
    /// Card color identity bitmask (CR 903.4).
    pub color_identity: ColorIdentity,
    /// Base `(power, toughness)` for creatures.
    pub power_toughness: Option<(i32, i32)>,
    /// Combat keyword abilities supported by `ef-mtg-rules`.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Target requirement on cast.
    pub target_requirement: TargetRequirement,
    /// Deterministic spell resolution effect for instants/sorceries.
    pub spell_effect: Option<AbilityEffectKind>,
    /// Optional activated abilities on permanents.
    pub abilities: Vec<ActivatedAbilityDef>,
    /// High-level gameplay role and effect tags.
    pub effect_tags: BTreeSet<CardEffectTag>,
    /// Whether the card is legendary.
    pub is_legendary: bool,
    /// Whether the card is a basic land (including snow basics).
    pub is_basic_land: bool,
    /// Commander slot status (`Commander` when placed in command zone).
    pub commander_status: CommanderStatus,
    /// Commander pairing legality for `ef-mtg-rules`.
    pub commander_legality: CommanderLegality,
    /// Fine-grained partner / background mechanic.
    pub partner_kind: PartnerKind,
    /// Optional set code provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_code: Option<String>,
    /// Optional collector number provenance.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector_number: Option<String>,
    /// Original oracle text summary.
    pub oracle_text: String,
}

impl CompiledCardSpec {
    /// Returns an ASCII-safe display label for this card's name (folding accents
    /// and typographic glyphs so Bevy's default font renders zero tofu boxes)
    /// without mutating the canonical lookup [`Self::name`].
    #[must_use]
    pub fn ascii_display_name(&self) -> String {
        let folded = crate::resolver::fold_accents(&self.name);
        if folded.is_ascii() {
            return folded;
        }
        let mut out = String::with_capacity(folded.len());
        for ch in folded.chars() {
            match ch {
                c if c.is_ascii() => out.push(c),
                '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => out.push('\''),
                '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => out.push('"'),
                '\u{2013}' | '\u{2014}' | '\u{2015}' | '\u{2212}' => out.push('-'),
                '\u{00B7}' | '\u{2022}' | '\u{2027}' => out.push('|'),
                '\u{00D7}' => out.push('x'),
                '\u{2192}' => out.push_str("->"),
                '\u{2190}' => out.push_str("<-"),
                '\u{2026}' => out.push_str("..."),
                '\u{00A0}' => out.push(' '),
                _ => out.push('?'),
            }
        }
        out
    }

    /// Converts this compiled spec into an `ef-commander-live-session` [`DeckCardTemplate`].
    #[must_use]
    pub fn to_deck_card_template(&self) -> DeckCardTemplate {
        let types = self
            .type_line
            .split(['\u{2014}', '-'])
            .next()
            .unwrap_or(&self.type_line)
            .split_whitespace()
            .map(str::to_owned)
            .collect();

        DeckCardTemplate {
            card_def_id: self.card_def_id.clone(),
            name: self.name.clone(),
            kind: self.kind,
            timing: self.timing,
            mana_cost: self.mana_cost.clone(),
            mana_production: self.mana_production.clone(),
            color_identity: self.color_identity,
            power_toughness: self.power_toughness,
            keywords: self.keywords.clone(),
            target_requirement: self.target_requirement,
            spell_effect: self.spell_effect.clone(),
            abilities: self.abilities.clone(),
            is_legendary: self.is_legendary,
            is_basic_land: self.is_basic_land,
            commander_status: self.commander_status,
            commander_legality: self.commander_legality,
            types,
        }
    }

    /// Converts this compiled spec into an `ef-mtg-rules` [`CardDef`].
    #[must_use]
    pub fn to_card_def(&self) -> CardDef {
        self.to_deck_card_template().to_card_def()
    }
}

/// Ready-to-load payload targeting `ef-commander-live-session` (supports solo and Partner/Background).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompiledDeckPayload {
    /// Deck display title.
    pub deck_name: String,
    /// Bot AI archetype inferred for this deck.
    pub archetype: DeckArchetype,
    /// Combined commander color identity.
    pub color_identity: ColorIdentity,
    /// Commander templates (1 or 2).
    pub commanders: Vec<DeckCardTemplate>,
    /// Optional companion / Signature Spell templates.
    pub companions: Vec<DeckCardTemplate>,
    /// Expanded mainboard templates (one entry per physical card copy).
    pub main_deck: Vec<DeckCardTemplate>,
    /// Optional sideboard templates.
    pub sideboard: Vec<DeckCardTemplate>,
}

impl CompiledDeckPayload {
    /// Converts this payload into an [`ef_mtg_rules::CommanderDeckSpec`] for CR 903 validation.
    #[must_use]
    pub fn to_commander_deck_spec(&self) -> CommanderDeckSpec {
        CommanderDeckSpec {
            commanders: self
                .commanders
                .iter()
                .map(DeckCardTemplate::to_card_def)
                .collect(),
            main_deck: self
                .main_deck
                .iter()
                .map(DeckCardTemplate::to_card_def)
                .collect(),
        }
    }

    /// Converts a solo-commander payload into a [`CommanderDeckBlueprint`].
    ///
    /// # Errors
    ///
    /// Returns [`CompilerError::BlueprintRequiresSingleCommander`] when `commanders.len() != 1`.
    pub fn to_commander_deck_blueprint(
        &self,
        id: ef_commander_live_session::DeckId,
    ) -> Result<CommanderDeckBlueprint, CompilerError> {
        if self.commanders.len() != 1 {
            return Err(CompilerError::BlueprintRequiresSingleCommander {
                actual: self.commanders.len(),
            });
        }
        let commander = self.commanders[0].clone();
        Ok(CommanderDeckBlueprint {
            id,
            name: self.deck_name.clone(),
            plane: "Custom Compiled Deck".to_owned(),
            commander_name: commander.name.clone(),
            archetype: self.archetype,
            color_identity: self.color_identity,
            commander,
            partner_commander: None,
            main_deck: self.main_deck.clone(),
        })
    }

    /// Total card count across commanders and mainboard.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.commanders.len().saturating_add(self.main_deck.len())
    }
}

/// Mana curve, color breakdown, type breakdown, and gameplay role metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckAnalyticsSummary {
    /// Total cards across commanders and mainboard.
    pub total_cards: usize,
    /// Land count across commanders and mainboard.
    pub land_count: usize,
    /// Non-land count across commanders and mainboard.
    pub nonland_count: usize,
    /// Mana curve buckets for non-land cards: index `0..=6` = MV `0..=6`, index `7` = MV `7+`.
    pub mana_curve: [u32; 8],
    /// Average mana value across non-land cards.
    pub average_mana_value: f64,
    /// Total colored mana pips keyed by color code (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    pub color_pip_breakdown: BTreeMap<String, u32>,
    /// Card counts grouped by color identity label (e.g., `"W"`, `"WU"`, `"C"`).
    pub color_identity_breakdown: BTreeMap<String, u32>,
    /// Card counts grouped by primary card kind.
    pub type_breakdown: BTreeMap<String, u32>,
    /// Card counts grouped by gameplay role/effect tag.
    pub effect_tag_breakdown: BTreeMap<String, u32>,
}

/// Severity level for compiler diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticSeverity {
    /// Informational provenance notice (e.g., normalized DFC face match).
    Info,
    /// Non-fatal warning (e.g., synthesized placeholder card, Rule-0 override hit).
    Warning,
    /// Blocking compilation or legality error.
    Error,
}

/// Structured diagnostic emitted during resolution, compatibility checks, or legality validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompilerDiagnostic {
    /// Diagnostic severity.
    pub severity: DiagnosticSeverity,
    /// Machine-readable diagnostic code.
    pub code: String,
    /// Human-readable message.
    pub message: String,
    /// Card name associated with this diagnostic, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_name: Option<String>,
    /// Fuzzy typo suggestions for unknown cards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub did_you_mean: Vec<String>,
}

/// Errors returned when [`crate::compile_commander_deck`] fails.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CompilerError {
    /// Raw decklist import failed before compilation could begin.
    #[error("decklist import failed: {0}")]
    Import(#[from] ef_decklist_import::ImportError),
    /// Lobby Admin Rule-0 override failed authorization or parameter validation.
    #[error("ruleset override rejected: {0}")]
    Ruleset(#[from] ef_format_ruleset_engine::RulesetError),
    /// Basic deck text line could not be parsed.
    #[error("invalid deck line {line_number}: `{text}`")]
    InvalidDeckLine {
        /// 1-based line number.
        line_number: usize,
        /// Raw line text.
        text: String,
    },
    /// One or more unknown cards were rejected in strict mode.
    #[error("failed to resolve {} unknown card(s)", unknown_cards.len())]
    UnknownCards {
        /// Unresolved card names.
        unknown_cards: Vec<String>,
        /// Full diagnostics including `did_you_mean` suggestions.
        diagnostics: Vec<CompilerDiagnostic>,
    },
    /// Deck failed format legality validation and `allow_illegal_output` is `false`.
    #[error("deck `{deck_name}` failed {format_id} legality ({issue_count} issue(s))")]
    LegalityFailed {
        /// Deck title.
        deck_name: String,
        /// Format checked.
        format_id: FormatId,
        /// Total structural + per-card issues.
        issue_count: usize,
        /// Full structured legality report.
        report: Box<DetailedLegalityReport>,
        /// Associated compiler diagnostics.
        diagnostics: Vec<CompilerDiagnostic>,
    },
    /// Blueprint conversion requires exactly 1 commander.
    #[error("CommanderDeckBlueprint supports exactly 1 commander, got {actual}")]
    BlueprintRequiresSingleCommander {
        /// Commander count present in payload.
        actual: usize,
    },
    /// Target seat does not exist inside the live session.
    #[error("seat {seat} is not present in the target CommanderLiveSession")]
    UnknownSessionSeat {
        /// Requested seat ID.
        seat: u32,
    },
}

/// Fully compiled, playable Commander deck with legality report, analytics, and digest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledPlayableDeck {
    /// Deck title.
    pub deck_name: String,
    /// Target format validated against.
    pub format_id: FormatId,
    /// Deterministic FNV-1a hash of the effective ruleset.
    pub effective_ruleset_hash: u64,
    /// Inferred or overridden AI bot archetype.
    pub archetype: DeckArchetype,
    /// Combined commander color identity.
    pub color_identity: ColorIdentity,
    /// Commander pairing compatibility result.
    pub partner_compatibility: PartnerCompatibility,
    /// Compiled commander slot(s).
    pub commanders: Vec<CompiledCardSpec>,
    /// Compiled companion / Signature Spell slot(s).
    pub companions: Vec<CompiledCardSpec>,
    /// Expanded compiled mainboard card specs (1 per copy).
    pub mainboard: Vec<CompiledCardSpec>,
    /// Expanded compiled sideboard card specs (1 per copy).
    pub sideboard: Vec<CompiledCardSpec>,
    /// Full legality report from `ef-format-ruleset-engine`.
    pub legality: DetailedLegalityReport,
    /// All diagnostics emitted during compilation.
    pub diagnostics: Vec<CompilerDiagnostic>,
    /// Names of any cards synthesized under `SynthesizeUnknownCards`.
    pub synthesized_cards: Vec<String>,
    /// Mana curve, color, type, and effect-tag analytics.
    pub analytics: DeckAnalyticsSummary,
    /// Deterministic 64-bit FNV-1a digest over compiled deck contents and ruleset hash.
    pub digest: u64,
}

impl CompiledPlayableDeck {
    /// Produces a [`CompiledDeckPayload`] ready for `ef-commander-live-session`.
    #[must_use]
    pub fn to_deck_payload(&self) -> CompiledDeckPayload {
        CompiledDeckPayload {
            deck_name: self.deck_name.clone(),
            archetype: self.archetype,
            color_identity: self.color_identity,
            commanders: self
                .commanders
                .iter()
                .map(CompiledCardSpec::to_deck_card_template)
                .collect(),
            companions: self
                .companions
                .iter()
                .map(CompiledCardSpec::to_deck_card_template)
                .collect(),
            main_deck: self
                .mainboard
                .iter()
                .map(CompiledCardSpec::to_deck_card_template)
                .collect(),
            sideboard: self
                .sideboard
                .iter()
                .map(CompiledCardSpec::to_deck_card_template)
                .collect(),
        }
    }

    /// Converts a solo-commander compiled deck into a [`CommanderDeckBlueprint`].
    ///
    /// # Errors
    ///
    /// Returns [`CompilerError::BlueprintRequiresSingleCommander`] when `commanders.len() != 1`.
    pub fn to_commander_deck_blueprint(
        &self,
        id: ef_commander_live_session::DeckId,
    ) -> Result<CommanderDeckBlueprint, CompilerError> {
        self.to_deck_payload().to_commander_deck_blueprint(id)
    }

    /// Returns total card count across commanders and mainboard.
    #[must_use]
    pub fn total_cards(&self) -> usize {
        self.commanders.len().saturating_add(self.mainboard.len())
    }
}

/// Summary report emitted by [`showcase_deck_compiler`] for CLI and MCP demos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeckCompilerShowcase {
    /// Total offline catalog entries available in the default resolver.
    pub catalog_size: usize,
    /// Number of rich built-in Commander staples registered.
    pub staple_count: usize,
    /// Compiled showcase deck title.
    pub deck_name: String,
    /// Total cards compiled.
    pub total_cards: usize,
    /// Combined commander color identity code.
    pub color_identity: String,
    /// Whether the showcase deck passed strict Commander legality.
    pub is_legal: bool,
    /// Average non-land mana value.
    pub average_mana_value: f64,
    /// Deterministic FNV-1a digest of the compiled showcase deck.
    pub digest: u64,
    /// Sample fuzzy suggestions for an intentional typo.
    pub typo_sample_suggestions: Vec<String>,
    /// Active Rule-0 demo count proving banned card unlock works.
    pub rule0_unbanned_hits: Vec<String>,
}

/// Parses lightweight plain-text deck lines (`Commander`, `Companion`, `Deck`, `Sideboard`)
/// for direct compiler usage and tests.
///
/// # Errors
///
/// Returns [`CompilerError::InvalidDeckLine`] for malformed non-comment lines.
pub fn parse_basic_lines(
    deck_name: impl Into<String>,
    text: &str,
) -> Result<CompilerDeckInput, CompilerError> {
    #[derive(Clone, Copy)]
    enum Section {
        Commander,
        Companion,
        Main,
        Sideboard,
    }

    let mut input = CompilerDeckInput::new(deck_name);
    let mut section = Section::Main;

    for (idx, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let header = line.trim_end_matches(':').trim().to_ascii_lowercase();
        match header.as_str() {
            "commander" | "commanders" => {
                section = Section::Commander;
                continue;
            }
            "companion" | "companions" => {
                section = Section::Companion;
                continue;
            }
            "deck" | "main" | "mainboard" | "maindeck" => {
                section = Section::Main;
                continue;
            }
            "sideboard" | "sb" => {
                section = Section::Sideboard;
                continue;
            }
            _ => {}
        }

        let Some((qty_token, rest)) = line.split_once(char::is_whitespace) else {
            return Err(CompilerError::InvalidDeckLine {
                line_number: idx + 1,
                text: line.to_owned(),
            });
        };
        let qty_clean = qty_token.trim_end_matches(['x', 'X']);
        let Ok(quantity) = qty_clean.parse::<u32>() else {
            return Err(CompilerError::InvalidDeckLine {
                line_number: idx + 1,
                text: line.to_owned(),
            });
        };
        let name = rest.trim();
        if quantity == 0
            || quantity > crate::compiler::MAX_CARD_QUANTITY_PER_LINE
            || name.is_empty()
        {
            return Err(CompilerError::InvalidDeckLine {
                line_number: idx + 1,
                text: line.to_owned(),
            });
        }

        let entry = DeckCardInput::new(quantity, name);
        match section {
            Section::Commander => input.commanders.push(entry),
            Section::Companion => input.companions.push(entry),
            Section::Main => input.mainboard.push(entry),
            Section::Sideboard => input.sideboard.push(entry),
        }
    }

    Ok(input)
}

impl fmt::Display for ResolutionTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Exact => "exact",
            Self::Normalized => "normalized",
            Self::Synthesized => "synthesized",
        };
        f.write_str(label)
    }
}
