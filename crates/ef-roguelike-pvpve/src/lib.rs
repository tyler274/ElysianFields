//! Headless experimental PvPvE roguelike betrayal layer ("The Trashy Raccoon").
//!
//! Layers optional, lobby-gated dynamic co-op betrayal on top of `ef-roguelike-core`,
//! `ef-currency-wars`, `ef-mtg-politics`, and `ef-mtg-rules`:
//! - Strict `PureCoOpOnly` fail-closed default
//! - Covert rummaging, shared-loot skimming, and negative curio planting
//! - Suspicion threshold auto-unmasking (`100`) and accusation rewards/penalties
//! - Overt betrayal stances, Trash Syndicate alliances, and Dumpster Extraction victory
//! - Authoritative seat-based fog-of-war redaction

pub mod actions;
pub mod allegiance;
pub mod redaction;
pub mod state;

pub use actions::{PvPvEError, PvPvEEvent, RaccoonAction};
pub use allegiance::{
    Allegiance, BETRAYAL_STINGER_CUE, BetrayalLobbyRule, BetrayalMode, BossStatus,
    DEFAULT_EXTRACTION_STASH_TARGET, DEFAULT_RACCOON_PERSONAL_HP, FALSE_ACCUSATION_CHAOS_DELTA,
    FALSE_ACCUSATION_COMPENSATION, PvPvEOutcome, SuspicionTier, TRUE_ACCUSATION_BOUNTY,
    UNMASK_SUSPICION_THRESHOLD,
};
pub use redaction::{RedactedAllegianceView, RedactedPvPvEView, redact_pvpve_for_seat};
pub use state::PvPvERaidState;
