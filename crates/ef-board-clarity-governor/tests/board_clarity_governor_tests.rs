//! Integration tests for `ef-board-clarity-governor`.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget, CombatRole, ManaPoolSummary,
    NormalizedRect, PermanentVisualSnapshot, SeatSnapshotInput, StackVisualEntry,
    TACTICAL_GHOST_MAX_OPACITY, TableArrow, TacticalClarityMode, build_battlefield_layout,
    cluster_permanents,
};
use ef_arena_telemetry_hud::{
    ColorVisionProfile, WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100,
};
use ef_board_clarity_governor::{
    BRIGHT_SUMMON_BACKDROP_HEX, BoardClarityError, BoardClarityGovernorReport,
    CINEMATIC_OUTER_OPACITY_CAP, CINEMATIC_SAFE_ZONE_OPACITY_CAP, DARK_HALO_HEX,
    DEFAULT_FOUR_PLAYER_ARROW_BUDGET, DEFAULT_HALO_STROKE_PX,
    DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, HaloTargetRole, INSTANT_SKIP_DURATION_MS,
    InteractiveElementKind, MAX_COMBO_STORM_DURATION_MS, MIN_CARD_HITBOX_HEIGHT_PX,
    MIN_CARD_HITBOX_WIDTH_PX, MIN_TOKEN_BADGE_HITBOX_PX, SHOWCASE_SWARM_TOKEN_COUNT,
    StormPlaybackMode, SummonSilhouetteInput, ViewportDimensions, audit_all_color_vision_profiles,
    audit_profile_contrast_halos, clamp_summon_silhouettes, declutter_four_player_arrows,
    derive_safe_zones_from_layout, govern_board_hitboxes, plan_combo_storm,
    run_board_clarity_governor_showcase, run_board_clarity_governor_showcase_json,
    select_contrast_halo_for_backdrop, verify_storm_skip_parity,
};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId, SummoningSickness, TapState};

fn make_token(id: u64, bucket: u64) -> PermanentVisualSnapshot {
    let mut counters = BTreeMap::new();
    let (tapped_state, summoning_sickness, bonus) = match bucket % 4 {
        0 => (TapState::Untapped, SummoningSickness::Ready, 0),
        1 => (TapState::Tapped, SummoningSickness::Ready, 0),
        2 => (TapState::Untapped, SummoningSickness::Sick, 0),
        _ => {
            let _ = counters.insert("+1/+1".to_owned(), 2);
            (TapState::Untapped, SummoningSickness::Ready, 2)
        }
    };
    PermanentVisualSnapshot {
        object_id: ObjectId(id),
        owner: PlayerId(1),
        controller: PlayerId(1),
        card_def_id: CardDefId("soldier_token".to_owned()),
        name: "Soldier Token".to_owned(),
        is_token: true,
        is_commander: false,
        is_mythic: false,
        is_land: false,
        is_creature: true,
        tapped_state,
        summoning_sickness,
        base_power: Some(1),
        base_toughness: Some(1),
        effective_power: Some(1 + bonus),
        effective_toughness: Some(1 + bonus),
        marked_damage: 0,
        counters,
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role: CombatRole::Idle,
        path_aura_id: None,
    }
}

fn make_card(id: u64, def: &str, name: &str, is_commander: bool) -> PermanentVisualSnapshot {
    PermanentVisualSnapshot {
        object_id: ObjectId(id),
        owner: PlayerId(1),
        controller: PlayerId(1),
        card_def_id: CardDefId(def.to_owned()),
        name: name.to_owned(),
        is_token: false,
        is_commander,
        is_mythic: is_commander,
        is_land: false,
        is_creature: true,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        base_power: Some(3),
        base_toughness: Some(4),
        effective_power: Some(3),
        effective_toughness: Some(4),
        marked_damage: 0,
        counters: BTreeMap::new(),
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role: CombatRole::Idle,
        path_aura_id: None,
    }
}

