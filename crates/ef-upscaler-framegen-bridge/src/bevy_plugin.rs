//! Opt-in Bevy `0.20.1` plugin exposing vendor-agnostic temporal upscaling negotiation,
//! Halton `(2, 3)` jitter progression, hosiery reactive mask directives, G32 Solari ReSTIR
//! off-by-default enforcement, and frame-generation pacing over `bevy_render` / `bevy_pbr`.

use bevy::app::{App, Plugin, Update};
use bevy::camera::CameraMainTextureUsages;
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Query, Res, ResMut};
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::Msaa;
use ef_neural_render_frontier::ReservoirLayerKind;
use ef_render_viewport_plan::{HosieryWeaveKind, PlatformRenderTarget, plan_viewport_render_graph};

use crate::backend::{
    BackendCapabilities, NegotiatedUpscaler, QualityPreset, UpscalerBackend, negotiate_upscaler,
};
use crate::framegen::{
    FrameGenMode, FrameGenPlan, FrameGenRequest, default_latency_cap_ms, plan_frame_generation,
};
use crate::jitter::{
    JitterSample, JitterSequence, ReactiveMaskDirective, ReactiveMaskFlags, RestirUpscalerPolicy,
    build_reactive_mask_directive, generate_halton_jitter_sequence, resolve_restir_policy,
};

/// Ordered [`Update`] stages registered by [`UpscalerFramegenBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpscalerFramegenSystemSet {
    /// Apply capability, backend, preset, and resolution updates.
    Negotiate,
    /// Advance Halton `(2, 3)` sub-pixel jitter sequence and sync camera tags.
    AdvanceJitter,
}

/// Updates the active upscaler negotiation and frame-generation configuration.
#[derive(Message, Debug, Clone)]
pub struct UpdateUpscalerConfigCommand {
    /// Requested upscaler backend (falls back fail-closed if unsupported).
    pub requested_backend: UpscalerBackend,
    /// Target quality preset.
    pub preset: QualityPreset,
    /// Display output width in pixels.
    pub display_width: u32,
    /// Display output height in pixels.
    pub display_height: u32,
    /// Host backend capabilities.
    pub capabilities: BackendCapabilities,
    /// Target platform profile for frame-gen latency budgets.
    pub target_platform: PlatformRenderTarget,
    /// Requested frame-generation interpolation mode.
    pub requested_framegen: FrameGenMode,
    /// Active light count used by the G32 Solari ReSTIR-off-by-default gate.
    pub active_light_count: u32,
    /// Explicit caller override requesting ReSTIR even below light threshold.
    pub force_restir_override: bool,
}

/// Advances the temporal jitter frame counter by `frames` steps.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvanceUpscalerFrameCommand {
    /// Number of frames to advance.
    pub frames: u64,
}

/// Component attached to cameras driven by temporal upscaling and jittered projection.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct UpscalerCameraTag {
    /// Internal render width in pixels.
    pub render_width: u32,
    /// Internal render height in pixels.
    pub render_height: u32,
    /// Display output width in pixels.
    pub display_width: u32,
    /// Display output height in pixels.
    pub display_height: u32,
    /// Current Halton `(2, 3)` sub-pixel render jitter offset in pixels.
    pub jitter_offset_px: [f32; 2],
    /// Whether G32 Solari ReSTIR is enabled under the active upscaler policy.
    pub restir_enabled: bool,
}

/// Canonical ECS resource storing temporal upscaling negotiation, jitter state, and frame-gen plan.
#[derive(Resource, Debug, Clone)]
pub struct UpscalerFramegenConfigResource {
    /// Requested upscaler backend.
    pub requested_backend: UpscalerBackend,
    /// Active quality preset.
    pub preset: QualityPreset,
    /// Display output width in pixels.
    pub display_width: u32,
    /// Display output height in pixels.
    pub display_height: u32,
    /// Last supplied backend capabilities.
    pub capabilities: BackendCapabilities,
    /// Fail-closed negotiated upscaler configuration.
    pub negotiated: NegotiatedUpscaler,
    /// Precomputed cyclic Halton `(2, 3)` jitter schedule.
    pub jitter_sequence: JitterSequence,
    /// Current sub-pixel jitter sample for [`Self::frame_index`].
    pub current_jitter: JitterSample,
    /// Monotonic frame counter driving Halton jitter selection.
    pub frame_index: u64,
    /// Active G32 Solari ReSTIR integration policy.
    pub restir_policy: RestirUpscalerPolicy,
    /// Active frame-generation pacing plan.
    pub framegen_plan: Option<FrameGenPlan>,
    /// Default hosiery/foil reactive mask directive.
    pub reactive_mask: ReactiveMaskDirective,
    /// Last validation or negotiation error string, if any command failed closed.
    pub last_error: Option<String>,
    /// Total configuration or frame advance updates processed.
    pub update_count: u64,
}

