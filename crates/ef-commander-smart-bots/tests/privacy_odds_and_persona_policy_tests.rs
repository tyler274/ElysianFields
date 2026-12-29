#![forbid(unsafe_code)]
//! Integration tests for privacy-safe bot threat estimation, starter-protected
//! deal heuristics, and Spoiler Firewall persona prompt envelopes.

use ef_commander_smart_bots::{
    BOT_PRIVACY_KANI_HARNESS_COUNT, BotPersonality, DealAcceptanceVerdict, DealProposal,
    DealRiskScope, MAX_BPS, PrivacyEstimatorInput, SPOILER_REDACTED_TOKEN,
    build_persona_prompt_envelope, estimate_public_only_threat_bps, evaluate_deal_proposal,
    hypergeom_at_least_one_bps,
};

#[test]
fn hidden_decklists_yield_zero_leakage_across_arbitrary_private_hints() {
    assert_eq!(BOT_PRIVACY_KANI_HARNESS_COUNT, 2);
    let base = PrivacyEstimatorInput {
        decklists_visible: false,
        public_board_score: 22,
        public_graveyard_count: 5,
        public_open_mana: 4,
        commander_casts: 1,
        public_library_size: 80,
        known_public_targets: 4,
        expected_draws: 2,
        private_decklist_threat_bps: 0,
        hidden_hand_threat_bps: 0,
    };
    let peeking_attempt = PrivacyEstimatorInput {
        private_decklist_threat_bps: 9_999,
        hidden_hand_threat_bps: 9_999,
        ..base
    };
    let e1 = estimate_public_only_threat_bps(base);
    let e2 = estimate_public_only_threat_bps(peeking_attempt);
    assert_eq!(e1, e2);
    assert!(!e1.used_open_decklist_info);
    assert!(e1.threat_bps <= MAX_BPS);
    assert!(e1.draw_hit_prob_bps > 0 && e1.draw_hit_prob_bps <= MAX_BPS);

    // Open decklists legitimately reflect visible decklist metadata.
    let open = PrivacyEstimatorInput {
        decklists_visible: true,
        private_decklist_threat_bps: 800,
        hidden_hand_threat_bps: 0,
        ..base
    };
    let eo = estimate_public_only_threat_bps(open);
    assert!(eo.used_open_decklist_info);
    assert!(eo.threat_bps > e1.threat_bps);

    // Sanity check exact hypergeometric endpoints.
    assert_eq!(hypergeom_at_least_one_bps(0, 5, 2), 0);
    assert_eq!(hypergeom_at_least_one_bps(10, 10, 1), MAX_BPS);
    assert_eq!(hypergeom_at_least_one_bps(10, 4, 7), MAX_BPS);
}

#[test]
fn deal_heuristic_protects_starters_learned_designs_and_non_ante_consent() {
    let base = DealProposal {
        bot_value_bps: 6_000,
        proposer_value_bps: 4_500,
        proposer_threat_bps: 4_000,
        risk_scope: DealRiskScope::Safe,
        is_ante_deal: false,
        bot_ante_opted_in: false,
    };

    for p in BotPersonality::ALL {
        assert_eq!(
            evaluate_deal_proposal(
                p,
                DealProposal {
                    risk_scope: DealRiskScope::StarterDeck,
                    ..base
                }
            ),
            DealAcceptanceVerdict::RejectedStarterDeckProtected
        );
        assert_eq!(
            evaluate_deal_proposal(
                p,
                DealProposal {
                    risk_scope: DealRiskScope::LearnedDesign,
                    ..base
                }
            ),
            DealAcceptanceVerdict::RejectedLearnedDesignProtected
        );
        assert_eq!(
            evaluate_deal_proposal(
                p,
                DealProposal {
                    is_ante_deal: true,
                    bot_ante_opted_in: false,
                    ..base
                }
            ),
            DealAcceptanceVerdict::RejectedAnteNotOptedIn
        );
        assert_eq!(
            evaluate_deal_proposal(p, base),
            DealAcceptanceVerdict::Accept
        );
    }

    // Personality divergence on slightly negative political leverage deal.
    let risky_leverage = DealProposal {
        bot_value_bps: 3_000,
        proposer_value_bps: 3_300,
        proposer_threat_bps: 4_500,
        ..base
    };
    assert_eq!(
        evaluate_deal_proposal(BotPersonality::AventurineHighRollPolitics, risky_leverage),
        DealAcceptanceVerdict::Accept
    );
    assert_eq!(
        evaluate_deal_proposal(BotPersonality::HertaComboControl, risky_leverage),
        DealAcceptanceVerdict::DeclineUnfavorable
    );
}

#[test]
fn persona_prompt_envelope_blocks_gated_aliases_before_book_5a_and_hashes() {
    let gated = concat!("ni", "hilux");
    let obf_dots = concat!("n.i.", "h.i.l.u.x");
    let obfuscated = format!("Opponent invoked {gated} and {obf_dots}");
    let env_early =
        build_persona_prompt_envelope(BotPersonality::HertaComboControl, 4, &obfuscated);
    assert!(env_early.redacted_spoiler_hits >= 1);
    assert!(
        !env_early
            .public_situation_prompt
            .to_ascii_lowercase()
            .contains(gated)
    );
    assert!(
        env_early
            .public_situation_prompt
            .contains(SPOILER_REDACTED_TOKEN)
    );
    assert_eq!(env_early.envelope_digest_hex.len(), 16);

    // Deterministic cross-call digest.
    let env_early_2 =
        build_persona_prompt_envelope(BotPersonality::HertaComboControl, 4, &obfuscated);
    assert_eq!(
        env_early.envelope_digest_hex,
        env_early_2.envelope_digest_hex
    );

    // Cross-whitespace obfuscation caught cleanly.
    let spaced = concat!("n i", " h i", " l u x");
    let env_spaced = build_persona_prompt_envelope(BotPersonality::BronyaTempoMidrange, 3, spaced);
    assert!(env_spaced.redacted_spoiler_hits >= 1);
    assert_eq!(env_spaced.public_situation_prompt, SPOILER_REDACTED_TOKEN);

    // Unicode homoglyphs, fullwidth, math alphanumeric, and bidi RLO reversal all caught
    // strictly before Book 5A (index 4 blocked, index 5 unlocked).
    let cyrillic = format!("n\u{0456}{}", &gated[2..]);
    let fullwidth = format!("\u{FF4E}{}", &gated[1..]);
    let math_bold = format!("\u{1D427}{}", &gated[1..]);
    let reversed: String = gated.chars().rev().collect();
    let bidi = format!("\u{202E}{reversed}\u{202C}");
    for variant in [cyrillic, fullwidth, math_bold, bidi] {
        let env_blocked =
            build_persona_prompt_envelope(BotPersonality::HertaComboControl, 4, &variant);
        assert!(
            env_blocked.redacted_spoiler_hits >= 1,
            "expected block at book 4 for {variant:?}"
        );
        assert_eq!(env_blocked.public_situation_prompt, SPOILER_REDACTED_TOKEN);
        assert!(env_blocked.public_situation_prompt.is_ascii());
    }

    // Book 5A (index 5) unlocks gated alias without redaction.
    let env_unlocked = build_persona_prompt_envelope(BotPersonality::HertaComboControl, 5, gated);
    assert_eq!(env_unlocked.redacted_spoiler_hits, 0);
    assert!(env_unlocked.public_situation_prompt.contains(gated));
}