fn make_four_player_layout() -> ef_arena_table_ux::BattlefieldLayout {
    let seats: Vec<SeatSnapshotInput> = (1u32..=4)
        .map(|id| SeatSnapshotInput {
            player_id: PlayerId(id),
            display_name: format!("Seat {id}"),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 5,
            library_count: 85,
            graveyard_count: 2,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#56B4E9".to_owned(),
            is_active_turn: id == 1,
            has_priority: id == 1,
        })
        .collect();
    let snaps: Vec<PermanentVisualSnapshot> = (1..=4).map(|i| make_token(i, i)).collect();
    let clusters = cluster_permanents(
        &snaps,
        &Board3dBudget::default(),
        TacticalClarityMode::CombatFocus3d,
    );
    build_battlefield_layout(PlayerId(1), &seats, &clusters, CameraFocusTarget::Overview)
}

fn make_arrow(
    arrow_id: u64,
    kind: ArrowKind,
    source_obj: u64,
    target_player: u32,
    dmg: i32,
    is_lethal: bool,
    is_highlighted: bool,
) -> TableArrow {
    TableArrow {
        arrow_id,
        kind,
        source_cluster_id: Some(source_obj),
        source_object_id: ObjectId(source_obj),
        target_player_id: Some(PlayerId(target_player)),
        target_object_id: None,
        count: 1,
        total_damage: dmg,
        is_lethal,
        label: String::new(),
        is_highlighted,
    }
}

fn make_storm_stack(count: usize) -> Vec<StackVisualEntry> {
    (0..count)
        .map(|idx| {
            let id = u64::try_from(2_000 + count - idx).unwrap_or(2_000);
            let (card, label, dmg, life, draw) = if idx < 10 {
                ("ping_a", "Grape Shot", 1, 0, 0)
            } else if idx < 20 {
                ("gain_b", "Soul Pulse", 0, 2, 0)
            } else {
                ("draw_c", "Mind Desire", 0, 0, 1)
            };
            StackVisualEntry {
                stack_id: id,
                source_card_def: CardDefId(card.to_owned()),
                controller: PlayerId(1),
                ability_id: None,
                target_signature: "player:2".to_owned(),
                label: label.to_owned(),
                estimated_damage: dmg,
                estimated_life_gain: life,
                estimated_cards_drawn: draw,
                seat_color_hex: "#FF7B6B".to_owned(),
            }
        })
        .collect()
}

