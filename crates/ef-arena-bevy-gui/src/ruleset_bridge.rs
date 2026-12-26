//! Bridge connecting `ef-format-ruleset-engine`, `ef-arena-deckbuilder-ui`,
//! and `ef-commander-live-session` without introducing crate dependency cycles.

use std::collections::BTreeSet;

use ef_arena_deckbuilder_ui::{
    FormatBanlistAnnotations, FormatId as DbFormatId, sample_deckbuilder_catalog,
};
use ef_commander_live_session::{CustomDeckSubmission, LobbyRulesetConfig};
use ef_format_ruleset_engine::{
    EffectiveRuleset, FormatId as EngineFormatId, LobbyRulesetOverride, apply_ruleset_override,
    builtin_ruleset, default_extended_catalog, validate_deck_against_ruleset,
};
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckEntry, DeckList, parse_decklist};

/// Iconic cards exposed as quick-toggle buttons inside the Lobby Admin Rule-0 Editor Panel.
pub const QUICK_RULE0_CARDS: &[&str] = &[
    "Mana Crypt",
    "Black Lotus",
    "Sol Ring",
    "Dockside Extortionist",
    "Jeweled Lotus",
    "Nadu, Winged Wisdom",
];

/// Sample MTGA-format Commander decklist snippet users can load into the Import box with one click.
pub const SAMPLE_MTGA_COMMANDER_IMPORT: &str = "\
Commander
1 Sunday, Harmonious Choir

Deck
1 Sol Ring
1 Mana Crypt
1 Swords to Plowshares
1 Counterspell
1 Rhystic Study
45 Plains
49 Island";

/// Parses a format slug into an [`EngineFormatId`], defaulting to [`EngineFormatId::Commander`].
#[must_use]
pub fn engine_format_from_slug(raw: &str) -> EngineFormatId {
    EngineFormatId::parse_slug(raw).unwrap_or(EngineFormatId::Commander)
}

/// Converts an [`EngineFormatId`] to its matching [`DbFormatId`].
#[must_use]
pub const fn db_format_from_engine(format: EngineFormatId) -> DbFormatId {
    match format {
        EngineFormatId::Commander => DbFormatId::Commander,
        EngineFormatId::Standard => DbFormatId::Standard,
        EngineFormatId::Modern => DbFormatId::Modern,
        EngineFormatId::Legacy => DbFormatId::Legacy,
        EngineFormatId::Vintage => DbFormatId::Vintage,
        EngineFormatId::Pauper => DbFormatId::Pauper,
        EngineFormatId::Pioneer => DbFormatId::Pioneer,
        EngineFormatId::Oathbreaker => DbFormatId::Oathbreaker,
        EngineFormatId::Brawl => DbFormatId::Brawl,
        EngineFormatId::TinyLeaders => DbFormatId::TinyLeaders,
        EngineFormatId::PauperCommander => DbFormatId::PauperCommander,
        EngineFormatId::HsrPlanarCommander => DbFormatId::HsrPlanarCommander,
        EngineFormatId::Sandbox => DbFormatId::Sandbox,
    }
}

/// Converts a [`DbFormatId`] to its matching [`EngineFormatId`].
#[must_use]
pub const fn engine_format_from_db(format: DbFormatId) -> EngineFormatId {
    match format {
        DbFormatId::Commander => EngineFormatId::Commander,
        DbFormatId::Standard => EngineFormatId::Standard,
        DbFormatId::Modern => EngineFormatId::Modern,
        DbFormatId::Legacy => EngineFormatId::Legacy,
        DbFormatId::Vintage => EngineFormatId::Vintage,
        DbFormatId::Pauper => EngineFormatId::Pauper,
        DbFormatId::Pioneer => EngineFormatId::Pioneer,
        DbFormatId::Oathbreaker => EngineFormatId::Oathbreaker,
        DbFormatId::Brawl => EngineFormatId::Brawl,
        DbFormatId::TinyLeaders => EngineFormatId::TinyLeaders,
        DbFormatId::PauperCommander => EngineFormatId::PauperCommander,
        DbFormatId::HsrPlanarCommander => EngineFormatId::HsrPlanarCommander,
        DbFormatId::Sandbox => EngineFormatId::Sandbox,
    }
}

