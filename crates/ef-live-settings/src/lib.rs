#![forbid(unsafe_code)]
//! Clean-room pure-Rust zero-restart settings, profiled VRAM budget estimator,
//! FPS bottleneck predictor, auto-tuner, and 15-second display revert failsafe.
//!
//! Designed to be headless-safe, `wasm32`-clean, and dependency-light (`serde`,
//! `serde_json`, `thiserror`) so Bevy desktop, web, mobile, and CLI tooling can
//! share one authoritative settings and hardware-budget contract.

pub mod kani_proofs;
pub mod revert_timer;
pub mod settings;
pub mod vram_estimator;

pub use kani_proofs::LIVE_SETTINGS_KANI_HARNESS_COUNT;
pub use revert_timer::{
    DEFAULT_REVERT_TIMEOUT_S, DisplayRevertGuard, RevertEvent, RevertState, step_remaining_s,
};
pub use settings::{
    ApplyMode, AudioSettings, DecklistVisibility, DisplaySettings, GameSettingsV1, GraphicsPreset,
    GraphicsSettings, HairLod, KineticMenuStyle, ListeningMode, MAX_FONT_SCALE, MAX_RENDER_SCALE,
    MAX_VOLUME_DB, MIN_FONT_SCALE, MIN_RENDER_SCALE, MIN_VOLUME_DB, MsaaMode, PresentMode,
    QualityTier, RayTracingTier, RaytracedAcousticsTier, SETTINGS_SCHEMA_VERSION, SettingCategory,
    SettingChangePlan, SettingsEnvelope, SettingsError, Upscaler, UpscalerMode, UxSettings,
    VALID_TARGET_FPS, VolumetricFogQuality, WeatherWetnessQuality, WindowMode, all_setting_keys,
    fnv1a_64,
};
pub use vram_estimator::{
    BottleneckKind, CostTier, FpsImpactEstimate, HardwarePreset, HardwareProfile,
    MAX_ESTIMATED_FPS, MIN_ESTIMATED_FPS, SettingFpsDelta, VramBudgetBreakdown, VramStatus,
    clamp_estimated_fps, classify_vram_status, estimate_fps, estimate_vram, recommend_settings,
};
