//! Deterministic decklist revision diff and Markdown/JSON changelog generation.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_deck_compiler::{CardCatalogResolver, normalize_lookup_name};
use ef_decklist_import::{DeckEntry, DeckSection, ImportedDecklist};
use ef_mtg_rules::{CardKind, Color, ColorIdentity};

use crate::digest::Fnv1a64;
use crate::types::{CardDiffEntry, ColorIdentityDelta, DeckDiff, QuantityChangeEntry};

const ALL_SECTIONS: &[(DeckSection, &str)] = &[
    (DeckSection::Commander, "commander"),
    (DeckSection::Companion, "companion"),
    (DeckSection::Mainboard, "mainboard"),
    (DeckSection::Sideboard, "sideboard"),
    (DeckSection::Maybeboard, "maybeboard"),
];

#[derive(Debug, Clone)]
struct AggregatedEntry {
    display_name: String,
    quantity: u32,
    mana_value: Option<u32>,
}

/// Computes a deterministic [`DeckDiff`] using the default offline card catalog resolver.
#[must_use]
pub fn diff_decklists(old: &ImportedDecklist, new: &ImportedDecklist) -> DeckDiff {
    let resolver = CardCatalogResolver::default_offline();
    diff_decklists_with_resolver(old, new, &resolver)
}

/// Computes a deterministic [`DeckDiff`] between two revisions using `resolver` for
/// mana values, land classification, and commander color identity lookup.
#[must_use]
pub fn diff_decklists_with_resolver(
    old: &ImportedDecklist,
    new: &ImportedDecklist,
    resolver: &CardCatalogResolver,
) -> DeckDiff {
    let old_deck_name = deck_label(old);
    let new_deck_name = deck_label(new);

    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut quantity_changed = Vec::new();

    for &(section, section_label) in ALL_SECTIONS {
        let old_map = aggregate_section(old.section_entries(section), resolver);
        let new_map = aggregate_section(new.section_entries(section), resolver);

        for (key, new_entry) in &new_map {
            match old_map.get(key) {
                None => added.push(CardDiffEntry {
                    name: new_entry.display_name.clone(),
                    section: section_label.to_owned(),
                    quantity: new_entry.quantity,
                    mana_value: new_entry.mana_value,
                }),
                Some(old_entry) if old_entry.quantity != new_entry.quantity => {
                    quantity_changed.push(QuantityChangeEntry {
                        name: new_entry.display_name.clone(),
                        section: section_label.to_owned(),
                        old_quantity: old_entry.quantity,
                        new_quantity: new_entry.quantity,
                        delta: i32::try_from(new_entry.quantity)
                            .unwrap_or(i32::MAX)
                            .saturating_sub(i32::try_from(old_entry.quantity).unwrap_or(i32::MAX)),
                    });
                }
                Some(_) => {}
            }
        }

        for (key, old_entry) in &old_map {
            if !new_map.contains_key(key) {
                removed.push(CardDiffEntry {
                    name: old_entry.display_name.clone(),
                    section: section_label.to_owned(),
                    quantity: old_entry.quantity,
                    mana_value: old_entry.mana_value,
                });
            }
        }
    }

    added.sort_by(|a, b| a.section.cmp(&b.section).then_with(|| a.name.cmp(&b.name)));
    removed.sort_by(|a, b| a.section.cmp(&b.section).then_with(|| a.name.cmp(&b.name)));
    quantity_changed.sort_by(|a, b| a.section.cmp(&b.section).then_with(|| a.name.cmp(&b.name)));

    let old_cmd_map = aggregate_section(&old.commanders, resolver);
    let new_cmd_map = aggregate_section(&new.commanders, resolver);
    let commander_changed = old_cmd_map.len() != new_cmd_map.len()
        || old_cmd_map.iter().any(|(k, v)| {
            new_cmd_map
                .get(k)
                .is_none_or(|nv| nv.quantity != v.quantity)
        });

    let old_commanders: Vec<String> = old_cmd_map
        .values()
        .map(|e| e.display_name.clone())
        .collect();
    let new_commanders: Vec<String> = new_cmd_map
        .values()
        .map(|e| e.display_name.clone())
        .collect();

    let (old_total_cards, old_land_count, old_avg_mv_x100) = compute_deck_metrics(old, resolver);
    let (new_total_cards, new_land_count, new_avg_mv_x100) = compute_deck_metrics(new, resolver);

    let land_count_delta = i32::try_from(new_land_count)
        .unwrap_or(i32::MAX)
        .saturating_sub(i32::try_from(old_land_count).unwrap_or(i32::MAX));
    let avg_mv_delta_x100 = i32::try_from(new_avg_mv_x100)
        .unwrap_or(i32::MAX)
        .saturating_sub(i32::try_from(old_avg_mv_x100).unwrap_or(i32::MAX));

    let old_id = effective_color_identity(old, resolver);
    let new_id = effective_color_identity(new, resolver);
    let color_identity_delta = compute_color_identity_delta(old_id, new_id);

    let digest = compute_diff_digest(
        &old_deck_name,
        &new_deck_name,
        &added,
        &removed,
        &quantity_changed,
        commander_changed,
        land_count_delta,
        avg_mv_delta_x100,
        &color_identity_delta,
    );

    DeckDiff {
        old_deck_name,
        new_deck_name,
        added,
        removed,
        quantity_changed,
        commander_changed,
        old_commanders,
        new_commanders,
        old_total_cards,
        new_total_cards,
        old_land_count,
        new_land_count,
        land_count_delta,
        old_avg_mv_x100,
        new_avg_mv_x100,
        avg_mv_delta_x100,
        color_identity_delta,
        digest,
    }
}

