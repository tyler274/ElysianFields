#![forbid(unsafe_code)]

//! G141.33 QA suite for `ef-cosmetics-playmats`:
//! cosmetic-only non-gameplay invariants, playmat/sleeve SVG bounds and XSS
//! guards, foil/VRAM budget caps, commercial fallbacks, fidget cooldowns, and
//! deterministic persistence digests.

use ef_cosmetics_playmats::{
    CardStyleTreatment, CosmeticEntitlementRecord, CosmeticSlotKind, CosmeticsCatalog,
    CosmeticsError, DEFAULT_BOARD_PET_ID, DEFAULT_PLAYMAT_ID, DEFAULT_SLEEVE_ID,
    DESKTOP_FOIL_CAP_BPS, DESKTOP_VRAM_CAP_MB, DeckCosmeticOverride, DistributionProfile,
    EntitlementBudgetError, FOIL_BUDGET_FULL_BPS, FoilBudgetRequest, FoilShaderTier, MAX_SVG_DIM,
    MOBILE_WEBGPU_FOIL_CAP_BPS, MOBILE_WEBGPU_VRAM_CAP_MB, PersistedLoadoutEnvelope,
    PlayerLoadoutStore, REDUCED_MOTION_FOIL_CAP_BPS, RenderBudgetTarget, SLEEVE_COUNT,
    contains_external_url, escape_xml, evaluate_cosmetic_entitlement, has_zero_gameplay_stats_pure,
    render_playmat_svg, render_sleeve_svg, render_style_overlay_svg, resolve_effective_style,
    resolve_match_foil_budget, showcase_cosmetics_playmats,
};

#[test]
fn cosmetics_zero_gameplay_stats_and_entitlement_fail_closed() {
    let base = CosmeticEntitlementRecord {
        item_id: "playmat.astral_express".to_string(),
        slot: CosmeticSlotKind::Playmat,
        owned: true,
        commercial_safe: true,
        power_delta: 0,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: DEFAULT_PLAYMAT_ID.to_string(),
    };

    assert!(has_zero_gameplay_stats_pure(0, 0, 0));
    let ok = evaluate_cosmetic_entitlement(&base, DistributionProfile::Commercial)
        .expect("valid cosmetic entitlement");
    assert!(!ok.fallback_used);
    assert!(ok.zero_gameplay_stats_verified);
    assert_eq!(ok.equipped_id, base.item_id);

    // Any non-zero gameplay stat modifier must fail closed.
    for (p, t, m) in [
        (1_i16, 0, 0),
        (0, -1, 0),
        (0, 0, 1),
        (i16::MAX, 0, 0),
        (0, i16::MIN, 0),
        (0, 0, i16::MIN),
    ] {
        assert!(!has_zero_gameplay_stats_pure(p, t, m));
        let rec = CosmeticEntitlementRecord {
            power_delta: p,
            toughness_delta: t,
            mana_discount: m,
            ..base.clone()
        };
        assert!(matches!(
            evaluate_cosmetic_entitlement(&rec, DistributionProfile::Commercial),
            Err(EntitlementBudgetError::PayToWinStatRejected { .. })
        ));
        assert!(matches!(
            evaluate_cosmetic_entitlement(&rec, DistributionProfile::NonCommercial),
            Err(EntitlementBudgetError::PayToWinStatRejected { .. })
        ));
    }

    // Empty or whitespace item/fallback IDs fail closed.
    for (item_id, fallback_id) in [
        ("", DEFAULT_PLAYMAT_ID),
        ("   ", DEFAULT_PLAYMAT_ID),
        ("x", " "),
    ] {
        let rec = CosmeticEntitlementRecord {
            item_id: item_id.to_string(),
            fallback_id: fallback_id.to_string(),
            ..base.clone()
        };
        assert_eq!(
            evaluate_cosmetic_entitlement(&rec, DistributionProfile::Commercial),
            Err(EntitlementBudgetError::EmptyItemId)
        );
    }

    // Unowned item always falls back safely.
    let unowned = evaluate_cosmetic_entitlement(
        &CosmeticEntitlementRecord {
            owned: false,
            item_id: "sleeve.rare".to_string(),
            fallback_id: DEFAULT_SLEEVE_ID.to_string(),
            slot: CosmeticSlotKind::Sleeve,
            ..base.clone()
        },
        DistributionProfile::NonCommercial,
    )
    .expect("unowned resolves to fallback");
    assert!(unowned.fallback_used);
    assert_eq!(unowned.equipped_id, DEFAULT_SLEEVE_ID);

    // Non-commercial item falls back in Commercial but equips in NonCommercial.
    let nc = CosmeticEntitlementRecord {
        item_id: "sleeve.astral_promo_nc".to_string(),
        fallback_id: DEFAULT_SLEEVE_ID.to_string(),
        slot: CosmeticSlotKind::Sleeve,
        commercial_safe: false,
        ..base
    };
    let comm = evaluate_cosmetic_entitlement(&nc, DistributionProfile::Commercial)
        .expect("commercial fallback");
    assert!(comm.fallback_used);
    assert_eq!(comm.equipped_id, DEFAULT_SLEEVE_ID);

    let non_comm = evaluate_cosmetic_entitlement(&nc, DistributionProfile::NonCommercial)
        .expect("non-commercial allows owned asset");
    assert!(!non_comm.fallback_used);
    assert_eq!(non_comm.equipped_id, "sleeve.astral_promo_nc");
}

