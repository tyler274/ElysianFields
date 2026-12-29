//! Headless Bevy `0.20.1` bridge uniting zero-restart live settings (DLSS 5 /
//! Solari mode, VRAM budget MiB, ray-traced audio toggle, decklist visibility)
//! with MTG Arena smart auto-pass priority gating.
//!
//! Reuses `ef_mtg_deckbuilder::DecklistVisibility` (zero duplicate enum) and
//! `ef_arena_deckbuilder_ui::fnv1a_64` (zero local FNV-1a helpers).
//! Pure ASCII, `#![forbid(unsafe_code)]`, `wasm32`-clean, zero `Cargo.toml` edits.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use crate::plugin::ArenaGuiSessionResource;
use ef_arena_deckbuilder_ui::fnv1a_64;
use ef_mtg_deckbuilder::DecklistVisibility;

/// Minimum allowed live VRAM budget in MiB.
pub const G126_MIN_VRAM_BUDGET_MIB: u32 = 512;
/// Maximum allowed live VRAM budget in MiB.
pub const G126_MAX_VRAM_BUDGET_MIB: u32 = 32_768;
/// Default desktop live VRAM budget in MiB.
pub const G126_DEFAULT_VRAM_BUDGET_MIB: u32 = 8_192;
/// Hard upper bound on tracked seat snapshots in G126 live settings state.
pub const G126_MAX_SEAT_SNAPSHOTS: usize = 64;

/// Zero-restart graphics pipeline mode selectable live from settings.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum G126GraphicsPipelineMode {
    /// Clean-room DLSS 5 / Solari neural path-tracing mode (when supported).
    Dlss5NeuralSolari,
    /// Standard deferred PBR fallback mode.
    #[default]
    DeferredPbr,
    /// Browser WebGPU-compatible rendering profile.
    WebGpuCompatible,
}

impl G126GraphicsPipelineMode {
    /// Stable lowercase identifier for telemetry and digests.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Dlss5NeuralSolari => "dlss5_neural_solari",
            Self::DeferredPbr => "deferred_pbr",
            Self::WebGpuCompatible => "webgpu_compatible",
        }
    }
}

/// Toggle flags for ray-traced audio and MTG Arena auto-pass priority gating.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct G126LiveSettingsFlags {
    /// Enables ray-traced 3D acoustics and binaural HRTF processing.
    pub raytraced_audio_enabled: bool,
    /// Enables smart auto-pass when the active seat has zero legal actions.
    pub autopass_enabled: bool,
    /// Full-control override preventing automatic priority passes.
    pub full_control_hold: bool,
}

impl Default for G126LiveSettingsFlags {
    fn default() -> Self {
        Self {
            raytraced_audio_enabled: true,
            autopass_enabled: true,
            full_control_hold: false,
        }
    }
}

/// Per-seat priority snapshot evaluated by [`evaluate_arena_autopass`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPassSeatSnapshot {
    /// Seat index (`0..4` for Commander pods).
    pub seat_id: u8,
    /// True only when this seat currently holds priority.
    pub is_priority_holder: bool,
    /// Count of legal actions available to this seat right now.
    pub legal_action_count: u32,
    /// True when a stack interrupt pauses auto-pass for responsiveness.
    pub has_stack_interrupt: bool,
}

/// Deterministic outcome of evaluating MTG Arena smart auto-pass for one seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPassDecision {
    /// Priority passes automatically (active seat, enabled, zero legal actions, no interrupt).
    AutoPassPriority,
    /// Held because this seat is not the active priority seat.
    HoldNotPrioritySeat,
    /// Held because auto-pass is disabled in live settings.
    HoldDisabled,
    /// Held because full-control override is active.
    HoldFullControl,
    /// Held because a stack interrupt occurred.
    HoldStackInterrupt,
    /// Held because this seat has one or more legal actions remaining.
    HoldHasLegalActions,
}

/// Pure formatter for the live Auto-Pass indicator badge on `LiveTabletop`.
///
/// Full Control takes strict precedence over Auto-Pass so the toolbar never
/// displays contradictory `Auto-Pass: ON` and `Full Control` states.
#[must_use]
pub const fn format_autopass_hud_badge(autopass_enabled: bool, full_control: bool) -> &'static str {
    if full_control {
        "Full Control / Manual"
    } else if autopass_enabled {
        "Auto-Pass: ON"
    } else {
        "Auto-Pass: OFF"
    }
}

/// Evaluates MTG Arena smart auto-pass strictly for one seat.
///
/// Auto-passes ONLY when `snapshot.seat_id == active_priority_seat`,
/// `snapshot.is_priority_holder`, `flags.autopass_enabled`,
/// `!flags.full_control_hold`, `!snapshot.has_stack_interrupt`, and
/// `snapshot.legal_action_count == 0`. Never auto-passes opponents or seats
/// with legal actions.
#[must_use]
pub const fn evaluate_arena_autopass(
    flags: G126LiveSettingsFlags,
    active_priority_seat: u8,
    snapshot: AutoPassSeatSnapshot,
) -> AutoPassDecision {
    if snapshot.seat_id != active_priority_seat || !snapshot.is_priority_holder {
        return AutoPassDecision::HoldNotPrioritySeat;
    }
    if !flags.autopass_enabled {
        return AutoPassDecision::HoldDisabled;
    }
    if flags.full_control_hold {
        return AutoPassDecision::HoldFullControl;
    }
    if snapshot.has_stack_interrupt {
        return AutoPassDecision::HoldStackInterrupt;
    }
    if snapshot.legal_action_count > 0 {
        return AutoPassDecision::HoldHasLegalActions;
    }
    AutoPassDecision::AutoPassPriority
}

