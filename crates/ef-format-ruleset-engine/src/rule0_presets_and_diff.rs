//! Customizable Rule-0 lobby admin banlist presets, structured house override diffs,
//! order-independent FNV-1a compatibility hashing, unloseable starter-deck legality
//! floors, and decklist privacy compatibility checks.
//!
//! Pure integer math, zero network I/O, `wasm32`-clean.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::fnv1a_64;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::formats::{FormatId, FormatRuleset, normalize_card_name};
use crate::overrides::{
    AnteRulesetMode, DecklistVisibility, EffectiveRuleset, ForgedVariantPolicy,
    LobbyRulesetOverride, Rule0DiffEntry, RulesetError, apply_ruleset_override,
};
use crate::rule0_conflict_and_parity_gate::{StarterFloorDecision, evaluate_starter_floor_pure};

/// Built-in customizable Rule-0 lobby admin presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0AdminPreset {
    ClassicCommander,
    CompetitiveEdh,
    NoBannedListTest,
    AnteEnabledOptIn,
    PauperCommander,
}

impl Rule0AdminPreset {
    /// All five canonical Rule-0 lobby admin presets.
    pub const ALL: [Self; 5] = [
        Self::ClassicCommander,
        Self::CompetitiveEdh,
        Self::NoBannedListTest,
        Self::AnteEnabledOptIn,
        Self::PauperCommander,
    ];

    /// Stable snake-case identifier slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::ClassicCommander => "classic_commander",
            Self::CompetitiveEdh => "competitive_edh",
            Self::NoBannedListTest => "no_banned_list_test",
            Self::AnteEnabledOptIn => "ante_enabled_opt_in",
            Self::PauperCommander => "pauper_commander",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::ClassicCommander => "Classic Commander",
            Self::CompetitiveEdh => "Competitive EDH",
            Self::NoBannedListTest => "No-Banned-List Test",
            Self::AnteEnabledOptIn => "Ante Enabled (Opt-In)",
            Self::PauperCommander => "Pauper Commander",
        }
    }

    /// Returns the immutable baseline specification for this preset.
    #[must_use]
    pub const fn spec(self) -> Rule0PresetSpec {
        match self {
            Self::ClassicCommander => Rule0PresetSpec {
                preset: self,
                base_format: FormatId::Commander,
                starting_life: 40,
                ante_mode: AnteRulesetMode::Disabled,
                default_visibility: DecklistVisibility::Closed,
                banlist_baseline: BanlistBaseline::Standard,
                starter_decks_always_legal: true,
                starter_decks_ante_exempt: true,
            },
            Self::CompetitiveEdh => Rule0PresetSpec {
                preset: self,
                base_format: FormatId::Commander,
                starting_life: 40,
                ante_mode: AnteRulesetMode::Disabled,
                default_visibility: DecklistVisibility::Open,
                banlist_baseline: BanlistBaseline::Standard,
                starter_decks_always_legal: true,
                starter_decks_ante_exempt: true,
            },
            Self::NoBannedListTest => Rule0PresetSpec {
                preset: self,
                base_format: FormatId::Commander,
                starting_life: 40,
                ante_mode: AnteRulesetMode::Disabled,
                default_visibility: DecklistVisibility::Open,
                banlist_baseline: BanlistBaseline::Empty,
                starter_decks_always_legal: true,
                starter_decks_ante_exempt: true,
            },
            Self::AnteEnabledOptIn => Rule0PresetSpec {
                preset: self,
                base_format: FormatId::Commander,
                starting_life: 40,
                ante_mode: AnteRulesetMode::EnabledUnanimousOnly,
                default_visibility: DecklistVisibility::Closed,
                banlist_baseline: BanlistBaseline::Standard,
                starter_decks_always_legal: true,
                starter_decks_ante_exempt: true,
            },
            Self::PauperCommander => Rule0PresetSpec {
                preset: self,
                base_format: FormatId::Commander,
                starting_life: 30,
                ante_mode: AnteRulesetMode::Disabled,
                default_visibility: DecklistVisibility::Closed,
                banlist_baseline: BanlistBaseline::Pauper,
                starter_decks_always_legal: true,
                starter_decks_ante_exempt: true,
            },
        }
    }
}

/// Banlist baseline associated with a [`Rule0AdminPreset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BanlistBaseline {
    Standard,
    Empty,
    Pauper,
}

