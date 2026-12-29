#![forbid(unsafe_code)]
//! Regression tests from the G140 audit of `ef-render-viewport-plan`.

use ef_render_viewport_plan::{
    HosieryPassSpec, HosieryWeaveKind, PlatformRenderTarget, RenderPassKind, RenderPassNode,
    adapt_hosiery_spec_for_target, plan_viewport_render_graph, validate_hosiery_spec,
    validate_pass_dag,
};

#[test]
fn extreme_hero_count_saturates_vram_without_panic_or_wrap() {
    for target in PlatformRenderTarget::ALL {
        let plan = plan_viewport_render_graph(target, 1920, 1080, 300_000_000);
        assert!(plan.total_vram_mb > target.vram_budget_mb());
        assert!(!plan.vram_budget_ok);
        assert!(!plan.frame_budget_ok);
    }
}

#[test]
fn adapt_hosiery_spec_sanitizes_nan_and_inf_in_all_fields() {
    let poisoned = HosieryPassSpec {
        weave_kind: HosieryWeaveKind::DiamondFishnet,
        denier: f32::NAN,
        anisotropic_ratio: f32::NAN,
        moire_filter_strength: f32::NAN,
        energy_conserving_fresnel: f32::INFINITY,
        skin_transmission_tint: [f32::NAN, f32::NEG_INFINITY, 2.5],
        max_screen_coverage_px: f32::NAN,
    };

    for target in PlatformRenderTarget::ALL {
        let plan = adapt_hosiery_spec_for_target(&poisoned, target, 2);
        let eff = &plan.effective_spec;
        assert!(eff.denier.is_finite());
        assert!(eff.anisotropic_ratio.is_finite());
        assert!(eff.moire_filter_strength.is_finite());
        assert!(eff.energy_conserving_fresnel.is_finite());
        assert!(eff.max_screen_coverage_px.is_finite());
        assert!(
            eff.skin_transmission_tint
                .iter()
                .all(|c| c.is_finite() && (0.0..=1.0).contains(c))
        );
        assert!(
            validate_hosiery_spec(eff, target).is_ok(),
            "sanitized fallback spec must validate on {target:?}"
        );
    }
}

#[test]
fn duplicate_dependency_edges_are_deduplicated_in_dag_validation() {
    let passes = vec![
        RenderPassNode {
            pass_id: "a".to_owned(),
            kind: RenderPassKind::ShadowOrBvhBuild,
            estimated_ms: 1.0,
            vram_mb: 8,
            depends_on: Vec::new(),
        },
        RenderPassNode {
            pass_id: "b".to_owned(),
            kind: RenderPassKind::GBufferAndCardSlabs,
            estimated_ms: 1.0,
            vram_mb: 8,
            depends_on: vec!["a".to_owned(), "a".to_owned(), "a".to_owned()],
        },
    ];
    let order = validate_pass_dag(&passes).expect("duplicate valid deps stay acyclic");
    assert_eq!(order, vec!["a".to_owned(), "b".to_owned()]);
}