#[test]
fn hitbox_governor_preserves_floor_under_1024_token_swarm() {
    let tokens: Vec<_> = (1..=1_024u64).map(|i| make_token(i, i)).collect();
    let report = govern_board_hitboxes(
        ViewportDimensions::DESKTOP_1080P,
        &tokens,
        &Board3dBudget::default(),
    )
    .expect("govern 1024 tokens");

    assert_eq!(report.input_permanent_count, 1_024);
    assert_eq!(
        report.clarity_mode,
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert!(report.all_meet_minimum_floor);
    assert!(report.all_within_viewport);
    assert!(report.all_member_ids_preserved);
    assert!(report.min_observed_width_px >= MIN_TOKEN_BADGE_HITBOX_PX);
    assert!(report.min_observed_height_px >= MIN_TOKEN_BADGE_HITBOX_PX);
    assert_eq!(report.clamped_up_count, report.hitbox_count);
    assert!(report.compression_ratio_x100 >= 25_000);
}

#[test]
fn hitbox_governor_distinguishes_card_commander_and_token_floors() {
    let snaps = vec![
        make_card(1, "stelle_cmdr", "Stelle, Trailblazer", true),
        make_card(2, "march_card", "March 7th", false),
        make_token(3, 0),
    ];
    let report = govern_board_hitboxes(
        ViewportDimensions::LAPTOP_720P,
        &snaps,
        &Board3dBudget::default(),
    )
    .expect("mixed elements");

    assert!(report.all_meet_minimum_floor);
    assert!(report.all_within_viewport);
    for hb in &report.hitboxes {
        match hb.kind {
            InteractiveElementKind::Card | InteractiveElementKind::CommanderPlate => {
                assert!(hb.rect.width_px >= MIN_CARD_HITBOX_WIDTH_PX);
                assert!(hb.rect.height_px >= MIN_CARD_HITBOX_HEIGHT_PX);
            }
            InteractiveElementKind::TokenClusterBadge => {
                assert!(hb.rect.width_px >= MIN_TOKEN_BADGE_HITBOX_PX);
                assert!(hb.rect.height_px >= MIN_TOKEN_BADGE_HITBOX_PX);
            }
        }
    }
}

#[test]
fn hitbox_governor_paginates_on_mobile_instead_of_shrinking_below_floor() {
    let cards: Vec<_> = (1..=120u64)
        .map(|i| make_card(i, &format!("card_{i}"), &format!("Card {i}"), false))
        .collect();
    let report = govern_board_hitboxes(
        ViewportDimensions::MOBILE_PORTRAIT,
        &cards,
        &Board3dBudget::default(),
    )
    .expect("mobile pagination");

    assert!(report.pages_required > 1);
    assert!(report.all_meet_minimum_floor);
    assert!(report.all_within_viewport);
    assert!(report.min_observed_width_px >= MIN_CARD_HITBOX_WIDTH_PX);
    assert!(report.min_observed_height_px >= MIN_CARD_HITBOX_HEIGHT_PX);
}

#[test]
fn hitbox_governor_rejects_zero_and_tiny_viewports() {
    let tokens = vec![make_token(1, 0)];
    assert!(matches!(
        govern_board_hitboxes(
            ViewportDimensions {
                width_px: 0,
                height_px: 1080
            },
            &tokens,
            &Board3dBudget::default(),
        ),
        Err(BoardClarityError::InvalidViewport { .. })
    ));
    assert!(matches!(
        govern_board_hitboxes(
            ViewportDimensions {
                width_px: 40,
                height_px: 40
            },
            &tokens,
            &Board3dBudget::default(),
        ),
        Err(BoardClarityError::InvalidViewport { .. })
    ));
}

#[test]
fn hitbox_governor_digest_is_deterministic_across_replays() {
    let tokens: Vec<_> = (1..=1_024u64).map(|i| make_token(i, i)).collect();
    let a = govern_board_hitboxes(
        ViewportDimensions::DESKTOP_1080P,
        &tokens,
        &Board3dBudget::default(),
    )
    .expect("run a");
    let b = govern_board_hitboxes(
        ViewportDimensions::DESKTOP_1080P,
        &tokens,
        &Board3dBudget::default(),
    )
    .expect("run b");
    assert_eq!(a.digest, b.digest);
    assert_eq!(a, b);
}

#[test]
fn contrast_halos_pass_wcag_aa_across_all_five_profiles_and_aaa_for_high_contrast() {
    let report = audit_all_color_vision_profiles().expect("audit all profiles");
    assert_eq!(report.profiles.len(), 5);
    assert_eq!(report.total_halos_verified, 60);
    assert!(report.all_profiles_passed);
    assert!(report.worst_contrast_x100 >= WCAG_AA_MIN_CONTRAST_X100);

    for profile_audit in &report.profiles {
        assert!(profile_audit.all_shape_glyphs_unique);
        assert!(profile_audit.all_halos_compliant);
        let floor = if profile_audit.profile == ColorVisionProfile::HighContrast {
            WCAG_AAA_MIN_CONTRAST_X100
        } else {
            WCAG_AA_MIN_CONTRAST_X100
        };
        assert_eq!(profile_audit.min_required_x100, floor);
        assert!(profile_audit.min_observed_contrast_x100 >= floor);
    }
}

#[test]
fn bright_summon_backdrop_selects_dark_protective_halo_meeting_wcag_aa() {
    let halo = select_contrast_halo_for_backdrop(
        HaloTargetRole::TokenCountBadge,
        'W',
        "\u{2600}",
        "#F4F1DE",
        BRIGHT_SUMMON_BACKDROP_HEX,
        WCAG_AA_MIN_CONTRAST_X100,
        DEFAULT_HALO_STROKE_PX,
    )
    .expect("halo");
    assert_eq!(halo.halo_hex, DARK_HALO_HEX);
    assert!(halo.fg_vs_bg_contrast_x100 < WCAG_AA_MIN_CONTRAST_X100);
    assert!(halo.fg_vs_halo_contrast_x100 >= WCAG_AA_MIN_CONTRAST_X100);
    assert!(halo.meets_target);
}

#[test]
fn contrast_halo_audit_fails_closed_on_invalid_hex_color() {
    assert!(matches!(
        audit_profile_contrast_halos(ColorVisionProfile::Standard, "NOT_A_COLOR"),
        Err(BoardClarityError::Accessibility(_))
    ));
}

#[test]
fn four_player_arrows_enforce_budget_cap_and_preserve_lethal_threats() {
    let mut raw = Vec::new();
    for i in 1..=24u64 {
        let target = u32::try_from((i % 4) + 1).unwrap_or(1);
        let is_lethal = i == 17;
        raw.push(make_arrow(
            i,
            if i % 3 == 0 {
                ArrowKind::SpellTargetGold
            } else {
                ArrowKind::AttackRed
            },
            1_000 + i,
            target,
            if is_lethal { 40 } else { 2 },
            is_lethal,
            i % 5 == 0,
        ));
    }

    let rep = declutter_four_player_arrows(
        &raw,
        ArrowFilterMode::AllActive,
        DEFAULT_FOUR_PLAYER_ARROW_BUDGET,
        None,
    )
    .expect("declutter");

    assert_eq!(rep.effective_mode, ArrowFilterMode::HoveredOrActiveOnly);
    assert!(rep.all_within_budget);
    assert!(rep.visible_arrows.len() <= DEFAULT_FOUR_PLAYER_ARROW_BUDGET);
    assert_eq!(rep.lethal_arrows_preserved, 1);
    assert!(rep.visible_arrows[0].is_lethal);
    assert_eq!(
        rep.suppressed_arrow_count,
        rep.bundled_arrow_count - rep.visible_arrows.len()
    );
}

#[test]
fn arrow_bundling_merges_duplicate_source_target_pairs_losslessly() {
    let raw = vec![
        make_arrow(10, ArrowKind::AttackRed, 1_010, 2, 3, false, false),
        make_arrow(11, ArrowKind::AttackRed, 1_010, 2, 4, false, false),
        make_arrow(12, ArrowKind::AttackRed, 1_010, 2, 5, true, false),
    ];
    let rep = declutter_four_player_arrows(&raw, ArrowFilterMode::AllActive, 6, None)
        .expect("bundle arrows");

    assert_eq!(rep.raw_arrow_count, 3);
    assert_eq!(rep.bundled_arrow_count, 1);
    assert_eq!(rep.collapsed_source_count, 2);
    assert_eq!(rep.visible_arrows[0].count, 3);
    assert_eq!(rep.visible_arrows[0].total_damage, 12);
    assert!(rep.visible_arrows[0].is_lethal);
    assert!(rep.visible_arrows[0].label.contains("[LETHAL]"));
}

#[test]
fn arrow_declutter_rejects_zero_budget_and_tracks_seat_summaries() {
    let raw = vec![
        make_arrow(1, ArrowKind::AttackRed, 1_001, 2, 4, false, false),
        make_arrow(2, ArrowKind::SpellTargetGold, 2_001, 3, 0, false, true),
        make_arrow(3, ArrowKind::AttackRed, 3_001, 4, 21, true, false),
    ];
    assert!(matches!(
        declutter_four_player_arrows(&raw, ArrowFilterMode::AllActive, 0, None),
        Err(BoardClarityError::InvalidArrowBudget {
            max_visible_arrows: 0
        })
    ));

    let rep =
        declutter_four_player_arrows(&raw, ArrowFilterMode::AllActive, 2, None).expect("tight cap");
    assert_eq!(rep.visible_arrows.len(), 2);
    assert_eq!(rep.lethal_arrows_preserved, 1);
    assert!(
        rep.seat_summaries
            .iter()
            .any(|s| s.seat_id == 4 && s.incoming_lethal_count == 1)
    );
    assert!(
        rep.seat_summaries
            .iter()
            .any(|s| s.seat_id == 1 && s.suppressed_count == 1)
    );
}

#[test]
fn occlusion_clamping_protects_safe_zones_under_cinematic_mode() {
    let layout = make_four_player_layout();
    let zones = derive_safe_zones_from_layout(&layout);
    assert!(zones.len() >= 6);

    let silhouettes = vec![
        SummonSilhouetteInput {
            silhouette_id: 1,
            label: "Center Colossus".to_owned(),
            bounds: NormalizedRect::new(0.20, 0.20, 0.60, 0.60),
            requested_opacity: 0.98,
            requested_elevation: 1.0,
            is_priority_target: true,
        },
        SummonSilhouetteInput {
            silhouette_id: 2,
            label: "Corner Accent".to_owned(),
            bounds: NormalizedRect::new(0.01, 0.85, 0.08, 0.10),
            requested_opacity: 0.95,
            requested_elevation: 0.8,
            is_priority_target: false,
        },
    ];

    let rep = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::Cinematic3d,
        false,
        &silhouettes,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("clamp cinematic");

    assert!(rep.all_within_occlusion_budget);
    assert!(rep.peak_zone_occlusion_fraction <= DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION + 1e-4);
    assert!(rep.silhouettes[0].clamped_opacity <= CINEMATIC_SAFE_ZONE_OPACITY_CAP);
    assert!(rep.silhouettes[0].was_clamped);
    assert!(rep.silhouettes[1].clamped_opacity <= CINEMATIC_OUTER_OPACITY_CAP);
}

#[test]
fn occlusion_tactical_flat_overlay_enforces_ghost_opacity_and_zero_elevation() {
    let layout = make_four_player_layout();
    let silhouettes = vec![SummonSilhouetteInput {
        silhouette_id: 9,
        label: "Overwhelming Dragon".to_owned(),
        bounds: NormalizedRect::new(0.10, 0.15, 0.80, 0.70),
        requested_opacity: 1.0,
        requested_elevation: 1.5,
        is_priority_target: true,
    }];

    let rep = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::TacticalFlatOverlay,
        false,
        &silhouettes,
        0.50,
    )
    .expect("tactical flat");

    assert!(rep.tactical_ghost_invariant_ok);
    assert!(rep.silhouettes[0].clamped_opacity <= TACTICAL_GHOST_MAX_OPACITY);
    assert_eq!(rep.silhouettes[0].clamped_elevation, 0.0);
}

