//! Bevy `0.20.1` zero-restart GUI bridge exposing clean-room DLSS 5 / Neural
//! Frontier live controls inside `ArenaBevyGuiPlugin`.
//!
//! Pure integer / basis-point state, zero restarts required (`restarts_required == 0`),
//! Solari `0.20` invariant (`spatial_radius_halving_allowed == false`), honest fallback
//! reporting, deterministic FNV-1a snapshot digest reusing
//! `ef_arena_deckbuilder_ui::fnv1a_64` (zero local FNV-1a helpers),
//! `#![forbid(unsafe_code)]`, `wasm32`-clean.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use serde::{Deserialize, Serialize};

use crate::g115_unified_mount::G115UnifiedGuiState;
use ef_arena_deckbuilder_ui::fnv1a_64;

/// Maximum artist style-lock strength in basis points (`100.00%`).
pub const DLSS5_MAX_STYLE_LOCK_BPS: u16 = 10_000;
/// Full semantic class bitmask covering all 8 classes (`0..=7`):
/// default, skin, hosiery, velvet, satin, clear_vinyl, gemstone, foil.
pub const DLSS5_ALL_SEMANTIC_CLASSES_MASK: u8 = 0xFF;
/// Default artist style-lock strength balancing fidelity and crisp readability.
pub const DLSS5_DEFAULT_STYLE_LOCK_BPS: u16 = 7_500;
/// Baseline VRAM cost (MiB) for the clean-room neural path-tracing pass when enabled.
pub const DLSS5_BASE_NEURAL_VRAM_MIB: u32 = 384;
/// Per-semantic-class VRAM overhead (MiB) for material-aware guidance buffers.
pub const DLSS5_PER_CLASS_VRAM_MIB: u32 = 16;
/// Maximum temporal flicker sensitivity cap (bps) enforced when `reduced_motion` is active.
pub const DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS: u16 = 3_500;

/// Honest runtime backend mode reported by the DLSS 5 / Neural Frontier GUI bridge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dlss5NeuralBackendMode {
    /// Native neural path-tracing path requested and marked available by the host.
    NativeNeuralPt,
    /// Honest fallback for WebGPU, headless CI, or hosts without native neural RT.
    FallbackPbrWebGpu,
}

/// Ordered system sets executed by [`G127Dlss5NeuralGuiBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G127Dlss5NeuralGuiSystems {
    /// Applies live zero-restart `UpdateDlss5NeuralGuiSettings` messages.
    ApplyLiveMessages,
    /// Mirrors `reduced_motion` from `G115UnifiedGuiState`, updates VRAM delta, and digests.
    SyncMotionVramAndDigest,
}

/// Bevy `0.20.1` `Message` applying live zero-restart updates to DLSS 5 / Neural controls.
///
/// Any request attempting to enable `spatial_radius_halving_allowed` is rejected
/// fail-closed so the Solari `0.20` invariant stays strictly `false`.
#[derive(Message, Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDlss5NeuralGuiSettings {
    /// Optional toggle for native neural path tracing (falls back honestly when unavailable).
    pub native_neural_pt_enabled: Option<bool>,
    /// Optional host capability override marking whether native neural RT is available.
    pub native_runtime_available: Option<bool>,
    /// Optional artist style-lock strength (`0..=10_000` bps, clamped fail-closed).
    pub artist_style_lock_bps: Option<u16>,
    /// Optional semantic material class mask (`0x00..=0xFF`, classes `0..=7`).
    pub semantic_classes_enabled_mask: Option<u8>,
    /// Optional request to alter spatial radius halving (always coerced to `false`).
    pub requested_spatial_radius_halving: Option<bool>,
    /// Optional raw temporal flicker sensitivity (`0..=10_000` bps).
    pub temporal_flicker_sensitivity_bps: Option<u16>,
}

