//! Deterministic Oracle-to-IR compiler and offline MTGJSON `AtomicCards` subset ingestor.

use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, BufReader, Read};

use ef_mtg_cards::parse_mana_cost;
use ef_mtg_rules::{CardDefId, Color, ColorIdentity, CommanderLegality};
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

use crate::layouts::{CardFace, CardLayout, UniversalCardDef};

/// Typed intermediate representation emitted for each compiled oracle clause.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OracleIr {
    /// Static ability operating continuously while the permanent is in play.
    StaticAbility(String),
    /// Triggered ability firing on a game event (`When`, `Whenever`, `At`).
    TriggeredAbility {
        /// Trigger condition text.
        trigger: String,
        /// Effect executed on resolution.
        effect: String,
    },
    /// Activated ability (`cost: effect`) including planeswalker loyalty abilities.
    ActivatedAbility {
        /// Activation cost text.
        cost: String,
        /// Effect executed on resolution.
        effect: String,
    },
    /// One-shot spell resolution instruction or imperative action sentence.
    SpellEffect(String),
    /// Replacement or prevention effect (CR 614).
    ReplacementSpec(String),
    /// Cost modification, alternative cost, or payment floor (CR 601.2f).
    CostSpec(String),
    /// Named keyword ability or keyword action line.
    KeywordAction(String),
    /// Recursive subgame creation specification (CR 727, e.g., Shahrazad).
    SubgameSpec {
        /// Rule governing starting life / library setup in the subgame.
        starting_life_rule: String,
        /// Post-subgame penalty applied to losing players.
        penalty_rule: String,
    },
    /// Modal spell or ability choice list (`Choose one - * ...`).
    ModalSpec {
        /// Available mode option lines.
        options: Vec<String>,
    },
    /// Delayed triggered ability firing at a future step or event (CR 603.7).
    DelayedTrigger {
        /// Future timing condition.
        when: String,
        /// Effect executed when the delayed trigger resolves.
        effect: String,
    },
    /// Continuous effect classified into its primary CR 613 layer (`1..=7`).
    ContinuousLayerEffect {
        /// Primary CR 613 layer number (`1` copy .. `7` power/toughness).
        layer: u8,
        /// Rule text describing the continuous modification.
        rule: String,
    },
    /// Unclassified oracle clause preserved verbatim for honest coverage tracking.
    FallbackClause(String),
}

/// Honest clause compilation coverage summary for an oracle text block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverageMetrics {
    /// Total non-empty oracle clauses examined.
    pub total_clauses: usize,
    /// Clauses mapped into typed non-fallback [`OracleIr`] variants.
    pub compiled_clauses: usize,
    /// Clauses preserved in [`OracleIr::FallbackClause`].
    pub fallback_clauses: usize,
    /// Percentage of clauses compiled (`0.0..=100.0`).
    pub coverage_pct: f32,
}

impl CoverageMetrics {
    /// Computes metrics directly from an emitted [`OracleIr`] slice.
    #[must_use]
    pub fn from_ir(ir: &[OracleIr]) -> Self {
        let total_clauses = ir.len();
        if total_clauses == 0 {
            return Self {
                total_clauses: 0,
                compiled_clauses: 0,
                fallback_clauses: 0,
                coverage_pct: 100.0,
            };
        }
        let fallback_clauses = ir
            .iter()
            .filter(|clause| matches!(clause, OracleIr::FallbackClause(_)))
            .count();
        let compiled_clauses = total_clauses.saturating_sub(fallback_clauses);
        let coverage_pct = (compiled_clauses as f32 / total_clauses as f32) * 100.0;
        Self {
            total_clauses,
            compiled_clauses,
            fallback_clauses,
            coverage_pct,
        }
    }
}

/// Universal card definition paired with its compiled [`OracleIr`] and coverage metrics.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CompiledOracleCard {
    /// Universal card definition.
    pub card: UniversalCardDef,
    /// Compiled typed IR clauses across all faces.
    pub ir: Vec<OracleIr>,
    /// Honest coverage metrics over `ir`.
    pub metrics: CoverageMetrics,
}

/// Maximum permitted raw byte length for [`ingest_atomic_cards_json`] and
/// [`ingest_atomic_cards_reader`] payloads (256 MiB).
pub const MAX_ATOMIC_CARDS_JSON_BYTES: usize = 256 * 1024 * 1024;

/// Maximum number of individual skipped-card samples retained in [`AtomicCardsBulkReport`].
pub const MAX_ATOMIC_SKIP_SAMPLES: usize = 64;

