//! Typed launch configuration, render-backend selection, and errors for `ef-bevy-web-app`.

use ef_arena_bevy_gui::ArenaGuiLaunchConfig;
use ef_mobile_touch_shell::{
    FramePacerMode, Handedness, MobileShellError, SafeAreaInsets, ViewportMetrics,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default CSS selector for the full-viewport HTML `<canvas>` mounted by Bevy on WASM.
pub const DEFAULT_CANVAS_SELECTOR: &str = "#bevy-canvas";

/// Default window title shown in browser tabs and desktop/mobile surfaces (ASCII-only).
pub const DEFAULT_WINDOW_TITLE: &str = "Elysian Fields - Bevy Arena Commander";

/// Default logical viewport width for desktop and initial canvas sizing.
pub const DEFAULT_WINDOW_WIDTH: u32 = 1280;

/// Default logical viewport height for desktop and initial canvas sizing.
pub const DEFAULT_WINDOW_HEIGHT: u32 = 720;

/// Minimum allowed logical canvas width in pixels.
pub const MIN_CANVAS_WIDTH: u32 = 320;
/// Minimum allowed logical canvas height in pixels.
pub const MIN_CANVAS_HEIGHT: u32 = 240;
/// Maximum allowed logical canvas width in pixels.
pub const MAX_CANVAS_WIDTH: u32 = 3840;
/// Maximum allowed logical canvas height in pixels.
pub const MAX_CANVAS_HEIGHT: u32 = 2160;
/// Minimum allowed device pixel ratio in basis points (`10_000` == 1.0x).
pub const DEFAULT_MIN_DPR_BPS: u32 = 10_000;
/// Default upper cap for device pixel ratio in basis points (`20_000` == 2.0x).
pub const DEFAULT_MAX_DPR_BPS: u32 = 20_000;
/// Hard ceiling for configurable device pixel ratio in basis points (`40_000` == 4.0x).
pub const ABSOLUTE_MAX_DPR_BPS: u32 = 40_000;

const fn default_max_dpr_bps() -> u32 {
    DEFAULT_MAX_DPR_BPS
}

/// Clamped responsive canvas dimensions computed from CSS parent size and DPR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsiveCanvasSize {
    /// Clamped CSS/logical width in pixels.
    pub logical_width_px: u32,
    /// Clamped CSS/logical height in pixels.
    pub logical_height_px: u32,
    /// Physical backing-store width in pixels (`logical_width_px * dpr_bps / 10_000`).
    pub backing_width_px: u32,
    /// Physical backing-store height in pixels (`logical_height_px * dpr_bps / 10_000`).
    pub backing_height_px: u32,
    /// Effective clamped DPR in basis points (`10_000..=max_dpr_bps`).
    pub dpr_bps: u32,
}

/// Clamps an integer DPR value in basis points into `[10_000, max_dpr_bps]`.
#[must_use]
pub fn clamp_dpr_bps(raw_dpr_bps: u32, max_dpr_bps: u32) -> u32 {
    let upper = max_dpr_bps.clamp(DEFAULT_MIN_DPR_BPS, ABSOLUTE_MAX_DPR_BPS);
    raw_dpr_bps.clamp(DEFAULT_MIN_DPR_BPS, upper)
}

/// Clamps a floating-point `window.devicePixelRatio` safely against `NaN`, infinities, and >cap DPR.
#[must_use]
pub fn clamp_dpr_scale_factor(raw_dpr: f32, max_dpr_bps: u32) -> f32 {
    let upper_bps = max_dpr_bps.clamp(DEFAULT_MIN_DPR_BPS, ABSOLUTE_MAX_DPR_BPS);
    let upper = (upper_bps as f32) / (DEFAULT_MIN_DPR_BPS as f32);
    if !raw_dpr.is_finite() || raw_dpr <= 0.0 {
        return 1.0;
    }
    raw_dpr.clamp(1.0, upper)
}

