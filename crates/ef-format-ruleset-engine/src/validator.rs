//! Complete deck and per-card legality validator over [`EffectiveRuleset`].

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_deckbuilder::{
    CardCatalogSnapshot, CatalogCardEntry, DeckList, Rarity, is_basic_land_name,
};
use ef_mtg_rules::{ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

use crate::catalog::{hybrid_pairs_for_card, matches_color_identity};
use crate::formats::{CommanderMode, FormatId, normalize_card_name};
use crate::overrides::{EffectiveRuleset, Rule0DiffEntry};

/// High-level per-card status badge for Arena Deckbuilder collection browsers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardLegalityStatus {
    /// Card is legal in the effective ruleset.
    Legal,
    /// Card is banned by the base format banlist.
    Banned,
    /// Card is explicitly house-banned by the lobby admin.
    HouseBanned,
    /// Card is legal as a 1-of (restricted by format or house rule).
    Restricted,
    /// Card falls outside the deck's commander color identity.
    ColorIdentityViolation,
    /// Card rarity is disallowed (e.g., non-common in Pauper).
    RarityDisallowed,
    /// Card exceeds the format's mana value cap (e.g., MV > 3 in Tiny Leaders).
    ManaValueCapExceeded,
    /// Card does not exist in the provided catalog snapshot.
    UnknownCard,
}

/// Rule-0 provenance badge showing whether a lobby override affected a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardRule0Badge {
    /// Standard format legality (no Rule-0 override altered this card).
    Standard,
    /// Card was banned in the base format and explicitly unbanned by Rule-0.
    UnbannedByRule0,
    /// Card was banned in the base format and allowed because `disable_banlist` is ON.
    BanlistDisabled,
    /// Card became illegal due to a lobby house ban.
    HouseBanned,
    /// Card became capped at 1 copy due to a lobby house restriction.
    HouseRestricted,
    /// Card became legal because strict color identity enforcement was turned OFF.
    ColorIdentityRelaxed,
    /// Card became legal because hybrid mana relaxation was turned ON.
    HybridRelaxed,
}

/// Result returned by [`is_card_legal_in_ruleset`] for live collection browser badges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardLegalityCheck {
    /// Display name checked.
    pub card_name: String,
    /// `true` if at least 1 copy of this card is legal in the effective ruleset.
    pub is_legal: bool,
    /// Primary status badge (green/red/amber mapping in UI).
    pub status: CardLegalityStatus,
    /// Rule-0 override provenance badge.
    pub rule0_badge: CardRule0Badge,
    /// Maximum copies permitted (`None` = unlimited).
    pub max_copies: Option<u32>,
    /// Optional human-readable explanation of any override or violation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Deck-level structural legality violation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeckIssue {
    /// Deck has fewer cards than the effective minimum.
    DeckSizeTooSmall {
        /// Minimum required count.
        min: u32,
        /// Actual count.
        actual: u32,
    },
    /// Deck has more cards than the effective maximum.
    DeckSizeTooLarge {
        /// Maximum allowed count.
        max: u32,
        /// Actual count.
        actual: u32,
    },
    /// Sideboard exceeds the effective maximum.
    SideboardTooLarge {
        /// Maximum allowed sideboard count.
        max: u32,
        /// Actual sideboard count.
        actual: u32,
    },
    /// Command-zone format is missing a commander.
    MissingCommander,
    /// Deck specifies more commanders than allowed.
    TooManyCommanders {
        /// Maximum allowed commanders.
        max: usize,
        /// Actual count.
        actual: usize,
    },
    /// Designated commander is not eligible under the effective ruleset.
    IneligibleCommander {
        /// Offending card name.
        card_name: String,
        /// Human-readable reason.
        reason: String,
    },
    /// Two designated commanders cannot be paired legally.
    IncompatibleCommanders {
        /// First commander name.
        first: String,
        /// Second commander name.
        second: String,
    },
    /// Oathbreaker deck is missing a Signature Spell (place 1 instant/sorcery in `companion` or as 2nd `commander`).
    MissingSignatureSpell,
    /// Oathbreaker Signature Spell is not an instant or sorcery.
    IneligibleSignatureSpell {
        /// Offending card name.
        card_name: String,
    },
    /// One or more cards exceed the format mana value cap.
    ManaValueCapExceeded {
        /// Maximum allowed mana value.
        max_mv: u32,
        /// Offending card name.
        card_name: String,
        /// Actual mana value.
        actual_mv: u32,
    },
}