/// Typed errors emitted by the offline Oracle compiler and MTGJSON `AtomicCards` ingestor.
#[derive(Debug, Error)]
pub enum OracleError {
    /// Input JSON payload exceeded [`MAX_ATOMIC_CARDS_JSON_BYTES`].
    #[error("AtomicCards JSON payload length {bytes} exceeds limit {max}")]
    PayloadTooLarge {
        /// Observed byte length.
        bytes: usize,
        /// Configured byte ceiling.
        max: usize,
    },
    /// Input JSON failed structural deserialization.
    #[error("invalid MTGJSON AtomicCards payload: {0}")]
    InvalidJson(#[from] serde_json::Error),
    /// A card entry carried an empty canonical name.
    #[error("atomic card entry has an empty name")]
    EmptyCardName,
    /// A card entry mapped to zero face definitions.
    #[error("atomic card `{card_name}` has no faces")]
    MissingFaces {
        /// Card name missing face entries.
        card_name: String,
    },
    /// A card declared a layout string outside the 23 supported official layouts.
    #[error("unsupported layout `{layout}` for card `{card_name}`")]
    UnsupportedLayout {
        /// Card name declaring the unknown layout.
        card_name: String,
        /// Unrecognized layout value.
        layout: String,
    },
    /// Underlying I/O error while streaming an `AtomicCards` reader.
    #[error("I/O error reading MTGJSON AtomicCards stream: {0}")]
    Io(#[from] io::Error),
    /// A color identity entry was not a recognized WUBRG code.
    #[error("invalid color identity symbol `{symbol}` for card `{card_name}`")]
    InvalidColorIdentity {
        /// Card carrying the invalid symbol.
        card_name: String,
        /// Offending symbol string.
        symbol: String,
    },
}

/// Subset of a single MTGJSON v5 `AtomicCards` face entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtomicCardEntry {
    /// Full card name (may include `" // "` for multi-face cards).
    pub name: String,
    /// Optional printed face name for multi-face cards.
    #[serde(default, alias = "face_name")]
    pub face_name: Option<String>,
    /// Optional MTGJSON layout string (defaults to `normal` when omitted).
    #[serde(default)]
    pub layout: Option<String>,
    /// Optional mana cost string such as `"{2}{U}{U}"`.
    #[serde(default, alias = "mana_cost")]
    pub mana_cost: Option<String>,
    /// Printed type line (`type` in MTGJSON `AtomicCards` or `typeLine` / `type_line`).
    #[serde(default, alias = "type", alias = "type_line")]
    pub type_line: String,
    /// Optional oracle rules text.
    #[serde(default)]
    pub text: Option<String>,
    /// Single-letter color identity codes (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    #[serde(default, alias = "color_identity")]
    pub color_identity: Vec<String>,
    /// Optional printed power string.
    #[serde(default)]
    pub power: Option<String>,
    /// Optional printed toughness string.
    #[serde(default)]
    pub toughness: Option<String>,
    /// Optional starting loyalty string.
    #[serde(default)]
    pub loyalty: Option<String>,
    /// Optional starting defense string.
    #[serde(default)]
    pub defense: Option<String>,
    /// Optional keyword ability names.
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// Subset of an MTGJSON v5 `AtomicCards` document (`{ "meta": ..., "data": { ... } }`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtomicCardsDoc {
    /// Optional metadata header copied from MTGJSON.
    #[serde(default)]
    pub meta: Option<serde_json::Value>,
    /// Map of canonical card name to ordered face entries.
    pub data: BTreeMap<String, Vec<AtomicCardEntry>>,
}

/// Format leadership eligibility flags emitted by MTGJSON v5 `leadershipSkills`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AtomicCardsLeadershipSkills {
    /// Map of MTGJSON leadership format key (e.g. `"commander"`, `"brawl"`) to legality.
    pub flags: BTreeMap<String, bool>,
}

impl AtomicCardsLeadershipSkills {
    /// Returns `true` when the card is legal as a Commander commander.
    #[must_use]
    pub fn is_commander(&self) -> bool {
        self.flags.get("commander").copied().unwrap_or(false)
    }

    /// Returns `true` when the card is legal as a Brawl commander.
    #[must_use]
    pub fn is_brawl(&self) -> bool {
        self.flags.get("brawl").copied().unwrap_or(false)
    }

    /// Returns `true` when the card is legal as an Oathbreaker.
    #[must_use]
    pub fn is_oathbreaker(&self) -> bool {
        self.flags.get("oathbreaker").copied().unwrap_or(false)
    }

    /// Returns `true` when the card is legal as a Pauper Commander.
    #[must_use]
    pub fn is_pauper_commander(&self) -> bool {
        self.flags.get("pauper_commander").copied().unwrap_or(false)
    }

    /// Returns `true` when the card is legal in PreDH.
    #[must_use]
    pub fn is_predh(&self) -> bool {
        self.flags.get("predh").copied().unwrap_or(false)
    }
}

/// Full MTGJSON v5 `AtomicCards` face entry used by the streaming bulk ingestor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AtomicCardBulkEntry {
    /// Full card name (may include `" // "` for multi-face cards).
    pub name: String,
    /// Optional printed face name for multi-face cards.
    #[serde(default, alias = "face_name")]
    pub face_name: Option<String>,
    /// Optional MTGJSON layout string (defaults to `normal` when omitted).
    #[serde(default)]
    pub layout: Option<String>,
    /// Optional mana cost string such as `"{2}{U}{U}"`.
    #[serde(default, alias = "mana_cost")]
    pub mana_cost: Option<String>,
    /// Optional printed mana value.
    #[serde(default, alias = "mana_value")]
    pub mana_value: Option<f64>,
    /// Printed type line (`type` in MTGJSON `AtomicCards` or `typeLine` / `type_line`).
    #[serde(default, alias = "type", alias = "type_line")]
    pub type_line: String,
    /// Optional supertypes (e.g. `["Legendary"]`).
    #[serde(default)]
    pub supertypes: Vec<String>,
    /// Optional card types (e.g. `["Creature"]`).
    #[serde(default)]
    pub types: Vec<String>,
    /// Optional subtypes (e.g. `["Elf", "Druid"]`).
    #[serde(default)]
    pub subtypes: Vec<String>,
    /// Optional oracle rules text.
    #[serde(default)]
    pub text: Option<String>,
    /// Optional printed color codes (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    #[serde(default)]
    pub colors: Vec<String>,
    /// Single-letter color identity codes (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`).
    #[serde(default, alias = "color_identity")]
    pub color_identity: Vec<String>,
    /// Optional printed power string.
    #[serde(default)]
    pub power: Option<String>,
    /// Optional printed toughness string.
    #[serde(default)]
    pub toughness: Option<String>,
    /// Optional starting loyalty string.
    #[serde(default)]
    pub loyalty: Option<String>,
    /// Optional starting defense string.
    #[serde(default)]
    pub defense: Option<String>,
    /// Optional keyword ability names.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Optional multi-face side label (`"a"`, `"b"`).
    #[serde(default)]
    pub side: Option<String>,
    /// Optional format leadership eligibility flags.
    #[serde(default, alias = "leadership_skills")]
    pub leadership_skills: Option<AtomicCardsLeadershipSkills>,
}

