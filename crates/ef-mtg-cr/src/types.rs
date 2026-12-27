//! Typed identifiers, sections, entries, and keyword indices for the Comprehensive Rules.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::CrError;

/// A typed rule identifier such as `100`, `601.2`, or `903.10a`.
///
/// Derived ordering matches the natural Comprehensive Rules sequence:
/// numeric `major`, then optional numeric `sub`, then optional lowercase ASCII `letter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RuleNumber {
    /// Three-digit major rule number (`100..=999`).
    pub major: u16,
    /// Optional subrule number (for example, `Some(10)` in `903.10a`).
    pub sub: Option<u16>,
    /// Optional single lowercase ASCII subrule letter (for example, `Some('a')` in `903.10a`).
    pub letter: Option<char>,
}

impl RuleNumber {
    /// Construct a major-only rule number such as `100` or `903`.
    #[must_use]
    pub const fn major(major: u16) -> Self {
        Self {
            major,
            sub: None,
            letter: None,
        }
    }

    /// Construct a numbered subrule identifier such as `601.2`.
    #[must_use]
    pub const fn sub(major: u16, sub: u16) -> Self {
        Self {
            major,
            sub: Some(sub),
            letter: None,
        }
    }

    /// Construct a lettered subrule identifier such as `903.10a`.
    #[must_use]
    pub const fn letter(major: u16, sub: u16, letter: char) -> Self {
        Self {
            major,
            sub: Some(sub),
            letter: Some(letter),
        }
    }

    /// Return the top-level `RuleSection` containing this rule, if `major` is in `100..=999`.
    #[must_use]
    pub fn section(self) -> Option<RuleSection> {
        RuleSection::from_major(self.major)
    }
}

impl fmt::Display for RuleNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.major)?;
        if let Some(sub) = self.sub {
            write!(f, ".{sub}")?;
            if let Some(letter) = self.letter {
                write!(f, "{letter}")?;
            }
        }
        Ok(())
    }
}

impl FromStr for RuleNumber {
    type Err = CrError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        if s.is_empty() {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "empty string",
            });
        }

        let (major_str, rest) = match s.split_once('.') {
            Some((m, r)) => (m, Some(r)),
            None => (s, None),
        };

        if major_str.len() != 3 || !major_str.bytes().all(|b| b.is_ascii_digit()) {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "major rule number must be three ASCII digits",
            });
        }

        let major: u16 = major_str
            .parse()
            .map_err(|source| CrError::RuleNumberOverflow {
                input: s.to_owned(),
                source,
            })?;
        if !(100..=999).contains(&major) {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "major rule number must be in 100..=999",
            });
        }

        let Some(sub_part) = rest else {
            return Ok(Self::major(major));
        };

        if sub_part.is_empty() {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "trailing dot without subrule number",
            });
        }

        if sub_part.contains('.') {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "unexpected extra dot segment",
            });
        }

        let digit_len = sub_part.bytes().take_while(|b| b.is_ascii_digit()).count();
        if digit_len == 0 {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "subrule must start with ASCII digits",
            });
        }

        let (sub_digits, suffix) = sub_part.split_at(digit_len);
        let sub: u16 = sub_digits
            .parse()
            .map_err(|source| CrError::RuleNumberOverflow {
                input: s.to_owned(),
                source,
            })?;
        if crate::cr_section_number_and_subrule_bounds::validate_cr_subrule_pure(sub).is_err() {
            return Err(CrError::InvalidRuleNumber {
                input: s.to_owned(),
                reason: "subrule number must be in 1..=999",
            });
        }

        let letter = match suffix.len() {
            0 => None,
            1 => {
                let ch = suffix.as_bytes()[0];
                if !ch.is_ascii_lowercase() {
                    return Err(CrError::InvalidRuleNumber {
                        input: s.to_owned(),
                        reason: "subrule letter must be lowercase ASCII",
                    });
                }
                Some(ch as char)
            }
            _ => {
                return Err(CrError::InvalidRuleNumber {
                    input: s.to_owned(),
                    reason: "multi-letter subrule suffix is not supported by RuleNumber",
                });
            }
        };

        Ok(Self {
            major,
            sub: Some(sub),
            letter,
        })
    }
}

/// Top-level sections (`100`-`900`) of the official Comprehensive Rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum RuleSection {
    /// Section 1 (`100`-`199`): Game Concepts.
    GameConcepts = 100,
    /// Section 2 (`200`-`299`): Parts of a Card.
    PartsOfACard = 200,
    /// Section 3 (`300`-`399`): Card Types.
    CardTypes = 300,
    /// Section 4 (`400`-`499`): Zones.
    Zones = 400,
    /// Section 5 (`500`-`599`): Turn Structure.
    TurnStructure = 500,
    /// Section 6 (`600`-`699`): Spells, Abilities, and Effects.
    SpellsAbilitiesAndEffects = 600,
    /// Section 7 (`700`-`799`): Additional Rules.
    AdditionalRules = 700,
    /// Section 8 (`800`-`899`): Multiplayer Rules.
    MultiplayerRules = 800,
    /// Section 9 (`900`-`999`): Casual Variants.
    CasualVariants = 900,
}

