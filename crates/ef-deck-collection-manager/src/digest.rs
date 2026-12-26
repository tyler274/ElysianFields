use crate::collection::Collection;
use crate::manager::DeckCollectionManager;
use crate::types::{DeckCard, VaultDeck, normalize_card_name};

/// Standard FNV-1a 64-bit offset basis.
pub const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// Standard FNV-1a 64-bit prime multiplier.
pub const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Streaming deterministic FNV-1a 64-bit hasher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fnv1a64 {
    state: u64,
}

impl Default for Fnv1a64 {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv1a64 {
    /// Creates a new FNV-1a 64-bit hasher initialized with the standard offset basis.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FNV1A_OFFSET_BASIS,
        }
    }

    /// Feeds raw bytes into the digest.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(FNV1A_PRIME);
        }
    }

    /// Feeds a single byte delimiter.
    pub fn write_u8(&mut self, value: u8) {
        self.write_bytes(&[value]);
    }

    /// Feeds a little-endian `u32`.
    pub fn write_u32(&mut self, value: u32) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a little-endian `u64`.
    pub fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    /// Feeds a length-prefixed UTF-8 string.
    pub fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write_bytes(value.as_bytes());
    }

    /// Finalizes and returns the 64-bit hash.
    #[must_use]
    pub const fn finish(self) -> u64 {
        self.state
    }
}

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
