#![forbid(unsafe_code)]
//! Integration tests for cosmetic entitlement gating (zero pay-to-win stats)
//! and per-match VRAM/foil shader budget caps with mobile/WebGPU fallbacks.

use ef_cosmetics_playmats::{
    CosmeticEntitlementRecord, CosmeticSlotKind, DESKTOP_FOIL_CAP_BPS, DESKTOP_VRAM_CAP_MB,
    DistributionProfile, ENTITLEMENT_FOIL_KANI_HARNESS_COUNT, EntitlementBudgetError,
    FOIL_BUDGET_FULL_BPS, FoilBudgetRequest, FoilShaderTier, MOBILE_WEBGPU_FOIL_CAP_BPS,
    MOBILE_WEBGPU_VRAM_CAP_MB, REDUCED_MOTION_FOIL_CAP_BPS, RenderBudgetTarget,
    evaluate_cosmetic_entitlement, resolve_match_foil_budget,
};

#[test]
fn entitlement_gate_rejects_pay_to_win_and_applies_commercial_and_unowned_fallbacks() {
    assert_eq!(ENTITLEMENT_FOIL_KANI_HARNESS_COUNT, 2);

    let p2w = CosmeticEntitlementRecord {
        item_id: "playmat.pay2win".to_owned(),
        slot: CosmeticSlotKind::Playmat,
        owned: true,
        commercial_safe: true,
        power_delta: 1,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: "playmat.default".to_owned(),
    };
    assert_eq!(
        evaluate_cosmetic_entitlement(&p2w, DistributionProfile::Commercial),
        Err(EntitlementBudgetError::PayToWinStatRejected {
            item_id: "playmat.pay2win".to_owned()
        })
    );

    let unowned = CosmeticEntitlementRecord {
        owned: false,
        power_delta: 0,
        item_id: "sleeve.locked".to_owned(),
        slot: CosmeticSlotKind::Sleeve,
        fallback_id: "sleeve.default".to_owned(),
        ..p2w.clone()
    };
    let d1 = evaluate_cosmetic_entitlement(&unowned, DistributionProfile::NonCommercial)
        .expect("unowned falls back cleanly");
    assert!(d1.fallback_used);
    assert_eq!(d1.equipped_id, "sleeve.default");
    assert!(d1.zero_gameplay_stats_verified);

    let non_comm = CosmeticEntitlementRecord {
        item_id: "avatar.preview_nc".to_owned(),
        slot: CosmeticSlotKind::Avatar,
        owned: true,
        commercial_safe: false,
        power_delta: 0,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: "avatar.default".to_owned(),
    };
    let d2 = evaluate_cosmetic_entitlement(&non_comm, DistributionProfile::Commercial)
        .expect("commercial falls back cleanly");
    assert!(d2.fallback_used);
    assert_eq!(d2.equipped_id, "avatar.default");

    let d3 = evaluate_cosmetic_entitlement(&non_comm, DistributionProfile::NonCommercial)
        .expect("non-commercial allows owned item");
    assert!(!d3.fallback_used);
    assert_eq!(d3.equipped_id, "avatar.preview_nc");
}

#[test]
fn foil_and_vram_budgets_clamp_mobile_webgpu_and_reduced_motion_cleanly() {
    assert_eq!(
        resolve_match_foil_budget(FoilBudgetRequest {
            target: RenderBudgetTarget::DesktopDiscrete,
            requested_vram_mb: 64,
            requested_foil_bps: FOIL_BUDGET_FULL_BPS + 1,
            reduced_motion: false,
        }),
        Err(EntitlementBudgetError::FoilBudgetOutOfRange {
            bps: FOIL_BUDGET_FULL_BPS + 1
        })
    );

    let desktop = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::DesktopDiscrete,
        requested_vram_mb: 256,
        requested_foil_bps: DESKTOP_FOIL_CAP_BPS,
        reduced_motion: false,
    })
    .expect("desktop within cap");
    assert!(!desktop.fallback_applied);
    assert_eq!(desktop.effective_vram_mb, 256);
    assert_eq!(desktop.shader_tier, FoilShaderTier::FullPrismatic);
    assert_eq!(desktop.digest_hex.len(), 16);

    let mobile = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::MobileWebGpu,
        requested_vram_mb: DESKTOP_VRAM_CAP_MB,
        requested_foil_bps: 9_000,
        reduced_motion: false,
    })
    .expect("mobile clamps cleanly");
    assert!(mobile.fallback_applied);
    assert_eq!(mobile.effective_vram_mb, MOBILE_WEBGPU_VRAM_CAP_MB);
    assert_eq!(mobile.effective_foil_bps, MOBILE_WEBGPU_FOIL_CAP_BPS);
    assert_eq!(mobile.shader_tier, FoilShaderTier::StandardFoil);

    let reduced = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::DesktopDiscrete,
        requested_vram_mb: 100,
        requested_foil_bps: 8_000,
        reduced_motion: true,
    })
    .expect("reduced motion clamps cleanly");
    assert!(reduced.fallback_applied);
    assert_eq!(reduced.effective_foil_bps, REDUCED_MOTION_FOIL_CAP_BPS);
    assert_eq!(reduced.shader_tier, FoilShaderTier::FlatSafe);
}
