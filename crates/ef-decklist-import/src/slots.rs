//! Commander and Companion slot detection for Partner, Partner With,
//! Choose a Background, Doctor's Companion, and Companion pairings.

use serde::{Deserialize, Serialize};

use crate::normalize::normalize_card_name;
use crate::types::{DeckEntry, ImportWarning, ImportedDecklist};

/// Role classification for an entry in the command zone or companion slot.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderSlotKind {
    /// Solo commander without pairing keyword metadata.
    Solo,
    /// Generic `Partner` commander.
    Partner,
    /// Named `Partner with <Name>` commander.
    PartnerWith { partner_name: Option<String> },
    /// Creature with `Choose a Background`.
    ChooseABackground,
    /// Enchantment with subtype `Background`.
    Background,
    /// Creature with `Doctor's companion`.
    DoctorsCompanion,
    /// Time Lord Doctor paired with a `Doctor's companion`.
    TimeLordDoctor,
    /// Companion sitting outside the starting deck.
    Companion,
    /// Multiple commanders present without explicit pairing metadata.
    MultiSlotUnknown,
}

impl CommanderSlotKind {
    /// Stable pure-ASCII label for diagnostics and UI summaries.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Solo => "Solo Commander",
            Self::Partner => "Partner",
            Self::PartnerWith { .. } => "Partner with",
            Self::ChooseABackground => "Choose a Background",
            Self::Background => "Background",
            Self::DoctorsCompanion => "Doctor's Companion",
            Self::TimeLordDoctor => "Time Lord Doctor",
            Self::Companion => "Companion",
            Self::MultiSlotUnknown => "Unclassified Multi-Commander",
        }
    }
}

/// Signal that produced a [`CommanderSlotKind`] classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlotDetectionSource {
    SectionHeader,
    CardTag,
    OracleText,
    ZoneDefault,
}

/// Single detected commander or companion slot entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedSlotEntry {
    pub name: String,
    pub normalized_name: String,
    pub slot_kind: CommanderSlotKind,
    pub source: SlotDetectionSource,
    pub line_number: Option<usize>,
}

/// Overall pairing validity verdict for a deck's commander slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderPairingVerdict {
    NoCommander,
    Solo,
    ValidPartnerPair,
    ValidPartnerWithPair,
    ValidBackgroundPair,
    ValidDoctorsCompanionPair,
    UnverifiedMultiCommander,
    IncompatiblePair { reason: String },
    TooManyCommanders { count: usize },
}

/// Structured report describing all detected commander and companion slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSlotReport {
    pub commanders: Vec<DetectedSlotEntry>,
    pub companions: Vec<DetectedSlotEntry>,
    pub pairing_verdict: CommanderPairingVerdict,
    pub warnings: Vec<ImportWarning>,
}

impl CommanderSlotReport {
    /// Returns `true` when the commander pairing is unambiguously valid (solo or valid pair).
    #[must_use]
    pub const fn is_valid_pairing(&self) -> bool {
        matches!(
            self.pairing_verdict,
            CommanderPairingVerdict::Solo
                | CommanderPairingVerdict::ValidPartnerPair
                | CommanderPairingVerdict::ValidPartnerWithPair
                | CommanderPairingVerdict::ValidBackgroundPair
                | CommanderPairingVerdict::ValidDoctorsCompanionPair
        )
    }

    /// Returns `true` when the deck has a companion slot populated.
    #[must_use]
    pub fn has_companion(&self) -> bool {
        !self.companions.is_empty()
    }
}

/// Detects commander and companion slots from deck sections, headers, and inline tags/categories.
#[must_use]
pub fn detect_commander_slots(deck: &ImportedDecklist) -> CommanderSlotReport {
    detect_commander_slots_with_oracle(deck, |_| None)
}

