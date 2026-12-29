#![forbid(unsafe_code)]
//! Zero-leak `bevy_replicon 0.45.11` wire replication for:
//! 1. Lobby admin decklist privacy (`HostValidationOnly` / `RevealCommandersOnly` / `FullOpenDecklists`).
//! 2. Per-seat MTG Arena smart auto-pass priority rotation (`AutoPassPolicy` / `PriorityPassResolver`).
//! 3. Ante escrow hidden-deal per-seat redaction and `StarterDeckProtection` status sync.
//!
//! Every Tier-2 private component carries `#[require(SeatVisibilityFilter)]` (fail-closed
//! default `seat_mask = 0`) and is registered with
//! `replicate_filtered::<T, With<SeatVisibilityFilter>>()`. Spectators never carry
//! `ClientSeat`, so they are denied every Tier-2 entity automatically.

use std::collections::BTreeMap;

use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use bevy_replicon::prelude::*;
use bevy_replicon::server::ServerPlugin;
use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, PriorityDecision, PriorityPassResolver,
    PriorityResolutionTrace, SeatLegalActionSummary, decklist_projection_mask,
};
use ef_mtg_politics::StarterDeckProtection;
use ef_mtg_rules::PlayerId;
use ef_table_chat_whispers::{COMMANDER_SEAT_COUNT, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId};
use serde::{Deserialize, Serialize};

use crate::error::SyncError;
use crate::plugin::CommanderRepliconSyncPlugin;
use crate::tiers::SeatVisibilityFilter;

/// Count of zero-escape `#[cfg(kani)]` proof harnesses in this module.
pub const PRIVACY_AUTOPASS_ANTE_KANI_HARNESS_COUNT: usize = 2;

/// Convert a [`SeatId`] (`0..4`) into the `PlayerId` used by lobby/politics crates.
#[must_use]
pub const fn seat_to_player_id(seat: SeatId) -> PlayerId {
    PlayerId(seat.index() as u32)
}

/// Pure wire-exposure predicate for decklist cards (shared with Kani proofs).
///
/// - Owner always sees their own decklist.
/// - `FullOpenDecklists` allows any seated viewer (`0..4`) or spectator (`None`).
/// - `HostValidationOnly` and `RevealCommandersOnly` strictly DENY non-owners and spectators.
#[must_use]
pub const fn can_wire_expose_decklist_card(
    privacy_mode: DecklistPrivacyMode,
    owner_seat: u8,
    viewer_seat: Option<u8>,
) -> bool {
    let is_owner = match viewer_seat {
        Some(v) => v == owner_seat,
        None => false,
    };
    decklist_projection_mask(privacy_mode, is_owner).exposes_decklist_cards()
}

/// Pure wire-exposure predicate for Ante escrow hidden-deal terms (shared with Kani proofs).
///
/// - If `revealed == true`, terms may be shown to the whole pod.
/// - Otherwise, only seated clients whose bit is set in `participant_mask` may inspect terms.
/// - Spectators (`viewer_seat == None`) are strictly denied unrevealed terms.
#[must_use]
pub const fn can_wire_expose_deal_terms(
    participant_mask: u8,
    revealed: bool,
    viewer_seat: Option<u8>,
) -> bool {
    if revealed {
        return true;
    }
    let sanitized = participant_mask & ((1_u8 << COMMANDER_SEAT_COUNT) - 1);
    match viewer_seat {
        Some(idx) if idx < COMMANDER_SEAT_COUNT => (sanitized & (1_u8 << idx)) != 0,
        _ => false,
    }
}

// ============================================================================
// Tier 1 - Public (`Replicated`, visible to all seated clients + spectators)
// ============================================================================

