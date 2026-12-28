#![forbid(unsafe_code)]
//! Priority-tiered platform and renderer negotiator with adaptive hysteresis.
//!
//! Priority order is strictly Desktop-first:
//! 1. Native Desktop (RTX 4090+ hardware RT, DLSS-RR / FSR / XeSS, Bevy Solari, 120 Hz physics)
//! 2. Browser WASM (WebGPU compute fallback -> WebGL2 fallback, COOP/COEP check, 256 MB heap)
//! 3. Mobile Android/iOS (Vulkan/Metal -> ThermalSaver, >= 48dp touch targets, 30/60 FPS cap)

use serde::{Deserialize, Serialize};

/// Bounded heap budget for browser WASM deployments (256 MB).
pub const BROWSER_WASM_HEAP_BUDGET_MB: u32 = 256;

/// Minimum recommended touch hit-target dimension on mobile devices (48 dp).
pub const MOBILE_MIN_TOUCH_TARGET_DP: u16 = 48;

/// Default desktop hit-target dimension when touch expansion is not required.
pub const DESKTOP_MIN_TOUCH_TARGET_DP: u16 = 32;

/// Default consecutive high-pressure ticks required before stepping down a tier.
pub const DEFAULT_DOWNGRADE_HYSTERESIS_TICKS: u32 = 5;

/// Default consecutive headroom ticks required before stepping back up a tier.
pub const DEFAULT_UPGRADE_HYSTERESIS_TICKS: u32 = 15;

/// Default cooldown ticks after a downgrade before an upgrade is permitted.
pub const DEFAULT_UPGRADE_COOLDOWN_TICKS: u32 = 20;

/// GPU-arena usage watermark (%) triggering proactive downgrade hysteresis.
pub const ARENA_WATERMARK_HIGH_PCT: u8 = 85;

/// GPU-arena usage watermark (%) triggering immediate emergency downgrade.
pub const ARENA_WATERMARK_CRITICAL_PCT: u8 = 95;

/// Frame-time headroom numerator/denominator: upgrade only when P95 <= 70% of current budget.
pub const UPGRADE_HEADROOM_PCT: u64 = 70;

/// High-level deployment target ordered by product priority.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PlatformTarget {
    /// First-class native Desktop target (priority rank 1).
    Desktop,
    /// Browser WebAssembly target (priority rank 2).
    BrowserWasm,
    /// Mobile Android/iOS target (priority rank 3).
    Mobile,
}

impl PlatformTarget {
    /// Returns the explicit priority rank (1 = highest, Desktop first).
    #[must_use]
    pub const fn priority_rank(self) -> u8 {
        match self {
            Self::Desktop => 1,
            Self::BrowserWasm => 2,
            Self::Mobile => 3,
        }
    }

    /// Returns a human-readable platform label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::BrowserWasm => "browser-wasm",
            Self::Mobile => "mobile",
        }
    }
}

/// Supported temporal upscaler/denoiser backends on native Desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UpscalerMode {
    /// Hardware ray-reconstruction denoising (DLSS-RR).
    DlssRr,
    /// Cross-vendor spatial/temporal upscaler (FSR).
    Fsr,
    /// Cross-vendor neural/temporal upscaler (XeSS).
    XeSs,
    /// Native resolution rendering without upscaling.
    None,
}

/// Upscaler capabilities probed on a Desktop GPU.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpscalerSupport {
    pub dlss_rr: bool,
    pub fsr: bool,
    pub xess: bool,
}

impl UpscalerSupport {
    /// Picks the highest-fidelity available upscaler for the platform.
    #[must_use]
    pub const fn best_mode(self) -> UpscalerMode {
        if self.dlss_rr {
            UpscalerMode::DlssRr
        } else if self.fsr {
            UpscalerMode::Fsr
        } else if self.xess {
            UpscalerMode::XeSs
        } else {
            UpscalerMode::None
        }
    }
}

/// Rendering API exposed by a mobile device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MobileGraphicsApi {
    Vulkan,
    Metal,
    OpenGlEs,
}

/// Reported thermal pressure level (primarily mobile, also usable on laptops/desktops).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ThermalState {
    Nominal,
    Fair,
    Serious,
    Critical,
}