/// Returns the default unmodified [`EffectiveRuleset`] for Commander (EDH).
#[must_use]
pub fn default_effective_ruleset() -> EffectiveRuleset {
    EffectiveRuleset::from_base(builtin_ruleset(EngineFormatId::Commander))
}

/// Builds a combined offline [`CardCatalogSnapshot`] uniting `default_extended_catalog()`
/// and `sample_deckbuilder_catalog()` with duplicate names removed deterministically.
#[must_use]
pub fn build_deckbuilder_catalog() -> CardCatalogSnapshot {
    let mut seen = BTreeSet::new();
    let mut cards = Vec::new();
    for entry in default_extended_catalog()
        .cards()
        .iter()
        .chain(sample_deckbuilder_catalog().cards().iter())
    {
        let key = entry.name.trim().to_ascii_lowercase();
        if seen.insert(key) {
            cards.push(entry.clone());
        }
    }
    CardCatalogSnapshot::new(cards)
}

/// Projects an [`EffectiveRuleset`] into the cycle-free wire [`LobbyRulesetConfig`].
#[must_use]
pub fn effective_ruleset_to_config(effective: &EffectiveRuleset) -> LobbyRulesetConfig {
    let r = &effective.ruleset;
    LobbyRulesetConfig {
        format_id: r.format_id.slug().to_owned(),
        custom_label: effective.custom_label.clone(),
        disable_banlist: effective.banlist_disabled,
        unbanned_cards: effective.unbanned_cards.clone(),
        house_banned_cards: effective.house_banned_cards.clone(),
        house_restricted_cards: effective.house_restricted_cards.clone(),
        enforce_color_identity: r.commander.color_identity.enforce_color_identity,
        hybrid_counts_as_either_color: r.commander.color_identity.hybrid_counts_as_either_color,
        allow_planeswalker_commander: r.commander.allow_planeswalker_commander,
        allow_any_creature_commander: r.commander.allow_any_creature_commander,
        copy_limit_override: r.deck_size.copy_limit,
        min_deck_size: r.deck_size.min_deck_size,
        max_deck_size: r.deck_size.max_deck_size,
        starting_life: r.starting_life,
        max_mana_value: r.deck_size.max_mana_value,
        free_commander_tax: r.commander.free_commander_tax,
        effective_ruleset_hash: effective.effective_ruleset_hash,
        diff_badges: effective
            .rule0_diffs
            .iter()
            .map(|d| d.summary.clone())
            .collect(),
    }
}

/// Converts a wire [`LobbyRulesetConfig`] into an [`EffectiveRuleset`],
/// enforcing Lobby Admin authorization via `ef-format-ruleset-engine`.
pub fn apply_config_to_effective_ruleset(
    admin_seat: u8,
    actor_seat: u8,
    cfg: &LobbyRulesetConfig,
) -> Result<EffectiveRuleset, String> {
    let format = EngineFormatId::parse_slug(&cfg.format_id)
        .ok_or_else(|| format!("unknown format_id '{}'", cfg.format_id))?;
    let base = builtin_ruleset(format);
    let mut ov = LobbyRulesetOverride::none();
    ov.disable_banlist = cfg.disable_banlist;
    ov.unbanned_cards = cfg.unbanned_cards.clone();
    ov.house_banned_cards = cfg.house_banned_cards.clone();
    ov.house_restricted_cards = cfg.house_restricted_cards.clone();
    if cfg.enforce_color_identity != base.commander.color_identity.enforce_color_identity {
        ov.enforce_color_identity = Some(cfg.enforce_color_identity);
    }
    if cfg.hybrid_counts_as_either_color
        != base.commander.color_identity.hybrid_counts_as_either_color
    {
        ov.hybrid_counts_as_either_color = Some(cfg.hybrid_counts_as_either_color);
    }
    if cfg.allow_planeswalker_commander != base.commander.allow_planeswalker_commander {
        ov.allow_planeswalker_commander = Some(cfg.allow_planeswalker_commander);
    }
    if cfg.allow_any_creature_commander != base.commander.allow_any_creature_commander {
        ov.allow_any_creature_commander = Some(cfg.allow_any_creature_commander);
    }
    if cfg.copy_limit_override != base.deck_size.copy_limit {
        if cfg.copy_limit_override.is_none() {
            ov.unlimited_copies = true;
        } else {
            ov.copy_limit_override = cfg.copy_limit_override;
        }
    }
    if cfg.min_deck_size != base.deck_size.min_deck_size {
        ov.min_deck_size_override = Some(cfg.min_deck_size);
    }
    if cfg.max_deck_size != base.deck_size.max_deck_size {
        if cfg.max_deck_size.is_none() {
            ov.unlimited_deck_size = true;
        } else {
            ov.max_deck_size_override = cfg.max_deck_size;
        }
    }
    if cfg.starting_life != base.starting_life {
        ov.starting_life_override = Some(cfg.starting_life);
    }
    if cfg.max_mana_value != base.deck_size.max_mana_value {
        if cfg.max_mana_value.is_none() {
            ov.unlimited_mana_value = true;
        } else {
            ov.max_mana_value_override = cfg.max_mana_value;
        }
    }
    if cfg.free_commander_tax != base.commander.free_commander_tax {
        ov.free_commander_tax_override = Some(cfg.free_commander_tax);
    }
    ov.custom_label = cfg.custom_label.clone();

    apply_ruleset_override(&base, &ov, admin_seat, actor_seat).map_err(|err| err.to_string())
}

