#![forbid(unsafe_code)]
//! Focused desktop GUI settings tests for zero-restart card-art style,
//! resolution, cache coverage summary, and VRAM budget integration.

use ef_arena_bevy_gui::desktop_hub::{
    DesktopModeHubResource, compute_settings_vram_budget_summary,
    format_card_art_cache_coverage_label,
};
use ef_live_settings::{CardArtResolution, CardArtSettings, CardArtStylePreference};

#[test]
fn desktop_hub_card_art_settings_update_coverage_and_vram_summary() {
    let mut hub = DesktopModeHubResource::new();
    assert_eq!(hub.card_art_settings, CardArtSettings::default());

    let default_label = format_card_art_cache_coverage_label(&hub.card_art_settings);
    assert!(default_label.contains("Hybrid"));
    assert!(default_label.contains("Normal"));
    assert!(default_label.contains("Zero-Restart"));

    hub.card_art_settings.art_style = CardArtStylePreference::ProceduralOffline;
    let proc_vram = compute_settings_vram_budget_summary(&hub);

    hub.card_art_settings.art_style = CardArtStylePreference::HsrGenerated;
    hub.card_art_settings.preferred_resolution = CardArtResolution::Large;
    hub.card_art_settings.cache_max_mib = 2048;
    let large_vram = compute_settings_vram_budget_summary(&hub);

    assert!(large_vram.total_estimated_mb > proc_vram.total_estimated_mb);
    let large_label = format_card_art_cache_coverage_label(&hub.card_art_settings);
    assert!(large_label.contains("HSR Generated"));
    assert!(large_label.contains("Large"));
    assert!(large_label.contains("2048 MiB"));
}
