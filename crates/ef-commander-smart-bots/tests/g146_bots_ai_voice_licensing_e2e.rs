//! G146.32 E2E QA suite for `ef-commander-smart-bots`:
//! - Probability & threat-scoring finite bounds and `Closed` decklist immunity
//! - Deterministic 4-bot match execution and zero-escape spoiler scrubbing

#![forbid(unsafe_code)]

use ef_commander_smart_bots::{
    MAX_BPS, PrivacyEstimatorInput, SMART_BOT_SHOWCASE_SEED,
    bounded_hypergeom_at_least_k_clamped_bps, default_four_personality_pod,
    estimate_public_only_threat_bps, run_four_personality_match, scrub_persona_spoilers,
};

#[test]
fn threat_and_draw_odds_stay_bounded_and_deterministic() {
    let min_odds = bounded_hypergeom_at_least_k_clamped_bps(0, 0, 0, 0);
    assert!(min_odds <= MAX_BPS);
    let max_odds = bounded_hypergeom_at_least_k_clamped_bps(99, 99, 7, 1);
    assert_eq!(max_odds, MAX_BPS);
    let zero_hits = bounded_hypergeom_at_least_k_clamped_bps(99, 0, 7, 1);
    assert_eq!(zero_hits, 0);

    let closed_clean = estimate_public_only_threat_bps(PrivacyEstimatorInput {
        decklists_visible: false,
        public_board_score: 100,
        public_graveyard_count: 2,
        public_open_mana: 4,
        commander_casts: 1,
        public_library_size: 80,
        known_public_targets: 10,
        expected_draws: 2,
        private_decklist_threat_bps: 0,
        hidden_hand_threat_bps: 0,
    });
    let closed_secret = estimate_public_only_threat_bps(PrivacyEstimatorInput {
        decklists_visible: false,
        public_board_score: 100,
        public_graveyard_count: 2,
        public_open_mana: 4,
        commander_casts: 1,
        public_library_size: 80,
        known_public_targets: 10,
        expected_draws: 2,
        private_decklist_threat_bps: 9_999,
        hidden_hand_threat_bps: 9_999,
    });
    assert!(!closed_clean.used_open_decklist_info);
    assert_eq!(closed_clean.threat_bps, closed_secret.threat_bps);
    assert!(closed_clean.threat_bps <= MAX_BPS);

    let max_threat = estimate_public_only_threat_bps(PrivacyEstimatorInput {
        decklists_visible: true,
        public_board_score: u32::MAX,
        public_graveyard_count: u32::MAX,
        public_open_mana: u32::MAX,
        commander_casts: u32::MAX,
        public_library_size: 99,
        known_public_targets: 99,
        expected_draws: 7,
        private_decklist_threat_bps: u32::MAX,
        hidden_hand_threat_bps: u32::MAX,
    });
    assert!(max_threat.threat_bps <= MAX_BPS);

    let pod = default_four_personality_pod();
    let r1 = run_four_personality_match(SMART_BOT_SHOWCASE_SEED, pod);
    let r2 = run_four_personality_match(SMART_BOT_SHOWCASE_SEED, pod);
    assert_eq!(r1.replay_digest, r2.replay_digest);
    assert_eq!(r1.total_commands, r2.total_commands);
    assert!(r1.redaction_verified);
}

#[test]
fn persona_spoiler_scrubber_blocks_obfuscated_early_book_alias() {
    let obfuscated = format!("{} {} {} {}", "ni", "hi", "lu", "x");
    let (scrubbed, hits) = scrub_persona_spoilers(&obfuscated, 1);
    assert!(hits > 0, "expected cross-whitespace alias to be scrubbed");
    assert_eq!(scrubbed, "[REDACTED_SPOILER]");
    assert!(scrubbed.is_ascii());
}