/// Extracts [`FormatBanlistAnnotations`] from an [`EffectiveRuleset`] so the Deckbuilder UI
/// displays exact live banlist & restricted-list badges.
#[must_use]
pub fn annotations_from_effective_ruleset(
    effective: &EffectiveRuleset,
) -> FormatBanlistAnnotations {
    let mut out = FormatBanlistAnnotations::new();
    for card in &effective.base_banned_cards {
        out.add_banned(card);
    }
    for card in &effective.ruleset.restricted_cards {
        out.add_restricted(card);
    }
    out
}

/// Builds a fresh draft [`LobbyRulesetConfig`] initialized to the baseline rules for `format`.
#[must_use]
pub fn baseline_config_for_format(format: EngineFormatId) -> LobbyRulesetConfig {
    let effective = EffectiveRuleset::from_base(builtin_ruleset(format));
    effective_ruleset_to_config(&effective)
}

/// Parses a [`CustomDeckSubmission`] into a [`DeckList`] and validates it against `ruleset`
/// using the full `ef-format-ruleset-engine` legality engine.
///
/// Returns `(deck_slug, deck_name)` when legal, or a human-readable error message when illegal.
pub fn validate_custom_deck_submission(
    submission: &CustomDeckSubmission,
    ruleset: &EffectiveRuleset,
    catalog: &CardCatalogSnapshot,
) -> Result<(String, String), String> {
    let deck_list = if let Some(raw) = &submission.mtga_text
        && !raw.trim().is_empty()
    {
        parse_decklist(raw).map_err(|err| format!("MTGA deck parse error: {err}"))?
    } else {
        let mut deck = DeckList::new();
        if let Some(cmdr) = &submission.commander_name {
            deck.commander.push(DeckEntry::new(1, cmdr.clone()));
        }
        if let Some(partner) = &submission.partner_name {
            deck.commander.push(DeckEntry::new(1, partner.clone()));
        }
        for entry in &submission.main_deck {
            deck.deck
                .push(DeckEntry::new(entry.quantity, entry.name.clone()));
        }
        for entry in &submission.sideboard {
            deck.sideboard
                .push(DeckEntry::new(entry.quantity, entry.name.clone()));
        }
        deck
    };

    let report = validate_deck_against_ruleset(&deck_list, ruleset, catalog);
    if !report.is_legal {
        let mut parts: Vec<String> = Vec::new();
        for issue in report.deck_issues.iter().take(4) {
            parts.push(format!("{issue:?}"));
        }
        for issue in report.card_issues.iter().take(4) {
            parts.push(format!("{issue:?}"));
        }
        let summary = if parts.is_empty() {
            "deck failed format validation".to_owned()
        } else {
            parts.join("; ")
        };
        return Err(format!(
            "Deck '{}' is illegal in {}: {summary}",
            submission.name, ruleset.ruleset.display_name
        ));
    }

    let deck_name = if submission.name.trim().is_empty() {
        "Custom Deck".to_owned()
    } else {
        submission.name.trim().to_owned()
    };
    let slug = format!("custom:{}", slugify_deck_name(&deck_name));
    Ok((slug, deck_name))
}

/// Converts a deck display title into a clean URL/ID slug.
#[must_use]
pub fn slugify_deck_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "custom-deck".to_owned()
    } else {
        trimmed.to_owned()
    }
}
