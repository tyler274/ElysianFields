//! Cross-genre handoff invariant contract connecting `CommanderPod`, `HsrStoryEncounter`,
//! `RoguelikeExtraction`, and `LapidaryWorkshop`.
//!
//! Guarantees across every mode transition:
//! 1. Unloseable starter-deck counts are never reduced.
//! 2. Permanently learned GemCAD/Intaglio design masks are strictly append-only.
//! 3. Hidden Rule-0 `decklists_visible` privacy settings never flip open implicitly.
//!
//! Pure-Rust, deterministic, `serde`-serializable, `#![forbid(unsafe_code)]`, and `wasm32`-clean.

use serde::{Deserialize, Serialize};

use crate::router::{FNV1A_64_OFFSET_BASIS, FNV1A_64_PRIME};

/// Active gameplay genre mode participating in cross-genre handoffs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffMode {
    /// 2-6 player Commander tabletop pod.
    #[default]
    CommanderPod,
    /// Chapter-indexed HSR Story Campaign encounter.
    HsrStoryEncounter,
    /// Risk-bearing roguelike extraction raid.
    RoguelikeExtraction,
    /// Safe permanent Lapidary gem-cutting and intaglio workshop.
    LapidaryWorkshop,
}

impl HandoffMode {
    /// Canonical ordered list of all four cross-genre modes.
    pub const ALL: [Self; 4] = [
        Self::CommanderPod,
        Self::HsrStoryEncounter,
        Self::RoguelikeExtraction,
        Self::LapidaryWorkshop,
    ];

    /// Pure-ASCII display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CommanderPod => "COMMANDER POD",
            Self::HsrStoryEncounter => "HSR STORY ENCOUNTER",
            Self::RoguelikeExtraction => "ROGUELIKE EXTRACTION",
            Self::LapidaryWorkshop => "LAPIDARY WORKSHOP",
        }
    }
}

/// Rule-0 decklist privacy setting preserved across every cross-genre handoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandoffPrivacySetting {
    /// Strictest privacy: only host validator and owning seat see decklist contents.
    #[default]
    HostValidationOnly,
    /// Only designated commanders are visible to non-owners.
    RevealCommandersOnly,
    /// Full validated decklists are open to seated peers and allowed spectators.
    FullOpenDecklists,
}

impl HandoffPrivacySetting {
    /// Returns `true` strictly when non-owners may inspect full opponent decklists.
    #[must_use]
    pub const fn decklists_visible(self) -> bool {
        matches!(self, Self::FullOpenDecklists)
    }
}

/// Carryover state persisted identically across cross-genre mode transitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossGenreCarryoverState {
    /// Currently active gameplay mode.
    pub active_mode: HandoffMode,
    /// Intact unloseable starter deck count (never decremented by any transition).
    pub starter_decks_intact: u32,
    /// Strictly append-only bitmask of permanently learned GemCAD/Intaglio designs.
    pub learned_design_mask: u64,
    /// Safe banked gem shards immune to extraction failures.
    pub banked_gem_shards: u32,
    /// At-risk shards carried inside an active `RoguelikeExtraction` run.
    pub pending_raid_shards: u32,
    /// Active Rule-0 decklist privacy setting (never implicitly opened on transition).
    pub privacy: HandoffPrivacySetting,
    /// Monotonic count of transitions executed.
    pub transition_count: u64,
}

impl CrossGenreCarryoverState {
    /// Creates an initial carryover snapshot with `HostValidationOnly` privacy.
    #[must_use]
    pub const fn new(
        active_mode: HandoffMode,
        starter_decks_intact: u32,
        learned_design_mask: u64,
        banked_gem_shards: u32,
    ) -> Self {
        Self {
            active_mode,
            starter_decks_intact,
            learned_design_mask,
            banked_gem_shards,
            pending_raid_shards: 0,
            privacy: HandoffPrivacySetting::HostValidationOnly,
            transition_count: 0,
        }
    }

