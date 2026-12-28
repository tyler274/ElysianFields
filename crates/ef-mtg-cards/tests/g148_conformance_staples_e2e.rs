//! G148.10 E2E tests verifying the additive `conformance_staples()` pack in
//! `ef-mtg-cards` leaves `evergreen_staples()` (16) and
//! `expanded_commander_staple_pack()` (52) completely untouched.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_mtg_cards::{
    EffectIr, audit_conformance_staples_catalog, audit_conformance_staples_r2_catalog,
    audit_conformance_staples_r3_catalog, audit_conformance_staples_r4_catalog,
    audit_conformance_staples_r5_catalog, audit_conformance_staples_r6_catalog,
    audit_conformance_staples_r7_catalog, audit_conformance_staples_r8_catalog,
    audit_conformance_staples_r9_catalog, audit_conformance_staples_r10_catalog,
    audit_conformance_staples_r11_catalog, audit_conformance_staples_r13_catalog,
    compile_oracle_text_to_ir, conformance_staples, conformance_staples_round2,
    conformance_staples_round3, conformance_staples_round4, conformance_staples_round5,
    conformance_staples_round6, conformance_staples_round7, conformance_staples_round8,
    conformance_staples_round9, conformance_staples_round10, conformance_staples_round11,
    conformance_staples_round13, evergreen_staples, expanded_commander_staple_pack,
};

#[test]
fn conformance_staples_pack_passes_audit_and_preserves_legacy_packs() {
    assert_eq!(evergreen_staples().len(), 16);
    assert_eq!(expanded_commander_staple_pack().len(), 52);

    let pack = conformance_staples();
    assert_eq!(pack.len(), 49);

    let report = audit_conformance_staples_catalog().expect("conformance pack audit passes");
    assert_eq!(report.card_count, 49);
    assert_eq!(report.order_independent_digest.len(), 16);

    let r2 = conformance_staples_round2();
    assert_eq!(r2.len(), 100);
    let r2_report = audit_conformance_staples_r2_catalog().expect("round-2 pack audit passes");
    assert_eq!(r2_report.card_count, 100);
    assert_eq!(r2_report.order_independent_digest.len(), 16);
    for card in r2.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r3 = conformance_staples_round3();
    assert_eq!(r3.len(), 100);
    let r3_report = audit_conformance_staples_r3_catalog().expect("round-3 pack audit passes");
    assert_eq!(r3_report.card_count, 100);
    assert_eq!(r3_report.order_independent_digest.len(), 16);
    for card in r3.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r4 = conformance_staples_round4();
    assert_eq!(r4.len(), 100);
    let r4_report = audit_conformance_staples_r4_catalog().expect("round-4 pack audit passes");
    assert_eq!(r4_report.card_count, 100);
    assert_eq!(r4_report.order_independent_digest.len(), 16);
    for card in r4.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r5 = conformance_staples_round5();
    assert_eq!(r5.len(), 150);
    let r5_report = audit_conformance_staples_r5_catalog().expect("round-5 pack audit passes");
    assert_eq!(r5_report.card_count, 150);
    assert_eq!(r5_report.order_independent_digest.len(), 16);
    for card in r5.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r6 = conformance_staples_round6();
    assert_eq!(r6.len(), 150);
    let r6_report = audit_conformance_staples_r6_catalog().expect("round-6 pack audit passes");
    assert_eq!(r6_report.card_count, 150);
    assert_eq!(r6_report.order_independent_digest.len(), 16);
    for card in r6.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r7 = conformance_staples_round7();
    assert_eq!(r7.len(), 200);
    let r7_report = audit_conformance_staples_r7_catalog().expect("round-7 pack audit passes");
    assert_eq!(r7_report.card_count, 200);
    assert_eq!(r7_report.order_independent_digest.len(), 16);
    for card in r7.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r8 = conformance_staples_round8();
    assert_eq!(r8.len(), 240);
    let r8_report = audit_conformance_staples_r8_catalog().expect("round-8 pack audit passes");
    assert_eq!(r8_report.card_count, 240);
    assert_eq!(r8_report.order_independent_digest.len(), 16);
    for card in r8.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r9 = conformance_staples_round9();
    assert_eq!(r9.len(), 263);
    let r9_report = audit_conformance_staples_r9_catalog().expect("round-9 pack audit passes");
    assert_eq!(r9_report.card_count, 263);
    assert_eq!(r9_report.order_independent_digest.len(), 16);
    for card in r9.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r10 = conformance_staples_round10();
    assert_eq!(r10.len(), 370);
    let r10_report = audit_conformance_staples_r10_catalog().expect("round-10 pack audit passes");
    assert_eq!(r10_report.card_count, 370);
    assert_eq!(r10_report.order_independent_digest.len(), 16);
    for card in r10.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r11 = conformance_staples_round11();
    assert_eq!(r11.len(), 380);
    let r11_report = audit_conformance_staples_r11_catalog().expect("round-11 pack audit passes");
    assert_eq!(r11_report.card_count, 380);
    assert_eq!(r11_report.order_independent_digest.len(), 16);
    for card in r11.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let r13 = conformance_staples_round13();
    assert_eq!(r13.len(), 450);
    let r13_report = audit_conformance_staples_r13_catalog().expect("round-13 pack audit passes");
    assert_eq!(r13_report.card_count, 450);
    assert_eq!(r13_report.order_independent_digest.len(), 16);
    for card in r13.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }

    let names: BTreeSet<&str> = pack.all().map(|c| c.name.as_str()).collect();
    for required in [
        "Silvercoat Lion",
        "Memnite",
        "Balduvian Bears",
        "Hill Giant",
        "Elite Vanguard",
        "Pillarfield Ox",
        "Ornithopter",
        "Tundra",
        "Underground Sea",
        "Badlands",
        "Taiga",
        "Savannah",
        "Scrubland",
        "Volcanic Island",
        "Bayou",
        "Plateau",
        "Tropical Island",
        "Doubling Season",
        "Boros Charm",
        "Reanimate",
        "Glorious Anthem",
        "Treasure",
        "Soldier",
        "Food",
        "Zombie",
        "Clue",
        "Goblin",
        "Knight",
        "Spirit",
    ] {
        assert!(names.contains(required), "missing staple `{required}`");
    }

    for card in pack.all() {
        assert!(card.name.is_ascii());
        assert!(card.oracle_text.is_ascii());
    }
}

#[test]
fn effect_ir_get_uses_word_boundary_not_substring_of_target() {
    let counter_report = compile_oracle_text_to_ir("Put 1 +1/+1 counter on target creature.");
    let effects = &counter_report.ir.spell_effects;
    assert!(
        effects.iter().any(|e| matches!(
            e,
            EffectIr::AddCounters { label, count: 1 } if label == "+1/+1"
        )),
        "expected AddCounters(+1/+1, 1), got {effects:?}"
    );
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, EffectIr::ModifyPt { .. })),
        "spurious ModifyPt emitted for `target`: {effects:?}"
    );

    let gets_report = compile_oracle_text_to_ir("Target creature gets +2/+2 until end of turn.");
    assert!(gets_report.ir.spell_effects.iter().any(|e| matches!(
        e,
        EffectIr::ModifyPt {
            power_delta: 2,
            toughness_delta: 2,
            anthem: false,
        }
    )));

    let anthem_report = compile_oracle_text_to_ir("Creatures you control get +1/+1.");
    assert!(
        anthem_report
            .ir
            .statics
            .iter()
            .any(|s| s.text.contains("+1/+1")),
        "expected static anthem IR, got {:?}",
        anthem_report.ir
    );
}