/// Tier-1 replicated deck validation & privacy status (never names hidden cards).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicLobbyDeckPrivacyStatus {
    /// Owning seat index (`0..4`).
    pub seat: SeatId,
    /// Active lobby disclosure mode.
    pub privacy_mode: DecklistPrivacyMode,
    /// Authoritative host validation result.
    pub is_validated_legal: bool,
    /// Count of blocking validation errors (never includes hidden card names).
    pub validation_error_count: u32,
    /// Total active card count.
    pub total_card_count: u32,
    /// `true` when decklist contents are redacted from non-owners.
    pub decklist_redacted: bool,
}

/// Tier-1 replicated commander list (spawned ONLY when mode permits public commander reveal).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicRevealedCommanders {
    /// Owning seat index (`0..4`).
    pub seat: SeatId,
    /// Designated commander names.
    pub commander_names: Vec<String>,
}

/// Tier-1 replicated open decklist (spawned ONLY under `FullOpenDecklists`).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicOpenDecklist {
    /// Owning seat index (`0..4`).
    pub seat: SeatId,
    /// Designated commander names.
    pub commander_names: Vec<String>,
    /// Public decklist card names.
    pub decklist_card_names: Vec<String>,
}

/// Tier-1 replicated per-seat Arena auto-pass priority state.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicAutoPassStatus {
    /// Seat identifier (`0..4`).
    pub seat: SeatId,
    /// Configured auto-pass policy for this seat.
    pub policy: AutoPassPolicy,
    /// Whether this seat auto-passed in the latest APNAP evaluation.
    pub last_auto_passed: bool,
    /// Monotonic stack revision observed during priority evaluation.
    pub stack_revision: u64,
}

/// Tier-1 replicated `StarterDeckProtection` status summary (counts only, never card IDs).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicStarterDeckProtection {
    /// Seat identifier (`0..4`).
    pub seat: SeatId,
    /// Whether the seat owns at least one protected legal starter deck.
    pub starter_protected: bool,
    /// Count of protected soulbound starter cards.
    pub protected_card_count: u32,
    /// Count of protected starter deck identifiers.
    pub protected_deck_count: u32,
}

/// Tier-1 opaque Ante escrow hidden-deal summary (zero participant or asset IDs when hidden).
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicEscrowDealSummary {
    /// Opaque deal identifier.
    pub deal_id: u64,
    /// Enforcement category label (e.g. `"blood_pact"`, `"binding_treaty"`).
    pub enforcement_label: String,
    /// Count of referenced cards + raw gem lots only.
    pub referenced_item_count: u32,
    /// Whether the deal terms have been publicly revealed.
    pub revealed: bool,
}

// ============================================================================
// Tier 2 - Private (`Replicated` + `SeatVisibilityFilter`, default deny-all)
// ============================================================================

/// Tier-2 owner-only full decklist projection gated strictly by `SeatVisibilityFilter`.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateOwnerDecklist {
    /// Owning seat index (`0..4`).
    pub seat: SeatId,
    /// Designated commander names.
    pub commander_names: Vec<String>,
    /// Secret decklist card names (MUST NOT leak under `HostValidationOnly`/`RevealCommandersOnly`).
    pub decklist_card_names: Vec<String>,
    /// Owner-visible validation diagnostics (may name hidden cards).
    pub validation_messages: Vec<String>,
}

/// Tier-2 private Ante escrow hidden-deal terms gated strictly by participant bitmask.
#[derive(Component, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[require(SeatVisibilityFilter)]
pub struct PrivateHiddenDealTerms {
    /// Linked deal identifier.
    pub deal_id: u64,
    /// Sanitized 4-bit participant mask matching the attached `SeatVisibilityFilter`.
    pub participant_mask: u8,
    /// Secret treaty summary text (MUST NOT leak to non-parties or spectators).
    pub summary: String,
    /// Secret promised card IDs.
    pub promised_card_ids: Vec<u64>,
    /// Secret promised raw gem lot IDs.
    pub promised_gem_lot_ids: Vec<u64>,
}

// ============================================================================
// Server-side resources & projection helpers
// ============================================================================