/// Ordered system sets executed by [`G126LiveSettingsAutopassBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G126LiveSettingsAutopassSystems {
    /// Applies live zero-restart settings messages.
    ApplySettings,
    /// Evaluates per-seat auto-pass decisions, mirrors `reduced_motion`, and digests.
    EvaluateAutopassAndDigest,
}

/// Bevy `0.20.1` `Message` applying zero-restart live settings and priority snapshots.
#[derive(Message, Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateG126LiveSettingsCommand {
    /// Optional graphics pipeline mode switch.
    pub graphics_mode: Option<G126GraphicsPipelineMode>,
    /// Optional VRAM budget in MiB (clamped to `512..=32_768`).
    pub vram_budget_mib: Option<u32>,
    /// Optional ray-traced audio toggle.
    pub raytraced_audio_enabled: Option<bool>,
    /// Optional Rule-0 decklist visibility toggle reusing `ef_mtg_deckbuilder::DecklistVisibility`.
    pub decklist_visibility: Option<DecklistVisibility>,
    /// Optional MTG Arena smart auto-pass toggle.
    pub autopass_enabled: Option<bool>,
    /// Optional full-control hold toggle.
    pub full_control_hold: Option<bool>,
    /// Optional active priority holder seat index.
    pub active_priority_seat: Option<u8>,
    /// Optional updated seat priority snapshots.
    pub seat_snapshots: Option<Vec<AutoPassSeatSnapshot>>,
}

/// Consolidated Bevy ECS resource for G126 live settings and smart auto-pass gating.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G126LiveSettingsAutopassState {
    /// Active zero-restart graphics pipeline mode.
    pub graphics_mode: G126GraphicsPipelineMode,
    /// Clamped live VRAM budget (MiB).
    pub vram_budget_mib: u32,
    /// Active Rule-0 decklist visibility reusing canonical `ef_mtg_deckbuilder::DecklistVisibility`.
    pub decklist_visibility: DecklistVisibility,
    /// Audio and auto-pass live flags.
    pub flags: G126LiveSettingsFlags,
    /// Active priority holder seat index (`0..4`).
    pub active_priority_seat: u8,
    /// Current per-seat snapshots evaluated each tick.
    pub seat_snapshots: Vec<AutoPassSeatSnapshot>,
    /// Latest per-seat auto-pass decisions parallel to `seat_snapshots`.
    pub seat_decisions: Vec<AutoPassDecision>,
    /// Mirrored `reduced_motion` flag from `G115UnifiedGuiState`.
    pub reduced_motion: bool,
    /// Count of restarts required for live changes (strictly `0`).
    pub restarts_required: u32,
    /// Total completed bridge update ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit snapshot digest reusing `ef_arena_deckbuilder_ui::fnv1a_64`.
    pub snapshot_digest: u64,
}

impl Default for G126LiveSettingsAutopassState {
    fn default() -> Self {
        let mut state = Self {
            graphics_mode: G126GraphicsPipelineMode::DeferredPbr,
            vram_budget_mib: G126_DEFAULT_VRAM_BUDGET_MIB,
            decklist_visibility: DecklistVisibility::Closed,
            flags: G126LiveSettingsFlags::default(),
            active_priority_seat: 0,
            seat_snapshots: Vec::new(),
            seat_decisions: Vec::new(),
            reduced_motion: false,
            restarts_required: 0,
            tick_count: 0,
            snapshot_digest: 0,
        };
        state.evaluate_all_seats();
        let _ = state.recompute_digest();
        state
    }
}

impl G126LiveSettingsAutopassState {
    /// Applies a single live settings command with zero restarts.
    pub fn apply_command(&mut self, cmd: &UpdateG126LiveSettingsCommand) {
        if let Some(mode) = cmd.graphics_mode {
            self.graphics_mode = mode;
        }
        if let Some(vram) = cmd.vram_budget_mib {
            self.vram_budget_mib = vram.clamp(G126_MIN_VRAM_BUDGET_MIB, G126_MAX_VRAM_BUDGET_MIB);
        }
        if let Some(rt_audio) = cmd.raytraced_audio_enabled {
            self.flags.raytraced_audio_enabled = rt_audio;
        }
        if let Some(vis) = cmd.decklist_visibility {
            self.decklist_visibility = vis;
        }
        if let Some(autopass) = cmd.autopass_enabled {
            self.flags.autopass_enabled = autopass;
        }
        if let Some(hold) = cmd.full_control_hold {
            self.flags.full_control_hold = hold;
        }
        if let Some(seat) = cmd.active_priority_seat {
            self.active_priority_seat = seat;
        }
        if let Some(ref snaps) = cmd.seat_snapshots {
            self.seat_snapshots = snaps
                .iter()
                .take(G126_MAX_SEAT_SNAPSHOTS)
                .copied()
                .collect();
        }
        self.restarts_required = 0;
        self.evaluate_all_seats();
    }

