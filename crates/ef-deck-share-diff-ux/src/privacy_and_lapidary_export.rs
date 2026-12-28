//! Privacy-safe deck share codes, lapidary gem-upgrade diff badges, and
//! Arena / Moxfield / Archidekt text delta export.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! zero floating-point arithmetic, and strictly ASCII.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::base32;
use crate::codec::{
    MAX_CARD_NAME_BYTES, MAX_PAYLOAD_BYTES, MAX_SHARE_CODE_LEN, canonicalize_deck,
    decode_share_code, encode_share_code,
};
use crate::crc32::crc32_ieee;
use crate::deck_diff_conservation_and_export_bounds::sanitize_export_name_with_limit;
use crate::digest::{fnv1a_64, json_digest};
use crate::error::ShareDiffError;
use crate::types::{
    COLOR_IDENTITY_VALID_MASK, DeckCard, DeckDiffReport, DeckFormat, DeckSection, DeckSnapshot,
    DiffKind, DiffRow, SectionCounts, normalize_card_name,
};

/// Required versioned prefix for privacy-safe dual-checksum share codes.
pub const PRIVACY_SHARE_PREFIX: &str = "EFPRIV1:";

/// Current binary wire format version for privacy-safe share envelopes.
pub const PRIVACY_SHARE_VERSION: u8 = 1;

/// Placeholder deck name emitted when `HostValidationOnly` redacts metadata.
pub const REDACTED_DECK_LABEL: &str = "REDACTED";

/// Maximum roguelike gem-upgrade power bonus in basis points (`1_500` = `+15.00%`).
pub const MAX_ROGUELIKE_UPGRADE_BPS: u16 = 1_500;

/// Privacy policy governing which deck entries may leave the host boundary.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DeckSharePrivacyMode {
    /// Exposes only opaque counts, format metadata, and integrity commitments.
    /// Zero card names (including commanders) leave the owner or host boundary.
    #[default]
    HostValidationOnly,
    /// Exposes only `DeckSection::Commander` entries while hiding all 99-card
    /// (`Main`, `Sideboard`, `Maybeboard`) entries.
    RevealCommandersOnly,
    /// Exposes the complete canonicalized decklist across all sections.
    FullOpenDecklists,
}

impl DeckSharePrivacyMode {
    /// Compact wire tag for privacy-safe share envelopes.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::HostValidationOnly => 0,
            Self::RevealCommandersOnly => 1,
            Self::FullOpenDecklists => 2,
        }
    }

    /// Decodes a wire tag into a [`DeckSharePrivacyMode`].
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::HostValidationOnly),
            1 => Some(Self::RevealCommandersOnly),
            2 => Some(Self::FullOpenDecklists),
            _ => None,
        }
    }

    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 3 {
            0 => Self::HostValidationOnly,
            1 => Self::RevealCommandersOnly,
            _ => Self::FullOpenDecklists,
        }
    }

    /// Short ASCII label suitable for UI badges and exported comments.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HostValidationOnly => "host_validation_only",
            Self::RevealCommandersOnly => "reveal_commanders_only",
            Self::FullOpenDecklists => "full_open_decklists",
        }
    }
}

/// Authoritative predicate determining whether a card in `section` may be
/// exposed under `mode`.
#[must_use]
pub const fn should_include_card_in_export(
    mode: DeckSharePrivacyMode,
    section: DeckSection,
) -> bool {
    match mode {
        DeckSharePrivacyMode::HostValidationOnly => false,
        DeckSharePrivacyMode::RevealCommandersOnly => matches!(section, DeckSection::Commander),
        DeckSharePrivacyMode::FullOpenDecklists => true,
    }
}

/// Filters `cards` according to [`should_include_card_in_export`].
#[must_use]
pub fn filter_cards_for_privacy(mode: DeckSharePrivacyMode, cards: &[DeckCard]) -> Vec<DeckCard> {
    cards
        .iter()
        .filter(|card| should_include_card_in_export(mode, card.section))
        .cloned()
        .collect()
}

/// Privacy-redacted projection of a canonicalized [`DeckSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacySafeDeckExport {
    pub privacy_mode: DeckSharePrivacyMode,
    /// Section counts of the full original deck (opaque metadata).
    pub original_section_counts: SectionCounts,
    /// FNV-1a 64-bit commitment over the canonical JSON of the full original deck.
    pub deck_commitment_fnv1a64: u64,
    /// IEEE 802.3 CRC-32 commitment over the encoded full original share code.
    pub deck_commitment_crc32: u32,
    /// Projected snapshot containing strictly permitted entries only.
    pub snapshot: DeckSnapshot,
}

impl PrivacySafeDeckExport {
    /// Returns `true` when the projected snapshot strictly satisfies its
    /// [`DeckSharePrivacyMode`] visibility contract.
    #[must_use]
    pub fn satisfies_privacy_contract(&self) -> bool {
        match self.privacy_mode {
            DeckSharePrivacyMode::HostValidationOnly => {
                self.snapshot.cards.is_empty() && self.snapshot.name == REDACTED_DECK_LABEL
            }
            DeckSharePrivacyMode::RevealCommandersOnly => self
                .snapshot
                .cards
                .iter()
                .all(|card| card.section == DeckSection::Commander),
            DeckSharePrivacyMode::FullOpenDecklists => true,
        }
    }

    /// Scans the projected snapshot's deck name and card names for any forbidden
    /// canary string (case-insensitive ASCII comparison).
    #[must_use]
    pub fn leaks_any_name(&self, forbidden_names: &[&str]) -> bool {
        let deck_name_norm = normalize_card_name(&self.snapshot.name);
        for canary in forbidden_names {
            let needle = normalize_card_name(canary);
            if needle.is_empty() {
                continue;
            }
            if deck_name_norm.contains(&needle) {
                return true;
            }
            for card in &self.snapshot.cards {
                if normalize_card_name(&card.name).contains(&needle) {
                    return true;
                }
            }
        }
        false
    }
}

