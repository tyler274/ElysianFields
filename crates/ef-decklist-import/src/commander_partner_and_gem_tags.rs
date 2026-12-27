//! Universal Commander decklist metadata enhancer covering Partner / Partner-with /
//! Friends-Forever / Choose-a-Background slot pairing validation, 5-bit WUBRG
//! color-identity pre-checking across commanders + mainboard + sideboard, and
//! lossless Lapidary gem-socket / cut-tier / intaglio tag comment round-tripping.
//!
//! Pure integer math, zero network I/O, `wasm32`-clean, reuses existing
//! `crate::normalize::{fnv1a_deck_digest, normalize_card_name}`.

use serde::{Deserialize, Serialize};

use crate::normalize::{fnv1a_deck_digest, normalize_card_name};
use crate::types::{DeckSection, DecklistFormat, ImportedDecklist};

/// 5-bit WUBRG color-identity bitmasks.
pub const CI_W: u8 = 0b00001;
pub const CI_U: u8 = 0b00010;
pub const CI_B: u8 = 0b00100;
pub const CI_R: u8 = 0b01000;
pub const CI_G: u8 = 0b10000;
pub const CI_ALL: u8 = 0b11111;

/// Prefix marking serialized Lapidary gem/protection metadata comment lines.
pub const EF_GEM_TAG_PREFIX: &str = "// EF_GEM|";

/// Maximum modeled gem sockets on a single imported card entry.
pub const MAX_GEM_SOCKETS: u8 = 6;

/// Extended Commander pairing keyword classes supported across universal imports.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImporterPartnerKind {
    Solo,
    Partner,
    PartnerWith { target_name: Option<String> },
    FriendsForever,
    ChooseABackground,
    Background,
}

/// Deterministic pairing validation result for 0, 1, or 2 command-zone cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartnerPairVerdict {
    ValidSolo,
    ValidPair,
    InvalidEmptyCommandZone,
    InvalidTooManyCommanders,
    InvalidIncompatiblePairing,
    InvalidPartnerWithMismatch,
}

impl PartnerPairVerdict {
    /// Returns `true` when the command-zone pairing is legal.
    #[must_use]
    pub const fn is_valid(self) -> bool {
        matches!(self, Self::ValidSolo | Self::ValidPair)
    }
}

/// Validates a pair of command-zone entries across Partner, Partner-with,
/// Friends-Forever, and Choose-a-Background rules.
#[must_use]
pub fn validate_commander_pairing(entries: &[(&str, &ImporterPartnerKind)]) -> PartnerPairVerdict {
    match entries {
        [] => PartnerPairVerdict::InvalidEmptyCommandZone,
        [_single] => PartnerPairVerdict::ValidSolo,
        [(name_a, kind_a), (name_b, kind_b)] => match (kind_a, kind_b) {
            (ImporterPartnerKind::Partner, ImporterPartnerKind::Partner)
            | (ImporterPartnerKind::FriendsForever, ImporterPartnerKind::FriendsForever)
            | (ImporterPartnerKind::ChooseABackground, ImporterPartnerKind::Background)
            | (ImporterPartnerKind::Background, ImporterPartnerKind::ChooseABackground) => {
                PartnerPairVerdict::ValidPair
            }
            (
                ImporterPartnerKind::PartnerWith {
                    target_name: target_a,
                },
                ImporterPartnerKind::PartnerWith {
                    target_name: target_b,
                },
            ) => {
                let norm_a = normalize_card_name(name_a);
                let norm_b = normalize_card_name(name_b);
                let a_ok = target_a
                    .as_deref()
                    .is_some_and(|t| normalize_card_name(t) == norm_b);
                let b_ok = target_b
                    .as_deref()
                    .is_some_and(|t| normalize_card_name(t) == norm_a);
                if a_ok && b_ok {
                    PartnerPairVerdict::ValidPair
                } else {
                    PartnerPairVerdict::InvalidPartnerWithMismatch
                }
            }
            _ => PartnerPairVerdict::InvalidIncompatiblePairing,
        },
        _ => PartnerPairVerdict::InvalidTooManyCommanders,
    }
}

/// Computes the 5-bit WUBRG union color identity for up to two partner commanders.
#[must_use]
pub const fn partner_union_color_identity(cmd_a_mask: u8, cmd_b_mask: u8) -> u8 {
    (cmd_a_mask | cmd_b_mask) & CI_ALL
}

/// Returns `true` when `card_mask` is a subset of the union of two commander identities.
#[must_use]
pub const fn card_within_partner_ci(cmd_a_mask: u8, cmd_b_mask: u8, card_mask: u8) -> bool {
    let allowed = partner_union_color_identity(cmd_a_mask, cmd_b_mask);
    ((card_mask & CI_ALL) & !allowed) == 0
}

/// Color-identity violation reported during pre-import checking.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorIdentityViolation {
    pub section: DeckSection,
    pub card_name: String,
    pub card_mask: u8,
    pub allowed_mask: u8,
}