#[test]
fn occlusion_instant_skip_hides_all_silhouettes_completely() {
    let layout = make_four_player_layout();
    let silhouettes = vec![SummonSilhouetteInput {
        silhouette_id: 42,
        label: "Skip Target".to_owned(),
        bounds: NormalizedRect::new(0.30, 0.25, 0.40, 0.50),
        requested_opacity: 0.90,
        requested_elevation: 1.0,
        is_priority_target: true,
    }];

    let rep = clamp_summon_silhouettes(
        &layout,
        TacticalClarityMode::CombatFocus3d,
        true,
        &silhouettes,
        DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
    )
    .expect("instant skip occlusion");

    assert!(rep.instant_skip);
    assert_eq!(rep.peak_zone_occlusion_fraction, 0.0);
    assert_eq!(rep.silhouettes[0].clamped_opacity, 0.0);
    assert_eq!(rep.silhouettes[0].clamped_elevation, 0.0);
    assert!(rep.silhouettes[0].hidden_by_skip);
}

#[test]
fn occlusion_rejects_invalid_fraction_limits() {
    let layout = make_four_player_layout();
    for bad in [-0.1_f32, 1.05_f32, f32::NAN, f32::INFINITY] {
        assert!(matches!(
            clamp_summon_silhouettes(&layout, TacticalClarityMode::Cinematic3d, false, &[], bad),
            Err(BoardClarityError::InvalidOcclusionLimit { .. })
        ));
    }
}