/// Shader complexity mode for 3D hologram summons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SummonShaderMode {
    /// Full raytraced/Solari PBR 3D hologram summons.
    Full3D,
    /// Streamlined shader pass suitable for browser WebGPU or mid-tier mobile.
    Streamlined,
    /// Minimal low-overdraw hologram fallback for WebGL2 or thermal throttle.
    Minimal,
}

/// Concrete hardware and environment capabilities for tier negotiation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlatformCapabilities {
    Desktop {
        gpu_name: String,
        vram_mb: u32,
        hardware_rt_cores: bool,
        solari_supported: bool,
        upscalers: UpscalerSupport,
    },
    BrowserWasm {
        webgpu_available: bool,
        webgl2_available: bool,
        coop_coep_isolated: bool,
        wasm_heap_limit_mb: u32,
    },
    Mobile {
        graphics_api: MobileGraphicsApi,
        thermal_state: ThermalState,
        battery_percent: u8,
        on_battery_saver: bool,
    },
}

impl PlatformCapabilities {
    /// Canonical first-class Desktop RTX 4090+ reference probe.
    #[must_use]
    pub fn desktop_rtx_4090() -> Self {
        Self::Desktop {
            gpu_name: "RTX 4090".to_string(),
            vram_mb: 24_576,
            hardware_rt_cores: true,
            solari_supported: true,
            upscalers: UpscalerSupport {
                dlss_rr: true,
                fsr: true,
                xess: true,
            },
        }
    }

    /// Canonical Browser WebGPU probe with COOP/COEP isolation enabled.
    #[must_use]
    pub const fn browser_webgpu_isolated() -> Self {
        Self::BrowserWasm {
            webgpu_available: true,
            webgl2_available: true,
            coop_coep_isolated: true,
            wasm_heap_limit_mb: BROWSER_WASM_HEAP_BUDGET_MB,
        }
    }

    /// Canonical Mobile Vulkan nominal probe.
    #[must_use]
    pub const fn mobile_vulkan_nominal() -> Self {
        Self::Mobile {
            graphics_api: MobileGraphicsApi::Vulkan,
            thermal_state: ThermalState::Nominal,
            battery_percent: 85,
            on_battery_saver: false,
        }
    }

    /// Returns the coarse platform target.
    #[must_use]
    pub const fn target(&self) -> PlatformTarget {
        match self {
            Self::Desktop { .. } => PlatformTarget::Desktop,
            Self::BrowserWasm { .. } => PlatformTarget::BrowserWasm,
            Self::Mobile { .. } => PlatformTarget::Mobile,
        }
    }
}

/// Six concrete quality tiers ordered from highest fidelity to most conservative fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RenderQualityTier {
    /// Tier 1a: RTX 4090+ hardware RT, DLSS-RR/FSR/XeSS, Bevy Solari, 120 Hz secondary physics.
    DesktopUltraRaytraced,
    /// Tier 1b: Native Desktop with Solari lighting and 120 Hz physics without full RT path.
    DesktopHighSolari,
    /// Tier 2a: Browser WASM with WebGPU compute fallback and bounded 256 MB heap.
    BrowserWebGpu,
    /// Tier 2b: Browser WASM WebGL2 compatibility fallback with bounded 256 MB heap.
    BrowserWebGl2Fallback,
    /// Tier 3a: Mobile Vulkan/Metal profile with >= 48dp touch targets and 60 FPS cap.
    MobileVulkanMetal,
    /// Tier 3b: Mobile thermal-saver profile with >= 48dp touch targets and 30 FPS cap.
    MobileThermalSaver,
}

impl RenderQualityTier {
    /// All six render quality tiers in strict Desktop -> Browser -> Mobile priority order.
    pub const ALL: [Self; 6] = [
        Self::DesktopUltraRaytraced,
        Self::DesktopHighSolari,
        Self::BrowserWebGpu,
        Self::BrowserWebGl2Fallback,
        Self::MobileVulkanMetal,
        Self::MobileThermalSaver,
    ];

