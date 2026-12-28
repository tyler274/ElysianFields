//! G146 E2E coverage for `ef-pvpve-raccoon-mode`: invisible/BiDi stripping in
//! narrator callouts, canonical narrator UUID, and starter-deck immunity.

#![forbid(unsafe_code)]

use ef_pvpve_raccoon_mode::{
    AHA_COMMERCIAL_NARRATOR_UUID, EscalationStage, build_narrator_callout, can_forfeit_starter_deck,
};

#[test]
fn raccoon_narrator_strips_invisible_and_protects_starter_deck() {
    assert!(!can_forfeit_starter_deck());
    let callout = build_narrator_callout(
        EscalationStage::CoopRaid,
        "Stelle\u{200B}\u{202E}\u{FEFF}\x07",
        50,
    );
    assert_eq!(callout.narrator_uuid, AHA_COMMERCIAL_NARRATOR_UUID);
    assert!(callout.commercial_safe);
    assert!(callout.line.contains("Stelle is wide open"));
    assert!(!callout.line.contains('?'));
}
