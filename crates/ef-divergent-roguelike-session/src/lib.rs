//! Playable Solo and 2-4 Player Co-op Divergent Universe Roguelike Run Engine.
//!
//! Provides deterministic 3-Act Star-Map DAG generation, 8 HSR Paths with 3-pick
//! Blessing drafts, automatic Path Resonance (3/6 thresholds), Dual-Path Divergent
//! Equations, Curios & Weighted Curios, integer-only Currency Wars economy ledger,
//! branching Occurrences, Respite trading, live `ef-commander-live-session` node
//! duel hooks, and a showcase helper for CLI/MCP integration.

#![forbid(unsafe_code)]

pub mod blessings;
pub mod economy;
pub mod error;
pub mod occurrences;
pub mod rng;
pub mod session;
pub mod showcase;
pub mod star_map;

pub use blessings::{
    BlessingDef, BlessingDraftOffer, BlessingRarity, DivergentEquation, DuelModifier, HsrPath,
    PathResonance, PathResonanceTier, blessing_catalog, count_blessings_by_path, equation_catalog,
    evaluate_active_equations, evaluate_path_resonances,
};
pub use economy::{
    BASE_BLESSING_REROLL_COST, BASE_MAX_INTEREST, BASE_REMOVAL_PRICE, BASE_UPGRADE_PRICE,
    CardPackOffer, CurioDef, CurioPolarity, CurrencyLedger, REMOVAL_PRICE_STEP, RunCard,
    ShopInventory, WalletMode, card_catalog, curio_by_id, curio_catalog, discounted_price,
    starter_deck_for_seat,
};
pub use error::RunError;
pub use occurrences::{OccurrenceChoice, OccurrenceDef, occurrence_by_id, occurrence_catalog};
pub use rng::{RunRng, derive_seed, digest_bytes};
pub use session::{
    BlessingPickOutcome, DEFAULT_MAX_DUEL_BOT_STEPS, DEFAULT_STARTING_FRAGMENTS,
    DEFAULT_STARTING_HP, DivergentRunSession, DuelResolution, MAX_PLAYERS, MIN_DECK_SIZE,
    MIN_PLAYERS, OccurrenceOutcome, PlayerSeat, RunConfig, RunPhase, VaultRewardOutcome,
};
pub use showcase::{
    DivergentRoguelikeShowcase, SHOWCASE_SEED, showcase_divergent_roguelike,
    showcase_divergent_roguelike_json,
};
pub use star_map::{
    ACT_COUNT, ActMap, DEFAULT_REGULAR_FLOORS, MAX_REGULAR_FLOORS, MIN_REGULAR_FLOORS, NodeId,
    NodeKind, StarMap, StarMapGenerator, StarNode,
};