    /// Returns the owning platform target.
    #[must_use]
    pub const fn platform_target(self) -> PlatformTarget {
        match self {
            Self::DesktopUltraRaytraced | Self::DesktopHighSolari => PlatformTarget::Desktop,
            Self::BrowserWebGpu | Self::BrowserWebGl2Fallback => PlatformTarget::BrowserWasm,
            Self::MobileVulkanMetal | Self::MobileThermalSaver => PlatformTarget::Mobile,
        }
    }

    /// Returns the priority rank (1 = Desktop, 2 = Browser WASM, 3 = Mobile).
    #[must_use]
    pub const fn priority_rank(self) -> u8 {
        self.platform_target().priority_rank()
    }

    /// Returns the stable machine-readable slug.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DesktopUltraRaytraced => "desktop-ultra-raytraced",
            Self::DesktopHighSolari => "desktop-high-solari",
            Self::BrowserWebGpu => "browser-webgpu",
            Self::BrowserWebGl2Fallback => "browser-webgl2-fallback",
            Self::MobileVulkanMetal => "mobile-vulkan-metal",
            Self::MobileThermalSaver => "mobile-thermal-saver",
        }
    }

    /// Next lower quality tier within the same platform family, if one exists.
    #[must_use]
    pub const fn downgrade_within_platform(self) -> Option<Self> {
        match self {
            Self::DesktopUltraRaytraced => Some(Self::DesktopHighSolari),
            Self::BrowserWebGpu => Some(Self::BrowserWebGl2Fallback),
            Self::MobileVulkanMetal => Some(Self::MobileThermalSaver),
            Self::DesktopHighSolari | Self::BrowserWebGl2Fallback | Self::MobileThermalSaver => {
                None
            }
        }
    }

    /// Next higher quality tier within the same platform family, if one exists.
    #[must_use]
    pub const fn upgrade_within_platform(self) -> Option<Self> {
        match self {
            Self::DesktopHighSolari => Some(Self::DesktopUltraRaytraced),
            Self::BrowserWebGl2Fallback => Some(Self::BrowserWebGpu),
            Self::MobileThermalSaver => Some(Self::MobileVulkanMetal),
            Self::DesktopUltraRaytraced | Self::BrowserWebGpu | Self::MobileVulkanMetal => None,
        }
    }

    /// Integer rank within its platform family (higher = better quality).
    #[must_use]
    pub const fn family_rank(self) -> u8 {
        match self {
            Self::DesktopUltraRaytraced | Self::BrowserWebGpu | Self::MobileVulkanMetal => 2,
            Self::DesktopHighSolari | Self::BrowserWebGl2Fallback | Self::MobileThermalSaver => 1,
        }
    }
}

/// Resolved runtime profile derived from platform capabilities and active quality tier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TierProfile {
    pub tier: RenderQualityTier,
    pub platform_target: PlatformTarget,
    pub priority_rank: u8,
    pub upscaler: UpscalerMode,
    pub solari_lighting: bool,
    pub hardware_raytracing: bool,
    pub physics_tick_hz: u16,
    pub summon_shaders: SummonShaderMode,
    pub wasm_heap_budget_mb: Option<u32>,
    pub shared_array_buffer_enabled: bool,
    pub min_touch_target_dp: u16,
    pub target_fps: u16,
    pub frame_budget_us: u64,
    pub arena_budget_bytes: u64,
    pub max_draw_calls: u32,
    pub max_hologram_summons: u32,
}