#[test]
fn combo_storm_compresses_within_600ms_budget_and_emits_loop_banners() {
    let stack = make_storm_stack(30);
    let plan = plan_combo_storm(
        &stack,
        StormPlaybackMode::CompressedAnimated,
        MAX_COMBO_STORM_DURATION_MS,
    )
    .expect("storm plan");

    assert_eq!(plan.raw_entry_count, 30);
    assert_eq!(plan.cluster_count, 3);
    assert_eq!(plan.loop_banner_count, 3);
    assert!(plan.uncompressed_duration_ms > MAX_COMBO_STORM_DURATION_MS);
    assert!(plan.total_duration_ms <= MAX_COMBO_STORM_DURATION_MS);
    assert!(plan.within_duration_budget);
    assert!(!plan.skip_applied);
    assert_eq!(plan.total_damage, 10);
    assert_eq!(plan.total_life_gain, 20);
    assert_eq!(plan.total_cards_drawn, 10);
}

#[test]
fn combo_storm_instant_skip_matches_animated_digest_bit_for_bit() {
    let stack = make_storm_stack(36);
    let parity = verify_storm_skip_parity(&stack).expect("parity check");

    assert!(parity.within_600ms_budget);
    assert!(parity.skip_is_zero_ms);
    assert_eq!(parity.instant_skip_duration_ms, INSTANT_SKIP_DURATION_MS);
    assert!(parity.exact_state_parity);
    assert!(parity.exact_order_parity);
    assert_eq!(parity.animated_digest, parity.instant_skip_digest);
}