/// Consolidated Bevy ECS resource storing live zero-restart DLSS 5 / Neural Frontier settings.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct G127Dlss5NeuralGuiState {
    /// Active toggle requesting native neural path tracing (defaults `true` on native policy).
    pub native_neural_pt_enabled: bool,
    /// Honest runtime backend status (`FallbackPbrWebGpu` when native RT is unavailable).
    pub active_backend: Dlss5NeuralBackendMode,
    /// Artist style-lock weight clamped strictly to `0..=10_000` bps.
    pub artist_style_lock_bps: u16,
    /// Solari `0.20` invariant: strictly `false` at all times.
    pub spatial_radius_halving_allowed: bool,
    /// Bitmask enabling semantic classes `0..=7` (`default/skin/hosiery/velvet/satin/clear_vinyl/gemstone/foil`).
    pub semantic_classes_enabled_mask: u8,
    /// Mirrored `reduced_motion` flag from `G115UnifiedGuiState`.
    pub reduced_motion: bool,
    /// Effective temporal flicker sensitivity (capped at `3_500` bps under `reduced_motion`).
    pub temporal_flicker_sensitivity_bps: u16,
    /// Unclamped base VRAM baseline (MiB) at startup for delta reporting.
    pub baseline_vram_mib: u32,
    /// Estimated current VRAM footprint (MiB) for the neural guidance stack.
    pub estimated_vram_mib: u32,
    /// Signed integer VRAM delta (MiB) versus `baseline_vram_mib`.
    pub vram_delta_mib: i32,
    /// Count of restarts required by live updates (strictly `0`).
    pub restarts_required: u32,
    /// Count of rejected requests attempting to enable spatial radius halving.
    pub halving_rejections: u64,
    /// Monotonic counter of processed update ticks.
    pub tick_count: u64,
    /// Deterministic FNV-1a 64-bit digest over active settings and telemetry.
    pub snapshot_digest: u64,
}

impl Default for G127Dlss5NeuralGuiState {
    fn default() -> Self {
        let mut state = Self {
            native_neural_pt_enabled: true,
            active_backend: Dlss5NeuralBackendMode::FallbackPbrWebGpu,
            artist_style_lock_bps: DLSS5_DEFAULT_STYLE_LOCK_BPS,
            spatial_radius_halving_allowed: false,
            semantic_classes_enabled_mask: DLSS5_ALL_SEMANTIC_CLASSES_MASK,
            reduced_motion: false,
            temporal_flicker_sensitivity_bps: 6_000,
            baseline_vram_mib: 0,
            estimated_vram_mib: 0,
            vram_delta_mib: 0,
            restarts_required: 0,
            halving_rejections: 0,
            tick_count: 0,
            snapshot_digest: 0,
        };
        let initial_vram = compute_neural_vram_mib(
            state.native_neural_pt_enabled,
            state.active_backend,
            state.semantic_classes_enabled_mask,
        );
        state.baseline_vram_mib = initial_vram;
        state.estimated_vram_mib = initial_vram;
        let _ = state.recompute_digest();
        state
    }
}

impl G127Dlss5NeuralGuiState {
    /// Applies a single live zero-restart update while enforcing all invariants.
    pub fn apply_update(&mut self, msg: UpdateDlss5NeuralGuiSettings) {
        if let Some(enabled) = msg.native_neural_pt_enabled {
            self.native_neural_pt_enabled = enabled;
        }
        if let Some(runtime_available) = msg.native_runtime_available {
            self.active_backend = if self.native_neural_pt_enabled && runtime_available {
                Dlss5NeuralBackendMode::NativeNeuralPt
            } else {
                Dlss5NeuralBackendMode::FallbackPbrWebGpu
            };
        } else if !self.native_neural_pt_enabled {
            self.active_backend = Dlss5NeuralBackendMode::FallbackPbrWebGpu;
        }
        if let Some(raw_lock) = msg.artist_style_lock_bps {
            self.artist_style_lock_bps = raw_lock.min(DLSS5_MAX_STYLE_LOCK_BPS);
        }
        if let Some(mask) = msg.semantic_classes_enabled_mask {
            self.semantic_classes_enabled_mask = mask;
        }
        if msg.requested_spatial_radius_halving == Some(true) {
            self.halving_rejections = self.halving_rejections.saturating_add(1);
        }
        // Solari 0.20 invariant: spatial radius halving is never permitted.
        self.spatial_radius_halving_allowed = false;

        if let Some(raw_flicker) = msg.temporal_flicker_sensitivity_bps {
            self.temporal_flicker_sensitivity_bps = raw_flicker.min(DLSS5_MAX_STYLE_LOCK_BPS);
        }
        self.enforce_invariants_and_vram();
    }

    /// Re-enforces `spatial_radius_halving_allowed == false`, `reduced_motion` flicker
    /// cap, `restarts_required == 0`, fallback backend consistency, and integer VRAM estimate delta.
    pub fn enforce_invariants_and_vram(&mut self) {
        if !self.native_neural_pt_enabled {
            self.active_backend = Dlss5NeuralBackendMode::FallbackPbrWebGpu;
        }
        self.artist_style_lock_bps = self.artist_style_lock_bps.min(DLSS5_MAX_STYLE_LOCK_BPS);
        self.spatial_radius_halving_allowed = false;
        self.restarts_required = 0;
        let max_flicker = if self.reduced_motion {
            DLSS5_REDUCED_MOTION_FLICKER_CAP_BPS
        } else {
            DLSS5_MAX_STYLE_LOCK_BPS
        };
        self.temporal_flicker_sensitivity_bps =
            self.temporal_flicker_sensitivity_bps.min(max_flicker);

        let vram = compute_neural_vram_mib(
            self.native_neural_pt_enabled,
            self.active_backend,
            self.semantic_classes_enabled_mask,
        );
        self.estimated_vram_mib = vram;
        self.vram_delta_mib = i32::try_from(vram)
            .unwrap_or(i32::MAX)
            .saturating_sub(i32::try_from(self.baseline_vram_mib).unwrap_or(i32::MAX));
    }