/// Server-side priority auto-pass resource wrapping `ef_commander_lobby::PriorityPassResolver`.
#[derive(Resource, Debug, Clone)]
pub struct ReplicatedAutoPassState {
    /// Authoritative APNAP priority resolver over the 4-player Commander pod.
    pub resolver: PriorityPassResolver,
    /// Entity map binding each seat (`0..4`) to its Tier-1 `PublicAutoPassStatus` entity.
    pub status_entities: BTreeMap<SeatId, Entity>,
}

impl Default for ReplicatedAutoPassState {
    fn default() -> Self {
        let players = [
            seat_to_player_id(SEAT_0),
            seat_to_player_id(SEAT_1),
            seat_to_player_id(SEAT_2),
            seat_to_player_id(SEAT_3),
        ];
        Self {
            resolver: PriorityPassResolver::new(&players),
            status_entities: BTreeMap::new(),
        }
    }
}

/// Parameters describing one seat's authoritative deck for privacy-gated spawning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecklistSyncInput {
    /// Owning seat.
    pub seat: SeatId,
    /// Active lobby disclosure mode.
    pub privacy_mode: DecklistPrivacyMode,
    /// Authoritative host validation outcome.
    pub is_validated_legal: bool,
    /// Count of blocking validation errors.
    pub validation_error_count: u32,
    /// Total active card count.
    pub total_card_count: u32,
    /// Designated commander names.
    pub commander_names: Vec<String>,
    /// Mainboard/sideboard/companion card names.
    pub decklist_card_names: Vec<String>,
    /// Detailed validation diagnostic messages (may reference hidden cards).
    pub validation_messages: Vec<String>,
}

/// Spawns privacy-gated Tier-1 and Tier-2 entities obeying `decklist_projection_mask`.
///
/// - `HostValidationOnly`: spawns ONLY opaque `PublicLobbyDeckPrivacyStatus` (Tier-1) and
///   owner-only `PrivateOwnerDecklist` (Tier-2, `SeatVisibilityFilter::owner_only(seat)`).
/// - `RevealCommandersOnly`: additionally spawns `PublicRevealedCommanders` (Tier-1);
///   hidden decklist cards and diagnostics stay owner-only in Tier-2.
/// - `FullOpenDecklists`: spawns `PublicOpenDecklist` (Tier-1) and owner-only diagnostics
///   in Tier-2 (without leaking hidden cards when non-open).
pub fn spawn_projected_decklist_entities(world: &mut World, input: DecklistSyncInput) -> Entity {
    let redacted = !matches!(input.privacy_mode, DecklistPrivacyMode::FullOpenDecklists);
    let status_entity = world
        .spawn((
            Replicated,
            PublicLobbyDeckPrivacyStatus {
                seat: input.seat,
                privacy_mode: input.privacy_mode,
                is_validated_legal: input.is_validated_legal,
                validation_error_count: input.validation_error_count,
                total_card_count: input.total_card_count,
                decklist_redacted: redacted,
            },
        ))
        .id();

    let non_owner_mask = decklist_projection_mask(input.privacy_mode, false);
    if non_owner_mask.exposes_commanders() && !non_owner_mask.exposes_decklist_cards() {
        world.spawn((
            Replicated,
            PublicRevealedCommanders {
                seat: input.seat,
                commander_names: input.commander_names.clone(),
            },
        ));
    }
    if non_owner_mask.exposes_decklist_cards() {
        world.spawn((
            Replicated,
            PublicOpenDecklist {
                seat: input.seat,
                commander_names: input.commander_names.clone(),
                decklist_card_names: input.decklist_card_names.clone(),
            },
        ));
    }

    // Owner ALWAYS receives their full decklist and validation messages via owner-only Tier-2.
    world.spawn((
        Replicated,
        SeatVisibilityFilter::owner_only(input.seat),
        PrivateOwnerDecklist {
            seat: input.seat,
            commander_names: input.commander_names,
            decklist_card_names: input.decklist_card_names,
            validation_messages: input.validation_messages,
        },
    ));

    status_entity
}

