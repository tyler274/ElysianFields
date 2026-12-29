//! Bevy `0.20.1` ECS bridge wiring the G122-G123 tabletop UX modules into `ArenaBevyGuiPlugin`:
//! - `ef_tabletop_hand_layout::arena_fan_polish` (curved Bezier hand fan, halos, auto-pass dim)
//! - `ef_stack_trigger_ux::lifo_chain_and_apnap_reorder` (LIFO chain layout, APNAP trigger reorder, interrupt banner)
//! - `ef_mana_autotapper_ux::commander_autotap_solver` (Commander autotap preview with hold-up reservations)
//! - `ef_turn_phase_cinema_ux::phase_stops_and_fast_forward` (phase-rail stops, fast-forward timeline, reduced-motion caps)
//! - `ef_live_match_spectator_hud::commander_fow_and_ticker` (4-seat anti-snipe FoW delay buffer & spoiler-safe ticker)

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use ef_live_match_spectator_hud::commander_fow_and_ticker::{
    COMMANDER_SEAT_COUNT, CommanderFowConfig, CommanderSeatSnapshot, CommanderSpectatorDelayBuffer,
    NarratorTickerLine, ProjectedCommanderFrame, build_spoiler_safe_ticker_line,
};
use ef_mana_autotapper_ux::commander_autotap_solver::{
    CommanderAutotapPlan, CommanderAutotapRequest, solve_commander_autotap,
};
use ef_stack_trigger_ux::lifo_chain_and_apnap_reorder::{
    ApnapReorderError, ApnapReorderResult, AutoPassInterruptBanner, StackChainLayout,
    StackChainNode, StackLayoutParams, build_lifo_chain_layout, group_triggers_apnap,
    reorder_seat_trigger,
};
use ef_stack_trigger_ux::{PendingTrigger, SeatId};
use ef_tabletop_hand_layout::arena_fan_polish::{
    ArenaFanCardInput, ArenaFanLayout, FanArcConfig, compute_arena_fan_layout,
};
use ef_turn_phase_cinema_ux::phase_stops_and_fast_forward::{
    ArenaStopStep, FastForwardTimeline, KineticTransitionStyle, PhaseStopMask,
    StepEvaluationContext, TransitionMotionPrefs, plan_fast_forward_timeline,
};

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;

/// Ordered system sets executed by [`G124TabletopUxBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G124TabletopUxSystems {
    /// Refreshes curved hand-fan layout, LIFO stack chain, and auto-pass interrupt banner.
    SyncHandAndStack,
    /// Updates phase-stop fast-forward timeline and Commander autotap preview.
    SyncPhaseAndMana,
    /// Refreshes anti-snipe spectator FoW projection and deterministic bridge digest.
    SyncSpectatorAndDigest,
}

/// Consolidated Bevy ECS resource uniting all five G122-G123 tabletop UX modules.
#[derive(Resource, Debug, Clone)]
pub struct G124TabletopUxBridgeState {
    /// Active hand-fan arc configuration.
    pub fan_config: FanArcConfig,
    /// Input hand cards for curved Bezier layout evaluation.
    pub hand_cards: Vec<ArenaFanCardInput>,
    /// Currently hovered card slot index inside the fan.
    pub hovered_hand_index: Option<usize>,
    /// Whether auto-pass dimming is active on the hand fan.
    pub auto_pass_active: bool,
    /// Whether a stack interrupt temporarily overrides dimming.
    pub interrupt_override: bool,
    /// Most recently computed curved hand-fan layout.
    pub fan_layout: ArenaFanLayout,
    /// Stack layout parameters for the right-hand LIFO rail.
    pub stack_params: StackLayoutParams,
    /// Active stack chain entries (bottom-to-top insertion order).
    pub stack_nodes: Vec<StackChainNode>,
    /// Most recently computed LIFO stack chain layout.
    pub stack_layout: StackChainLayout,
    /// Interrupt banner rendered when a stack item interrupts auto-pass.
    pub interrupt_banner: AutoPassInterruptBanner,
    /// Active phase-rail stop step cursor.
    pub current_step: ArenaStopStep,
    /// Evaluation context driving fast-forward skipping and stops.
    pub step_context: StepEvaluationContext,
    /// Preferred kinetic phase transition style.
    pub transition_style: KineticTransitionStyle,
    /// Motion accessibility preferences (synced with `G115UnifiedGuiState::last_reduced_motion`).
    pub motion_prefs: TransitionMotionPrefs,
    /// Most recently planned fast-forward timeline.
    pub fast_forward_timeline: FastForwardTimeline,
    /// Most recently computed Commander autotap payment preview.
    pub last_autotap_plan: Option<CommanderAutotapPlan>,
    /// Anti-snipe delayed 4-seat spectator Fog-of-War buffer.
    pub spectator_buffer: CommanderSpectatorDelayBuffer,
    /// Latest publicly visible projected frame from `spectator_buffer`.
    pub latest_visible_frame: Option<ProjectedCommanderFrame>,
    /// Latest spoiler-safe narrator ticker line.
    pub latest_ticker_line: Option<NarratorTickerLine>,
    /// Dirty flag triggering recomputation on the next update tick.
    pub dirty: bool,
    /// Total completed bridge ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit snapshot digest across all five UX modules.
    pub snapshot_digest: u64,
}