/// Negotiates the initial quality tier and resolved runtime profile from capabilities.
#[must_use]
pub fn negotiate_tier(caps: &PlatformCapabilities) -> TierProfile {
    match caps {
        PlatformCapabilities::Desktop {
            vram_mb,
            hardware_rt_cores,
            solari_supported,
            upscalers,
            ..
        } => {
            let ultra = *hardware_rt_cores && *solari_supported && *vram_mb >= 12_288;
            let tier = if ultra {
                RenderQualityTier::DesktopUltraRaytraced
            } else {
                RenderQualityTier::DesktopHighSolari
            };
            build_tier_profile(tier, caps, upscalers.best_mode())
        }
        PlatformCapabilities::BrowserWasm {
            webgpu_available, ..
        } => {
            let tier = if *webgpu_available {
                RenderQualityTier::BrowserWebGpu
            } else {
                RenderQualityTier::BrowserWebGl2Fallback
            };
            build_tier_profile(tier, caps, UpscalerMode::None)
        }
        PlatformCapabilities::Mobile {
            graphics_api,
            thermal_state,
            battery_percent,
            on_battery_saver,
        } => {
            let degraded = *on_battery_saver
                || *battery_percent <= 20
                || *thermal_state >= ThermalState::Serious
                || *graphics_api == MobileGraphicsApi::OpenGlEs;
            let tier = if degraded {
                RenderQualityTier::MobileThermalSaver
            } else {
                RenderQualityTier::MobileVulkanMetal
            };
            build_tier_profile(tier, caps, UpscalerMode::None)
        }
    }
}

/// Constructs the concrete [`TierProfile`] for a chosen tier and capability probe.
#[must_use]
pub fn build_tier_profile(
    tier: RenderQualityTier,
    caps: &PlatformCapabilities,
    desktop_upscaler: UpscalerMode,
) -> TierProfile {
    let shared_array_buffer_enabled = match caps {
        PlatformCapabilities::BrowserWasm {
            coop_coep_isolated, ..
        } => *coop_coep_isolated,
        _ => false,
    };

    let mobile_low_power = match caps {
        PlatformCapabilities::Mobile {
            battery_percent,
            on_battery_saver,
            ..
        } => *on_battery_saver || *battery_percent <= 20,
        _ => false,
    };

    match tier {
        RenderQualityTier::DesktopUltraRaytraced => TierProfile {
            tier,
            platform_target: PlatformTarget::Desktop,
            priority_rank: 1,
            upscaler: desktop_upscaler,
            solari_lighting: true,
            hardware_raytracing: true,
            physics_tick_hz: 120,
            summon_shaders: SummonShaderMode::Full3D,
            wasm_heap_budget_mb: None,
            shared_array_buffer_enabled: false,
            min_touch_target_dp: DESKTOP_MIN_TOUCH_TARGET_DP,
            target_fps: 120,
            frame_budget_us: 8_333,
            arena_budget_bytes: 4 * 1024 * 1024 * 1024, // 4 GiB
            max_draw_calls: 4_000,
            max_hologram_summons: 64,
        },
        RenderQualityTier::DesktopHighSolari => {
            let solari = match caps {
                PlatformCapabilities::Desktop {
                    solari_supported, ..
                } => *solari_supported,
                _ => false,
            };
            TierProfile {
                tier,
                platform_target: PlatformTarget::Desktop,
                priority_rank: 1,
                upscaler: desktop_upscaler,
                solari_lighting: solari,
                hardware_raytracing: false,
                physics_tick_hz: 120,
                summon_shaders: SummonShaderMode::Full3D,
                wasm_heap_budget_mb: None,
                shared_array_buffer_enabled: false,
                min_touch_target_dp: DESKTOP_MIN_TOUCH_TARGET_DP,
                target_fps: 60,
                frame_budget_us: 16_667,
                arena_budget_bytes: 2 * 1024 * 1024 * 1024, // 2 GiB
                max_draw_calls: 2_500,
                max_hologram_summons: 32,
            }
        }
        RenderQualityTier::BrowserWebGpu => {
            let heap_mb = match caps {
                PlatformCapabilities::BrowserWasm {
                    wasm_heap_limit_mb, ..
                } => (*wasm_heap_limit_mb).min(BROWSER_WASM_HEAP_BUDGET_MB),
                _ => BROWSER_WASM_HEAP_BUDGET_MB,
            };
            TierProfile {
                tier,
                platform_target: PlatformTarget::BrowserWasm,
                priority_rank: 2,
                upscaler: UpscalerMode::None,
                solari_lighting: false,
                hardware_raytracing: false,
                physics_tick_hz: 60,
                summon_shaders: SummonShaderMode::Streamlined,
                wasm_heap_budget_mb: Some(heap_mb),
                shared_array_buffer_enabled,
                min_touch_target_dp: DESKTOP_MIN_TOUCH_TARGET_DP,
                target_fps: 60,
                frame_budget_us: 16_667,
                arena_budget_bytes: 192 * 1024 * 1024, // 192 MiB within 256 MB cap
                max_draw_calls: 900,
                max_hologram_summons: 12,
            }
        }
        RenderQualityTier::BrowserWebGl2Fallback => {
            let heap_mb = match caps {
                PlatformCapabilities::BrowserWasm {
                    wasm_heap_limit_mb, ..
                } => (*wasm_heap_limit_mb).min(BROWSER_WASM_HEAP_BUDGET_MB),
                _ => BROWSER_WASM_HEAP_BUDGET_MB,
            };
            TierProfile {
                tier,
                platform_target: PlatformTarget::BrowserWasm,
                priority_rank: 2,
                upscaler: UpscalerMode::None,
                solari_lighting: false,
                hardware_raytracing: false,
                physics_tick_hz: 30,
                summon_shaders: SummonShaderMode::Minimal,
                wasm_heap_budget_mb: Some(heap_mb),
                shared_array_buffer_enabled,
                min_touch_target_dp: DESKTOP_MIN_TOUCH_TARGET_DP,
                target_fps: 30,
                frame_budget_us: 33_333,
                arena_budget_bytes: 128 * 1024 * 1024, // 128 MiB within 256 MB cap
                max_draw_calls: 400,
                max_hologram_summons: 6,
            }
        }
        RenderQualityTier::MobileVulkanMetal => {
            let target_fps = if mobile_low_power { 30 } else { 60 };
            let frame_budget_us = if target_fps == 60 { 16_667 } else { 33_333 };
            TierProfile {
                tier,
                platform_target: PlatformTarget::Mobile,
                priority_rank: 3,
                upscaler: UpscalerMode::None,
                solari_lighting: false,
                hardware_raytracing: false,
                physics_tick_hz: target_fps,
                summon_shaders: SummonShaderMode::Streamlined,
                wasm_heap_budget_mb: None,
                shared_array_buffer_enabled: false,
                min_touch_target_dp: MOBILE_MIN_TOUCH_TARGET_DP,
                target_fps,
                frame_budget_us,
                arena_budget_bytes: 512 * 1024 * 1024, // 512 MiB
                max_draw_calls: 650,
                max_hologram_summons: 8,
            }
        }
        RenderQualityTier::MobileThermalSaver => TierProfile {
            tier,
            platform_target: PlatformTarget::Mobile,
            priority_rank: 3,
            upscaler: UpscalerMode::None,
            solari_lighting: false,
            hardware_raytracing: false,
            physics_tick_hz: 30,
            summon_shaders: SummonShaderMode::Minimal,
            wasm_heap_budget_mb: None,
            shared_array_buffer_enabled: false,
            min_touch_target_dp: MOBILE_MIN_TOUCH_TARGET_DP,
            target_fps: 30,
            frame_budget_us: 33_333,
            arena_budget_bytes: 256 * 1024 * 1024, // 256 MiB
            max_draw_calls: 300,
            max_hologram_summons: 4,
        },
    }
}

