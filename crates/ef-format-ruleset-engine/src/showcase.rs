//! Deterministic showcase summary exercising built-in formats, Rule-0 overrides, and validation.

use std::collections::BTreeSet;

use ef_mtg_deckbuilder::{DeckEntry, DeckList};
use ef_mtg_rules::{Color, ColorIdentity};
use serde::{Deserialize, Serialize};

use crate::catalog::default_extended_catalog;
use crate::formats::{FormatId, all_builtin_rulesets, builtin_ruleset};
use crate::overrides::{EffectiveRuleset, LobbyRulesetOverride, apply_ruleset_override};
use crate::validator::{is_card_legal_in_ruleset, validate_deck_against_ruleset};

/// Summary of one built-in format in the showcase output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatSummaryRow {
    /// Format slug.
    pub slug: String,
    /// Display name.
    pub display_name: String,
    /// Starting life total.
    pub starting_life: i32,
    /// Minimum deck size.
    pub min_deck_size: u32,
    /// Copy limit (`None` = unlimited).
    pub copy_limit: Option<u32>,
    /// Number of banned cards in base ruleset.
    pub banned_count: usize,
    /// Number of restricted cards in base ruleset.
    pub restricted_count: usize,
}

/// Before/after legality assertions for the showcase Rule-0 pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseRule0Checks {
    /// Whether Mana Crypt was legal before the Rule-0 unban.
    pub mana_crypt_legal_before: bool,
    /// Whether Mana Crypt is legal after the Rule-0 unban.
    pub mana_crypt_legal_after: bool,
    /// Whether Sol Ring is legal after the Rule-0 house ban.
    pub sol_ring_legal_after: bool,
}

/// Complete showcase payload emitted by [`run_format_ruleset_engine_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormatRulesetEngineShowcase {
    /// Number of built-in formats registered.
    pub builtin_format_count: usize,
    /// Number of cards in [`default_extended_catalog`].
    pub extended_catalog_count: usize,
    /// Summary row per built-in format.
    pub formats: Vec<FormatSummaryRow>,
    /// Deterministic FNV-1a hash of unmodified Commander ruleset.
    pub base_commander_hash: u64,
    /// Deterministic FNV-1a hash of Rule-0 Commander ruleset.
    pub rule0_commander_hash: u64,
    /// Human-readable diffs applied by the showcase Rule-0 override.
    pub rule0_diff_badges: Vec<String>,
    /// Before/after legality checks for Mana Crypt and Sol Ring.
    pub rule0_checks: ShowcaseRule0Checks,
    /// Whether the sample Commander deck with unbanned Mana Crypt & house-banned Sol Ring passed.
    pub sample_deck_legal: bool,
}

/// Executes a deterministic end-to-end showcase across all 13 built-in formats and Rule-0 overrides.
#[must_use]
pub fn run_format_ruleset_engine_showcase() -> FormatRulesetEngineShowcase {
    let catalog = default_extended_catalog();
    let formats: Vec<FormatSummaryRow> = all_builtin_rulesets()
        .into_iter()
        .map(|r| FormatSummaryRow {
            slug: r.format_id.slug().to_owned(),
            display_name: r.display_name,
            starting_life: r.starting_life,
            min_deck_size: r.deck_size.min_deck_size,
            copy_limit: r.deck_size.copy_limit,
            banned_count: r.banned_cards.len(),
            restricted_count: r.restricted_cards.len(),
        })
        .collect();

    let base_cmd = builtin_ruleset(FormatId::Commander);
    let base_effective = EffectiveRuleset::from_base(base_cmd.clone());

    let mut unbanned = BTreeSet::new();
    unbanned.insert("Mana Crypt".to_owned());
    let mut house_banned = BTreeSet::new();
    house_banned.insert("Sol Ring".to_owned());

    let rule0 = LobbyRulesetOverride {
        unbanned_cards: unbanned,
        house_banned_cards: house_banned,
        enforce_color_identity: Some(false),
        starting_life_override: Some(60),
        custom_label: Some("Friday Chaos Pod".to_owned()),
        ..LobbyRulesetOverride::default()
    };

    let rule0_effective =
        apply_ruleset_override(&base_cmd, &rule0, 0, 0).expect("admin seat 0 is authorized");

    let mono_blue = ColorIdentity::from_color(Color::Blue);
    let mana_crypt_before =
        is_card_legal_in_ruleset("Mana Crypt", mono_blue, &base_effective, &catalog).is_legal;
    let mana_crypt_after =
        is_card_legal_in_ruleset("Mana Crypt", mono_blue, &rule0_effective, &catalog).is_legal;
    let sol_ring_after =
        is_card_legal_in_ruleset("Sol Ring", mono_blue, &rule0_effective, &catalog).is_legal;

    let mut deck = DeckList::new();
    deck.commander
        .push(DeckEntry::new(1, "Urza, Lord High Artificer"));
    deck.deck.push(DeckEntry::new(1, "Mana Crypt"));
    deck.deck.push(DeckEntry::new(1, "Lightning Bolt"));
    deck.deck.push(DeckEntry::new(97, "Island"));
    let report = validate_deck_against_ruleset(&deck, &rule0_effective, &catalog);

    FormatRulesetEngineShowcase {
        builtin_format_count: formats.len(),
        extended_catalog_count: catalog.cards().len(),
        formats,
        base_commander_hash: base_effective.effective_ruleset_hash,
        rule0_commander_hash: rule0_effective.effective_ruleset_hash,
        rule0_diff_badges: rule0_effective
            .rule0_diffs
            .iter()
            .map(|d| d.summary.clone())
            .collect(),
        rule0_checks: ShowcaseRule0Checks {
            mana_crypt_legal_before: mana_crypt_before,
            mana_crypt_legal_after: mana_crypt_after,
            sol_ring_legal_after: sol_ring_after,
        },
        sample_deck_legal: report.is_legal,
    }
}

/// Runs [`run_format_ruleset_engine_showcase`] and returns pretty-printed JSON.
#[must_use]
pub fn run_format_ruleset_engine_showcase_json() -> String {
    serde_json::to_string_pretty(&run_format_ruleset_engine_showcase())
        .expect("showcase serialization is infallible")
}
