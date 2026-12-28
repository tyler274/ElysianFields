#![forbid(unsafe_code)]
//! Launch profile types, resolution bounds, and display backend selectors for
//! unified desktop (`x11`/`wayland`, AppKit, Win32) and Wasm (`/elysianfields`) execution.

use ef_interactive_duel::{PlayMode, ScriptedAction, default_script_for_mode};
use ef_live_window_bridge::TargetPlatform;
use ef_playable_shell::{AudioDistributionMode, ColorVisionPreference, RenderBudgetTier};
use serde::{Deserialize, Serialize};

use crate::validation::{CANONICAL_WASM_SUBPATH, RunnerError};

/// Minimum permitted logical window width in pixels.
pub const MIN_WINDOW_WIDTH: u32 = 320;
/// Maximum permitted logical window width in pixels (8K UHD).
pub const MAX_WINDOW_WIDTH: u32 = 7_680;
/// Minimum permitted logical window height in pixels.
pub const MIN_WINDOW_HEIGHT: u32 = 240;
/// Maximum permitted logical window height in pixels (8K UHD).
pub const MAX_WINDOW_HEIGHT: u32 = 4_320;

/// Minimum allowed frame cap per bounded launch run.
pub const MIN_FRAME_CAP: u32 = 1;
/// Maximum allowed frame cap per bounded launch run.
pub const MAX_FRAME_CAP: u32 = 3_600;

/// Default seed shared with `ef-interactive-duel` showcase runs.
pub const DEFAULT_LAUNCH_SEED: u64 = 2026_1226;
/// Default player identifier for unified runner launches.
pub const DEFAULT_RUNNER_PLAYER_ID: &str = "stelle-runner";
/// Default desktop native window width.
pub const DEFAULT_DESKTOP_WIDTH: u32 = 1_280;
/// Default desktop native window height.
pub const DEFAULT_DESKTOP_HEIGHT: u32 = 720;
/// Default offscreen capture square dimension.
pub const DEFAULT_OFFSCREEN_DIM: u32 = 512;

/// Canonical launch profiles unifying desktop, offscreen GPU, Wasm, and scripted play modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchProfileKind {
    /// Native OS windowed application (Linux `x11`/`wayland`, macOS AppKit, Windows Win32).
    DesktopNativeWindow,
    /// Headless vertical-slice validation profile exercising shell, duel, and bridge.
    DesktopHeadlessSlice,
    /// Deterministic offscreen GPU capture profile (`512x512` default).
    DesktopRenderOffscreen,
    /// Static browser WebAssembly profile mounted at `/elysianfields` (`<= 1.5 MiB/frame`).
    WasmBrowserElysianFields,
    /// Deterministic scripted `InteractiveSession` playthrough profile.
    PlayModeScripted,
}

impl LaunchProfileKind {
    /// All five canonical launch profiles in deterministic order.
    pub const ALL: [Self; 5] = [
        Self::DesktopNativeWindow,
        Self::DesktopHeadlessSlice,
        Self::DesktopRenderOffscreen,
        Self::WasmBrowserElysianFields,
        Self::PlayModeScripted,
    ];