/// Detects commander and companion slots using both deck metadata and optional oracle text lookup.
#[must_use]
pub fn detect_commander_slots_with_oracle<F>(
    deck: &ImportedDecklist,
    oracle_lookup: F,
) -> CommanderSlotReport
where
    F: Fn(&str) -> Option<&str>,
{
    let mut commanders = Vec::new();
    let mut companions = Vec::new();
    let mut warnings = Vec::new();

    for entry in &deck.companions {
        companions.push(DetectedSlotEntry {
            name: entry.export_name().to_string(),
            normalized_name: entry.normalized_name.clone(),
            slot_kind: CommanderSlotKind::Companion,
            source: SlotDetectionSource::SectionHeader,
            line_number: entry.line_number,
        });
    }

    let total_commander_copies: usize = deck
        .commanders
        .iter()
        .fold(0_usize, |acc, e| acc.saturating_add(e.quantity as usize));
    let is_multi = total_commander_copies >= 2;

    for entry in &deck.commanders {
        let (kind, source) = classify_commander_entry(entry, is_multi, &oracle_lookup);
        for _ in 0..entry.quantity {
            commanders.push(DetectedSlotEntry {
                name: entry.export_name().to_string(),
                normalized_name: entry.normalized_name.clone(),
                slot_kind: kind.clone(),
                source,
                line_number: entry.line_number,
            });
        }
    }

    // Check mainboard entries tagged explicitly as Companion (e.g. TappedOut `#Companion`).
    for entry in &deck.mainboard {
        if entry
            .categories
            .iter()
            .any(|c| c.eq_ignore_ascii_case("companion"))
        {
            companions.push(DetectedSlotEntry {
                name: entry.export_name().to_string(),
                normalized_name: entry.normalized_name.clone(),
                slot_kind: CommanderSlotKind::Companion,
                source: SlotDetectionSource::CardTag,
                line_number: entry.line_number,
            });
        }
    }

    if companions.len() > 1 {
        warnings.push(ImportWarning::new(
            companions.get(1).and_then(|c| c.line_number),
            format!(
                "multiple companion entries detected ({}); Commander allows at most 1",
                companions.len()
            ),
            companions.get(1).map(|c| c.name.clone()),
        ));
    }

    let pairing_verdict = evaluate_pairing(&commanders, &mut warnings);

    CommanderSlotReport {
        commanders,
        companions,
        pairing_verdict,
        warnings,
    }
}

fn classify_commander_entry<F>(
    entry: &DeckEntry,
    is_multi: bool,
    oracle_lookup: &F,
) -> (CommanderSlotKind, SlotDetectionSource)
where
    F: Fn(&str) -> Option<&str>,
{
    if let Some(oracle) =
        oracle_lookup(&entry.normalized_name).or_else(|| oracle_lookup(&entry.raw_name))
        && let Some(kind) = classify_from_oracle(oracle)
    {
        return (kind, SlotDetectionSource::OracleText);
    }

    if let Some(kind) = classify_from_tags(&entry.categories) {
        return (kind, SlotDetectionSource::CardTag);
    }

    if is_multi {
        (
            CommanderSlotKind::MultiSlotUnknown,
            SlotDetectionSource::ZoneDefault,
        )
    } else {
        (CommanderSlotKind::Solo, SlotDetectionSource::ZoneDefault)
    }
}

/// Parses pairing keywords from oracle/type text.
#[must_use]
pub fn classify_from_oracle(oracle_text: &str) -> Option<CommanderSlotKind> {
    let normalized = oracle_text.replace('\u{2019}', "'");
    let lower = normalized.to_ascii_lowercase();

    if let Some(pos) = lower.find("partner with ") {
        let after = &normalized[pos + "partner with ".len()..];
        let partner = after
            .split(['(', '\n', ';', '.'])
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(normalize_card_name);
        return Some(CommanderSlotKind::PartnerWith {
            partner_name: partner,
        });
    }
    if lower.contains("choose a background") {
        return Some(CommanderSlotKind::ChooseABackground);
    }
    if lower.contains("doctor's companion") || lower.contains("doctors companion") {
        return Some(CommanderSlotKind::DoctorsCompanion);
    }
    if lower.contains("time lord") && lower.contains("doctor") {
        return Some(CommanderSlotKind::TimeLordDoctor);
    }
    if lower.contains("background")
        && (lower.contains("enchantment") || lower.contains("commander creatures you own"))
    {
        return Some(CommanderSlotKind::Background);
    }
    if lower.contains("partner") {
        return Some(CommanderSlotKind::Partner);
    }
    if lower.contains("companion -") || lower.contains("companion \u{2014}") {
        return Some(CommanderSlotKind::Companion);
    }
    None
}