/// Full 5-bit WUBRG pre-check summary across commanders, mainboard, and sideboard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorIdentityAuditReport {
    pub combined_commander_mask: u8,
    pub checked_cards: usize,
    pub violations: Vec<ColorIdentityViolation>,
    pub is_legal: bool,
}

/// Pre-checks every card in commanders, mainboard, and sideboard against the combined
/// 5-bit WUBRG color identity of up to two commanders.
#[must_use]
pub fn precheck_deck_color_identity(
    deck: &ImportedDecklist,
    cmd_a_mask: u8,
    cmd_b_mask: u8,
    card_ci_lookup: impl Fn(&str) -> u8,
) -> ColorIdentityAuditReport {
    let allowed_mask = partner_union_color_identity(cmd_a_mask, cmd_b_mask);
    let mut checked_cards = 0usize;
    let mut violations = Vec::new();

    for (section, entries) in [
        (DeckSection::Commander, &deck.commanders),
        (DeckSection::Mainboard, &deck.mainboard),
        (DeckSection::Sideboard, &deck.sideboard),
    ] {
        for entry in entries {
            checked_cards = checked_cards.saturating_add(1);
            let card_name = entry.export_name();
            let card_mask = card_ci_lookup(card_name) & CI_ALL;
            if !card_within_partner_ci(cmd_a_mask, cmd_b_mask, card_mask) {
                violations.push(ColorIdentityViolation {
                    section,
                    card_name: card_name.to_owned(),
                    card_mask,
                    allowed_mask,
                });
            }
        }
    }

    ColorIdentityAuditReport {
        combined_commander_mask: allowed_mask,
        checked_cards,
        is_legal: violations.is_empty(),
        violations,
    }
}

/// Canonical Lapidary gem cut tier tags persisted in decklist metadata comments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GemCutTierTag {
    Raw,
    Standard,
    Radiant,
    Prismatic,
    Flawless,
    Masterwork,
}

impl GemCutTierTag {
    /// Numeric cut-tier rank (`0..=5`).
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::Raw => 0,
            Self::Standard => 1,
            Self::Radiant => 2,
            Self::Prismatic => 3,
            Self::Flawless => 4,
            Self::Masterwork => 5,
        }
    }

    /// Total-function mapping from arbitrary `u8` to a valid [`GemCutTierTag`].
    #[must_use]
    pub const fn from_rank(raw: u8) -> Self {
        match raw % 6 {
            0 => Self::Raw,
            1 => Self::Standard,
            2 => Self::Radiant,
            3 => Self::Prismatic,
            4 => Self::Flawless,
            _ => Self::Masterwork,
        }
    }

    /// Lowercase ASCII slug used in comment serialization.
    #[must_use]
    pub const fn as_slug(self) -> &'static str {
        match self {
            Self::Raw => "raw",
            Self::Standard => "standard",
            Self::Radiant => "radiant",
            Self::Prismatic => "prismatic",
            Self::Flawless => "flawless",
            Self::Masterwork => "masterwork",
        }
    }

    /// Parses a lowercase ASCII cut-tier slug.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw {
            "raw" => Some(Self::Raw),
            "standard" => Some(Self::Standard),
            "radiant" => Some(Self::Radiant),
            "prismatic" => Some(Self::Prismatic),
            "flawless" => Some(Self::Flawless),
            "masterwork" => Some(Self::Masterwork),
            _ => None,
        }
    }
}

/// Pure scalar cut-tier rank round-trip helper (shared with Kani proof).
#[must_use]
pub const fn roundtrip_gem_cut_tier_rank(tier: GemCutTierTag) -> u8 {
    GemCutTierTag::from_rank(tier.rank()).rank()
}

/// Lapidary intaglio engraving tier tag preserved across decklist round-trips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioTag {
    None,
    FrontSignet,
    ReverseCharacter,
    EssexCrystal,
}

impl IntaglioTag {
    /// Lowercase ASCII slug used in comment serialization.
    #[must_use]
    pub const fn as_slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::FrontSignet => "front_signet",
            Self::ReverseCharacter => "reverse_character",
            Self::EssexCrystal => "essex_crystal",
        }
    }

    /// Parses a lowercase ASCII intaglio slug.
    #[must_use]
    pub fn from_slug(raw: &str) -> Option<Self> {
        match raw {
            "none" => Some(Self::None),
            "front_signet" => Some(Self::FrontSignet),
            "reverse_character" => Some(Self::ReverseCharacter),
            "essex_crystal" => Some(Self::EssexCrystal),
            _ => None,
        }
    }
}

/// Per-card Lapidary gem, starter-deck protection, and permanent learned-design comment tag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardGemTagMetadata {
    pub card_name: String,
    pub socket_count: u8,
    pub cut_tier: GemCutTierTag,
    pub intaglio: IntaglioTag,
    pub starter_protected: bool,
    pub learned_design_permanent: bool,
}