    /// Stable CLI/env slug identifier.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::DesktopNativeWindow => "desktop-native-window",
            Self::DesktopHeadlessSlice => "desktop-headless-slice",
            Self::DesktopRenderOffscreen => "desktop-render-offscreen",
            Self::WasmBrowserElysianFields => "wasm-browser-elysianfields",
            Self::PlayModeScripted => "play-mode-scripted",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::DesktopNativeWindow => "Desktop Native Window",
            Self::DesktopHeadlessSlice => "Desktop Headless Slice",
            Self::DesktopRenderOffscreen => "Desktop Render Offscreen",
            Self::WasmBrowserElysianFields => "Wasm Browser (/elysianfields)",
            Self::PlayModeScripted => "Play Mode Scripted",
        }
    }

    /// Parse a CLI or env slug into a [`LaunchProfileKind`].
    pub fn parse_slug(raw: &str) -> Result<Self, RunnerError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "desktop-native-window" | "desktop_native_window" | "native-window" => {
                Ok(Self::DesktopNativeWindow)
            }
            "desktop-headless-slice" | "desktop_headless_slice" | "headless-vertical-slice" => {
                Ok(Self::DesktopHeadlessSlice)
            }
            "desktop-render-offscreen" | "desktop_render_offscreen" | "render-offscreen" => {
                Ok(Self::DesktopRenderOffscreen)
            }
            "wasm-browser-elysianfields" | "wasm_browser_elysianfields" | "wasm-elysianfields" => {
                Ok(Self::WasmBrowserElysianFields)
            }
            "play-mode-scripted" | "play_mode_scripted" | "play-mode" => Ok(Self::PlayModeScripted),
            _ => Err(RunnerError::InvalidProfile {
                value: raw.to_owned(),
            }),
        }
    }

    /// Canonical [`RenderBudgetTier`] enforced for this profile.
    #[must_use]
    pub const fn render_budget_tier(self) -> RenderBudgetTier {
        match self {
            Self::WasmBrowserElysianFields => RenderBudgetTier::MobileWebGpu,
            Self::DesktopNativeWindow
            | Self::DesktopHeadlessSlice
            | Self::DesktopRenderOffscreen
            | Self::PlayModeScripted => RenderBudgetTier::Desktop,
        }
    }

    /// Default [`TargetPlatform`] hint for this profile.
    #[must_use]
    pub const fn default_platform(self) -> TargetPlatform {
        match self {
            Self::WasmBrowserElysianFields => TargetPlatform::WebAssembly,
            Self::DesktopNativeWindow
            | Self::DesktopHeadlessSlice
            | Self::DesktopRenderOffscreen
            | Self::PlayModeScripted => ef_live_window_bridge::current_platform_hint(),
        }
    }

    /// Whether this profile requires a validated `/elysianfields` subpath.
    #[must_use]
    pub const fn requires_wasm_subpath(self) -> bool {
        matches!(self, Self::WasmBrowserElysianFields)
    }

    /// Whether this profile creates a live native OS window.
    #[must_use]
    pub const fn expects_native_window(self) -> bool {
        matches!(self, Self::DesktopNativeWindow)
    }
}

/// Logical window or offscreen render target resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WindowResolution {
    /// Width in logical pixels (`320..=7680`).
    pub width: u32,
    /// Height in logical pixels (`240..=4320`).
    pub height: u32,
}

impl WindowResolution {
    /// Constructs a new resolution descriptor without validating bounds.
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// Validates that width and height lie strictly inside safe desktop/Wasm bounds.
    pub fn validate(self) -> Result<(), RunnerError> {
        let valid_w = (MIN_WINDOW_WIDTH..=MAX_WINDOW_WIDTH).contains(&self.width);
        let valid_h = (MIN_WINDOW_HEIGHT..=MAX_WINDOW_HEIGHT).contains(&self.height);
        if !valid_w || !valid_h {
            return Err(RunnerError::InvalidResolution {
                width: self.width,
                height: self.height,
                min_width: MIN_WINDOW_WIDTH,
                max_width: MAX_WINDOW_WIDTH,
                min_height: MIN_WINDOW_HEIGHT,
                max_height: MAX_WINDOW_HEIGHT,
            });
        }
        Ok(())
    }

