#![forbid(unsafe_code)]
//! Cross-platform render-tier negotiator, live 120-frame integer-microsecond telemetry
//! and GPU-arena profiler HUD, and WCAG AAA accessibility layer.
//!
//! Priority order is strictly Desktop-first:
//! 1. Native Desktop (RTX 4090+ hardware RT, DLSS-RR / FSR / XeSS, Bevy Solari, 120 Hz physics)
//! 2. Browser WASM (WebGPU compute fallback -> WebGL2 fallback, COOP/COEP check, 256 MB heap)
//! 3. Mobile Android/iOS (Vulkan/Metal -> ThermalSaver, >= 48dp touch targets, 30/60 FPS cap)

pub mod accessibility;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod negotiator;
pub mod profiler;
pub mod vram_estimator_and_frametime_budget_bounds;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::CrossplatformPerfHudBevyPlugin;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use accessibility::{
    AccessKitAnnouncement, AccessibilitySettings, ColorblindPalette, DEFAULT_FOCUS_RING_HEX,
    FocusRingState, LivePoliteness, ManaColor, ManaPipGlyph, NarrationTrigger, ScreenReaderRole,
    WCAG_AAA_MIN_CONTRAST_X100, build_mana_palette, build_mana_pip_glyph,
    compute_wcag_contrast_ratio_x100, format_mana_cost_accessible, mana_foreground_hex,
    narrate_event, parse_hex_rgb, relative_luminance,
};
pub use negotiator::{
    ARENA_WATERMARK_CRITICAL_PCT, ARENA_WATERMARK_HIGH_PCT, AdaptiveQualityController,
    BROWSER_WASM_HEAP_BUDGET_MB, DEFAULT_DOWNGRADE_HYSTERESIS_TICKS,
    DEFAULT_UPGRADE_COOLDOWN_TICKS, DEFAULT_UPGRADE_HYSTERESIS_TICKS, DESKTOP_MIN_TOUCH_TARGET_DP,
    HysteresisConfig, MOBILE_MIN_TOUCH_TARGET_DP, MobileGraphicsApi, PlatformCapabilities,
    PlatformTarget, RenderQualityTier, SummonShaderMode, ThermalState, TierProfile,
    TransitionEvent, TransitionReason, UPGRADE_HEADROOM_PCT, UpscalerMode, UpscalerSupport,
    build_tier_profile, negotiate_tier,
};
pub use profiler::{
    BudgetBreachAlert, FRAME_WINDOW_LEN, FrameBudgetAlarmFlags, FramePercentiles, FrameProfiler,
    FrameSample, GpuArenaSnapshot, GpuArenaTelemetry, HIGH_RTT_THRESHOLD_MS, PerfHudSnapshot,
    evaluate_alarm_flags, evaluate_alerts, nearest_rank_percentile,
};
pub use vram_estimator_and_frametime_budget_bounds::{
    CANONICAL_PERF_HUD_VRAM_TIERS, DESKTOP_VRAM_BUDGET_MB, FPS_60_BUDGET_US, FPS_120_BUDGET_US,
    FPS_144_BUDGET_US, FRAMETIME_WARN_PCT, FrametimeBudgetVerdict, FrametimeTarget,
    MOBILE_VRAM_BUDGET_MB, PerfHudVramTierBandSummary, VRAM_FRAMETIME_BOUNDS_KANI_HARNESS_COUNT,
    VramBudgetEstimate, VramHeadroomTier, VramSettingEstimateInput, WASM_VRAM_BUDGET_MB,
    apply_zero_restart_preset_pure, classify_usage_against_budget_pure, estimate_vram_budget_pure,
    evaluate_p95_frametime_pure, highest_sustainable_fps_target_pure, platform_vram_budget_mb_pure,
    summarize_vram_bands_across_tiers,
};

