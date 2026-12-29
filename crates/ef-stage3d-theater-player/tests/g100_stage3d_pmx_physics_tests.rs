#![cfg(feature = "bevy-plugin")]

use std::path::PathBuf;

use bevy::app::{App, FixedUpdate};
use ef_audio_director::CANONICAL_NARRATOR_FALLBACK_ID;
use ef_stage3d_theater_player::{
    STAGE3D_NARRATOR_FALLBACK_UUID, Stage3dActorTelemetry, Stage3dPhysicsShowcaseConfig,
    Stage3dPhysicsShowcasePlugin, Stage3dPmxActorBinding, Stage3dShowcaseCastMember,
    Stage3dShowcaseTelemetrySummary, WetExposureMode, spawn_stage3d_showcase_cast,
    validated_character_presets,
};

fn forbidden_early_volume_token() -> String {
    // Built from ASCII bytes so no literal forbidden name appears in source.
    let bytes = [0x6eu8, 0x69, 0x68, 0x69, 0x6c, 0x75, 0x78];
    String::from_utf8(bytes.to_vec()).expect("valid ascii")
}

#[test]
fn all_fifteen_character_presets_validate_and_preserve_narrator_uuid() {
    let presets = validated_character_presets().expect("all 15 presets must validate");
    assert_eq!(presets.len(), 15);
    assert_eq!(
        STAGE3D_NARRATOR_FALLBACK_UUID,
        CANONICAL_NARRATOR_FALLBACK_ID
    );
    assert_eq!(
        STAGE3D_NARRATOR_FALLBACK_UUID,
        "00613a3b-6460-4b4c-81df-13b06418310e"
    );

    let forbidden = forbidden_early_volume_token();
    for preset in &presets {
        assert!(
            !preset
                .display_name
                .to_ascii_lowercase()
                .contains(&forbidden)
        );
        assert!(!preset.viewer_slug.to_ascii_lowercase().contains(&forbidden));
    }
}

#[test]
fn showcase_cast_steps_fixed_update_with_zero_penetration_skindentation_and_abyssal_layers() {
    let mut app = App::new();
    app.add_plugins(Stage3dPhysicsShowcasePlugin::default());

    let cast = [
        Stage3dShowcaseCastMember::AeonAha,
        Stage3dShowcaseCastMember::Kafka,
        Stage3dShowcaseCastMember::Firefly,
        Stage3dShowcaseCastMember::TheHerta,
        Stage3dShowcaseCastMember::Bronya,
        Stage3dShowcaseCastMember::Escoffier,
        Stage3dShowcaseCastMember::Skirk,
        Stage3dShowcaseCastMember::Remielle,
    ];
    let entities = spawn_stage3d_showcase_cast(app.world_mut(), &cast).expect("spawn showcase");
    assert_eq!(entities.len(), 8);

    for _ in 0..12 {
        app.world_mut().run_schedule(FixedUpdate);
    }

    let summary = app.world().resource::<Stage3dShowcaseTelemetrySummary>();
    assert_eq!(summary.ticks, 12);
    assert_eq!(summary.actor_count, 8);
    assert_eq!(summary.registered_preset_count, 15);
    assert!(summary.all_finite);
    assert!(summary.all_spoiler_safe);
    assert_eq!(summary.max_hair_penetration_m, 0.0);
    assert_eq!(summary.max_cloth_penetration_m, 0.0);
    assert!(summary.peak_skindentation_pressure > 0.0);
    assert_eq!(summary.max_abyssal_layer_count, 7);
    assert!((0.0..=1.0).contains(&summary.max_wetness));

    let forbidden = forbidden_early_volume_token();
    for entity in entities {
        let tel = app
            .world()
            .entity(entity)
            .get::<Stage3dActorTelemetry>()
            .expect("actor telemetry");
        assert!(tel.all_finite, "{} must remain finite", tel.actor_id);
        assert!(
            tel.spoiler_safe,
            "{} must remain spoiler safe",
            tel.actor_id
        );
        assert!(!tel.display_name.to_ascii_lowercase().contains(&forbidden));
        assert!(!tel.actor_id.to_ascii_lowercase().contains(&forbidden));
        assert_eq!(
            tel.narrator_fallback_uuid,
            "00613a3b-6460-4b4c-81df-13b06418310e"
        );
        assert_eq!(tel.max_hair_penetration_m, 0.0);
        assert_eq!(tel.max_cloth_penetration_m, 0.0);

        match tel.actor_id.as_str() {
            "aeon_aha" => {
                assert!(tel.is_frame_narrator());
            }
            "kafka" | "escoffier" | "remielle" => {
                assert!(
                    tel.garter_rig_count >= 1,
                    "{} needs garter rig",
                    tel.actor_id
                );
                assert!(
                    tel.peak_skindentation_pressure > 0.0,
                    "{} must produce active skindentation pressure",
                    tel.actor_id
                );
                assert!(
                    tel.max_trough_depth_m > 0.0,
                    "{} must produce active trough depth",
                    tel.actor_id
                );
                assert!(
                    tel.max_bulge_weight_m > 0.0,
                    "{} must produce active bulge weight",
                    tel.actor_id
                );
            }
            "skirk" => {
                assert_eq!(tel.abyssal_layer_count, 7);
                assert!(tel.abyssal_active);
            }
            _ => {}
        }
    }
}

