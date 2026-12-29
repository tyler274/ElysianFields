#![forbid(unsafe_code)]

//! Integration QA covering tabletop HUD responsive viewport/safe-area clamping,
//! panel containment, phase-stop/priority strip integration, mana/odds ASCII
//! readout formatting, and deterministic showcase reports.

use std::collections::BTreeSet;

use ef_arena_table_ux::{FullControlMode, build_phase_strip};
use ef_mtg_bot_ai::probability::{CardCategory, DeckOddsSnapshot};
use ef_mtg_rules::{
    BeginningStep, Color, CombatStep, ManaCost, ManaSymbol, Phase, PlayerId, StepOrPhase,
};
use ef_tabletop_hud_ux::{
    DEFAULT_HUD_SCALE_BPS, HintGuidanceMode, HudDockSide, HudLayoutBoundsError, MAX_HUD_SCALE_BPS,
    MAX_HUD_VIEWPORT_DIM, MIN_HUD_SCALE_BPS, MIN_HUD_VIEWPORT_DIM, OverlayMode, PixelRect,
    PriorityHudRequest, SafeAreaInsets, VIEWPORT_1280X720, VIEWPORT_1318X768, VIEWPORT_1440X900,
    ViewportSize, build_collapsed_pill, build_stack_and_priority_hud, clamp_hud_scale_bps_pure,
    clamp_hud_viewport_pure, clamp_panel_in_viewport_pure, compute_odds_overlay_layout,
    compute_safe_area_rect_pure, format_mana_cost, run_tabletop_hud_ux_showcase,
    run_tabletop_hud_ux_showcase_json, scale_dimension_bps_pure, validate_hud_scale_bps_pure,
    validate_panel_in_viewport_pure,
};

#[test]
fn responsive_viewport_safe_area_scale_and_panel_containment_hold() {
    assert_eq!(
        clamp_hud_viewport_pure(ViewportSize::new(0, u32::MAX)),
        ViewportSize::new(MIN_HUD_VIEWPORT_DIM, MAX_HUD_VIEWPORT_DIM)
    );
    assert_eq!(clamp_hud_scale_bps_pure(0), MIN_HUD_SCALE_BPS);
    assert_eq!(
        clamp_hud_scale_bps_pure(DEFAULT_HUD_SCALE_BPS),
        DEFAULT_HUD_SCALE_BPS
    );
    assert_eq!(clamp_hud_scale_bps_pure(u32::MAX), MAX_HUD_SCALE_BPS);
    assert_eq!(
        validate_hud_scale_bps_pure(MAX_HUD_SCALE_BPS + 1),
        Err(HudLayoutBoundsError::HudScaleOutOfBounds {
            scale_bps: MAX_HUD_SCALE_BPS + 1,
        })
    );
    assert_eq!(scale_dimension_bps_pure(200, 12_500), 250);

    for vp in [VIEWPORT_1280X720, VIEWPORT_1318X768, VIEWPORT_1440X900] {
        let safe = compute_safe_area_rect_pure(
            vp,
            SafeAreaInsets {
                left: 16,
                top: 24,
                right: 16,
                bottom: 24,
            },
        );
        assert_eq!(validate_panel_in_viewport_pure(safe, vp), Ok(safe));

        for dock_side in [HudDockSide::Right, HudDockSide::Left] {
            for mode in OverlayMode::ALL {
                let layout = compute_odds_overlay_layout(vp, mode, dock_side);
                let outer = layout.panel.outer;
                assert!(
                    outer.width > 0 && outer.height > 0,
                    "panel.outer must be non-empty for {}x{} {mode:?} {dock_side:?}",
                    vp.width,
                    vp.height
                );
                let clamped = clamp_panel_in_viewport_pure(outer, vp);
                assert_eq!(clamped, outer);
                assert_eq!(validate_panel_in_viewport_pure(outer, vp), Ok(outer));
                assert!(layout.is_non_overlapping());
                assert!(layout.panel.all_sub_rects_disjoint_and_inside());
                assert!(mode.label().is_ascii());
            }
        }
    }

    // Fail-closed containment checks.
    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: 0,
                y: 0,
                width: 0,
                height: 20,
            },
            VIEWPORT_1280X720
        ),
        Err(HudLayoutBoundsError::EmptyPanel)
    );
    assert_eq!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: u32::MAX,
                y: 0,
                width: 4,
                height: 4,
            },
            VIEWPORT_1280X720
        ),
        Err(HudLayoutBoundsError::PanelCoordinateOverflow)
    );
    assert!(matches!(
        validate_panel_in_viewport_pure(
            PixelRect {
                x: 1_260,
                y: 10,
                width: 80,
                height: 40,
            },
            VIEWPORT_1280X720
        ),
        Err(HudLayoutBoundsError::PanelOutsideViewport { .. })
    ));
}

