//! Canonical Rule-0 decklist validation combining `DecklistVisibility` privacy
//! projection, Partner / Friends-Forever / Background 5-bit WUBRG color-identity
//! union legality, and Ante starter-deck exemption.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! pure-integer (zero floating-point math), and strictly ASCII.

use ef_core::digest::fnv1a_64;
use serde::{Deserialize, Serialize};

use crate::rule0::{AnteRulesetMode, DecklistVisibility};

/// 5-bit WUBRG color-identity constants.
pub const WUBRG_CI_W: u8 = 0b0000_0001;
pub const WUBRG_CI_U: u8 = 0b0000_0010;
pub const WUBRG_CI_B: u8 = 0b0000_0100;
pub const WUBRG_CI_R: u8 = 0b0000_1000;
pub const WUBRG_CI_G: u8 = 0b0001_0000;
pub const WUBRG_CI_MASK: u8 = WUBRG_CI_W | WUBRG_CI_U | WUBRG_CI_B | WUBRG_CI_R | WUBRG_CI_G;

/// Role requesting access to a validated Rule-0 decklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecklistViewerRole {
    Owner,
    HostValidator,
    Opponent,
    Spectator,
}

impl DecklistViewerRole {
    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_u8_mod(raw: u8) -> Self {
        match raw % 4 {
            0 => Self::Owner,
            1 => Self::HostValidator,
            2 => Self::Opponent,
            _ => Self::Spectator,
        }
    }
}

/// Authoritative privacy predicate for [`DecklistVisibility`].
///
/// Under [`DecklistVisibility::Closed`], ONLY [`DecklistViewerRole::Owner`] and
/// [`DecklistViewerRole::HostValidator`] may inspect the decklist cards.
#[must_use]
pub const fn can_read_decklist(visibility: DecklistVisibility, viewer: DecklistViewerRole) -> bool {
    match visibility {
        DecklistVisibility::Open => true,
        DecklistVisibility::Closed => matches!(
            viewer,
            DecklistViewerRole::Owner | DecklistViewerRole::HostValidator
        ),
    }
}

/// Commander pairing archetype participating in a Rule-0 color-identity union.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum CanonicalPairKind {
    #[default]
    Single,
    Partner,
    FriendsForever,
    ChooseABackground,
}

/// Computes the symmetric 5-bit WUBRG color-identity union of one or two commanders.
#[must_use]
pub const fn partner_ci_union(primary_mask: u8, secondary_mask: Option<u8>) -> u8 {
    let second = match secondary_mask {
        Some(m) => m,
        None => 0,
    };
    (primary_mask | second) & WUBRG_CI_MASK
}

/// Returns `true` when `card_mask` fits strictly within `union_mask` (5-bit WUBRG).
#[must_use]
pub const fn is_card_ci_legal(card_mask: u8, union_mask: u8) -> bool {
    ((card_mask & WUBRG_CI_MASK) & !(union_mask & WUBRG_CI_MASK)) == 0
}

/// Card entry checked by [`validate_canonical_rule0`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0CardSpec {
    pub name: String,
    pub color_identity_mask: u8,
}

/// Ante starter-deck exemption summary guaranteeing unloseable starters and
/// permanent learned gem designs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnteStarterExemption {
    pub ante_mode: AnteRulesetMode,
    pub is_starter_deck: bool,
    pub wager_exempt: bool,
    pub can_be_lost_in_ante: bool,
    pub learned_designs_at_risk: u32,
}

/// Evaluates Ante starter-deck exemption unconditionally.
#[must_use]
pub const fn evaluate_ante_starter_exemption(
    ante_mode: AnteRulesetMode,
    is_starter_deck: bool,
) -> AnteStarterExemption {
    let ante_enabled = ante_mode.is_enabled();
    let wager_exempt = is_starter_deck || !ante_enabled;
    AnteStarterExemption {
        ante_mode,
        is_starter_deck,
        wager_exempt,
        can_be_lost_in_ante: ante_enabled && !is_starter_deck,
        learned_designs_at_risk: 0,
    }
}

/// Input bundle for [`validate_canonical_rule0`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalRule0Input {
    pub visibility: DecklistVisibility,
    pub viewer: DecklistViewerRole,
    pub pair_kind: CanonicalPairKind,
    pub primary_commander_ci: u8,
    pub secondary_commander_ci: Option<u8>,
    pub ante_mode: AnteRulesetMode,
    pub is_starter_deck: bool,
    pub deck_cards: Vec<Rule0CardSpec>,
}

