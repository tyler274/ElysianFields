//! Cosmetics, Sleeves, Playmats & License Gate QA (G140.88).
//!
//! Verifies:
//! - Canonical catalog validates unique SVG `<defs>` prefixes, valid commercial fallbacks,
//!   pure-ASCII labels/descriptions, and deterministic non-zero digest.
//! - Unlock/ownership checks block equipping locked or unknown items (`ItemLocked`,
//!   `UnknownItem`) and allow equipping once unlocked.
//! - Commercial licensing gates fail closed on non-commercial sleeves/playmats/items,
//!   substitute canonical narrator fallback UUID `00613a3b-6460-4b4c-81df-13b06418310e`,
//!   and reject any pay-to-win stat modifier.
//! - Loadout JSON round-trip preserves exact `digest_fnv1a()` and detects tampering
//!   (`DigestMismatch`), while foil/VRAM budgets clamp safely across hardware targets.

use ef_cosmetics_playmats::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, CosmeticEntitlementRecord, CosmeticSlotKind,
    CosmeticsCatalog, CosmeticsError, DEFAULT_PLAYMAT_ID, DEFAULT_SLEEVE_ID, DistributionProfile,
    EntitlementBudgetError, FOIL_BUDGET_FULL_BPS, FoilBudgetRequest, FoilShaderTier,
    LicenseGateDecision, MOBILE_WEBGPU_FOIL_CAP_BPS, MOBILE_WEBGPU_VRAM_CAP_MB, PlayerLoadoutStore,
    REDUCED_MOTION_FOIL_CAP_BPS, RenderBudgetTarget, default_intaglio_sleeve_presets,
    evaluate_cosmetic_entitlement, evaluate_sleeve_license_gate, render_playmat_svg,
    render_sleeve_svg, resolve_match_foil_budget,
};

const EXPECTED_NARRATOR_UUID: &str = "00613a3b-6460-4b4c-81df-13b06418310e";

#[test]
fn catalog_unique_prefixes_commercial_fallbacks_and_pure_ascii_labels() {
    let catalog = CosmeticsCatalog::canonical();
    catalog
        .validate_unique_prefixes()
        .expect("unique SVG defs prefixes");
    catalog
        .validate_commercial_fallbacks()
        .expect("commercial fallbacks valid");
    assert_ne!(catalog.digest_fnv1a(), 0);
    assert_eq!(
        catalog.digest_fnv1a(),
        CosmeticsCatalog::canonical().digest_fnv1a()
    );

    for sleeve in &catalog.sleeves {
        assert!(sleeve.id.is_ascii());
        assert!(sleeve.name.is_ascii());
        assert!(sleeve.description.is_ascii());
        let svg = render_sleeve_svg(sleeve, 252, 352);
        assert!(svg.is_ascii() && svg.contains("<svg") && !svg.contains("<script"));
    }
    for playmat in &catalog.playmats {
        assert!(playmat.id.is_ascii());
        assert!(playmat.name.is_ascii());
        assert!(playmat.world_label.is_ascii());
        assert!(playmat.description.is_ascii());
        let svg = render_playmat_svg(playmat, 1280, 720, false);
        assert!(svg.is_ascii() && svg.contains("<svg") && !svg.contains("<script"));
    }
    for style in &catalog.card_styles {
        assert!(style.id.is_ascii());
        assert!(style.name.is_ascii());
    }
    for pet in &catalog.board_pets {
        assert!(pet.id.is_ascii());
        assert!(pet.name.is_ascii());
    }
    for avatar in &catalog.avatars {
        assert!(avatar.id.is_ascii());
        assert!(avatar.name.is_ascii());
    }
    for title in &catalog.titles {
        assert!(title.id.is_ascii());
        assert!(title.display_text.is_ascii());
    }
}

#[test]
fn unlock_ownership_and_unknown_item_checks_fail_closed() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);

    // Unknown items fail closed.
    assert!(matches!(
        store.equip_sleeve(&catalog, "sleeve.does_not_exist"),
        Err(CosmeticsError::UnknownItem(_))
    ));
    assert!(matches!(
        store.equip_playmat(&catalog, "playmat.does_not_exist"),
        Err(CosmeticsError::UnknownItem(_))
    ));

    // Locked sleeve cannot be equipped until unlocked.
    if let Some(locked) = catalog.sleeves.iter().find(|s| !store.is_unlocked(&s.id)) {
        let locked_id = locked.id.clone();
        assert!(matches!(
            store.equip_sleeve(&catalog, &locked_id),
            Err(CosmeticsError::ItemLocked(ref id)) if id == &locked_id
        ));
        store.unlock(&catalog, &locked_id).expect("unlock succeeds");
        assert!(store.is_unlocked(&locked_id));
        store
            .equip_sleeve(&catalog, &locked_id)
            .expect("equip succeeds after unlock");
    }

    // Locked playmat follows the same unlock-before-equip gate.
    if let Some(locked_mat) = catalog.playmats.iter().find(|p| !store.is_unlocked(&p.id)) {
        let mat_id = locked_mat.id.clone();
        assert!(matches!(
            store.equip_playmat(&catalog, &mat_id),
            Err(CosmeticsError::ItemLocked(ref id)) if id == &mat_id
        ));
        store.unlock(&catalog, &mat_id).expect("unlock playmat");
        store
            .equip_playmat(&catalog, &mat_id)
            .expect("equip playmat after unlock");
    }

    // Default items stay unlocked and always resolvable.
    assert!(store.is_unlocked(DEFAULT_SLEEVE_ID));
    assert!(store.is_unlocked(DEFAULT_PLAYMAT_ID));
}

