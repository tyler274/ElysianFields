//! Real-time Co-Op vs Trashy Raccoon 1v3 betrayal director with hidden contracts,
//! fog-of-war suspicion redaction, mid-boss Heel-Turn audio shifts, emergency votes,
//! conserved integer settlement, and a deterministic 200-raid fairness soak.

#![forbid(unsafe_code)]

pub mod audio;
pub mod betrayal_bounty_and_truce_timer_bounds;
pub mod contracts;
pub mod director;
pub mod error;
pub mod redaction;
pub mod report;
pub mod settlement;
pub mod soak;

pub use audio::{
    AudioShiftCue, CUE_COOP_RAID_STEM, CUE_FINAL_HEIST_SHIFT, CUE_HEEL_TURN_SHIFT, MusicPhase,
};
pub use betrayal_bounty_and_truce_timer_bounds::{
    BETRAYAL_BOUNTY_KANI_HARNESS_COUNT, BetrayalBoundsError, BountyPoolSplit, MAX_RAID_SEATS,
    MAX_TRUCE_COOLDOWN_TURNS, clamp_truce_turns_pure, split_bounty_pool_exact_pure,
    split_bounty_shares_vec, tick_truce_cooldown_pure, validate_betrayal_target_pure,
    validate_truce_protection_pure,
};
pub use contracts::{
    ContractProgress, ContractTriggerEvent, DefectionContract, DefectionContractKind,
};
pub use director::{
    DEFAULT_HEEL_TURN_HP_PCT, DirectorPhase, EMERGENCY_VOTE_CONTAINMENT_DAMAGE,
    FALSE_VOTE_PENALTY_GOLD, MID_BOSS_HEEL_TURN_ENABLED_DEFAULT, RaccoonBetrayalDirector,
    TRUE_VOTE_BOUNTY_SEIZE_GOLD, VoteOutcome, VoteResolution,
};
pub use error::DirectorError;
pub use redaction::{
    DirectorRedactedView, DirectorSeatView, RedactionViolation, audit_view_zero_leak,
};
pub use report::{
    RaccoonBetrayalShowcaseReport, run_raccoon_betrayal_director_showcase,
    run_raccoon_betrayal_director_showcase_json,
};
pub use settlement::{
    DirectorOutcome, DirectorPayoutLedger, DirectorSeatPayout, settle_director_ledger,
};
pub use soak::{
    DEFAULT_SOAK_SEED, RaidSoakRecord, SOAK_RAID_COUNT, SoakSummaryReport, run_fairness_soak,
};
