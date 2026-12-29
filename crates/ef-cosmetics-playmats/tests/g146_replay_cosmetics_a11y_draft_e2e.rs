#![forbid(unsafe_code)]

//! G146 cross-crate E2E verification tests for `ef-cosmetics-playmats`:
//! XML control/C1/invisible/BiDi escaping, entitlement ID validation,
//! zero pay-to-win enforcement, and Commercial fallback gating.

use ef_cosmetics_playmats::{
    CosmeticEntitlementRecord, CosmeticSlotKind, DistributionProfile, EntitlementBudgetError,
    escape_xml, evaluate_cosmetic_entitlement,
};

#[test]
fn cosmetics_escape_xml_and_entitlement_reject_controls_bidi_and_p2w() {
    let raw = "Play&Mat<1>\"X\"'Y'\x00\x0b\x1b\x7f\u{0085}\u{00AD}\u{061C}\u{180E}\u{200B}\u{202E}\u{2066}\u{FEFF}";
    assert_eq!(
        escape_xml(raw),
        "Play&amp;Mat&lt;1&gt;&quot;X&quot;&apos;Y&apos;"
    );

    let base = CosmeticEntitlementRecord {
        item_id: "playmat_belobog_01".to_owned(),
        slot: CosmeticSlotKind::Playmat,
        owned: true,
        commercial_safe: true,
        power_delta: 0,
        toughness_delta: 0,
        mana_discount: 0,
        fallback_id: "playmat_default".to_owned(),
    };
    assert!(evaluate_cosmetic_entitlement(&base, DistributionProfile::Commercial).is_ok());

    for bad in [
        "bad\x00id",
        "bad\u{0085}id",
        "bad\u{200B}id",
        "bad\u{202E}id",
    ] {
        let mut rec = base.clone();
        rec.item_id = bad.to_owned();
        assert_eq!(
            evaluate_cosmetic_entitlement(&rec, DistributionProfile::Commercial),
            Err(EntitlementBudgetError::EmptyItemId)
        );
    }

    let mut p2w = base.clone();
    p2w.power_delta = 1;
    assert!(matches!(
        evaluate_cosmetic_entitlement(&p2w, DistributionProfile::Commercial),
        Err(EntitlementBudgetError::PayToWinStatRejected { .. })
    ));

    let mut nc = base;
    nc.commercial_safe = false;
    let dec = evaluate_cosmetic_entitlement(&nc, DistributionProfile::Commercial)
        .expect("commercial fallback");
    assert!(dec.fallback_used);
    assert_eq!(dec.equipped_id, "playmat_default");
}