#[test]
fn combo_storm_rejects_duration_cap_above_600ms() {
    let stack = make_storm_stack(8);
    assert!(matches!(
        plan_combo_storm(&stack, StormPlaybackMode::CompressedAnimated, 601),
        Err(BoardClarityError::InvalidStormDurationCap {
            requested_ms: 601,
            max_allowed_ms: 600,
        })
    ));
}

#[test]
fn combo_storm_handles_empty_stack_cleanly() {
    let parity = verify_storm_skip_parity(&[]).expect("empty stack");
    assert_eq!(parity.animated_duration_ms, 0);
    assert_eq!(parity.instant_skip_duration_ms, 0);
    assert!(parity.exact_state_parity);
    assert!(parity.exact_order_parity);
}

#[test]
fn showcase_report_passes_all_invariants_and_is_deterministic() {
    let first = run_board_clarity_governor_showcase();
    let second = run_board_clarity_governor_showcase();

    assert_eq!(first, second);
    assert!(first.all_passed);
    assert_eq!(first.swarm_token_count, SHOWCASE_SWARM_TOKEN_COUNT);
    assert!(first.hitboxes_ok);
    assert_eq!(first.color_vision_profiles_audited, 5);
    assert_eq!(first.contrast_halos_verified, 60);
    assert!(first.contrast_halos_ok);
    assert!(first.arrows_ok);
    assert!(first.arrows_visible_count <= first.arrows_budget_cap);
    assert!(first.occlusion_ok);
    assert!(first.storm_parity_ok);
    assert!(first.storm_animated_duration_ms <= MAX_COMBO_STORM_DURATION_MS);
    assert_eq!(first.storm_skip_duration_ms, 0);
    assert!(first.upstream_tabletop_hud_passed);
    assert!(first.upstream_telemetry_budget_ok);
    assert!(first.upstream_gpu_swarm_peak_tokens >= 1_024);
    assert_eq!(first.upstream_gpu_swarm_leaked_bytes, 0);
}

#[test]
fn showcase_json_round_trips_losslessly() {
    let json = run_board_clarity_governor_showcase_json().expect("json");
    let decoded: BoardClarityGovernorReport = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, run_board_clarity_governor_showcase());
}