/// Computes safe logical and physical backing dimensions for a responsive canvas resize.
///
/// Prevents zero-sized surfaces on collapsed tabs and caps backing buffers against
/// extreme HiDPI allocations that exhaust WebGL2/WebGPU memory on mobile GPUs.
#[must_use]
pub fn compute_responsive_canvas_size(
    parent_width_px: u32,
    parent_height_px: u32,
    raw_dpr_bps: u32,
    max_dpr_bps: u32,
) -> ResponsiveCanvasSize {
    let logical_width_px = parent_width_px.clamp(MIN_CANVAS_WIDTH, MAX_CANVAS_WIDTH);
    let logical_height_px = parent_height_px.clamp(MIN_CANVAS_HEIGHT, MAX_CANVAS_HEIGHT);
    let mut dpr_bps = clamp_dpr_bps(raw_dpr_bps, max_dpr_bps);

    let mut backing_width_px = ((u64::from(logical_width_px) * u64::from(dpr_bps))
        / u64::from(DEFAULT_MIN_DPR_BPS))
    .max(u64::from(MIN_CANVAS_WIDTH)) as u32;
    let mut backing_height_px = ((u64::from(logical_height_px) * u64::from(dpr_bps))
        / u64::from(DEFAULT_MIN_DPR_BPS))
    .max(u64::from(MIN_CANVAS_HEIGHT)) as u32;

    if backing_width_px > MAX_CANVAS_WIDTH || backing_height_px > MAX_CANVAS_HEIGHT {
        let w_scale = u64::from(MAX_CANVAS_WIDTH) * u64::from(DEFAULT_MIN_DPR_BPS)
            / u64::from(logical_width_px);
        let h_scale = u64::from(MAX_CANVAS_HEIGHT) * u64::from(DEFAULT_MIN_DPR_BPS)
            / u64::from(logical_height_px);
        let capped_dpr = (w_scale.min(h_scale) as u32).clamp(DEFAULT_MIN_DPR_BPS, dpr_bps);
        dpr_bps = capped_dpr;
        backing_width_px = ((u64::from(logical_width_px) * u64::from(dpr_bps))
            / u64::from(DEFAULT_MIN_DPR_BPS))
        .min(u64::from(MAX_CANVAS_WIDTH)) as u32;
        backing_height_px = ((u64::from(logical_height_px) * u64::from(dpr_bps))
            / u64::from(DEFAULT_MIN_DPR_BPS))
        .min(u64::from(MAX_CANVAS_HEIGHT)) as u32;
    }

    ResponsiveCanvasSize {
        logical_width_px,
        logical_height_px,
        backing_width_px,
        backing_height_px,
        dpr_bps,
    }
}

const fn is_invisible_or_bidi_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00AD}'
                | '\u{061C}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

/// Validates that a HUD label contains strictly printable ASCII characters.
pub fn assert_ascii_hud_label(label: &str) -> Result<(), BevyWebAppError> {
    if let Some((idx, ch)) = label
        .char_indices()
        .find(|(_, c)| !c.is_ascii() || c.is_ascii_control())
    {
        return Err(BevyWebAppError::InvalidConfig(format!(
            "HUD label contains invalid char U+{:04X} at byte {idx}",
            u32::from(ch)
        )));
    }
    Ok(())
}

/// Sanitizes any text label down to printable ASCII characters so bitmap/default fonts never draw tofu boxes.
#[must_use]
pub fn sanitize_ascii_hud_label(label: &str) -> String {
    label
        .chars()
        .filter_map(|ch| {
            if is_invisible_or_bidi_char(ch) {
                None
            } else if ch.is_ascii() {
                Some(ch)
            } else if ch == '\u{2014}' || ch == '\u{2013}' {
                Some('-')
            } else {
                Some('?')
            }
        })
        .collect()
}

/// Target platform runtime selected for windowing and input configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlatformTarget {
    /// Browser WebAssembly target backed by `<canvas id="bevy-canvas">`.
    BrowserWasm,
    /// Touch-first mobile target (Android `android-game-activity` / iOS host).
    MobileTouch,
    /// Desktop native window target (Linux, Windows, macOS).
    Desktop,
}

impl PlatformTarget {
    /// Resolves the default platform target implied by compile-time cfg and features.
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_arch = "wasm32") {
            Self::BrowserWasm
        } else if cfg!(feature = "mobile") {
            Self::MobileTouch
        } else {
            Self::Desktop
        }
    }

    /// Stable lowercase identifier for diagnostics and telemetry.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::BrowserWasm => "browser_wasm",
            Self::MobileTouch => "mobile_touch",
            Self::Desktop => "desktop",
        }
    }

    /// ASCII-only HUD label identifying the runtime platform target.
    #[must_use]
    pub const fn hud_label(self) -> &'static str {
        match self {
            Self::BrowserWasm => "WEB",
            Self::MobileTouch => "MOBILE",
            Self::Desktop => "DESKTOP",
        }
    }
}

/// GPU backend feature selected for Bevy Browser WASM rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WebRenderBackend {
    /// Broad-compatibility WebGL2 backend (`bevy/webgl2`).
    WebGl2,
    /// Modern WebGPU backend (`bevy/webgpu`).
    WebGpu,
    /// Headless / no browser graphics feature enabled at compile time.
    Headless,
}