/// Ensures all 4 Tier-1 `PublicAutoPassStatus` entities exist and returns their entity map.
pub fn init_autopass_status_entities(world: &mut World) -> BTreeMap<SeatId, Entity> {
    let mut map = BTreeMap::new();
    let policies: [(SeatId, AutoPassPolicy); 4] = {
        let state = world.resource::<ReplicatedAutoPassState>();
        [
            (
                SEAT_0,
                state
                    .resolver
                    .policy(seat_to_player_id(SEAT_0))
                    .unwrap_or_default(),
            ),
            (
                SEAT_1,
                state
                    .resolver
                    .policy(seat_to_player_id(SEAT_1))
                    .unwrap_or_default(),
            ),
            (
                SEAT_2,
                state
                    .resolver
                    .policy(seat_to_player_id(SEAT_2))
                    .unwrap_or_default(),
            ),
            (
                SEAT_3,
                state
                    .resolver
                    .policy(seat_to_player_id(SEAT_3))
                    .unwrap_or_default(),
            ),
        ]
    };

    for (seat, policy) in policies {
        let entity = world
            .spawn((
                Replicated,
                PublicAutoPassStatus {
                    seat,
                    policy,
                    last_auto_passed: false,
                    stack_revision: 0,
                },
            ))
            .id();
        map.insert(seat, entity);
    }
    world
        .resource_mut::<ReplicatedAutoPassState>()
        .status_entities = map.clone();
    map
}

/// Runs APNAP smart auto-pass priority evaluation and writes updated Tier-1 status components.
pub fn advance_priority_and_sync(
    world: &mut World,
    start_seat: SeatId,
    legal_actions: &BTreeMap<SeatId, SeatLegalActionSummary>,
) -> PriorityResolutionTrace {
    let by_player: BTreeMap<PlayerId, SeatLegalActionSummary> = legal_actions
        .iter()
        .map(|(&seat, &summary)| (seat_to_player_id(seat), summary))
        .collect();

    let (trace, entities, policies) = {
        let mut state = world.resource_mut::<ReplicatedAutoPassState>();
        let trace = state
            .resolver
            .resolve_apnap_cycle(seat_to_player_id(start_seat), &by_player);
        let entities = state.status_entities.clone();
        let policies: BTreeMap<SeatId, AutoPassPolicy> = SeatId::ALL
            .into_iter()
            .map(|s| {
                (
                    s,
                    state
                        .resolver
                        .policy(seat_to_player_id(s))
                        .unwrap_or_default(),
                )
            })
            .collect();
        (trace, entities, policies)
    };

    let mut auto_passed: BTreeMap<SeatId, bool> =
        SeatId::ALL.into_iter().map(|s| (s, false)).collect();
    for decision in &trace.decisions {
        let is_pass = matches!(decision, PriorityDecision::AutoPass { .. });
        if let Ok(idx) = u8::try_from(decision.seat().0)
            && let Ok(seat) = SeatId::new(idx)
        {
            auto_passed.insert(seat, is_pass);
        }
    }

    for seat in SeatId::ALL {
        if let Some(&entity) = entities.get(&seat)
            && let Some(mut status) = world.get_mut::<PublicAutoPassStatus>(entity)
        {
            status.policy = policies.get(&seat).copied().unwrap_or_default();
            status.last_auto_passed = auto_passed.get(&seat).copied().unwrap_or(false);
            status.stack_revision = trace.stack_revision;
        }
    }

    trace
}