    /// Parses `<width>x<height>` (case-insensitive `x`) into a validated [`WindowResolution`].
    pub fn parse(raw: &str) -> Result<Self, RunnerError> {
        let normalized = raw.trim().to_ascii_lowercase();
        let (w_str, h_str) =
            normalized
                .split_once('x')
                .ok_or_else(|| RunnerError::InvalidFlagValue {
                    flag: "--resolution".to_owned(),
                    value: raw.to_owned(),
                    reason: "expected `<width>x<height>`".to_owned(),
                })?;
        if w_str.is_empty()
            || !w_str.bytes().all(|b| b.is_ascii_digit())
            || h_str.is_empty()
            || !h_str.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(RunnerError::InvalidFlagValue {
                flag: "--resolution".to_owned(),
                value: raw.to_owned(),
                reason: "width and height must be unsigned ASCII decimal integers".to_owned(),
            });
        }
        let width = w_str
            .parse::<u32>()
            .map_err(|err| RunnerError::InvalidFlagValue {
                flag: "--resolution".to_owned(),
                value: raw.to_owned(),
                reason: format!("width must be a positive integer ({err})"),
            })?;
        let height = h_str
            .parse::<u32>()
            .map_err(|err| RunnerError::InvalidFlagValue {
                flag: "--resolution".to_owned(),
                value: raw.to_owned(),
                reason: format!("height must be a positive integer ({err})"),
            })?;
        let res = Self::new(width, height);
        res.validate()?;
        Ok(res)
    }
}

/// Requested windowing/display backend preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisplayBackendPreference {
    /// Choose the platform default display backend automatically.
    Auto,
    /// Linux X11 backend (`bevy/x11`).
    X11,
    /// Linux Wayland backend (`bevy/wayland`).
    Wayland,
    /// macOS AppKit backend.
    AppKit,
    /// Windows Win32 backend.
    Win32,
    /// Browser HTML5 Canvas backend under `/elysianfields`.
    WebCanvas,
    /// Explicit headless execution with no OS display connection.
    Headless,
}

impl DisplayBackendPreference {
    /// Parse a CLI/env slug into a [`DisplayBackendPreference`].
    pub fn parse_slug(raw: &str) -> Result<Self, RunnerError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "x11" => Ok(Self::X11),
            "wayland" => Ok(Self::Wayland),
            "appkit" => Ok(Self::AppKit),
            "win32" => Ok(Self::Win32),
            "web-canvas" | "web_canvas" | "canvas" => Ok(Self::WebCanvas),
            "headless" => Ok(Self::Headless),
            _ => Err(RunnerError::InvalidDisplayBackend {
                value: raw.to_owned(),
            }),
        }
    }
}

/// Validated configuration uniting CLI args, env overrides, and platform budget caps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LaunchConfig {
    /// Active launch profile.
    pub profile: LaunchProfileKind,
    /// Target deployment platform.
    pub platform: TargetPlatform,
    /// Windowing/display backend preference.
    pub display_backend: DisplayBackendPreference,
    /// Interactive duel play mode selected for the run.
    pub play_mode: PlayMode,
    /// Deterministic RNG/session seed.
    pub seed: u64,
    /// Logical window or offscreen render target resolution.
    pub resolution: WindowResolution,
    /// Bounded frame count cap (`1..=3600`).
    pub max_frames: u32,
    /// Per-frame streaming upload cap in bytes (`1..=tier.max_upload_bytes_per_frame()`).
    pub frame_upload_budget_bytes: u64,
    /// Browser mount subpath (required and strictly validated under `/elysianfields` for Wasm).
    pub subpath: Option<String>,
    /// Scripted action sequence executed in `PlayModeScripted` (and deterministic fallback runs).
    pub script_actions: Vec<ScriptedAction>,
    /// Audio distribution licensing mode.
    pub audio_mode: AudioDistributionMode,
    /// Active WCAG color-vision preference.
    pub color_vision: ColorVisionPreference,
    /// Whether flat tactical clarity presentation starts enabled.
    pub flat_tactical_clarity: bool,
    /// Instant skip blocking latency (`0` required; any non-zero value fails closed).
    pub skip_latency_ms: u64,
    /// Non-empty player identifier stamped into `SaveProfileV1`.
    pub player_id: String,
}