#[test]
fn commercial_license_gate_and_zero_pay_to_win_stats_enforced() {
    assert_eq!(COMMERCIAL_FALLBACK_NARRATOR_UUID, EXPECTED_NARRATOR_UUID);

    // Every gameplay stat modifier must be rejected fail-closed.
    for (p, t, m) in [(1, 0, 0), (0, -1, 0), (0, 0, 1)] {
        let bad = CosmeticEntitlementRecord {
            item_id: "sleeve.cheated".to_owned(),
            slot: CosmeticSlotKind::Sleeve,
            owned: true,
            commercial_safe: true,
            power_delta: p,
            toughness_delta: t,
            mana_discount: m,
            fallback_id: DEFAULT_SLEEVE_ID.to_owned(),
        };
        assert!(matches!(
            evaluate_cosmetic_entitlement(&bad, DistributionProfile::Commercial),
            Err(EntitlementBudgetError::PayToWinStatRejected { .. })
        ));
    }

    // Empty item_id or fallback_id fails closed.
    let empty_id = CosmeticEntitlementRecord {
        item_id: "  ".to_owned(),
        slot: CosmeticSlotKind::Avatar,
        owned: true,
        commercial_safe: true,
        power_delta: 0,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: "avatar.default".to_owned(),
    };
    assert_eq!(
        evaluate_cosmetic_entitlement(&empty_id, DistributionProfile::Commercial),
        Err(EntitlementBudgetError::EmptyItemId)
    );

    // Non-commercial intaglio sleeve fails closed under Commercial with canonical UUID.
    let presets = default_intaglio_sleeve_presets();
    let nc = presets
        .iter()
        .find(|p| p.non_commercial_only)
        .expect("preset includes non-commercial sleeve");
    match evaluate_sleeve_license_gate(DistributionProfile::Commercial, nc) {
        LicenseGateDecision::BlockedFallbackApplied {
            requested_id,
            fallback_id,
            narrator_uuid,
        } => {
            assert_eq!(requested_id, nc.sleeve_id);
            assert!(!fallback_id.is_empty());
            assert_eq!(narrator_uuid, EXPECTED_NARRATOR_UUID);
        }
        other => panic!("expected BlockedFallbackApplied, got {other:?}"),
    }
}

#[test]
fn loadout_digest_roundtrip_tamper_detection_and_foil_budget_bounds() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);
    store.set_distribution_profile(DistributionProfile::Commercial);
    let resolved = store
        .resolve_active_loadout(&catalog)
        .expect("active loadout resolves");
    assert_eq!(resolved.digest_fnv1a(), resolved.digest_fnv1a());

    let baseline_digest = store.digest_fnv1a();
    let json = store.to_json_lossless().expect("loadout serializes");
    let decoded =
        PlayerLoadoutStore::from_json_lossless(&json).expect("loadout deserializes cleanly");
    assert_eq!(decoded.digest_fnv1a(), baseline_digest);

    // Tampering with serialized content triggers DigestMismatch fail-closed.
    let tampered = json.replace("\"reduced_motion\": false", "\"reduced_motion\": true");
    let tampered = if tampered == json {
        json.replace("\"reduced_motion\":false", "\"reduced_motion\":true")
    } else {
        tampered
    };
    assert_ne!(tampered, json, "test payload must actually mutate");
    assert!(matches!(
        PlayerLoadoutStore::from_json_lossless(&tampered),
        Err(CosmeticsError::DigestMismatch { .. })
    ));

    // Foil/VRAM budget clamps safely across hardware tiers and reduced motion.
    assert_eq!(
        resolve_match_foil_budget(FoilBudgetRequest {
            target: RenderBudgetTarget::DesktopDiscrete,
            requested_vram_mb: 64,
            requested_foil_bps: FOIL_BUDGET_FULL_BPS + 1,
            reduced_motion: false,
        }),
        Err(EntitlementBudgetError::FoilBudgetOutOfRange {
            bps: FOIL_BUDGET_FULL_BPS + 1,
        })
    );
    let mobile = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::MobileWebGpu,
        requested_vram_mb: 512,
        requested_foil_bps: 10_000,
        reduced_motion: false,
    })
    .expect("mobile clamps");
    assert_eq!(mobile.effective_vram_mb, MOBILE_WEBGPU_VRAM_CAP_MB);
    assert_eq!(mobile.effective_foil_bps, MOBILE_WEBGPU_FOIL_CAP_BPS);
    assert_eq!(mobile.shader_tier, FoilShaderTier::StandardFoil);

    let reduced = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::DesktopDiscrete,
        requested_vram_mb: 128,
        requested_foil_bps: 9_000,
        reduced_motion: true,
    })
    .expect("reduced motion clamps");
    assert_eq!(reduced.effective_foil_bps, REDUCED_MOTION_FOIL_CAP_BPS);
    assert_eq!(reduced.shader_tier, FoilShaderTier::FlatSafe);
}
