//! Integration QA tests for Lapidary GemCAD Bevy UI cut preview, angle/IOR/facet
//! bounds, ascendancy scoring, headless ECS action flow, and ante safeguards.

#![forbid(unsafe_code)]

use bevy::MinimalPlugins;
use bevy::app::App;
use bevy::ecs::message::Messages;
use bevy_gemcut_core::PresetCut;
use bevy_kinetic_ui::{KineticThemeStyle, MotionMode};
use ef_lapidary_bevy_ui::{
    ALL_CUTS, ALL_MINERALS, AnteWagerModalState, BenchActionOutcome, BenchActionRequest,
    DEFAULT_FACETS, DEFAULT_IOR_MILLI, IntaglioTierPreview, LapidaryBenchState,
    LapidaryBevyUiPlugin, LapidaryUiBoundsError, LapidaryUiPreviewBounds, MAX_FACETS,
    MAX_GEM_GRADE_BPS, MAX_IOR_MILLI, MIN_FACETS, MIN_GEM_GRADE_BPS, MIN_IOR_MILLI,
    build_bevy_gem_mesh, clamp_facet_count_pure, clamp_gem_grade_bps_pure, clamp_ior_milli_pure,
    default_preview_raytrace_config, grade_from_raw_bps_pure, mineral_to_wesl_preset,
    validate_facet_count, validate_gem_grade_bps, validate_ior_milli,
};
use ef_lapidary_extraction::{AnteError, AscendancyGrade, MineralSpecies, OwnedCard};

#[test]
fn facet_ior_and_grade_bounds_clamp_validate_and_saturate() {
    let default_bounds = LapidaryUiPreviewBounds::default();
    assert!(default_bounds.is_valid());
    assert_eq!(default_bounds.facets(), DEFAULT_FACETS);
    assert_eq!(default_bounds.ior_milli(), DEFAULT_IOR_MILLI);
    assert_eq!(default_bounds.grade_bps(), MIN_GEM_GRADE_BPS);

    // Extreme clamping guarantees canonical bounds never escape.
    for raw in [0u32, 1, 58, MAX_FACETS, MAX_FACETS + 1, u32::MAX] {
        let clamped = clamp_facet_count_pure(raw);
        assert!((MIN_FACETS..=MAX_FACETS).contains(&clamped));
        assert_eq!(validate_facet_count(raw).is_ok(), clamped == raw);
    }
    assert!(matches!(
        validate_facet_count(0),
        Err(LapidaryUiBoundsError::FacetCountOutOfBounds { facets: 0, .. })
    ));

    for raw in [
        0u16,
        999,
        MIN_IOR_MILLI,
        1_544,
        2_417,
        MAX_IOR_MILLI,
        u16::MAX,
    ] {
        let clamped = clamp_ior_milli_pure(raw);
        assert!((MIN_IOR_MILLI..=MAX_IOR_MILLI).contains(&clamped));
        assert_eq!(validate_ior_milli(raw).is_ok(), clamped == raw);
    }
    assert!(matches!(
        validate_ior_milli(MAX_IOR_MILLI + 1),
        Err(LapidaryUiBoundsError::IorMilliOutOfBounds { .. })
    ));

    for raw in [
        0u16,
        4_500,
        MAX_GEM_GRADE_BPS,
        MAX_GEM_GRADE_BPS + 1,
        u16::MAX,
    ] {
        let clamped = clamp_gem_grade_bps_pure(raw);
        assert!(clamped <= MAX_GEM_GRADE_BPS);
        assert_eq!(validate_gem_grade_bps(raw).is_ok(), clamped == raw);
        assert_eq!(
            grade_from_raw_bps_pure(raw),
            AscendancyGrade::from_score_bps(clamped)
        );
    }

    // Signed slider deltas saturate cleanly without wrapping or escaping bounds.
    let min_hit = default_bounds
        .clamped_with_delta_facets(i32::MIN)
        .clamped_with_delta_ior(i16::MIN)
        .clamped_with_delta_grade_bps(i16::MIN);
    assert_eq!(min_hit.facets(), MIN_FACETS);
    assert_eq!(min_hit.ior_milli(), MIN_IOR_MILLI);
    assert_eq!(min_hit.grade_bps(), MIN_GEM_GRADE_BPS);
    assert!(min_hit.is_valid());

    let max_hit = default_bounds
        .clamped_with_delta_facets(i32::MAX)
        .clamped_with_delta_ior(i16::MAX)
        .clamped_with_delta_grade_bps(i16::MAX);
    assert_eq!(max_hit.facets(), MAX_FACETS);
    assert_eq!(max_hit.ior_milli(), MAX_IOR_MILLI);
    assert_eq!(max_hit.grade_bps(), MAX_GEM_GRADE_BPS);
    assert!(max_hit.is_valid());
}

