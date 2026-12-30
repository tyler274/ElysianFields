#![forbid(unsafe_code)]
//! Clean-room pure-Rust zero-restart settings, profiled VRAM budget estimator,
//! FPS bottleneck predictor, auto-tuner, and 15-second display revert failsafe.
//!
//! Designed to be headless-safe, `wasm32`-clean, and dependency-light (`serde`,
//! `serde_json`, `thiserror`) so Bevy desktop, web, mobile, and CLI tooling can
//! share one authoritative settings and hardware-budget contract.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod dlss5_hot_reload_and_vram_budget;
pub mod kani_proofs;
pub mod revert_timer;
pub mod settings;
pub mod vram_estimator;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    LiveSettingsBevyPlugin, LiveSettingsRes, LiveSettingsSystems, RevertBannerView,
    SettingsChangedEvent, SettingsCommandEvent, SettingsTab, SplitScreenSettingsUiModel,
    SplitScreenViewportMeta, VramBarSegment, VramBarView, apply_live_settings_system,
    build_split_screen_ui_model, handle_settings_input_system, recompute_vram_estimate_system,
    tick_revert_timer_system,
};
pub use dlss5_hot_reload_and_vram_budget::{
    BASE_SCENE_VRAM_MIB, CHANGE_FLAG_AUTO_PASS, CHANGE_FLAG_DECKLIST_VIS, CHANGE_FLAG_NEURAL_MODE,
    CHANGE_FLAG_RT_AUDIO, CHANGE_FLAG_STYLE_LOCK, Dlss5NeuralMode, GpuVramTier, HotReloadError,
    HotReloadPlan, HotReloadSettingsSnapshot, LiveVramTierReport, MAX_HOT_RELOAD_STYLE_LOCK_BPS,
    NEURAL_PT_VRAM_COST_MIB, OS_VRAM_HEADROOM_BPS, RAYTRACED_AUDIO_VRAM_COST_MIB,
    VramClampDecision, VramTierSummaryRow, build_zero_restart_vram_report,
    evaluate_dlss5_vram_budget, hot_reload_snapshot_digest, plan_dlss5_hot_reload,
    summarize_vram_tiers_report,
};
pub use kani_proofs::LIVE_SETTINGS_KANI_HARNESS_COUNT;
pub use revert_timer::{
    DEFAULT_REVERT_TIMEOUT_S, DisplayRevertGuard, RevertEvent, RevertState, step_remaining_s,
};
pub use settings::{
    ApplyMode, AudioSettings, CardArtResolution, CardArtSettings, CardArtStylePreference,
    DecklistVisibility, DisplaySettings, GameSettingsV1, GraphicsPreset, GraphicsSettings, HairLod,
    KineticMenuStyle, ListeningMode, MAX_CARD_ART_CACHE_MIB, MAX_FONT_SCALE, MAX_RENDER_SCALE,
    MAX_VOLUME_DB, MIN_CARD_ART_CACHE_MIB, MIN_FONT_SCALE, MIN_RENDER_SCALE, MIN_VOLUME_DB,
    MsaaMode, PresentMode, QualityTier, RayTracingTier, RaytracedAcousticsTier,
    SETTINGS_SCHEMA_VERSION, SettingCategory, SettingChangePlan, SettingsEnvelope, SettingsError,
    Upscaler, UpscalerMode, UxSettings, VALID_TARGET_FPS, VolumetricFogQuality,
    WeatherWetnessQuality, WindowMode, all_setting_keys, fnv1a_64,
};
pub use vram_estimator::{
    BottleneckKind, CostTier, FpsImpactEstimate, HardwarePreset, HardwareProfile,
    MAX_ESTIMATED_FPS, MIN_ESTIMATED_FPS, SettingFpsDelta, VramBudgetBreakdown, VramStatus,
    clamp_estimated_fps, classify_vram_status, estimate_fps, estimate_vram, recommend_settings,
};
