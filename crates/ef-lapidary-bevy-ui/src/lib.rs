#![forbid(unsafe_code)]
//! Standalone headless-safe Bevy `0.20.1` plugin crate providing:
//! - Lapidary Bench 3D state & preview bridge (`bevy-gemcut-core`, `bevy-wesl-gemstone`,
//!   `ef-lapidary-extraction::bench`)
//! - Extraction Satchel HUD (secured vault, unsecured raid satchel, safe pocket,
//!   raccoon betrayal drop warnings, permanent grimoire counter, soulbound starter floor)
//! - Opt-in unanimous Ante Wager Modal (defaults disabled, 3 enforcement modes,
//!   `SoulboundStarter` blocking error banner, atomic accept/decline transitions)
//! - Kinetic UI choreography (`bevy-kinetic-ui` springs, `REDUCED_MOTION` 0 ms instant
//!   skip, structured UI SFX cues)

pub mod ante;
pub mod bench;
pub mod facet_and_ior_bounds;
pub mod hud;
pub mod kinetic;
pub mod satchel;

use bevy::app::{App, Plugin, Update};
use bevy::ecs::schedule::IntoScheduleConfigs;
use bevy_kinetic_ui::{BevyKineticUiPlugin, KineticThemeStyle, MotionMode};
use bevy_wesl_gemstone::{BevyGemstonePlugin, GemstonePermutation};

pub use ante::{AnteModalDecision, AnteModalErrorBanner, AnteWagerModalState, SeatConsentRow};
pub use bench::{
    ALL_CUTS, ALL_MINERALS, BenchOpticsReadout, IntaglioTierPreview, LapidaryBenchState,
    build_bevy_gem_mesh, default_preview_raytrace_config, execute_bench_mint,
    mineral_to_wesl_preset,
};
pub use facet_and_ior_bounds::{
    DEFAULT_FACETS, DEFAULT_IOR_MILLI, LAPIDARY_BEVY_UI_BOUNDS_KANI_HARNESS_COUNT,
    LapidaryUiBoundsError, LapidaryUiPreviewBounds, MAX_FACETS, MAX_GEM_GRADE_BPS, MAX_IOR_MILLI,
    MIN_FACETS, MIN_GEM_GRADE_BPS, MIN_IOR_MILLI, clamp_facet_count_pure, clamp_gem_grade_bps_pure,
    clamp_ior_milli_pure, grade_from_raw_bps_pure, validate_facet_count, validate_facet_count_pure,
    validate_gem_grade_bps, validate_gem_grade_bps_pure, validate_ior_milli,
    validate_ior_milli_pure,
};
pub use hud::{
    AnteModalAction, AnteModalRootNode, BenchActionOutcome, BenchActionRequest,
    GemPreviewMeshEntity, LapidaryBenchRootNode, LapidaryKineticAction, LapidaryMeshPreviewHandle,
    LapidaryPlayerVault, SatchelActionRequest, SatchelHudRootNode, advance_lapidary_kinetic_motion,
    process_ante_modal_actions, process_bench_actions, process_satchel_actions,
    sync_extraction_satchel_hud, sync_gem_preview_mesh_if_available,
};
pub use kinetic::{LapidaryKineticState, LapidarySfxCueKind, LapidaryUiSfxCue};
pub use satchel::{
    BetrayalWarningLevel, ExtractionSatchelHudState, SatchelSlotView, sync_satchel_hud_from_vault,
};

/// Maximum byte length retained for scrubbed ASCII UI diagnostics and cue labels.
pub(crate) const MAX_LAPIDARY_DIAG_BYTES: usize = 256;

/// Scrubs text to printable ASCII (`0x20..=0x7E`), stripping C1 controls and
/// invisible/BiDi formatting characters, replacing remaining non-ASCII/control
/// characters with `?`, and clamping to [`MAX_LAPIDARY_DIAG_BYTES`].
#[must_use]
pub(crate) fn sanitize_ascii_bounded(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_LAPIDARY_DIAG_BYTES));
    for ch in raw.trim().chars() {
        if out.len() >= MAX_LAPIDARY_DIAG_BYTES {
            break;
        }
        if matches!(
            ch,
            '\u{0080}'..='\u{009F}'
                | '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        ) {
            continue;
        }
        if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Headless-safe Bevy `0.20.1` plugin registering the Lapidary Bench bridge,
/// Extraction Satchel HUD, Ante Wager Modal, kinetic UI springs, and optional
/// `Assets<Mesh>` preview generator.
///
/// Works cleanly under `MinimalPlugins` without requiring a window or GPU.
#[derive(Debug, Clone, Copy)]
pub struct LapidaryBevyUiPlugin {
    /// Clean-room kinetic menu theme preset style.
    pub style: KineticThemeStyle,
    /// Motion accessibility mode (`ReducedMotion` snaps springs in 0 ms).
    pub motion_mode: MotionMode,
    /// Initial open state for the Lapidary Bench panel spring.
    pub initial_panel_open: bool,
}

impl Default for LapidaryBevyUiPlugin {
    fn default() -> Self {
        Self {
            style: KineticThemeStyle::StickerOrbit,
            motion_mode: MotionMode::Standard,
            initial_panel_open: true,
        }
    }
}

impl Plugin for LapidaryBevyUiPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<BevyKineticUiPlugin>() {
            app.add_plugins(BevyKineticUiPlugin {
                style: self.style,
                motion_mode: self.motion_mode,
            });
        }
        if !app.is_plugin_added::<BevyGemstonePlugin>() {
            app.add_plugins(BevyGemstonePlugin {
                default_permutation: GemstonePermutation::DesktopHdr,
            });
        }

        if !app.world().contains_resource::<LapidaryPlayerVault>() {
            app.init_resource::<LapidaryPlayerVault>();
        }
        let mut initial_hud = ExtractionSatchelHudState::default();
        {
            let vault = app.world().resource::<LapidaryPlayerVault>();
            sync_satchel_hud_from_vault(&vault.0, &mut initial_hud);
        }

        app.init_resource::<LapidaryBenchState>()
            .insert_resource(initial_hud)
            .init_resource::<AnteWagerModalState>()
            .insert_resource(LapidaryKineticState::new(
                self.style,
                self.motion_mode,
                self.initial_panel_open,
            ))
            .init_resource::<LapidaryMeshPreviewHandle>()
            .add_message::<BenchActionRequest>()
            .add_message::<BenchActionOutcome>()
            .add_message::<SatchelActionRequest>()
            .add_message::<AnteModalAction>()
            .add_message::<LapidaryKineticAction>()
            .add_message::<LapidaryUiSfxCue>()
            .add_systems(
                Update,
                (
                    process_bench_actions,
                    process_satchel_actions,
                    process_ante_modal_actions,
                    sync_extraction_satchel_hud,
                    advance_lapidary_kinetic_motion,
                    sync_gem_preview_mesh_if_available,
                )
                    .chain(),
            );
    }
}
