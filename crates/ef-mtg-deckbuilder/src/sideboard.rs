//! Best-of-three sideboard swapper with exact multiset pool conservation (CR 100.4a).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::decklist::{DeckEntry, DeckList};

/// Request describing cards moved from mainboard to sideboard and vice versa.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SideboardSwap {
    /// Card names (with duplicates representing copies) moving out of the main deck into sideboard.
    #[serde(default)]
    pub out_main: Vec<String>,
    /// Card names (with duplicates representing copies) moving from sideboard into main deck.
    #[serde(default)]
    pub in_sideboard: Vec<String>,
}

/// Errors produced by [`apply_sideboard_swap`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SideboardError {
    /// Requested card was not available in sufficient quantity in the mainboard.
    #[error("mainboard missing `{card_name}`: requested {requested}, available {available}")]
    MissingFromMainboard {
        /// Card name requested.
        card_name: String,
        /// Number of copies requested.
        requested: usize,
        /// Number of copies available.
        available: usize,
    },
    /// Requested card was not available in sufficient quantity in the sideboard.
    #[error("sideboard missing `{card_name}`: requested {requested}, available {available}")]
    MissingFromSideboard {
        /// Card name requested.
        card_name: String,
        /// Number of copies requested.
        requested: usize,
        /// Number of copies available.
        available: usize,
    },
    /// Resulting mainboard fell below `min_mainboard`.
    #[error("post-swap mainboard size {actual} is below minimum {min_mainboard}")]
    MainboardBelowMinimum {
        /// Required minimum mainboard size.
        min_mainboard: usize,
        /// Actual resulting mainboard size.
        actual: usize,
    },
    /// Resulting sideboard exceeded `max_sideboard`.
    #[error("post-swap sideboard size {actual} exceeds maximum {max_sideboard}")]
    SideboardAboveMaximum {
        /// Allowed maximum sideboard size.
        max_sideboard: usize,
        /// Actual resulting sideboard size.
        actual: usize,
    },
    /// Combined `main + sideboard` multiset failed conservation invariant.
    #[error("pool conservation mismatch for `{card_name}`: before {before}, after {after}")]
    PoolConservationMismatch {
        /// Card key that mismatched.
        card_name: String,
        /// Original combined count.
        before: usize,
        /// Post-swap combined count.
        after: usize,
    },
}

/// Applies a Bo3 sideboard swap while enforcing minimums, sideboard caps, and exact multiset conservation.
pub fn apply_sideboard_swap(
    deck: &DeckList,
    swap: &SideboardSwap,
    min_mainboard: usize,
    max_sideboard: usize,
) -> Result<DeckList, SideboardError> {
    let before_pool = pool_multiset(&deck.deck, &deck.sideboard);

    let mut main_entries = deck.deck.clone();
    let mut side_entries = deck.sideboard.clone();

    let mut out_requests = count_requests(&swap.out_main);
    let mut in_requests = count_requests(&swap.in_sideboard);

    let mut moved_to_side = Vec::new();
    for (key, (display_name, qty)) in out_requests.iter_mut() {
        let removed = remove_copies(&mut main_entries, key, *qty).map_err(|available| {
            SideboardError::MissingFromMainboard {
                card_name: display_name.clone(),
                requested: *qty,
                available,
            }
        })?;
        moved_to_side.extend(removed);
    }

    let mut moved_to_main = Vec::new();
    for (key, (display_name, qty)) in in_requests.iter_mut() {
        let removed = remove_copies(&mut side_entries, key, *qty).map_err(|available| {
            SideboardError::MissingFromSideboard {
                card_name: display_name.clone(),
                requested: *qty,
                available,
            }
        })?;
        moved_to_main.extend(removed);
    }

    for entry in moved_to_main {
        add_entry(&mut main_entries, entry);
    }
    for entry in moved_to_side {
        add_entry(&mut side_entries, entry);
    }

    let mut updated = deck.clone();
    updated.deck = main_entries;
    updated.sideboard = side_entries;

    let main_count = updated.mainboard_count();
    if main_count < min_mainboard {
        return Err(SideboardError::MainboardBelowMinimum {
            min_mainboard,
            actual: main_count,
        });
    }

    let side_count = updated.sideboard_count();
    if side_count > max_sideboard {
        return Err(SideboardError::SideboardAboveMaximum {
            max_sideboard,
            actual: side_count,
        });
    }

    let after_pool = pool_multiset(&updated.deck, &updated.sideboard);
    for (key, before_count) in &before_pool {
        let after_count = after_pool.get(key).copied().unwrap_or(0);
        if *before_count != after_count {
            return Err(SideboardError::PoolConservationMismatch {
                card_name: key.clone(),
                before: *before_count,
                after: after_count,
            });
        }
    }
    for (key, after_count) in &after_pool {
        if !before_pool.contains_key(key) {
            return Err(SideboardError::PoolConservationMismatch {
                card_name: key.clone(),
                before: 0,
                after: *after_count,
            });
        }
    }

    Ok(updated)
}

fn normalize_key(name: &str) -> String {
    name.trim().to_ascii_lowercase()
}

fn count_requests(names: &[String]) -> BTreeMap<String, (String, usize)> {
    let mut map: BTreeMap<String, (String, usize)> = BTreeMap::new();
    for name in names {
        let key = normalize_key(name);
        let slot = map.entry(key).or_insert_with(|| (name.clone(), 0));
        slot.1 = slot.1.saturating_add(1);
    }
    map
}

fn pool_multiset(main: &[DeckEntry], side: &[DeckEntry]) -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for entry in main.iter().chain(side.iter()) {
        let key = normalize_key(&entry.name);
        let slot: &mut usize = counts.entry(key).or_insert(0);
        *slot = slot.saturating_add(entry.quantity as usize);
    }
    counts
}

fn remove_copies(
    entries: &mut Vec<DeckEntry>,
    normalized_key: &str,
    requested: usize,
) -> Result<Vec<DeckEntry>, usize> {
    let available: usize = entries
        .iter()
        .filter(|e| normalize_key(&e.name) == normalized_key)
        .fold(0usize, |acc, e| acc.saturating_add(e.quantity as usize));
    if available < requested {
        return Err(available);
    }

    let mut remaining = requested;
    let mut removed = Vec::new();
    let mut idx = 0;
    while idx < entries.len() && remaining > 0 {
        if normalize_key(&entries[idx].name) == normalized_key {
            let take = (entries[idx].quantity as usize).min(remaining);
            let mut moved = entries[idx].clone();
            moved.quantity = take as u32;
            removed.push(moved);
            remaining -= take;

            if take as u32 == entries[idx].quantity {
                entries.remove(idx);
                continue;
            }
            entries[idx].quantity -= take as u32;
        }
        idx += 1;
    }

    Ok(removed)
}

fn add_entry(entries: &mut Vec<DeckEntry>, incoming: DeckEntry) {
    if let Some(existing) = entries.iter_mut().find(|e| {
        normalize_key(&e.name) == normalize_key(&incoming.name)
            && e.set_code == incoming.set_code
            && e.collector_number == incoming.collector_number
    }) {
        existing.quantity = existing.quantity.saturating_add(incoming.quantity);
    } else {
        entries.push(incoming);
    }
}
