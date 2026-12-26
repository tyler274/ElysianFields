//! Arena-grade tabletop board-clarity HUD, stack/priority visualizer, 1,000+ token
//! grouping badges, deterministic auto-tapper preview, and contextual beginner hints.

#![forbid(unsafe_code)]

pub mod autotapper;
pub mod error;
pub mod grouping;
pub mod report;
pub mod stack_hints;

pub use autotapper::{
    AutoTapPlanner, AutoTapPreview, ManaSourceKind, ManaSourceState, TapAssignment,
    format_mana_cost,
};
pub use error::TabletopHudError;
pub use grouping::{
    BoardGroupingResult, BoardSubBucket, CounterBucketSummary, GroupedPermanentStack,
    SubBucketState, group_board_permanents,
};
pub use report::{
    SHOWCASE_TOKEN_COUNT, TabletopHudUxReport, run_tabletop_hud_ux_showcase,
    run_tabletop_hud_ux_showcase_json,
};
pub use stack_hints::{
    ContextualHint, HintGuidanceMode, PriorityHudRequest, PriorityMarker, StackAndPriorityHud,
    StackVisualizerEntry, build_hud_from_interactive_session, build_stack_and_priority_hud,
};

/// Deterministic FNV-1a 64-bit hash over ordered string segments.
pub(crate) fn hash_digest(parts: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        // Segment delimiter prevents boundary collisions.
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