pub(crate) fn deck_label(deck: &ImportedDecklist) -> String {
    deck.deck_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Unnamed Deck")
        .to_owned()
}

pub(crate) fn entry_name(entry: &DeckEntry) -> &str {
    if !entry.normalized_name.trim().is_empty() {
        entry.normalized_name.trim()
    } else {
        entry.raw_name.trim()
    }
}

pub(crate) fn effective_color_identity(
    deck: &ImportedDecklist,
    resolver: &CardCatalogResolver,
) -> ColorIdentity {
    if !deck.commanders.is_empty() {
        let mut id = ColorIdentity::EMPTY;
        for entry in &deck.commanders {
            if let Some(resolved) = resolver.resolve(entry_name(entry)) {
                id = id.union(resolved.record.catalog_entry.color_identity);
            }
        }
        return id;
    }

    let mut id = ColorIdentity::EMPTY;
    for entry in &deck.mainboard {
        if let Some(resolved) = resolver.resolve(entry_name(entry)) {
            id = id.union(resolved.record.catalog_entry.color_identity);
        }
    }
    id
}

pub(crate) fn is_known_basic_land_name(name: &str) -> bool {
    matches!(
        normalize_lookup_name(name).as_str(),
        "plains"
            | "island"
            | "swamp"
            | "mountain"
            | "forest"
            | "wastes"
            | "snow-covered plains"
            | "snow-covered island"
            | "snow-covered swamp"
            | "snow-covered mountain"
            | "snow-covered forest"
    )
}

fn aggregate_section(
    entries: &[DeckEntry],
    resolver: &CardCatalogResolver,
) -> BTreeMap<String, AggregatedEntry> {
    let mut map: BTreeMap<String, AggregatedEntry> = BTreeMap::new();
    for entry in entries {
        let raw = entry_name(entry);
        if raw.is_empty() || entry.quantity == 0 {
            continue;
        }
        let resolved = resolver.resolve(raw);
        let display_name = resolved
            .as_ref()
            .map_or_else(|| raw.to_owned(), |r| r.record.catalog_entry.name.clone());
        let key = normalize_lookup_name(&display_name);
        let mana_value = resolved.as_ref().map(|r| r.record.catalog_entry.mana_value);

        map.entry(key)
            .and_modify(|existing| {
                existing.quantity = existing.quantity.saturating_add(entry.quantity);
            })
            .or_insert(AggregatedEntry {
                display_name,
                quantity: entry.quantity,
                mana_value,
            });
    }
    map
}