impl Default for G124TabletopUxBridgeState {
    fn default() -> Self {
        let fan_config = FanArcConfig::default();
        let fan_layout = compute_arena_fan_layout(&[], fan_config, None, false, false);
        let stack_params = StackLayoutParams::default();
        let stack_layout = build_lifo_chain_layout(&[], stack_params);
        let step_context = StepEvaluationContext {
            stop_mask: PhaseStopMask::default(),
            legal_action_mask: PhaseStopMask::default(),
            stack_interrupt_mask: PhaseStopMask::default(),
            hold_full_control: false,
        };
        let motion_prefs = TransitionMotionPrefs {
            reduced_motion: false,
            skip_transitions_0ms: false,
        };
        let fast_forward_timeline = plan_fast_forward_timeline(
            ArenaStopStep::Upkeep,
            step_context,
            KineticTransitionStyle::PersonaSlashDiagonal,
            motion_prefs,
        );
        Self {
            fan_config,
            hand_cards: Vec::new(),
            hovered_hand_index: None,
            auto_pass_active: false,
            interrupt_override: false,
            fan_layout,
            stack_params,
            stack_nodes: Vec::new(),
            stack_layout,
            interrupt_banner: AutoPassInterruptBanner::default(),
            current_step: ArenaStopStep::Upkeep,
            step_context,
            transition_style: KineticTransitionStyle::PersonaSlashDiagonal,
            motion_prefs,
            fast_forward_timeline,
            last_autotap_plan: None,
            spectator_buffer: CommanderSpectatorDelayBuffer::new(CommanderFowConfig::default()),
            latest_visible_frame: None,
            latest_ticker_line: None,
            dirty: true,
            tick_count: 0,
            snapshot_digest: FNV_OFFSET_BASIS,
        }
    }
}

impl G124TabletopUxBridgeState {
    /// Clears all match-scoped state for a fresh match while preserving user
    /// layout, transition, stop-mask, and motion accessibility preferences.
    pub fn reset_for_new_match(&mut self) {
        self.hand_cards.clear();
        self.hovered_hand_index = None;
        self.auto_pass_active = false;
        self.interrupt_override = false;
        self.fan_layout = compute_arena_fan_layout(&[], self.fan_config, None, false, false);
        self.stack_nodes.clear();
        self.stack_layout = build_lifo_chain_layout(&[], self.stack_params);
        self.interrupt_banner = AutoPassInterruptBanner::default();
        self.current_step = ArenaStopStep::Upkeep;
        self.fast_forward_timeline = plan_fast_forward_timeline(
            self.current_step,
            self.step_context,
            self.transition_style,
            self.motion_prefs,
        );
        self.last_autotap_plan = None;
        self.spectator_buffer = CommanderSpectatorDelayBuffer::new(CommanderFowConfig::default());
        self.latest_visible_frame = None;
        self.latest_ticker_line = None;
        self.dirty = true;
        self.tick_count = 0;
        self.snapshot_digest = FNV_OFFSET_BASIS;
    }

    /// Replaces the hand-fan card list and marks the layout dirty.
    pub fn set_hand_cards(&mut self, cards: Vec<ArenaFanCardInput>, hovered_index: Option<usize>) {
        self.hand_cards = cards;
        self.hovered_hand_index = hovered_index;
        self.dirty = true;
    }