impl AtomicCardBulkEntry {
    fn into_core_entry(self) -> (AtomicCardEntry, Option<AtomicCardsLeadershipSkills>) {
        let leadership = self.leadership_skills;
        let core = AtomicCardEntry {
            name: self.name,
            face_name: self.face_name,
            layout: self.layout,
            mana_cost: self.mana_cost,
            type_line: self.type_line,
            text: self.text,
            color_identity: self.color_identity,
            power: self.power,
            toughness: self.toughness,
            loyalty: self.loyalty,
            defense: self.defense,
            keywords: self.keywords,
        };
        (core, leadership)
    }
}

/// Sample diagnostic for a card entry skipped during streaming bulk ingestion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AtomicCardsSkippedEntry {
    /// Canonical card name key from `"data"`.
    pub card_name: String,
    /// Short failure or skip reason.
    pub reason: String,
}

/// Result returned by [`ingest_atomic_cards_reader`] and [`ingest_atomic_cards_reader_with_limit`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AtomicCardsBulkReport {
    /// Optional metadata header copied from MTGJSON.
    pub meta: Option<serde_json::Value>,
    /// Successfully compiled universal card definitions.
    pub cards: Vec<CompiledOracleCard>,
    /// Total canonical card keys encountered under `"data"`.
    pub total_seen: usize,
    /// Total cards successfully compiled into `cards`.
    pub ingested_count: usize,
    /// Total cards skipped due to exotic/unsupported layouts or malformed fields.
    pub skipped_count: usize,
    /// Counts of skipped cards grouped by raw MTGJSON layout string.
    pub skipped_layouts: BTreeMap<String, usize>,
    /// Bounded sample list of skipped entries (at most [`MAX_ATOMIC_SKIP_SAMPLES`]).
    pub sample_skips: Vec<AtomicCardsSkippedEntry>,
    /// Total bytes read from the underlying stream.
    pub bytes_read: u64,
}

struct LimitedCountingReader<R> {
    inner: R,
    bytes_read: u64,
    limit: u64,
    exceeded: bool,
}

impl<R: Read> LimitedCountingReader<R> {
    fn new(inner: R, max_bytes: usize) -> Self {
        Self {
            inner,
            bytes_read: 0,
            limit: max_bytes as u64,
            exceeded: false,
        }
    }
}

impl<R: Read> Read for LimitedCountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes_read = self.bytes_read.saturating_add(n as u64);
        if self.bytes_read > self.limit {
            self.exceeded = true;
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "AtomicCards stream exceeded configured byte limit",
            ));
        }
        Ok(n)
    }
}

/// Ingests an offline MTGJSON v5 `AtomicCards` JSON subset into compiled universal cards
/// using the default [`MAX_ATOMIC_CARDS_JSON_BYTES`] ceiling.
pub fn ingest_atomic_cards_json(raw: &str) -> Result<Vec<CompiledOracleCard>, OracleError> {
    ingest_atomic_cards_json_with_limit(raw, MAX_ATOMIC_CARDS_JSON_BYTES)
}

/// Ingests an offline MTGJSON v5 `AtomicCards` JSON subset with an explicit byte limit,
/// failing closed on invalid JSON, empty names, missing faces, unsupported layouts, or
/// invalid color symbols.
pub fn ingest_atomic_cards_json_with_limit(
    raw: &str,
    max_bytes: usize,
) -> Result<Vec<CompiledOracleCard>, OracleError> {
    if raw.len() > max_bytes {
        return Err(OracleError::PayloadTooLarge {
            bytes: raw.len(),
            max: max_bytes,
        });
    }
    let doc: AtomicCardsDoc = serde_json::from_str(raw)?;
    let mut compiled = Vec::with_capacity(doc.data.len());

    for (key, entries) in doc.data {
        compiled.push(compile_single_atomic_card(&key, entries, None)?);
    }

    Ok(compiled)
}

/// Streams an MTGJSON v5 `AtomicCards.json` payload from any [`Read`] source using
/// [`MAX_ATOMIC_CARDS_JSON_BYTES`], recording exotic/unrecognized layouts and malformed
/// individual cards in bounded skip counters rather than aborting the whole stream.
pub fn ingest_atomic_cards_reader<R: Read>(
    reader: R,
) -> Result<AtomicCardsBulkReport, OracleError> {
    ingest_atomic_cards_reader_with_limit(reader, MAX_ATOMIC_CARDS_JSON_BYTES)
}