#[test]
fn playmat_sleeve_style_svg_bounds_xss_and_no_external_urls() {
    let catalog = CosmeticsCatalog::canonical();
    assert_eq!(catalog.sleeves.len(), SLEEVE_COUNT);
    assert!(catalog.validate_unique_prefixes().is_ok());
    assert!(catalog.validate_commercial_fallbacks().is_ok());

    // Sleeve dimensions clamp cleanly to [100, MAX_SVG_DIM] x [140, MAX_SVG_DIM].
    let first_sleeve = &catalog.sleeves[0];
    let tiny_sleeve = render_sleeve_svg(first_sleeve, 0, 0);
    assert!(tiny_sleeve.contains("width=\"100\" height=\"140\""));
    let huge_sleeve = render_sleeve_svg(first_sleeve, u32::MAX, u32::MAX);
    assert!(huge_sleeve.contains(&format!("width=\"{MAX_SVG_DIM}\" height=\"{MAX_SVG_DIM}\"")));

    // Playmat dimensions clamp cleanly to [320, MAX_SVG_DIM] x [180, MAX_SVG_DIM].
    let first_mat = &catalog.playmats[0];
    let tiny_mat = render_playmat_svg(first_mat, 0, 0, true);
    assert!(tiny_mat.contains("width=\"320\" height=\"180\""));
    assert!(!tiny_mat.contains("<animate"));
    let huge_mat = render_playmat_svg(first_mat, u32::MAX, u32::MAX, false);
    assert!(huge_mat.contains(&format!("width=\"{MAX_SVG_DIM}\" height=\"{MAX_SVG_DIM}\"")));

    // All catalog SVGs are self-contained without external URLs and suppress motion when requested.
    for sleeve in &catalog.sleeves {
        let svg = render_sleeve_svg(sleeve, 250, 350);
        assert!(!contains_external_url(&svg), "sleeve {}", sleeve.id);
    }
    for mat in &catalog.playmats {
        let svg_rm = render_playmat_svg(mat, 1280, 720, true);
        assert!(!contains_external_url(&svg_rm), "playmat {}", mat.id);
        assert!(!svg_rm.contains("<animate"), "playmat {}", mat.id);
    }
    for treatment in CardStyleTreatment::ALL {
        let svg_rm = render_style_overlay_svg(treatment, "qa", 250, 350, true);
        assert!(!contains_external_url(&svg_rm));
        assert!(!svg_rm.contains("<animate"));
    }

    // External URL detector blocks foreign schemes while permitting SVG xmlns.
    assert!(!contains_external_url(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>"
    ));
    for bad in [
        "href=\"https://example.invalid/x.png\"",
        "xlink:href=\"http://example.invalid/x.png\"",
        "src=\"data:image/svg+xml;base64,AAAA\"",
        "url(//cdn.example.invalid/a.css)",
        "href=\"javascript:alert(1)\"",
        "@import url(foo)",
    ] {
        assert!(contains_external_url(bad), "must reject: {bad}");
    }

    // XML escaping neutralizes all 5 special characters.
    assert_eq!(
        escape_xml("<script>&\"'</script>"),
        "&lt;script&gt;&amp;&quot;&apos;&lt;/script&gt;"
    );
}