    /// Replaces the stack chain nodes and marks the LIFO layout dirty.
    pub fn set_stack_nodes(&mut self, nodes: Vec<StackChainNode>) {
        self.stack_nodes = nodes;
        self.dirty = true;
    }

    /// Groups simultaneous triggers in 4-seat APNAP order and reorders one seat's entry.
    pub fn reorder_apnap_trigger(
        &self,
        triggers: &[PendingTrigger],
        active_seat: SeatId,
        seat_count: u8,
        seat: SeatId,
        from_idx: usize,
        to_idx: usize,
    ) -> Result<ApnapReorderResult, ApnapReorderError> {
        let groups = group_triggers_apnap(triggers, active_seat, seat_count);
        reorder_seat_trigger(&groups, seat, from_idx, to_idx)
    }

    /// Runs the Commander autotap solver and caches the ranked payment preview.
    pub fn evaluate_autotap(&mut self, request: &CommanderAutotapRequest) -> CommanderAutotapPlan {
        let plan = solve_commander_autotap(request);
        self.last_autotap_plan = Some(plan.clone());
        self.dirty = true;
        plan
    }

    /// Ingests an authoritative 4-seat frame into the anti-snipe spectator delay buffer.
    pub fn ingest_spectator_frame(
        &mut self,
        tick: u64,
        turn: u32,
        active_seat_id: u8,
        seats: [CommanderSeatSnapshot; COMMANDER_SEAT_COUNT],
        event_headline: Option<String>,
    ) -> [u16; COMMANDER_SEAT_COUNT] {
        let probs =
            self.spectator_buffer
                .ingest_frame(tick, turn, active_seat_id, seats, event_headline);
        self.dirty = true;
        probs
    }

    /// Builds and stores a spoiler-safe narrator ticker line.
    pub fn emit_ticker_line(
        &mut self,
        tick: u64,
        turn: u32,
        actor_name: &str,
        headline: &str,
        swing_bps: i32,
        spoiler_book_index: u8,
    ) -> NarratorTickerLine {
        let line = build_spoiler_safe_ticker_line(
            tick,
            turn,
            actor_name,
            headline,
            swing_bps,
            spoiler_book_index,
        );
        self.latest_ticker_line = Some(line.clone());
        self.dirty = true;
        line
    }

    /// Recomputes hand fan, LIFO stack layout, fast-forward timeline, spectator projection, and digest.
    pub fn recompute_digest(&mut self) -> u64 {
        let mut h = FNV_OFFSET_BASIS;
        mix_u64(&mut h, self.fan_layout.slots.len() as u64);
        for slot in &self.fan_layout.slots {
            mix_u64(&mut h, slot.card_id);
            mix_u64(&mut h, u64::from(slot.dim_bps));
            mix_u64(&mut h, slot.position.x_bps as u64);
            mix_u64(&mut h, slot.position.y_bps as u64);
        }
        mix_u64(&mut h, self.stack_layout.cards.len() as u64);
        for card in &self.stack_layout.cards {
            mix_u64(&mut h, card.resolves_order as u64);
            mix_u64(&mut h, u64::from(card.y_bps));
        }
        mix_u64(
            &mut h,
            self.fast_forward_timeline.skipped_steps.len() as u64,
        );
        mix_u64(
            &mut h,
            u64::from(self.fast_forward_timeline.total_transition_ms),
        );
        if let Some(ref plan) = self.last_autotap_plan {
            mix_u64(&mut h, plan.primary.assigned_taps.len() as u64);
            mix_u64(&mut h, plan.digest_fnv1a64);
        }
        mix_u64(&mut h, self.spectator_buffer.digest_fnv1a64());
        if let Some(ref line) = self.latest_ticker_line {
            mix_u64(&mut h, line.tick);
            for b in line.text.as_bytes() {
                h ^= u64::from(*b);
                h = h.wrapping_mul(FNV_PRIME);
            }
        }
        self.snapshot_digest = h;
        self.dirty = false;
        h
    }
}