/// Streams an MTGJSON v5 `AtomicCards.json` payload from any [`Read`] source with an
/// explicit maximum byte limit.
pub fn ingest_atomic_cards_reader_with_limit<R: Read>(
    reader: R,
    max_bytes: usize,
) -> Result<AtomicCardsBulkReport, OracleError> {
    struct DataMapVisitor<'a> {
        report: &'a mut AtomicCardsBulkReport,
    }

    impl<'de> Visitor<'de> for DataMapVisitor<'_> {
        type Value = ();

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("MTGJSON AtomicCards \"data\" object mapping card name to faces")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            while let Some((key, raw_entries)) =
                map.next_entry::<String, Vec<AtomicCardBulkEntry>>()?
            {
                self.report.total_seen = self.report.total_seen.saturating_add(1);
                let first_layout = raw_entries
                    .first()
                    .and_then(|e| e.layout.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("unknown")
                    .to_owned();
                let mut leadership: Option<AtomicCardsLeadershipSkills> = None;
                let mut core_entries = Vec::with_capacity(raw_entries.len());
                for item in raw_entries {
                    let (core, lead) = item.into_core_entry();
                    if leadership.is_none() {
                        leadership = lead;
                    }
                    core_entries.push(core);
                }
                match compile_single_atomic_card(&key, core_entries, leadership.as_ref()) {
                    Ok(card) => {
                        self.report.ingested_count = self.report.ingested_count.saturating_add(1);
                        self.report.cards.push(card);
                    }
                    Err(err) => {
                        self.report.skipped_count = self.report.skipped_count.saturating_add(1);
                        if matches!(err, OracleError::UnsupportedLayout { .. }) {
                            *self.report.skipped_layouts.entry(first_layout).or_insert(0) += 1;
                        }
                        if self.report.sample_skips.len() < MAX_ATOMIC_SKIP_SAMPLES {
                            self.report.sample_skips.push(AtomicCardsSkippedEntry {
                                card_name: key,
                                reason: err.to_string(),
                            });
                        }
                    }
                }
            }
            Ok(())
        }
    }

    struct DataFieldSeed<'a> {
        report: &'a mut AtomicCardsBulkReport,
    }

    impl<'de> serde::de::DeserializeSeed<'de> for DataFieldSeed<'_> {
        type Value = ();

        fn deserialize<D>(self, deserializer: D) -> Result<Self::Value, D::Error>
        where
            D: Deserializer<'de>,
        {
            deserializer.deserialize_map(DataMapVisitor {
                report: self.report,
            })
        }
    }

    struct DocVisitor {
        report: AtomicCardsBulkReport,
    }

    impl<'de> Visitor<'de> for DocVisitor {
        type Value = AtomicCardsBulkReport;

        fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
            formatter.write_str("MTGJSON v5 AtomicCards JSON object")
        }

        fn visit_map<A>(mut self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: MapAccess<'de>,
        {
            while let Some(field) = map.next_key::<String>()? {
                match field.as_str() {
                    "meta" => {
                        self.report.meta = map.next_value::<Option<serde_json::Value>>()?;
                    }
                    "data" => {
                        map.next_value_seed(DataFieldSeed {
                            report: &mut self.report,
                        })?;
                    }
                    _ => {
                        let _ = map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
            }
            Ok(self.report)
        }
    }

    let mut counting = LimitedCountingReader::new(reader, max_bytes);
    let mut report = AtomicCardsBulkReport {
        meta: None,
        cards: Vec::new(),
        total_seen: 0,
        ingested_count: 0,
        skipped_count: 0,
        skipped_layouts: BTreeMap::new(),
        sample_skips: Vec::new(),
        bytes_read: 0,
    };

    let parse_res = {
        let buf = BufReader::with_capacity(64 * 1024, &mut counting);
        let mut de = serde_json::Deserializer::from_reader(buf);
        let visitor = DocVisitor { report };
        de.deserialize_map(visitor)
    };

    if counting.exceeded {
        return Err(OracleError::PayloadTooLarge {
            bytes: usize::try_from(counting.bytes_read).unwrap_or(usize::MAX),
            max: max_bytes,
        });
    }

    report = parse_res?;
    report.bytes_read = counting.bytes_read;
    Ok(report)
}

fn compile_single_atomic_card(
    key: &str,
    entries: Vec<AtomicCardEntry>,
    leadership: Option<&AtomicCardsLeadershipSkills>,
) -> Result<CompiledOracleCard, OracleError> {
    let canonical_name = key.trim();
    if canonical_name.is_empty() {
        return Err(OracleError::EmptyCardName);
    }
    if entries.is_empty() {
        return Err(OracleError::MissingFaces {
            card_name: canonical_name.to_owned(),
        });
    }

    let layout = resolve_layout(canonical_name, &entries)?;
    let mut color_identity = ColorIdentity::EMPTY;
    let mut faces = Vec::with_capacity(entries.len());

    for entry in entries {
        for symbol in &entry.color_identity {
            let color =
                parse_color_symbol(symbol).ok_or_else(|| OracleError::InvalidColorIdentity {
                    card_name: canonical_name.to_owned(),
                    symbol: symbol.clone(),
                })?;
            color_identity = color_identity.union(ColorIdentity::from_color(color));
        }
        let face_name = entry
            .face_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| entry.name.trim())
            .to_owned();
        let parsed_mana_cost = entry
            .mana_cost
            .as_deref()
            .and_then(|cost| parse_mana_cost(&face_name, cost).ok());
        let power_toughness = parse_pt_pair(entry.power.as_deref(), entry.toughness.as_deref());

        faces.push(CardFace {
            name: face_name,
            mana_cost: entry.mana_cost,
            parsed_mana_cost,
            type_line: entry.type_line,
            structured_type_line: None,
            oracle_text: entry.text.unwrap_or_default(),
            power_toughness,
            loyalty: entry.loyalty,
            defense: entry.defense,
            keywords: entry.keywords,
        });
    }

    let is_commander_eligible = if let Some(skills) = leadership
        && skills.is_commander()
    {
        let partner = faces
            .first()
            .is_some_and(|f| f.oracle_text.to_ascii_lowercase().contains("partner"));
        if partner {
            CommanderLegality::Partner
        } else {
            CommanderLegality::Single
        }
    } else {
        infer_commander_legality(&faces)
    };
    let card = UniversalCardDef {
        id: CardDefId::new(slugify(canonical_name)),
        name: canonical_name.to_owned(),
        layout,
        faces,
        color_identity,
        is_commander_eligible,
    };
    let combined = card.combined_oracle_text();
    let (ir, metrics) = compile_oracle_text(&combined);
    Ok(CompiledOracleCard { card, ir, metrics })
}

