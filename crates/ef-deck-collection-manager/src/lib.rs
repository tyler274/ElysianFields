//! Deterministic Deck Vault, Commander Power-Level Bracket Estimator,
//! Seeded London Mulligan Goldfish Simulator, and Collection Ownership Gap Manager.
//!
//! Designed to be 100% `wasm32-unknown-unknown`-clean (zero filesystem I/O,
//! zero networking, zero system clock, zero unsafe code) and fully deterministic.

#![forbid(unsafe_code)]

pub mod bracket;
pub mod collection;
pub mod digest;
pub mod goldfish;
pub mod manager;
pub mod showcase;
pub mod types;

pub use bracket::{Bracket, BracketEstimate, BracketFactors, BracketReason, estimate_bracket};
pub use collection::{
    Collection, CollectionEntry, GapItem, OwnershipGapReport, ShoppingListFormat,
    check_ownership_gap, export_shopping_list,
};
pub use digest::{
    FNV1A_OFFSET_BASIS, FNV1A_PRIME, Fnv1a64, fnv1a_collection_digest, fnv1a_deck_digest,
    fnv1a_vault_digest,
};
pub use goldfish::{
    GoldfishHand, GoldfishStats, MulliganPolicy, SplitMix64, fisher_yates_shuffle,
    goldfish_opening_hand, simulate_mulligans,
};
pub use manager::DeckCollectionManager;
pub use showcase::{
    ShowcaseBracketRow, ShowcaseReport, showcase_deck_collection_manager,
    showcase_deck_collection_manager_json,
};
pub use types::{
    CardRole, Color, DeckCard, DeckDraft, DeckFilter, DeckSummary, ManagerError, VaultDeck,
    normalize_card_name,
};