    /// Computes and stores a deterministic FNV-1a 64-bit digest reusing
    /// `ef_arena_deckbuilder_ui::fnv1a_64` (`ef_core::digest::fnv1a_64`).
    pub fn recompute_digest(&mut self) -> u64 {
        let mut buf = Vec::with_capacity(64);
        buf.push(u8::from(self.native_neural_pt_enabled));
        buf.push(match self.active_backend {
            Dlss5NeuralBackendMode::NativeNeuralPt => 1,
            Dlss5NeuralBackendMode::FallbackPbrWebGpu => 0,
        });
        buf.extend_from_slice(&self.artist_style_lock_bps.to_le_bytes());
        buf.push(u8::from(self.spatial_radius_halving_allowed));
        buf.push(self.semantic_classes_enabled_mask);
        buf.push(u8::from(self.reduced_motion));
        buf.extend_from_slice(&self.temporal_flicker_sensitivity_bps.to_le_bytes());
        buf.extend_from_slice(&self.estimated_vram_mib.to_le_bytes());
        buf.extend_from_slice(&self.vram_delta_mib.to_le_bytes());
        buf.extend_from_slice(&self.restarts_required.to_le_bytes());
        let digest = fnv1a_64(&buf);
        self.snapshot_digest = digest;
        digest
    }
}

/// Computes deterministic integer VRAM usage (MiB) for the neural guidance stack.
#[must_use]
pub const fn compute_neural_vram_mib(
    native_neural_pt_enabled: bool,
    backend: Dlss5NeuralBackendMode,
    semantic_classes_enabled_mask: u8,
) -> u32 {
    if !native_neural_pt_enabled || !matches!(backend, Dlss5NeuralBackendMode::NativeNeuralPt) {
        return 0;
    }
    let active_classes = semantic_classes_enabled_mask.count_ones();
    DLSS5_BASE_NEURAL_VRAM_MIB.saturating_add(active_classes * DLSS5_PER_CLASS_VRAM_MIB)
}

/// Idempotent Bevy `0.20.1` plugin mounting DLSS 5 / Neural Frontier zero-restart GUI controls.
#[derive(Debug, Clone, Copy, Default)]
pub struct G127Dlss5NeuralGuiBridgePlugin;

impl Plugin for G127Dlss5NeuralGuiBridgePlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<G127Dlss5NeuralGuiState>() {
            app.init_resource::<G127Dlss5NeuralGuiState>();
        }
        app.add_message::<UpdateDlss5NeuralGuiSettings>()
            .configure_sets(
                Update,
                (
                    G127Dlss5NeuralGuiSystems::ApplyLiveMessages,
                    G127Dlss5NeuralGuiSystems::SyncMotionVramAndDigest,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                apply_dlss5_neural_gui_messages_system
                    .in_set(G127Dlss5NeuralGuiSystems::ApplyLiveMessages),
            )
            .add_systems(
                Update,
                sync_dlss5_motion_vram_and_digest_system
                    .in_set(G127Dlss5NeuralGuiSystems::SyncMotionVramAndDigest),
            );
    }
}

/// Consumes live zero-restart [`UpdateDlss5NeuralGuiSettings`] messages.
pub fn apply_dlss5_neural_gui_messages_system(
    mut messages: MessageReader<UpdateDlss5NeuralGuiSettings>,
    mut state: ResMut<G127Dlss5NeuralGuiState>,
) {
    for msg in messages.read() {
        state.apply_update(*msg);
    }
}

/// Mirrors `reduced_motion` from `G115UnifiedGuiState`, enforces invariants, updates
/// VRAM estimate delta, recomputes snapshot digest, and increments `tick_count`.
pub fn sync_dlss5_motion_vram_and_digest_system(
    unified: Option<Res<G115UnifiedGuiState>>,
    mut state: ResMut<G127Dlss5NeuralGuiState>,
) {
    if let Some(g115) = unified {
        state.reduced_motion = g115.last_reduced_motion;
    }
    state.enforce_invariants_and_vram();
    let _ = state.recompute_digest();
    state.tick_count = state.tick_count.wrapping_add(1);
}