/// Structured CR 700.2 modal spell specification parsed from oracle rules text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedModalSpell {
    /// Minimum number of modes that must be chosen (e.g. `1` for `"Choose one"`, `2` for `"Choose two"`).
    pub min_modes: usize,
    /// Maximum number of modes that may be chosen (equals `modes.len()` for `"Choose one or more"`).
    pub max_modes: usize,
    /// Whether the same mode may be selected more than once (CR 700.2d).
    pub allow_repeat: bool,
    /// Optional Entwine extra cost text (CR 702.42, e.g. `"{2}"`).
    pub entwine_cost: Option<String>,
    /// Optional Escalate per-additional-mode cost text (CR 702.120, e.g. `"{1}{R}"`).
    pub escalate_cost: Option<String>,
    /// Ordered mode option texts stripped of bullet prefixes and reminder text.
    pub modes: Vec<String>,
}

/// Parses structured CR 700.2 modal spell metadata (`Choose one`, `Choose two`,
/// `Choose one or more`, `Choose one or both`, `Entwine`, `Escalate`, and CR 700.2d repeat).
///
/// Returns `None` when `text` does not declare a modal choice block with at least one mode.
#[must_use]
pub fn parse_modal_spell_text(text: &str) -> Option<ParsedModalSpell> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();

    let mut entwine_cost: Option<String> = None;
    let mut escalate_cost: Option<String> = None;
    let mut allow_repeat = false;
    let mut header_bounds: Option<(usize, bool)> = None;
    let mut modes: Vec<String> = Vec::new();
    let mut idx = 0;

    while idx < lines.len() {
        let stripped = strip_reminder_text(lines[idx]);
        let clean = stripped.trim();
        let lower = clean.to_ascii_lowercase();

        if let Some(cost) = parse_modal_keyword_cost(clean, &lower, "entwine") {
            entwine_cost = Some(cost);
            idx += 1;
            continue;
        }
        if let Some(cost) = parse_modal_keyword_cost(clean, &lower, "escalate") {
            escalate_cost = Some(cost);
            idx += 1;
            continue;
        }

        if header_bounds.is_none()
            && let Some((min_m, max_is_all, explicit_max, repeats)) = parse_modal_header(&lower)
        {
            allow_repeat |= repeats;
            header_bounds = Some((min_m, max_is_all));
            if !max_is_all {
                // Keep explicit max encoded cleanly via subsequent resolution below.
                let _ = explicit_max;
            }
            if let Some((_, rest)) = split_dash(clean) {
                let inline_modes: Vec<String> = rest
                    .split(';')
                    .map(str::trim)
                    .filter(|part| !part.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                if !inline_modes.is_empty() {
                    modes = inline_modes;
                    idx += 1;
                    continue;
                }
            }
            let mut next = idx + 1;
            while next < lines.len() && is_bullet_line(lines[next]) {
                let mode_stripped = strip_reminder_text(strip_bullet_prefix(lines[next]));
                let mode_clean = mode_stripped.trim();
                if !mode_clean.is_empty() {
                    modes.push(mode_clean.to_owned());
                }
                next += 1;
            }
            idx = next;
            continue;
        }

        if lower.contains("same mode more than once") {
            allow_repeat = true;
        }
        idx += 1;
    }

    let (min_modes, max_is_all) = header_bounds?;
    if modes.is_empty() {
        return None;
    }
    let header_max = lines
        .iter()
        .filter_map(|line| {
            let stripped = strip_reminder_text(line);
            let lower = stripped.trim().to_ascii_lowercase();
            parse_modal_header(&lower).map(|(_, _, explicit_max, _)| explicit_max)
        })
        .next()
        .unwrap_or(min_modes);
    let max_modes = if max_is_all {
        modes.len().max(min_modes)
    } else if entwine_cost.is_some() || escalate_cost.is_some() {
        modes.len().max(header_max)
    } else {
        header_max.min(modes.len()).max(min_modes)
    };

    Some(ParsedModalSpell {
        min_modes: min_modes.min(modes.len()),
        max_modes: max_modes.min(modes.len()).max(min_modes.min(modes.len())),
        allow_repeat,
        entwine_cost,
        escalate_cost,
        modes,
    })
}

fn parse_modal_keyword_cost(clean: &str, lower: &str, keyword: &str) -> Option<String> {
    let prefix = format!("{keyword} ");
    if !lower.starts_with(&prefix) {
        return None;
    }
    let rest = clean[keyword.len()..].trim();
    if rest.is_empty() {
        return None;
    }
    // Strip trailing dash/sentence explanation if present.
    let cost_token = rest
        .split_once('\u{2014}')
        .or_else(|| rest.split_once(" - "))
        .map_or(rest, |(l, _)| l.trim());
    let cost_token = cost_token.trim_end_matches('.');
    if cost_token.is_empty() {
        None
    } else {
        Some(cost_token.to_owned())
    }
}

fn parse_modal_header(lower: &str) -> Option<(usize, bool, usize, bool)> {
    let repeats = lower.contains("same mode more than once");
    if lower.starts_with("choose one or more") {
        Some((1, true, usize::MAX, repeats))
    } else if lower.starts_with("choose one or both") {
        Some((1, false, 2, repeats))
    } else if lower.starts_with("choose four") {
        Some((4, false, 4, repeats))
    } else if lower.starts_with("choose three") {
        Some((3, false, 3, repeats))
    } else if lower.starts_with("choose two") {
        Some((2, false, 2, repeats))
    } else if lower.starts_with("choose one") {
        Some((1, false, 1, repeats))
    } else {
        None
    }
}