/// Spawns a Tier-1 `PublicStarterDeckProtection` component summarizing starter-deck safety.
pub fn spawn_starter_deck_protection_status(
    world: &mut World,
    seat: SeatId,
    protection: &StarterDeckProtection,
) -> Entity {
    let player_id = seat_to_player_id(seat);
    world
        .spawn((
            Replicated,
            PublicStarterDeckProtection {
                seat,
                starter_protected: protection.has_legal_starter_deck(player_id),
                protected_card_count: u32::try_from(protection.protected_card_count())
                    .unwrap_or(u32::MAX),
                protected_deck_count: u32::try_from(protection.protected_deck_count())
                    .unwrap_or(u32::MAX),
            },
        ))
        .id()
}

/// Input describing one Ante escrow hidden deal to replicate with strict participant gating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiddenDealSyncInput {
    /// Linked deal identifier.
    pub deal_id: u64,
    /// Participating seats privy to secret terms (minimum 2 distinct seats).
    pub participants: Vec<SeatId>,
    /// Public enforcement category label.
    pub enforcement_label: String,
    /// Secret deal summary text.
    pub summary: String,
    /// Secret promised card IDs.
    pub promised_card_ids: Vec<u64>,
    /// Secret promised raw gem lot IDs.
    pub promised_gem_lot_ids: Vec<u64>,
    /// Once `true`, terms may be broadcast publicly to the pod.
    pub revealed: bool,
}

/// Spawns an opaque Tier-1 summary plus strictly participant-gated Tier-2 deal terms.
///
/// Unrevealed deals are rejected if fewer than 2 distinct participating seats are provided.
pub fn spawn_hidden_deal_redacted(
    world: &mut World,
    input: HiddenDealSyncInput,
) -> Result<(Entity, Entity), SyncError> {
    let filter = if input.revealed {
        SeatVisibilityFilter::from_raw_mask(0b1111)
    } else {
        SeatVisibilityFilter::alliance(&input.participants)?
    };
    let referenced_item_count = u32::try_from(
        input
            .promised_card_ids
            .len()
            .saturating_add(input.promised_gem_lot_ids.len()),
    )
    .unwrap_or(u32::MAX);

    let summary_entity = world
        .spawn((
            Replicated,
            PublicEscrowDealSummary {
                deal_id: input.deal_id,
                enforcement_label: input.enforcement_label,
                referenced_item_count,
                revealed: input.revealed,
            },
        ))
        .id();

    let terms_entity = world
        .spawn((
            Replicated,
            filter,
            PrivateHiddenDealTerms {
                deal_id: input.deal_id,
                participant_mask: filter.raw_mask(),
                summary: input.summary,
                promised_card_ids: input.promised_card_ids,
                promised_gem_lot_ids: input.promised_gem_lot_ids,
            },
        ))
        .id();

    Ok((summary_entity, terms_entity))
}

// ============================================================================
// Replication protocol plugins & headless builders
// ============================================================================

/// Shared replication protocol extension for decklist privacy, auto-pass, and Ante escrow.
pub struct PrivacyAutoPassAnteProtocolPlugin;

impl Plugin for PrivacyAutoPassAnteProtocolPlugin {
    fn build(&self, app: &mut App) {
        // Tier 1 - Public.
        app.replicate::<PublicLobbyDeckPrivacyStatus>()
            .replicate::<PublicRevealedCommanders>()
            .replicate::<PublicOpenDecklist>()
            .replicate::<PublicAutoPassStatus>()
            .replicate::<PublicStarterDeckProtection>()
            .replicate::<PublicEscrowDealSummary>();

        // Tier 2 - Private (`VisibilityFilter` strictly required).
        app.replicate_filtered::<PrivateOwnerDecklist, With<SeatVisibilityFilter>>()
            .replicate_filtered::<PrivateHiddenDealTerms, With<SeatVisibilityFilter>>();
    }
}

/// Server-side plugin combining base Commander sync with privacy, auto-pass, and Ante escrow.
pub struct PrivacyAutoPassAnteSyncPlugin;

impl Plugin for PrivacyAutoPassAnteSyncPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            CommanderRepliconSyncPlugin,
            PrivacyAutoPassAnteProtocolPlugin,
        ))
        .init_resource::<ReplicatedAutoPassState>();
    }
}