/// Reason why the adaptive quality controller changed (or held) the active tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransitionReason {
    None,
    FrameBudgetExceeded,
    ArenaWatermarkHigh,
    ThermalThrottle,
    BatterySaver,
    HeadroomRecovered,
}

/// Outcome of a single adaptive hysteresis evaluation tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransitionEvent {
    pub from: RenderQualityTier,
    pub to: RenderQualityTier,
    pub changed: bool,
    pub reason: TransitionReason,
}

/// Hysteresis configuration for runtime tier scaling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HysteresisConfig {
    pub downgrade_ticks: u32,
    pub upgrade_ticks: u32,
    pub cooldown_ticks: u32,
    pub arena_high_pct: u8,
    pub arena_critical_pct: u8,
    pub upgrade_headroom_pct: u64,
}

impl Default for HysteresisConfig {
    fn default() -> Self {
        Self {
            downgrade_ticks: DEFAULT_DOWNGRADE_HYSTERESIS_TICKS,
            upgrade_ticks: DEFAULT_UPGRADE_HYSTERESIS_TICKS,
            cooldown_ticks: DEFAULT_UPGRADE_COOLDOWN_TICKS,
            arena_high_pct: ARENA_WATERMARK_HIGH_PCT,
            arena_critical_pct: ARENA_WATERMARK_CRITICAL_PCT,
            upgrade_headroom_pct: UPGRADE_HEADROOM_PCT,
        }
    }
}

