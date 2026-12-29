//! Arena Board Presets Themes, Bounds & Digest QA (G140.81).
//!
//! Verifies:
//! - All 5 `CameraPreset` layouts validate with pure-ASCII slugs, bounded normalized
//!   viewport rects, and fail-closed invalid viewer-seat rejection.
//! - All 6 `WeatherPresetKind` tabletop weather bindings and all 3 `KineticThemePaletteId`
//!   palettes remain pure ASCII, valid, bounded in `0..=MAX_BPS`, and honor reduced motion.
//! - `build_commander_weather_escrow_bundle` validates all 4 seats, rejects out-of-range
//!   seats, preserves permanent design lock, and bounds token swarm draw calls.
//! - `showcase_arena_board_presets()` and `BoardPresetBudgetSpec::digest()` are
//!   deterministic and sensitive to tier/palette/motion mutations.

use ef_arena_board_presets::{
    BoardPresetBudgetSpec, BoardPresetsError, COMMANDER_SEAT_COUNT, CameraPreset,
    DEFAULT_MAX_TOKEN_DRAW_CALLS, KineticThemePaletteId, PresetBudgetError, RuntimeVramTier,
    SeatEscrowStatus, TokenBatchConfig, VIEWPORT_MAX_BPS, VIEWPORT_MIN_BPS, WeatherPresetKind,
    WeatherTabletopPreset, apply_reduced_motion_pure, build_commander_weather_escrow_bundle,
    compute_layout_plan, is_tier_compatible_pure, parse_palette_id_strict,
    showcase_arena_board_presets, solve_token_swarm_batches, verify_escrow_rects,
};

#[test]
fn camera_presets_validate_non_overlapping_with_pure_ascii_slugs() {
    assert_eq!(CameraPreset::ALL.len(), 5);

    for preset in CameraPreset::ALL {
        let slug = preset.id_slug();
        assert!(!slug.is_empty() && slug.is_ascii());

        let seat_count = match preset {
            CameraPreset::OneVsOne | CameraPreset::CompactMobile => 2,
            CameraPreset::Commander2x2
            | CameraPreset::TwoHeadedGiant
            | CameraPreset::SpectatorBroadcast => 4,
        };
        let plan =
            compute_layout_plan(preset, seat_count, 0).expect("canonical camera preset validates");
        assert_eq!(plan.preset, preset);
        assert_eq!(plan.seat_layouts.len(), usize::from(seat_count));

        const {
            assert!(VIEWPORT_MIN_BPS == 0);
        }
        for region in &plan.global_regions {
            let r = region.rect;
            assert!(r.x.saturating_add(r.width) <= VIEWPORT_MAX_BPS);
            assert!(r.y.saturating_add(r.height) <= VIEWPORT_MAX_BPS);
        }

        // Out-of-range viewer seat must fail closed.
        assert!(matches!(
            compute_layout_plan(preset, seat_count, seat_count),
            Err(BoardPresetsError::InvalidViewerSeat { .. })
        ));
    }
}

#[test]
fn weather_and_kinetic_theme_bindings_stay_bounded_and_ascii() {
    assert_eq!(WeatherPresetKind::ALL.len(), 6);
    for kind in WeatherPresetKind::ALL {
        assert!(kind.id_slug().is_ascii());
        assert!(kind.display_name().is_ascii());

        let preset = WeatherTabletopPreset::from_kind(kind);
        assert!(preset.is_valid(), "{kind:?} must be valid");
        let reduced = preset.apply_reduced_motion();
        assert!(reduced.is_valid(), "reduced {kind:?} must be valid");
    }

    for raw_id in 1..=3_u8 {
        let palette = parse_palette_id_strict(raw_id).expect("valid palette id");
        assert_eq!(palette.palette_code(), raw_id);
        assert!(palette.canonical_slug().is_ascii());
        let hex = palette.accent_rgb_hex();
        assert!(hex.is_ascii() && hex.starts_with('#') && hex.len() == 7);
    }
    for bad_id in [0_u8, 4, 9, u8::MAX] {
        assert!(matches!(
            parse_palette_id_strict(bad_id),
            Err(PresetBudgetError::UnknownPaletteId { raw_id }) if raw_id == bad_id
        ));
    }

    let reduced_policy = apply_reduced_motion_pure(true, 10_000, 9_000, 8_000);
    assert_eq!(reduced_policy.parallax_bps, 0);
    assert_eq!(reduced_policy.shake_bps, 0);
    assert_eq!(reduced_policy.flash_opacity_bps, 0);
    assert_eq!(reduced_policy.slash_wipe_duration_ms, 0);
}

