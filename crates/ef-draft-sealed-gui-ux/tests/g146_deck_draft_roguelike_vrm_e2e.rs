//! G146 E2E coverage for `ef-draft-sealed-gui-ux`: filter query sanitization
//! and deterministic seat-ring geometry bounds.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_draft_sealed_gui_ux::{
    CardPool, ColorMask, DraftCardInstance, DraftCardTemplate, DraftColor, LimitedArenaController,
    LimitedCardFilter, PackSlot, SHOWCASE_GUI_SEED,
};
use ef_hsr_sets::CardRarity;

#[test]
fn limited_filter_strips_invisible_and_draft_ring_angles_stay_bounded() {
    let card = DraftCardInstance {
        uid: 1,
        template: DraftCardTemplate {
            card_id: "g146-1".to_owned(),
            name: "Astral Bolt".to_owned(),
            set_code: "TST".to_owned(),
            collector_number: Some("1".to_owned()),
            color_mask: ColorMask::from_colors(&[DraftColor::Red]),
            color_pips: BTreeMap::from([(DraftColor::Red, 1)]),
            mana_value: 1,
            rarity: CardRarity::Common,
            type_line: "Instant - Trailblaze".to_owned(),
            oracle_text: "Deal 3 damage to any target.".to_owned(),
            path_tag: None,
            is_land: false,
            is_basic_land: false,
            is_legendary: false,
            power_rating: 75,
        },
        slot: PackSlot::Common,
        pack_origin: 0,
        seat_origin: 0,
    };

    let filter = LimitedCardFilter {
        name_query: Some("astral\u{200B} bolt\u{202E}\x07".to_owned()),
        type_query: Some("instant\u{FEFF}\u{00AD}".to_owned()),
        ..LimitedCardFilter::default()
    };
    assert!(filter.matches(&card));

    let pool_a = CardPool::from_hsr_combined();
    let pool_b = CardPool::from_hsr_combined();
    let ctrl_a = LimitedArenaController::new_standard_8p_draft(pool_a, SHOWCASE_GUI_SEED)
        .expect("draft A should init");
    let ctrl_b = LimitedArenaController::new_standard_8p_draft(pool_b, SHOWCASE_GUI_SEED)
        .expect("draft B should init");
    let view_a = ctrl_a.view_for_seat(0).expect("view A");
    let view_b = ctrl_b.view_for_seat(0).expect("view B");

    assert_eq!(view_a.pod_ring.seats.len(), 8);
    for (sa, sb) in view_a
        .pod_ring
        .seats
        .iter()
        .zip(view_b.pod_ring.seats.iter())
    {
        assert!(sa.angle_deg.is_finite() && (0.0..360.0).contains(&sa.angle_deg));
        assert_eq!(sa.angle_deg, sb.angle_deg);
        assert_eq!(sa.seat_index, sb.seat_index);
        assert_eq!(sa.pass_target_seat, sb.pass_target_seat);
    }
}