/// Projects `deck` into a privacy-safe export envelope honoring `mode`.
pub fn project_deck_for_privacy(
    deck: &DeckSnapshot,
    mode: DeckSharePrivacyMode,
) -> Result<PrivacySafeDeckExport, PrivacyShareError> {
    let canonical = canonicalize_deck(deck)?;
    let full_counts = compute_section_counts(&canonical.cards);
    let deck_commitment_fnv1a64 = json_digest(&canonical)?;
    let full_code = encode_share_code(&canonical)?;
    let deck_commitment_crc32 = crc32_ieee(full_code.as_bytes());

    let projected_name = match mode {
        DeckSharePrivacyMode::HostValidationOnly => REDACTED_DECK_LABEL.to_string(),
        DeckSharePrivacyMode::RevealCommandersOnly | DeckSharePrivacyMode::FullOpenDecklists => {
            canonical.name.clone()
        }
    };
    let projected_cards = filter_cards_for_privacy(mode, &canonical.cards);

    Ok(PrivacySafeDeckExport {
        privacy_mode: mode,
        original_section_counts: full_counts,
        deck_commitment_fnv1a64,
        deck_commitment_crc32,
        snapshot: DeckSnapshot {
            name: projected_name,
            format: canonical.format,
            declared_bracket: canonical.declared_bracket,
            commander_color_identity: canonical.commander_color_identity,
            cards: projected_cards,
        },
    })
}