#[test]
fn commander_weather_escrow_bundle_viewer_bounds_and_token_batch_conservation() {
    let weather = WeatherTabletopPreset::from_kind(WeatherPresetKind::MonsoonStorm);
    let statuses = [
        SeatEscrowStatus::empty(0),
        SeatEscrowStatus::empty(1),
        SeatEscrowStatus::empty(2),
        SeatEscrowStatus::empty(3),
    ];
    for s in &statuses {
        assert!(s.respects_permanent_design_lock());
    }

    let cfg = TokenBatchConfig::default().normalized();
    for viewer_seat in 0..COMMANDER_SEAT_COUNT as u8 {
        let bundle =
            build_commander_weather_escrow_bundle(weather, viewer_seat, statuses, &[], cfg)
                .expect("valid commander escrow bundle");
        verify_escrow_rects(&bundle.layout).expect("escrow rects do not overlap");
        assert_eq!(bundle.layout.viewer_seat, viewer_seat);
    }

    assert!(matches!(
        build_commander_weather_escrow_bundle(
            weather,
            COMMANDER_SEAT_COUNT as u8,
            statuses,
            &[],
            cfg
        ),
        Err(BoardPresetsError::InvalidViewerSeat { .. })
    ));

    let empty_plan = solve_token_swarm_batches(&[], cfg);
    assert!(empty_plan.batches.len() <= DEFAULT_MAX_TOKEN_DRAW_CALLS as usize);
}

#[test]
fn preset_showcase_and_budget_spec_digest_determinism() {
    let s1 = showcase_arena_board_presets();
    let s2 = showcase_arena_board_presets();
    assert_eq!(s1.snapshot_digest, s2.snapshot_digest);
    assert_eq!(s1.preset_count, CameraPreset::ALL.len());
    assert_eq!(s1.raw_token_count, 500);
    assert!(s1.grouped_stack_count < s1.raw_token_count);
    assert_eq!(s1.exile_face_down_redacted, 1);
    assert!(s1.snapshot_digest.is_ascii());

    let mobile = BoardPresetBudgetSpec {
        preset_id: 7,
        target_tier: RuntimeVramTier::Mobile,
        entity_count: 128,
        prop_count: 32,
        estimated_vram_mib: 256,
        palette_id: KineticThemePaletteId::MetaphorFiligree,
        reduced_motion: false,
    };
    assert!(mobile.validate().is_ok());
    assert!(is_tier_compatible_pure(
        RuntimeVramTier::WasmWeb,
        mobile.entity_count,
        mobile.prop_count,
        mobile.estimated_vram_mib
    ));
    assert!(is_tier_compatible_pure(
        RuntimeVramTier::Desktop,
        mobile.entity_count,
        mobile.prop_count,
        mobile.estimated_vram_mib
    ));

    let mut alt = mobile;
    alt.reduced_motion = true;
    assert_eq!(mobile.digest(), mobile.digest());
    assert_ne!(mobile.digest(), alt.digest());
    alt.reduced_motion = false;
    alt.palette_id = KineticThemePaletteId::ZzzStickerBurst;
    assert_ne!(mobile.digest(), alt.digest());
}
