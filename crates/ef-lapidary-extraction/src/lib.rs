#![forbid(unsafe_code)]
//! Pure-Rust extraction loot, permanent lapidary grimoire, fixed-point optical
//! card ascendancy, opt-in unanimous ante escrow, and unlosable starter deck
//! floor for Elysian Fields.
//!
//! Core guarantees:
//! - Learned lapidary designs in `LapidaryGrimoire` are monotonic and
//!   append-only: there is no removal API, and raid wipes or ante losses never
//!   erase a learned design.
//! - Rough minerals live in `ExtractionSatchel`: unsecured raid-satchel lots
//!   drop on wipe/betrayal, while fixed-capacity safe-pocket slots and secured
//!   stash lots survive.
//! - Optical ascendancy uses deterministic fixed-point integer basis points
//!   (`0..=10_000`) with zero floating-point drift across native and wasm32.
//! - Opt-in ante is disabled by default and requires unanimous consent from
//!   every wagering seat before escrow can lock or settle.
//! - Starter decks carry `CardProvenance::SoulboundStarter` and are immune to
//!   ante, trade, theft, betrayal, drop, or sacrifice, keeping every player's
//!   legal starter deck floor at `>= 1`.

pub mod ante;
pub mod ascendancy;
pub mod bench;
pub mod collection;
pub mod escrow_conservation_guards;
pub mod formal_proofs;
pub mod intaglio_escrow_and_starter_protection;
pub mod model;

pub use ante::{
    AnteError, AnteEscrow, AntePolicy, AnteProposal, EscrowState, SeatId, SettlementLedger,
    SettlementReason, TransferEntry, WagerEnforcement, WagerEnforcementKind, WagerStake,
};
pub use ascendancy::{
    AscendancyGrade, AscendancyScore, AscendancyStatBonus, AscendancyWeightsBps, BPS_SCALE,
    EffectiveCardStats, ForgedVariantCard, FormatLegalityMode, IntaglioTier, MaterialTier,
    OpticalMetricsBps, carat_bonus_bps, compute_ascendancy_score,
    compute_ascendancy_score_with_weights, normalize_for_format,
};
pub use bench::{
    BenchCutSource, BenchMintError, BenchMintReceipt, BenchMintRequest, CutOpticsPreview,
    IntaglioEvaluation, IntaglioRequest, evaluate_cut_optics, mineral_species_to_gemcut,
    mint_forged_card_from_gemcut, optical_metrics_to_bps,
};
pub use collection::{ForgeError, PlayerVault, StarterDeckRecord, VaultError, forge_card_at_bench};
pub use escrow_conservation_guards::{
    AntePolicyToggle, AssetProtectionClass, ESCROW_BPS_DENOM, EscrowGuardError,
    MAX_NPC_BROKER_FEE_BPS, NpcEscrowSplit, RaidMaterialLedger, SettlementOperation,
    WagerConsentRecord, assert_operation_allowed_on_assets, assert_starter_and_design_permanence,
    can_lock_escrow_seat_pure, compute_npc_escrow_split, is_asset_operation_permitted,
    validate_ante_negotiation_consensus,
};
pub use formal_proofs::LAPIDARY_KANI_HARNESS_COUNT;
pub use intaglio_escrow_and_starter_protection::{
    AnteEscrowOutcome, EscrowSettlementSummary, ExtractionRaidOutcome,
    INTAGLIO_ESCROW_KANI_HARNESS_COUNT, IntaglioEscrowError, IntaglioUnlockKind,
    IntaglioUnlockRecord, LockedEscrowPool, MAX_ESCROW_SEATS, MAX_INTAGLIO_DESIGN_SLOTS,
    MIN_ESCROW_SEATS, MIN_PLAYABLE_STARTER_DECK_COUNT, RaiderIntaglioLedger, can_forfeit_deck_pure,
    is_card_stakeable_pure, lock_ante_escrow_pool, settle_ante_escrow_pool,
    settle_ledger_scalars_pure, validate_ante_stake_card, verify_permanence_mask,
};
pub use model::{
    CardProvenance, ExtractionSatchel, ExtractionZoneKind, LapidaryGrimoire, LearnedDesignId,
    LearnedDesignRecord, MAX_DEFAULT_SAFE_POCKET, MAX_SAFE_POCKET_CAPACITY,
    MasterIntaglioSchematicId, MasterIntaglioSchematicRecord, MineralGrade, MineralSpecies,
    OwnedCard, RaidLossReason, RoughMineralLot, SatchelError, TransferAction, WipeOutcome,
};