/// Errors emitted while encoding or decoding `EFPRIV1:` tamper-evident share codes.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum PrivacyShareError {
    /// Underlying canonical deck or `EFDECK1:` codec error.
    #[error(transparent)]
    ShareCodec(#[from] ShareDiffError),

    /// Envelope string is missing the required `EFPRIV1:` prefix.
    #[error("invalid privacy share code prefix (expected '{expected}')")]
    InvalidPrefix { expected: &'static str },

    /// Envelope checksum suffix framing is malformed.
    #[error("malformed dual-checksum framing in privacy share code")]
    InvalidChecksumFormat,

    /// Outer IEEE CRC-32 verification failed.
    #[error("CRC-32 mismatch: expected {expected:08X}, found {actual:08X}")]
    Crc32Mismatch { expected: u32, actual: u32 },

    /// Outer FNV-1a 64-bit verification failed.
    #[error("FNV-1a 64-bit mismatch: expected {expected:016X}, found {actual:016X}")]
    Fnv1aMismatch { expected: u64, actual: u64 },

    /// Envelope wire version byte is unsupported.
    #[error("unsupported privacy share version {actual} (supported: {supported})")]
    UnsupportedVersion { actual: u8, supported: u8 },

    /// Envelope carried an unrecognized privacy mode discriminator.
    #[error("invalid privacy mode discriminator {value}")]
    InvalidPrivacyTag { value: u8 },

    /// Decoded envelope attempted to smuggle cards disallowed by its privacy mode.
    #[error("privacy invariant violation under mode '{mode}'")]
    PrivacyInvariantViolation { mode: &'static str },
}

/// Encodes `deck` into a tamper-evident dual-checksum share code:
/// `EFPRIV1:<base32>-<crc32hex8>-<fnv1a64hex16>`.
///
/// The inner payload carries ONLY the privacy-projected snapshot, so secret
/// cards are never present on the wire under `HostValidationOnly` or
/// `RevealCommandersOnly`.
pub fn encode_privacy_share_code(
    deck: &DeckSnapshot,
    mode: DeckSharePrivacyMode,
) -> Result<String, PrivacyShareError> {
    let export = project_deck_for_privacy(deck, mode)?;
    if !export.satisfies_privacy_contract() {
        return Err(PrivacyShareError::PrivacyInvariantViolation { mode: mode.label() });
    }

    let inner_code = encode_share_code(&export.snapshot)?;
    let inner_bytes = inner_code.as_bytes();

    let mut payload = Vec::with_capacity(32 + inner_bytes.len());
    payload.push(PRIVACY_SHARE_VERSION);
    payload.push(export.privacy_mode.tag());
    payload.push(export.snapshot.format.tag());
    payload.push(export.snapshot.declared_bracket.unwrap_or(0));
    payload.push(export.snapshot.commander_color_identity);

    write_varint(&mut payload, export.original_section_counts.commander);
    write_varint(&mut payload, export.original_section_counts.main);
    write_varint(&mut payload, export.original_section_counts.sideboard);
    write_varint(&mut payload, export.original_section_counts.maybeboard);

    payload.extend_from_slice(&export.deck_commitment_fnv1a64.to_be_bytes());
    payload.extend_from_slice(&export.deck_commitment_crc32.to_be_bytes());

    write_varint(&mut payload, inner_bytes.len() as u32);
    payload.extend_from_slice(inner_bytes);

    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(ShareDiffError::PayloadTooLarge {
            actual: payload.len(),
            max: MAX_PAYLOAD_BYTES,
        }
        .into());
    }

    let encoded_payload = base32::encode_unpadded(&payload);
    let mut code =
        String::with_capacity(PRIVACY_SHARE_PREFIX.len() + encoded_payload.len() + 1 + 8 + 1 + 16);
    code.push_str(PRIVACY_SHARE_PREFIX);
    code.push_str(&encoded_payload);

    let crc = crc32_ieee(code.as_bytes());
    code.push('-');
    push_hex_u32_upper(&mut code, crc);

    let fnv = fnv1a_64(code.as_bytes());
    code.push('-');
    push_hex_u64_upper(&mut code, fnv);

    if code.len() > MAX_SHARE_CODE_LEN {
        return Err(ShareDiffError::ShareCodeTooLarge {
            actual: code.len(),
            max: MAX_SHARE_CODE_LEN,
        }
        .into());
    }

    Ok(code)
}

/// Decodes and strictly verifies an `EFPRIV1:<base32>-<crc32hex8>-<fnv1a64hex16>`
/// privacy-safe share code. Fails closed on any bit flip, checksum mismatch, or
/// privacy-contract violation.
pub fn decode_privacy_share_code(input: &str) -> Result<PrivacySafeDeckExport, PrivacyShareError> {
    let trimmed = input.trim();
    if trimmed.len() > MAX_SHARE_CODE_LEN {
        return Err(ShareDiffError::ShareCodeTooLarge {
            actual: trimmed.len(),
            max: MAX_SHARE_CODE_LEN,
        }
        .into());
    }

    let body =
        trimmed
            .strip_prefix(PRIVACY_SHARE_PREFIX)
            .ok_or(PrivacyShareError::InvalidPrefix {
                expected: PRIVACY_SHARE_PREFIX,
            })?;

    let (without_fnv, fnv_hex) = body
        .rsplit_once('-')
        .ok_or(PrivacyShareError::InvalidChecksumFormat)?;
    let (b32_payload, crc_hex) = without_fnv
        .rsplit_once('-')
        .ok_or(PrivacyShareError::InvalidChecksumFormat)?;

    if b32_payload.contains('-') || crc_hex.len() != 8 || fnv_hex.len() != 16 {
        return Err(PrivacyShareError::InvalidChecksumFormat);
    }

    let provided_crc = parse_hex_u32_upper(crc_hex)?;
    let provided_fnv = parse_hex_u64_upper(fnv_hex)?;

    let crc_cover_len = PRIVACY_SHARE_PREFIX.len() + b32_payload.len();
    let expected_crc = crc32_ieee(&trimmed.as_bytes()[..crc_cover_len]);
    if provided_crc != expected_crc {
        return Err(PrivacyShareError::Crc32Mismatch {
            expected: expected_crc,
            actual: provided_crc,
        });
    }

    let fnv_cover_len = crc_cover_len + 1 + crc_hex.len();
    let expected_fnv = fnv1a_64(&trimmed.as_bytes()[..fnv_cover_len]);
    if provided_fnv != expected_fnv {
        return Err(PrivacyShareError::Fnv1aMismatch {
            expected: expected_fnv,
            actual: provided_fnv,
        });
    }

    let payload = base32::decode_unpadded(b32_payload)?;
    if payload.len() > MAX_PAYLOAD_BYTES {
        return Err(ShareDiffError::PayloadTooLarge {
            actual: payload.len(),
            max: MAX_PAYLOAD_BYTES,
        }
        .into());
    }

    let mut cursor = ByteCursor::new(&payload);
    let version = cursor.read_u8("version")?;
    if version != PRIVACY_SHARE_VERSION {
        return Err(PrivacyShareError::UnsupportedVersion {
            actual: version,
            supported: PRIVACY_SHARE_VERSION,
        });
    }

    let privacy_tag = cursor.read_u8("privacy_mode")?;
    let privacy_mode = DeckSharePrivacyMode::from_tag(privacy_tag)
        .ok_or(PrivacyShareError::InvalidPrivacyTag { value: privacy_tag })?;

    let format_tag = cursor.read_u8("format")?;
    let format = DeckFormat::from_tag(format_tag)
        .ok_or(ShareDiffError::InvalidFormatTag { value: format_tag })?;

    let bracket_raw = cursor.read_u8("declared_bracket")?;
    let declared_bracket = match bracket_raw {
        0 => None,
        1..=5 => Some(bracket_raw),
        other => return Err(ShareDiffError::InvalidBracket { actual: other }.into()),
    };

    let commander_color_identity = cursor.read_u8("commander_color_identity")?;
    let invalid_ci_bits = commander_color_identity & !COLOR_IDENTITY_VALID_MASK;
    if invalid_ci_bits != 0 {
        return Err(ShareDiffError::InvalidFlagBits {
            field: "commander_color_identity",
            bits: invalid_ci_bits,
        }
        .into());
    }

    let original_section_counts = SectionCounts {
        commander: cursor.read_varint("count_commander")?,
        main: cursor.read_varint("count_main")?,
        sideboard: cursor.read_varint("count_sideboard")?,
        maybeboard: cursor.read_varint("count_maybeboard")?,
    };

    let fnv_slice = cursor.read_bytes(8, "deck_commitment_fnv1a64")?;
    let fnv_bytes: [u8; 8] = match fnv_slice {
        &[b0, b1, b2, b3, b4, b5, b6, b7] => [b0, b1, b2, b3, b4, b5, b6, b7],
        _ => {
            return Err(ShareDiffError::TruncatedPayload {
                field: "deck_commitment_fnv1a64",
            }
            .into());
        }
    };
    let deck_commitment_fnv1a64 = u64::from_be_bytes(fnv_bytes);

    let crc_slice = cursor.read_bytes(4, "deck_commitment_crc32")?;
    let crc_bytes: [u8; 4] = match crc_slice {
        &[b0, b1, b2, b3] => [b0, b1, b2, b3],
        _ => {
            return Err(ShareDiffError::TruncatedPayload {
                field: "deck_commitment_crc32",
            }
            .into());
        }
    };
    let deck_commitment_crc32 = u32::from_be_bytes(crc_bytes);

    let inner_len = cursor.read_varint("inner_share_code_len")? as usize;
    let inner_bytes = cursor.read_bytes(inner_len, "inner_share_code")?;
    let inner_str =
        std::str::from_utf8(inner_bytes).map_err(|err| ShareDiffError::InvalidUtf8 {
            field: "inner_share_code",
            valid_up_to: err.valid_up_to(),
        })?;

    if cursor.remaining() != 0 {
        return Err(ShareDiffError::TrailingBytes {
            remaining: cursor.remaining(),
        }
        .into());
    }

    let snapshot = decode_share_code(inner_str)?;
    if snapshot.format != format
        || snapshot.declared_bracket != declared_bracket
        || snapshot.commander_color_identity != commander_color_identity
    {
        return Err(PrivacyShareError::PrivacyInvariantViolation {
            mode: privacy_mode.label(),
        });
    }

    let export = PrivacySafeDeckExport {
        privacy_mode,
        original_section_counts,
        deck_commitment_fnv1a64,
        deck_commitment_crc32,
        snapshot,
    };

    if !export.satisfies_privacy_contract() {
        return Err(PrivacyShareError::PrivacyInvariantViolation {
            mode: privacy_mode.label(),
        });
    }

    Ok(export)
}

/// Legality mode controlling whether Lapidary gem upgrades confer gameplay
/// power deltas in exported diffs.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum ExportLegalityMode {
    /// Strict competitive play: gem/intaglio upgrades are cosmetic only and
    /// MUST report `0` power delta BPS.
    #[default]
    CompetitiveStrict,
    /// Roguelike extraction play: gem/intaglio upgrades report bounded power
    /// deltas capped at [`MAX_ROGUELIKE_UPGRADE_BPS`].
    RoguelikeExtraction,
}

