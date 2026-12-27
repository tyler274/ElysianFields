//! Offline parsers and normalized schema for Moxfield, Archidekt, EDHREC, and Commander Spellbook Commander decklists.

#![forbid(unsafe_code)]

pub mod archidekt;
pub mod edhrec;
pub mod error;
pub mod fixtures;
pub mod harvester_quota_and_dedup_bounds;
pub mod moxfield;
pub mod report;
pub mod schema;
pub mod spellbook;

pub use archidekt::parse_archidekt_deck_json;
pub use edhrec::parse_edhrec_average_deck_json;
pub use error::HarvesterError;
pub use fixtures::{
    ARCHIDEKT_DECK_FIXTURE, EDHREC_AVG_DECK_FIXTURE, MOXFIELD_V2_FIXTURE,
    MOXFIELD_V3_PARTNER_FIXTURE, SPELLBOOK_COMBOS_FIXTURE,
};
pub use harvester_quota_and_dedup_bounds::{
    CandidateKind, DEFAULT_HARVESTER_BATCH_QUOTA, HARVESTER_BOUNDS_KANI_HARNESS_COUNT,
    HarvesterAccounting, HarvesterBatchGuard, HarvesterBoundsError, HarvesterDisposition,
    HarvesterStepState, MAX_HARVESTER_BATCH_QUOTA, MAX_RATE_BUCKET_CAPACITY,
    MIN_HARVESTER_BATCH_QUOTA, RateLimitBucket, canonical_deck_key, clamp_batch_quota_pure,
    clamp_bucket_capacity_pure, consume_one_pure, refill_step_pure, try_step_harvester_pure,
};
pub use moxfield::parse_moxfield_deck_json;
pub use report::{
    DeckHarvesterReport, HarvestedDeckSummary, run_deck_harvester_showcase,
    run_deck_harvester_showcase_json,
};
pub use schema::{
    HarvestSource, HarvestedCardEntry, HarvestedCardRole, HarvestedCommanderDeck, WUBRG_ORDER,
    format_color_identity, is_color_identity_subset, is_singleton_exempt, normalize_color_identity,
    parse_color_identity_str, union_color_identities,
};
pub use spellbook::{
    LinkedCombo, SpellbookCardUse, SpellbookComboVariant, link_combos_to_deck,
    parse_spellbook_variants_json,
};