fn compute_deck_metrics(
    deck: &ImportedDecklist,
    resolver: &CardCatalogResolver,
) -> (u32, u32, u32) {
    let mut total_cards = 0u32;
    let mut land_count = 0u32;
    let mut nonland_count = 0u64;
    let mut nonland_mv_sum = 0u64;

    for entry in deck.commanders.iter().chain(deck.mainboard.iter()) {
        if entry.quantity == 0 {
            continue;
        }
        total_cards = total_cards.saturating_add(entry.quantity);
        let name = entry_name(entry);
        if let Some(resolved) = resolver.resolve(name) {
            let rec = &resolved.record;
            let is_land = rec.kind == CardKind::Land
                || rec
                    .catalog_entry
                    .type_line
                    .to_ascii_lowercase()
                    .contains("land");
            if is_land {
                land_count = land_count.saturating_add(entry.quantity);
            } else {
                nonland_count = nonland_count.saturating_add(u64::from(entry.quantity));
                nonland_mv_sum = nonland_mv_sum.saturating_add(
                    u64::from(rec.catalog_entry.mana_value)
                        .saturating_mul(u64::from(entry.quantity)),
                );
            }
        } else if is_known_basic_land_name(name) {
            land_count = land_count.saturating_add(entry.quantity);
        }
    }

    let avg_mv_x100 = nonland_mv_sum
        .saturating_mul(100)
        .saturating_add(nonland_count / 2)
        .checked_div(nonland_count)
        .map_or(0, |scaled| u32::try_from(scaled).unwrap_or(u32::MAX));

    (total_cards, land_count, avg_mv_x100)
}

fn compute_color_identity_delta(
    old_id: ColorIdentity,
    new_id: ColorIdentity,
) -> ColorIdentityDelta {
    let mut added_colors = Vec::new();
    let mut removed_colors = Vec::new();
    for color in Color::ALL {
        let had = old_id.contains(color);
        let has = new_id.contains(color);
        if !had && has {
            added_colors.push(color.to_string());
        } else if had && !has {
            removed_colors.push(color.to_string());
        }
    }
    ColorIdentityDelta {
        old_identity: old_id.to_string(),
        new_identity: new_id.to_string(),
        added_colors,
        removed_colors,
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_diff_digest(
    old_name: &str,
    new_name: &str,
    added: &[CardDiffEntry],
    removed: &[CardDiffEntry],
    quantity_changed: &[QuantityChangeEntry],
    commander_changed: bool,
    land_count_delta: i32,
    avg_mv_delta_x100: i32,
    color_delta: &ColorIdentityDelta,
) -> u64 {
    let mut hasher = Fnv1a64::new();
    hasher.write_str("deck-diff-v1");
    hasher.write_str(old_name);
    hasher.write_str(new_name);
    hasher.write_bool(commander_changed);
    hasher.write_i32(land_count_delta);
    hasher.write_i32(avg_mv_delta_x100);
    hasher.write_str(&color_delta.old_identity);
    hasher.write_str(&color_delta.new_identity);

    hasher.write_u32(u32::try_from(added.len()).unwrap_or(u32::MAX));
    for e in added {
        hasher.write_str(&e.section);
        hasher.write_str(&e.name);
        hasher.write_u32(e.quantity);
    }
    hasher.write_u32(u32::try_from(removed.len()).unwrap_or(u32::MAX));
    for e in removed {
        hasher.write_str(&e.section);
        hasher.write_str(&e.name);
        hasher.write_u32(e.quantity);
    }
    hasher.write_u32(u32::try_from(quantity_changed.len()).unwrap_or(u32::MAX));
    for e in quantity_changed {
        hasher.write_str(&e.section);
        hasher.write_str(&e.name);
        hasher.write_u32(e.old_quantity);
        hasher.write_u32(e.new_quantity);
    }
    hasher.finish()
}

/// Builds the normalized set of card names already present in `commanders + mainboard`.
pub(crate) fn existing_deck_keys(
    deck: &ImportedDecklist,
    resolver: &CardCatalogResolver,
) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for entry in deck.commanders.iter().chain(deck.mainboard.iter()) {
        let name = entry_name(entry);
        if name.is_empty() {
            continue;
        }
        if let Some(resolved) = resolver.resolve(name) {
            set.insert(normalize_lookup_name(&resolved.record.catalog_entry.name));
        } else {
            set.insert(normalize_lookup_name(name));
        }
    }
    set
}