impl ExportLegalityMode {
    /// Short ASCII label for exported badge text.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CompetitiveStrict => "competitive_strict",
            Self::RoguelikeExtraction => "roguelike_extraction",
        }
    }
}

/// Lapidary gemstone cut quality tier matching the bench quality ladder.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum GemCutTier {
    #[default]
    Raw,
    Standard,
    Fine,
    Radiant,
    Prismatic,
    Flawless,
}

impl GemCutTier {
    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 6 {
            0 => Self::Raw,
            1 => Self::Standard,
            2 => Self::Fine,
            3 => Self::Radiant,
            4 => Self::Prismatic,
            _ => Self::Flawless,
        }
    }

    /// Display label for badges.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Raw => "Raw",
            Self::Standard => "Standard",
            Self::Fine => "Fine",
            Self::Radiant => "Radiant",
            Self::Prismatic => "Prismatic",
            Self::Flawless => "Flawless",
        }
    }

    /// Raw roguelike power contribution in basis points before legality gating.
    #[must_use]
    pub const fn raw_bonus_bps(self) -> u16 {
        match self {
            Self::Raw => 0,
            Self::Standard => 150,
            Self::Fine => 350,
            Self::Radiant => 600,
            Self::Prismatic => 950,
            Self::Flawless => 1_200,
        }
    }
}

/// Lapidary intaglio carving tier matching the bench carving ladder.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum IntaglioGrade {
    #[default]
    None,
    FrontSignet,
    ReversePavilion,
    EssexCrystalMasterwork,
}

impl IntaglioGrade {
    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(value: u8) -> Self {
        match value % 4 {
            0 => Self::None,
            1 => Self::FrontSignet,
            2 => Self::ReversePavilion,
            _ => Self::EssexCrystalMasterwork,
        }
    }

    /// Display label for badges.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::None => "Uncarved",
            Self::FrontSignet => "Front Signet",
            Self::ReversePavilion => "Reverse Pavilion",
            Self::EssexCrystalMasterwork => "Essex Masterwork",
        }
    }

    /// Raw roguelike power contribution in basis points before legality gating.
    #[must_use]
    pub const fn raw_bonus_bps(self) -> u16 {
        match self {
            Self::None => 0,
            Self::FrontSignet => 100,
            Self::ReversePavilion => 200,
            Self::EssexCrystalMasterwork => 300,
        }
    }
}

/// Effective single-card power bonus in basis points under `mode`.
///
/// Always returns `0` under [`ExportLegalityMode::CompetitiveStrict`], and is
/// bounded to `0..=MAX_ROGUELIKE_UPGRADE_BPS` under
/// [`ExportLegalityMode::RoguelikeExtraction`].
#[must_use]
pub const fn effective_upgrade_power_bps(
    mode: ExportLegalityMode,
    cut: GemCutTier,
    intaglio: IntaglioGrade,
) -> u16 {
    match mode {
        ExportLegalityMode::CompetitiveStrict => 0,
        ExportLegalityMode::RoguelikeExtraction => {
            let sum = cut.raw_bonus_bps().saturating_add(intaglio.raw_bonus_bps());
            if sum > MAX_ROGUELIKE_UPGRADE_BPS {
                MAX_ROGUELIKE_UPGRADE_BPS
            } else {
                sum
            }
        }
    }
}

/// Signed single-card power delta (`after - before`) in basis points under `mode`.
///
/// Guaranteed to return `0` for all inputs under
/// [`ExportLegalityMode::CompetitiveStrict`].
#[must_use]
pub const fn compute_upgrade_power_delta_bps(
    mode: ExportLegalityMode,
    before_cut: GemCutTier,
    before_intaglio: IntaglioGrade,
    after_cut: GemCutTier,
    after_intaglio: IntaglioGrade,
) -> i32 {
    match mode {
        ExportLegalityMode::CompetitiveStrict => 0,
        ExportLegalityMode::RoguelikeExtraction => {
            let before = effective_upgrade_power_bps(mode, before_cut, before_intaglio) as i32;
            let after = effective_upgrade_power_bps(mode, after_cut, after_intaglio) as i32;
            after - before
        }
    }
}

/// Lapidary gem/intaglio state attached to a single card slot for upgrade diffing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryCardUpgrade {
    pub section: DeckSection,
    pub card_name: String,
    pub cut_tier: GemCutTier,
    pub intaglio_grade: IntaglioGrade,
}

impl LapidaryCardUpgrade {
    /// Constructs a new upgrade record.
    #[must_use]
    pub fn new(
        section: DeckSection,
        card_name: impl Into<String>,
        cut_tier: GemCutTier,
        intaglio_grade: IntaglioGrade,
    ) -> Self {
        Self {
            section,
            card_name: card_name.into(),
            cut_tier,
            intaglio_grade,
        }
    }
}

/// Classification for a card's lapidary upgrade diff badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LapidaryDiffKind {
    Added,
    Removed,
    Upgraded,
    Downgraded,
    CosmeticOnly,
    Unchanged,
}

/// Export-ready badge summarizing a card's lapidary gem and intaglio change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryUpgradeDiffBadge {
    pub section: DeckSection,
    pub card_name: String,
    pub normalized_name: String,
    pub kind: LapidaryDiffKind,
    pub before_cut: Option<GemCutTier>,
    pub after_cut: Option<GemCutTier>,
    pub before_intaglio: Option<IntaglioGrade>,
    pub after_intaglio: Option<IntaglioGrade>,
    /// Power delta in basis points (`0` guaranteed under `CompetitiveStrict`).
    pub power_delta_bps: i32,
    pub cosmetic_changed: bool,
    pub badge_label: String,
}