    /// Number of permanently learned designs currently retained.
    #[must_use]
    pub const fn learned_design_count(self) -> u32 {
        self.learned_design_mask.count_ones()
    }

    /// Executes a transition and returns a deterministic receipt sealed with FNV-1a.
    pub fn transition(&mut self, request: HandoffRequest) -> HandoffInvariantReceipt {
        let from_mode = self.active_mode;
        let next = apply_cross_genre_handoff(*self, request);
        *self = next;
        let mut receipt = HandoffInvariantReceipt {
            from_mode,
            to_mode: next.active_mode,
            starter_decks_intact: next.starter_decks_intact,
            learned_design_count: next.learned_design_count(),
            banked_gem_shards: next.banked_gem_shards,
            pending_raid_shards: next.pending_raid_shards,
            privacy: next.privacy,
            digest_hex: String::new(),
        };
        receipt.digest_hex = format!("{:016x}", handoff_state_fnv1a(next));
        receipt
    }
}

/// Request payload driving a single cross-genre handoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HandoffRequest {
    /// Destination genre mode.
    pub target_mode: HandoffMode,
    /// Newly learned GemCAD/Intaglio design bits merged append-only via bitwise OR.
    pub newly_learned_design_mask: u64,
    /// Pending shard loot gained during extraction.
    pub raid_loot_delta: u32,
    /// When leaving `RoguelikeExtraction`, `true` forfeits pending shards only.
    pub extraction_failed: bool,
    /// Explicit host/admin privacy override (`None` always preserves existing privacy).
    pub explicit_admin_privacy_change: Option<HandoffPrivacySetting>,
}

/// Deterministic audit receipt emitted after each cross-genre handoff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoffInvariantReceipt {
    /// Previous mode.
    pub from_mode: HandoffMode,
    /// Destination mode.
    pub to_mode: HandoffMode,
    /// Preserved unloseable starter deck count.
    pub starter_decks_intact: u32,
    /// Preserved/expanded permanent learned design count.
    pub learned_design_count: u32,
    /// Safe banked gem shards after transition.
    pub banked_gem_shards: u32,
    /// Remaining pending extraction shards after transition.
    pub pending_raid_shards: u32,
    /// Effective privacy setting after transition.
    pub privacy: HandoffPrivacySetting,
    /// Deterministic 16-hex-char FNV-1a 64-bit state digest.
    pub digest_hex: String,
}

/// Pure transition function enforcing all cross-genre carryover invariants.
///
/// Single source of truth shared between runtime and formal Kani harnesses.
#[must_use]
pub const fn apply_cross_genre_handoff(
    state: CrossGenreCarryoverState,
    request: HandoffRequest,
) -> CrossGenreCarryoverState {
    let starter_decks_intact = state.starter_decks_intact;
    let learned_design_mask = state.learned_design_mask | request.newly_learned_design_mask;
    let privacy = match request.explicit_admin_privacy_change {
        Some(explicit) => explicit,
        None => state.privacy,
    };

    let (banked_gem_shards, pending_raid_shards) = match (state.active_mode, request.target_mode) {
        (HandoffMode::RoguelikeExtraction, HandoffMode::RoguelikeExtraction) => {
            if request.extraction_failed {
                (state.banked_gem_shards, 0)
            } else {
                (
                    state.banked_gem_shards,
                    state
                        .pending_raid_shards
                        .saturating_add(request.raid_loot_delta),
                )
            }
        }
        (HandoffMode::RoguelikeExtraction, _) => {
            if request.extraction_failed {
                (state.banked_gem_shards, 0)
            } else {
                let total = state
                    .pending_raid_shards
                    .saturating_add(request.raid_loot_delta);
                (state.banked_gem_shards.saturating_add(total), 0)
            }
        }
        (_, HandoffMode::RoguelikeExtraction) => (
            state.banked_gem_shards,
            state
                .pending_raid_shards
                .saturating_add(request.raid_loot_delta),
        ),
        _ => (state.banked_gem_shards, state.pending_raid_shards),
    };

    CrossGenreCarryoverState {
        active_mode: request.target_mode,
        starter_decks_intact,
        learned_design_mask,
        banked_gem_shards,
        pending_raid_shards,
        privacy,
        transition_count: state.transition_count.saturating_add(1),
    }
}