impl RuleSection {
    /// All nine top-level Comprehensive Rules sections in canonical order.
    pub const ALL: [Self; 9] = [
        Self::GameConcepts,
        Self::PartsOfACard,
        Self::CardTypes,
        Self::Zones,
        Self::TurnStructure,
        Self::SpellsAbilitiesAndEffects,
        Self::AdditionalRules,
        Self::MultiplayerRules,
        Self::CasualVariants,
    ];

    /// Map a three-digit major rule number (`100..=999`) to its section.
    #[must_use]
    pub const fn from_major(major: u16) -> Option<Self> {
        match major {
            100..=199 => Some(Self::GameConcepts),
            200..=299 => Some(Self::PartsOfACard),
            300..=399 => Some(Self::CardTypes),
            400..=499 => Some(Self::Zones),
            500..=599 => Some(Self::TurnStructure),
            600..=699 => Some(Self::SpellsAbilitiesAndEffects),
            700..=799 => Some(Self::AdditionalRules),
            800..=899 => Some(Self::MultiplayerRules),
            900..=999 => Some(Self::CasualVariants),
            _ => None,
        }
    }

    /// Map a single-digit section heading number (`1..=9`) to its section.
    #[must_use]
    pub const fn from_section_number(number: u16) -> Option<Self> {
        match number {
            1 => Some(Self::GameConcepts),
            2 => Some(Self::PartsOfACard),
            3 => Some(Self::CardTypes),
            4 => Some(Self::Zones),
            5 => Some(Self::TurnStructure),
            6 => Some(Self::SpellsAbilitiesAndEffects),
            7 => Some(Self::AdditionalRules),
            8 => Some(Self::MultiplayerRules),
            9 => Some(Self::CasualVariants),
            _ => None,
        }
    }

    /// Return the base major rule number (`100`, `200`, ..., `900`) for this section.
    #[must_use]
    pub const fn base_major(self) -> u16 {
        self as u16
    }

    /// Return the official section title.
    #[must_use]
    pub const fn title(&self) -> &'static str {
        match self {
            Self::GameConcepts => "Game Concepts",
            Self::PartsOfACard => "Parts of a Card",
            Self::CardTypes => "Card Types",
            Self::Zones => "Zones",
            Self::TurnStructure => "Turn Structure",
            Self::SpellsAbilitiesAndEffects => "Spells, Abilities, and Effects",
            Self::AdditionalRules => "Additional Rules",
            Self::MultiplayerRules => "Multiplayer Rules",
            Self::CasualVariants => "Casual Variants",
        }
    }
}

impl fmt::Display for RuleSection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.title())
    }
}

/// A single Comprehensive Rules entry with any attached `Example:` lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleEntry {
    /// Typed rule identifier.
    pub number: RuleNumber,
    /// Rule text (excluding the rule number prefix and attached examples).
    pub text: String,
    /// `Example: ...` entries associated with this rule, stripped of the leading `"Example:"` prefix.
    pub examples: Vec<String>,
}

/// A Comprehensive Rules entry whose subrule suffix spans multiple letters (for example, `704.5aa`).
///
/// Stored separately so `RuleNumber` remains a compact fixed-width identifier (`major`, `sub`, `Option<char>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtendedRule {
    /// Full textual rule code (for example, `"704.5aa"`).
    pub code: String,
    /// Parent numbered subrule (for example, `704.5`).
    pub parent: RuleNumber,
    /// Multi-letter suffix beyond a single `char` (for example, `"aa"`).
    pub suffix: String,
    /// Rule text (excluding the rule code prefix and attached examples).
    pub text: String,
    /// `Example: ...` entries associated with this rule.
    pub examples: Vec<String>,
}

/// Extracted keyword actions (CR `701`) and keyword abilities (CR `702`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeywordIndex {
    /// Keyword abilities extracted from CR `702.2+` headings.
    pub abilities: BTreeMap<RuleNumber, String>,
    /// Keyword actions extracted from CR `701.2+` headings.
    pub actions: BTreeMap<RuleNumber, String>,
}

impl KeywordIndex {
    /// Build a keyword index from parsed rules.
    #[must_use]
    pub fn from_rules(rules: &BTreeMap<RuleNumber, RuleEntry>) -> Self {
        let mut actions = BTreeMap::new();
        let mut abilities = BTreeMap::new();

        for (major, target) in [(701, &mut actions), (702, &mut abilities)] {
            let start = RuleNumber::sub(major, 2);
            for (num, entry) in rules
                .range(start..)
                .take_while(|(n, _)| n.major == major)
                .filter(|(n, _)| n.letter.is_none())
            {
                let name = entry.text.trim();
                if !name.is_empty() {
                    let _ = target.insert(*num, name.to_owned());
                }
            }
        }

        Self { abilities, actions }
    }

    /// Return extracted keyword ability names in CR `702` order.
    #[must_use]
    pub fn ability_names(&self) -> Vec<String> {
        self.abilities.values().cloned().collect()
    }

    /// Return extracted keyword action names in CR `701` order.
    #[must_use]
    pub fn action_names(&self) -> Vec<String> {
        self.actions.values().cloned().collect()
    }
}