/// Per-card legality violation inside a deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardIssue {
    /// Card is banned by the format ruleset.
    Banned {
        /// Offending card name.
        card_name: String,
    },
    /// Card is house-banned by a lobby admin Rule-0 override.
    HouseBanned {
        /// Offending card name.
        card_name: String,
    },
    /// Card exceeds the 1-copy limit of a restricted list (format or house rule).
    RestrictedExceeded {
        /// Offending card name.
        card_name: String,
        /// Actual copies found.
        actual_copies: u32,
        /// `true` if restricted via lobby Rule-0 override.
        house_rule: bool,
    },
    /// Card color identity falls outside the commander color identity.
    ColorIdentityViolation {
        /// Offending card name.
        card_name: String,
        /// Card color identity.
        card_identity: ColorIdentity,
        /// Combined commander color identity.
        commander_identity: ColorIdentity,
    },
    /// Card exceeds the effective copy limit (e.g., 1 in singleton, 4 in constructed).
    CopyLimitExceeded {
        /// Offending card name.
        card_name: String,
        /// Allowed maximum copies.
        max_copies: u32,
        /// Actual copies found.
        actual_copies: u32,
    },
    /// Card rarity is disallowed by the format (e.g., rare/uncommon in Pauper).
    RarityDisallowed {
        /// Offending card name.
        card_name: String,
        /// Card rarity.
        rarity: Rarity,
    },
    /// Card was not found in the catalog snapshot.
    UnknownCard {
        /// Missing card name.
        card_name: String,
    },
}

/// Per-card status summary included inside [`DetailedLegalityReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardLegalityEntry {
    /// Printed card name.
    pub card_name: String,
    /// Total copies across checked sections.
    pub actual_copies: u32,
    /// Maximum allowed copies (`None` = unlimited).
    pub max_allowed_copies: Option<u32>,
    /// Primary status badge.
    pub status: CardLegalityStatus,
    /// Rule-0 provenance badge.
    pub rule0_badge: CardRule0Badge,
    /// Optional explanatory note for Rule-0 overrides or violations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule0_note: Option<String>,
}

/// Full structured legality report produced by [`validate_deck_against_ruleset`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailedLegalityReport {
    /// Format validated against.
    pub format_id: FormatId,
    /// Deterministic FNV-1a hash of the effective ruleset.
    pub effective_ruleset_hash: u64,
    /// `true` iff both `deck_issues` and `card_issues` are empty.
    pub is_legal: bool,
    /// Main deck card count.
    pub mainboard_count: usize,
    /// Sideboard card count.
    pub sideboard_count: usize,
    /// Commander slot card count.
    pub commander_count: usize,
    /// Companion / Signature Spell slot count.
    pub companion_count: usize,
    /// Combined commander color identity.
    pub commander_identity: ColorIdentity,
    /// Deck-level structural violations.
    pub deck_issues: Vec<DeckIssue>,
    /// Per-card legality violations.
    pub card_issues: Vec<CardIssue>,
    /// Per-card status entries including Rule-0 badges.
    pub card_statuses: Vec<CardLegalityEntry>,
    /// Active Rule-0 diffs from the effective ruleset.
    pub rule0_diffs: Vec<Rule0DiffEntry>,
    /// Cards in this deck that became legal due to unban / banlist disable overrides.
    pub rule0_unbanned_hits: Vec<String>,
    /// Cards in this deck that became illegal due to lobby house bans.
    pub rule0_house_banned_hits: Vec<String>,
    /// Cards in this deck that became legal due to color-identity or hybrid relaxation.
    pub rule0_relaxed_hits: Vec<String>,
}

fn is_creature(entry: &CatalogCardEntry) -> bool {
    entry.type_line.to_ascii_lowercase().contains("creature")
}

fn is_planeswalker(entry: &CatalogCardEntry) -> bool {
    entry
        .type_line
        .to_ascii_lowercase()
        .contains("planeswalker")
}