/// Computes a deterministic 64-bit FNV-1a digest of a carryover state using crate constants.
#[must_use]
pub fn handoff_state_fnv1a(state: CrossGenreCarryoverState) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    let mode_byte = match state.active_mode {
        HandoffMode::CommanderPod => 0u8,
        HandoffMode::HsrStoryEncounter => 1u8,
        HandoffMode::RoguelikeExtraction => 2u8,
        HandoffMode::LapidaryWorkshop => 3u8,
    };
    let privacy_byte = match state.privacy {
        HandoffPrivacySetting::HostValidationOnly => 0u8,
        HandoffPrivacySetting::RevealCommandersOnly => 1u8,
        HandoffPrivacySetting::FullOpenDecklists => 2u8,
    };
    for byte in [mode_byte, privacy_byte]
        .into_iter()
        .chain(state.starter_decks_intact.to_le_bytes())
        .chain(state.learned_design_mask.to_le_bytes())
        .chain(state.banked_gem_shards.to_le_bytes())
        .chain(state.pending_raid_shards.to_le_bytes())
        .chain(state.transition_count.to_le_bytes())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    fn decode_mode(tag: u8) -> HandoffMode {
        HandoffMode::ALL[usize::from(tag & 3)]
    }

    fn decode_privacy(tag: u8) -> HandoffPrivacySetting {
        match tag % 3 {
            0 => HandoffPrivacySetting::HostValidationOnly,
            1 => HandoffPrivacySetting::RevealCommandersOnly,
            _ => HandoffPrivacySetting::FullOpenDecklists,
        }
    }

    /// Proves that no cross-genre transition can ever reduce starter deck count
    /// or permanently learned GemCAD/Intaglio design count.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_transition_preserves_starters_and_designs() {
        let starters: u32 = kani::any();
        let design_mask: u64 = kani::any();
        let new_designs: u64 = kani::any();
        let from_tag: u8 = kani::any();
        let to_tag: u8 = kani::any();
        let banked: u32 = kani::any();
        let raid_loot: u32 = kani::any();
        let extraction_failed: bool = kani::any();

        let initial =
            CrossGenreCarryoverState::new(decode_mode(from_tag), starters, design_mask, banked);
        let next = apply_cross_genre_handoff(
            initial,
            HandoffRequest {
                target_mode: decode_mode(to_tag),
                newly_learned_design_mask: new_designs,
                raid_loot_delta: raid_loot,
                extraction_failed,
                explicit_admin_privacy_change: None,
            },
        );

        assert!(next.starter_decks_intact == starters);
        assert!((next.learned_design_mask & design_mask) == design_mask);
        assert!(next.learned_design_count() >= initial.learned_design_count());
    }

    /// Proves that hidden decklist privacy flags NEVER flip open implicitly during
    /// any cross-genre transition without an explicit admin override.
    /// Unconditional proof (zero assumption escapes).
    #[kani::proof]
    fn prove_hidden_decklist_never_flips_open_implicitly() {
        let from_tag: u8 = kani::any();
        let to_tag: u8 = kani::any();
        let privacy_tag: u8 = kani::any();
        let new_designs: u64 = kani::any();
        let extraction_failed: bool = kani::any();

        let mut initial = CrossGenreCarryoverState::new(decode_mode(from_tag), 1, 0, 100);
        initial.privacy = decode_privacy(privacy_tag);

        let next = apply_cross_genre_handoff(
            initial,
            HandoffRequest {
                target_mode: decode_mode(to_tag),
                newly_learned_design_mask: new_designs,
                raid_loot_delta: 25,
                extraction_failed,
                explicit_admin_privacy_change: None,
            },
        );

        assert!(next.privacy == initial.privacy);
        if !initial.privacy.decklists_visible() {
            assert!(!next.privacy.decklists_visible());
        }
    }
}
