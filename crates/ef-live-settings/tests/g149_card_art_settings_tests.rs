#![forbid(unsafe_code)]
//! Integration tests for `CardArtSettings`, backward-compatible JSON loading,
//! zero-restart plans, VRAM atlas contribution, and Kani invariant helpers.

use ef_live_settings::kani_proofs::check_vram_sum_invariant;
use ef_live_settings::{
    ApplyMode, CardArtResolution, CardArtSettings, CardArtStylePreference, GameSettingsV1,
    HardwarePreset, HardwareProfile, MAX_CARD_ART_CACHE_MIB, MIN_CARD_ART_CACHE_MIB,
    all_setting_keys, estimate_vram,
};

#[test]
fn card_art_settings_zero_restart_and_backward_compat_json() {
    let keys = all_setting_keys();
    assert_eq!(keys.len(), 37);
    for key in [
        "card_art.art_style",
        "card_art.preferred_resolution",
        "card_art.prefer_alternate_printings",
        "card_art.cache_max_mib",
        "card_art.auto_fallback_procedural",
    ] {
        assert!(keys.contains(&key), "missing key {key}");
    }

    // Legacy saved JSON missing the `card_art` object must deserialize cleanly to defaults.
    let full = GameSettingsV1::default();
    let mut val = serde_json::to_value(&full).expect("to_value");
    let _ = val.as_object_mut().expect("object").remove("card_art");
    let legacy: GameSettingsV1 = serde_json::from_value(val).expect("backward compat decode");
    assert_eq!(legacy.card_art, CardArtSettings::default());

    let mut updated = GameSettingsV1::default();
    updated.card_art.art_style = CardArtStylePreference::HsrGenerated;
    updated.card_art.preferred_resolution = CardArtResolution::Large;
    updated.card_art.prefer_alternate_printings = true;
    updated.card_art.cache_max_mib = 1024;
    updated.card_art.auto_fallback_procedural = false;

    let plans = full.requires_restart(&updated);
    assert_eq!(plans.len(), 5);
    assert!(
        plans
            .iter()
            .all(|p| !p.requires_app_restart && p.apply_mode == ApplyMode::HotApply)
    );

    // Save/load checksummed envelope round-trip.
    let saved = updated.save_to_string().expect("save");
    let loaded = GameSettingsV1::load_from_string(&saved).expect("load");
    assert_eq!(loaded.card_art, updated.card_art);
}

#[test]
fn card_art_cache_bounds_and_vram_atlas_monotonicity() {
    let mut too_low = GameSettingsV1::default();
    too_low.card_art.cache_max_mib = MIN_CARD_ART_CACHE_MIB - 1;
    assert!(too_low.validate().is_err());
    assert_eq!(
        too_low.sanitized().card_art.cache_max_mib,
        MIN_CARD_ART_CACHE_MIB
    );

    let mut too_high = GameSettingsV1::default();
    too_high.card_art.cache_max_mib = MAX_CARD_ART_CACHE_MIB + 1;
    assert!(too_high.validate().is_err());
    assert_eq!(
        too_high.sanitized().card_art.cache_max_mib,
        MAX_CARD_ART_CACHE_MIB
    );

    let hw = HardwareProfile::from_preset(HardwarePreset::MidRange_8Gb);

    let mut proc_cfg = GameSettingsV1::default();
    proc_cfg.card_art.art_style = CardArtStylePreference::ProceduralOffline;
    let mut small_cfg = GameSettingsV1::default();
    small_cfg.card_art.preferred_resolution = CardArtResolution::Small;
    let mut large_cfg = GameSettingsV1::default();
    large_cfg.card_art.preferred_resolution = CardArtResolution::Large;
    large_cfg.card_art.cache_max_mib = 2048;

    let v_proc = estimate_vram(&hw, &proc_cfg);
    let v_small = estimate_vram(&hw, &small_cfg);
    let v_large = estimate_vram(&hw, &large_cfg);

    assert_eq!(v_proc.total_estimated_mb, v_proc.sum_segments());
    assert_eq!(v_small.total_estimated_mb, v_small.sum_segments());
    assert_eq!(v_large.total_estimated_mb, v_large.sum_segments());
    assert!(v_proc.card_art_atlas_mb < v_small.card_art_atlas_mb);
    assert!(v_small.card_art_atlas_mb < v_large.card_art_atlas_mb);
    assert!(check_vram_sum_invariant(
        &large_cfg,
        hw.available_budget_mb(),
        hw.is_discrete
    ));
}