fn is_instant_or_sorcery(entry: &CatalogCardEntry) -> bool {
    let lower = entry.type_line.to_ascii_lowercase();
    lower.contains("instant") || lower.contains("sorcery")
}

fn is_basic_land(name: &str, entry: Option<&CatalogCardEntry>) -> bool {
    entry.is_some_and(CatalogCardEntry::is_basic_land) || is_basic_land_name(name)
}

fn max_copies_for_card(
    name: &str,
    entry: Option<&CatalogCardEntry>,
    ruleset: &EffectiveRuleset,
) -> Option<u32> {
    if is_basic_land(name, entry) {
        return None;
    }
    let restricted = ruleset.ruleset.is_restricted(name) || ruleset.is_house_restricted(name);
    let base_cap = ruleset.ruleset.deck_size.copy_limit;
    if restricted {
        return Some(match base_cap {
            Some(c) => c.min(1),
            None => 1,
        });
    }
    base_cap
}

fn rule0_badge_for_legal_card(
    name: &str,
    entry: Option<&CatalogCardEntry>,
    commander_identity: ColorIdentity,
    ruleset: &EffectiveRuleset,
) -> (CardRule0Badge, Option<String>) {
    if ruleset.is_house_restricted(name) {
        return (
            CardRule0Badge::HouseRestricted,
            Some("House restricted to 1 copy via Rule-0".to_owned()),
        );
    }
    if ruleset.was_base_banned(name) && !ruleset.ruleset.is_banned(name) {
        if ruleset.is_explicitly_unbanned(name) {
            return (
                CardRule0Badge::UnbannedByRule0,
                Some("Unbanned via Lobby Rule-0 override".to_owned()),
            );
        }
        if ruleset.banlist_disabled {
            return (
                CardRule0Badge::BanlistDisabled,
                Some("Allowed because lobby banlist is OFF".to_owned()),
            );
        }
    }
    if let Some(card) = entry
        && !commander_identity.is_empty()
        && !card.color_identity.is_subset_of(commander_identity)
    {
        if !ruleset
            .ruleset
            .commander
            .color_identity
            .enforce_color_identity
        {
            return (
                CardRule0Badge::ColorIdentityRelaxed,
                Some("Allowed because color identity enforcement is OFF".to_owned()),
            );
        }
        if ruleset
            .ruleset
            .commander
            .color_identity
            .hybrid_counts_as_either_color
            && !hybrid_pairs_for_card(card).is_empty()
            && matches_color_identity(card, commander_identity, true)
        {
            return (
                CardRule0Badge::HybridRelaxed,
                Some("Allowed because hybrid counts as either color".to_owned()),
            );
        }
    }
    (CardRule0Badge::Standard, None)
}