#[test]
fn bench_cut_preview_optics_angle_bounds_and_mesh_parity() {
    let cfg = default_preview_raytrace_config();
    assert!(cfg.grid_res > 0);
    assert!(cfg.max_bounces > 0);
    assert!(cfg.spectral_samples > 0);
    assert!(!cfg.tilt_angles_deg.is_empty());
    for &angle in &cfg.tilt_angles_deg {
        assert!(angle.is_finite());
        assert!((0.0..=90.0).contains(&angle));
    }

    // Every mineral maps cleanly to a WESL preset and every intaglio tier emits pure ASCII labels.
    assert_eq!(ALL_MINERALS.len(), 12);
    for &species in &ALL_MINERALS {
        let _preset = mineral_to_wesl_preset(species);
    }
    for tier in IntaglioTierPreview::ALL {
        assert!(tier.badge_label().is_ascii());
        assert!(!tier.badge_label().is_empty());
        assert!(tier.description().is_ascii());
        assert_eq!(IntaglioTierPreview::from_tier(tier.to_tier()), tier);
        assert_eq!(
            tier.requires_master_schematic(),
            matches!(tier, IntaglioTierPreview::EssexCrystalMasterwork)
        );
        assert_eq!(
            tier.to_gemcut_mode().is_some(),
            tier != IntaglioTierPreview::None
        );
    }

    // Live readout scores remain strictly bounded and finite across representative minerals.
    let mut bench = LapidaryBenchState::default();
    let mut prev_quartz_score = 0u16;
    for species in [
        MineralSpecies::Quartz,
        MineralSpecies::Corundum,
        MineralSpecies::Diamond,
    ] {
        bench.select_mineral(species);
        bench.select_cut(PresetCut::RoundBrilliant);
        let readout = bench.refresh_live_readout(false).expect("live readout");
        assert!(readout.iso_unit.is_finite() && (0.0..=1.0).contains(&readout.iso_unit));
        assert!(readout.cos_unit.is_finite() && (0.0..=1.0).contains(&readout.cos_unit));
        assert!(readout.fire_unit.is_finite() && (0.0..=1.0).contains(&readout.fire_unit));
        assert!(
            readout.scintillation_unit.is_finite()
                && (0.0..=1.0).contains(&readout.scintillation_unit)
        );
        assert!(
            readout.windowing_unit.is_finite() && (0.0..=1.0).contains(&readout.windowing_unit)
        );
        assert!(readout.iso_bps <= MAX_GEM_GRADE_BPS);
        assert!(readout.cos_bps <= MAX_GEM_GRADE_BPS);
        assert!(readout.fire_bps <= MAX_GEM_GRADE_BPS);
        assert!(readout.scintillation_bps <= MAX_GEM_GRADE_BPS);
        assert!(readout.windowing_penalty_bps <= MAX_GEM_GRADE_BPS);
        assert!(readout.score_bps <= MAX_GEM_GRADE_BPS);
        assert!(readout.shimmer_tier <= 5);
        assert!(readout.rays_traced > 0);
        assert!(readout.facet_count > 0);
        assert!(readout.mesh_volume_mm3.is_finite() && readout.mesh_volume_mm3 > 0.0);
        if species == MineralSpecies::Quartz {
            prev_quartz_score = readout.score_bps;
        } else if species == MineralSpecies::Diamond {
            assert!(
                readout.score_bps >= prev_quartz_score,
                "diamond score {} should be >= quartz {}",
                readout.score_bps,
                prev_quartz_score
            );
        }
    }

    // All 12 built-in facet cuts build non-empty Bevy preview meshes.
    assert_eq!(ALL_CUTS.len(), 12);
    for &cut in &ALL_CUTS {
        let mesh = build_bevy_gem_mesh(cut).expect("gem mesh build");
        assert!(mesh.count_vertices() > 0, "empty mesh for cut {cut:?}");
        assert!(mesh.indices().is_some(), "missing indices for cut {cut:?}");
    }
}

