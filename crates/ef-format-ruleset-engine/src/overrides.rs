//! Lobby Admin custom Rule-0 overrides, fail-closed seat authorization, diffs, and FNV-1a hashing.

use std::collections::BTreeSet;

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::formats::{FormatRuleset, normalize_card_name};

/// Errors emitted when validating or applying a [`LobbyRulesetOverride`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum RulesetError {
    /// A non-admin seat attempted to mutate the lobby ruleset.
    #[error(
        "unauthorized ruleset override: actor seat {actor_seat} is not admin seat {admin_seat}"
    )]
    UnauthorizedAdmin {
        /// Lobby seat designated as admin.
        admin_seat: u8,
        /// Seat that attempted the mutation.
        actor_seat: u8,
    },
    /// Minimum deck size exceeded maximum deck size.
    #[error("invalid deck size override: min {min} exceeds max {max}")]
    InvalidDeckSizeRange {
        /// Requested minimum deck size.
        min: u32,
        /// Requested maximum deck size.
        max: u32,
    },
    /// Starting life override must be strictly positive.
    #[error("invalid starting life override: {life} must be positive")]
    NonPositiveStartingLife {
        /// Requested starting life.
        life: i32,
    },
    /// Copy limit override must be at least 1 when specified.
    #[error("invalid copy limit override: {limit} must be at least 1")]
    InvalidCopyLimit {
        /// Requested copy limit.
        limit: u32,
    },
    /// Minimum deck size override must be at least 1.
    #[error("invalid minimum deck size override: {min} must be at least 1")]
    InvalidMinDeckSize {
        /// Requested minimum deck size.
        min: u32,
    },
}

/// Lobby Admin Rule-0 overrides layered on top of a built-in [`FormatRuleset`].
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct LobbyRulesetOverride {
    /// Disable the base format's built-in banlist (explicit `house_banned_cards` still apply).
    #[serde(default)]
    pub disable_banlist: bool,
    /// Cards explicitly unbanned by the lobby admin.
    #[serde(default)]
    pub unbanned_cards: BTreeSet<String>,
    /// Cards explicitly banned by the lobby admin (takes precedence over unbans and `disable_banlist`).
    #[serde(default)]
    pub house_banned_cards: BTreeSet<String>,
    /// Cards explicitly restricted to 1 copy by the lobby admin.
    #[serde(default)]
    pub house_restricted_cards: BTreeSet<String>,
    /// Override for strict commander color identity enforcement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enforce_color_identity: Option<bool>,
    /// Override allowing hybrid mana cards when either color matches commander identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hybrid_counts_as_either_color: Option<bool>,
    /// Override allowing planeswalkers as commanders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_planeswalker_commander: Option<bool>,
    /// Override allowing any creature (legendary or non-legendary) as commander.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_any_creature_commander: Option<bool>,
    /// Override for maximum copies of non-basic cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy_limit_override: Option<u32>,
    /// Explicitly remove the base format's non-basic copy limit (unlimited copies).
    #[serde(default)]
    pub unlimited_copies: bool,
    /// Override for minimum deck size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_deck_size_override: Option<u32>,
    /// Override for maximum deck size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_deck_size_override: Option<u32>,
    /// Explicitly remove the base format's maximum deck size cap.
    #[serde(default)]
    pub unlimited_deck_size: bool,
    /// Override for starting life total.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub starting_life_override: Option<i32>,
    /// Override for maximum mana value cap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_mana_value_override: Option<u32>,
    /// Explicitly remove the base format's maximum mana value cap.
    #[serde(default)]
    pub unlimited_mana_value: bool,
    /// Override disabling accumulating commander tax.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_commander_tax_override: Option<bool>,
    /// Optional human-readable label for the lobby Rule-0 preset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_label: Option<String>,
}

impl LobbyRulesetOverride {
    /// Returns an empty override with no deviations from the base ruleset.
    #[must_use]
    pub fn none() -> Self {
        Self::default()
    }
}

