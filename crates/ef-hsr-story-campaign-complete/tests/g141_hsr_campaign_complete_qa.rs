//! Wave G141 QA integration tests for `ef-hsr-story-campaign-complete`.
//!
//! Covers chapter-indexed spoiler firewall enforcement (using `concat!`),
//! Commercial narrator fallback UUID routing (`00613a3b-6460-4b4c-81df-13b06418310e`),
//! weather/acoustic/thunder stage atmosphere bounds across all 51 acts, and
//! deterministic campaign digests.
#![forbid(unsafe_code)]

use ef_audio_director::{CANONICAL_NARRATOR_FALLBACK_ID, DistributionProfile};
use ef_hsr_story_campaign_complete::{
    CampaignCompleteError, CampaignProgressionState, LATE_V4_FORBIDDEN_ALIAS_HASH, STAGE_BPS_SCALE,
    STAGE_MAX_RT60_MS, STAGE_MIN_RT60_MS, STAGE_REDUCED_MOTION_MAX_FLASH_BPS,
    STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS, StageAtmosphereBundle, StageWeatherPreset,
    StageWeatherProfile, StoryWorldStage, acoustics_for_stage, build_campaign_catalog,
    check_stage_firewall_and_acoustics, check_stage_thunder_bounds,
    check_volume_metadata_spoiler_safe, compile_all_boss_bindings, contains_forbidden_token_hash,
    probe_unbacked_commercial_block, report_is_fail_closed_blocked, resolve_all_stage_atmospheres,
    resolve_stage_narrator_voice_id, run_story_campaign_complete_showcase,
    sanitize_stage_caption_for_book, text_passes_stage_spoiler_firewall, weather_for_stage,
};
use ef_voice_cast_bridge::{OfflineVoiceManifest, PronunciationLexicon};

const COMMERCIAL_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn chapter_indexed_firewall_blocks_books_1_to_4b_and_unlocks_book_5a() {
    let catalog = build_campaign_catalog().expect("campaign catalog valid");
    let state = CampaignProgressionState::new_book_one(&catalog).expect("init book 1");
    let audit = state
        .audit_full_campaign_firewall(&catalog, &[])
        .expect("canonical early volumes and cards must be clean");
    assert!(audit.passed);
    assert_eq!(audit.violations, 0);
    assert!(audit.early_volumes_checked > 0);
    assert!(audit.early_cards_checked > 0);

    let plain = concat!("ni", "hilux");
    let leetspeak = concat!("n1", "h1", "lux");
    let zw_split = format!("{}\u{200B}{}", "ni", "hilux");
    let fullwidth = "\u{FF2E}\u{FF29}\u{FF28}\u{FF29}\u{FF2C}\u{FF35}\u{FF38}";
    let samples = [plain, leetspeak, &zw_split, fullwidth];

    for sample in samples {
        assert!(contains_forbidden_token_hash(
            sample,
            &[LATE_V4_FORBIDDEN_ALIAS_HASH]
        ));
        for book in 0u32..=4 {
            assert!(!text_passes_stage_spoiler_firewall(book, sample));
            assert_eq!(
                sanitize_stage_caption_for_book(book, sample),
                "[redacted: future-arc alias gated]"
            );
        }
        assert!(text_passes_stage_spoiler_firewall(5, sample));
        assert_eq!(sanitize_stage_caption_for_book(5, sample), sample);
    }

    for vol in &catalog.volumes {
        if vol.is_early_spoiler_firewalled() {
            assert!(check_volume_metadata_spoiler_safe(vol, &[]).is_ok());
            let mut tainted = vol.clone();
            tainted.acts[0].title = format!("Prelude: {zw_split}");
            assert!(matches!(
                check_volume_metadata_spoiler_safe(&tainted, &[]),
                Err(CampaignCompleteError::SpoilerAliasLeak { .. })
            ));
        } else {
            let mut book5 = vol.clone();
            book5.synopsis = format!("Archive entry: {plain}");
            assert!(check_volume_metadata_spoiler_safe(&book5, &[]).is_ok());
        }
    }
}

#[test]
fn commercial_narrator_fallback_uuid_and_boss_bridge_licensing() {
    assert_eq!(CANONICAL_NARRATOR_FALLBACK_ID, COMMERCIAL_NARRATOR_UUID);
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::Commercial, "vb-clone", true),
        COMMERCIAL_NARRATOR_UUID
    );
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::Commercial, "   ", false),
        COMMERCIAL_NARRATOR_UUID
    );
    assert_eq!(
        resolve_stage_narrator_voice_id(DistributionProfile::NonCommercial, "vb-clone", true),
        "vb-clone"
    );
    // Documented current behavior: non-empty non-cloned Commercial voice IDs pass through.
    assert_eq!(
        resolve_stage_narrator_voice_id(
            DistributionProfile::Commercial,
            "licensed-studio-voice",
            false
        ),
        "licensed-studio-voice"
    );

    let catalog = build_campaign_catalog().expect("campaign catalog valid");
    let manifest = OfflineVoiceManifest::canonical();
    let lexicon = PronunciationLexicon::canonical();
    let bindings = compile_all_boss_bindings(
        &catalog,
        DistributionProfile::Commercial,
        &manifest,
        &lexicon,
    )
    .expect("commercial bindings must compile via narrator fallback");
    assert_eq!(bindings.len(), catalog.volumes.len());

    for binding in &bindings {
        assert!(binding.commercial_gate_report.passed);
        assert_eq!(binding.vfx_skip_blocking_ms, 0);
        assert_eq!(binding.theater_skip_duration_ms, 0);
        assert_eq!(binding.theater_skip_blocking_ms, 0);
        assert!(
            binding
                .resolved_voice_ids
                .iter()
                .all(|id| id == COMMERCIAL_NARRATOR_UUID)
        );
    }

    let blocked = probe_unbacked_commercial_block();
    assert!(report_is_fail_closed_blocked(&blocked));
}