    /// Re-evaluates smart auto-pass decisions across every tracked seat snapshot.
    pub fn evaluate_all_seats(&mut self) {
        if self.seat_snapshots.len() > G126_MAX_SEAT_SNAPSHOTS {
            self.seat_snapshots.truncate(G126_MAX_SEAT_SNAPSHOTS);
        }
        self.seat_decisions = self
            .seat_snapshots
            .iter()
            .copied()
            .map(|snap| evaluate_arena_autopass(self.flags, self.active_priority_seat, snap))
            .collect();
    }

    /// Computes and stores a deterministic FNV-1a 64-bit snapshot digest reusing
    /// `ef_arena_deckbuilder_ui::fnv1a_64` (`ef_core::digest::fnv1a_64`).
    pub fn recompute_digest(&mut self) -> u64 {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(self.graphics_mode.slug().as_bytes());
        buf.extend_from_slice(&self.vram_budget_mib.to_le_bytes());
        buf.push(match self.decklist_visibility {
            DecklistVisibility::Closed => 0,
            DecklistVisibility::Open => 1,
        });
        buf.push(u8::from(self.flags.raytraced_audio_enabled));
        buf.push(u8::from(self.flags.autopass_enabled));
        buf.push(u8::from(self.flags.full_control_hold));
        buf.push(self.active_priority_seat);
        buf.push(u8::from(self.reduced_motion));
        buf.extend_from_slice(&self.restarts_required.to_le_bytes());
        for decision in self.seat_decisions.iter().take(G126_MAX_SEAT_SNAPSHOTS) {
            buf.push(match decision {
                AutoPassDecision::AutoPassPriority => 0,
                AutoPassDecision::HoldNotPrioritySeat => 1,
                AutoPassDecision::HoldDisabled => 2,
                AutoPassDecision::HoldFullControl => 3,
                AutoPassDecision::HoldStackInterrupt => 4,
                AutoPassDecision::HoldHasLegalActions => 5,
            });
        }
        let digest = fnv1a_64(&buf);
        self.snapshot_digest = digest;
        digest
    }
}

/// Idempotent Bevy `0.20.1` plugin mounting G126 live settings and smart auto-pass gating.
#[derive(Debug, Clone, Copy, Default)]
pub struct G126LiveSettingsAutopassBridgePlugin;

impl Plugin for G126LiveSettingsAutopassBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<G126LiveSettingsAutopassState>()
        {
            app.init_resource::<G126LiveSettingsAutopassState>();
        }
        app.add_message::<UpdateG126LiveSettingsCommand>()
            .configure_sets(
                Update,
                (
                    G126LiveSettingsAutopassSystems::ApplySettings,
                    G126LiveSettingsAutopassSystems::EvaluateAutopassAndDigest,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                apply_g126_live_settings_commands_system
                    .in_set(G126LiveSettingsAutopassSystems::ApplySettings),
            )
            .add_systems(
                Update,
                evaluate_g126_autopass_and_digest_system
                    .in_set(G126LiveSettingsAutopassSystems::EvaluateAutopassAndDigest),
            );
    }
}

/// Consumes live [`UpdateG126LiveSettingsCommand`] messages without restarting.
///
/// When `autopass_enabled` or `full_control_hold` changes and an
/// [`ArenaGuiSessionResource`] is mounted, bumps `ui_revision` so the live
/// tabletop badge refreshes on the next frame.
pub fn apply_g126_live_settings_commands_system(
    mut messages: MessageReader<UpdateG126LiveSettingsCommand>,
    mut state: ResMut<G126LiveSettingsAutopassState>,
    mut session: Option<ResMut<ArenaGuiSessionResource>>,
) {
    let prev_ap = state.flags.autopass_enabled;
    let prev_fc = state.flags.full_control_hold;
    for msg in messages.read() {
        state.apply_command(msg);
    }
    if (state.flags.autopass_enabled != prev_ap || state.flags.full_control_hold != prev_fc)
        && let Some(ref mut sess) = session
    {
        sess.ui_revision = sess.ui_revision.saturating_add(1);
    }
}

/// Mirrors `reduced_motion`, re-evaluates seat auto-pass decisions, digests, and bumps tick.
pub fn evaluate_g126_autopass_and_digest_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    mut state: ResMut<G126LiveSettingsAutopassState>,
) {
    if let Some(g115) = unified {
        state.reduced_motion = g115.last_reduced_motion;
    }
    state.restarts_required = 0;
    state.evaluate_all_seats();
    let _ = state.recompute_digest();
    state.tick_count = state.tick_count.wrapping_add(1);
}
