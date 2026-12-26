#![forbid(unsafe_code)]
//! Target platform capability matrix covering Linux (`x11`/`wayland`), macOS,
//! Windows, and WebAssembly (`/elysianfields`, `wasm32-unknown-unknown`).
//!
//! Windowing backend features (such as Linux `x11` and `wayland`) are documented
//! here for host binary crates without pulling platform-only dependencies into
//! the `wasm32`-clean bridge crate itself.

use ef_playable_shell::RenderBudgetTier;
use ef_render_viewport_plan::PlatformRenderTarget;
use serde::{Deserialize, Serialize};

/// Canonical interactive deployment targets supported by Elysian Fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetPlatform {
    /// Linux desktop (`x11` / `wayland` notes; Vulkan `wgpu` backend).
    Linux,
    /// macOS desktop (AppKit; Metal `wgpu` backend).
    MacOs,
    /// Windows desktop (Win32; DirectX 12 / Vulkan `wgpu` backend).
    Windows,
    /// WebAssembly browser delivery (`wasm32-unknown-unknown`, `/elysianfields`).
    WebAssembly,
}

impl TargetPlatform {
    /// All four supported targets in deterministic order.
    pub const ALL: [Self; 4] = [Self::Linux, Self::MacOs, Self::Windows, Self::WebAssembly];

    /// Stable target identifier label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Linux => "Linux Desktop",
            Self::MacOs => "macOS Desktop",
            Self::Windows => "Windows Desktop",
            Self::WebAssembly => "WebAssembly (/elysianfields)",
        }
    }

    /// Rust target triple example or canonical identifier.
    #[must_use]
    pub const fn triple_hint(self) -> &'static str {
        match self {
            Self::Linux => "x86_64-unknown-linux-gnu",
            Self::MacOs => "aarch64-apple-darwin",
            Self::Windows => "x86_64-pc-windows-msvc",
            Self::WebAssembly => "wasm32-unknown-unknown",
        }
    }
}

/// Complete capability and launch contract for one deployment target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlatformSupportEntry {
    /// Target platform discriminant.
    pub platform: TargetPlatform,
    /// Rust target triple hint.
    pub target_triple: String,
    /// Primary GPU API backend(s) via `wgpu 30.0.2`.
    pub gpu_backends: Vec<String>,
    /// Native/browser windowing backend(s).
    pub windowing_backends: Vec<String>,
    /// Recommended Bevy Cargo feature notes for final host binaries.
    pub host_bevy_features_note: String,
    /// Renderer target profile from `ef-render-viewport-plan`.
    pub render_target: PlatformRenderTarget,
    /// Streaming upload budget tier from `ef-playable-shell`.
    pub streaming_budget_tier: RenderBudgetTier,
    /// Maximum per-frame streaming upload allowance in bytes.
    pub max_upload_bytes_per_frame: u64,
    /// Asset mount path (e.g. `"/elysianfields"` for Wasm builds).
    pub mount_path: Option<String>,
    /// Native AccessKit bridge used for screen readers.
    pub accesskit_bridge: String,
    /// Build/launch caveats documented for operators.
    pub notes: String,
}