#[test]
fn foil_vram_budget_caps_and_reduced_motion_fallback() {
    let desk = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::DesktopDiscrete,
        requested_vram_mb: u32::MAX,
        requested_foil_bps: DESKTOP_FOIL_CAP_BPS,
        reduced_motion: false,
    })
    .expect("desktop budget valid");
    assert_eq!(desk.effective_vram_mb, DESKTOP_VRAM_CAP_MB);
    assert_eq!(desk.effective_foil_bps, DESKTOP_FOIL_CAP_BPS);
    assert_eq!(desk.shader_tier, FoilShaderTier::FullPrismatic);
    assert!(desk.fallback_applied);

    let mobile = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::MobileWebGpu,
        requested_vram_mb: 1_024,
        requested_foil_bps: 9_000,
        reduced_motion: false,
    })
    .expect("mobile budget valid");
    assert_eq!(mobile.effective_vram_mb, MOBILE_WEBGPU_VRAM_CAP_MB);
    assert_eq!(mobile.effective_foil_bps, MOBILE_WEBGPU_FOIL_CAP_BPS);
    assert_eq!(mobile.shader_tier, FoilShaderTier::StandardFoil);
    assert!(mobile.fallback_applied);

    let reduced = resolve_match_foil_budget(FoilBudgetRequest {
        target: RenderBudgetTarget::DesktopDiscrete,
        requested_vram_mb: 256,
        requested_foil_bps: 8_800,
        reduced_motion: true,
    })
    .expect("reduced motion budget valid");
    assert_eq!(reduced.effective_foil_bps, REDUCED_MOTION_FOIL_CAP_BPS);
    assert_eq!(reduced.shader_tier, FoilShaderTier::FlatSafe);
    assert!(reduced.fallback_applied);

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

    // Every reduced-motion effective style disables animation, zeroes parallax,
    // and stays strictly within REDUCED_MOTION_FOIL_CAP_BPS (2500 bps).
    for treatment in CardStyleTreatment::ALL {
        let eff = resolve_effective_style(treatment, true);
        assert!(!eff.animation_enabled);
        assert!(eff.reduced_motion_applied);
        assert_eq!(eff.parallax_depth_bps, 0);
        assert!(
            eff.foil_intensity_bps <= REDUCED_MOTION_FOIL_CAP_BPS,
            "{treatment:?} foil {} exceeds cap {REDUCED_MOTION_FOIL_CAP_BPS}",
            eff.foil_intensity_bps
        );
    }
    for spec in &CosmeticsCatalog::canonical().card_styles {
        assert!(
            spec.reduced_motion_fallback.static_sheen_opacity_bps <= REDUCED_MOTION_FOIL_CAP_BPS,
            "{} static sheen {} exceeds cap {REDUCED_MOTION_FOIL_CAP_BPS}",
            spec.id,
            spec.reduced_motion_fallback.static_sheen_opacity_bps
        );
    }
}