/// Aggregated lapidary upgrade diff across two deck snapshots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LapidaryDeckDiffSummary {
    pub legality_mode: ExportLegalityMode,
    /// Net deck-wide power delta in basis points (`0` under `CompetitiveStrict`).
    pub total_power_delta_bps: i64,
    pub upgraded_count: u32,
    pub downgraded_count: u32,
    pub cosmetic_only_count: u32,
    pub badges: Vec<LapidaryUpgradeDiffBadge>,
}

/// Computes deterministic lapidary gem-upgrade diff badges between `before` and `after`.
///
/// Under [`ExportLegalityMode::CompetitiveStrict`], every badge's
/// `power_delta_bps` and `total_power_delta_bps` are strictly `0`, while visual
/// cut/intaglio transitions are preserved as [`LapidaryDiffKind::CosmeticOnly`].
#[must_use]
pub fn diff_lapidary_upgrades(
    mode: ExportLegalityMode,
    before: &[LapidaryCardUpgrade],
    after: &[LapidaryCardUpgrade],
) -> LapidaryDeckDiffSummary {
    let mut before_map: BTreeMap<(DeckSection, String), &LapidaryCardUpgrade> = BTreeMap::new();
    for item in before {
        before_map.insert((item.section, normalize_card_name(&item.card_name)), item);
    }

    let mut after_map: BTreeMap<(DeckSection, String), &LapidaryCardUpgrade> = BTreeMap::new();
    for item in after {
        after_map.insert((item.section, normalize_card_name(&item.card_name)), item);
    }

    let mut keys: BTreeMap<(DeckSection, String), ()> = BTreeMap::new();
    for key in before_map.keys() {
        keys.insert(key.clone(), ());
    }
    for key in after_map.keys() {
        keys.insert(key.clone(), ());
    }

    let mut badges = Vec::with_capacity(keys.len());
    let mut total_power_delta_bps: i64 = 0;
    let mut upgraded_count: u32 = 0;
    let mut downgraded_count: u32 = 0;
    let mut cosmetic_only_count: u32 = 0;

    for (section, norm) in keys.into_keys() {
        let key = (section, norm.clone());
        let lhs = before_map.get(&key).copied();
        let rhs = after_map.get(&key).copied();

        let (card_name, kind, power_delta_bps, cosmetic_changed, badge_label) = match (lhs, rhs) {
            (Some(b), Some(a)) => {
                let visual_changed =
                    b.cut_tier != a.cut_tier || b.intaglio_grade != a.intaglio_grade;
                let delta = compute_upgrade_power_delta_bps(
                    mode,
                    b.cut_tier,
                    b.intaglio_grade,
                    a.cut_tier,
                    a.intaglio_grade,
                );
                let kind = if delta > 0 {
                    upgraded_count = upgraded_count.saturating_add(1);
                    LapidaryDiffKind::Upgraded
                } else if delta < 0 {
                    downgraded_count = downgraded_count.saturating_add(1);
                    LapidaryDiffKind::Downgraded
                } else if visual_changed {
                    cosmetic_only_count = cosmetic_only_count.saturating_add(1);
                    LapidaryDiffKind::CosmeticOnly
                } else {
                    LapidaryDiffKind::Unchanged
                };
                let label = format_upgrade_badge_label(
                    mode,
                    kind,
                    b.cut_tier,
                    b.intaglio_grade,
                    a.cut_tier,
                    a.intaglio_grade,
                    delta,
                );
                (a.card_name.clone(), kind, delta, visual_changed, label)
            }
            (None, Some(a)) => {
                let delta = compute_upgrade_power_delta_bps(
                    mode,
                    GemCutTier::Raw,
                    IntaglioGrade::None,
                    a.cut_tier,
                    a.intaglio_grade,
                );
                let visual =
                    a.cut_tier != GemCutTier::Raw || a.intaglio_grade != IntaglioGrade::None;
                if mode == ExportLegalityMode::CompetitiveStrict && visual {
                    cosmetic_only_count = cosmetic_only_count.saturating_add(1);
                } else if delta > 0 {
                    upgraded_count = upgraded_count.saturating_add(1);
                }
                let label = format!(
                    "[GEM+] {}/{} ({:+} bps{})",
                    a.cut_tier.display_name(),
                    a.intaglio_grade.display_name(),
                    delta,
                    if mode == ExportLegalityMode::CompetitiveStrict {
                        " COSMETIC ONLY"
                    } else {
                        ""
                    }
                );
                (
                    a.card_name.clone(),
                    LapidaryDiffKind::Added,
                    delta,
                    visual,
                    label,
                )
            }
            (Some(b), None) => {
                let delta = compute_upgrade_power_delta_bps(
                    mode,
                    b.cut_tier,
                    b.intaglio_grade,
                    GemCutTier::Raw,
                    IntaglioGrade::None,
                );
                let visual =
                    b.cut_tier != GemCutTier::Raw || b.intaglio_grade != IntaglioGrade::None;
                if delta < 0 {
                    downgraded_count = downgraded_count.saturating_add(1);
                }
                let label = format!(
                    "[GEM-] {}/{} ({:+} bps{})",
                    b.cut_tier.display_name(),
                    b.intaglio_grade.display_name(),
                    delta,
                    if mode == ExportLegalityMode::CompetitiveStrict {
                        " COSMETIC ONLY"
                    } else {
                        ""
                    }
                );
                (
                    b.card_name.clone(),
                    LapidaryDiffKind::Removed,
                    delta,
                    visual,
                    label,
                )
            }
            (None, None) => continue,
        };

        total_power_delta_bps = total_power_delta_bps.saturating_add(i64::from(power_delta_bps));
        badges.push(LapidaryUpgradeDiffBadge {
            section,
            card_name,
            normalized_name: norm,
            kind,
            before_cut: lhs.map(|item| item.cut_tier),
            after_cut: rhs.map(|item| item.cut_tier),
            before_intaglio: lhs.map(|item| item.intaglio_grade),
            after_intaglio: rhs.map(|item| item.intaglio_grade),
            power_delta_bps,
            cosmetic_changed,
            badge_label,
        });
    }

    if mode == ExportLegalityMode::CompetitiveStrict {
        total_power_delta_bps = 0;
    }

    LapidaryDeckDiffSummary {
        legality_mode: mode,
        total_power_delta_bps,
        upgraded_count,
        downgraded_count,
        cosmetic_only_count,
        badges,
    }
}

