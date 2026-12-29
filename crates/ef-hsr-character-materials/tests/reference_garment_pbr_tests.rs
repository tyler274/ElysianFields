//! Integration tests for `reference_garment_pbr` fixed-point PBR presets.

use ef_hsr_character_materials::{
    DenierFalloffKind, GarmentSurfaceKind, HardwareAccentRole, MAX_BPS, MIN_CLEAR_VINYL_IOR_MILLI,
    REFERENCE_GARMENT_PBR_KANI_HARNESS_COUNT, ReferenceGarmentVariant,
    all_reference_garment_presets, evaluate_denier_opacity_bps, find_reference_garment_by_slug,
    reference_garment_preset,
};

#[test]
fn all_four_reference_garment_presets_validate_and_roundtrip_json() {
    assert_eq!(REFERENCE_GARMENT_PBR_KANI_HARNESS_COUNT, 2);
    let presets = all_reference_garment_presets();
    assert_eq!(presets.len(), 4);

    for preset in &presets {
        preset
            .validate()
            .expect("preset must satisfy fixed-point bounds");
        let roundtrip =
            find_reference_garment_by_slug(preset.slug).expect("slug lookup must resolve preset");
        assert_eq!(&roundtrip, preset);

        let encoded = serde_json::to_string(preset).expect("serialize preset");
        assert!(!encoded.is_empty());
    }
}

#[test]
fn denier_falloff_ramps_monotonically_and_covers_all_four_archetypes() {
    let remielle_black = reference_garment_preset(ReferenceGarmentVariant::RemielleBlackLaceTop);
    let remielle_white = reference_garment_preset(ReferenceGarmentVariant::RemielleWhiteLavender);
    let reze = reference_garment_preset(ReferenceGarmentVariant::RezeClearVinylChoker);
    let kafka = reference_garment_preset(ReferenceGarmentVariant::KafkaVelvetCoatTail);

    assert_eq!(
        remielle_black.denier_falloff.kind,
        DenierFalloffKind::CharcoalSheerLaceTop
    );
    assert_eq!(
        remielle_white.denier_falloff.kind,
        DenierFalloffKind::LavenderTintedSheer
    );
    assert_eq!(reze.denier_falloff.kind, DenierFalloffKind::OpaqueWhite);
    assert_eq!(
        kafka.denier_falloff.kind,
        DenierFalloffKind::HighDenierMatteOpaqueBlack
    );

    let facing = evaluate_denier_opacity_bps(&remielle_black.denier_falloff, MAX_BPS);
    let mid = evaluate_denier_opacity_bps(&remielle_black.denier_falloff, 5_000);
    let grazing = evaluate_denier_opacity_bps(&remielle_black.denier_falloff, 0);
    assert_eq!(facing, remielle_black.denier_falloff.facing_opacity_bps);
    assert!(facing < mid && mid < grazing);
    assert_eq!(grazing, remielle_black.denier_falloff.grazing_opacity_bps);
    assert!(kafka.denier_falloff.facing_denier > remielle_black.denier_falloff.facing_denier);
}

#[test]
fn clear_vinyl_pleated_lavender_skirt_garter_tension_and_star_hardware_verify() {
    let remielle_white = reference_garment_preset(ReferenceGarmentVariant::RemielleWhiteLavender);
    assert!(remielle_white.pleated_skirt_overlay.enabled);
    assert!(remielle_white.pleated_skirt_overlay.pleat_count >= 24);
    assert!(remielle_white.pleated_skirt_overlay.transmission_bps >= 5_000);
    assert!(
        remielle_white
            .hardware_accents
            .iter()
            .any(|hw| hw.role == HardwareAccentRole::StarCharm)
    );

    let reze = reference_garment_preset(ReferenceGarmentVariant::RezeClearVinylChoker);
    let vinyl = reze
        .surface_layers
        .iter()
        .find(|s| s.kind == GarmentSurfaceKind::ClearVinylStrap)
        .expect("reze preset must include clear vinyl strap");
    assert!(vinyl.ior_milli >= MIN_CLEAR_VINYL_IOR_MILLI);
    assert!(vinyl.transmission_bps >= 8_000);
    assert_eq!(vinyl.metallic_bps, 0);
    assert!(
        reze.hardware_accents
            .iter()
            .any(|hw| hw.role == HardwareAccentRole::ChokerRing)
    );

    let remielle_black = reference_garment_preset(ReferenceGarmentVariant::RemielleBlackLaceTop);
    assert!(remielle_black.garter_skindentation.enabled);
    assert!(remielle_black.garter_skindentation.garter_tension_bps > 0);
    assert!(remielle_black.garter_skindentation.skindentation_um > 0);
}
