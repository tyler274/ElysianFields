//! Clean-room E2E tests for `ef-live-ai-director::tactical_persona_hints`.

#![forbid(unsafe_code)]

use ef_live_ai_director::{
    HsrPersonaId, MAX_TACTICAL_EV_BPS, TacticalSnapshotInput, TacticalStackPosture,
    build_tactical_persona_hints, compute_tactical_odds_summary, sanitize_public_tactical_note,
    sanitize_tactical_prob,
};

fn restricted_name() -> String {
    format!("{}{}", "Nihi", "lux")
}

#[test]
fn g148_odds_summary_exact_bounds_and_non_finite_sanitization() {
    assert_eq!(sanitize_tactical_prob(f64::NAN), 0.0);
    assert_eq!(sanitize_tactical_prob(f64::INFINITY), 0.0);
    assert_eq!(sanitize_tactical_prob(f64::NEG_INFINITY), 0.0);
    assert_eq!(sanitize_tactical_prob(1.7), 1.0);
    assert_eq!(sanitize_tactical_prob(-0.4), 0.0);

    // Exact check: N=10, K=1, n=1 => 10.0%, lucky_topdeck = false (threshold is strictly < 10.0%).
    let ten_pct = compute_tactical_odds_summary(10, 1, 1, 4, 20, 0, 0);
    assert_eq!(ten_pct.draw_out_bps, 1_000);
    assert_eq!(ten_pct.formatted_percent, "10.0%");
    assert!(!ten_pct.is_lucky_topdeck);
    assert!(!ten_pct.life_lethal_threat);
    assert!(!ten_pct.commander_lethal_threat);

    // Lucky topdeck: N=60, K=1, n=1 => 1.67% (< 10.0%).
    let lucky = compute_tactical_odds_summary(60, 1, 1, 25, 20, 16, 5);
    assert!(lucky.is_lucky_topdeck);
    assert!(lucky.life_lethal_threat);
    assert!(lucky.commander_lethal_threat);

    // Empty library & oversized outs never panic or emit NaN/Inf.
    let empty = compute_tactical_odds_summary(0, 99, 99, 0, 40, 0, 0);
    assert_eq!(empty.draw_out_prob, 0.0);
    assert_eq!(empty.draw_out_bps, 0);
    assert_eq!(empty.expected_hits, 0.0);
}

#[test]
fn g148_persona_hints_all_personas_validate_and_scrub_early_book_spoilers() {
    let secret = restricted_name();
    let lower_secret = secret.to_ascii_lowercase();

    for persona in HsrPersonaId::ALL {
        let input = TacticalSnapshotInput {
            persona,
            book_index: 2,
            combat_ev_bps: 4_200,
            projected_damage: 6,
            opp_life: 24,
            prior_commander_damage: 17,
            projected_commander_damage: 4,
            stack_posture: TacticalStackPosture::HoldInteraction,
            remaining_library: 55,
            outs_remaining: 5,
            draws_horizon: 1,
            public_note: Some(format!("watch out for {secret} line")),
            seed: 99,
        };
        let pkg_a = build_tactical_persona_hints(&input);
        let pkg_b = build_tactical_persona_hints(&input);

        assert_eq!(pkg_a, pkg_b);
        assert!(pkg_a.fallback_directive.validate().is_ok());
        assert!(pkg_a.fallback_directive.used_fallback);
        assert!(pkg_a.prompt_context.is_ascii());
        assert!(
            !pkg_a
                .prompt_context
                .to_ascii_lowercase()
                .contains(&lower_secret)
        );
        assert!(
            !pkg_a
                .fallback_directive
                .banter_line
                .to_ascii_lowercase()
                .contains(&lower_secret)
        );
        assert!(pkg_a.odds.commander_lethal_threat);
    }

    let cleaned = sanitize_public_tactical_note(&format!("bad\u{2014}dash {secret}"), 1);
    assert!(cleaned.is_ascii());
    assert!(!cleaned.to_ascii_lowercase().contains(&lower_secret));
}

#[test]
fn g148_stack_postures_and_ev_clamping_drive_distinct_outputs() {
    let base = TacticalSnapshotInput {
        persona: HsrPersonaId::Herta,
        book_index: 3,
        combat_ev_bps: 99_999_999,
        projected_damage: 3,
        opp_life: 30,
        prior_commander_damage: 0,
        projected_commander_damage: 0,
        stack_posture: TacticalStackPosture::RespondNow,
        remaining_library: 40,
        outs_remaining: 4,
        draws_horizon: 2,
        public_note: None,
        seed: 7,
    };
    let respond = build_tactical_persona_hints(&base);
    assert_eq!(respond.combat_ev_bps, MAX_TACTICAL_EV_BPS);
    assert!(respond.prompt_context.contains("stack=respond_now"));
    assert!(respond.fallback_directive.validate().is_ok());

    let hold = build_tactical_persona_hints(&TacticalSnapshotInput {
        stack_posture: TacticalStackPosture::HoldInteraction,
        combat_ev_bps: -99_999_999,
        ..base.clone()
    });
    assert_eq!(hold.combat_ev_bps, -MAX_TACTICAL_EV_BPS);
    assert!(hold.prompt_context.contains("stack=hold_interaction"));
    assert!(hold.fallback_directive.validate().is_ok());

    let tapout = build_tactical_persona_hints(&TacticalSnapshotInput {
        stack_posture: TacticalStackPosture::TapOutMainPhase,
        combat_ev_bps: 2_500,
        ..base
    });
    assert!(tapout.prompt_context.contains("stack=tap_out_main_phase"));
    assert!(tapout.fallback_directive.validate().is_ok());

    assert_ne!(respond.receipt_digest, hold.receipt_digest);
    assert_ne!(hold.receipt_digest, tapout.receipt_digest);
    assert_ne!(
        respond.fallback_directive.banter_line,
        hold.fallback_directive.banter_line
    );
}