/// Builds a headless Bevy `0.20.1` + `bevy_replicon 0.45.11` server app with privacy,
/// auto-pass, and Ante escrow replication enabled.
pub fn build_privacy_sync_server_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        PrivacyAutoPassAnteSyncPlugin,
    ));
    app.finish();
    app
}

/// Builds a headless client app matching [`build_privacy_sync_server_app`]'s protocol hash.
pub fn build_privacy_sync_client_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        RepliconPlugins.set(ServerPlugin::new(PostUpdate)),
        crate::plugin::CommanderRepliconProtocolPlugin,
        PrivacyAutoPassAnteProtocolPlugin,
    ));
    app.finish();
    app
}

// ============================================================================
// Pure formal model helpers & zero-escape Kani proof harnesses
// ============================================================================

/// Exhaustive model check for decklist wire privacy (zero leaks on non-open modes).
#[must_use]
pub const fn model_decklist_wire_projection_holds(
    mode: DecklistPrivacyMode,
    owner_seat: u8,
    viewer_seat: Option<u8>,
) -> bool {
    let exposed = can_wire_expose_decklist_card(mode, owner_seat, viewer_seat);
    let is_owner = match viewer_seat {
        Some(v) => v == owner_seat,
        None => false,
    };
    match mode {
        DecklistPrivacyMode::HostValidationOnly | DecklistPrivacyMode::RevealCommandersOnly => {
            exposed == is_owner
        }
        DecklistPrivacyMode::FullOpenDecklists => exposed,
    }
}

/// Exhaustive model check for hidden-deal wire privacy (zero leaks to non-parties).
#[must_use]
pub const fn model_hidden_deal_wire_projection_holds(
    participant_mask: u8,
    revealed: bool,
    viewer_seat: Option<u8>,
) -> bool {
    let exposed = can_wire_expose_deal_terms(participant_mask, revealed, viewer_seat);
    if revealed {
        return exposed;
    }
    let sanitized = participant_mask & ((1_u8 << COMMANDER_SEAT_COUNT) - 1);
    match viewer_seat {
        Some(idx) if idx < COMMANDER_SEAT_COUNT => exposed == ((sanitized & (1_u8 << idx)) != 0),
        _ => !exposed,
    }
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Zero-escape proof: hidden decklist cards never leak to non-owners or spectators.
    #[kani::proof]
    fn proof_decklist_wire_projection_never_leaks_hidden_cards() {
        let mode_sel: u8 = kani::any();
        let mode = match mode_sel % 3 {
            0 => DecklistPrivacyMode::HostValidationOnly,
            1 => DecklistPrivacyMode::RevealCommandersOnly,
            _ => DecklistPrivacyMode::FullOpenDecklists,
        };
        let owner_seat: u8 = kani::any::<u8>() % (COMMANDER_SEAT_COUNT as u8);
        let viewer_raw: u8 = kani::any::<u8>() % 5;
        let viewer_seat = if viewer_raw < (COMMANDER_SEAT_COUNT as u8) {
            Some(viewer_raw)
        } else {
            None
        };
        assert!(model_decklist_wire_projection_holds(
            mode,
            owner_seat,
            viewer_seat
        ));
    }

    /// Zero-escape proof: unrevealed Ante escrow deals never leak to non-parties or spectators.
    #[kani::proof]
    fn proof_hidden_deal_wire_projection_never_leaks_to_non_parties() {
        let participant_mask: u8 = kani::any();
        let revealed: bool = kani::any();
        let viewer_raw: u8 = kani::any::<u8>() % 6;
        let viewer_seat = if viewer_raw < (COMMANDER_SEAT_COUNT as u8) {
            Some(viewer_raw)
        } else {
            None
        };
        assert!(model_hidden_deal_wire_projection_holds(
            participant_mask,
            revealed,
            viewer_seat
        ));
    }
}
