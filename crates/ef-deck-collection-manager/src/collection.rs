use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::digest::{Fnv1a64, fnv1a_collection_digest};
use crate::provenance::{
    CollectionCardProvenance, StarterDeckFloorError, can_stake_or_trade, legal_starter_deck_count,
};
use crate::types::{VaultDeck, normalize_card_name};

/// Inventory record for a single card in the player's collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionEntry {
    pub card_name: String,
    pub owned_qty: u32,
    #[serde(default)]
    pub foil_qty: u32,
    #[serde(default)]
    pub set_code: Option<String>,
    #[serde(default)]
    pub unit_price_cents: Option<u32>,
    #[serde(default)]
    pub provenance: CollectionCardProvenance,
}

/// Deterministic card ownership ledger keyed by normalized card name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Collection {
    entries: BTreeMap<String, CollectionEntry>,
}

impl Collection {
    /// Creates an empty collection.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Sets the exact owned quantity for a card (removes the entry when `owned_qty == 0`
    /// and no price metadata is attached).
    pub fn set_owned(
        &mut self,
        card_name: impl Into<String>,
        owned_qty: u32,
        unit_price_cents: Option<u32>,
    ) {
        let card_name = card_name.into();
        let key = normalize_card_name(&card_name);
        if owned_qty == 0 && unit_price_cents.is_none() {
            let _ = self.entries.remove(&key);
            return;
        }
        let entry = self.entries.entry(key).or_insert_with(|| CollectionEntry {
            card_name: card_name.clone(),
            owned_qty: 0,
            foil_qty: 0,
            set_code: None,
            unit_price_cents: None,
            provenance: CollectionCardProvenance::EarnedTradable,
        });
        entry.card_name = card_name;
        entry.owned_qty = owned_qty;
        if unit_price_cents.is_some() {
            entry.unit_price_cents = unit_price_cents;
        }
    }

    /// Increments the owned quantity of a card by `delta`.
    pub fn add_copies(&mut self, card_name: impl Into<String>, delta: u32) {
        if delta == 0 {
            return;
        }
        let card_name = card_name.into();
        let key = normalize_card_name(&card_name);
        let entry = self.entries.entry(key).or_insert_with(|| CollectionEntry {
            card_name,
            owned_qty: 0,
            foil_qty: 0,
            set_code: None,
            unit_price_cents: None,
            provenance: CollectionCardProvenance::EarnedTradable,
        });
        entry.owned_qty = entry.owned_qty.saturating_add(delta);
    }

    /// Adds copies of a card tagged with an explicit [`CollectionCardProvenance`].
    ///
    /// If the card is already marked [`CollectionCardProvenance::SoulboundStarter`],
    /// its soulbound tag is sticky and is never downgraded.
    pub fn add_copies_with_provenance(
        &mut self,
        card_name: impl Into<String>,
        delta: u32,
        provenance: CollectionCardProvenance,
    ) {
        if delta == 0 {
            return;
        }
        let card_name = card_name.into();
        let key = normalize_card_name(&card_name);
        let entry = self.entries.entry(key).or_insert_with(|| CollectionEntry {
            card_name,
            owned_qty: 0,
            foil_qty: 0,
            set_code: None,
            unit_price_cents: None,
            provenance,
        });
        entry.owned_qty = entry.owned_qty.saturating_add(delta);
        if provenance.is_soulbound() {
            entry.provenance = CollectionCardProvenance::SoulboundStarter;
        } else if !entry.provenance.is_soulbound() {
            entry.provenance = provenance;
        }
    }

    /// Sets provenance for an existing entry; `SoulboundStarter` is sticky and
    /// cannot be downgraded to a transferable provenance.
    pub fn set_provenance(&mut self, card_name: &str, provenance: CollectionCardProvenance) {
        let key = normalize_card_name(card_name);
        if let Some(entry) = self.entries.get_mut(&key)
            && (provenance.is_soulbound() || !entry.provenance.is_soulbound())
        {
            entry.provenance = provenance;
        }
    }

    /// Returns the recorded provenance for a card name, defaulting to
    /// [`CollectionCardProvenance::EarnedTradable`] if absent.
    #[must_use]
    pub fn provenance(&self, card_name: &str) -> CollectionCardProvenance {
        let key = normalize_card_name(card_name);
        self.entries
            .get(&key)
            .map_or(CollectionCardProvenance::EarnedTradable, |e| e.provenance)
    }

    /// Counts how many starter decks in `starter_decks` are fully covered by `self`.
    #[must_use]
    pub fn legal_starter_deck_count(&self, starter_decks: &[VaultDeck]) -> usize {
        legal_starter_deck_count(self, starter_decks)
    }