/// Parses pairing keywords from inline category tags (e.g. `#Partner`, `[Background]`, `[Doctor's Companion]`).
#[must_use]
pub fn classify_from_tags(tags: &[String]) -> Option<CommanderSlotKind> {
    for raw in tags {
        let cleaned = raw.trim().replace(['_', '-'], " ").replace('\u{2019}', "'");
        let lower = cleaned.to_ascii_lowercase();

        if let Some(rest) = lower.strip_prefix("partner with:") {
            let partner = rest.trim();
            return Some(CommanderSlotKind::PartnerWith {
                partner_name: (!partner.is_empty()).then(|| normalize_card_name(partner)),
            });
        }
        if let Some(rest) = lower.strip_prefix("partner with ") {
            let partner = rest.trim();
            return Some(CommanderSlotKind::PartnerWith {
                partner_name: (!partner.is_empty()).then(|| normalize_card_name(partner)),
            });
        }
        if lower == "partner with" {
            return Some(CommanderSlotKind::PartnerWith { partner_name: None });
        }
        if lower == "choose a background" {
            return Some(CommanderSlotKind::ChooseABackground);
        }
        if lower == "background" || lower == "backgrounds" {
            return Some(CommanderSlotKind::Background);
        }
        if lower == "doctor's companion" || lower == "doctors companion" {
            return Some(CommanderSlotKind::DoctorsCompanion);
        }
        if lower == "time lord doctor" || lower == "doctor" {
            return Some(CommanderSlotKind::TimeLordDoctor);
        }
        if lower == "partner" || lower == "partners" {
            return Some(CommanderSlotKind::Partner);
        }
    }
    None
}

fn evaluate_pairing(
    commanders: &[DetectedSlotEntry],
    warnings: &mut Vec<ImportWarning>,
) -> CommanderPairingVerdict {
    match commanders.len() {
        0 => CommanderPairingVerdict::NoCommander,
        1 => CommanderPairingVerdict::Solo,
        2 => {
            let a = &commanders[0];
            let b = &commanders[1];
            match (&a.slot_kind, &b.slot_kind) {
                (CommanderSlotKind::Partner, CommanderSlotKind::Partner) => {
                    CommanderPairingVerdict::ValidPartnerPair
                }
                (
                    CommanderSlotKind::PartnerWith {
                        partner_name: name_a,
                    },
                    CommanderSlotKind::PartnerWith {
                        partner_name: name_b,
                    },
                ) => {
                    let a_ok = name_a
                        .as_deref()
                        .is_none_or(|p| p.eq_ignore_ascii_case(&b.normalized_name));
                    let b_ok = name_b
                        .as_deref()
                        .is_none_or(|p| p.eq_ignore_ascii_case(&a.normalized_name));
                    if a_ok && b_ok {
                        CommanderPairingVerdict::ValidPartnerWithPair
                    } else {
                        let reason = format!(
                            "Partner with mismatch between '{}' and '{}'",
                            a.normalized_name, b.normalized_name
                        );
                        warnings.push(ImportWarning::new(
                            b.line_number,
                            reason.clone(),
                            Some(b.name.clone()),
                        ));
                        CommanderPairingVerdict::IncompatiblePair { reason }
                    }
                }
                (CommanderSlotKind::ChooseABackground, CommanderSlotKind::Background)
                | (CommanderSlotKind::Background, CommanderSlotKind::ChooseABackground) => {
                    CommanderPairingVerdict::ValidBackgroundPair
                }
                (CommanderSlotKind::DoctorsCompanion, CommanderSlotKind::TimeLordDoctor)
                | (CommanderSlotKind::TimeLordDoctor, CommanderSlotKind::DoctorsCompanion) => {
                    CommanderPairingVerdict::ValidDoctorsCompanionPair
                }
                (CommanderSlotKind::MultiSlotUnknown, _)
                | (_, CommanderSlotKind::MultiSlotUnknown) => {
                    CommanderPairingVerdict::UnverifiedMultiCommander
                }
                (kind_a, kind_b) => {
                    let reason = format!(
                        "incompatible commander pairing: '{}' ({}) cannot pair with '{}' ({})",
                        a.normalized_name,
                        kind_a.label(),
                        b.normalized_name,
                        kind_b.label()
                    );
                    warnings.push(ImportWarning::new(
                        b.line_number,
                        reason.clone(),
                        Some(b.name.clone()),
                    ));
                    CommanderPairingVerdict::IncompatiblePair { reason }
                }
            }
        }
        count => {
            warnings.push(ImportWarning::new(
                commanders.get(2).and_then(|c| c.line_number),
                format!("found {count} commanders; Commander allows at most 2"),
                commanders.get(2).map(|c| c.name.clone()),
            ));
            CommanderPairingVerdict::TooManyCommanders { count }
        }
    }
}
