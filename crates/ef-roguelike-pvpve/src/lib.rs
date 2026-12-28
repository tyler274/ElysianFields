//! Headless experimental PvPvE roguelike betrayal layer ("The Trashy Raccoon").
//!
//! Layers optional, lobby-gated dynamic co-op betrayal on top of `ef-roguelike-core`,
//! `ef-currency-wars`, `ef-mtg-politics`, and `ef-mtg-rules`:
//! - Strict `PureCoOpOnly` fail-closed default
//! - Covert rummaging, shared-loot skimming, and negative curio planting
//! - Suspicion threshold auto-unmasking (`100`) and accusation rewards/penalties
//! - Overt betrayal stances, Trash Syndicate alliances, and Dumpster Extraction victory
//! - Authoritative seat-based fog-of-war redaction

#![forbid(unsafe_code)]

pub mod actions;
pub mod allegiance;
pub mod betrayal_extraction_and_loot_split_bounds;
pub mod extraction;
pub mod raid_extraction_and_safety;
pub mod redaction;
pub mod state;

pub use actions::{PvPvEError, PvPvEEvent, RaccoonAction};
pub use allegiance::{
    Allegiance, BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode, BossStatus,
    DEFAULT_EXTRACTION_STASH_TARGET, DEFAULT_RACCOON_PERSONAL_HP, FALSE_ACCUSATION_CHAOS_DELTA,
    FALSE_ACCUSATION_COMPENSATION, PvPvEOutcome, SuspicionTier, TRUE_ACCUSATION_BOUNTY,
    UNMASK_SUSPICION_THRESHOLD,
};
pub use betrayal_extraction_and_loot_split_bounds::{
    BetrayalExtractionState, BetrayalWindowError, BetrayalWindowPhase,
    DEFAULT_EXTRACTION_TIMER_SECS, MAX_EXTRACTION_TIMER_SECS, MIN_EXTRACTION_TIMER_SECS,
    clamp_extraction_timer_secs, settle_raider_with_starter_immunity, split_loot_exact_conserved,
    tick_extraction_timer_pure,
};
pub use extraction::{
    BetrayalDropReport, EXTRACTION_PROFILE_SCHEMA_V1, EncounterLootBundle, EncounterLootReport,
    ExtractionHookError, ExtractionProfileError, ExtractionVaultProfileV1,
    MAX_EXTRACTION_PROFILE_JSON_BYTES, PvPvEExtractionBag, SafeExtractionReport,
    apply_betrayal_wipe_to_vault, award_encounter_loot_to_vault,
};
pub use raid_extraction_and_safety::{
    FourSeatRaidSettlementReport, RAID_SAFETY_KANI_HARNESS_COUNT, RAID_SEAT_COUNT, RaidSafetyError,
    RaidSeatOutcome, RaidSeatVaultState, settle_four_seat_raid, settle_raid_seat_outcome,
};
pub use redaction::{RedactedAllegianceView, RedactedPvPvEView, redact_pvpve_for_seat};
pub use state::{MAX_PVPVE_SNAPSHOT_BYTES, PvPvERaidState};