/// Dynamic runtime quality controller using integer P95 frame times and hysteresis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdaptiveQualityController {
    capabilities: PlatformCapabilities,
    desktop_upscaler: UpscalerMode,
    ceiling_tier: RenderQualityTier,
    active_profile: TierProfile,
    thermal_state: ThermalState,
    battery_percent: u8,
    on_battery_saver: bool,
    config: HysteresisConfig,
    downgrade_streak: u32,
    upgrade_streak: u32,
    cooldown_remaining: u32,
    transition_count: u64,
}

impl AdaptiveQualityController {
    /// Creates a new controller from probed platform capabilities.
    #[must_use]
    pub fn new(capabilities: PlatformCapabilities) -> Self {
        Self::with_config(capabilities, HysteresisConfig::default())
    }

    /// Creates a new controller with explicit hysteresis parameters.
    #[must_use]
    pub fn with_config(capabilities: PlatformCapabilities, config: HysteresisConfig) -> Self {
        let desktop_upscaler = match &capabilities {
            PlatformCapabilities::Desktop { upscalers, .. } => upscalers.best_mode(),
            _ => UpscalerMode::None,
        };
        let active_profile = negotiate_tier(&capabilities);
        let (thermal_state, battery_percent, on_battery_saver) = match &capabilities {
            PlatformCapabilities::Mobile {
                thermal_state,
                battery_percent,
                on_battery_saver,
                ..
            } => (
                *thermal_state,
                (*battery_percent).min(100),
                *on_battery_saver,
            ),
            _ => (ThermalState::Nominal, 100, false),
        };
        Self {
            ceiling_tier: active_profile.tier,
            active_profile,
            capabilities,
            desktop_upscaler,
            thermal_state,
            battery_percent,
            on_battery_saver,
            config,
            downgrade_streak: 0,
            upgrade_streak: 0,
            cooldown_remaining: 0,
            transition_count: 0,
        }
    }

    /// Returns the currently active resolved profile.
    #[must_use]
    pub const fn active_profile(&self) -> &TierProfile {
        &self.active_profile
    }

    /// Returns the currently active quality tier.
    #[must_use]
    pub const fn active_tier(&self) -> RenderQualityTier {
        self.active_profile.tier
    }

    /// Returns the highest tier permitted for this platform session.
    #[must_use]
    pub const fn ceiling_tier(&self) -> RenderQualityTier {
        self.ceiling_tier
    }

    /// Returns the active thermal state.
    #[must_use]
    pub const fn thermal_state(&self) -> ThermalState {
        self.thermal_state
    }

    /// Returns the number of completed quality transitions.
    #[must_use]
    pub const fn transition_count(&self) -> u64 {
        self.transition_count
    }

    /// Updates the thermal state and immediately evaluates throttling pressure.
    pub fn set_thermal_state(&mut self, state: ThermalState) -> TransitionEvent {
        self.thermal_state = state;
        let from = self.active_profile.tier;
        if state >= ThermalState::Serious
            && let Some(next) = from.downgrade_within_platform()
        {
            return self.apply_transition(next, TransitionReason::ThermalThrottle);
        }
        TransitionEvent {
            from,
            to: from,
            changed: false,
            reason: TransitionReason::None,
        }
    }

    /// Updates mobile battery telemetry and enforces battery-saver throttling.
    pub fn set_battery_state(&mut self, percent: u8, on_saver: bool) -> TransitionEvent {
        self.battery_percent = percent.min(100);
        self.on_battery_saver = on_saver;
        let from = self.active_profile.tier;
        if self.active_profile.platform_target == PlatformTarget::Mobile
            && (self.on_battery_saver || self.battery_percent <= 20)
            && let Some(next) = from.downgrade_within_platform()
        {
            return self.apply_transition(next, TransitionReason::BatterySaver);
        }
        TransitionEvent {
            from,
            to: from,
            changed: false,
            reason: TransitionReason::None,
        }
    }

