pub use ef_core::digest::{
    FNV1A_OFFSET_BASIS_64 as FNV1A_OFFSET_BASIS, FNV1A_PRIME_64 as FNV1A_PRIME,
    Fnv1a64Hasher as Fnv1a64,
};

use crate::collection::Collection;
use crate::manager::DeckCollectionManager;
use crate::types::{DeckCard, VaultDeck, normalize_card_name};

fn write_cards(hasher: &mut Fnv1a64, cards: &[DeckCard]) {
    let mut canonical: Vec<&DeckCard> = cards.iter().collect();
    canonical.sort_by(|a, b| {
        normalize_card_name(&a.name)
            .cmp(&normalize_card_name(&b.name))
            .then_with(|| a.quantity.cmp(&b.quantity))
            .then_with(|| a.mana_value.cmp(&b.mana_value))
            .then_with(|| a.set_code.cmp(&b.set_code))
            .then_with(|| a.collector_number.cmp(&b.collector_number))
            .then_with(|| a.foil.cmp(&b.foil))
    });
    hasher.write_u64(canonical.len() as u64);
    for card in canonical {
        hasher.write_str(&normalize_card_name(&card.name));
        hasher.write_u32(card.quantity);
        hasher.write_u8(card.mana_value);
        hasher.write_u8(u8::from(card.foil));
        hasher.write_str(card.set_code.as_deref().unwrap_or(""));
        hasher.write_str(card.collector_number.as_deref().unwrap_or(""));
        hasher.write_u64(card.colors.len() as u64);
        for c in &card.colors {
            hasher.write_str(c.code());
        }
        hasher.write_u64(card.produced_colors.len() as u64);
        for c in &card.produced_colors {
            hasher.write_str(c.code());
        }
        hasher.write_u64(card.roles.len() as u64);
        for r in &card.roles {
            hasher.write_str(&format!("{r:?}"));
        }
    }
}

/// Computes a deterministic FNV-1a 64-bit digest over a single deck.
#[must_use]
pub fn fnv1a_deck_digest(deck: &VaultDeck) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_str("ef-deck-v1");
    h.write_str(&deck.id);
    h.write_str(&deck.name);
    h.write_str(&deck.format);
    h.write_str(&deck.description);
    h.write_u8(u8::from(deck.favorite));
    h.write_u64(deck.revision);
    h.write_u64(deck.tags.len() as u64);
    for tag in &deck.tags {
        h.write_str(tag);
    }
    write_cards(&mut h, &deck.commanders);
    write_cards(&mut h, &deck.mainboard);
    write_cards(&mut h, &deck.sideboard);
    h.finish()
}

/// Computes a deterministic FNV-1a 64-bit digest over a card collection.
#[must_use]
pub fn fnv1a_collection_digest(collection: &Collection) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_str("ef-collection-v1");
    h.write_u64(collection.entries().len() as u64);
    for (key, entry) in collection.entries() {
        h.write_str(key);
        h.write_u32(entry.owned_qty);
        h.write_u32(entry.foil_qty);
        h.write_str(entry.set_code.as_deref().unwrap_or(""));
        match entry.unit_price_cents {
            Some(cents) => {
                h.write_u8(1);
                h.write_u32(cents);
            }
            None => h.write_u8(0),
        }
        match entry.provenance {
            crate::provenance::CollectionCardProvenance::EarnedTradable => {}
            crate::provenance::CollectionCardProvenance::SoulboundStarter => h.write_u8(11),
            crate::provenance::CollectionCardProvenance::ForgedVariant => h.write_u8(12),
        }
    }
    h.finish()
}

/// Computes a deterministic FNV-1a 64-bit digest over the entire manager vault and collection.
#[must_use]
pub fn fnv1a_vault_digest(manager: &DeckCollectionManager) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_str("ef-vault-v1");
    h.write_u64(manager.revision());
    let decks = manager.decks_map();
    h.write_u64(decks.len() as u64);
    for (id, deck) in decks {
        h.write_str(id);
        h.write_u64(fnv1a_deck_digest(deck));
    }
    h.write_u64(fnv1a_collection_digest(manager.collection()));
    h.finish()
}