#[test]
fn wet_cloth_coupling_clamps_wetness_for_rain_and_snow_exposures() {
    let mut app = App::new();
    app.add_plugins(Stage3dPhysicsShowcasePlugin::default());
    app.world_mut()
        .resource_mut::<Stage3dPhysicsShowcaseConfig>()
        .wet_exposure = WetExposureMode::RainMist;

    let entities = spawn_stage3d_showcase_cast(
        app.world_mut(),
        &[
            Stage3dShowcaseCastMember::Kafka,
            Stage3dShowcaseCastMember::Remielle,
        ],
    )
    .expect("spawn rain actors");

    for _ in 0..30 {
        app.world_mut().run_schedule(FixedUpdate);
    }

    for entity in entities {
        let tel = app
            .world()
            .entity(entity)
            .get::<Stage3dActorTelemetry>()
            .expect("telemetry");
        let binding = app
            .world()
            .entity(entity)
            .get::<Stage3dPmxActorBinding>()
            .expect("binding");
        assert!(
            tel.max_wetness > 0.0,
            "{} should get wet in rain",
            tel.actor_id
        );
        assert!(tel.total_water_mass_kg > 0.0);
        assert!(tel.min_wetness >= 0.0 && tel.max_wetness <= 1.0);
        assert!(tel.mean_wetness >= 0.0 && tel.mean_wetness <= 1.0);
        assert!(
            binding
                .wetness_buffer
                .wetness
                .iter()
                .all(|&w| w.is_finite() && (0.0..=1.0).contains(&w))
        );
    }

    // Switch to snow drift and test Bronya cold-weather snow melt tuning.
    app.world_mut()
        .resource_mut::<Stage3dPhysicsShowcaseConfig>()
        .wet_exposure = WetExposureMode::SnowDrift;
    let bronya = spawn_stage3d_showcase_cast(app.world_mut(), &[Stage3dShowcaseCastMember::Bronya])
        .expect("spawn bronya")[0];

    for _ in 0..30 {
        app.world_mut().run_schedule(FixedUpdate);
    }

    let bronya_tel = app
        .world()
        .entity(bronya)
        .get::<Stage3dActorTelemetry>()
        .expect("bronya telemetry");
    assert!(bronya_tel.max_wetness > 0.0);
    assert!(bronya_tel.max_wetness <= 1.0);
    assert!(bronya_tel.min_wetness >= 0.0);
    assert!(bronya_tel.all_finite);
}

#[test]
fn live_offline_mirror_loads_real_pmx_showcase_actors_when_present() {
    let Some(root_os) = std::env::var_os("HOYOVERSE_MODEL_MIRROR") else {
        return;
    };
    let root = PathBuf::from(root_os);
    if !root.is_dir() {
        return;
    }

    let targets = [
        Stage3dShowcaseCastMember::AeonAha,
        Stage3dShowcaseCastMember::Kafka,
        Stage3dShowcaseCastMember::Escoffier,
        Stage3dShowcaseCastMember::Skirk,
    ];
    let config = Stage3dPhysicsShowcaseConfig {
        wet_exposure: WetExposureMode::RainMist,
        ..Stage3dPhysicsShowcaseConfig::default()
    };

    let mut loaded_count = 0usize;
    for (idx, member) in targets.into_iter().enumerate() {
        let pmx_path = root.join(member.offline_mirror_rel_path());
        if !pmx_path.is_file() {
            continue;
        }
        let bytes = std::fs::read(&pmx_path).expect("read mirrored pmx");
        let preset_override = member
            .preset_id()
            .map(ef_hsr_character_materials::preset_for);
        let mut binding = Stage3dPmxActorBinding::from_pmx_bytes(
            member.actor_id(),
            member.display_name(),
            member.default_stage_slot(),
            (idx + 1) as u64,
            member.is_frame_narrator(),
            preset_override,
            &bytes,
        )
        .expect("bind real pmx actor");

        let mut last_tel = None;
        for _ in 0..4 {
            last_tel = Some(binding.step_fixed(&config));
        }
        let tel = last_tel.expect("telemetry after steps");
        assert!(
            tel.all_finite,
            "real PMX {} must be finite",
            member.actor_id()
        );
        assert!(
            tel.spoiler_safe,
            "real PMX {} must be spoiler safe",
            member.actor_id()
        );
        assert_eq!(tel.max_cloth_penetration_m, 0.0);
        assert!(tel.min_wetness >= 0.0 && tel.max_wetness <= 1.0);
        assert_eq!(
            tel.narrator_fallback_uuid,
            "00613a3b-6460-4b4c-81df-13b06418310e"
        );

        match member {
            Stage3dShowcaseCastMember::AeonAha => {
                assert!(tel.is_frame_narrator());
            }
            Stage3dShowcaseCastMember::Kafka | Stage3dShowcaseCastMember::Escoffier => {
                assert!(tel.garter_rig_count >= 1);
                assert!(tel.peak_skindentation_pressure > 0.0);
            }
            Stage3dShowcaseCastMember::Skirk => {
                assert_eq!(tel.abyssal_layer_count, 7);
                assert!(tel.abyssal_active);
            }
            _ => {}
        }
        loaded_count += 1;
    }

    assert!(
        loaded_count >= 1,
        "offline mirror directory exists but no showcase PMX files were loaded"
    );
}

#[test]
fn doc_and_module_sources_are_pure_ascii_and_spoiler_safe() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let doc_path = manifest_dir.join("../../docs/game/STAGE3D_PMX_PHYSICS_SHOWCASE.md");
    let src_path = manifest_dir.join("src/pmx_stage_actor.rs");
    let forbidden = forbidden_early_volume_token();

    for path in [&doc_path, &src_path] {
        let text = std::fs::read_to_string(path).expect("read source/doc file");
        assert!(
            text.is_ascii(),
            "{} must contain pure ASCII characters only",
            path.display()
        );
        assert!(
            !text.to_ascii_lowercase().contains(&forbidden),
            "{} must not contain early-volume forbidden token",
            path.display()
        );
    }
}