/// Checks whether a single card can legally be included in a deck under `ruleset`.
///
/// Pass `ColorIdentity::EMPTY` when checking outside a commander deck or when no commander is selected.
#[must_use]
pub fn is_card_legal_in_ruleset(
    card_name: &str,
    commander_identity: ColorIdentity,
    ruleset: &EffectiveRuleset,
    catalog: &CardCatalogSnapshot,
) -> CardLegalityCheck {
    let trimmed = card_name.trim();
    let entry = catalog.find_by_name(trimmed);
    let max_copies = max_copies_for_card(trimmed, entry, ruleset);

    if ruleset.is_house_banned(trimmed) {
        return CardLegalityCheck {
            card_name: trimmed.to_owned(),
            is_legal: false,
            status: CardLegalityStatus::HouseBanned,
            rule0_badge: CardRule0Badge::HouseBanned,
            max_copies: Some(0),
            note: Some("House banned by Lobby Admin Rule-0".to_owned()),
        };
    }

    if ruleset.ruleset.is_banned(trimmed) {
        return CardLegalityCheck {
            card_name: trimmed.to_owned(),
            is_legal: false,
            status: CardLegalityStatus::Banned,
            rule0_badge: CardRule0Badge::Standard,
            max_copies: Some(0),
            note: Some(format!("Banned in {}", ruleset.ruleset.format_id)),
        };
    }

    let Some(card) = entry else {
        return CardLegalityCheck {
            card_name: trimmed.to_owned(),
            is_legal: false,
            status: CardLegalityStatus::UnknownCard,
            rule0_badge: CardRule0Badge::Standard,
            max_copies,
            note: Some("Card not found in offline catalog".to_owned()),
        };
    };

    if !ruleset.ruleset.rarity_restriction.allows(card.rarity) {
        return CardLegalityCheck {
            card_name: card.name.clone(),
            is_legal: false,
            status: CardLegalityStatus::RarityDisallowed,
            rule0_badge: CardRule0Badge::Standard,
            max_copies,
            note: Some(format!(
                "{} requires {}",
                ruleset.ruleset.format_id,
                ruleset.ruleset.rarity_restriction.label()
            )),
        };
    }

    if let Some(max_mv) = ruleset.ruleset.deck_size.max_mana_value
        && card.mana_value > max_mv
    {
        return CardLegalityCheck {
            card_name: card.name.clone(),
            is_legal: false,
            status: CardLegalityStatus::ManaValueCapExceeded,
            rule0_badge: CardRule0Badge::Standard,
            max_copies,
            note: Some(format!(
                "Mana value {} exceeds cap {max_mv}",
                card.mana_value
            )),
        };
    }

    if ruleset
        .ruleset
        .commander
        .color_identity
        .enforce_color_identity
        && !matches_color_identity(
            card,
            commander_identity,
            ruleset
                .ruleset
                .commander
                .color_identity
                .hybrid_counts_as_either_color,
        )
    {
        return CardLegalityCheck {
            card_name: card.name.clone(),
            is_legal: false,
            status: CardLegalityStatus::ColorIdentityViolation,
            rule0_badge: CardRule0Badge::Standard,
            max_copies,
            note: Some(format!(
                "Color identity {} outside commander {}",
                card.color_identity, commander_identity
            )),
        };
    }

    let (badge, note) =
        rule0_badge_for_legal_card(&card.name, Some(card), commander_identity, ruleset);
    let is_restricted =
        ruleset.ruleset.is_restricted(&card.name) || ruleset.is_house_restricted(&card.name);
    let status = if is_restricted {
        CardLegalityStatus::Restricted
    } else {
        CardLegalityStatus::Legal
    };

    CardLegalityCheck {
        card_name: card.name.clone(),
        is_legal: true,
        status,
        rule0_badge: badge,
        max_copies,
        note,
    }
}

fn check_commander_eligibility(
    entry: &CatalogCardEntry,
    ruleset: &EffectiveRuleset,
) -> Result<(), String> {
    let policy = &ruleset.ruleset.commander;
    if matches!(policy.mode, CommanderMode::Unrestricted) {
        return Ok(());
    }
    if policy.allow_any_creature_commander && is_creature(entry) {
        return Ok(());
    }
    if policy.allow_planeswalker_commander && is_planeswalker(entry) {
        return Ok(());
    }
    match policy.mode {
        CommanderMode::None | CommanderMode::Unrestricted => Ok(()),
        CommanderMode::SingleOrPartner => {
            if entry.can_be_commander() {
                Ok(())
            } else {
                Err("must be a legendary creature or eligible commander".to_owned())
            }
        }
        CommanderMode::PlaneswalkerPlusSignatureSpell => {
            if is_planeswalker(entry) {
                Ok(())
            } else {
                Err("Oathbreaker commander must be a Planeswalker".to_owned())
            }
        }
        CommanderMode::SingleOrPlaneswalker => {
            if entry.can_be_commander() || is_planeswalker(entry) {
                Ok(())
            } else {
                Err("Brawl commander must be a legendary creature or Planeswalker".to_owned())
            }
        }
        CommanderMode::UncommonCreature => {
            if is_creature(entry) && entry.rarity == Rarity::Uncommon {
                Ok(())
            } else {
                Err("Pauper Commander must be an Uncommon creature".to_owned())
            }
        }
    }
}