    /// Evaluates one frame/window telemetry tick using pure integer arithmetic.
    pub fn evaluate_tick(&mut self, p95_frame_us: u64, arena_usage_pct: u8) -> TransitionEvent {
        let from = self.active_profile.tier;
        let budget_us = self.active_profile.frame_budget_us;

        let in_cooldown = self.cooldown_remaining > 0;
        if in_cooldown {
            self.cooldown_remaining -= 1;
        }

        // Immediate safety downgrade on critical thermal state or critical arena watermark.
        if self.thermal_state == ThermalState::Critical {
            if let Some(next) = from.downgrade_within_platform() {
                return self.apply_transition(next, TransitionReason::ThermalThrottle);
            }
            return Self::hold(from);
        }
        if arena_usage_pct >= self.config.arena_critical_pct {
            if let Some(next) = from.downgrade_within_platform() {
                return self.apply_transition(next, TransitionReason::ArenaWatermarkHigh);
            }
            return Self::hold(from);
        }

        let frame_over = p95_frame_us > budget_us;
        let arena_high = arena_usage_pct >= self.config.arena_high_pct;
        if frame_over || arena_high {
            self.upgrade_streak = 0;
            self.downgrade_streak = self.downgrade_streak.saturating_add(1);
            if self.downgrade_streak >= self.config.downgrade_ticks
                && let Some(next) = from.downgrade_within_platform()
            {
                let reason = if arena_high {
                    TransitionReason::ArenaWatermarkHigh
                } else {
                    TransitionReason::FrameBudgetExceeded
                };
                return self.apply_transition(next, reason);
            }
            return Self::hold(from);
        }

        // Headroom path: only step up if cooldown expired, below ceiling, and healthy thermals/battery.
        self.downgrade_streak = 0;
        let headroom_limit_us = budget_us.saturating_mul(self.config.upgrade_headroom_pct) / 100;
        let battery_ok = self.active_profile.platform_target != PlatformTarget::Mobile
            || (!self.on_battery_saver && self.battery_percent > 20);
        let thermal_ok = self.thermal_state <= ThermalState::Fair;
        let arena_ok = arena_usage_pct < self.config.arena_high_pct.saturating_sub(15);

        if p95_frame_us <= headroom_limit_us
            && arena_ok
            && thermal_ok
            && battery_ok
            && !in_cooldown
            && from.family_rank() < self.ceiling_tier.family_rank()
        {
            self.upgrade_streak = self.upgrade_streak.saturating_add(1);
            if self.upgrade_streak >= self.config.upgrade_ticks
                && let Some(next) = from.upgrade_within_platform()
            {
                return self.apply_transition(next, TransitionReason::HeadroomRecovered);
            }
        } else {
            self.upgrade_streak = 0;
        }

        Self::hold(from)
    }

    fn apply_transition(
        &mut self,
        next: RenderQualityTier,
        reason: TransitionReason,
    ) -> TransitionEvent {
        let from = self.active_profile.tier;
        if let PlatformCapabilities::Mobile {
            thermal_state,
            battery_percent,
            on_battery_saver,
            ..
        } = &mut self.capabilities
        {
            *thermal_state = self.thermal_state;
            *battery_percent = self.battery_percent;
            *on_battery_saver = self.on_battery_saver;
        }
        self.active_profile = build_tier_profile(next, &self.capabilities, self.desktop_upscaler);
        self.downgrade_streak = 0;
        self.upgrade_streak = 0;
        self.cooldown_remaining = if next.family_rank() < from.family_rank() {
            self.config.cooldown_ticks
        } else {
            0
        };
        self.transition_count = self.transition_count.saturating_add(1);
        TransitionEvent {
            from,
            to: next,
            changed: true,
            reason,
        }
    }

    const fn hold(tier: RenderQualityTier) -> TransitionEvent {
        TransitionEvent {
            from: tier,
            to: tier,
            changed: false,
            reason: TransitionReason::None,
        }
    }
}