/// Immutable baseline settings for a [`Rule0AdminPreset`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0PresetSpec {
    pub preset: Rule0AdminPreset,
    pub base_format: FormatId,
    pub starting_life: i32,
    pub ante_mode: AnteRulesetMode,
    pub default_visibility: DecklistVisibility,
    pub banlist_baseline: BanlistBaseline,
    pub starter_decks_always_legal: bool,
    pub starter_decks_ante_exempt: bool,
}

/// House override operation applied by a Rule-0 lobby admin.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HouseOverrideOp {
    Ban,
    Unban,
    Restrict,
}

impl HouseOverrideOp {
    /// Stable lowercase label used in canonical compatibility hashing.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ban => "ban",
            Self::Unban => "unban",
            Self::Restrict => "restrict",
        }
    }
}

/// Single Rule-0 house banlist override entry.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HouseOverrideEntry {
    pub card_name: String,
    pub op: HouseOverrideOp,
}

/// Fail-closed validation errors for Rule-0 preset override diffs.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Rule0PresetError {
    #[error("empty card name in house override")]
    EmptyCardName,
    #[error("conflicting ban and unban override for card `{card_name}`")]
    ConflictingBanAndUnban { card_name: String },
    #[error("starter-deck legality floor blocks banning protected card `{card_name}`")]
    StarterDeckCardBanned { card_name: String },
}

/// Override flags for a single card from one source (ban vs unban).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OverridePairFlags {
    pub ban: bool,
    pub unban: bool,
}

/// Pure scalar check for a ban/unban conflict on the same card (shared with Kani proofs).
pub const fn apply_override_pair_checked(
    a: OverridePairFlags,
    b: OverridePairFlags,
) -> Result<(), &'static str> {
    if (a.ban || b.ban) && (a.unban || b.unban) {
        Err("conflicting ban and unban override")
    } else {
        Ok(())
    }
}

/// Pure order-independent pair combiner (commutative over `a` and `b`).
#[must_use]
pub const fn order_independent_pair_hash(a: u64, b: u64) -> u64 {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    h ^= lo;
    h = h.wrapping_mul(0x0100_0000_01b3);
    h ^= hi;
    h = h.wrapping_mul(0x0100_0000_01b3);
    h
}

/// Validated, canonical Rule-0 preset override diff and compatibility hash report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0PresetDiffReport {
    pub preset: Rule0AdminPreset,
    pub ante_mode: AnteRulesetMode,
    pub effective_visibility: DecklistVisibility,
    pub starter_decks_always_legal: bool,
    pub starter_decks_ante_exempt: bool,
    pub canonical_overrides: Vec<HouseOverrideEntry>,
    pub banned_count: usize,
    pub unbanned_count: usize,
    pub restricted_count: usize,
    pub compatibility_hash_u64: u64,
    pub compatibility_hash_hex: String,
}

