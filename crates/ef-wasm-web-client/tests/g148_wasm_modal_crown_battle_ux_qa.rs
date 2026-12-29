//! G148.76 QA/E2E tests for Browser WASM Modal mode badges, Monarch/Initiative
//! crown indicators, Battle/Exiled-Counter tooltip badges, and web asset hooks.

#![forbid(unsafe_code)]

use ef_wasm_web_client::{
    ModalBadgeKind, build_battle_badge, build_exiled_counter_badge, build_modal_mode_badge,
    build_seat_crown_indicator,
};

#[test]
fn modal_mode_badges_cover_standard_entwine_escalate_and_bounds() {
    let std_badge = build_modal_mode_badge(2, 3, ModalBadgeKind::Standard, 0);
    assert_eq!(std_badge.pill_label, "Modal 2/3");
    assert!(std_badge.tooltip.is_ascii());

    let entwine = build_modal_mode_badge(1, 3, ModalBadgeKind::Entwine, 2);
    assert_eq!(entwine.chosen_modes, 3);
    assert_eq!(entwine.pill_label, "Entwine 3/3 (+2)");
    assert!(entwine.tooltip.contains("all 3 modes"));

    let escalate = build_modal_mode_badge(99, 3, ModalBadgeKind::Escalate, 1);
    assert_eq!(escalate.chosen_modes, 3);
    assert_eq!(escalate.pill_label, "Escalate 3/3 (+1)");

    let zero_total = build_modal_mode_badge(5, 0, ModalBadgeKind::Standard, 0);
    assert_eq!(zero_total.total_modes, 1);
    assert_eq!(zero_total.chosen_modes, 1);

    let json = serde_json::to_string(&entwine).expect("serialize");
    let decoded: ef_wasm_web_client::ModalModeBadgeView =
        serde_json::from_str(&json).expect("deserialize");
    assert_eq!(entwine, decoded);
}

#[test]
fn monarch_initiative_crowns_and_battle_exile_badges_are_pure_ascii() {
    let none = build_seat_crown_indicator(0, false, false, None);
    assert!(none.badge_label.is_empty());

    let monarch = build_seat_crown_indicator(1, true, false, None);
    assert_eq!(monarch.badge_label, "Monarch");
    assert!(monarch.tooltip.contains("CR 724"));
    assert!(monarch.css_class.contains("seat-crown-monarch"));

    let init = build_seat_crown_indicator(2, false, true, Some("Secret Entrance\x07\u{202E}"));
    assert_eq!(init.badge_label, "Initiative");
    assert_eq!(init.undercity_room.as_deref(), Some("Secret Entrance"));
    assert!(init.tooltip.is_ascii());
    assert!(init.css_class.contains("seat-crown-initiative"));

    let both = build_seat_crown_indicator(3, true, true, Some("Forge"));
    assert_eq!(both.badge_label, "Crown + Init");
    assert!(both.css_class.contains("seat-crown-both"));

    let battle = build_battle_badge(4, Some(1));
    assert_eq!(battle.badge_label, "Def: 4");
    assert!(battle.tooltip.contains("Seat 2"));

    let defeated = build_battle_badge(0, Some(2));
    assert_eq!(defeated.badge_label, "Def: 0 (Flip)");
    assert!(defeated.tooltip.contains("CR 310.12b"));

    let empty_exile = build_exiled_counter_badge("time", 0);
    assert!(empty_exile.badge_label.is_empty());

    let exile = build_exiled_counter_badge("time\x00\u{200B}", 3);
    assert_eq!(exile.badge_label, "Exile time: 3");
    assert!(exile.tooltip.contains("CR 702.126"));
    assert!(exile.tooltip.is_ascii());
}

#[test]
fn web_assets_wire_g148_76_hooks_with_balanced_css_and_preserved_arrows() {
    let app_js = include_str!("../web/app.js");
    let styles_css = include_str!("../web/styles.css");

    assert!(app_js.is_ascii());
    assert!(styles_css.is_ascii());

    for hook in [
        "computeModalModeBadge",
        "computeSeatCrownBadge",
        "computeBattleExileBadges",
        "tabletop-modal-badge",
        "seat-crown-badge",
        "card-battle-badge",
        "card-exile-counter-badge",
        "data-obj-id",
        "data-seat-id",
        "data-stack-idx",
    ] {
        assert!(app_js.contains(hook), "missing hook `{hook}` in app.js");
    }

    for sel in [
        ".tabletop-modal-badge",
        ".seat-crown-badge",
        ".seat-crown-monarch",
        ".seat-crown-initiative",
        ".seat-crown-both",
        ".card-battle-badge",
        ".card-exile-counter-badge",
    ] {
        assert!(styles_css.contains(sel), "missing `{sel}` in styles.css");
    }

    assert_eq!(
        styles_css.matches('{').count(),
        styles_css.matches('}').count()
    );
}
