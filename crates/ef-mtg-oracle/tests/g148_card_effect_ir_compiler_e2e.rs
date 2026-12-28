//! G148.3 E2E tests for `ef-mtg-oracle`: verifies re-exported `CardEffectIr`
//! offline compiler integrates cleanly with the wild showcase catalog and
//! expanded Commander staple pack.

#![forbid(unsafe_code)]

use ef_mtg_oracle::{
    compile_expanded_staple_pack_ir, compile_oracle_text_to_ir, wild_showcase_catalog,
};

#[test]
fn oracle_reexport_compiles_staples_and_showcase_cards_deterministically() {
    let staple_summary = compile_expanded_staple_pack_ir();
    assert_eq!(staple_summary.card_count, 52);
    assert!(staple_summary.coverage_bps >= 8_000);

    let catalog = wild_showcase_catalog();
    assert!(!catalog.is_empty());
    let mut parsed_any = 0usize;
    for card in &catalog {
        for face in &card.card.faces {
            let r1 = compile_oracle_text_to_ir(&face.oracle_text);
            let r2 = compile_oracle_text_to_ir(&face.oracle_text);
            assert_eq!(r1, r2);
            if r1.ir.has_any_node() {
                parsed_any += 1;
            }
        }
    }
    assert!(parsed_any > 0);
}