/// Validates Rule-0 overrides against conflict and starter-deck floor rules, then emits
/// a canonical order-independent FNV-1a compatibility hash reusing `ef_commander_live_session::fnv1a_64`.
pub fn build_rule0_preset_diff(
    preset: Rule0AdminPreset,
    overrides: &[HouseOverrideEntry],
    starter_deck_cards: &[&str],
    visibility_override: Option<DecklistVisibility>,
) -> Result<Rule0PresetDiffReport, Rule0PresetError> {
    let spec = preset.spec();
    let effective_visibility = visibility_override.unwrap_or(spec.default_visibility);

    let starter_set: BTreeSet<String> = starter_deck_cards
        .iter()
        .map(|name| normalize_card_name(name))
        .filter(|name| !name.is_empty())
        .collect();

    let mut op_flags: BTreeMap<String, (bool, bool, bool)> = BTreeMap::new();
    for entry in overrides {
        let normalized = normalize_card_name(&entry.card_name);
        if normalized.is_empty() {
            return Err(Rule0PresetError::EmptyCardName);
        }
        let flags = op_flags
            .entry(normalized.clone())
            .or_insert((false, false, false));
        match entry.op {
            HouseOverrideOp::Ban => {
                flags.0 = true;
            }
            HouseOverrideOp::Unban => {
                flags.1 = true;
            }
            HouseOverrideOp::Restrict => {
                flags.2 = true;
            }
        }
        if apply_override_pair_checked(
            OverridePairFlags {
                ban: flags.0,
                unban: flags.1,
            },
            OverridePairFlags::default(),
        )
        .is_err()
        {
            return Err(Rule0PresetError::ConflictingBanAndUnban {
                card_name: normalized,
            });
        }
        if spec.starter_decks_always_legal && flags.0 && starter_set.contains(&normalized) {
            return Err(Rule0PresetError::StarterDeckCardBanned {
                card_name: normalized,
            });
        }
    }

    let mut canonical_overrides = Vec::new();
    let mut banned_count = 0usize;
    let mut unbanned_count = 0usize;
    let mut restricted_count = 0usize;

    for (card_name, (is_ban, is_unban, is_restrict)) in op_flags {
        if is_ban {
            banned_count = banned_count.saturating_add(1);
            canonical_overrides.push(HouseOverrideEntry {
                card_name: card_name.clone(),
                op: HouseOverrideOp::Ban,
            });
        }
        if is_unban {
            unbanned_count = unbanned_count.saturating_add(1);
            canonical_overrides.push(HouseOverrideEntry {
                card_name: card_name.clone(),
                op: HouseOverrideOp::Unban,
            });
        }
        if is_restrict {
            restricted_count = restricted_count.saturating_add(1);
            canonical_overrides.push(HouseOverrideEntry {
                card_name,
                op: HouseOverrideOp::Restrict,
            });
        }
    }

    // Build canonical order-independent payload string hashed with shared `fnv1a_64`.
    let visibility_slug = match effective_visibility {
        DecklistVisibility::Closed => "closed",
        DecklistVisibility::Open => "open",
    };
    let ante_slug = match spec.ante_mode {
        AnteRulesetMode::Disabled => "disabled",
        AnteRulesetMode::EnabledUnanimousOnly => "enabled_unanimous_only",
    };
    let mut payload = format!(
        "RULE0:{}:{}:{}:{}:{}",
        preset.slug(),
        ante_slug,
        visibility_slug,
        spec.starter_decks_always_legal,
        spec.starter_decks_ante_exempt
    );
    for entry in &canonical_overrides {
        payload.push('|');
        payload.push_str(entry.op.as_str());
        payload.push(':');
        payload.push_str(&entry.card_name.len().to_string());
        payload.push(':');
        payload.push_str(&entry.card_name);
    }

    let compatibility_hash_u64 = fnv1a_64(payload.as_bytes());
    let compatibility_hash_hex = format!("{compatibility_hash_u64:016x}");

    Ok(Rule0PresetDiffReport {
        preset,
        ante_mode: spec.ante_mode,
        effective_visibility,
        starter_decks_always_legal: spec.starter_decks_always_legal,
        starter_decks_ante_exempt: spec.starter_decks_ante_exempt,
        canonical_overrides,
        banned_count,
        unbanned_count,
        restricted_count,
        compatibility_hash_u64,
        compatibility_hash_hex,
    })
}

/// Checks whether two Rule-0 preset reports are compatible for matchmaking join.
#[must_use]
pub const fn rule0_reports_compatible(
    a: &Rule0PresetDiffReport,
    b: &Rule0PresetDiffReport,
) -> bool {
    a.compatibility_hash_u64 == b.compatibility_hash_u64
}