/// Conservative GPU capability limits used to keep WebGL2/WebGPU builds crash-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebBackendSafetyProfile {
    /// Forces shader `Tonemapping::AcesFitted` so missing LUT textures never render magenta.
    pub requires_aces_fitted_tonemapping: bool,
    /// Whether writable storage textures are safe on this backend.
    pub allows_storage_textures: bool,
    /// Conservative maximum 2D texture dimension allowed for procedural atlases.
    pub max_texture_dimension_2d: u32,
    /// Prefers low-power integrated/mobile adapters when selecting a WebGL2/WebGPU device.
    pub prefer_low_power_adapter: bool,
    /// ASCII-only HUD label for the active backend.
    pub hud_label: &'static str,
}

impl WebRenderBackend {
    /// Stable lowercase label matching Cargo feature names.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::WebGl2 => "webgl2",
            Self::WebGpu => "webgpu",
            Self::Headless => "headless",
        }
    }

    /// ASCII-only HUD label for the compiled render backend.
    #[must_use]
    pub const fn hud_label(self) -> &'static str {
        match self {
            Self::WebGl2 => "WEBGL2",
            Self::WebGpu => "WEBGPU",
            Self::Headless => "HEADLESS",
        }
    }

    /// Returns conservative GPU safety caps for this backend.
    #[must_use]
    pub const fn safety_profile(self) -> WebBackendSafetyProfile {
        match self {
            Self::WebGl2 => WebBackendSafetyProfile {
                requires_aces_fitted_tonemapping: true,
                allows_storage_textures: false,
                max_texture_dimension_2d: 4096,
                prefer_low_power_adapter: true,
                hud_label: "WEBGL2",
            },
            Self::WebGpu => WebBackendSafetyProfile {
                requires_aces_fitted_tonemapping: true,
                allows_storage_textures: true,
                max_texture_dimension_2d: 8192,
                prefer_low_power_adapter: false,
                hud_label: "WEBGPU",
            },
            Self::Headless => WebBackendSafetyProfile {
                requires_aces_fitted_tonemapping: false,
                allows_storage_textures: false,
                max_texture_dimension_2d: 2048,
                prefer_low_power_adapter: true,
                hud_label: "HEADLESS",
            },
        }
    }
}

/// Returns the browser graphics backend compiled into this build.
///
/// When both `webgpu` and `webgl2` features are enabled, prefers `WebGpu`
/// because Bevy `0.20.1` initializes WebGPU first when both are present.
#[must_use]
pub const fn active_render_backend() -> WebRenderBackend {
    if cfg!(feature = "webgpu") {
        WebRenderBackend::WebGpu
    } else if cfg!(feature = "webgl2") {
        WebRenderBackend::WebGl2
    } else {
        WebRenderBackend::Headless
    }
}

/// Errors emitted by `ef-bevy-web-app` configuration, mounting, or mobile shell bridging.
#[derive(Debug, Error)]
pub enum BevyWebAppError {
    /// Invalid canvas selector, dimensions, or launch parameters.
    #[error("invalid runner configuration: {0}")]
    InvalidConfig(String),
    /// Missing browser DOM object or `<canvas>` mount point.
    #[error("browser canvas unavailable for selector `{selector}`: {reason}")]
    CanvasUnavailable { selector: String, reason: String },
    /// Underlying `ef-mobile-touch-shell` validation failure.
    #[error("mobile touch shell error: {0}")]
    MobileShell(#[from] MobileShellError),
}

/// Unified typed configuration for mounting the Bevy `0.20.1` Arena client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BevyWebAppConfig {
    /// Window / browser tab title.
    pub title: String,
    /// CSS selector for the HTML canvas element on WASM targets.
    pub canvas_selector: String,
    /// Initial logical viewport width in pixels.
    pub width: u32,
    /// Initial logical viewport height in pixels.
    pub height: u32,
    /// Whether the browser canvas automatically tracks its parent element dimensions.
    pub fit_canvas_to_parent: bool,
    /// Whether browser default event handling (scroll, context menu, arrows) is suppressed.
    pub prevent_default_event_handling: bool,
    /// Upper clamp for device pixel ratio in basis points (`10_000..=40_000`, default `20_000`).
    #[serde(default = "default_max_dpr_bps")]
    pub max_dpr_bps: u32,
    /// Target platform profile controlling window mode and touch bridge behavior.
    pub platform: PlatformTarget,
    /// Preferred browser graphics backend metadata.
    pub render_backend: WebRenderBackend,
    /// Arena launch configuration (browser WASM defaults to [`ArenaGuiLaunchConfig::SoloVsBots`]).
    pub arena_launch: ArenaGuiLaunchConfig,
    /// Initial mobile viewport geometry and safe-area insets.
    pub mobile_viewport: ViewportMetrics,
    /// Ergonomic handedness for one-thumb Phase Ring layout.
    pub handedness: Handedness,
    /// Initial thermal/battery frame pacing preference.
    pub frame_pacer_mode: FramePacerMode,
}