#[test]
fn loadout_persistence_fidget_cooldown_and_deterministic_digests() {
    let catalog = CosmeticsCatalog::canonical();
    let mut store = PlayerLoadoutStore::new_default(&catalog);

    // Locked items cannot be equipped before unlocking.
    assert_eq!(
        store.equip_sleeve(&catalog, "sleeve.astral_promo_nc"),
        Err(CosmeticsError::ItemLocked(
            "sleeve.astral_promo_nc".to_string()
        ))
    );
    assert!(store.unlock(&catalog, "sleeve.astral_promo_nc").unwrap());
    assert!(!store.unlock(&catalog, "sleeve.astral_promo_nc").unwrap());
    assert_eq!(
        store.set_deck_override(
            &catalog,
            "deck-alpha",
            DeckCosmeticOverride {
                sleeve_id: Some("sleeve.astral_promo_nc".to_string()),
                playmat_id: None,
                card_style: Some(CardStyleTreatment::HologramStellaron),
                board_pet_id: None,
            },
        ),
        Err(CosmeticsError::ItemLocked(
            "style.hologram_stellaron".to_string()
        ))
    );
    assert!(store.unlock(&catalog, "style.hologram_stellaron").unwrap());
    store
        .set_deck_override(
            &catalog,
            "deck-alpha",
            DeckCosmeticOverride {
                sleeve_id: Some("sleeve.astral_promo_nc".to_string()),
                playmat_id: None,
                card_style: Some(CardStyleTreatment::HologramStellaron),
                board_pet_id: None,
            },
        )
        .expect("deck override allowed after unlock");
    store.set_reduced_motion(true);
    store.set_distribution_profile(DistributionProfile::Commercial);

    let resolved = store
        .resolve_for_deck(&catalog, "deck-alpha")
        .expect("deck resolution");
    assert_eq!(resolved.sleeve_id, DEFAULT_SLEEVE_ID);
    assert!(resolved.any_fallback_applied());
    assert!(!resolved.card_style.animation_enabled);

    // Board-pet fidget honors cooldowns, timestamp monotonicity, and reduced motion tags.
    let pet = catalog
        .board_pet(DEFAULT_BOARD_PET_ID)
        .expect("default board pet");
    let trigger = &pet.fidget_triggers[0];
    let first = store
        .trigger_board_pet_fidget(&catalog, &pet.id, &trigger.id, 1_000, true)
        .expect("initial fidget succeeds");
    assert!(first.motion_suppressed);
    assert_eq!(first.effective_animation_tag, trigger.reduced_motion_tag);
    assert!(matches!(
        store.trigger_board_pet_fidget(&catalog, &pet.id, &trigger.id, 1_000, true),
        Err(CosmeticsError::FidgetOnCooldown { .. })
    ));
    assert!(matches!(
        store.trigger_board_pet_fidget(&catalog, &pet.id, &trigger.id, 999, true),
        Err(CosmeticsError::TimestampRegression { .. })
    ));

    // Lossless JSON envelope roundtrip preserves exact digest and rejects tampering/bad schema.
    let json = store.to_json_lossless().expect("serialize loadout");
    let reloaded = PlayerLoadoutStore::from_json_lossless(&json).expect("reload loadout");
    assert_eq!(reloaded.digest_fnv1a(), store.digest_fnv1a());

    let mut env: PersistedLoadoutEnvelope = serde_json::from_str(&json).expect("parse envelope");
    env.payload.revision = env.payload.revision.saturating_add(99);
    let tampered = serde_json::to_string(&env).expect("re-encode tampered");
    assert!(matches!(
        PlayerLoadoutStore::from_json_lossless(&tampered),
        Err(CosmeticsError::DigestMismatch { .. })
    ));

    env.schema_version = 999;
    let bad_schema = serde_json::to_string(&env).expect("re-encode bad schema");
    assert!(matches!(
        PlayerLoadoutStore::from_json_lossless(&bad_schema),
        Err(CosmeticsError::UnsupportedSchemaVersion { found: 999, .. })
    ));

    // Showcase is deterministic and satisfies all built-in checks.
    let s1 = showcase_cosmetics_playmats();
    let s2 = showcase_cosmetics_playmats();
    assert_eq!(s1, s2);
    assert!(s1.svg_checks.unique_defs_prefixes_ok);
    assert!(s1.svg_checks.zero_external_urls_ok);
    assert!(s1.runtime_checks.commercial_fallback_active);
    assert!(s1.runtime_checks.reduced_motion_suppresses_animation);
    assert!(s1.runtime_checks.json_roundtrip_digest_match);
}
