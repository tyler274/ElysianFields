#![forbid(unsafe_code)]
//! Integration tests validating every checked-in vector SVG under
//! `assets/ui/kinetic/` and exercising fail-closed SVG hygiene rejections.

use std::fs;
use std::path::PathBuf;

use ef_procedural_card_art::{
    KINETIC_MENU_ART_DIR, KINETIC_MENU_ART_KANI_HARNESS_COUNT, KINETIC_MENU_ASSET_COUNT,
    KineticMenuAssetId, KineticMenuSvgError, kinetic_menu_asset_manifest,
    validate_kinetic_menu_pack, validate_kinetic_svg,
};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

#[test]
fn all_twelve_kinetic_menu_svgs_on_disk_pass_hygiene_and_manifest_checks() {
    assert_eq!(KINETIC_MENU_ART_KANI_HARNESS_COUNT, 2);
    let manifest = kinetic_menu_asset_manifest();
    assert_eq!(manifest.len(), KINETIC_MENU_ASSET_COUNT);

    let dir = repo_root().join(KINETIC_MENU_ART_DIR);
    let mut loaded: Vec<(KineticMenuAssetId, String)> = Vec::with_capacity(manifest.len());
    for spec in &manifest {
        let path = dir.join(spec.filename);
        let content = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        loaded.push((spec.asset_id, content));
    }

    let refs: Vec<(KineticMenuAssetId, &str)> =
        loaded.iter().map(|(id, s)| (*id, s.as_str())).collect();
    let r1 = validate_kinetic_menu_pack(&refs).expect("all 12 SVGs pass validation");
    let r2 = validate_kinetic_menu_pack(&refs).expect("deterministic repeat");
    assert_eq!(r1, r2);
    assert_eq!(r1.asset_count, 12);
    assert!(r1.total_bytes > 4_000);
    assert_eq!(r1.combined_digest_hex.len(), 16);
}

#[test]
fn svg_validator_rejects_script_text_external_refs_missing_viewbox_and_bad_xml() {
    let script_svg =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><script></script></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(script_svg),
        Err(KineticMenuSvgError::DisallowedElement { tag }) if tag == "script"
    ));

    let text_svg =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><text x="1" y="1"/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(text_svg),
        Err(KineticMenuSvgError::DisallowedElement { tag }) if tag == "text"
    ));

    let ext_svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><path xlink:href="https://example.invalid"/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(ext_svg),
        Err(KineticMenuSvgError::ForbiddenReference { .. })
    ));

    let no_vb = r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#;
    assert_eq!(
        validate_kinetic_svg(no_vb),
        Err(KineticMenuSvgError::MissingViewBox)
    );

    let unbalanced =
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><g><rect/></svg>"#;
    assert!(matches!(
        validate_kinetic_svg(unbalanced),
        Err(KineticMenuSvgError::MalformedXml { .. })
    ));
}