/// Typed errors emitted by [`CrossPlatformPerfHud`].
#[derive(Debug, Error, PartialEq, Eq)]
pub enum PerfHudError {
    #[error("GPU arena leak detected: {leaked_bytes} bytes still live at quiescent check")]
    GpuArenaLeak { leaked_bytes: u64 },
    #[error("JSON serialization error: {0}")]
    Serialization(String),
}

/// Unified controller combining render-tier negotiation, frame/arena profiling, and accessibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossPlatformPerfHud {
    negotiator: AdaptiveQualityController,
    profiler: FrameProfiler,
    arena: GpuArenaTelemetry,
    accessibility: AccessibilitySettings,
    focus_ring: FocusRingState,
    wasm_heap_used_mb: u32,
    network_rtt_ms: u32,
    #[serde(default)]
    last_alarm_flags: FrameBudgetAlarmFlags,
}

impl CrossPlatformPerfHud {
    /// Creates a new HUD controller for the given platform capabilities and accessibility options.
    #[must_use]
    pub fn new(
        capabilities: PlatformCapabilities,
        mut accessibility: AccessibilitySettings,
    ) -> Self {
        let negotiator = AdaptiveQualityController::new(capabilities);
        let profile = negotiator.active_profile();
        if profile.platform_target == PlatformTarget::Mobile {
            accessibility.touch_target_dp = accessibility
                .touch_target_dp
                .max(MOBILE_MIN_TOUCH_TARGET_DP);
        }
        let arena = GpuArenaTelemetry::new(profile.arena_budget_bytes);
        let focus_ring = FocusRingState {
            ring_visible: accessibility.keyboard_only_navigation,
            ..FocusRingState::default()
        };
        Self {
            negotiator,
            profiler: FrameProfiler::new(FRAME_WINDOW_LEN),
            arena,
            accessibility,
            focus_ring,
            wasm_heap_used_mb: 0,
            network_rtt_ms: 0,
            last_alarm_flags: FrameBudgetAlarmFlags::NONE,
        }
    }

    /// Creates a HUD controller with default accessibility settings.
    #[must_use]
    pub fn with_defaults(capabilities: PlatformCapabilities) -> Self {
        Self::new(capabilities, AccessibilitySettings::default())
    }

    /// Records a frame sample and runs one adaptive quality hysteresis evaluation step
    /// with zero heap allocation.
    pub fn record_frame(&mut self, sample: FrameSample) -> TransitionEvent {
        self.network_rtt_ms = sample.network_rtt_ms;
        self.profiler.push(sample);
        let percentiles = self.profiler.percentiles();
        let arena_pct = self.arena.usage_pct();
        let event = self
            .negotiator
            .evaluate_tick(percentiles.p95_frame_us, arena_pct);
        if event.changed {
            self.arena
                .set_budget_bytes(self.negotiator.active_profile().arena_budget_bytes);
        }
        self.last_alarm_flags = evaluate_alarm_flags(
            self.negotiator.active_profile(),
            percentiles,
            Some(sample),
            self.arena.snapshot(),
            self.wasm_heap_used_mb,
            self.network_rtt_ms,
            self.negotiator.thermal_state(),
        );
        event
    }

    /// Returns the zero-allocation alarm flags computed on the latest telemetry update.
    #[must_use]
    pub const fn alarm_flags(&self) -> FrameBudgetAlarmFlags {
        self.last_alarm_flags
    }

    /// Recomputes live alarm flags from current profiler, arena, heap, RTT, and thermal state
    /// with zero heap allocation.
    #[must_use]
    pub fn current_alarm_flags(&self) -> FrameBudgetAlarmFlags {
        evaluate_alarm_flags(
            self.negotiator.active_profile(),
            self.profiler.percentiles(),
            self.profiler.latest(),
            self.arena.snapshot(),
            self.wasm_heap_used_mb,
            self.network_rtt_ms,
            self.negotiator.thermal_state(),
        )
    }

