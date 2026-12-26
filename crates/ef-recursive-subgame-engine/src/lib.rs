//! Deep nested CR 727 recursive subgame stack (`depth 0..=4`) with independent 4p Commander
//! scopes, sideboard wish boundaries, exact parent-state digest restoration, and CR 727.4
//! life-halving return hooks.

#![forbid(unsafe_code)]

pub mod error;
pub mod hash;
pub mod report;
pub mod stack;
pub mod types;

pub use error::SubgameEngineError;
pub use hash::{FNV1A_64_OFFSET_BASIS, FNV1A_64_PRIME, Fnv1a64, SplitMix64};
pub use report::{
    HalvingCheckEntry, RecursiveSubgameShowcaseReport, run_recursive_subgame_showcase,
    run_recursive_subgame_showcase_json,
};
pub use stack::{RecursiveSubgameEngine, SuspendedParentFrame};
pub use types::{
    COMMANDER_STARTING_LIFE, COMMANDER_TAX_PER_CAST, CardDefId, CommanderScope, DepthScope,
    LETHAL_COMMANDER_DAMAGE, LifeDeltaRecord, LossPenalty, MAX_SUBGAME_DEPTH, ObjectId, PlayerId,
    PlayerScopeState, PlayerZones, SideboardCard, StackFrameEntry, StackItemKind, SubgameConfig,
    SubgameId, SubgameOriginKind, SubgameOutcome, SubgameUnwindReport, WishClaim,
    WishRejectionReason, ZoneKind, apply_life_penalty, compute_life_loss,
};