/// Validates a [`DeckList`] against an [`EffectiveRuleset`] and [`CardCatalogSnapshot`].
///
/// For Oathbreaker decks, place the Signature Spell either in `deck.companion` (1 entry)
/// or as the second entry of `deck.commander`.
#[must_use]
pub fn validate_deck_against_ruleset(
    deck: &DeckList,
    ruleset: &EffectiveRuleset,
    catalog: &CardCatalogSnapshot,
) -> DetailedLegalityReport {
    let mainboard_count = deck.mainboard_count();
    let sideboard_count = deck.sideboard_count();
    let commander_count = deck.commander_count();
    let companion_count: usize = deck
        .companion
        .iter()
        .fold(0usize, |acc, e| acc.saturating_add(e.quantity as usize));

    let mut deck_issues = Vec::new();
    let mut card_issues = Vec::new();
    let mut card_statuses = Vec::new();
    let mut rule0_unbanned_hits = Vec::new();
    let mut rule0_house_banned_hits = Vec::new();
    let mut rule0_relaxed_hits = Vec::new();

    // Precompute normalized banlist/restricted sets once to prevent O(N*M) validation DoS.
    let house_banned_norm: BTreeSet<String> = ruleset
        .house_banned_cards
        .iter()
        .map(|s| normalize_card_name(s))
        .collect();
    let banned_norm: BTreeSet<String> = ruleset
        .ruleset
        .banned_cards
        .iter()
        .map(|s| normalize_card_name(s))
        .collect();
    let house_restricted_norm: BTreeSet<String> = ruleset
        .house_restricted_cards
        .iter()
        .map(|s| normalize_card_name(s))
        .collect();
    let restricted_norm: BTreeSet<String> = ruleset
        .ruleset
        .restricted_cards
        .iter()
        .map(|s| normalize_card_name(s))
        .collect();
    let base_banned_norm: BTreeSet<String> = ruleset
        .base_banned_cards
        .iter()
        .map(|s| normalize_card_name(s))
        .collect();
    let unbanned_norm: BTreeSet<String> = ruleset
        .unbanned_cards
        .iter()
        .map(|s| normalize_card_name(s))
        .collect();

    // Determine commander entries and optional Oathbreaker signature spell with bounded expansion
    // so adversarial `quantity: u32::MAX` payloads fail closed in O(1) time and memory.
    let max_commanders = match ruleset.ruleset.commander.mode {
        CommanderMode::SingleOrPartner => 2,
        CommanderMode::PlaneswalkerPlusSignatureSpell
        | CommanderMode::SingleOrPlaneswalker
        | CommanderMode::UncommonCreature => 1,
        CommanderMode::None | CommanderMode::Unrestricted => usize::MAX,
    };
    let expansion_cap = max_commanders.saturating_add(1).min(4);
    let mut commander_entries: Vec<(String, Option<&CatalogCardEntry>)> = Vec::new();
    let mut commander_total_qty: usize = 0;
    let mut signature_spell_entry: Option<(String, Option<&CatalogCardEntry>)> = None;

    for entry in &deck.commander {
        commander_total_qty = commander_total_qty.saturating_add(entry.quantity as usize);
        let remaining = expansion_cap.saturating_sub(commander_entries.len());
        let to_push = (entry.quantity as usize).min(remaining);
        if to_push > 0 {
            let found = catalog.find_by_name(&entry.name);
            for _ in 0..to_push {
                commander_entries.push((entry.name.clone(), found));
            }
        }
    }

    if ruleset.ruleset.commander.requires_signature_spell() {
        let non_empty_companions: Vec<_> =
            deck.companion.iter().filter(|e| e.quantity > 0).collect();
        if let Some(comp) = non_empty_companions.first() {
            signature_spell_entry = Some((comp.name.clone(), catalog.find_by_name(&comp.name)));
            if non_empty_companions.len() > 1 || companion_count > 1 {
                deck_issues.push(DeckIssue::TooManyCommanders {
                    max: 1,
                    actual: companion_count,
                });
            }
        } else if commander_total_qty == 2 && commander_entries.len() == 2 {
            signature_spell_entry = Some(commander_entries.remove(1));
            commander_total_qty = commander_total_qty.saturating_sub(1);
        }
    }

    // Commander count & eligibility checks.
    let mut commander_identity = ColorIdentity::EMPTY;
    if ruleset.ruleset.commander.requires_commander() {
        if commander_total_qty == 0 {
            deck_issues.push(DeckIssue::MissingCommander);
        } else {
            if commander_total_qty > max_commanders {
                deck_issues.push(DeckIssue::TooManyCommanders {
                    max: max_commanders,
                    actual: commander_total_qty,
                });
            }
            for (cmd_name, cmd_opt) in &commander_entries {
                match cmd_opt {
                    None => card_issues.push(CardIssue::UnknownCard {
                        card_name: cmd_name.clone(),
                    }),
                    Some(cmd) => {
                        commander_identity = commander_identity.union(cmd.color_identity);
                        if let Err(reason) = check_commander_eligibility(cmd, ruleset) {
                            deck_issues.push(DeckIssue::IneligibleCommander {
                                card_name: cmd.name.clone(),
                                reason,
                            });
                        }
                    }
                }
            }
            if commander_entries.len() == 2
                && !ruleset.ruleset.commander.allow_any_creature_commander
                && !ruleset.ruleset.commander.allow_planeswalker_commander
                && let (Some(first), Some(second)) =
                    (commander_entries[0].1, commander_entries[1].1)
            {
                let pair_ok = matches!(
                    (first.commander_legality, second.commander_legality),
                    (CommanderLegality::Partner, CommanderLegality::Partner)
                        | (CommanderLegality::MultiSlot, CommanderLegality::MultiSlot)
                );
                if !pair_ok {
                    deck_issues.push(DeckIssue::IncompatibleCommanders {
                        first: first.name.clone(),
                        second: second.name.clone(),
                    });
                }
            }
        }

        if ruleset.ruleset.commander.requires_signature_spell() {
            match &signature_spell_entry {
                None => deck_issues.push(DeckIssue::MissingSignatureSpell),
                Some((sig_name, None)) => card_issues.push(CardIssue::UnknownCard {
                    card_name: sig_name.clone(),
                }),
                Some((_, Some(sig))) => {
                    if !is_instant_or_sorcery(sig) {
                        deck_issues.push(DeckIssue::IneligibleSignatureSpell {
                            card_name: sig.name.clone(),
                        });
                    }
                }
            }
        }
    } else if !commander_entries.is_empty() {
        for (_, cmd_opt) in &commander_entries {
            if let Some(cmd) = cmd_opt {
                commander_identity = commander_identity.union(cmd.color_identity);
            }
        }
    }

    // Deck size checks.
    let measured_size = if ruleset.ruleset.includes_commander_in_size {
        mainboard_count
            .saturating_add(commander_count)
            .saturating_add(if ruleset.ruleset.commander.requires_signature_spell() {
                companion_count
            } else {
                0
            })
    } else {
        mainboard_count
    };
    let measured_u32 = u32::try_from(measured_size).unwrap_or(u32::MAX);
    if measured_u32 < ruleset.ruleset.deck_size.min_deck_size {
        deck_issues.push(DeckIssue::DeckSizeTooSmall {
            min: ruleset.ruleset.deck_size.min_deck_size,
            actual: measured_u32,
        });
    }
    if let Some(max_size) = ruleset.ruleset.deck_size.max_deck_size
        && measured_u32 > max_size
    {
        deck_issues.push(DeckIssue::DeckSizeTooLarge {
            max: max_size,
            actual: measured_u32,
        });
    }

    if let Some(max_sb) = ruleset.ruleset.deck_size.max_sideboard_size {
        let sb_u32 = u32::try_from(sideboard_count).unwrap_or(u32::MAX);
        if sb_u32 > max_sb {
            deck_issues.push(DeckIssue::SideboardTooLarge {
                max: max_sb,
                actual: sb_u32,
            });
        }
    }

    // Aggregate copy counts across commander, companion, mainboard, and sideboard.
    // Track which normalized card names appear solely in the commander slot (for PDH rarity exemption).
    let mut totals: BTreeMap<String, (String, u32)> = BTreeMap::new();
    let mut non_commander_names: BTreeMap<String, ()> = BTreeMap::new();
    let mut commander_only_names: BTreeMap<String, ()> = BTreeMap::new();

    for entry in &deck.commander {
        if entry.quantity == 0 {
            continue;
        }
        let key = normalize_card_name(&entry.name);
        let slot = totals
            .entry(key.clone())
            .or_insert_with(|| (entry.name.clone(), 0));
        slot.1 = slot.1.saturating_add(entry.quantity);
        commander_only_names.insert(key, ());
    }
    for entry in deck
        .companion
        .iter()
        .chain(deck.deck.iter())
        .chain(deck.sideboard.iter())
    {
        if entry.quantity == 0 {
            continue;
        }
        let key = normalize_card_name(&entry.name);
        let slot = totals
            .entry(key.clone())
            .or_insert_with(|| (entry.name.clone(), 0));
        slot.1 = slot.1.saturating_add(entry.quantity);
        non_commander_names.insert(key, ());
    }

    let check_ci = ruleset
        .ruleset
        .commander
        .color_identity
        .enforce_color_identity
        && !commander_entries.is_empty();

    for (norm_name, (display_name, actual_copies)) in totals {
        let entry_opt = catalog.find_by_name(&display_name);
        let is_cmd_only = commander_only_names.contains_key(&norm_name)
            && !non_commander_names.contains_key(&norm_name);
        let is_sig_spell = signature_spell_entry
            .as_ref()
            .is_some_and(|(sig, _)| normalize_card_name(sig) == norm_name);

        let is_house_banned = house_banned_norm.contains(&norm_name);
        let is_banned = banned_norm.contains(&norm_name);
        let is_house_restricted = house_restricted_norm.contains(&norm_name);
        let is_format_restricted = restricted_norm.contains(&norm_name);
        let max_allowed = if is_basic_land(&display_name, entry_opt) {
            None
        } else if is_format_restricted || is_house_restricted {
            Some(ruleset.ruleset.deck_size.copy_limit.map_or(1, |c| c.min(1)))
        } else {
            ruleset.ruleset.deck_size.copy_limit
        };

        let mut primary_status = CardLegalityStatus::Legal;
        let mut badge = CardRule0Badge::Standard;
        let mut note: Option<String>;

        if is_house_banned {
            primary_status = CardLegalityStatus::HouseBanned;
            badge = CardRule0Badge::HouseBanned;
            note = Some("House banned by Lobby Admin Rule-0".to_owned());
            card_issues.push(CardIssue::HouseBanned {
                card_name: display_name.clone(),
            });
            rule0_house_banned_hits.push(display_name.clone());
        } else if is_banned {
            primary_status = CardLegalityStatus::Banned;
            note = Some(format!("Banned in {}", ruleset.ruleset.format_id));
            card_issues.push(CardIssue::Banned {
                card_name: display_name.clone(),
            });
        } else if let Some(card) = entry_opt {
            // Check Rule-0 unban provenance in O(log N) using precomputed normalized sets.
            let (b, n) = if is_house_restricted {
                (
                    CardRule0Badge::HouseRestricted,
                    Some("House restricted to 1 copy via Rule-0".to_owned()),
                )
            } else if base_banned_norm.contains(&norm_name) && !is_banned {
                if unbanned_norm.contains(&norm_name) {
                    (
                        CardRule0Badge::UnbannedByRule0,
                        Some("Unbanned via Lobby Rule-0 override".to_owned()),
                    )
                } else if ruleset.banlist_disabled {
                    (
                        CardRule0Badge::BanlistDisabled,
                        Some("Allowed because lobby banlist is OFF".to_owned()),
                    )
                } else {
                    (CardRule0Badge::Standard, None)
                }
            } else if !commander_identity.is_empty()
                && !card.color_identity.is_subset_of(commander_identity)
            {
                if !ruleset
                    .ruleset
                    .commander
                    .color_identity
                    .enforce_color_identity
                {
                    (
                        CardRule0Badge::ColorIdentityRelaxed,
                        Some("Allowed because color identity enforcement is OFF".to_owned()),
                    )
                } else if ruleset
                    .ruleset
                    .commander
                    .color_identity
                    .hybrid_counts_as_either_color
                    && !hybrid_pairs_for_card(card).is_empty()
                    && matches_color_identity(card, commander_identity, true)
                {
                    (
                        CardRule0Badge::HybridRelaxed,
                        Some("Allowed because hybrid counts as either color".to_owned()),
                    )
                } else {
                    (CardRule0Badge::Standard, None)
                }
            } else {
                (CardRule0Badge::Standard, None)
            };
            badge = b;
            note = n;
            if matches!(
                badge,
                CardRule0Badge::UnbannedByRule0 | CardRule0Badge::BanlistDisabled
            ) {
                rule0_unbanned_hits.push(card.name.clone());
            } else if matches!(
                badge,
                CardRule0Badge::ColorIdentityRelaxed | CardRule0Badge::HybridRelaxed
            ) {
                rule0_relaxed_hits.push(card.name.clone());
            }

            // Rarity enforcement (exempts Pauper Commander's commander slot itself).
            if !(is_cmd_only && !is_sig_spell)
                && !ruleset.ruleset.rarity_restriction.allows(card.rarity)
            {
                primary_status = CardLegalityStatus::RarityDisallowed;
                note = Some(format!(
                    "{} requires {}",
                    ruleset.ruleset.format_id,
                    ruleset.ruleset.rarity_restriction.label()
                ));
                card_issues.push(CardIssue::RarityDisallowed {
                    card_name: card.name.clone(),
                    rarity: card.rarity,
                });
            }

            // Mana value cap (e.g., Tiny Leaders MV <= 3).
            if let Some(max_mv) = ruleset.ruleset.deck_size.max_mana_value
                && card.mana_value > max_mv
            {
                primary_status = CardLegalityStatus::ManaValueCapExceeded;
                note = Some(format!(
                    "Mana value {} exceeds cap {max_mv}",
                    card.mana_value
                ));
                deck_issues.push(DeckIssue::ManaValueCapExceeded {
                    max_mv,
                    card_name: card.name.clone(),
                    actual_mv: card.mana_value,
                });
            }

            // Color identity enforcement.
            if check_ci
                && (!is_cmd_only || is_sig_spell)
                && !matches_color_identity(
                    card,
                    commander_identity,
                    ruleset
                        .ruleset
                        .commander
                        .color_identity
                        .hybrid_counts_as_either_color,
                )
            {
                primary_status = CardLegalityStatus::ColorIdentityViolation;
                note = Some(format!(
                    "Color identity {} outside commander {}",
                    card.color_identity, commander_identity
                ));
                card_issues.push(CardIssue::ColorIdentityViolation {
                    card_name: card.name.clone(),
                    card_identity: card.color_identity,
                    commander_identity,
                });
            }

            // Restricted (1-of) and general copy-limit checks.
            if (is_format_restricted || is_house_restricted) && actual_copies > 1 {
                primary_status = CardLegalityStatus::Restricted;
                card_issues.push(CardIssue::RestrictedExceeded {
                    card_name: card.name.clone(),
                    actual_copies,
                    house_rule: is_house_restricted,
                });
            } else if let Some(cap) = max_allowed
                && actual_copies > cap
            {
                card_issues.push(CardIssue::CopyLimitExceeded {
                    card_name: card.name.clone(),
                    max_copies: cap,
                    actual_copies,
                });
            } else if (is_format_restricted || is_house_restricted)
                && primary_status == CardLegalityStatus::Legal
            {
                primary_status = CardLegalityStatus::Restricted;
            }
        } else {
            // Avoid double-reporting unknown commanders already recorded above.
            if !is_cmd_only && !is_sig_spell {
                card_issues.push(CardIssue::UnknownCard {
                    card_name: display_name.clone(),
                });
            }
            primary_status = CardLegalityStatus::UnknownCard;
            note = Some("Card not found in offline catalog".to_owned());
        }

        card_statuses.push(CardLegalityEntry {
            card_name: display_name,
            actual_copies,
            max_allowed_copies: max_allowed,
            status: primary_status,
            rule0_badge: badge,
            rule0_note: note,
        });
    }

    let is_legal = deck_issues.is_empty() && card_issues.is_empty();
    DetailedLegalityReport {
        format_id: ruleset.ruleset.format_id,
        effective_ruleset_hash: ruleset.effective_ruleset_hash,
        is_legal,
        mainboard_count,
        sideboard_count,
        commander_count,
        companion_count,
        commander_identity,
        deck_issues,
        card_issues,
        card_statuses,
        rule0_diffs: ruleset.rule0_diffs.clone(),
        rule0_unbanned_hits,
        rule0_house_banned_hits,
        rule0_relaxed_hits,
    }
}