    /// Updates thermal state and triggers immediate throttling when pressure is serious/critical.
    pub fn record_thermal_state(&mut self, state: ThermalState) -> TransitionEvent {
        let event = self.negotiator.set_thermal_state(state);
        if event.changed {
            self.arena
                .set_budget_bytes(self.negotiator.active_profile().arena_budget_bytes);
        }
        self.last_alarm_flags = self.current_alarm_flags();
        event
    }

    /// Updates battery status for mobile power-aware capping.
    pub fn record_battery(&mut self, percent: u8, on_saver: bool) -> TransitionEvent {
        let event = self.negotiator.set_battery_state(percent, on_saver);
        if event.changed {
            self.arena
                .set_budget_bytes(self.negotiator.active_profile().arena_budget_bytes);
        }
        self.last_alarm_flags = self.current_alarm_flags();
        event
    }

    /// Updates observed browser WASM heap usage in megabytes.
    pub fn record_wasm_heap_mb(&mut self, used_mb: u32) {
        self.wasm_heap_used_mb = used_mb;
        self.last_alarm_flags = self.current_alarm_flags();
    }

    /// Returns a mutable reference to the GPU-arena memory telemetry tracker.
    pub fn arena_mut(&mut self) -> &mut GpuArenaTelemetry {
        &mut self.arena
    }

    /// Returns a shared reference to the GPU-arena memory telemetry tracker.
    #[must_use]
    pub const fn arena(&self) -> &GpuArenaTelemetry {
        &self.arena
    }

    /// Returns the active resolved [`TierProfile`].
    #[must_use]
    pub const fn active_profile(&self) -> &TierProfile {
        self.negotiator.active_profile()
    }

    /// Returns the active [`RenderQualityTier`].
    #[must_use]
    pub const fn active_tier(&self) -> RenderQualityTier {
        self.negotiator.active_tier()
    }

    /// Returns a shared reference to the accessibility settings.
    #[must_use]
    pub const fn accessibility(&self) -> &AccessibilitySettings {
        &self.accessibility
    }

    /// Returns a mutable reference to the accessibility settings.
    pub fn accessibility_mut(&mut self) -> &mut AccessibilitySettings {
        &mut self.accessibility
    }

    /// Returns a shared reference to the keyboard focus ring state.
    #[must_use]
    pub const fn focus_ring(&self) -> &FocusRingState {
        &self.focus_ring
    }

    /// Returns a mutable reference to the keyboard focus ring state.
    pub fn focus_ring_mut(&mut self) -> &mut FocusRingState {
        &mut self.focus_ring
    }

    /// Checks that zero GPU-arena bytes remain live at a quiescent boundary.
    pub fn zero_leak_assert(&mut self) -> Result<(), PerfHudError> {
        self.arena
            .zero_leak_assert()
            .map_err(|leaked_bytes| PerfHudError::GpuArenaLeak { leaked_bytes })
    }

    /// Returns the mana-pip glyphs for the active colorblind palette.
    #[must_use]
    pub fn mana_palette(&self) -> Vec<ManaPipGlyph> {
        build_mana_palette(self.accessibility.palette)
    }

    /// Generates an AccessKit-ready narration announcement using active accessibility options.
    #[must_use]
    pub fn narrate(&self, event: &NarrationTrigger) -> AccessKitAnnouncement {
        narrate_event(event, &self.accessibility)
    }

    /// Computes effective summon animation duration (`0` ms when reduced motion is active).
    #[must_use]
    pub const fn summon_duration_ms(&self, base_duration_ms: u32) -> u32 {
        self.accessibility
            .effective_summon_duration_ms(base_duration_ms)
    }