impl Default for BevyWebAppConfig {
    fn default() -> Self {
        let platform = PlatformTarget::current();
        let mobile_viewport = match platform {
            PlatformTarget::MobileTouch => ViewportMetrics::phone_landscape_default(),
            PlatformTarget::BrowserWasm | PlatformTarget::Desktop => ViewportMetrics {
                width_px: DEFAULT_WINDOW_WIDTH,
                height_px: DEFAULT_WINDOW_HEIGHT,
                dpi_scale_bps: 10_000,
                hinge_width_px: 0,
                insets: SafeAreaInsets::default(),
            },
        };
        Self {
            title: DEFAULT_WINDOW_TITLE.to_owned(),
            canvas_selector: DEFAULT_CANVAS_SELECTOR.to_owned(),
            width: DEFAULT_WINDOW_WIDTH,
            height: DEFAULT_WINDOW_HEIGHT,
            fit_canvas_to_parent: true,
            prevent_default_event_handling: true,
            max_dpr_bps: DEFAULT_MAX_DPR_BPS,
            platform,
            render_backend: active_render_backend(),
            arena_launch: ArenaGuiLaunchConfig::default(),
            mobile_viewport,
            handedness: Handedness::RightHanded,
            frame_pacer_mode: FramePacerMode::Balanced60,
        }
    }
}

impl BevyWebAppConfig {
    /// Creates a Browser WASM solo-vs-bots configuration targeting `#bevy-canvas`.
    #[must_use]
    pub fn browser_wasm_solo() -> Self {
        Self {
            platform: PlatformTarget::BrowserWasm,
            render_backend: active_render_backend(),
            ..Self::default()
        }
    }

    /// Creates a touch-first mobile configuration with safe-area insets enabled.
    #[must_use]
    pub fn mobile_touch_default() -> Self {
        let mobile_viewport = ViewportMetrics::phone_landscape_default();
        Self {
            platform: PlatformTarget::MobileTouch,
            width: mobile_viewport.width_px,
            height: mobile_viewport.height_px,
            mobile_viewport,
            ..Self::default()
        }
    }

    /// Validates configuration invariants before creating a Bevy `App`.
    pub fn validate(&self) -> Result<(), BevyWebAppError> {
        if self.title.trim().is_empty() {
            return Err(BevyWebAppError::InvalidConfig(
                "window title must not be empty".to_owned(),
            ));
        }
        if self.width == 0 || self.height == 0 {
            return Err(BevyWebAppError::InvalidConfig(
                "viewport width and height must be > 0".to_owned(),
            ));
        }
        if !(DEFAULT_MIN_DPR_BPS..=ABSOLUTE_MAX_DPR_BPS).contains(&self.max_dpr_bps) {
            return Err(BevyWebAppError::InvalidConfig(format!(
                "max_dpr_bps {} must be in {}..={}",
                self.max_dpr_bps, DEFAULT_MIN_DPR_BPS, ABSOLUTE_MAX_DPR_BPS
            )));
        }
        assert_ascii_hud_label(&self.title)?;
        if matches!(self.platform, PlatformTarget::BrowserWasm) {
            let Some(element_id) = self.canvas_selector.strip_prefix('#') else {
                return Err(BevyWebAppError::InvalidConfig(format!(
                    "canvas_selector `{}` must start with '#'",
                    self.canvas_selector
                )));
            };
            if element_id.is_empty()
                || !element_id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(BevyWebAppError::InvalidConfig(format!(
                    "canvas_selector `{}` must contain a valid ASCII element id",
                    self.canvas_selector
                )));
            }
        }
        if matches!(self.platform, PlatformTarget::BrowserWasm)
            && !matches!(self.arena_launch, ArenaGuiLaunchConfig::SoloVsBots { .. })
        {
            return Err(BevyWebAppError::InvalidConfig(
                "Browser WASM runner supports SoloVsBots directly without std::net TCP".to_owned(),
            ));
        }
        Ok(())
    }

    /// Returns the element ID portion of `canvas_selector` without the leading `#`.
    #[must_use]
    pub fn canvas_element_id(&self) -> &str {
        self.canvas_selector
            .strip_prefix('#')
            .unwrap_or(&self.canvas_selector)
    }
}