/// Classification of a single human-readable Rule-0 deviation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0DiffKind {
    /// Built-in banlist was disabled.
    BanlistDisabled,
    /// Specific card unbanned via Rule-0.
    CardUnbanned,
    /// Specific card house-banned via Rule-0.
    CardHouseBanned,
    /// Specific card house-restricted to 1 copy via Rule-0.
    CardHouseRestricted,
    /// Color identity enforcement changed.
    ColorIdentityToggled,
    /// Hybrid mana color identity relaxation changed.
    HybridRuleToggled,
    /// Planeswalker commander permission changed.
    PlaneswalkerCommanderToggled,
    /// Any-creature commander permission changed.
    AnyCreatureCommanderToggled,
    /// Copy limit changed.
    CopyLimitChanged,
    /// Minimum deck size changed.
    MinDeckSizeChanged,
    /// Maximum deck size changed.
    MaxDeckSizeChanged,
    /// Starting life total changed.
    StartingLifeChanged,
    /// Maximum mana value cap changed.
    MaxManaValueChanged,
    /// Free commander tax setting changed.
    CommanderTaxToggled,
    /// Custom lobby preset label applied.
    CustomLabelSet,
}

/// Human-readable badge entry describing one active Rule-0 deviation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0DiffEntry {
    /// Category of deviation.
    pub kind: Rule0DiffKind,
    /// Optional card name affected by this diff.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card_name: Option<String>,
    /// Lobby / Deckbuilder badge label (e.g., `"Unbanned: Mana Crypt"`, `"Color identity: OFF"`).
    pub summary: String,
}

impl Rule0DiffEntry {
    fn rule(kind: Rule0DiffKind, summary: impl Into<String>) -> Self {
        Self {
            kind,
            card_name: None,
            summary: summary.into(),
        }
    }

    fn card(kind: Rule0DiffKind, card_name: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            kind,
            card_name: Some(card_name.into()),
            summary: summary.into(),
        }
    }
}

/// Final ruleset produced by layering a [`LobbyRulesetOverride`] over a built-in [`FormatRuleset`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectiveRuleset {
    /// Resolved format ruleset with all overrides applied.
    pub ruleset: FormatRuleset,
    /// Base format's original banlist retained so validators can tag `UnbannedByRule0`.
    pub base_banned_cards: BTreeSet<String>,
    /// Whether the base banlist was disabled as a whole.
    pub banlist_disabled: bool,
    /// Cards explicitly unbanned by Rule-0.
    pub unbanned_cards: BTreeSet<String>,
    /// Cards explicitly house-banned by Rule-0.
    pub house_banned_cards: BTreeSet<String>,
    /// Cards explicitly house-restricted to 1 copy by Rule-0.
    pub house_restricted_cards: BTreeSet<String>,
    /// Optional custom Rule-0 preset label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_label: Option<String>,
    /// Deterministic FNV-1a hash of the effective ruleset configuration.
    pub effective_ruleset_hash: u64,
    /// Ordered list of active Rule-0 deviations relative to the base format.
    pub rule0_diffs: Vec<Rule0DiffEntry>,
}

impl EffectiveRuleset {
    /// Creates an unmodified [`EffectiveRuleset`] directly from a built-in [`FormatRuleset`].
    #[must_use]
    pub fn from_base(base: FormatRuleset) -> Self {
        let base_banned_cards = base.banned_cards.clone();
        let mut effective = Self {
            ruleset: base,
            base_banned_cards,
            banlist_disabled: false,
            unbanned_cards: BTreeSet::new(),
            house_banned_cards: BTreeSet::new(),
            house_restricted_cards: BTreeSet::new(),
            custom_label: None,
            effective_ruleset_hash: 0,
            rule0_diffs: Vec::new(),
        };
        effective.effective_ruleset_hash = compute_ruleset_hash(&effective);
        effective
    }

    /// Returns `true` if any Rule-0 deviation is active.
    #[must_use]
    pub fn has_rule0_overrides(&self) -> bool {
        !self.rule0_diffs.is_empty()
    }

    /// Returns `true` when `card_name` is in `house_banned_cards` (case-insensitive).
    #[must_use]
    pub fn is_house_banned(&self, card_name: &str) -> bool {
        contains_normalized(&self.house_banned_cards, card_name)
    }

    /// Returns `true` when `card_name` is in `house_restricted_cards` (case-insensitive).
    #[must_use]
    pub fn is_house_restricted(&self, card_name: &str) -> bool {
        contains_normalized(&self.house_restricted_cards, card_name)
    }

    /// Returns `true` when `card_name` was explicitly unbanned by Rule-0.
    #[must_use]
    pub fn is_explicitly_unbanned(&self, card_name: &str) -> bool {
        contains_normalized(&self.unbanned_cards, card_name)
    }