    /// Produces a complete serializable snapshot of the live HUD state.
    #[must_use]
    pub fn snapshot(&self) -> PerfHudSnapshot {
        let profile = self.negotiator.active_profile();
        let percentiles = self.profiler.percentiles();
        let latest = self.profiler.latest();
        let arena = self.arena.snapshot();
        let alarm_flags = evaluate_alarm_flags(
            profile,
            percentiles,
            latest,
            arena,
            self.wasm_heap_used_mb,
            self.network_rtt_ms,
            self.negotiator.thermal_state(),
        );
        let alerts = evaluate_alerts(
            profile,
            percentiles,
            latest,
            arena,
            self.wasm_heap_used_mb,
            self.network_rtt_ms,
            self.negotiator.thermal_state(),
        );
        PerfHudSnapshot {
            platform_target: profile.platform_target,
            tier: profile.tier,
            priority_rank: profile.priority_rank,
            frame_budget_us: profile.frame_budget_us,
            percentiles,
            draw_calls: latest.map_or(0, |s| s.draw_calls),
            hologram_summons: latest.map_or(0, |s| s.hologram_summons),
            arena,
            wasm_heap_used_mb: self.wasm_heap_used_mb,
            network_rtt_ms: self.network_rtt_ms,
            thermal_state: self.negotiator.thermal_state(),
            reduced_motion_active: self.accessibility.reduced_motion,
            alarm_flags,
            alerts,
        }
    }

    /// Serializes the current HUD snapshot to compact JSON.
    pub fn snapshot_json(&self) -> Result<String, PerfHudError> {
        serde_json::to_string(&self.snapshot())
            .map_err(|e| PerfHudError::Serialization(e.to_string()))
    }
}

/// Summary report emitted by [`showcase_crossplatform_perf_hud`] for MCP/CLI tools.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerfHudShowcaseSummary {
    pub desktop_profile: TierProfile,
    pub browser_profile: TierProfile,
    pub mobile_profile: TierProfile,
    pub desktop_snapshot: PerfHudSnapshot,
    pub mana_pip_count: usize,
    pub min_palette_contrast_x100: u32,
    pub sample_announcement: AccessKitAnnouncement,
}

/// Runs a deterministic cross-platform showcase spanning Desktop RTX 4090, Browser WebGPU,
/// and Mobile Vulkan profiles plus WCAG AAA mana pips and AccessKit narration.
#[must_use]
pub fn showcase_crossplatform_perf_hud() -> PerfHudShowcaseSummary {
    let mut desktop_hud =
        CrossPlatformPerfHud::with_defaults(PlatformCapabilities::desktop_rtx_4090());
    desktop_hud.arena_mut().record_alloc(128 * 1024 * 1024);
    for i in 0..FRAME_WINDOW_LEN {
        let frame_us = 6_000 + ((i as u64 % 10) * 150);
        let _ = desktop_hud.record_frame(FrameSample {
            frame_us,
            draw_calls: 1_240,
            hologram_summons: 12,
            network_rtt_ms: 28,
        });
    }

    let browser_profile = negotiate_tier(&PlatformCapabilities::browser_webgpu_isolated());
    let mobile_profile = negotiate_tier(&PlatformCapabilities::mobile_vulkan_nominal());

    let mut min_contrast = u32::MAX;
    for palette in ColorblindPalette::ALL {
        for glyph in build_mana_palette(palette) {
            min_contrast = min_contrast.min(glyph.contrast_ratio_x100);
        }
    }

    let sample_announcement = desktop_hud.narrate(&NarrationTrigger::CardCast {
        caster: "Alice".to_string(),
        card_name: "Astral Conduit".to_string(),
        mana_cost: "2UR".to_string(),
        targets: vec!["Bob".to_string()],
    });

    PerfHudShowcaseSummary {
        desktop_profile: desktop_hud.active_profile().clone(),
        browser_profile,
        mobile_profile,
        desktop_snapshot: desktop_hud.snapshot(),
        mana_pip_count: ManaColor::ALL.len(),
        min_palette_contrast_x100: min_contrast,
        sample_announcement,
    }
}