fn format_upgrade_badge_label(
    mode: ExportLegalityMode,
    kind: LapidaryDiffKind,
    before_cut: GemCutTier,
    before_intaglio: IntaglioGrade,
    after_cut: GemCutTier,
    after_intaglio: IntaglioGrade,
    delta_bps: i32,
) -> String {
    let suffix = if mode == ExportLegalityMode::CompetitiveStrict {
        " COSMETIC ONLY"
    } else {
        ""
    };
    match kind {
        LapidaryDiffKind::Unchanged => {
            format!(
                "[GEM=] {}/{} ({:+} bps{suffix})",
                after_cut.display_name(),
                after_intaglio.display_name(),
                delta_bps
            )
        }
        LapidaryDiffKind::CosmeticOnly => {
            format!(
                "[GEM~] {}/{} -> {}/{} ({:+} bps{suffix})",
                before_cut.display_name(),
                before_intaglio.display_name(),
                after_cut.display_name(),
                after_intaglio.display_name(),
                delta_bps
            )
        }
        LapidaryDiffKind::Upgraded => {
            format!(
                "[GEM^] {}/{} -> {}/{} ({:+} bps{suffix})",
                before_cut.display_name(),
                before_intaglio.display_name(),
                after_cut.display_name(),
                after_intaglio.display_name(),
                delta_bps
            )
        }
        LapidaryDiffKind::Downgraded => {
            format!(
                "[GEMv] {}/{} -> {}/{} ({:+} bps{suffix})",
                before_cut.display_name(),
                before_intaglio.display_name(),
                after_cut.display_name(),
                after_intaglio.display_name(),
                delta_bps
            )
        }
        LapidaryDiffKind::Added | LapidaryDiffKind::Removed => {
            format!(
                "[GEM] {}/{} ({:+} bps{suffix})",
                after_cut.display_name(),
                after_intaglio.display_name(),
                delta_bps
            )
        }
    }
}

/// External decklist text formats supported for import/export and delta notes.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum DeckTextExportFormat {
    /// MTG Arena plain-text decklist syntax (`Commander`, `Deck`, `Sideboard`).
    #[default]
    Arena,
    /// Moxfield plain-text decklist syntax (`COMMANDER:`, `DECK:`, `SIDEBOARD:`).
    Moxfield,
    /// Archidekt plain-text decklist syntax (`[Commander]`, `[Main]`, `[Sideboard]`).
    Archidekt,
}

impl DeckTextExportFormat {
    /// Short ASCII label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Arena => "arena",
            Self::Moxfield => "moxfield",
            Self::Archidekt => "archidekt",
        }
    }

    fn section_header(self, section: DeckSection) -> &'static str {
        match (self, section) {
            (Self::Arena, DeckSection::Commander) => "Commander",
            (Self::Arena, DeckSection::Main) => "Deck",
            (Self::Arena, DeckSection::Sideboard) => "Sideboard",
            (Self::Arena, DeckSection::Maybeboard) => "Maybeboard",
            (Self::Moxfield, DeckSection::Commander) => "COMMANDER:",
            (Self::Moxfield, DeckSection::Main) => "DECK:",
            (Self::Moxfield, DeckSection::Sideboard) => "SIDEBOARD:",
            (Self::Moxfield, DeckSection::Maybeboard) => "MAYBEBOARD:",
            (Self::Archidekt, DeckSection::Commander) => "[Commander]",
            (Self::Archidekt, DeckSection::Main) => "[Main]",
            (Self::Archidekt, DeckSection::Sideboard) => "[Sideboard]",
            (Self::Archidekt, DeckSection::Maybeboard) => "[Maybeboard]",
        }
    }

    fn comment_prefix(self) -> &'static str {
        match self {
            Self::Arena => "//",
            Self::Moxfield => "//",
            Self::Archidekt => "#",
        }
    }
}

/// Formats a [`PrivacySafeDeckExport`] into importable Arena, Moxfield, or
/// Archidekt plain-text syntax while honoring its privacy contract.
#[must_use]
pub fn format_privacy_deck_text(
    export: &PrivacySafeDeckExport,
    format: DeckTextExportFormat,
) -> String {
    let comment = format.comment_prefix();
    let mut out = String::new();
    out.push_str(&format!(
        "{comment} Format: {} | Privacy: {} | Commitment: {:016X}/{:08X}\n",
        format.label(),
        export.privacy_mode.label(),
        export.deck_commitment_fnv1a64,
        export.deck_commitment_crc32
    ));
    out.push_str(&format!(
        "{comment} Original counts: commander={} main={} sideboard={} maybeboard={}\n",
        export.original_section_counts.commander,
        export.original_section_counts.main,
        export.original_section_counts.sideboard,
        export.original_section_counts.maybeboard
    ));

    if export.privacy_mode == DeckSharePrivacyMode::HostValidationOnly {
        out.push_str(&format!(
            "{comment} Decklist redacted ({})\n",
            REDACTED_DECK_LABEL
        ));
        return out;
    }

    let mut emitted_hidden_note = false;
    for section in DeckSection::ALL {
        if !should_include_card_in_export(export.privacy_mode, section) {
            if !emitted_hidden_note {
                out.push_str(&format!(
                    "{comment} Non-commander sections redacted under {}\n",
                    export.privacy_mode.label()
                ));
                emitted_hidden_note = true;
            }
            continue;
        }
        let section_cards: Vec<&DeckCard> = export
            .snapshot
            .cards
            .iter()
            .filter(|card| card.section == section)
            .collect();
        if section_cards.is_empty() {
            continue;
        }
        out.push('\n');
        out.push_str(format.section_header(section));
        out.push('\n');
        for card in section_cards {
            let safe_name = sanitize_privacy_export_name(&card.name);
            match format {
                DeckTextExportFormat::Arena => {
                    out.push_str(&format!("{} {}\n", card.quantity, safe_name));
                }
                DeckTextExportFormat::Moxfield => {
                    out.push_str(&format!("{} {}\n", card.quantity, safe_name));
                }
                DeckTextExportFormat::Archidekt => {
                    out.push_str(&format!(
                        "{}x {} [{}]\n",
                        card.quantity,
                        safe_name,
                        section.label()
                    ));
                }
            }
        }
    }
    out
}