    /// Checks whether `qty` copies of `card_name` may be staked or traded without
    /// violating soulbound starter immunity or the `>= 1` legal starter deck floor.
    pub fn can_stake_or_trade(
        &self,
        card_name: &str,
        qty: u32,
        starter_decks: &[VaultDeck],
    ) -> Result<(), StarterDeckFloorError> {
        can_stake_or_trade(
            self,
            card_name,
            qty,
            self.provenance(card_name),
            starter_decks,
        )
    }

    /// Returns total owned copies for a card name (case-insensitive).
    #[must_use]
    pub fn owned_qty(&self, card_name: &str) -> u32 {
        let key = normalize_card_name(card_name);
        self.entries.get(&key).map_or(0, |e| e.owned_qty)
    }

    /// Looks up optional price metadata for a card name.
    #[must_use]
    pub fn unit_price_cents(&self, card_name: &str) -> Option<u32> {
        let key = normalize_card_name(card_name);
        self.entries.get(&key).and_then(|e| e.unit_price_cents)
    }

    /// Read-only access to the underlying canonical map.
    #[must_use]
    pub const fn entries(&self) -> &BTreeMap<String, CollectionEntry> {
        &self.entries
    }

    /// Total distinct card names tracked.
    #[must_use]
    pub fn total_unique(&self) -> usize {
        self.entries.values().filter(|e| e.owned_qty > 0).count()
    }

    /// Total physical copies owned across all entries.
    #[must_use]
    pub fn total_copies(&self) -> u32 {
        self.entries
            .values()
            .fold(0u32, |acc, e| acc.saturating_add(e.owned_qty))
    }

    /// Deterministic FNV-1a 64-bit digest over collection state.
    #[must_use]
    pub fn digest(&self) -> u64 {
        fnv1a_collection_digest(self)
    }
}

/// One missing card line in an [`OwnershipGapReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GapItem {
    pub card_name: String,
    pub required_qty: u32,
    pub owned_qty: u32,
    pub missing_qty: u32,
    pub is_commander: bool,
    pub unit_price_cents: Option<u32>,
    pub subtotal_cents: Option<u64>,
}

/// Deterministic comparison between a deck's required cards and a player's collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnershipGapReport {
    pub deck_id: String,
    pub deck_name: String,
    pub total_required: u32,
    pub total_owned: u32,
    pub total_missing: u32,
    /// Completion percentage in basis points (`0..=10_000`).
    pub completion_bps: u32,
    pub missing_items: Vec<GapItem>,
    pub estimated_missing_cents: Option<u64>,
    pub unpriced_missing_count: u32,
    pub digest: u64,
}

/// Output format for shopping-list exports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShoppingListFormat {
    PlainText,
    Csv,
    Markdown,
    Json,
}

#[derive(Debug)]
struct AggregatedNeed {
    display_name: String,
    required_qty: u32,
    is_commander: bool,
}

/// Compares a deck's commanders and mainboard against a [`Collection`].
#[must_use]
pub fn check_ownership_gap(deck: &VaultDeck, collection: &Collection) -> OwnershipGapReport {
    let mut needs: BTreeMap<String, AggregatedNeed> = BTreeMap::new();

    for card in &deck.commanders {
        let key = normalize_card_name(&card.name);
        let entry = needs.entry(key).or_insert_with(|| AggregatedNeed {
            display_name: card.name.clone(),
            required_qty: 0,
            is_commander: true,
        });
        entry.required_qty = entry.required_qty.saturating_add(card.quantity);
        entry.is_commander = true;
    }

    for card in &deck.mainboard {
        let key = normalize_card_name(&card.name);
        let entry = needs.entry(key).or_insert_with(|| AggregatedNeed {
            display_name: card.name.clone(),
            required_qty: 0,
            is_commander: false,
        });
        entry.required_qty = entry.required_qty.saturating_add(card.quantity);
    }

    let mut total_required = 0u32;
    let mut total_owned = 0u32;
    let mut total_missing = 0u32;
    let mut missing_items = Vec::new();
    let mut priced_sum = 0u64;
    let mut any_priced = false;
    let mut unpriced_missing_count = 0u32;

    for (key, need) in needs {
        let owned = collection.owned_qty(&key);
        let matched = owned.min(need.required_qty);
        let missing = need.required_qty.saturating_sub(matched);

        total_required = total_required.saturating_add(need.required_qty);
        total_owned = total_owned.saturating_add(matched);
        total_missing = total_missing.saturating_add(missing);

        if missing > 0 {
            let unit_price_cents = collection.unit_price_cents(&key);
            let subtotal_cents = unit_price_cents.map(|c| u64::from(c) * u64::from(missing));
            if let Some(sub) = subtotal_cents {
                any_priced = true;
                priced_sum = priced_sum.saturating_add(sub);
            } else {
                unpriced_missing_count = unpriced_missing_count.saturating_add(missing);
            }
            missing_items.push(GapItem {
                card_name: need.display_name,
                required_qty: need.required_qty,
                owned_qty: matched,
                missing_qty: missing,
                is_commander: need.is_commander,
                unit_price_cents,
                subtotal_cents,
            });
        }
    }

    // Sort commanders first, then alphabetical by card name for crisp shopping lists.
    missing_items.sort_by(|a, b| {
        b.is_commander
            .cmp(&a.is_commander)
            .then_with(|| normalize_card_name(&a.card_name).cmp(&normalize_card_name(&b.card_name)))
    });

    let completion_bps = if total_required == 0 {
        10_000
    } else {
        ((u64::from(total_owned) * 10_000) / u64::from(total_required)) as u32
    };
    let estimated_missing_cents = if any_priced { Some(priced_sum) } else { None };

    let mut h = Fnv1a64::new();
    h.write_str("ef-gap-v1");
    h.write_str(&deck.id);
    h.write_u32(total_required);
    h.write_u32(total_owned);
    h.write_u32(total_missing);
    h.write_u32(completion_bps);
    h.write_u64(missing_items.len() as u64);
    for item in &missing_items {
        h.write_str(&normalize_card_name(&item.card_name));
        h.write_u32(item.missing_qty);
        h.write_u8(u8::from(item.is_commander));
    }

    OwnershipGapReport {
        deck_id: deck.id.clone(),
        deck_name: deck.name.clone(),
        total_required,
        total_owned,
        total_missing,
        completion_bps,
        missing_items,
        estimated_missing_cents,
        unpriced_missing_count,
        digest: h.finish(),
    }
}