impl CardGemTagMetadata {
    /// Serializes this metadata into a canonical pure-ASCII comment line.
    #[must_use]
    pub fn to_comment_tag(&self) -> String {
        let sockets = if self.socket_count > MAX_GEM_SOCKETS {
            MAX_GEM_SOCKETS
        } else {
            self.socket_count
        };
        let safe_name = self.card_name.replace(['|', '\n', '\r'], " ");
        format!(
            "{EF_GEM_TAG_PREFIX}tier={}|intaglio={}|sockets={}|starter={}|design_perm={}|card={}",
            self.cut_tier.as_slug(),
            self.intaglio.as_slug(),
            sockets,
            u8::from(self.starter_protected),
            u8::from(self.learned_design_permanent),
            safe_name.trim(),
        )
    }

    /// Parses a canonical `// EF_GEM|...` comment line back into structured metadata.
    #[must_use]
    pub fn parse_comment_tag(line: &str) -> Option<Self> {
        let trimmed = line.trim();
        let rest = trimmed.strip_prefix(EF_GEM_TAG_PREFIX)?;

        let mut cut_tier = None;
        let mut intaglio = None;
        let mut socket_count = None;
        let mut starter_protected = None;
        let mut learned_design_permanent = None;
        let mut card_name = None;

        for part in rest.split('|') {
            let (key, val) = part.split_once('=')?;
            match key {
                "tier" => cut_tier = GemCutTierTag::from_slug(val),
                "intaglio" => intaglio = IntaglioTag::from_slug(val),
                "sockets" => {
                    let parsed = val.parse::<u8>().ok()?;
                    socket_count = Some(parsed.min(MAX_GEM_SOCKETS));
                }
                "starter" => {
                    starter_protected = match val {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                }
                "design_perm" => {
                    learned_design_permanent = match val {
                        "1" => Some(true),
                        "0" => Some(false),
                        _ => None,
                    };
                }
                "card" => {
                    let clean = val.trim();
                    if !clean.is_empty() {
                        card_name = Some(clean.to_owned());
                    }
                }
                _ => return None,
            }
        }

        Some(Self {
            card_name: card_name?,
            socket_count: socket_count?,
            cut_tier: cut_tier?,
            intaglio: intaglio?,
            starter_protected: starter_protected?,
            learned_design_permanent: learned_design_permanent?,
        })
    }
}

/// Combined enhancement report attached to universally imported Commander decks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderImportEnhancementReport {
    pub source_format: DecklistFormat,
    pub pairing_verdict: PartnerPairVerdict,
    pub color_identity: ColorIdentityAuditReport,
    pub gem_tags: Vec<CardGemTagMetadata>,
    pub deck_digest_u64: u64,
    pub deck_digest_hex: String,
}

/// Extracts all valid `// EF_GEM|...` tag comments from raw imported decklist text.
#[must_use]
pub fn parse_gem_tag_comments(raw_text: &str) -> Vec<CardGemTagMetadata> {
    raw_text
        .lines()
        .filter_map(CardGemTagMetadata::parse_comment_tag)
        .collect()
}

/// Builds a deterministic [`CommanderImportEnhancementReport`] reusing `fnv1a_deck_digest`.
#[must_use]
pub fn build_commander_import_report(
    deck: &ImportedDecklist,
    partner_entries: &[(&str, &ImporterPartnerKind)],
    cmd_a_mask: u8,
    cmd_b_mask: u8,
    card_ci_lookup: impl Fn(&str) -> u8,
    raw_comments_text: &str,
) -> CommanderImportEnhancementReport {
    let pairing_verdict = validate_commander_pairing(partner_entries);
    let color_identity = precheck_deck_color_identity(deck, cmd_a_mask, cmd_b_mask, card_ci_lookup);
    let gem_tags = parse_gem_tag_comments(raw_comments_text);
    let deck_digest_u64 = fnv1a_deck_digest(deck);
    let deck_digest_hex = format!("{deck_digest_u64:016x}");

    CommanderImportEnhancementReport {
        source_format: deck.source_format,
        pairing_verdict,
        color_identity,
        gem_tags,
        deck_digest_u64,
        deck_digest_hex,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that the 5-bit color-identity check against the union
    /// of two partner commanders is sound and includes both individual commanders.
    #[kani::proof]
    fn verify_partner_union_ci_sound() {
        let cmd_a: u8 = kani::any();
        let cmd_b: u8 = kani::any();
        let card: u8 = kani::any();

        let union = partner_union_color_identity(cmd_a, cmd_b);
        assert!(union == ((cmd_a | cmd_b) & CI_ALL));
        assert!(card_within_partner_ci(cmd_a, cmd_b, cmd_a));
        assert!(card_within_partner_ci(cmd_a, cmd_b, cmd_b));

        let is_legal = card_within_partner_ci(cmd_a, cmd_b, card);
        assert!(is_legal == (((card & CI_ALL) & !union) == 0));
    }

    /// Proves unconditionally that gem cut-tier rank survives total-function round-tripping
    /// and remains strictly bounded within `0..=5`.
    #[kani::proof]
    fn verify_gem_cut_tier_roundtrip_preserves_rank() {
        let raw_rank: u8 = kani::any();
        let tier = GemCutTierTag::from_rank(raw_rank);
        assert!(tier.rank() <= 5);
        assert!(roundtrip_gem_cut_tier_rank(tier) == tier.rank());
    }
}