/// Formats a [`DeckDiffReport`] as an Arena, Moxfield, or Archidekt delta
/// text block honoring `privacy_mode`.
///
/// Under [`DeckSharePrivacyMode::HostValidationOnly`], zero card names are
/// emitted (including commanders). Under
/// [`DeckSharePrivacyMode::RevealCommandersOnly`], only `Commander`-section
/// rows are emitted; non-commander rows are collapsed into a single opaque count.
#[must_use]
pub fn format_deck_delta_text(
    report: &DeckDiffReport,
    format: DeckTextExportFormat,
    privacy_mode: DeckSharePrivacyMode,
) -> String {
    let comment = format.comment_prefix();
    let mut out = String::new();
    out.push_str(&format!(
        "{comment} Delta Export: {} | Privacy: {}\n",
        format.label(),
        privacy_mode.label()
    ));
    out.push_str(&format!(
        "{comment} Cards: {} -> {} ({:+}) | Playable: {} -> {} ({:+}) | AvgMV x100: {} -> {} ({:+})\n",
        report.summary.total_card_count_before,
        report.summary.total_card_count_after,
        report.summary.total_card_count_delta,
        report.summary.playable_count_before,
        report.summary.playable_count_after,
        report.summary.playable_count_delta,
        report.summary.avg_mv_x100_before,
        report.summary.avg_mv_x100_after,
        report.summary.avg_mv_x100_delta
    ));
    out.push_str(&format!(
        "{comment} Digests: before={:016X} after={:016X} diff={:016X}\n",
        report.before_digest, report.after_digest, report.diff_digest
    ));

    if privacy_mode == DeckSharePrivacyMode::HostValidationOnly {
        out.push_str(&format!(
            "{comment} Redacted delta rows: {} ({})\n",
            report.rows.len(),
            REDACTED_DECK_LABEL
        ));
        return out;
    }

    let mut redacted_rows: usize = 0;
    for section in DeckSection::ALL {
        let mut section_rows: Vec<&DiffRow> = Vec::new();
        for row in &report.rows {
            if row.section != section {
                continue;
            }
            if row_allowed_under_privacy(row, privacy_mode) {
                section_rows.push(row);
            } else {
                redacted_rows = redacted_rows.saturating_add(1);
            }
        }
        if section_rows.is_empty() {
            continue;
        }
        out.push('\n');
        out.push_str(format.section_header(section));
        out.push('\n');
        for row in section_rows {
            out.push_str(&format_delta_row(row, format));
            out.push('\n');
        }
    }

    if redacted_rows > 0 {
        out.push_str(&format!(
            "\n{comment} Redacted non-commander delta rows: {redacted_rows}\n"
        ));
    }

    out
}

const fn row_allowed_under_privacy(row: &DiffRow, privacy_mode: DeckSharePrivacyMode) -> bool {
    match privacy_mode {
        DeckSharePrivacyMode::HostValidationOnly => false,
        DeckSharePrivacyMode::RevealCommandersOnly => {
            if !matches!(row.section, DeckSection::Commander) {
                return false;
            }
            let from_ok = matches!(row.from_section, None | Some(DeckSection::Commander));
            let to_ok = matches!(row.to_section, None | Some(DeckSection::Commander));
            from_ok && to_ok
        }
        DeckSharePrivacyMode::FullOpenDecklists => true,
    }
}

fn sanitize_privacy_export_name(raw: &str) -> String {
    sanitize_export_name_with_limit(raw, MAX_CARD_NAME_BYTES)
}

fn format_delta_row(row: &DiffRow, format: DeckTextExportFormat) -> String {
    let safe_name = sanitize_privacy_export_name(&row.card_name);
    match (format, row.kind) {
        (DeckTextExportFormat::Archidekt, DiffKind::Added) => {
            format!("+ {}x {} [{}]", row.delta, safe_name, row.section.label())
        }
        (DeckTextExportFormat::Archidekt, DiffKind::Removed) => {
            format!(
                "- {}x {} [{}]",
                row.delta.unsigned_abs(),
                safe_name,
                row.section.label()
            )
        }
        (DeckTextExportFormat::Archidekt, DiffKind::QuantityChanged) => {
            format!(
                "~ {}x -> {}x {} [{}] ({:+})",
                row.before_qty,
                row.after_qty,
                safe_name,
                row.section.label(),
                row.delta
            )
        }
        (DeckTextExportFormat::Archidekt, DiffKind::MovedSection) => {
            let from = row.from_section.map_or("?", DeckSection::label);
            let to = row.to_section.map_or("?", DeckSection::label);
            format!("> {}x {} [{} -> {}]", row.moved_qty, safe_name, from, to)
        }
        (DeckTextExportFormat::Arena | DeckTextExportFormat::Moxfield, DiffKind::Added) => {
            format!("+ {} {}", row.delta, safe_name)
        }
        (DeckTextExportFormat::Arena | DeckTextExportFormat::Moxfield, DiffKind::Removed) => {
            format!("- {} {}", row.delta.unsigned_abs(), safe_name)
        }
        (
            DeckTextExportFormat::Arena | DeckTextExportFormat::Moxfield,
            DiffKind::QuantityChanged,
        ) => {
            format!(
                "~ {} -> {} {} ({:+})",
                row.before_qty, row.after_qty, safe_name, row.delta
            )
        }
        (DeckTextExportFormat::Arena | DeckTextExportFormat::Moxfield, DiffKind::MovedSection) => {
            let from = row.from_section.map_or("?", DeckSection::label);
            let to = row.to_section.map_or("?", DeckSection::label);
            format!("> {} {} ({} -> {})", row.moved_qty, safe_name, from, to)
        }
    }
}