fn format_cents(cents: u64) -> String {
    format!("${}.{:02}", cents / 100, cents % 100)
}

fn csv_escape(value: &str) -> String {
    if value.contains(',') || value.contains('"') || value.contains('\n') || value.contains('\r') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// Renders an [`OwnershipGapReport`] into a deterministic shopping list export.
#[must_use]
pub fn export_shopping_list(report: &OwnershipGapReport, format: ShoppingListFormat) -> String {
    match format {
        ShoppingListFormat::PlainText => {
            let mut out = String::new();
            out.push_str(&format!(
                "# Shopping List: {} ({}/{} owned, {} missing)\n",
                report.deck_name, report.total_owned, report.total_required, report.total_missing
            ));
            for item in &report.missing_items {
                let tag = if item.is_commander {
                    " [Commander]"
                } else {
                    ""
                };
                let price = item
                    .subtotal_cents
                    .map(|c| format!(" ({})", format_cents(c)))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "{} {}{}{}\n",
                    item.missing_qty, item.card_name, tag, price
                ));
            }
            if let Some(total) = report.estimated_missing_cents {
                out.push_str(&format!("# Estimated Total: {}\n", format_cents(total)));
            }
            out
        }
        ShoppingListFormat::Csv => {
            let mut out = String::from(
                "missing_qty,card_name,is_commander,owned_qty,required_qty,unit_price_cents,subtotal_cents\n",
            );
            for item in &report.missing_items {
                let unit = item
                    .unit_price_cents
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                let sub = item
                    .subtotal_cents
                    .map(|v| v.to_string())
                    .unwrap_or_default();
                out.push_str(&format!(
                    "{},{},{},{},{},{},{}\n",
                    item.missing_qty,
                    csv_escape(&item.card_name),
                    item.is_commander,
                    item.owned_qty,
                    item.required_qty,
                    unit,
                    sub
                ));
            }
            out
        }
        ShoppingListFormat::Markdown => {
            let mut out = format!(
                "### Shopping List: {}\n\n- Completion: **{} / {}** ({:.2}%)\n- Missing: **{}**\n\n",
                report.deck_name,
                report.total_owned,
                report.total_required,
                f64::from(report.completion_bps) / 100.0,
                report.total_missing
            );
            if report.missing_items.is_empty() {
                out.push_str("_Deck is 100% owned._\n");
                return out;
            }
            out.push_str("| Qty | Card | Role | Subtotal |\n| --- | --- | --- | --- |\n");
            for item in &report.missing_items {
                let role = if item.is_commander {
                    "Commander"
                } else {
                    "Mainboard"
                };
                let sub = item
                    .subtotal_cents
                    .map_or_else(|| "-".to_string(), format_cents);
                out.push_str(&format!(
                    "| {} | {} | {} | {} |\n",
                    item.missing_qty, item.card_name, role, sub
                ));
            }
            if let Some(total) = report.estimated_missing_cents {
                out.push_str(&format!("\n**Estimated Total:** {}\n", format_cents(total)));
            }
            out
        }
        ShoppingListFormat::Json => {
            serde_json::to_string_pretty(report).unwrap_or_else(|_| "{}".to_string())
        }
    }
}
