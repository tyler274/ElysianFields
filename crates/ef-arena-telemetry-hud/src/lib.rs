#![forbid(unsafe_code)]
//! Accessible Beyond-Arena match HUD narration, colorblind tokens, and 1,000-token LOD telemetry.

pub mod accessibility;
#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod telemetry;
pub mod telemetry_window_and_frame_budget_bounds;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::ArenaTelemetryHudBevyPlugin;

pub use accessibility::{
    AccessibilityError, AccessibleManaToken, ColorVisionProfile, DEFAULT_HUD_BACKGROUND_HEX,
    HIGH_CONTRAST_BACKGROUND_HEX, NARRATION_PRIORITY_ALERT, NARRATION_PRIORITY_AMBIENT,
    NARRATION_PRIORITY_CLUSTER, NARRATION_PRIORITY_PHASE, NARRATION_PRIORITY_STACK, NarrationEvent,
    WCAG_AA_MIN_CONTRAST_X100, WCAG_AAA_MIN_CONTRAST_X100, accessible_mana_token,
    all_shape_glyphs_unique, build_accessible_mana_palette, build_match_narration_stream,
    compute_wcag_contrast_ratio_x100, parse_hex_rgb, relative_luminance,
    sort_narration_by_priority,
};
pub use telemetry::{
    ArenaTelemetryHudReport, COMBAT_FOCUS_TOKEN_THRESHOLD, CRITICAL_HESITATION_SECS,
    DEFAULT_MAX_DRAW_CALL_BUDGET, ELEVATED_HESITATION_SECS, HintPriorityItem, HudLodTelemetry,
    MAX_SUPPORTED_HESITATION_SECS, MAX_SUPPORTED_TOKEN_COUNT, TACTICAL_FLAT_TOKEN_THRESHOLD,
    TelemetryHudError, build_arena_telemetry_hud, recommended_clarity_mode,
    run_arena_telemetry_hud_showcase,
};
pub use telemetry_window_and_frame_budget_bounds::{
    CRITICAL_FRAME_BUDGET_US, DEFAULT_TELEMETRY_WINDOW_CAP, ELEVATED_FRAME_BUDGET_US,
    FrameBudgetAlertTier, FrameTimePercentilesUs, MAX_TELEMETRY_WINDOW_CAP,
    MIN_TELEMETRY_WINDOW_CAP, TARGET_60FPS_FRAME_BUDGET_US, TelemetryFrameSample,
    TelemetryRingWindow, WARNING_FRAME_BUDGET_US, clamp_telemetry_window_cap_pure,
    classify_frame_budget_alert_pure, compute_percentiles_from_sorted_pure,
    enforce_percentile_ordering_pure, percentile_index_pure, window_push_len_pure,
};

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ef_arena_table_ux::{
        DEFAULT_MAX_HERO_3D_MODELS, DEFAULT_MAX_TOTAL_3D_ENTITIES, TacticalClarityMode,
    };
    use ef_live_client_loop::{ActiveSessionKind, ClientScreen};
    use ef_mtg_tutorial::HintTriggerReason;

    use super::*;

    #[test]
    fn all_five_color_vision_profiles_are_enumerated_and_display_cleanly() {
        assert_eq!(ColorVisionProfile::ALL.len(), 5);
        let mut slugs = BTreeSet::new();
        for profile in ColorVisionProfile::ALL {
            assert_eq!(profile.to_string(), profile.as_str());
            assert!(!profile.label().is_empty());
            assert!(slugs.insert(profile.as_str()));
        }
        assert_eq!(ColorVisionProfile::default(), ColorVisionProfile::Standard);
    }

    #[test]
    fn every_profile_satisfies_wcag_aa_and_high_contrast_satisfies_aaa() {
        for profile in ColorVisionProfile::ALL {
            let palette = build_accessible_mana_palette(profile).expect("valid palette");
            assert_eq!(palette.len(), 6);
            let min_required = if profile == ColorVisionProfile::HighContrast {
                WCAG_AAA_MIN_CONTRAST_X100
            } else {
                WCAG_AA_MIN_CONTRAST_X100
            };
            for token in &palette {
                let recomputed =
                    compute_wcag_contrast_ratio_x100(&token.hex_rgb, profile.background_hex())
                        .expect("valid contrast");
                assert_eq!(token.contrast_ratio_x100, recomputed);
                assert!(
                    token.contrast_ratio_x100 >= min_required,
                    "profile {profile} symbol {} contrast {} < {min_required}",
                    token.symbol,
                    token.contrast_ratio_x100
                );
            }
        }
    }

    #[test]
    fn every_profile_has_unique_symbols_and_unique_shape_glyphs() {
        for profile in ColorVisionProfile::ALL {
            let palette = build_accessible_mana_palette(profile).expect("valid palette");
            assert!(all_shape_glyphs_unique(&palette));
            let symbols: BTreeSet<char> = palette.iter().map(|t| t.symbol).collect();
            assert_eq!(symbols.len(), 6);
            for expected in ['W', 'U', 'B', 'R', 'G', 'C'] {
                assert!(symbols.contains(&expected));
            }
        }
    }

    #[test]
    fn colorblind_profiles_shift_confusable_hues_from_standard() {
        let std_r = accessible_mana_token(ColorVisionProfile::Standard, 'R')
            .expect("lookup")
            .expect("red token");
        let pro_r = accessible_mana_token(ColorVisionProfile::Protanopia, 'R')
            .expect("lookup")
            .expect("red token");
        let deu_r = accessible_mana_token(ColorVisionProfile::Deuteranopia, 'R')
            .expect("lookup")
            .expect("red token");
        let std_u = accessible_mana_token(ColorVisionProfile::Standard, 'U')
            .expect("lookup")
            .expect("blue token");
        let tri_u = accessible_mana_token(ColorVisionProfile::Tritanopia, 'U')
            .expect("lookup")
            .expect("blue token");

        assert_ne!(std_r.hex_rgb, pro_r.hex_rgb);
        assert_ne!(std_r.hex_rgb, deu_r.hex_rgb);
        assert_ne!(std_u.hex_rgb, tri_u.hex_rgb);
    }

    #[test]
    fn accessible_mana_token_lookup_is_case_insensitive_and_none_for_unknown() {
        let lower = accessible_mana_token(ColorVisionProfile::Standard, 'g').expect("lookup");
        let upper = accessible_mana_token(ColorVisionProfile::Standard, 'G').expect("lookup");
        assert_eq!(lower, upper);
        assert!(lower.is_some());
        assert_eq!(
            accessible_mana_token(ColorVisionProfile::Standard, 'Z').expect("lookup"),
            None
        );
    }

    #[test]
    fn invalid_hex_colors_fail_closed_and_wcag_extremes_match_spec() {
        assert_eq!(
            compute_wcag_contrast_ratio_x100("#FFFFFF", "#000000").expect("contrast"),
            2_100
        );
        assert_eq!(
            compute_wcag_contrast_ratio_x100("#123456", "#123456").expect("contrast"),
            100
        );
        assert!(matches!(
            parse_hex_rgb("FFFFFF"),
            Err(AccessibilityError::InvalidHexColor { .. })
        ));
        assert!(matches!(
            parse_hex_rgb("#ZZZZZZ"),
            Err(AccessibilityError::InvalidHexColor { .. })
        ));
        assert!(matches!(
            parse_hex_rgb("#FFF"),
            Err(AccessibilityError::InvalidHexColor { .. })
        ));
    }

    #[test]
    fn duplicate_shape_glyph_detector_rejects_collisions_and_empty_glyphs() {
        let mut palette = build_accessible_mana_palette(ColorVisionProfile::Standard).expect("ok");
        palette[1].shape_glyph = palette[0].shape_glyph.clone();
        assert!(!all_shape_glyphs_unique(&palette));

        palette[1].shape_glyph.clear();
        assert!(!all_shape_glyphs_unique(&palette));
    }

    #[test]
    fn narration_events_are_ordered_by_priority_then_monotonic_seq() {
        let report = build_arena_telemetry_hud(ColorVisionProfile::Standard, 1_000, 20)
            .expect("build report");
        assert!(report.narration_events.len() >= 4);

        for pair in report.narration_events.windows(2) {
            let a = &pair[0];
            let b = &pair[1];
            assert!(
                a.priority > b.priority || (a.priority == b.priority && a.seq < b.seq),
                "narration out of order: {a:?} before {b:?}"
            );
        }

        // Highest priority should be an alert covering combo loops or hesitation.
        assert_eq!(
            report.narration_events[0].priority,
            NARRATION_PRIORITY_ALERT
        );
        assert_eq!(report.narration_events[0].role_label, "alert");
    }

    #[test]
    fn narration_stream_reports_idle_guidance_when_below_hesitation_threshold() {
        let report =
            build_arena_telemetry_hud(ColorVisionProfile::Standard, 40, 4).expect("build report");
        assert!(
            report
                .narration_events
                .iter()
                .any(|event| event.compact_badge == "IDLE 4s")
        );
        assert!(
            !report
                .narration_events
                .iter()
                .any(|event| event.compact_badge.starts_with("HINT "))
        );
    }

    #[test]
    fn thousand_token_swarm_clusters_efficiently_and_meets_draw_call_budget() {
        let report = build_arena_telemetry_hud(ColorVisionProfile::Deuteranopia, 1_000, 15)
            .expect("1000 token report");
        let lod = &report.hud_lod_telemetry;

        assert_eq!(lod.token_count, 1_000);
        assert!(lod.cluster_count <= 8);
        assert_eq!(
            lod.active_clarity_mode,
            TacticalClarityMode::TacticalFlatOverlay
        );
        assert!(lod.estimated_draw_calls <= DEFAULT_MAX_DRAW_CALL_BUDGET);
        assert!(lod.budget_ok);
        assert_eq!(report.ecs_budget_telemetry.total_tokens_represented, 1_000);
        assert_eq!(
            report.ecs_budget_telemetry.max_hero_budget,
            DEFAULT_MAX_HERO_3D_MODELS
        );
        assert_eq!(
            report.ecs_budget_telemetry.max_total_budget,
            DEFAULT_MAX_TOTAL_3D_ENTITIES
        );
        assert!(report.ecs_budget_telemetry.budget_ok);
        assert_eq!(lod.hero_3d_count, 0);
        assert_eq!(lod.total_3d_count, 0);
    }

    #[test]
    fn clarity_mode_escalates_across_token_density_thresholds() {
        assert_eq!(
            recommended_clarity_mode(50),
            TacticalClarityMode::Cinematic3d
        );
        assert_eq!(
            recommended_clarity_mode(COMBAT_FOCUS_TOKEN_THRESHOLD),
            TacticalClarityMode::CombatFocus3d
        );
        assert_eq!(
            recommended_clarity_mode(TACTICAL_FLAT_TOKEN_THRESHOLD),
            TacticalClarityMode::TacticalFlatOverlay
        );

        let small = build_arena_telemetry_hud(ColorVisionProfile::Standard, 40, 0).expect("small");
        let mid = build_arena_telemetry_hud(ColorVisionProfile::Standard, 300, 0).expect("mid");
        let large = build_arena_telemetry_hud(ColorVisionProfile::Standard, 1_000, 0).expect("big");

        assert_eq!(
            small.hud_lod_telemetry.active_clarity_mode,
            TacticalClarityMode::Cinematic3d
        );
        assert!(small.hud_lod_telemetry.hero_3d_count > 0);
        assert_eq!(
            mid.hud_lod_telemetry.active_clarity_mode,
            TacticalClarityMode::CombatFocus3d
        );
        assert_eq!(
            large.hud_lod_telemetry.active_clarity_mode,
            TacticalClarityMode::TacticalFlatOverlay
        );
        assert!(small.hud_lod_telemetry.budget_ok);
        assert!(mid.hud_lod_telemetry.budget_ok);
        assert!(large.hud_lod_telemetry.budget_ok);
    }

    #[test]
    fn combo_stack_compression_emits_loop_banners_for_dense_boards() {
        let report = build_arena_telemetry_hud(ColorVisionProfile::Tritanopia, 900, 12)
            .expect("dense report");
        let lod = &report.hud_lod_telemetry;

        assert!(lod.stack_raw_entries > lod.stack_cluster_count);
        assert_eq!(lod.loop_banner_count, 1);
        assert!(
            report
                .narration_events
                .iter()
                .any(|event| event.compact_badge.starts_with("LOOP x"))
        );
    }

    #[test]
    fn hesitation_hints_escalate_and_promote_rewind_and_clarity_at_critical_pause() {
        let calm = build_arena_telemetry_hud(ColorVisionProfile::Standard, 1_000, 3).expect("calm");
        let nudged =
            build_arena_telemetry_hud(ColorVisionProfile::Standard, 1_000, 15).expect("nudged");
        let critical = build_arena_telemetry_hud(
            ColorVisionProfile::Standard,
            1_000,
            CRITICAL_HESITATION_SECS,
        )
        .expect("critical");

        let calm_top = calm
            .hud_lod_telemetry
            .hint_priority_queue
            .first()
            .expect("calm has loop hint");
        let nudged_top = nudged
            .hud_lod_telemetry
            .hint_priority_queue
            .first()
            .expect("nudged has hints");
        let critical_top = critical
            .hud_lod_telemetry
            .hint_priority_queue
            .first()
            .expect("critical has hints");

        assert!(
            nudged.hud_lod_telemetry.hint_priority_queue.len()
                > calm.hud_lod_telemetry.hint_priority_queue.len()
        );
        assert!(nudged_top.urgency_score > calm_top.urgency_score);
        assert!(critical_top.urgency_score > nudged_top.urgency_score);
        assert_eq!(
            critical_top.trigger_reason,
            HintTriggerReason::HesitationAssist
        );
        assert!(critical_top.allow_safe_rewind);

        // Verify strictly 1-based monotonic ranks and non-increasing urgency scores.
        for (idx, item) in critical
            .hud_lod_telemetry
            .hint_priority_queue
            .iter()
            .enumerate()
        {
            assert_eq!(usize::from(item.rank), idx + 1);
        }
        for pair in critical.hud_lod_telemetry.hint_priority_queue.windows(2) {
            assert!(pair[0].urgency_score >= pair[1].urgency_score);
        }
    }

    #[test]
    fn client_loop_bridge_enters_active_match_table_session() {
        let report = run_arena_telemetry_hud_showcase();
        assert_eq!(report.active_screen, ClientScreen::MatchTable);
        assert_eq!(report.session_kind, ActiveSessionKind::StoryCampaign);
        assert_ne!(report.client_digest, 0);
        assert_ne!(report.digest, 0);
    }

    #[test]
    fn invalid_token_counts_and_excessive_hesitation_are_rejected() {
        assert_eq!(
            build_arena_telemetry_hud(ColorVisionProfile::Standard, 0, 10),
            Err(TelemetryHudError::InvalidTokenCount {
                token_count: 0,
                max: MAX_SUPPORTED_TOKEN_COUNT,
            })
        );
        assert_eq!(
            build_arena_telemetry_hud(
                ColorVisionProfile::Standard,
                MAX_SUPPORTED_TOKEN_COUNT + 1,
                10,
            ),
            Err(TelemetryHudError::InvalidTokenCount {
                token_count: MAX_SUPPORTED_TOKEN_COUNT + 1,
                max: MAX_SUPPORTED_TOKEN_COUNT,
            })
        );
        assert_eq!(
            build_arena_telemetry_hud(
                ColorVisionProfile::Standard,
                100,
                MAX_SUPPORTED_HESITATION_SECS + 1,
            ),
            Err(TelemetryHudError::InvalidHesitationSecs {
                hesitation_secs: MAX_SUPPORTED_HESITATION_SECS + 1,
                max: MAX_SUPPORTED_HESITATION_SECS,
            })
        );
    }

    #[test]
    fn identical_inputs_are_bit_for_bit_deterministic_and_distinct_inputs_diverge() {
        let a = build_arena_telemetry_hud(ColorVisionProfile::Protanopia, 1_000, 24).expect("a");
        let b = build_arena_telemetry_hud(ColorVisionProfile::Protanopia, 1_000, 24).expect("b");
        let c = build_arena_telemetry_hud(ColorVisionProfile::HighContrast, 1_000, 24).expect("c");

        assert_eq!(a, b);
        assert_eq!(a.digest, b.digest);
        assert_ne!(a.digest, c.digest);
    }

    #[test]
    fn report_and_core_types_round_trip_through_serde_json() {
        let report = run_arena_telemetry_hud_showcase();
        let json = serde_json::to_string(&report).expect("serialize report");
        let decoded: ArenaTelemetryHudReport =
            serde_json::from_str(&json).expect("deserialize report");
        assert_eq!(report, decoded);

        let token = &report.mana_tokens[0];
        let token_json = serde_json::to_string(token).expect("serialize token");
        let token_decoded: AccessibleManaToken =
            serde_json::from_str(&token_json).expect("deserialize token");
        assert_eq!(token, &token_decoded);

        let event = &report.narration_events[0];
        let event_json = serde_json::to_string(event).expect("serialize event");
        let event_decoded: NarrationEvent =
            serde_json::from_str(&event_json).expect("deserialize event");
        assert_eq!(event, &event_decoded);
    }

    #[test]
    fn max_supported_token_count_stays_within_draw_call_budget() {
        let report = build_arena_telemetry_hud(
            ColorVisionProfile::HighContrast,
            MAX_SUPPORTED_TOKEN_COUNT,
            ELEVATED_HESITATION_SECS,
        )
        .expect("max supported tokens");
        assert_eq!(
            report.hud_lod_telemetry.token_count,
            MAX_SUPPORTED_TOKEN_COUNT
        );
        assert!(report.hud_lod_telemetry.budget_ok);
        assert_eq!(
            report.ecs_budget_telemetry.total_tokens_represented,
            u64::from(MAX_SUPPORTED_TOKEN_COUNT)
        );
        assert!(report.min_contrast_ratio_x100 >= WCAG_AAA_MIN_CONTRAST_X100);
    }
}
