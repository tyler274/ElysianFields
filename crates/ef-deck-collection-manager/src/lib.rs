//! Deterministic Deck Vault, Commander Power-Level Bracket Estimator,
//! Seeded London Mulligan Goldfish Simulator, and Collection Ownership Gap Manager.
//!
//! Designed to be 100% `wasm32-unknown-unknown`-clean (zero filesystem I/O,
//! zero networking, zero system clock, zero unsafe code) and fully deterministic.

#![forbid(unsafe_code)]

pub mod bracket;
pub mod collection;
pub mod collection_wildcard_and_filter_bounds;
pub mod digest;
pub mod goldfish;
pub mod manager;
pub mod provenance;
pub mod showcase;
pub mod starter_vault_and_lapidary_stash;
pub mod types;

pub use bracket::{Bracket, BracketEstimate, BracketFactors, BracketReason, estimate_bracket};
pub use collection::{
    Collection, CollectionEntry, GapItem, OwnershipGapReport, ShoppingListFormat,
    check_ownership_gap, export_shopping_list,
};
pub use collection_wildcard_and_filter_bounds::{
    COLLECTION_WILDCARD_KANI_HARNESS_COUNT, COMMANDER_SINGLETON_CAP, CONSTRUCTED_PLAYSET_CAP,
    CardRarityTier, CollectionSearchFilter, DeckCapMode, FilterableCardRecord,
    MAX_FILTER_MANA_VALUE, MAX_FILTER_SET_CODE_LEN, VAULT_PROGRESS_COMMON, VAULT_PROGRESS_MYTHIC,
    VAULT_PROGRESS_RARE, VAULT_PROGRESS_UNCOMMON, VAULT_UNLOCK_THRESHOLD, WUBRG_CI_MASK_MAX,
    WildcardBalances, WildcardCraftError, apply_copy_with_vault_pure, card_matches_mv_and_ci_pure,
    craft_scalar_pure, craft_with_wildcards, filter_collection_records, validate_search_filter,
};
pub use digest::{
    FNV1A_OFFSET_BASIS, FNV1A_PRIME, Fnv1a64, fnv1a_collection_digest, fnv1a_deck_digest,
    fnv1a_vault_digest,
};
pub use goldfish::{
    GoldfishHand, GoldfishStats, MulliganPolicy, SplitMix64, SplitMixGenRangeExt,
    fisher_yates_shuffle, goldfish_opening_hand, simulate_mulligans,
};
pub use manager::DeckCollectionManager;
pub use provenance::{
    CollectionCardProvenance, CollectionTransferAction, MIN_LEGAL_STARTER_DECK_FLOOR,
    StarterDeckFloorError, can_stake_or_trade, is_starter_deck_complete, legal_starter_deck_count,
};
pub use showcase::{
    ShowcaseBracketRow, ShowcaseReport, showcase_deck_collection_manager,
    showcase_deck_collection_manager_json,
};
pub use starter_vault_and_lapidary_stash::{
    AnteWagerEligibility, ExtractionOutcome, GemDesignCategory, LapidaryStashAccount,
    LearnedGemDesign, PermanentDesignRegistry, RaidSatchelCheckoutReport, StarterDeckRecord,
    StarterVault, VaultCheckoutError, check_ante_wager_eligibility,
};
pub use types::{
    CardRole, Color, DeckCard, DeckDraft, DeckFilter, DeckSummary, ManagerError, VaultDeck,
    normalize_card_name,
};