fn compute_section_counts(cards: &[DeckCard]) -> SectionCounts {
    let mut counts = SectionCounts::default();
    for card in cards {
        counts.add(card.section, u32::from(card.quantity));
    }
    counts
}

fn write_varint(out: &mut Vec<u8>, mut value: u32) {
    loop {
        let mut byte = (value & 0x7F) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if value == 0 {
            break;
        }
    }
}

struct ByteCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteCursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    const fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self, field: &'static str) -> Result<u8, ShareDiffError> {
        let byte = *self
            .bytes
            .get(self.pos)
            .ok_or(ShareDiffError::TruncatedPayload { field })?;
        self.pos += 1;
        Ok(byte)
    }

    fn read_bytes(&mut self, len: usize, field: &'static str) -> Result<&'a [u8], ShareDiffError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or(ShareDiffError::TruncatedPayload { field })?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or(ShareDiffError::TruncatedPayload { field })?;
        self.pos = end;
        Ok(slice)
    }

    fn read_varint(&mut self, field: &'static str) -> Result<u32, ShareDiffError> {
        let mut result: u32 = 0;
        let mut shift: u32 = 0;
        loop {
            let byte = self.read_u8(field)?;
            let low = u32::from(byte & 0x7F);
            if shift >= 28 && low > 0x0F {
                return Err(ShareDiffError::VarintOverflow { field });
            }
            result |= low << shift;
            if (byte & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
            if shift >= 35 {
                return Err(ShareDiffError::VarintOverflow { field });
            }
        }
    }
}

fn push_hex_u32_upper(out: &mut String, value: u32) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for shift in (0..8).rev() {
        let nibble = ((value >> (shift * 4)) & 0x0F) as usize;
        out.push(char::from(HEX[nibble]));
    }
}

fn push_hex_u64_upper(out: &mut String, value: u64) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for shift in (0..16).rev() {
        let nibble = ((value >> (shift * 4)) & 0x0F) as usize;
        out.push(char::from(HEX[nibble]));
    }
}

fn parse_hex_u32_upper(hex: &str) -> Result<u32, PrivacyShareError> {
    let mut value: u32 = 0;
    for byte in hex.bytes() {
        let digit = match byte {
            b'0'..=b'9' => u32::from(byte - b'0'),
            b'A'..=b'F' => u32::from(byte - b'A') + 10,
            _ => return Err(PrivacyShareError::InvalidChecksumFormat),
        };
        value = (value << 4) | digit;
    }
    Ok(value)
}

fn parse_hex_u64_upper(hex: &str) -> Result<u64, PrivacyShareError> {
    let mut value: u64 = 0;
    for byte in hex.bytes() {
        let digit = match byte {
            b'0'..=b'9' => u64::from(byte - b'0'),
            b'A'..=b'F' => u64::from(byte - b'A') + 10,
            _ => return Err(PrivacyShareError::InvalidChecksumFormat),
        };
        value = (value << 4) | digit;
    }
    Ok(value)
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): redaction NEVER leaks non-commander cards under
    /// `HostValidationOnly` or `RevealCommandersOnly`, and NEVER leaks commander
    /// cards under `HostValidationOnly`.
    #[kani::proof]
    fn kani_redaction_never_leaks_non_commander_cards() {
        let mode_raw: u8 = kani::any();
        let section_raw: u8 = kani::any();
        let mode = DeckSharePrivacyMode::from_u8_mod(mode_raw);
        let section = match section_raw % 4 {
            0 => DeckSection::Commander,
            1 => DeckSection::Main,
            2 => DeckSection::Sideboard,
            _ => DeckSection::Maybeboard,
        };

        let included = should_include_card_in_export(mode, section);
        match mode {
            DeckSharePrivacyMode::HostValidationOnly => {
                assert!(!included);
            }
            DeckSharePrivacyMode::RevealCommandersOnly => {
                if section != DeckSection::Commander {
                    assert!(!included);
                } else {
                    assert!(included);
                }
            }
            DeckSharePrivacyMode::FullOpenDecklists => {
                assert!(included);
            }
        }
    }

    /// Harness 2 (zero-escape): `CompetitiveStrict` forces effective power and
    /// upgrade delta to strictly `0` for every gem cut / intaglio combination,
    /// and `RoguelikeExtraction` never exceeds `MAX_ROGUELIKE_UPGRADE_BPS`.
    #[kani::proof]
    fn kani_competitive_strict_delta_is_always_zero() {
        let b_cut = GemCutTier::from_u8_mod(kani::any());
        let b_int = IntaglioGrade::from_u8_mod(kani::any());
        let a_cut = GemCutTier::from_u8_mod(kani::any());
        let a_int = IntaglioGrade::from_u8_mod(kani::any());

        let strict_before =
            effective_upgrade_power_bps(ExportLegalityMode::CompetitiveStrict, b_cut, b_int);
        let strict_after =
            effective_upgrade_power_bps(ExportLegalityMode::CompetitiveStrict, a_cut, a_int);
        let strict_delta = compute_upgrade_power_delta_bps(
            ExportLegalityMode::CompetitiveStrict,
            b_cut,
            b_int,
            a_cut,
            a_int,
        );

        assert_eq!(strict_before, 0);
        assert_eq!(strict_after, 0);
        assert_eq!(strict_delta, 0);

        let rogue_after =
            effective_upgrade_power_bps(ExportLegalityMode::RoguelikeExtraction, a_cut, a_int);
        assert!(rogue_after <= MAX_ROGUELIKE_UPGRADE_BPS);
    }
}
