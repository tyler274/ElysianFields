//! G145 E2E QA suite for `ef-commander-smart-bots` verifying privacy-safe
//! estimation (zero hidden-zone leaks), starter/design deal protection,
//! Spoiler Firewall persona scrubbing, and bounded deterministic pod simulation.

#![forbid(unsafe_code)]

use ef_commander_smart_bots::{
    BotPersonality, DealAcceptanceVerdict, DealProposal, DealRiskScope, MAX_BPS,
    MAX_PERSONA_PROMPT_CHARS, PrivacyEstimatorInput, build_persona_prompt_envelope,
    default_four_personality_pod, estimate_public_only_threat_bps, evaluate_deal_proposal,
    run_four_personality_match_bounded,
};

#[test]
fn closed_decklist_estimator_ignores_private_and_hand_hints() {
    let base = PrivacyEstimatorInput {
        decklists_visible: false,
        public_board_score: 25,
        public_graveyard_count: 8,
        public_open_mana: 5,
        commander_casts: 1,
        public_library_size: 72,
        known_public_targets: 4,
        expected_draws: 2,
        private_decklist_threat_bps: 0,
        hidden_hand_threat_bps: 0,
    };
    let poisoned = PrivacyEstimatorInput {
        private_decklist_threat_bps: u32::MAX,
        hidden_hand_threat_bps: u32::MAX,
        ..base
    };
    let est_a = estimate_public_only_threat_bps(base);
    let est_b = estimate_public_only_threat_bps(poisoned);
    assert_eq!(est_a, est_b);
    assert!(!est_a.used_open_decklist_info);
    assert!(est_a.threat_bps <= MAX_BPS);
    assert!(est_a.draw_hit_prob_bps <= MAX_BPS);

    let open = estimate_public_only_threat_bps(PrivacyEstimatorInput {
        decklists_visible: true,
        ..poisoned
    });
    assert!(open.used_open_decklist_info);
    assert!(open.threat_bps >= est_a.threat_bps);
    assert!(open.threat_bps <= MAX_BPS);
}

#[test]
fn deals_protect_starters_and_persona_envelopes_scrub_spoilers() {
    for personality in BotPersonality::ALL {
        let starter_deal = DealProposal {
            bot_value_bps: MAX_BPS,
            proposer_value_bps: 0,
            proposer_threat_bps: 0,
            risk_scope: DealRiskScope::StarterDeck,
            is_ante_deal: true,
            bot_ante_opted_in: true,
        };
        assert_eq!(
            evaluate_deal_proposal(personality, starter_deal),
            DealAcceptanceVerdict::RejectedStarterDeckProtected
        );

        let design_deal = DealProposal {
            risk_scope: DealRiskScope::LearnedDesign,
            ..starter_deal
        };
        assert_eq!(
            evaluate_deal_proposal(personality, design_deal),
            DealAcceptanceVerdict::RejectedLearnedDesignProtected
        );

        let no_opt_in = DealProposal {
            risk_scope: DealRiskScope::Safe,
            is_ante_deal: true,
            bot_ante_opted_in: false,
            ..starter_deal
        };
        assert_eq!(
            evaluate_deal_proposal(personality, no_opt_in),
            DealAcceptanceVerdict::RejectedAnteNotOptedIn
        );
    }

    let gated = concat!("ni", "hi", "lux");
    let env = build_persona_prompt_envelope(
        BotPersonality::HertaComboControl,
        2,
        &format!("check {gated}\u{200B} and control \x1B[31mtext"),
    );
    assert!(env.public_situation_prompt.is_ascii());
    assert!(env.persona_header.is_ascii());
    assert!(env.public_situation_prompt.len() <= MAX_PERSONA_PROMPT_CHARS);
    assert!(
        !env.public_situation_prompt
            .to_ascii_lowercase()
            .contains(gated)
    );
    assert!(env.redacted_spoiler_hits > 0);

    let pod = default_four_personality_pod();
    let r1 = run_four_personality_match_bounded(1337, pod, 20);
    let r2 = run_four_personality_match_bounded(1337, pod, 20);
    assert_eq!(r1, r2);
    assert!(r1.total_commands <= 20);
}
