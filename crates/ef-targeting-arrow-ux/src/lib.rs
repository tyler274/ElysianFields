#![forbid(unsafe_code)]

//! Interactive Bezier targeting arrows, legal-target highlighter, and
//! Ward/Hexproof/Protection tooltips with pure integer math and scoped SVG markup.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod bezier_and_arrow_cap_bounds;
mod evaluator;
mod geometry;
mod overlay;
mod types;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    TargetArrowSelectedEvent, TargetableAnchor, TargetingArrowBevyPlugin, TargetingArrowClearEvent,
    TargetingArrowHoverEvent, TargetingArrowSetLinksEvent, TargetingArrowState,
};
pub use bezier_and_arrow_cap_bounds::{
    ActiveArrowPoolState, ArrowViewportBounds, BezierControlPoints, DEFAULT_BEZIER_SEGMENTS,
    DEFAULT_MAX_ACTIVE_ARROWS, MAX_ACTIVE_ARROWS, MAX_BEZIER_SEGMENTS, MAX_VIEWPORT_COORD,
    MIN_ACTIVE_ARROWS, MIN_BEZIER_SEGMENTS, MIN_VIEWPORT_COORD,
    TARGETING_ARROW_BOUNDS_KANI_HARNESS_COUNT, TargetingArrowBoundsError, clamp_active_arrows,
    clamp_bezier_segments, clamp_i32, clamp_max_active_arrows, clamp_point_to_viewport, clamp_u32,
};
pub use evaluator::{evaluate_target, evaluate_targets};
pub use geometry::{ArrowCurve, compute_arrow_curve, isqrt_u64};
pub use overlay::{
    ArrowLinkRequest, OverlayBuildOptions, RenderedArrow, TargetingOverlay,
    build_multi_target_chain, build_targeting_overlay, clear_overlay, escape_svg_text, fnv1a_64,
    fnv1a_64_hex, format_opacity_percent, showcase_targeting_arrow_ux,
};
pub use types::{
    ArrowKind, BlockReason, ManaColor, Point2i, TargetCandidate, TargetEvaluation,
    TargetHighlightState, TargetQuery, TargetingArrowError, WardCost, ZoneKind,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn base_candidate(id: u64, label: &str) -> TargetCandidate {
        TargetCandidate::new(id, label, ZoneKind::Battlefield, 1, Point2i::new(500, 300))
    }

    #[test]
    fn all_arrow_kinds_have_labels_and_colors() {
        for kind in ArrowKind::ALL {
            assert!(!kind.label().is_empty());
            assert!(kind.stroke_hex().starts_with('#'));
            assert_eq!(kind.stroke_hex().len(), 7);
        }
        assert!(ArrowKind::Attack.is_combat());
        assert!(ArrowKind::Block.is_combat());
        assert!(!ArrowKind::SpellTarget.is_combat());
        assert!(ArrowKind::AuraAttach.is_attachment());
        assert!(ArrowKind::EquipmentAttach.is_attachment());
        assert!(!ArrowKind::CommanderTarget.is_attachment());
    }

    #[test]
    fn legal_target_has_green_highlight_and_no_reasons() {
        let candidate = base_candidate(1, "Grizzly Bears");
        let query = TargetQuery::new(99, 0);
        let eval = evaluate_target(&candidate, &query);
        assert_eq!(eval.state, TargetHighlightState::Legal);
        assert!(eval.block_reasons.is_empty());
        assert_eq!(eval.glow_hex, "#22c55e");
        assert!(eval.ward_warning.is_none());
        assert_eq!(eval.primary_tooltip, "Legal target");
    }

    #[test]
    fn legal_target_with_indestructible_note_preserves_reminder() {
        let mut candidate = base_candidate(2, "Darksteel Myr");
        candidate.indestructible_note = Some("Indestructible".to_string());
        let eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(eval.state, TargetHighlightState::Legal);
        assert_eq!(eval.indestructible_note.as_deref(), Some("Indestructible"));
        assert!(eval.primary_tooltip.contains("Indestructible"));
    }

    #[test]
    fn legal_target_with_ward_returns_exact_warning() {
        let mut candidate = base_candidate(3, "Copper Sentinel");
        candidate.has_ward_cost = Some(WardCost::mana(2));
        let eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(eval.state, TargetHighlightState::LegalWithWard);
        assert_eq!(
            eval.ward_warning.as_deref(),
            Some("Ward \u{2014} Pay 2 mana; spell will be countered unless paid.")
        );
        assert_eq!(eval.primary_tooltip, eval.ward_warning.clone().unwrap());
        assert_eq!(eval.glow_hex, "#f59e0b");
    }

    #[test]
    fn ward_custom_cost_formats_warning() {
        let mut candidate = base_candidate(4, "Grave Warden");
        candidate.has_ward_cost = Some(WardCost::custom("Discard a card"));
        let eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(eval.state, TargetHighlightState::LegalWithWard);
        assert_eq!(
            eval.ward_warning.as_deref(),
            Some("Ward \u{2014} Discard a card; spell will be countered unless paid.")
        );
    }

    #[test]
    fn hexproof_blocks_opponent_but_allows_controller() {
        let mut candidate = base_candidate(5, "Invisible Stalker");
        candidate.has_hexproof = true;
        let opp_eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(opp_eval.state, TargetHighlightState::Illegal);
        assert!(opp_eval.block_reasons.contains(&BlockReason::Hexproof));
        assert!(opp_eval.primary_tooltip.contains("Hexproof"));

        let self_eval = evaluate_target(&candidate, &TargetQuery::new(99, 1));
        assert_eq!(self_eval.state, TargetHighlightState::Legal);
    }

    #[test]
    fn shroud_blocks_both_opponent_and_controller() {
        let mut candidate = base_candidate(6, "Calciderm");
        candidate.has_shroud = true;
        let opp_eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        let self_eval = evaluate_target(&candidate, &TargetQuery::new(99, 1));
        assert_eq!(opp_eval.state, TargetHighlightState::Illegal);
        assert_eq!(self_eval.state, TargetHighlightState::Illegal);
        assert!(opp_eval.block_reasons.contains(&BlockReason::Shroud));
        assert!(self_eval.primary_tooltip.contains("Shroud"));
    }

    #[test]
    fn protection_blocks_matching_source_color_only() {
        let mut candidate = base_candidate(7, "Silver Knight");
        candidate.protection_colors = vec![ManaColor::Red];

        let mut red_query = TargetQuery::new(99, 0);
        red_query.source_colors = vec![ManaColor::Red];
        let red_eval = evaluate_target(&candidate, &red_query);
        assert_eq!(red_eval.state, TargetHighlightState::Illegal);
        assert!(red_eval.block_reasons.contains(&BlockReason::Protection {
            color: ManaColor::Red
        }));
        assert!(red_eval.primary_tooltip.contains("Protection from Red"));

        let mut blue_query = TargetQuery::new(99, 0);
        blue_query.source_colors = vec![ManaColor::Blue];
        let blue_eval = evaluate_target(&candidate, &blue_query);
        assert_eq!(blue_eval.state, TargetHighlightState::Legal);
    }

    #[test]
    fn wrong_type_blocks_target() {
        let mut candidate = base_candidate(8, "Plains");
        candidate.is_matching_type = false;
        let eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(eval.state, TargetHighlightState::Illegal);
        assert!(eval.block_reasons.contains(&BlockReason::WrongType));
        assert!(eval.primary_tooltip.contains("Wrong type"));
    }

    #[test]
    fn wrong_controller_blocks_target() {
        let mut candidate = base_candidate(9, "Friendly Soldier");
        candidate.is_valid_controller_filter = false;
        let eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(eval.state, TargetHighlightState::Illegal);
        assert!(eval.block_reasons.contains(&BlockReason::WrongController));
        assert!(eval.primary_tooltip.contains("Wrong controller"));
    }

    #[test]
    fn phased_out_blocks_target() {
        let mut candidate = base_candidate(10, "Phased Golem");
        candidate.phase_out = true;
        let eval = evaluate_target(&candidate, &TargetQuery::new(99, 0));
        assert_eq!(eval.state, TargetHighlightState::Illegal);
        assert!(eval.block_reasons.contains(&BlockReason::PhasedOut));
        assert!(eval.primary_tooltip.contains("Phased out"));
    }

    #[test]
    fn already_targeted_blocks_unless_duplicates_allowed() {
        let candidate = base_candidate(11, "Target Dummy");
        let mut query = TargetQuery::new(99, 0);
        query.already_targeted_ids = vec![11];

        let blocked = evaluate_target(&candidate, &query);
        assert_eq!(blocked.state, TargetHighlightState::Illegal);
        assert!(
            blocked
                .block_reasons
                .contains(&BlockReason::AlreadyTargeted)
        );

        query.allow_duplicate_targets = true;
        let allowed = evaluate_target(&candidate, &query);
        assert_eq!(allowed.state, TargetHighlightState::Legal);
    }

    #[test]
    fn out_of_zone_blocks_target() {
        let mut candidate = base_candidate(12, "Graveyard Relic");
        candidate.zone = ZoneKind::Graveyard;
        let query = TargetQuery::new(99, 0);
        let eval = evaluate_target(&candidate, &query);
        assert_eq!(eval.state, TargetHighlightState::Illegal);
        assert!(eval.block_reasons.contains(&BlockReason::OutOfZone {
            zone: ZoneKind::Graveyard
        }));
        assert!(eval.primary_tooltip.contains("Graveyard"));
    }

    #[test]
    fn evaluate_targets_preserves_order_and_multiple_block_reasons() {
        let mut multi_bad = base_candidate(20, "Multi Blocked");
        multi_bad.has_shroud = true;
        multi_bad.has_hexproof = true;
        multi_bad.is_matching_type = false;

        let good = base_candidate(21, "Good Target");
        let results = evaluate_targets(&[multi_bad, good], &TargetQuery::new(99, 0));
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].object_id, 20);
        assert!(results[0].block_reasons.len() >= 3);
        assert_eq!(results[1].object_id, 21);
        assert_eq!(results[1].state, TargetHighlightState::Legal);
    }

    #[test]
    fn ignore_hexproof_and_ignore_ward_flags_work() {
        let mut candidate = base_candidate(22, "Arcane Shieldbearer");
        candidate.has_hexproof = true;
        candidate.has_ward_cost = Some(WardCost::mana(3));

        let mut query = TargetQuery::new(99, 0);
        query.ignore_hexproof = true;
        query.ignore_ward = true;

        let eval = evaluate_target(&candidate, &query);
        assert_eq!(eval.state, TargetHighlightState::Legal);
        assert!(eval.ward_warning.is_none());
    }

    #[test]
    fn integer_sqrt_exact_and_monotonic() {
        assert_eq!(isqrt_u64(0), 0);
        assert_eq!(isqrt_u64(1), 1);
        assert_eq!(isqrt_u64(4), 2);
        assert_eq!(isqrt_u64(15), 3);
        assert_eq!(isqrt_u64(16), 4);
        assert_eq!(isqrt_u64(1_000_000), 1_000);
        let big = 1_234_567_890_u64;
        let r = isqrt_u64(big);
        assert!(r * r <= big);
        assert!((r + 1) * (r + 1) > big);
    }

    #[test]
    fn arrow_curve_horizontal_symmetry_when_reversed() {
        let a = Point2i::new(200, 500);
        let b = Point2i::new(1000, 500);
        let ab = compute_arrow_curve(a, b, 140, 16, 8);
        let ba = compute_arrow_curve(b, a, 140, 16, 8);

        assert_eq!(ab.span_px, ba.span_px);
        assert_eq!(ab.arc_height_px, ba.arc_height_px);
        assert_eq!(ab.quadratic_control, ba.quadratic_control);
        assert_eq!(ab.badge_center, ba.badge_center);
        assert_eq!(ab.control_1, ba.control_2);
        assert_eq!(ab.control_2, ba.control_1);
        assert!(ab.quadratic_control.y < a.y);
    }

    #[test]
    fn arrow_curve_arc_scales_with_span() {
        let short = compute_arrow_curve(Point2i::new(0, 0), Point2i::new(100, 0), 140, 16, 8);
        let long = compute_arrow_curve(Point2i::new(0, 0), Point2i::new(600, 0), 140, 16, 8);
        assert!(long.arc_height_px > short.arc_height_px);
        assert!(long.arc_height_px <= 140);
    }

    #[test]
    fn arrow_curve_zero_span_is_safe() {
        let p = Point2i::new(300, 400);
        let curve = compute_arrow_curve(p, p, 140, 16, 8);
        assert_eq!(curve.span_px, 0);
        assert_eq!(curve.arc_height_px, 0);
        assert_eq!(curve.badge_center, p);
        assert_eq!(curve.arrowhead_tip, p);
    }

    #[test]
    fn scoped_svg_ids_are_unique_across_and_within_overlays() {
        let reqs = vec![
            ArrowLinkRequest {
                source_id: 1,
                source_label: "Src".to_string(),
                source_anchor: Point2i::new(100, 800),
                target_id: 2,
                target_label: "T1".to_string(),
                target_anchor: Point2i::new(400, 200),
                kind: ArrowKind::SpellTarget,
                order_index: Some(1),
                highlight: TargetHighlightState::Legal,
                tooltip: "Legal".to_string(),
                ward_warning: None,
            },
            ArrowLinkRequest {
                source_id: 1,
                source_label: "Src".to_string(),
                source_anchor: Point2i::new(100, 800),
                target_id: 3,
                target_label: "T2".to_string(),
                target_anchor: Point2i::new(800, 200),
                kind: ArrowKind::ActivatedAbility,
                order_index: Some(2),
                highlight: TargetHighlightState::LegalWithWard,
                tooltip: "Ward".to_string(),
                ward_warning: Some(
                    "Ward \u{2014} Pay 2 mana; spell will be countered unless paid.".to_string(),
                ),
            },
        ];

        let ov_a =
            build_targeting_overlay(&reqs, &[], &OverlayBuildOptions::new("board-a")).unwrap();
        let ov_b =
            build_targeting_overlay(&reqs, &[], &OverlayBuildOptions::new("board-b")).unwrap();

        let mut seen = HashSet::new();
        for ov in [&ov_a, &ov_b] {
            for arrow in &ov.arrows {
                assert!(seen.insert(arrow.marker_id.clone()));
                assert!(seen.insert(arrow.path_id.clone()));
                if let Some(bid) = &arrow.badge_id {
                    assert!(seen.insert(bid.clone()));
                }
            }
        }
        assert!(ov_a.svg_markup.contains("board-a-arrow-0-head"));
        assert!(ov_b.svg_markup.contains("board-b-arrow-0-head"));
    }

    #[test]
    fn hover_dims_non_hovered_arrows_without_floats() {
        let reqs = build_multi_target_chain(
            1,
            "Forked Bolt",
            Point2i::new(500, 900),
            ArrowKind::SpellTarget,
            &[
                (10, "A".to_string(), Point2i::new(300, 200)),
                (20, "B".to_string(), Point2i::new(600, 200)),
                (30, "C".to_string(), Point2i::new(900, 200)),
            ],
            &[],
        );
        let mut opts = OverlayBuildOptions::new("hover-test");
        opts.hovered_arrow_index = Some(1);
        opts.dim_opacity_percent = 25;

        let overlay = build_targeting_overlay(&reqs, &[], &opts).unwrap();
        assert_eq!(overlay.arrows[0].opacity_percent, 25);
        assert!(overlay.arrows[0].is_dimmed);
        assert_eq!(overlay.arrows[1].opacity_percent, 100);
        assert!(overlay.arrows[1].is_hovered);
        assert_eq!(overlay.arrows[2].opacity_percent, 25);
        assert!(overlay.svg_markup.contains("opacity=\"0.25\""));
        assert!(overlay.svg_markup.contains("opacity=\"1.00\""));
    }

    #[test]
    fn clear_overlay_is_instant_zero_ms() {
        let showcase = showcase_targeting_arrow_ux();
        assert!(!showcase.is_cleared);
        assert!(!showcase.arrows.is_empty());

        let cleared = clear_overlay(&showcase);
        assert!(cleared.is_cleared);
        assert_eq!(cleared.clear_duration_ms, 0);
        assert!(cleared.arrows.is_empty());
        assert!(cleared.svg_markup.contains("data-cleared=\"true\""));
    }

    #[test]
    fn validation_rejects_bad_overlay_inputs() {
        assert!(matches!(
            build_targeting_overlay(&[], &[], &OverlayBuildOptions::new("")),
            Err(TargetingArrowError::EmptyOverlayId)
        ));
        assert!(matches!(
            build_targeting_overlay(&[], &[], &OverlayBuildOptions::new("bad id!")),
            Err(TargetingArrowError::InvalidOverlayIdChar(' '))
        ));
        let mut bad_hover = OverlayBuildOptions::new("ok-id");
        bad_hover.hovered_arrow_index = Some(2);
        assert!(matches!(
            build_targeting_overlay(&[], &[], &bad_hover),
            Err(TargetingArrowError::InvalidHoverIndex { index: 2, count: 0 })
        ));
        let mut bad_opacity = OverlayBuildOptions::new("ok-id");
        bad_opacity.dim_opacity_percent = 120;
        assert!(matches!(
            build_targeting_overlay(&[], &[], &bad_opacity),
            Err(TargetingArrowError::InvalidOpacityPercent(120))
        ));
    }

    #[test]
    fn svg_text_escaping_prevents_markup_injection() {
        let escaped = escape_svg_text("Ward <2> & \"cost\" 'x'");
        assert_eq!(escaped, "Ward &lt;2&gt; &amp; &quot;cost&quot; &#39;x&#39;");
    }

    #[test]
    fn format_opacity_percent_handles_boundaries() {
        assert_eq!(format_opacity_percent(0), "0.00");
        assert_eq!(format_opacity_percent(5), "0.05");
        assert_eq!(format_opacity_percent(30), "0.30");
        assert_eq!(format_opacity_percent(100), "1.00");
        assert_eq!(format_opacity_percent(255), "1.00");
    }

    #[test]
    fn showcase_json_round_trip_and_determinism() {
        let first = showcase_targeting_arrow_ux();
        let second = showcase_targeting_arrow_ux();
        assert_eq!(first, second);
        assert_eq!(first.digest_hex, second.digest_hex);
        assert_eq!(first.digest_hex.len(), 16);

        let json = serde_json::to_string(&first).expect("serialize overlay");
        let decoded: TargetingOverlay = serde_json::from_str(&json).expect("deserialize overlay");
        assert_eq!(first, decoded);
    }

    #[test]
    fn every_arrow_kind_renders_in_overlay() {
        let requests: Vec<ArrowLinkRequest> = ArrowKind::ALL
            .iter()
            .enumerate()
            .map(|(i, &kind)| ArrowLinkRequest {
                source_id: 100 + i as u64,
                source_label: format!("Src {i}"),
                source_anchor: Point2i::new(100 + (i as i32) * 80, 850),
                target_id: 200 + i as u64,
                target_label: format!("Dst {i}"),
                target_anchor: Point2i::new(200 + (i as i32) * 80, 220),
                kind,
                order_index: Some((i + 1) as u32),
                highlight: TargetHighlightState::Legal,
                tooltip: kind.label().to_string(),
                ward_warning: None,
            })
            .collect();

        let overlay =
            build_targeting_overlay(&requests, &[], &OverlayBuildOptions::new("all-kinds"))
                .unwrap();
        assert_eq!(overlay.arrows.len(), ArrowKind::ALL.len());
        for kind in ArrowKind::ALL {
            assert!(overlay.svg_markup.contains(kind.label()));
        }
    }

    #[test]
    fn fnv1a_known_vector_matches() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64_hex(b"hello"), "a430d84680aabd0b");
    }
}