/// Deterministic privacy-projected canonical Rule-0 validation result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanonicalRule0ValidationResult {
    pub visibility: DecklistVisibility,
    pub viewer: DecklistViewerRole,
    pub pair_kind: CanonicalPairKind,
    pub union_ci_mask: u8,
    pub total_card_count: usize,
    pub cards_redacted: bool,
    /// Exposed card names (empty whenever `cards_redacted == true`).
    pub visible_card_names: Vec<String>,
    /// Count of off-color cards violating the partner color-identity union.
    pub ci_violation_count: usize,
    /// Offending card names (empty whenever `cards_redacted == true` to prevent leaks!).
    pub visible_violation_names: Vec<String>,
    pub exemption: AnteStarterExemption,
    pub is_legal: bool,
    pub digest_fnv1a64: u64,
}

impl CanonicalRule0ValidationResult {
    /// Returns `true` if any secret canary card name appears in either exposed vector.
    #[must_use]
    pub fn leaks_any_canary(&self, canaries: &[&str]) -> bool {
        for needle in canaries {
            if self.visible_card_names.iter().any(|c| c == needle)
                || self.visible_violation_names.iter().any(|c| c == needle)
            {
                return true;
            }
        }
        false
    }
}

/// Executes canonical Rule-0 validation combining privacy projection,
/// Partner/Friends-Forever/Background CI union checking, and Ante starter-deck
/// exemption, sealed with `ef_core::digest::fnv1a_64`.
#[must_use]
pub fn validate_canonical_rule0(input: &CanonicalRule0Input) -> CanonicalRule0ValidationResult {
    let union_ci_mask = partner_ci_union(input.primary_commander_ci, input.secondary_commander_ci);
    let readable = can_read_decklist(input.visibility, input.viewer);
    let exemption = evaluate_ante_starter_exemption(input.ante_mode, input.is_starter_deck);

    let mut ci_violation_count = 0usize;
    let mut visible_card_names = Vec::new();
    let mut visible_violation_names = Vec::new();

    for card in &input.deck_cards {
        let legal_ci = is_card_ci_legal(card.color_identity_mask, union_ci_mask);
        if !legal_ci {
            ci_violation_count = ci_violation_count.saturating_add(1);
        }
        if readable {
            visible_card_names.push(card.name.clone());
            if !legal_ci {
                visible_violation_names.push(card.name.clone());
            }
        }
    }

    let mut result = CanonicalRule0ValidationResult {
        visibility: input.visibility,
        viewer: input.viewer,
        pair_kind: input.pair_kind,
        union_ci_mask,
        total_card_count: input.deck_cards.len(),
        cards_redacted: !readable,
        visible_card_names,
        ci_violation_count,
        visible_violation_names,
        exemption,
        is_legal: ci_violation_count == 0,
        digest_fnv1a64: 0,
    };
    result.digest_fnv1a64 = serde_json::to_vec(&result)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0);
    result
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): under `DecklistVisibility::Closed`, neither
    /// `Opponent` nor `Spectator` may read the decklist.
    #[kani::proof]
    fn kani_closed_decklist_hidden_from_non_owner_non_host() {
        let open: bool = kani::any();
        let visibility = if open {
            DecklistVisibility::Open
        } else {
            DecklistVisibility::Closed
        };
        let viewer = DecklistViewerRole::from_u8_mod(kani::any());
        let readable = can_read_decklist(visibility, viewer);

        if matches!(visibility, DecklistVisibility::Closed)
            && matches!(
                viewer,
                DecklistViewerRole::Opponent | DecklistViewerRole::Spectator
            )
        {
            assert!(!readable);
        }
        if matches!(
            viewer,
            DecklistViewerRole::Owner | DecklistViewerRole::HostValidator
        ) {
            assert!(readable);
        }
    }

    /// Harness 2 (zero-escape): partner 5-bit WUBRG color-identity union is
    /// symmetric and strictly contains both individual masks.
    #[kani::proof]
    fn kani_partner_ci_union_symmetric_and_monotonic() {
        let a: u8 = kani::any();
        let b: u8 = kani::any();
        let ab = partner_ci_union(a, Some(b));
        let ba = partner_ci_union(b, Some(a));

        assert_eq!(ab, ba);
        assert!(is_card_ci_legal(a, ab));
        assert!(is_card_ci_legal(b, ab));
    }
}