/// Deterministically compiles multi-line oracle rules text into typed [`OracleIr`] clauses.
#[must_use]
pub fn compile_oracle_text(text: &str) -> (Vec<OracleIr>, CoverageMetrics) {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();

    let mut ir = Vec::with_capacity(lines.len());
    let mut idx = 0;

    while idx < lines.len() {
        let line = lines[idx];
        let stripped = strip_reminder_text(line);
        if is_modal_header(stripped.trim()) {
            let mut options = Vec::new();
            let mut next = idx + 1;
            while next < lines.len() && is_bullet_line(lines[next]) {
                options.push(strip_bullet_prefix(lines[next]).to_owned());
                next += 1;
            }
            if !options.is_empty() {
                ir.push(OracleIr::ModalSpec { options });
                idx = next;
                continue;
            }
        }

        ir.push(classify_clause(line));
        idx += 1;
    }

    let metrics = CoverageMetrics::from_ir(&ir);
    (ir, metrics)
}

fn classify_clause(line: &str) -> OracleIr {
    let stripped = strip_reminder_text(line);
    let clean = stripped.trim();
    let lower = clean.to_ascii_lowercase();

    if clean.is_empty() {
        return OracleIr::FallbackClause(line.to_owned());
    }

    // 1. Subgame rules (CR 727, e.g., Shahrazad).
    if lower.contains("subgame") {
        let starting_life_rule = extract_sentence_containing(clean, "starting life")
            .or_else(|| extract_sentence_containing(clean, "library"))
            .unwrap_or_else(|| "Players play a Magic subgame using remaining libraries".to_owned());
        let penalty_rule = extract_sentence_containing(clean, "half their life")
            .or_else(|| extract_sentence_containing(clean, "loses"))
            .unwrap_or_else(|| "Subgame loser pays post-subgame penalty".to_owned());
        return OracleIr::SubgameSpec {
            starting_life_rule,
            penalty_rule,
        };
    }

    // 2. Modal single-line shorthand (`Choose one - ...`).
    if is_modal_header(clean)
        && let Some((_, rest)) = split_dash(clean)
    {
        let options: Vec<String> = rest
            .split(';')
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(ToOwned::to_owned)
            .collect();
        if !options.is_empty() {
            return OracleIr::ModalSpec { options };
        }
    }

    // 3. Delayed triggers (CR 603.7).
    if let Some(delayed) = parse_delayed_trigger(clean, &lower) {
        return delayed;
    }

    // 4. Continuous effects mapped to CR 613 layers 1..=7.
    if let Some(layer) = detect_continuous_layer(&lower) {
        return OracleIr::ContinuousLayerEffect {
            layer,
            rule: clean.to_owned(),
        };
    }

    // 5. Activated abilities (`cost: effect`) and planeswalker loyalty abilities.
    if let Some((cost, effect)) = parse_activated_ability(clean) {
        return OracleIr::ActivatedAbility { cost, effect };
    }

    // 6. Triggered abilities (`When`, `Whenever`, `At the beginning of`, Saga chapters).
    if let Some((trigger, effect)) = parse_triggered_ability(clean, &lower) {
        return OracleIr::TriggeredAbility { trigger, effect };
    }

    // 7. Cost specifications, floors, alternative/additional costs (CR 601.2f).
    if is_cost_spec(&lower) {
        return OracleIr::CostSpec(clean.to_owned());
    }

    // 8. Replacement / prevention effects (CR 614).
    if is_replacement_clause(&lower) {
        return OracleIr::ReplacementSpec(clean.to_owned());
    }

    // 9. Keyword abilities and keyword lists.
    if is_keyword_clause(clean, &lower) {
        return OracleIr::KeywordAction(clean.to_owned());
    }

    // 10. Imperative spell effects and resolution instructions.
    if is_spell_effect(&lower) {
        return OracleIr::SpellEffect(clean.to_owned());
    }

    // 11. Declarative static abilities.
    if is_static_ability(&lower) {
        return OracleIr::StaticAbility(clean.to_owned());
    }

    // 12. Honest fallback for unrecognized text.
    OracleIr::FallbackClause(clean.to_owned())
}

fn is_modal_header(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("choose one")
        || lower.starts_with("choose two")
        || lower.starts_with("choose three")
        || lower.starts_with("choose four")
        || lower.starts_with("choose one or more")
        || lower.starts_with("choose one or both")
}

fn is_bullet_line(line: &str) -> bool {
    line.starts_with('\u{2022}') || line.starts_with("- ") || line.starts_with("* ")
}

fn strip_bullet_prefix(line: &str) -> &str {
    line.trim_start_matches('\u{2022}')
        .trim_start_matches("- ")
        .trim_start_matches("* ")
        .trim()
}

fn split_dash(text: &str) -> Option<(&str, &str)> {
    text.split_once('\u{2014}')
        .or_else(|| text.split_once(" - "))
        .map(|(l, r)| (l.trim(), r.trim()))
}

fn parse_delayed_trigger(clean: &str, lower: &str) -> Option<OracleIr> {
    let is_delayed = lower.starts_with("at the beginning of the next ")
        || lower.starts_with("at the beginning of your next ")
        || lower.starts_with("at the beginning of that player's next ")
        || lower.starts_with("at the beginning of that turn's ")
        || lower.starts_with("when you next ");
    if !is_delayed {
        return None;
    }
    let (when, effect) = clean.split_once(", ").unwrap_or((clean, ""));
    Some(OracleIr::DelayedTrigger {
        when: when.trim().to_owned(),
        effect: effect.trim().to_owned(),
    })
}