/// Instant Rule-0 diff preview comparing two ruleset states without mutating lobby state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0InstantDiffPreview {
    /// Format identifier of the resulting ruleset.
    pub format_id: FormatId,
    /// FNV-1a compatibility hash before the override.
    pub base_ruleset_hash: u64,
    /// Lowercase 16-char hex string for `base_ruleset_hash`.
    pub base_ruleset_hash_hex: String,
    /// FNV-1a compatibility hash after the override.
    pub proposed_ruleset_hash: u64,
    /// Lowercase 16-char hex string for `proposed_ruleset_hash`.
    pub proposed_ruleset_hash_hex: String,
    /// `true` when the override changes the compatibility hash.
    pub hash_changed: bool,
    /// Sorted normalized cards newly banned compared to the baseline.
    pub added_bans: Vec<String>,
    /// Sorted normalized cards removed from the baseline banlist.
    pub removed_bans: Vec<String>,
    /// Sorted normalized cards newly restricted compared to the baseline.
    pub added_restrictions: Vec<String>,
    /// Sorted normalized cards removed from the baseline restricted list.
    pub removed_restrictions: Vec<String>,
    /// Starting life before applying the override.
    pub starting_life_before: i32,
    /// Starting life after applying the override.
    pub starting_life_after: i32,
    /// Peer decklist visibility before applying the override.
    pub visibility_before: DecklistVisibility,
    /// Peer decklist visibility after applying the override.
    pub visibility_after: DecklistVisibility,
    /// Opt-in ante wagering mode before applying the override.
    pub ante_mode_before: AnteRulesetMode,
    /// Opt-in ante wagering mode after applying the override.
    pub ante_mode_after: AnteRulesetMode,
    /// Forged variant legality policy before applying the override.
    pub forged_policy_before: ForgedVariantPolicy,
    /// Forged variant legality policy after applying the override.
    pub forged_policy_after: ForgedVariantPolicy,
    /// Structured deviation badges emitted by `apply_ruleset_override`.
    pub rule0_diffs: Vec<Rule0DiffEntry>,
    /// Normalized starter-deck card names present in `added_bans`.
    pub starter_cards_newly_banned: Vec<String>,
    /// Starter-deck legality floor evaluation under the proposed ruleset.
    pub starter_floor_decision: StarterFloorDecision,
    /// Single-line ASCII summary suitable for live lobby admin preview badges.
    pub summary_line: String,
}

fn normalized_card_set(cards: &BTreeSet<String>) -> BTreeSet<String> {
    cards
        .iter()
        .map(|name| normalize_card_name(name))
        .filter(|name| !name.is_empty())
        .collect()
}

fn visibility_slug(vis: DecklistVisibility) -> &'static str {
    match vis {
        DecklistVisibility::Closed => "closed",
        DecklistVisibility::Open => "open",
    }
}

fn ante_slug(mode: AnteRulesetMode) -> &'static str {
    match mode {
        AnteRulesetMode::Disabled => "off",
        AnteRulesetMode::EnabledUnanimousOnly => "unanimous",
    }
}

fn forged_slug(policy: ForgedVariantPolicy) -> &'static str {
    match policy {
        ForgedVariantPolicy::TournamentNormalized => "normalized",
        ForgedVariantPolicy::ForgedEnabled => "enabled",
    }
}

