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
pub mod roguelike_floor_hp_and_curio_bounds;
pub mod session;
pub mod showcase;
pub mod star_map;

pub use blessings::{
    BlessingDef, BlessingDraftOffer, BlessingRarity, DivergentEquation, DuelModifier, HsrPath,
    PathResonance, PathResonanceTier, blessing_catalog, count_blessings_by_path, equation_by_id,
    equation_catalog, evaluate_active_equations, evaluate_path_resonances,
};
pub use economy::{
    BASE_BLESSING_REROLL_COST, BASE_MAX_INTEREST, BASE_REMOVAL_PRICE, BASE_UPGRADE_PRICE,
    CardPackOffer, CurioDef, CurioPolarity, CurioTriggerEvent, CurioTriggerOutcome, CurrencyLedger,
    REMOVAL_PRICE_STEP, RunCard, ShopInventory, WalletMode, card_catalog, curio_by_id,
    curio_catalog, discounted_price, evaluate_curio_trigger, starter_deck_for_seat,
};
pub use error::RunError;
pub use occurrences::{OccurrenceChoice, OccurrenceDef, occurrence_by_id, occurrence_catalog};
pub use rng::{RunRng, derive_seed, digest_bytes};
pub use roguelike_floor_hp_and_curio_bounds::{
    CurioCapGrantOutcome, DEFAULT_CURIO_INVENTORY_CAP, DEFAULT_MAX_RUN_FLOOR, HARD_MAX_RUN_FLOOR,
    MAX_ALLOWED_PLAYER_HP, MAX_CURIO_INVENTORY_CAP, MIN_CURIO_INVENTORY_CAP, MIN_RUN_FLOOR,
    MIN_TOTAL_RUN_FLOORS, PlayerHpBounds, RoguelikeBoundError, advance_run_floor_pure,
    apply_hp_delta_pure, clamp_curio_cap_pure, clamp_max_run_floor_pure, grant_curios_bounded_pure,
    remove_curios_bounded_pure, try_insert_unique_curio, validate_floor_step_pure,
    validate_player_hp_state_pure,
};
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
