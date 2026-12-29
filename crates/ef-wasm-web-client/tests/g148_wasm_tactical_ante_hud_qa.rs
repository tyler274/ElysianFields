//! Clean-room QA/E2E tests for G148.19 Browser WASM tactical odds, persona hints,
//! and GemCAD/Ante permanence summary HUD.

#![forbid(unsafe_code)]

use ef_wasm_web_client::{
    HUD_BPS_SCALE, TacticalOddsHudInput, TacticalStackBadge, build_ante_gemcad_summary,
    build_tactical_odds_hud, compute_hud_draw_out_bps,
};

#[test]
fn g148_tactical_hud_hypergeom_bounds_and_postures() {
    // Exact check: N=10, K=3, n=2 => 1 - (7/10)*(6/9) = 8/15 = 5333 bps.
    assert_eq!(compute_hud_draw_out_bps(10, 3, 2), 5_333);
    assert_eq!(compute_hud_draw_out_bps(0, 5, 2), 0);
    assert_eq!(compute_hud_draw_out_bps(20, 0, 2), 0);
    assert_eq!(compute_hud_draw_out_bps(20, 5, 0), 0);
    assert_eq!(compute_hud_draw_out_bps(20, 99, 2), HUD_BPS_SCALE);
    assert_eq!(compute_hud_draw_out_bps(20, 5, 99), HUD_BPS_SCALE);

    let respond = build_tactical_odds_hud(&TacticalOddsHudInput {
        persona: "Herta".to_owned(),
        remaining_library: 50,
        outs_remaining: 4,
        draws_horizon: 1,
        open_mana: 2,
        has_instant_in_hand: true,
        stack_item_count: 1,
        commander_damage_max: 0,
        opp_life: 30,
        projected_damage: 3,
    });
    assert_eq!(respond.stack_posture, TacticalStackBadge::RespondNow);
    assert!(respond.is_lucky_topdeck);
    assert!(respond.summary_pill.contains("Respond"));
    assert!(respond.banter_hint.is_ascii());

    let hold = build_tactical_odds_hud(&TacticalOddsHudInput {
        persona: "Jing Yuan".to_owned(),
        remaining_library: 40,
        outs_remaining: 8,
        draws_horizon: 1,
        open_mana: 3,
        has_instant_in_hand: true,
        stack_item_count: 0,
        commander_damage_max: 0,
        opp_life: 30,
        projected_damage: 4,
    });
    assert_eq!(hold.stack_posture, TacticalStackBadge::HoldInteraction);
    assert_eq!(hold.draw_out_bps, 2_000);
    assert_eq!(hold.draw_out_percent, "20.0%");
    assert!(hold.summary_pill.contains("Hold"));

    let lethal_cmd = build_tactical_odds_hud(&TacticalOddsHudInput {
        persona: "Aventurine".to_owned(),
        remaining_library: 40,
        outs_remaining: 4,
        draws_horizon: 1,
        open_mana: 0,
        has_instant_in_hand: false,
        stack_item_count: 0,
        commander_damage_max: 21,
        opp_life: 35,
        projected_damage: 0,
    });
    assert!(lethal_cmd.commander_lethal_flag);
    assert!(lethal_cmd.summary_pill.contains("LETHAL"));
    assert!(lethal_cmd.banter_hint.contains("21 commander damage"));

    // Determinism check.
    let lethal_cmd_2 = build_tactical_odds_hud(&TacticalOddsHudInput {
        persona: "Aventurine".to_owned(),
        remaining_library: 40,
        outs_remaining: 4,
        draws_horizon: 1,
        open_mana: 0,
        has_instant_in_hand: false,
        stack_item_count: 0,
        commander_damage_max: 21,
        opp_life: 35,
        projected_damage: 0,
    });
    assert_eq!(lethal_cmd, lethal_cmd_2);
}

#[test]
fn g148_ante_gemcad_permanence_and_starter_immunity() {
    let s_off = build_ante_gemcad_summary(4, false, false, 88);
    assert!(s_off.extraction_designs_permanent);
    assert_eq!(s_off.intaglio_relief_um, 0);
    assert_eq!(s_off.starter_decks_protected, 4);
    assert!(s_off.ledger_line.contains("Ante Escrow: OFF"));
    assert!(s_off.status_badge.contains("Starters: IMMUNE"));

    let s_on = build_ante_gemcad_summary(6, true, true, 95);
    assert!(s_on.extraction_designs_permanent);
    assert!(s_on.intaglio_relief_um > 0);
    assert!(s_on.ledger_line.contains("Ante Escrow: ON"));
    assert!(s_on.ledger_line.contains("Starters Immune: 6"));
    assert!(s_on.ledger_line.is_ascii());
}

#[test]
fn g148_web_assets_wire_hooks_preserve_arrows_and_balanced_css() {
    let app_js = include_str!("../web/app.js");
    let styles_css = include_str!("../web/styles.css");

    assert!(app_js.is_ascii(), "app.js must stay pure ASCII");
    assert!(styles_css.is_ascii(), "styles.css must stay pure ASCII");

    for hook in [
        "computeTacticalHypergeomPct",
        "computeTabletopTacticalHud",
        "banter-tactical-odds-pill",
        "banter-stack-posture-pill",
        "lapidary-ante-permanence-bar",
        "lapidary-permanence-badge",
        "lapidary-ante-permanence-readout",
        "data-obj-id",
        "data-seat-id",
        "data-stack-idx",
    ] {
        assert!(app_js.contains(hook), "missing hook `{hook}` in app.js");
    }

    for sel in [
        ".tactical-odds-pill",
        ".tactical-posture-pill.posture-respond",
        ".tactical-posture-pill.posture-hold",
        ".tactical-posture-pill.posture-tapout",
        ".lapidary-ante-permanence-bar",
        ".lapidary-permanence-badge",
        "flex-shrink: 0;",
    ] {
        assert!(styles_css.contains(sel), "missing `{sel}` in styles.css");
    }

    // Verify balanced CSS braces.
    let opens = styles_css.matches('{').count();
    let closes = styles_css.matches('}').count();
    assert_eq!(opens, closes, "unbalanced CSS braces: {opens} vs {closes}");
}