#[test]
fn headless_plugin_bench_preview_and_mint_fail_closed() {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.add_plugins(LapidaryBevyUiPlugin {
        style: KineticThemeStyle::StickerOrbit,
        motion_mode: MotionMode::ReducedMotion,
        initial_panel_open: true,
    });

    // Send mineral, cut, and refresh actions through headless ECS Update chain.
    {
        let mut writer = app
            .world_mut()
            .resource_mut::<Messages<BenchActionRequest>>();
        writer.write(BenchActionRequest::SelectMineral(
            MineralSpecies::Moissanite,
        ));
        writer.write(BenchActionRequest::SelectCut(PresetCut::RoundBrilliant));
        writer.write(BenchActionRequest::MintCard);
    }
    app.update();

    let outcomes: Vec<BenchActionOutcome> = {
        let messages = app
            .world_mut()
            .resource_mut::<Messages<BenchActionOutcome>>();
        let mut cursor = messages.get_cursor();
        cursor.read(&messages).cloned().collect()
    };
    let preview_count = outcomes
        .iter()
        .filter(|o| matches!(o, BenchActionOutcome::PreviewUpdated(r) if r.score_bps <= MAX_GEM_GRADE_BPS))
        .count();
    assert!(
        preview_count >= 2,
        "expected preview updates, got {}",
        outcomes.len()
    );
    assert!(
        outcomes
            .iter()
            .any(|o| matches!(o, BenchActionOutcome::Failed(_))),
        "unsecured mint without learned design must fail closed"
    );

    let bench = app.world().resource::<LapidaryBenchState>();
    let banner = bench
        .last_error_banner
        .as_deref()
        .expect("mint failure must populate error banner");
    assert!(
        banner.is_ascii(),
        "error banner must stay pure ASCII: {banner}"
    );
}

#[test]
fn ante_modal_defaults_disabled_and_blocks_soulbound_starters() {
    let mut modal = AnteWagerModalState::default();
    assert!(!modal.open);
    assert!(!modal.unanimous_ready);

    for kind in AnteWagerModalState::ALL_ENFORCEMENT_KINDS {
        let label = AnteWagerModalState::enforcement_label(kind);
        assert!(label.is_ascii() && !label.is_empty());
    }

    // Policy defaults disabled so locking must fail closed.
    modal.open_modal();
    modal.set_seat_consent(0, true);
    modal.set_seat_consent(1, true);
    assert!(matches!(
        modal.accept_and_lock(),
        Err(AnteError::AnteDisabled)
    ));

    // SoulboundStarter card is strictly blocked with an explicit ASCII banner.
    modal.set_policy_enabled(true);
    let soulbound = OwnedCard::soulbound_starter(9001, "starter:anchor:01", 1);
    assert!(matches!(
        modal.add_card_stake(0, soulbound),
        Err(AnteError::SoulboundCardRejected {
            seat: 0,
            card_instance_id: 9001
        })
    ));
    let banner = modal.error_banner.as_ref().expect("soulbound banner");
    assert!(banner.blocks_soulbound);
    assert!(banner.code.is_ascii() && banner.message.is_ascii());
    assert!(modal.seats[&0].staked_cards.is_empty());
    assert_eq!(modal.soulbound_blocked_count, 1);
    assert!(!modal.unanimous_ready);
}