/// Pure serializable summary snapshot exported for telemetry and QA assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G124BridgeSummarySnapshot {
    pub fan_card_count: usize,
    pub stack_card_count: usize,
    pub skipped_phase_count: usize,
    pub reduced_motion: bool,
    pub has_autotap_plan: bool,
    pub has_visible_spectator_frame: bool,
    pub snapshot_digest: u64,
}

impl G124TabletopUxBridgeState {
    /// Returns a compact summary snapshot of the live bridge state.
    #[must_use]
    pub fn summary(&self) -> G124BridgeSummarySnapshot {
        G124BridgeSummarySnapshot {
            fan_card_count: self.fan_layout.slots.len(),
            stack_card_count: self.stack_layout.cards.len(),
            skipped_phase_count: self.fast_forward_timeline.skipped_steps.len(),
            reduced_motion: self.motion_prefs.reduced_motion,
            has_autotap_plan: self.last_autotap_plan.is_some(),
            has_visible_spectator_frame: self.latest_visible_frame.is_some(),
            snapshot_digest: self.snapshot_digest,
        }
    }
}

/// Idempotent Bevy `0.20.1` plugin wiring all five G122-G123 tabletop UX modules into `Update`.
#[derive(Debug, Clone, Copy, Default)]
pub struct G124TabletopUxBridgePlugin;

impl Plugin for G124TabletopUxBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<G124TabletopUxBridgeState>() {
            app.init_resource::<G124TabletopUxBridgeState>();
        }

        app.configure_sets(
            Update,
            (
                G124TabletopUxSystems::SyncHandAndStack,
                G124TabletopUxSystems::SyncPhaseAndMana,
                G124TabletopUxSystems::SyncSpectatorAndDigest,
            )
                .chain(),
        )
        .add_systems(
            Update,
            sync_g124_hand_and_stack_system.in_set(G124TabletopUxSystems::SyncHandAndStack),
        )
        .add_systems(
            Update,
            sync_g124_phase_and_mana_system.in_set(G124TabletopUxSystems::SyncPhaseAndMana),
        )
        .add_systems(
            Update,
            sync_g124_spectator_and_digest_system
                .in_set(G124TabletopUxSystems::SyncSpectatorAndDigest),
        );
    }
}

/// Recomputes curved Bezier hand-fan slots, LIFO stack layout, and auto-pass interrupt banner.
pub fn sync_g124_hand_and_stack_system(mut state: ResMut<G124TabletopUxBridgeState>) {
    if !state.dirty {
        return;
    }
    state.fan_layout = compute_arena_fan_layout(
        &state.hand_cards,
        state.fan_config,
        state.hovered_hand_index,
        state.auto_pass_active,
        state.interrupt_override,
    );
    state.stack_layout = build_lifo_chain_layout(&state.stack_nodes, state.stack_params);
    let mut banner = AutoPassInterruptBanner::default();
    if state.auto_pass_active
        && let Some(top) = state.stack_nodes.last()
    {
        banner.on_new_stack_item(top.item_id, top.source_name.clone(), true, true);
    }
    state.interrupt_banner = banner;
}

/// Synchronizes `reduced_motion` from `G115UnifiedGuiState` (if mounted) and refreshes phase timeline.
pub fn sync_g124_phase_and_mana_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    mut state: ResMut<G124TabletopUxBridgeState>,
) {
    if let Some(g115) = unified
        && state.motion_prefs.reduced_motion != g115.last_reduced_motion
    {
        state.motion_prefs.reduced_motion = g115.last_reduced_motion;
        state.dirty = true;
    }
    if !state.dirty {
        return;
    }
    state.fast_forward_timeline = plan_fast_forward_timeline(
        state.current_step,
        state.step_context,
        state.transition_style,
        state.motion_prefs,
    );
}

/// Refreshes delayed spectator Fog-of-War projection, computes deterministic digest, and bumps tick.
pub fn sync_g124_spectator_and_digest_system(mut state: ResMut<G124TabletopUxBridgeState>) {
    if state.dirty {
        state.latest_visible_frame = state.spectator_buffer.latest_visible_frame();
        let _ = state.recompute_digest();
    }
    state.tick_count = state.tick_count.wrapping_add(1);
}

#[inline]
fn mix_u64(h: &mut u64, v: u64) {
    for b in v.to_le_bytes() {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(FNV_PRIME);
    }
}
