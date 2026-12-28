//! Server-authoritative Commander deck validation with customizable lobby-admin
//! overrides, honest override-deviation auditing, and viewer-scoped hidden-decklist
//! redaction.
//!
//! Reuses `crate::canonical_rule0_validation` (`WUBRG_CI_MASK`, `is_card_ci_legal`,
//! `partner_ci_union`, `DecklistViewerRole`, `can_read_decklist`), `crate::rule0`
//! (`DecklistVisibility`, `BanlistPolicy`), and `ef_core::digest::fnv1a_64`.
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32`-clean, zero `HashMap`, zero floats.

use std::collections::{BTreeMap, BTreeSet};

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::canonical_rule0_validation::{
    DecklistViewerRole, WUBRG_CI_MASK, can_read_decklist, is_card_ci_legal, partner_ci_union,
};
use crate::rule0::{BanlistPolicy, DecklistVisibility};

/// Standard Commander deck size including commander(s).
pub const DEFAULT_COMMANDER_DECK_SIZE: u32 = 100;

/// Lower bound for admin-overridden exact deck size.
pub const MIN_OVERRIDE_DECK_SIZE: u32 = 40;

/// Upper bound for admin-overridden exact deck size.
pub const MAX_OVERRIDE_DECK_SIZE: u32 = 250;

/// Standard Commander singleton copy limit.
pub const DEFAULT_COMMANDER_COPY_LIMIT: u32 = 1;

/// Maximum copy limit an admin may configure via override.
pub const MAX_ADMIN_COPY_LIMIT: u32 = 10;

/// Maximum number of house-rule metadata tags accepted per override config.
pub const MAX_HOUSE_RULE_TAGS: usize = 16;

/// Maximum byte length per house-rule metadata tag.
pub const MAX_HOUSE_RULE_TAG_BYTES: usize = 48;

/// Number of unconditional zero-escape Kani proof harnesses in this module.
pub const ADMIN_OVERRIDE_KANI_HARNESS_COUNT: usize = 2;

/// Validated lobby-admin override configuration layered over standard Commander rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminOverrideConfig {
    /// Required exact deck size including commanders (`40..=250`, default `100`).
    pub exact_deck_size: u32,
    /// Maximum copies per non-basic non-repeatable card (`1..=10`, default `1`).
    pub copy_limit: u32,
    /// Enforce 5-bit WUBRG color-identity containment (`true` by default).
    pub enforce_color_identity: bool,
    /// Canonical decklist visibility policy (`Closed` by default).
    pub visibility: DecklistVisibility,
    /// Standardized banlist plus Rule-0 unban / house-ban overrides.
    pub banlist_policy: BanlistPolicy,
    /// Bounded ASCII house-rule tags surfaced to lobby/matchmaker peers.
    pub house_rule_tags: Vec<String>,
}

impl Default for AdminOverrideConfig {
    fn default() -> Self {
        Self {
            exact_deck_size: DEFAULT_COMMANDER_DECK_SIZE,
            copy_limit: DEFAULT_COMMANDER_COPY_LIMIT,
            enforce_color_identity: true,
            visibility: DecklistVisibility::Closed,
            banlist_policy: BanlistPolicy::default(),
            house_rule_tags: Vec::new(),
        }
    }
}

/// Errors raised when an admin override configuration violates safety bounds.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum AdminOverrideConfigError {
    /// `exact_deck_size` fell outside `40..=250`.
    #[error("exact_deck_size {actual} outside [{min}, {max}]")]
    DeckSizeOutOfBounds {
        /// Supplied deck size.
        actual: u32,
        /// Minimum allowed (`40`).
        min: u32,
        /// Maximum allowed (`250`).
        max: u32,
    },
    /// `copy_limit` fell outside `1..=10`.
    #[error("copy_limit {actual} outside [1, {max}]")]
    CopyLimitOutOfBounds {
        /// Supplied copy limit.
        actual: u32,
        /// Maximum allowed (`10`).
        max: u32,
    },
    /// House-rule tag count exceeded [`MAX_HOUSE_RULE_TAGS`].
    #[error("house_rule_tags count {actual} exceeds max {max}")]
    TooManyHouseRuleTags {
        /// Observed tag count.
        actual: usize,
        /// Configured ceiling (`16`).
        max: usize,
    },
    /// A house-rule tag was empty, non-ASCII, or exceeded [`MAX_HOUSE_RULE_TAG_BYTES`].
    #[error("invalid house-rule tag at index {index}: {reason}")]
    InvalidHouseRuleTag {
        /// Zero-based tag index.
        index: usize,
        /// Reason for rejection.
        reason: &'static str,
    },
}

/// Single card entry submitted to server-authoritative deck validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminValidatedCard {
    /// Stable card identifier string.
    pub card_id: String,
    /// Display or canonical card name.
    pub card_name: String,
    /// Quantity requested in the deck.
    pub quantity: u32,
    /// 5-bit WUBRG color-identity mask (`<= 0x1f`).
    pub color_identity_mask: u8,
    /// Whether this entry occupies a commander slot.
    pub is_commander: bool,
    /// Whether this entry is a basic land exempt from copy limits.
    pub is_basic_land: bool,
    /// Whether explicit repeatable rules text exempts this entry from copy limits.
    pub is_repeatable_allowed: bool,
}

/// Honest classification distinguishing standard-legal decks from override-legal decks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegalityVerdict {
    /// Legal under baseline 100-card Commander rules with no overrides required.
    StandardLegal,
    /// Legal only because one or more lobby-admin overrides were active.
    AdminOverrideLegal,
    /// Illegal even after applying active lobby-admin overrides.
    Illegal,
}

impl LegalityVerdict {
    /// Returns `true` when the deck may enter play under the current ruleset.
    #[must_use]
    pub const fn is_playable(self) -> bool {
        !matches!(self, Self::Illegal)
    }
}

/// Specific legality failure detected during server-authoritative validation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverrideValidationIssue {
    /// Deck total disagreed with configured `exact_deck_size`.
    WrongDeckSize { expected: u32, actual: u32 },
    /// Commander slot count outside `1..=2`.
    InvalidCommanderCount { actual: u32 },
    /// Card carried reserved WUBRG mask bits outside `0x1f`.
    InvalidColorMask { card_id: String, mask: u8 },
    /// Card exceeded combined commander color identity.
    ColorIdentityViolation { card_id: String, card_mask: u8 },
    /// Card exceeded configured non-basic copy limit.
    CopyLimitExceeded {
        card_id: String,
        actual: u32,
        limit: u32,
    },
    /// Card is banned under effective banlist policy.
    BannedCard { card_id: String, house_banned: bool },
}

/// Audit record surfacing every active lobby-admin deviation honestly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminOverrideAuditRecord {
    /// `true` if any rule deviates from baseline 100-card Commander defaults.
    pub overrides_active: bool,
    /// Non-default exact deck size override if changed.
    pub deck_size_override: Option<u32>,
    /// Non-default copy limit override if changed.
    pub copy_limit_override: Option<u32>,
    /// `true` when color identity enforcement was disabled.
    pub color_identity_disabled: bool,
    /// `true` when base standardized banlist was disabled.
    pub base_banlist_disabled: bool,
    /// Normalized sorted cards unbanned from the base banlist.
    pub unbanned_cards: Vec<String>,
    /// Normalized sorted cards explicitly extra-banned by lobby admin.
    pub extra_banned_cards: Vec<String>,
    /// Active ASCII house-rule tags.
    pub house_rule_tags: Vec<String>,
    /// Deterministic hex digest sealing active override policy via `ef_core::digest::fnv1a_64`.
    pub override_digest: String,
}

/// Full server-authoritative validation report (redacted for unauthorized viewers).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerAdminValidationReport {
    /// Final legality verdict.
    pub verdict: LegalityVerdict,
    /// Honest audit record of active admin overrides.
    pub audit: AdminOverrideAuditRecord,
    /// Active visibility mode governing projection.
    pub visibility: DecklistVisibility,
    /// Combined 5-bit WUBRG color-identity mask of designated commander(s).
    pub commander_ci_mask: u8,
    /// Total cards counted by host validator (redacted to `None` when hidden).
    pub visible_total_cards: Option<u32>,
    /// Card IDs visible to the requesting viewer (`empty` when hidden).
    pub visible_card_ids: Vec<String>,
    /// Detailed issues visible to the requesting viewer (`empty` when hidden).
    pub visible_issues: Vec<OverrideValidationIssue>,
    /// Total issue count (safe non-identifying summary metadata).
    pub issue_count: usize,
    /// `true` when hidden decklist fields were redacted for this viewer.
    pub redacted_for_viewer: bool,
}

/// Pure config bounds validator for deck size and copy limit.
#[must_use]
pub const fn check_override_bounds_pure(exact_deck_size: u32, copy_limit: u32) -> bool {
    exact_deck_size >= MIN_OVERRIDE_DECK_SIZE
        && exact_deck_size <= MAX_OVERRIDE_DECK_SIZE
        && copy_limit >= 1
        && copy_limit <= MAX_ADMIN_COPY_LIMIT
}

/// Typed banlist membership flags for pure banlist precedence evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "models the four independent banlist override membership bits"
)]
pub struct CardBanMembership {
    /// Card appears on the base format standardized banlist.
    pub in_standard_banlist: bool,
    /// Admin disabled the base standardized banlist.
    pub disable_standard_banlist: bool,
    /// Card appears on the admin unban allowlist.
    pub in_unban_allowlist: bool,
    /// Card appears on the admin extra/house banlist (highest precedence).
    pub in_extra_banlist: bool,
}

/// Pure banlist effective-status predicate honoring house-ban > unban > standard.
#[must_use]
pub const fn is_card_effectively_banned_pure(membership: CardBanMembership) -> bool {
    if membership.in_extra_banlist {
        true
    } else if membership.disable_standard_banlist || membership.in_unban_allowlist {
        false
    } else {
        membership.in_standard_banlist
    }
}

/// Validates an [`AdminOverrideConfig`] against size, copy-limit, and tag bounds.
pub fn validate_admin_override_config(
    cfg: &AdminOverrideConfig,
) -> Result<(), AdminOverrideConfigError> {
    if cfg.exact_deck_size < MIN_OVERRIDE_DECK_SIZE || cfg.exact_deck_size > MAX_OVERRIDE_DECK_SIZE
    {
        return Err(AdminOverrideConfigError::DeckSizeOutOfBounds {
            actual: cfg.exact_deck_size,
            min: MIN_OVERRIDE_DECK_SIZE,
            max: MAX_OVERRIDE_DECK_SIZE,
        });
    }
    if cfg.copy_limit < 1 || cfg.copy_limit > MAX_ADMIN_COPY_LIMIT {
        return Err(AdminOverrideConfigError::CopyLimitOutOfBounds {
            actual: cfg.copy_limit,
            max: MAX_ADMIN_COPY_LIMIT,
        });
    }
    if cfg.house_rule_tags.len() > MAX_HOUSE_RULE_TAGS {
        return Err(AdminOverrideConfigError::TooManyHouseRuleTags {
            actual: cfg.house_rule_tags.len(),
            max: MAX_HOUSE_RULE_TAGS,
        });
    }
    for (index, tag) in cfg.house_rule_tags.iter().enumerate() {
        let trimmed = tag.trim();
        if trimmed.is_empty() {
            return Err(AdminOverrideConfigError::InvalidHouseRuleTag {
                index,
                reason: "tag must not be empty",
            });
        }
        if tag.len() > MAX_HOUSE_RULE_TAG_BYTES {
            return Err(AdminOverrideConfigError::InvalidHouseRuleTag {
                index,
                reason: "tag exceeds byte limit",
            });
        }
        if !tag.is_ascii() || tag.bytes().any(|b| b < 0x20 || b == 0x7f) {
            return Err(AdminOverrideConfigError::InvalidHouseRuleTag {
                index,
                reason: "tag must be printable ASCII",
            });
        }
    }
    Ok(())
}

fn normalize_key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

/// Builds a deterministic [`AdminOverrideAuditRecord`] summarizing all deviations.
#[must_use]
pub fn build_override_audit_record(cfg: &AdminOverrideConfig) -> AdminOverrideAuditRecord {
    let deck_size_override =
        (cfg.exact_deck_size != DEFAULT_COMMANDER_DECK_SIZE).then_some(cfg.exact_deck_size);
    let copy_limit_override =
        (cfg.copy_limit != DEFAULT_COMMANDER_COPY_LIMIT).then_some(cfg.copy_limit);
    let color_identity_disabled = !cfg.enforce_color_identity;
    let base_banlist_disabled = cfg.banlist_policy.disable_banlist;

    let unbanned_cards: Vec<String> = cfg
        .banlist_policy
        .unbanned_cards
        .iter()
        .map(|s| normalize_key(s))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let extra_banned_cards: Vec<String> = cfg
        .banlist_policy
        .house_banned_cards
        .iter()
        .map(|s| normalize_key(s))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut house_rule_tags: Vec<String> = cfg
        .house_rule_tags
        .iter()
        .map(|s| s.trim().to_owned())
        .collect();
    house_rule_tags.sort();
    house_rule_tags.dedup();

    let overrides_active = deck_size_override.is_some()
        || copy_limit_override.is_some()
        || color_identity_disabled
        || base_banlist_disabled
        || !unbanned_cards.is_empty()
        || !extra_banned_cards.is_empty()
        || !house_rule_tags.is_empty();

    let payload = serde_json::to_vec(&(
        cfg.exact_deck_size,
        cfg.copy_limit,
        cfg.enforce_color_identity,
        cfg.visibility,
        cfg.banlist_policy.disable_banlist,
        &unbanned_cards,
        &extra_banned_cards,
        &house_rule_tags,
    ))
    .unwrap_or_default();
    let override_digest = format!("{:016x}", fnv1a_64(&payload));

    AdminOverrideAuditRecord {
        overrides_active,
        deck_size_override,
        copy_limit_override,
        color_identity_disabled,
        base_banlist_disabled,
        unbanned_cards,
        extra_banned_cards,
        house_rule_tags,
        override_digest,
    }
}

/// Validates a deck server-authoritatively against `cfg` and projects the
/// response strictly according to `cfg.visibility` and `viewer`.
pub fn validate_commander_with_admin_overrides(
    cards: &[AdminValidatedCard],
    cfg: &AdminOverrideConfig,
    viewer: DecklistViewerRole,
) -> Result<ServerAdminValidationReport, AdminOverrideConfigError> {
    validate_admin_override_config(cfg)?;
    let audit = build_override_audit_record(cfg);

    let std_banned: BTreeSet<String> = cfg
        .banlist_policy
        .standard_banned_cards
        .iter()
        .map(|s| normalize_key(s))
        .collect();
    let unbanned: BTreeSet<String> = audit.unbanned_cards.iter().cloned().collect();
    let extra_banned: BTreeSet<String> = audit.extra_banned_cards.iter().cloned().collect();

    let mut commander_count = 0u32;
    let mut commander_masks = Vec::new();
    let mut total_cards = 0u32;
    let mut copies_by_name: BTreeMap<String, u32> = BTreeMap::new();
    let mut issues = Vec::new();

    for card in cards {
        total_cards = total_cards.saturating_add(card.quantity);
        if (card.color_identity_mask & !WUBRG_CI_MASK) != 0 {
            issues.push(OverrideValidationIssue::InvalidColorMask {
                card_id: card.card_id.clone(),
                mask: card.color_identity_mask,
            });
        }
        if card.is_commander {
            commander_count = commander_count.saturating_add(card.quantity);
            commander_masks.push(card.color_identity_mask);
        }
        let key = normalize_key(&card.card_name);
        let entry = copies_by_name.entry(key).or_insert(0);
        *entry = entry.saturating_add(card.quantity);
    }

    let commander_ci_mask = match commander_masks.as_slice() {
        [] => 0u8,
        [only] => partner_ci_union(*only, None),
        [first, second, ..] => partner_ci_union(*first, Some(*second)),
    };

    if !(1..=2).contains(&commander_count) {
        issues.push(OverrideValidationIssue::InvalidCommanderCount {
            actual: commander_count,
        });
    }
    if total_cards != cfg.exact_deck_size {
        issues.push(OverrideValidationIssue::WrongDeckSize {
            expected: cfg.exact_deck_size,
            actual: total_cards,
        });
    }

    let mut seen_copy_violation: BTreeSet<String> = BTreeSet::new();
    for card in cards {
        let key = normalize_key(&card.card_name);
        if cfg.enforce_color_identity
            && !card.is_commander
            && !is_card_ci_legal(card.color_identity_mask, commander_ci_mask)
        {
            issues.push(OverrideValidationIssue::ColorIdentityViolation {
                card_id: card.card_id.clone(),
                card_mask: card.color_identity_mask,
            });
        }

        let in_std = std_banned.contains(&key);
        let in_unban = unbanned.contains(&key);
        let in_extra = extra_banned.contains(&key);
        if is_card_effectively_banned_pure(CardBanMembership {
            in_standard_banlist: in_std,
            disable_standard_banlist: cfg.banlist_policy.disable_banlist,
            in_unban_allowlist: in_unban,
            in_extra_banlist: in_extra,
        }) {
            issues.push(OverrideValidationIssue::BannedCard {
                card_id: card.card_id.clone(),
                house_banned: in_extra,
            });
        }

        if !card.is_basic_land && !card.is_repeatable_allowed {
            let actual = copies_by_name.get(&key).copied().unwrap_or(0);
            if actual > cfg.copy_limit && seen_copy_violation.insert(key) {
                issues.push(OverrideValidationIssue::CopyLimitExceeded {
                    card_id: card.card_id.clone(),
                    actual,
                    limit: cfg.copy_limit,
                });
            }
        }
    }

    let verdict = if !issues.is_empty() {
        LegalityVerdict::Illegal
    } else if audit.overrides_active {
        LegalityVerdict::AdminOverrideLegal
    } else {
        LegalityVerdict::StandardLegal
    };

    let can_read = can_read_decklist(cfg.visibility, viewer);
    let issue_count = issues.len();
    let (visible_total_cards, visible_card_ids, visible_issues, redacted_for_viewer) = if can_read {
        (
            Some(total_cards),
            cards.iter().map(|c| c.card_id.clone()).collect(),
            issues,
            false,
        )
    } else {
        (None, Vec::new(), Vec::new(), true)
    };

    Ok(ServerAdminValidationReport {
        verdict,
        audit,
        visibility: cfg.visibility,
        commander_ci_mask,
        visible_total_cards,
        visible_card_ids,
        visible_issues,
        issue_count,
        redacted_for_viewer,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Unconditional proof (zero assumption escapes):
    /// closed decklists are never readable by opponents or spectators.
    #[kani::proof]
    fn proof_closed_decklist_redacted_for_opponent_and_spectator() {
        let sel: u8 = kani::any();
        let viewer = DecklistViewerRole::from_u8_mod(sel);
        let readable = can_read_decklist(DecklistVisibility::Closed, viewer);
        match viewer {
            DecklistViewerRole::Owner | DecklistViewerRole::HostValidator => assert!(readable),
            DecklistViewerRole::Opponent | DecklistViewerRole::Spectator => assert!(!readable),
        }
    }

    /// Unconditional proof (zero assumption escapes):
    /// extra-banlist cards always remain banned and override bounds hold exactly.
    #[kani::proof]
    fn proof_extra_ban_precedence_and_override_bounds_exact() {
        let in_std: bool = kani::any();
        let disable_std: bool = kani::any();
        let in_unban: bool = kani::any();
        assert!(is_card_effectively_banned_pure(CardBanMembership {
            in_standard_banlist: in_std,
            disable_standard_banlist: disable_std,
            in_unban_allowlist: in_unban,
            in_extra_banlist: true,
        }));

        let size: u32 = kani::any();
        let limit: u32 = kani::any();
        assert!(
            check_override_bounds_pure(size, limit)
                == (size >= MIN_OVERRIDE_DECK_SIZE
                    && size <= MAX_OVERRIDE_DECK_SIZE
                    && limit >= 1
                    && limit <= MAX_ADMIN_COPY_LIMIT)
        );
    }
}
