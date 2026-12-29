//! G144.49 QA audit suite for `ef-cosmetics-playmats`:
//! - Entitlement gate rejects control/invisible/bidi chars in item/fallback IDs and pay-to-win stats
//! - Commercial builds reroute non-commercial cosmetics cleanly to fallback IDs
//! - VRAM and foil shader budgets enforce mobile/WebGPU and reduced-motion ceilings

#![forbid(unsafe_code)]

use ef_cosmetics_playmats::{
    CosmeticEntitlementRecord, CosmeticSlotKind, DistributionProfile, EntitlementBudgetError,
    FOIL_BUDGET_FULL_BPS, FoilBudgetRequest, FoilShaderTier, MOBILE_WEBGPU_FOIL_CAP_BPS,
    MOBILE_WEBGPU_VRAM_CAP_MB, REDUCED_MOTION_FOIL_CAP_BPS, RenderBudgetTarget,
    evaluate_cosmetic_entitlement, resolve_match_foil_budget,
};

#[test]
fn entitlement_gate_blocks_control_bidi_ids_and_pay_to_win_stats() {
    for bad_id in [
        "",
        "   ",
        "mat\nspoof",
        "mat\u{0085}nel",
        "mat\u{202E}rlo",
        "mat\u{200B}zwsp",
        "mat\u{00AD}shy",
        "mat\u{180E}mvs",
        "mat\u{2061}math",
    ] {
        let rec = CosmeticEntitlementRecord {
            item_id: bad_id.to_owned(),
            slot: CosmeticSlotKind::Playmat,
            owned: true,
            commercial_safe: true,
            power_delta: 0,
            toughness_delta: 0,
            mana_discount: 0,
            fallback_id: "default-mat".to_owned(),
        };
        assert!(
            matches!(
                evaluate_cosmetic_entitlement(&rec, DistributionProfile::Commercial),
                Err(EntitlementBudgetError::EmptyItemId)
            ),
            "expected rejection for {bad_id:?}"
        );
    }

    let p2w = CosmeticEntitlementRecord {
        item_id: "mat.p2w".to_owned(),
        slot: CosmeticSlotKind::Sleeve,
        owned: true,
        commercial_safe: true,
        power_delta: 1,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: "default-sleeve".to_owned(),
    };
    assert!(matches!(
        evaluate_cosmetic_entitlement(&p2w, DistributionProfile::Commercial),
        Err(EntitlementBudgetError::PayToWinStatRejected { .. })
    ));

    let non_comm = CosmeticEntitlementRecord {
        item_id: "mat.nc".to_owned(),
        slot: CosmeticSlotKind::Avatar,
        owned: true,
        commercial_safe: false,
        power_delta: 0,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: "default-avatar".to_owned(),
    };
    let decision = evaluate_cosmetic_entitlement(&non_comm, DistributionProfile::Commercial)
        .expect("commercial fallback");
    assert!(decision.fallback_used);
    assert_eq!(decision.equipped_id, "default-avatar");
}

#[test]
fn foil_budget_enforces_mobile_webgpu_and_reduced_motion_caps() {
    assert!(matches!(
        resolve_match_foil_budget(FoilBudgetRequest {
            target: RenderBudgetTarget::DesktopDiscrete,
            requested_vram_mb: 128,
            requested_foil_bps: FOIL_BUDGET_FULL_BPS + 1,
            reduced_motion: false,
        }),
        Err(EntitlementBudgetError::FoilBudgetOutOfRange { .. })
    ));

    let mobile = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::MobileWebGpu,
        requested_vram_mb: 512,
        requested_foil_bps: 9_000,
        reduced_motion: false,
    })
    .expect("mobile budget ok");
    assert_eq!(mobile.effective_vram_mb, MOBILE_WEBGPU_VRAM_CAP_MB);
    assert_eq!(mobile.effective_foil_bps, MOBILE_WEBGPU_FOIL_CAP_BPS);
    assert!(mobile.fallback_applied);

    let reduced = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::DesktopDiscrete,
        requested_vram_mb: 256,
        requested_foil_bps: 9_000,
        reduced_motion: true,
    })
    .expect("reduced motion budget ok");
    assert_eq!(reduced.effective_foil_bps, REDUCED_MOTION_FOIL_CAP_BPS);
    assert_eq!(reduced.shader_tier, FoilShaderTier::FlatSafe);
}