    /// Returns `true` when `card_name` was banned in the base format.
    #[must_use]
    pub fn was_base_banned(&self, card_name: &str) -> bool {
        contains_normalized(&self.base_banned_cards, card_name)
    }
}

fn contains_normalized(set: &BTreeSet<String>, card_name: &str) -> bool {
    let needle = normalize_card_name(card_name);
    set.iter().any(|item| normalize_card_name(item) == needle)
}

fn normalized_set(set: &BTreeSet<String>) -> BTreeSet<String> {
    set.iter().map(|s| normalize_card_name(s)).collect()
}

/// Applies a lobby admin Rule-0 override to `base`, enforcing `actor_seat == admin_seat`.
///
/// # Errors
///
/// Returns [`RulesetError::UnauthorizedAdmin`] when `actor_seat != admin_seat`, or a validation
/// error if any numeric override is invalid (e.g., `min > max`, non-positive life, copy limit `0`).
pub fn apply_ruleset_override(
    base: &FormatRuleset,
    override_cfg: &LobbyRulesetOverride,
    admin_seat: u8,
    actor_seat: u8,
) -> Result<EffectiveRuleset, RulesetError> {
    if actor_seat != admin_seat {
        return Err(RulesetError::UnauthorizedAdmin {
            admin_seat,
            actor_seat,
        });
    }

    if let Some(life) = override_cfg.starting_life_override
        && life <= 0
    {
        return Err(RulesetError::NonPositiveStartingLife { life });
    }
    if let Some(limit) = override_cfg.copy_limit_override
        && limit == 0
    {
        return Err(RulesetError::InvalidCopyLimit { limit });
    }
    if let Some(min_size) = override_cfg.min_deck_size_override
        && min_size == 0
    {
        return Err(RulesetError::InvalidMinDeckSize { min: min_size });
    }

    let mut ruleset = base.clone();
    let base_banned_cards = base.banned_cards.clone();
    let mut rule0_diffs = Vec::new();

    // Normalize trimmed non-empty card sets while preserving display casing.
    let unbanned_clean: BTreeSet<String> = override_cfg
        .unbanned_cards
        .iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    let house_banned_clean: BTreeSet<String> = override_cfg
        .house_banned_cards
        .iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    let house_restricted_clean: BTreeSet<String> = override_cfg
        .house_restricted_cards
        .iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();

    // Banlist assembly:
    // 1. Start with base banlist unless disable_banlist is active.
    // 2. Remove unbanned_cards (case-insensitive).
    // 3. Re-add house_banned_cards (fail-closed precedence).
    let unbanned_norm = normalized_set(&unbanned_clean);
    let mut effective_bans = BTreeSet::new();
    if override_cfg.disable_banlist && !base.banned_cards.is_empty() {
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::BanlistDisabled,
            "Banlist: OFF",
        ));
    } else if !override_cfg.disable_banlist {
        for card in &base.banned_cards {
            if !unbanned_norm.contains(&normalize_card_name(card)) {
                effective_bans.insert(card.clone());
            }
        }
    }

    for card in &unbanned_clean {
        let was_banned = contains_normalized(&base.banned_cards, card);
        let is_house_banned = contains_normalized(&house_banned_clean, card);
        if was_banned && !is_house_banned && !override_cfg.disable_banlist {
            rule0_diffs.push(Rule0DiffEntry::card(
                Rule0DiffKind::CardUnbanned,
                card.clone(),
                format!("Unbanned: {card}"),
            ));
        }
    }

    for card in &house_banned_clean {
        if !contains_normalized(&effective_bans, card) {
            effective_bans.insert(card.clone());
        }
        rule0_diffs.push(Rule0DiffEntry::card(
            Rule0DiffKind::CardHouseBanned,
            card.clone(),
            format!("House banned: {card}"),
        ));
    }
    ruleset.banned_cards = effective_bans;

    for card in &house_restricted_clean {
        if !contains_normalized(&ruleset.restricted_cards, card) {
            ruleset.restricted_cards.insert(card.clone());
        }
        rule0_diffs.push(Rule0DiffEntry::card(
            Rule0DiffKind::CardHouseRestricted,
            card.clone(),
            format!("House restricted (1-of): {card}"),
        ));
    }

    if let Some(enforce) = override_cfg.enforce_color_identity
        && enforce != base.commander.color_identity.enforce_color_identity
    {
        ruleset.commander.color_identity.enforce_color_identity = enforce;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::ColorIdentityToggled,
            format!("Color identity: {}", if enforce { "ON" } else { "OFF" }),
        ));
    }

    if let Some(hybrid) = override_cfg.hybrid_counts_as_either_color
        && hybrid != base.commander.color_identity.hybrid_counts_as_either_color
    {
        ruleset
            .commander
            .color_identity
            .hybrid_counts_as_either_color = hybrid;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::HybridRuleToggled,
            format!(
                "Hybrid counts as either color: {}",
                if hybrid { "ON" } else { "OFF" }
            ),
        ));
    }

    if let Some(allow_pw) = override_cfg.allow_planeswalker_commander
        && allow_pw != base.commander.allow_planeswalker_commander
    {
        ruleset.commander.allow_planeswalker_commander = allow_pw;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::PlaneswalkerCommanderToggled,
            format!(
                "Planeswalker commanders: {}",
                if allow_pw { "ON" } else { "OFF" }
            ),
        ));
    }

    if let Some(allow_any) = override_cfg.allow_any_creature_commander
        && allow_any != base.commander.allow_any_creature_commander
    {
        ruleset.commander.allow_any_creature_commander = allow_any;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::AnyCreatureCommanderToggled,
            format!(
                "Any-creature commanders: {}",
                if allow_any { "ON" } else { "OFF" }
            ),
        ));
    }

    if override_cfg.unlimited_copies {
        if let Some(prev) = base.deck_size.copy_limit {
            ruleset.deck_size.copy_limit = None;
            rule0_diffs.push(Rule0DiffEntry::rule(
                Rule0DiffKind::CopyLimitChanged,
                format!("Copy limit: {prev} → unlimited"),
            ));
        }
    } else if let Some(limit) = override_cfg.copy_limit_override
        && Some(limit) != base.deck_size.copy_limit
    {
        let prev = base
            .deck_size
            .copy_limit
            .map_or_else(|| "unlimited".to_owned(), |v| v.to_string());
        ruleset.deck_size.copy_limit = Some(limit);
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::CopyLimitChanged,
            format!("Copy limit: {prev} → {limit}"),
        ));
    }

    if let Some(min_size) = override_cfg.min_deck_size_override
        && min_size != base.deck_size.min_deck_size
    {
        let prev = base.deck_size.min_deck_size;
        ruleset.deck_size.min_deck_size = min_size;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::MinDeckSizeChanged,
            format!("Min deck size: {prev} → {min_size}"),
        ));
    }

    if override_cfg.unlimited_deck_size {
        if let Some(prev) = base.deck_size.max_deck_size {
            ruleset.deck_size.max_deck_size = None;
            rule0_diffs.push(Rule0DiffEntry::rule(
                Rule0DiffKind::MaxDeckSizeChanged,
                format!("Max deck size: {prev} → none"),
            ));
        }
    } else if let Some(max_size) = override_cfg.max_deck_size_override
        && Some(max_size) != base.deck_size.max_deck_size
    {
        let prev = base
            .deck_size
            .max_deck_size
            .map_or_else(|| "none".to_owned(), |v| v.to_string());
        ruleset.deck_size.max_deck_size = Some(max_size);
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::MaxDeckSizeChanged,
            format!("Max deck size: {prev} → {max_size}"),
        ));
    }

    if let Some(max_size) = ruleset.deck_size.max_deck_size
        && ruleset.deck_size.min_deck_size > max_size
    {
        return Err(RulesetError::InvalidDeckSizeRange {
            min: ruleset.deck_size.min_deck_size,
            max: max_size,
        });
    }

    if let Some(life) = override_cfg.starting_life_override
        && life != base.starting_life
    {
        let prev = base.starting_life;
        ruleset.starting_life = life;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::StartingLifeChanged,
            format!("Starting life: {prev} → {life}"),
        ));
    }

    if override_cfg.unlimited_mana_value {
        if let Some(prev) = base.deck_size.max_mana_value {
            ruleset.deck_size.max_mana_value = None;
            rule0_diffs.push(Rule0DiffEntry::rule(
                Rule0DiffKind::MaxManaValueChanged,
                format!("Max mana value: {prev} → none"),
            ));
        }
    } else if let Some(max_mv) = override_cfg.max_mana_value_override
        && Some(max_mv) != base.deck_size.max_mana_value
    {
        let prev = base
            .deck_size
            .max_mana_value
            .map_or_else(|| "none".to_owned(), |v| v.to_string());
        ruleset.deck_size.max_mana_value = Some(max_mv);
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::MaxManaValueChanged,
            format!("Max mana value: {prev} → {max_mv}"),
        ));
    }

    if let Some(free_tax) = override_cfg.free_commander_tax_override
        && free_tax != base.commander.free_commander_tax
    {
        ruleset.commander.free_commander_tax = free_tax;
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::CommanderTaxToggled,
            format!("Commander tax: {}", if free_tax { "FREE" } else { "ON" }),
        ));
    }

    let custom_label = override_cfg
        .custom_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    if let Some(label) = &custom_label {
        rule0_diffs.push(Rule0DiffEntry::rule(
            Rule0DiffKind::CustomLabelSet,
            format!("Preset: {label}"),
        ));
    }

    let mut effective = EffectiveRuleset {
        ruleset,
        base_banned_cards,
        banlist_disabled: override_cfg.disable_banlist,
        unbanned_cards: unbanned_clean,
        house_banned_cards: house_banned_clean,
        house_restricted_cards: house_restricted_clean,
        custom_label,
        effective_ruleset_hash: 0,
        rule0_diffs,
    };
    effective.effective_ruleset_hash = compute_ruleset_hash(&effective);
    Ok(effective)
}