impl Default for UpscalerFramegenConfigResource {
    fn default() -> Self {
        Self::new(
            UpscalerBackend::DlssRayReconstruction,
            QualityPreset::Quality,
            1920,
            1080,
            BackendCapabilities::desktop_rtx(),
            PlatformRenderTarget::DesktopHardwareRt,
            FrameGenMode::Interpolated2x,
        )
        .expect("default desktop RTX upscaler config must succeed")
    }
}

impl UpscalerFramegenConfigResource {
    /// Constructs a negotiated upscaler and frame-generation configuration resource.
    pub fn new(
        requested_backend: UpscalerBackend,
        preset: QualityPreset,
        display_width: u32,
        display_height: u32,
        capabilities: BackendCapabilities,
        target_platform: PlatformRenderTarget,
        requested_framegen: FrameGenMode,
    ) -> Result<Self, crate::UpscalerError> {
        let negotiated = negotiate_upscaler(
            requested_backend,
            preset,
            display_width,
            display_height,
            &capabilities,
        )?;
        let jitter_sequence = generate_halton_jitter_sequence(
            negotiated.preset,
            negotiated.display_width,
            negotiated.display_height,
            negotiated.jitter_phase_count,
        )?;
        let current_jitter = jitter_sequence.sample_for_frame(0);
        let restir_policy = resolve_restir_policy(negotiated.selected, 12, false);
        let plan = plan_viewport_render_graph(target_platform, display_width, display_height, 2);
        let framegen_plan = plan_frame_generation(
            &FrameGenRequest {
                requested_mode: requested_framegen,
                upscaler: negotiated.selected,
                display_width,
                display_height,
                base_render_ms: plan.total_estimated_ms,
                upscale_ms: negotiated.estimated_overhead_ms,
                base_vram_mb: plan.total_vram_mb,
                upscaler_vram_mb: negotiated.vram_mb,
                max_latency_cap_ms: default_latency_cap_ms(target_platform),
                queue_depth: 2,
            },
            &capabilities,
        )?;
        let reactive_mask = build_reactive_mask_directive(
            Some(HosieryWeaveKind::DiamondFishnet),
            3.2,
            2,
            ReservoirLayerKind::Foreground,
            false,
            ReactiveMaskFlags::CARD_FOIL_SPECULAR,
        )?;

        Ok(Self {
            requested_backend,
            preset,
            display_width,
            display_height,
            capabilities,
            negotiated,
            jitter_sequence,
            current_jitter,
            frame_index: 0,
            restir_policy,
            framegen_plan: Some(framegen_plan),
            reactive_mask,
            last_error: None,
            update_count: 0,
        })
    }

    /// Advances the frame counter and refreshes [`Self::current_jitter`].
    pub fn advance_frames(&mut self, frames: u64) {
        self.frame_index = self.frame_index.saturating_add(frames);
        self.current_jitter = self.jitter_sequence.sample_for_frame(self.frame_index);
        self.update_count = self.update_count.saturating_add(1);
    }
}

/// Returns the `bevy_render` camera texture usages required for temporal upscaling / storage writes.
#[must_use]
pub fn build_temporal_camera_usages() -> CameraMainTextureUsages {
    CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING)
}

/// Returns the recommended [`Msaa`] setting for temporal upscaling (`Msaa::Off`).
#[must_use]
pub const fn recommended_temporal_msaa() -> Msaa {
    Msaa::Off
}

/// Opt-in Bevy `0.20.1` plugin exposing temporal upscaling, Halton jitter progression,
/// and frame-generation pacing budgets cleanly for headless and GPU-backed apps.
#[derive(Debug, Default, Clone)]
pub struct UpscalerFramegenBevyPlugin {
    /// Optional explicit initial capabilities for non-default targets.
    pub initial_target: Option<(
        UpscalerBackend,
        QualityPreset,
        u32,
        u32,
        BackendCapabilities,
        PlatformRenderTarget,
        FrameGenMode,
    )>,
}

impl UpscalerFramegenBevyPlugin {
    /// Constructs a plugin targeting explicit capabilities and platform constraints.
    #[must_use]
    pub const fn with_target(
        requested_backend: UpscalerBackend,
        preset: QualityPreset,
        display_width: u32,
        display_height: u32,
        capabilities: BackendCapabilities,
        target_platform: PlatformRenderTarget,
        requested_framegen: FrameGenMode,
    ) -> Self {
        Self {
            initial_target: Some((
                requested_backend,
                preset,
                display_width,
                display_height,
                capabilities,
                target_platform,
                requested_framegen,
            )),
        }
    }
}