impl LaunchConfig {
    /// Builds a valid default configuration for `profile`.
    #[must_use]
    pub fn default_for_profile(profile: LaunchProfileKind) -> Self {
        let tier = profile.render_budget_tier();
        let platform = match profile {
            LaunchProfileKind::WasmBrowserElysianFields => TargetPlatform::WebAssembly,
            LaunchProfileKind::DesktopNativeWindow => {
                // Default desktop native window to Linux on non-macOS/non-Windows or host hint;
                // if compiled under wasm32, fall back to Linux so native profile stays coherent.
                match ef_live_window_bridge::current_platform_hint() {
                    TargetPlatform::WebAssembly => TargetPlatform::Linux,
                    other => other,
                }
            }
            LaunchProfileKind::DesktopHeadlessSlice
            | LaunchProfileKind::DesktopRenderOffscreen
            | LaunchProfileKind::PlayModeScripted => ef_live_window_bridge::current_platform_hint(),
        };

        let display_backend = match profile {
            LaunchProfileKind::DesktopNativeWindow => DisplayBackendPreference::Auto,
            LaunchProfileKind::WasmBrowserElysianFields => DisplayBackendPreference::WebCanvas,
            LaunchProfileKind::DesktopHeadlessSlice
            | LaunchProfileKind::DesktopRenderOffscreen
            | LaunchProfileKind::PlayModeScripted => DisplayBackendPreference::Headless,
        };

        let resolution = match profile {
            LaunchProfileKind::DesktopRenderOffscreen => {
                WindowResolution::new(DEFAULT_OFFSCREEN_DIM, DEFAULT_OFFSCREEN_DIM)
            }
            LaunchProfileKind::DesktopNativeWindow
            | LaunchProfileKind::DesktopHeadlessSlice
            | LaunchProfileKind::WasmBrowserElysianFields
            | LaunchProfileKind::PlayModeScripted => {
                WindowResolution::new(DEFAULT_DESKTOP_WIDTH, DEFAULT_DESKTOP_HEIGHT)
            }
        };

        let subpath = if profile.requires_wasm_subpath() {
            Some(CANONICAL_WASM_SUBPATH.to_owned())
        } else {
            None
        };

        let play_mode = match profile {
            LaunchProfileKind::DesktopNativeWindow => PlayMode::Commander,
            LaunchProfileKind::DesktopHeadlessSlice => PlayMode::Story,
            LaunchProfileKind::DesktopRenderOffscreen => PlayMode::Stage3d,
            LaunchProfileKind::WasmBrowserElysianFields => PlayMode::Tutorial,
            LaunchProfileKind::PlayModeScripted => PlayMode::Tutorial,
        };

        let max_frames = match profile {
            LaunchProfileKind::DesktopNativeWindow => 6,
            LaunchProfileKind::DesktopHeadlessSlice => 4,
            LaunchProfileKind::DesktopRenderOffscreen => 3,
            LaunchProfileKind::WasmBrowserElysianFields => 5,
            LaunchProfileKind::PlayModeScripted => 6,
        };

        let script_actions = if matches!(profile, LaunchProfileKind::PlayModeScripted) {
            default_script_for_mode(play_mode)
        } else {
            Vec::new()
        };

        Self {
            profile,
            platform,
            display_backend,
            play_mode,
            seed: DEFAULT_LAUNCH_SEED,
            resolution,
            max_frames,
            frame_upload_budget_bytes: tier.max_upload_bytes_per_frame(),
            subpath,
            script_actions,
            audio_mode: AudioDistributionMode::Commercial,
            color_vision: ColorVisionPreference::Standard,
            flat_tactical_clarity: matches!(profile, LaunchProfileKind::DesktopRenderOffscreen),
            skip_latency_ms: 0,
            player_id: DEFAULT_RUNNER_PLAYER_ID.to_owned(),
        }
    }
}