#[test]
fn stage_atmosphere_weather_acoustics_and_thunder_bounds() {
    let all_presets = [
        StageWeatherPreset::Clear,
        StageWeatherPreset::Overcast,
        StageWeatherPreset::Drizzle,
        StageWeatherPreset::Downpour,
        StageWeatherPreset::Thunderstorm,
        StageWeatherPreset::DenseFog,
        StageWeatherPreset::Blizzard,
        StageWeatherPreset::AshStorm,
    ];
    for preset in all_presets {
        let wp = StageWeatherProfile::for_preset(preset);
        assert!(wp.rain_bps <= STAGE_BPS_SCALE);
        assert!(wp.snow_bps <= STAGE_BPS_SCALE);
        assert!(wp.ash_bps <= STAGE_BPS_SCALE);
        assert!(wp.fog_density_bps <= STAGE_BPS_SCALE);
        assert!(wp.wetness_target_bps <= STAGE_BPS_SCALE);
        assert!(wp.lightning_rate_mhz <= 5_000);
    }

    for stage in StoryWorldStage::ALL {
        let ac = acoustics_for_stage(stage);
        assert!(ac.is_valid());
        assert!(ac.outdoor_factor_bps <= STAGE_BPS_SCALE);
        for rt in ac.rt60_ms {
            assert!((STAGE_MIN_RT60_MS..=STAGE_MAX_RT60_MS).contains(&rt));
        }
        for abs in ac.absorption_bps {
            assert!(abs <= STAGE_BPS_SCALE);
        }
        let _calm = weather_for_stage(stage, false);
        let _boss = weather_for_stage(stage, true);
    }

    for book in 0u8..=6 {
        assert!(check_stage_firewall_and_acoustics(book));
    }
    for d_a in [0, 343, 480, 1_200, 50_000, u32::MAX] {
        for rm in [false, true] {
            assert!(check_stage_thunder_bounds(d_a, 10_000, u16::MAX, rm));
        }
    }

    let catalog = build_campaign_catalog().expect("campaign catalog valid");
    let bundles_rm = resolve_all_stage_atmospheres(&catalog, DistributionProfile::Commercial, true);
    let bundles_full =
        resolve_all_stage_atmospheres(&catalog, DistributionProfile::Commercial, false);
    assert_eq!(bundles_rm.len(), 51);
    assert_eq!(bundles_full.len(), 51);

    for (rm, full) in bundles_rm.iter().zip(bundles_full.iter()) {
        assert_eq!(rm.act_id, full.act_id);
        assert_eq!(rm.stage, full.stage);
        assert_eq!(rm.narrator_voice_id, COMMERCIAL_NARRATOR_UUID);
        assert_eq!(full.narrator_voice_id, COMMERCIAL_NARRATOR_UUID);
        assert!(rm.acoustics.is_valid());
        assert_eq!(rm.thunder_cue.is_some(), rm.weather.lightning_rate_mhz > 0);
        if let (Some(c_rm), Some(c_full)) = (rm.thunder_cue, full.thunder_cue) {
            assert_eq!(c_rm.delay_ms, c_full.delay_ms);
            assert!(c_rm.flash_peak_bps <= STAGE_REDUCED_MOTION_MAX_FLASH_BPS);
            assert!(c_rm.min_cooldown_ms >= STAGE_REDUCED_MOTION_MIN_COOLDOWN_MS);
            assert!(c_rm.flash_peak_bps <= c_full.flash_peak_bps);
        }
        assert!(text_passes_stage_spoiler_firewall(
            rm.book_ordinal,
            &rm.safe_caption
        ));
    }

    let json = serde_json::to_string(&bundles_rm).expect("serialize bundles");
    assert!(json.is_ascii());
    let decoded: Vec<StageAtmosphereBundle> =
        serde_json::from_str(&json).expect("round-trip bundles");
    assert_eq!(decoded, bundles_rm);
}

#[test]
fn complete_campaign_digest_and_json_bytes_are_deterministic() {
    let a = run_story_campaign_complete_showcase();
    let b = run_story_campaign_complete_showcase();
    assert_eq!(a.campaign_digest, b.campaign_digest);
    assert_eq!(a, b);
    assert_eq!(a.main_book_count, 7);
    assert_eq!(a.novella_count, 16);
    assert_eq!(a.total_act_count, 51);
    assert_eq!(a.total_card_count, 416);
    assert!(a.commercial_gate_passed);
    assert!(a.all_boss_skip_modes_zero_ms);

    let json_a = serde_json::to_string(&a).expect("serialize report a");
    let json_b = serde_json::to_string(&b).expect("serialize report b");
    assert_eq!(json_a, json_b);
    assert!(json_a.is_ascii());
    assert!(!json_a.to_ascii_lowercase().contains(concat!("ni", "hilux")));
}
