//! Dynamic board readability governor guaranteeing minimum interactive hitboxes under
//! 1,024+ token swarms, WCAG AA contrast halos across 5 color-vision profiles, 4-player
//! stack/target arrow decluttering, summon-silhouette occlusion clamping, and
//! `<= 600 ms` combo-storm compression with `0 ms` instant-skip parity.

#![forbid(unsafe_code)]

pub mod arrows;
pub mod contrast;
pub mod error;
pub mod hitbox;
pub mod occlusion;
pub mod report;
pub mod storm;
pub mod token_stack_grouping_and_cap_bounds;

pub use arrows::{
    DEFAULT_FOUR_PLAYER_ARROW_BUDGET, DeclutteredArrowReport, SeatArrowSummary,
    declutter_four_player_arrows,
};
pub use contrast::{
    BRIGHT_SUMMON_BACKDROP_HEX, ContrastHaloSpec, DARK_HALO_HEX, DEFAULT_HALO_STROKE_PX,
    HIGH_CONTRAST_HALO_STROKE_PX, HaloTargetRole, LIGHT_HALO_HEX, MultiProfileContrastReport,
    ProfileHaloAudit, audit_all_color_vision_profiles, audit_profile_contrast_halos,
    select_contrast_halo_for_backdrop,
};
pub use error::BoardClarityError;
pub use hitbox::{
    GovernedHitbox, HitboxGovernorReport, HitboxRect, InteractiveElementKind,
    MIN_CARD_HITBOX_HEIGHT_PX, MIN_CARD_HITBOX_WIDTH_PX, MIN_SWARM_CLUSTER_THRESHOLD,
    MIN_TOKEN_BADGE_HITBOX_PX, ViewportDimensions, govern_board_hitboxes,
};
pub use occlusion::{
    CINEMATIC_OUTER_OPACITY_CAP, CINEMATIC_SAFE_ZONE_OPACITY_CAP,
    COMBAT_FOCUS_BACKGROUND_OPACITY_CAP, COMBAT_FOCUS_PRIORITY_OPACITY_CAP,
    ClampedSummonSilhouette, DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, OcclusionGovernorReport,
    SafeZoneKind, SafeZoneRect, SummonSilhouetteInput, TACTICAL_FLAT_ELEVATION_CAP,
    clamp_summon_silhouettes, derive_safe_zones_from_layout,
};
pub use report::{
    BoardClarityGovernorReport, SHOWCASE_SWARM_TOKEN_COUNT, run_board_clarity_governor_showcase,
    run_board_clarity_governor_showcase_json,
};
pub use storm::{
    BASE_BEAT_DURATION_MS, CompressedStormBeat, INSTANT_SKIP_DURATION_MS,
    MAX_COMBO_STORM_DURATION_MS, STORM_TRIGGER_THRESHOLD, StormParityVerification,
    StormPlaybackMode, StormPlaybackPlan, plan_combo_storm, verify_storm_skip_parity,
};
pub use token_stack_grouping_and_cap_bounds::{
    GroupedTokenStack, MAX_DISPLAY_BADGE_MULTIPLICITY, MAX_VISIBLE_TOKEN_STACKS,
    TOKEN_STACK_GROUP_BOUNDS_KANI_HARNESS_COUNT, TokenGroupingError, TokenGroupingPlan,
    TokenStackInput, check_stack_conservation_pure, clamp_badge_display_pure,
    group_token_stacks_bounded, split_visible_and_overflow_pure,
};

/// Deterministic FNV-1a 64-bit hash over ordered string segments.
pub(crate) fn hash_digest(parts: &[String]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        // Delimiter prevents segment-boundary collisions.
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