/// Computes a deterministic 64-bit FNV-1a digest over all active ruleset parameters.
#[must_use]
pub fn compute_ruleset_hash(effective: &EffectiveRuleset) -> u64 {
    let r = &effective.ruleset;
    let mut payload = String::with_capacity(512);
    payload.push_str(r.format_id.slug());
    payload.push('|');
    payload.push_str(&r.starting_life.to_string());
    payload.push('|');
    payload.push(if r.includes_commander_in_size {
        '1'
    } else {
        '0'
    });
    payload.push('|');
    payload.push_str(&r.deck_size.min_deck_size.to_string());
    payload.push('|');
    payload.push_str(
        &r.deck_size
            .max_deck_size
            .map_or_else(|| "none".to_owned(), |v| v.to_string()),
    );
    payload.push('|');
    payload.push_str(
        &r.deck_size
            .max_sideboard_size
            .map_or_else(|| "none".to_owned(), |v| v.to_string()),
    );
    payload.push('|');
    payload.push_str(
        &r.deck_size
            .copy_limit
            .map_or_else(|| "none".to_owned(), |v| v.to_string()),
    );
    payload.push('|');
    payload.push_str(
        &r.deck_size
            .max_mana_value
            .map_or_else(|| "none".to_owned(), |v| v.to_string()),
    );
    payload.push('|');
    payload.push_str(&format!("{:?}", r.commander.mode));
    payload.push('|');
    payload.push(if r.commander.color_identity.enforce_color_identity {
        '1'
    } else {
        '0'
    });
    payload.push(
        if r.commander.color_identity.hybrid_counts_as_either_color {
            '1'
        } else {
            '0'
        },
    );
    payload.push(if r.commander.allow_planeswalker_commander {
        '1'
    } else {
        '0'
    });
    payload.push(if r.commander.allow_any_creature_commander {
        '1'
    } else {
        '0'
    });
    payload.push(if r.commander.free_commander_tax {
        '1'
    } else {
        '0'
    });
    payload.push(if r.commander.is_hsr_planar() {
        '1'
    } else {
        '0'
    });
    payload.push('|');
    payload.push_str(r.rarity_restriction.label());
    payload.push('|');
    payload.push(if effective.banlist_disabled { '1' } else { '0' });
    payload.push('|');
    payload.push_str(effective.custom_label.as_deref().unwrap_or(""));
    payload.push_str("|B:");
    for card in normalized_set(&r.banned_cards) {
        payload.push_str(&card);
        payload.push(',');
    }
    payload.push_str("|R:");
    for card in normalized_set(&r.restricted_cards) {
        payload.push_str(&card);
        payload.push(',');
    }
    payload.push_str("|U:");
    for card in normalized_set(&effective.unbanned_cards) {
        payload.push_str(&card);
        payload.push(',');
    }
    payload.push_str("|HB:");
    for card in normalized_set(&effective.house_banned_cards) {
        payload.push_str(&card);
        payload.push(',');
    }
    payload.push_str("|HR:");
    for card in normalized_set(&effective.house_restricted_cards) {
        payload.push_str(&card);
        payload.push(',');
    }
    fnv1a_64(payload.as_bytes())
}