fn detect_continuous_layer(lower: &str) -> Option<u8> {
    // Layer 1: Copy effects (CR 613.1a).
    if lower.contains("enter as a copy of")
        || lower.contains("enters as a copy of")
        || lower.contains("becomes a copy of")
        || lower.contains("is a copy of")
    {
        return Some(1);
    }
    // Layer 2: Control-changing effects (CR 613.1b).
    if lower.contains("gain control of")
        || lower.contains("gains control of")
        || lower.contains("you control enchanted")
        || lower.contains("you control all")
    {
        return Some(2);
    }
    // Layer 3: Text-changing effects (CR 613.1c).
    if lower.contains("change the text of")
        || lower.contains("change all instances of")
        || lower.contains("becomes the chosen creature type")
    {
        return Some(3);
    }
    // Layer 6: Ability-adding and ability-removing effects (CR 613.1f).
    // Checked before Layer 7 so Humility ("lose all abilities and have base power and toughness 1/1")
    // classifies cleanly as Layer 6 primary.
    if lower.contains("lose all abilities")
        || lower.contains("loses all abilities")
        || lower.contains("have hexproof")
        || lower.contains("has flying")
        || lower.contains("can't be blocked")
    {
        return Some(6);
    }
    // Layer 4: Type-changing effects (CR 613.1d).
    if lower.contains("nonbasic lands are mountains")
        || lower.contains("is a swamp in addition to its other land types")
        || lower.contains("are mountains")
        || lower.contains("in addition to its other types")
        || lower.contains("in addition to its other land types")
        || lower.contains("loses all other card types")
        || lower.contains("non-aura enchantment is a creature")
        || lower.contains("each other non-aura enchantment is a creature")
        || (lower.contains("is a creature with") && lower.contains("power and toughness"))
    {
        return Some(4);
    }
    // Layer 5: Color-changing effects (CR 613.1e).
    if lower.contains("in addition to their other colors")
        || lower.contains("are the chosen color")
        || lower.contains("is the chosen color")
        || lower.contains("becomes the chosen color")
        || lower.contains("all spells and permanents are ")
    {
        return Some(5);
    }
    // Layer 7: Power/toughness-changing effects (CR 613.1g).
    if lower.contains("have base power and toughness")
        || lower.contains("has base power and toughness")
        || lower.contains("power and toughness are each equal")
        || lower.contains("power and toughness are switched")
        || lower.contains("gets +")
        || lower.contains("get +")
        || lower.contains("gets -")
        || lower.contains("get -")
    {
        return Some(7);
    }
    None
}

fn parse_activated_ability(clean: &str) -> Option<(String, String)> {
    let (cost, effect) = clean.split_once(':')?;
    let cost = cost.trim();
    let effect = effect.trim();
    if cost.is_empty() || effect.is_empty() {
        return None;
    }
    let cost_lower = cost.to_ascii_lowercase();
    let is_loyalty = is_loyalty_cost(cost);
    let looks_like_cost = is_loyalty
        || cost.contains('{')
        || cost_lower.starts_with("tap ")
        || cost_lower.starts_with("sacrifice ")
        || cost_lower.starts_with("discard ")
        || cost_lower.starts_with("pay ")
        || cost_lower.starts_with("exile ")
        || cost_lower.starts_with("remove ")
        || cost_lower.starts_with("equip");
    if looks_like_cost {
        Some((cost.to_owned(), effect.to_owned()))
    } else {
        None
    }
}

fn is_loyalty_cost(cost: &str) -> bool {
    let normalized = cost.replace('\u{2212}', "-");
    let digits = normalized
        .strip_prefix('+')
        .or_else(|| normalized.strip_prefix('-'))
        .unwrap_or(&normalized);
    !digits.is_empty() && (digits == "X" || digits.chars().all(|c| c.is_ascii_digit()))
}

fn parse_triggered_ability(clean: &str, lower: &str) -> Option<(String, String)> {
    if lower.starts_with("when ")
        || lower.starts_with("whenever ")
        || lower.starts_with("at the beginning of ")
        || lower.starts_with("at the end of ")
    {
        let (trigger, effect) = clean.split_once(", ").unwrap_or((clean, ""));
        return Some((trigger.trim().to_owned(), effect.trim().to_owned()));
    }
    // Saga chapter headers such as `I - ...`, `II - ...`, `I, II - ...`, `III - ...`.
    if let Some((left, right)) = split_dash(clean)
        && is_saga_chapter_prefix(left)
    {
        return Some((format!("Chapter {left}"), right.to_owned()));
    }
    None
}

fn is_saga_chapter_prefix(prefix: &str) -> bool {
    let parts: Vec<&str> = prefix.split(',').map(str::trim).collect();
    !parts.is_empty()
        && parts
            .iter()
            .all(|part| matches!(*part, "I" | "II" | "III" | "IV" | "V" | "VI"))
}

fn is_cost_spec(lower: &str) -> bool {
    lower.starts_with("as an additional cost")
        || lower.starts_with("this spell costs")
        || lower.starts_with("mutate ")
        || lower.starts_with("morph ")
        || lower.starts_with("disguise ")
        || lower.starts_with("flashback ")
        || lower.starts_with("convoke")
        || lower.starts_with("delve")
        || lower.starts_with("entwine ")
        || lower.starts_with("escalate ")
        || lower.starts_with("alternative cost")
        || lower.contains("costs {")
        || lower.contains("cost at least")
        || lower.contains("costs less than three mana")
        || lower.contains("that would cost less than three mana")
        || lower.contains("costs three mana to cast")
        || lower.contains("rather than pay this spell's mana cost")
}

fn is_replacement_clause(lower: &str) -> bool {
    lower.contains(" instead")
        || lower.contains("if one or more")
        || lower.contains("enters tapped")
        || lower.contains("enters with ")
        || (lower.starts_with("as ") && lower.contains(" enters"))
        || lower.starts_with("if a card or token would be put")
        || lower.starts_with("if an effect would")
        || lower.starts_with("if you would ")
        || lower.starts_with("skip your ")
        || lower.contains("would be put into a graveyard")
        || lower.contains("would draw a card")
        || lower.contains("can't be countered")
}