impl Plugin for UpscalerFramegenBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app
            .world()
            .contains_resource::<UpscalerFramegenConfigResource>()
        {
            let resource = match self.initial_target.clone() {
                Some((backend, preset, w, h, caps, platform, fg)) => {
                    UpscalerFramegenConfigResource::new(backend, preset, w, h, caps, platform, fg)
                        .unwrap_or_else(|err| UpscalerFramegenConfigResource {
                            last_error: Some(err.to_string()),
                            ..Default::default()
                        })
                }
                None => UpscalerFramegenConfigResource::default(),
            };
            app.insert_resource(resource);
        }

        app.add_message::<UpdateUpscalerConfigCommand>()
            .add_message::<AdvanceUpscalerFrameCommand>()
            .configure_sets(
                Update,
                UpscalerFramegenSystemSet::Negotiate
                    .before(UpscalerFramegenSystemSet::AdvanceJitter),
            )
            .add_systems(
                Update,
                apply_upscaler_config_commands.in_set(UpscalerFramegenSystemSet::Negotiate),
            )
            .add_systems(
                Update,
                (advance_jitter_frames, sync_upscaler_camera_tags)
                    .chain()
                    .in_set(UpscalerFramegenSystemSet::AdvanceJitter),
            );
    }
}

fn apply_upscaler_config_commands(
    mut commands: MessageReader<UpdateUpscalerConfigCommand>,
    mut res: ResMut<UpscalerFramegenConfigResource>,
) {
    for cmd in commands.read() {
        let negotiated = match negotiate_upscaler(
            cmd.requested_backend,
            cmd.preset,
            cmd.display_width,
            cmd.display_height,
            &cmd.capabilities,
        ) {
            Ok(n) => n,
            Err(err) => {
                res.last_error = Some(err.to_string());
                res.update_count = res.update_count.saturating_add(1);
                continue;
            }
        };
        let jitter_sequence = match generate_halton_jitter_sequence(
            negotiated.preset,
            negotiated.display_width,
            negotiated.display_height,
            negotiated.jitter_phase_count,
        ) {
            Ok(seq) => seq,
            Err(err) => {
                res.last_error = Some(err.to_string());
                res.update_count = res.update_count.saturating_add(1);
                continue;
            }
        };
        let restir_policy = resolve_restir_policy(
            negotiated.selected,
            cmd.active_light_count,
            cmd.force_restir_override,
        );
        let plan = plan_viewport_render_graph(
            cmd.target_platform,
            cmd.display_width,
            cmd.display_height,
            2,
        );
        let fg_plan = plan_frame_generation(
            &FrameGenRequest {
                requested_mode: cmd.requested_framegen,
                upscaler: negotiated.selected,
                display_width: cmd.display_width,
                display_height: cmd.display_height,
                base_render_ms: plan.total_estimated_ms,
                upscale_ms: negotiated.estimated_overhead_ms,
                base_vram_mb: plan.total_vram_mb,
                upscaler_vram_mb: negotiated.vram_mb,
                max_latency_cap_ms: default_latency_cap_ms(cmd.target_platform),
                queue_depth: 2,
            },
            &cmd.capabilities,
        );
        match fg_plan {
            Ok(fg) => {
                res.requested_backend = cmd.requested_backend;
                res.preset = cmd.preset;
                res.display_width = cmd.display_width;
                res.display_height = cmd.display_height;
                res.capabilities = cmd.capabilities.clone();
                res.current_jitter = jitter_sequence.sample_for_frame(res.frame_index);
                res.negotiated = negotiated;
                res.jitter_sequence = jitter_sequence;
                res.restir_policy = restir_policy;
                res.framegen_plan = Some(fg);
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
        res.update_count = res.update_count.saturating_add(1);
    }
}

fn advance_jitter_frames(
    mut commands: MessageReader<AdvanceUpscalerFrameCommand>,
    mut res: ResMut<UpscalerFramegenConfigResource>,
) {
    for cmd in commands.read() {
        res.advance_frames(cmd.frames);
    }
}

fn sync_upscaler_camera_tags(
    res: Res<UpscalerFramegenConfigResource>,
    mut cameras: Query<&mut UpscalerCameraTag>,
) {
    for mut tag in &mut cameras {
        tag.render_width = res.negotiated.render_width;
        tag.render_height = res.negotiated.render_height;
        tag.display_width = res.negotiated.display_width;
        tag.display_height = res.negotiated.display_height;
        tag.jitter_offset_px = res.current_jitter.render_offset_px;
        tag.restir_enabled = res.restir_policy.restir_enabled;
    }
}