#[test]
fn phase_stops_priority_strip_and_mana_readouts_are_bounded_and_ascii() {
    let upkeep = StepOrPhase::Beginning(BeginningStep::Upkeep);
    let declare_attackers = StepOrPhase::Combat(CombatStep::DeclareAttackers);
    let precombat_main = Phase::PrecombatMain;
    let stops = vec![(PlayerId(1), upkeep), (PlayerId(2), declare_attackers)];

    let strip = build_phase_strip(
        precombat_main,
        PlayerId(1),
        &stops,
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(strip.steps.len(), 12);
    assert!(
        strip
            .steps
            .iter()
            .any(|s| s.step == upkeep && s.stop_pips.iter().any(|p| p.enabled))
    );
    assert!(
        strip
            .steps
            .iter()
            .any(|s| s.step == declare_attackers && s.stop_pips.iter().any(|p| p.enabled))
    );
    assert!(
        strip
            .steps
            .iter()
            .any(|s| s.step == precombat_main && s.is_active)
    );
    assert!(strip.steps.iter().all(|s| s.short_label.is_ascii()));

    let hud = build_stack_and_priority_hud(
        &PriorityHudRequest {
            active_step: precombat_main,
            active_player: PlayerId(1),
            priority_player: PlayerId(2),
            seat_ids: vec![PlayerId(1), PlayerId(2), PlayerId(3)],
            full_control: FullControlMode::SingleTurnCtrl,
            hold_priority_players: BTreeSet::from([PlayerId(2)]),
            enabled_stops: stops,
            auto_tap_preview_ids: Vec::new(),
            hint_mode: HintGuidanceMode::NewPlayerHandHeld,
        },
        &[],
        &[],
    )
    .expect("build stack and priority hud");
    assert_eq!(hud.phase_strip.steps.len(), 12);
    assert_eq!(hud.priority_markers.len(), 3);
    assert_eq!(hud.priority_markers[0].badge_text, "ACTIVE");
    assert_eq!(hud.priority_markers[1].badge_text, "PRIORITY | HOLD");
    assert_eq!(hud.priority_markers[2].badge_text, "WAITING");
    assert!(
        hud.priority_markers
            .iter()
            .all(|m| m.badge_text.is_ascii() && !m.badge_text.is_empty())
    );

    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(2),
        ManaSymbol::Colored(Color::Red),
        ManaSymbol::Colored(Color::Blue),
    ]);
    let formatted = format_mana_cost(&cost);
    assert!(formatted.is_ascii());
    assert!(formatted.contains('2') && formatted.contains('R') && formatted.contains('U'));
}

#[test]
fn collapsed_pill_and_showcase_reports_stay_deterministic_and_pure_ascii() {
    let snapshot = DeckOddsSnapshot::from_remaining(
        12,
        vec![
            ("Mountain".to_owned(), 4, vec![CardCategory::Land]),
            ("Lightning Bolt".to_owned(), 2, vec![CardCategory::Out]),
        ],
    );
    let pill = build_collapsed_pill(&snapshot);
    assert_eq!(pill.remaining_library, 12);
    assert!(pill.text.is_ascii() && !pill.text.is_empty());
    assert!(pill.text.contains("Lib: 12"));

    let r1 = run_tabletop_hud_ux_showcase();
    let r2 = run_tabletop_hud_ux_showcase();
    assert_eq!(r1.digest, r2.digest);
    assert!(r1.all_passed);

    let json = run_tabletop_hud_ux_showcase_json().expect("serialize showcase json");
    assert!(json.is_ascii(), "showcase JSON must be pure ASCII");
}