fn is_keyword_clause(clean: &str, lower: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "flying",
        "trample",
        "flash",
        "reach",
        "deathtouch",
        "haste",
        "vigilance",
        "lifelink",
        "hexproof",
        "indestructible",
        "ward",
        "protection",
        "defender",
        "first strike",
        "double strike",
        "menace",
        "phasing",
        "daybound",
        "nightbound",
        "fuse",
        "cascade",
        "storm",
        "dredge",
        "prowess",
        "convoke",
        "delve",
        "affinity",
        "rebound",
        "overload",
        "shroud",
        "skulk",
        "fear",
        "intimidate",
        "shadow",
        "horsemanship",
        "landwalk",
    ];
    let items: Vec<&str> = lower.split(',').map(str::trim).collect();
    if !items.is_empty()
        && items.iter().all(|item| {
            let trimmed = item.trim_end_matches('.');
            KEYWORDS.iter().any(|kw| {
                trimmed == *kw
                    || trimmed
                        .strip_prefix(kw)
                        .is_some_and(|rest| rest.starts_with(' '))
            })
        })
    {
        return true;
    }
    clean.eq_ignore_ascii_case("transform") || lower.starts_with("protection from ")
}

fn is_spell_effect(lower: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "deal ",
        "deals ",
        "draw ",
        "destroy ",
        "exile ",
        "return ",
        "search your library",
        "shuffle ",
        "create ",
        "target ",
        "each player ",
        "you gain ",
        "you lose ",
        "counter target ",
        "put ",
        "reveal ",
        "choose ",
        "look at ",
        "the owner of ",
        "tap ",
        "untap ",
        "move ",
        "add ",
        "copy ",
        "sacrifice ",
        "discard ",
        "gain ",
        "lose ",
        "if you ",
        "for each ",
        "until ",
        "turn ",
        "proliferate",
        "investigate",
        "scry ",
        "surveil ",
        "mill ",
        "damage can't be prevented",
        "you may cast ",
    ];
    PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
}

fn is_static_ability(lower: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "while ",
        "each ",
        "all ",
        "creatures ",
        "players ",
        "you have ",
        "your ",
        "no ",
        "permanents ",
        "spells ",
        "equipped ",
        "enchanted ",
        "during ",
        "only ",
        "a player ",
        "if a ",
        "non",
        "can't ",
        "cards in ",
        "before you ",
        "you can't ",
        "this permanent ",
        "this creature ",
        "this artifact ",
        "this enchantment ",
        "this land ",
    ];
    PREFIXES.iter().any(|prefix| lower.starts_with(prefix))
        || lower.contains("can't change")
        || lower.contains("don't cause")
        || lower.contains("doesn't untap")
}

fn strip_reminder_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut depth = 0usize;
    for ch in line.chars() {
        match ch {
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(ch),
            _ => {}
        }
    }
    out
}

fn extract_sentence_containing(text: &str, needle: &str) -> Option<String> {
    let needle_lower = needle.to_ascii_lowercase();
    text.split('.')
        .map(str::trim)
        .find(|sentence| sentence.to_ascii_lowercase().contains(&needle_lower))
        .map(|sentence| format!("{sentence}."))
}

fn resolve_layout(card_name: &str, entries: &[AtomicCardEntry]) -> Result<CardLayout, OracleError> {
    let raw_layout = entries
        .first()
        .and_then(|entry| entry.layout.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let Some(layout_str) = raw_layout else {
        return Ok(CardLayout::Normal);
    };

    let layout = CardLayout::from_mtgjson_layout(layout_str).ok_or_else(|| {
        OracleError::UnsupportedLayout {
            card_name: card_name.to_owned(),
            layout: layout_str.to_owned(),
        }
    })?;

    // Upgrade `split` to `fuse` when any face declares Fuse.
    if layout == CardLayout::Split
        && entries.iter().any(|entry| {
            entry
                .keywords
                .iter()
                .any(|kw| kw.eq_ignore_ascii_case("fuse"))
                || entry
                    .text
                    .as_deref()
                    .is_some_and(|text| text.to_ascii_lowercase().contains("fuse"))
        })
    {
        return Ok(CardLayout::Fuse);
    }

    Ok(layout)
}

fn parse_color_symbol(symbol: &str) -> Option<Color> {
    match symbol.trim().to_ascii_uppercase().as_str() {
        "W" => Some(Color::White),
        "U" => Some(Color::Blue),
        "B" => Some(Color::Black),
        "R" => Some(Color::Red),
        "G" => Some(Color::Green),
        _ => None,
    }
}

fn parse_pt_pair(power: Option<&str>, toughness: Option<&str>) -> Option<(i32, i32)> {
    let p = power?.trim().parse::<i32>().ok()?;
    let t = toughness?.trim().parse::<i32>().ok()?;
    Some((p, t))
}

fn infer_commander_legality(faces: &[CardFace]) -> CommanderLegality {
    let Some(front) = faces.first() else {
        return CommanderLegality::NotEligible;
    };
    let type_lower = front.type_line.to_ascii_lowercase();
    let is_legendary = type_lower.split_whitespace().any(|tok| tok == "legendary");
    let is_creature = type_lower.split_whitespace().any(|tok| tok == "creature");
    let oracle_lower = front.oracle_text.to_ascii_lowercase();
    let explicit = oracle_lower.contains("can be your commander");
    let partner = oracle_lower.contains("partner");

    if (is_legendary && is_creature) || explicit {
        if partner {
            CommanderLegality::Partner
        } else {
            CommanderLegality::Single
        }
    } else {
        CommanderLegality::NotEligible
    }
}

fn slugify(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut prev_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !slug.is_empty() {
            slug.push('-');
            prev_dash = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    slug
}