/// Returns the authoritative 4-target platform matrix for the interactive client.
#[must_use]
pub fn target_platform_matrix() -> Vec<PlatformSupportEntry> {
    vec![
        PlatformSupportEntry {
            platform: TargetPlatform::Linux,
            target_triple: TargetPlatform::Linux.triple_hint().to_owned(),
            gpu_backends: vec!["Vulkan".to_owned(), "GL (fallback)".to_owned()],
            windowing_backends: vec!["x11".to_owned(), "wayland".to_owned()],
            host_bevy_features_note:
                "Enable `x11` and/or `wayland`, `wayland-dlopen`, `wayland-csd-adwaita-notitle` in the host desktop crate only (avoid `wayland-csd-adwaita` which pulls unmaintained `ttf-parser`)."
                    .to_owned(),
            render_target: PlatformRenderTarget::DesktopHardwareRt,
            streaming_budget_tier: RenderBudgetTier::Desktop,
            max_upload_bytes_per_frame: RenderBudgetTier::Desktop.max_upload_bytes_per_frame(),
            mount_path: None,
            accesskit_bridge: "AT-SPI via accesskit_unix".to_owned(),
            notes: "Headless CI runs without windowing features; `ef-live-window-bridge` itself stays feature-minimal and `wasm32`-clean."
                .to_owned(),
        },
        PlatformSupportEntry {
            platform: TargetPlatform::MacOs,
            target_triple: TargetPlatform::MacOs.triple_hint().to_owned(),
            gpu_backends: vec!["Metal".to_owned()],
            windowing_backends: vec!["AppKit (winit)".to_owned()],
            host_bevy_features_note:
                "Default native Bevy windowing features map directly to AppKit/Metal with no Linux display feature flags."
                    .to_owned(),
            render_target: PlatformRenderTarget::DesktopHardwareRt,
            streaming_budget_tier: RenderBudgetTier::Desktop,
            max_upload_bytes_per_frame: RenderBudgetTier::Desktop.max_upload_bytes_per_frame(),
            mount_path: None,
            accesskit_bridge: "VoiceOver / NSAccessibility via accesskit_macos".to_owned(),
            notes: "MSL 2.1 output is validated offline via `naga 30.0.2` inside `ef-shader-lab`."
                .to_owned(),
        },
        PlatformSupportEntry {
            platform: TargetPlatform::Windows,
            target_triple: TargetPlatform::Windows.triple_hint().to_owned(),
            gpu_backends: vec!["DX12".to_owned(), "Vulkan".to_owned()],
            windowing_backends: vec!["Win32 (winit)".to_owned()],
            host_bevy_features_note:
                "Default native Bevy windowing features target Win32 with DX12 primary and Vulkan fallback."
                    .to_owned(),
            render_target: PlatformRenderTarget::DesktopHardwareRt,
            streaming_budget_tier: RenderBudgetTier::Desktop,
            max_upload_bytes_per_frame: RenderBudgetTier::Desktop.max_upload_bytes_per_frame(),
            mount_path: None,
            accesskit_bridge: "UI Automation via accesskit_windows".to_owned(),
            notes: "SPIR-V 1.0 and WGSL outputs verified offline under `Capabilities::empty()`."
                .to_owned(),
        },
        PlatformSupportEntry {
            platform: TargetPlatform::WebAssembly,
            target_triple: TargetPlatform::WebAssembly.triple_hint().to_owned(),
            gpu_backends: vec!["WebGPU".to_owned(), "WebGL2 (fallback)".to_owned()],
            windowing_backends: vec!["HTML5 Canvas (web-sys / winit)".to_owned()],
            host_bevy_features_note:
                "Compile with `--target wasm32-unknown-unknown` and zero Linux windowing features; release profile uses `strip = \"symbols\"` and `lto = \"thin\"`."
                    .to_owned(),
            render_target: PlatformRenderTarget::BrowserWebGpuPbr,
            streaming_budget_tier: RenderBudgetTier::MobileWebGpu,
            max_upload_bytes_per_frame: RenderBudgetTier::MobileWebGpu.max_upload_bytes_per_frame(),
            mount_path: Some("/elysianfields".to_owned()),
            accesskit_bridge: "ARIA DOM bridge via web/elysianfields/a11y-bridge.js".to_owned(),
            notes: "Static bundle mounted at `/elysianfields` using KTX2 textures (<= 2048x2048) and <= 1.5 MiB/frame upload cap."
                .to_owned(),
        },
    ]
}

/// Returns the compile-time [`TargetPlatform`] hint for the active build target.
#[must_use]
pub const fn current_platform_hint() -> TargetPlatform {
    #[cfg(target_arch = "wasm32")]
    {
        TargetPlatform::WebAssembly
    }
    #[cfg(all(not(target_arch = "wasm32"), target_os = "macos"))]
    {
        TargetPlatform::MacOs
    }
    #[cfg(all(not(target_arch = "wasm32"), target_os = "windows"))]
    {
        TargetPlatform::Windows
    }
    #[cfg(all(
        not(target_arch = "wasm32"),
        not(target_os = "macos"),
        not(target_os = "windows")
    ))]
    {
        TargetPlatform::Linux
    }
}