/// Computes an instant diff preview between two [`EffectiveRuleset`] snapshots.
#[must_use]
pub fn diff_effective_rulesets(
    before: &EffectiveRuleset,
    after: &EffectiveRuleset,
    starter_deck_cards: &[&str],
    explicit_admin_block_starters: bool,
) -> Rule0InstantDiffPreview {
    let base_bans = normalized_card_set(&before.ruleset.banned_cards);
    let next_bans = normalized_card_set(&after.ruleset.banned_cards);
    let added_bans: Vec<String> = next_bans.difference(&base_bans).cloned().collect();
    let removed_bans: Vec<String> = base_bans.difference(&next_bans).cloned().collect();

    let base_restricts = normalized_card_set(&before.ruleset.restricted_cards);
    let next_restricts = normalized_card_set(&after.ruleset.restricted_cards);
    let added_restrictions: Vec<String> = next_restricts
        .difference(&base_restricts)
        .cloned()
        .collect();
    let removed_restrictions: Vec<String> = base_restricts
        .difference(&next_restricts)
        .cloned()
        .collect();

    let starter_set: BTreeSet<String> = starter_deck_cards
        .iter()
        .map(|name| normalize_card_name(name))
        .filter(|name| !name.is_empty())
        .collect();
    let starter_cards_newly_banned: Vec<String> = added_bans
        .iter()
        .filter(|card| starter_set.contains(card.as_str()))
        .cloned()
        .collect();
    let starter_floor_decision = evaluate_starter_floor_pure(
        true,
        explicit_admin_block_starters,
        starter_cards_newly_banned.is_empty(),
    );

    let mut parts = Vec::new();
    if !added_bans.is_empty() || !removed_bans.is_empty() {
        parts.push(format!(
            "bans +{}/-{}",
            added_bans.len(),
            removed_bans.len()
        ));
    }
    if !added_restrictions.is_empty() || !removed_restrictions.is_empty() {
        parts.push(format!(
            "restrict +{}/-{}",
            added_restrictions.len(),
            removed_restrictions.len()
        ));
    }
    if before.ruleset.starting_life != after.ruleset.starting_life {
        parts.push(format!(
            "life {}->{}",
            before.ruleset.starting_life, after.ruleset.starting_life
        ));
    }
    if before.decklist_visibility != after.decklist_visibility {
        parts.push(format!(
            "visibility {}->{}",
            visibility_slug(before.decklist_visibility),
            visibility_slug(after.decklist_visibility)
        ));
    }
    if before.ante_mode != after.ante_mode {
        parts.push(format!(
            "ante {}->{}",
            ante_slug(before.ante_mode),
            ante_slug(after.ante_mode)
        ));
    }
    if before.forged_variant_policy != after.forged_variant_policy {
        parts.push(format!(
            "forged {}->{}",
            forged_slug(before.forged_variant_policy),
            forged_slug(after.forged_variant_policy)
        ));
    }
    if !starter_cards_newly_banned.is_empty() || explicit_admin_block_starters {
        let floor_label = match starter_floor_decision {
            StarterFloorDecision::LegalBaseFormat => "legal_base_format",
            StarterFloorDecision::LegalStarterFloor => "legal_starter_floor",
            StarterFloorDecision::RejectedBaseFormat => "rejected_base_format",
            StarterFloorDecision::RejectedAdminOverride => "rejected_admin_override",
        };
        parts.push(format!("starter_floor={floor_label}"));
    }

    let summary_line = if parts.is_empty() {
        if before.effective_ruleset_hash == after.effective_ruleset_hash {
            "no changes".to_owned()
        } else {
            "rules updated".to_owned()
        }
    } else {
        parts.join(" | ")
    };

    Rule0InstantDiffPreview {
        format_id: after.ruleset.format_id,
        base_ruleset_hash: before.effective_ruleset_hash,
        base_ruleset_hash_hex: format!("{:016x}", before.effective_ruleset_hash),
        proposed_ruleset_hash: after.effective_ruleset_hash,
        proposed_ruleset_hash_hex: format!("{:016x}", after.effective_ruleset_hash),
        hash_changed: before.effective_ruleset_hash != after.effective_ruleset_hash,
        added_bans,
        removed_bans,
        added_restrictions,
        removed_restrictions,
        starting_life_before: before.ruleset.starting_life,
        starting_life_after: after.ruleset.starting_life,
        visibility_before: before.decklist_visibility,
        visibility_after: after.decklist_visibility,
        ante_mode_before: before.ante_mode,
        ante_mode_after: after.ante_mode,
        forged_policy_before: before.forged_variant_policy,
        forged_policy_after: after.forged_variant_policy,
        rule0_diffs: after.rule0_diffs.clone(),
        starter_cards_newly_banned,
        starter_floor_decision,
        summary_line,
    }
}

/// Previews the exact ban/unban/format-override delta of applying `proposed_override`
/// to `base` without mutating any active lobby state.
///
/// # Errors
///
/// Returns [`RulesetError`] if `proposed_override` violates safety or numeric bounds.
pub fn preview_rule0_override_diff(
    base: &FormatRuleset,
    proposed_override: &LobbyRulesetOverride,
    starter_deck_cards: &[&str],
    explicit_admin_block_starters: bool,
) -> Result<Rule0InstantDiffPreview, RulesetError> {
    let before = EffectiveRuleset::from_base(base.clone());
    let after = apply_ruleset_override(base, proposed_override, 0, 0)?;
    Ok(diff_effective_rulesets(
        &before,
        &after,
        starter_deck_cards,
        explicit_admin_block_starters,
    ))
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that any combination of Ban and Unban for the same card
    /// fails closed with `Err(_)`, and non-conflicting combinations succeed.
    #[kani::proof]
    fn verify_ban_unban_conflict_fails_closed() {
        let a = OverridePairFlags {
            ban: kani::any(),
            unban: kani::any(),
        };
        let b = OverridePairFlags {
            ban: kani::any(),
            unban: kani::any(),
        };

        let res = apply_override_pair_checked(a, b);
        let conflict = (a.ban || b.ban) && (a.unban || b.unban);
        if conflict {
            assert!(res.is_err());
        } else {
            assert!(res.is_ok());
        }
    }

    /// Proves unconditionally that the pair hash combiner is strictly order-independent
    /// across any 2-element swap.
    #[kani::proof]
    fn verify_override_hash_order_independent_swap() {
        let a: u64 = kani::any();
        let b: u64 = kani::any();
        assert!(order_independent_pair_hash(a, b) == order_independent_pair_hash(b, a));
    }
}
