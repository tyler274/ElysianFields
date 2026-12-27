//! Integration tests for `ef_commander_ai_playtest::complex_pod_qa_scenarios`.

use ef_commander_ai_playtest::{
    COMPLEX_POD_QA_KANI_HARNESS_COUNT, CommanderDamageLedger, ComplexPodQaConfig,
    LETHAL_COMMANDER_DAMAGE, PodBanlistProfile, audit_pod_visibility_redaction,
    can_pair_banlist_pods, compute_commander_tax, hypergeom_at_least_one_bps,
    project_seat_deck_for_viewer, run_complex_pod_qa_suite, score_bot_keep_action_bps,
};
use ef_commander_lobby::DecklistPrivacyMode;

#[test]
fn full_complex_pod_qa_suite_passes_and_is_deterministic() {
    assert_eq!(COMPLEX_POD_QA_KANI_HARNESS_COUNT, 2);
    let cfg = ComplexPodQaConfig::default();
    let r1 = run_complex_pod_qa_suite(&cfg);
    let r2 = run_complex_pod_qa_suite(&cfg);

    assert!(r1.all_checks_passed);
    assert!(r1.replay_determinism_ok);
    assert_eq!(r1.closed_visibility_leaks, 0);
    assert!(r1.open_visibility_verified);
    assert!(r1.banlist_segregation_ok);
    assert!(r1.commander_tax_verified);
    assert!(r1.commander_damage_lethal_verified);
    assert!(r1.draw_odds_monotonic_ok);
    assert_eq!(r1, r2);

    let other_cfg = ComplexPodQaConfig {
        seed: cfg.seed ^ 0xFFFF,
        ..cfg
    };
    let r3 = run_complex_pod_qa_suite(&other_cfg);
    assert_ne!(r1.replay_digest, r3.replay_digest);
}

#[test]
fn closed_and_open_visibility_redaction_rules() {
    let decks = [
        vec![1, 2, 3],
        vec![4, 5, 6],
        vec![7, 8, 9],
        vec![10, 11, 12],
    ];
    assert_eq!(
        audit_pod_visibility_redaction(&decks, DecklistPrivacyMode::HostValidationOnly),
        0
    );
    assert_eq!(
        audit_pod_visibility_redaction(&decks, DecklistPrivacyMode::RevealCommandersOnly),
        0
    );
    assert_eq!(
        audit_pod_visibility_redaction(&decks, DecklistPrivacyMode::FullOpenDecklists),
        0
    );

    let closed_opp =
        project_seat_deck_for_viewer(0, 2, DecklistPrivacyMode::HostValidationOnly, &decks[0]);
    assert!(closed_opp.exposed_card_ids.is_empty());
    assert!(closed_opp.redacted);

    let closed_owner =
        project_seat_deck_for_viewer(0, 0, DecklistPrivacyMode::HostValidationOnly, &decks[0]);
    assert_eq!(closed_owner.exposed_card_ids, decks[0]);
    assert!(!closed_owner.redacted);

    let open_opp =
        project_seat_deck_for_viewer(0, 2, DecklistPrivacyMode::FullOpenDecklists, &decks[0]);
    assert_eq!(open_opp.exposed_card_ids, decks[0]);
    assert!(!open_opp.redacted);
}

#[test]
fn banlist_override_segregation_is_order_independent_and_strict() {
    let standard = PodBanlistProfile::from_custom_bans(&[]);
    let custom_a = PodBanlistProfile::from_custom_bans(&[55, 12, 55]);
    let custom_b = PodBanlistProfile::from_custom_bans(&[12, 55]);
    let custom_c = PodBanlistProfile::from_custom_bans(&[12, 99]);

    assert!(!standard.is_custom_override);
    assert!(custom_a.is_custom_override);
    assert_eq!(custom_a, custom_b);
    assert!(can_pair_banlist_pods(custom_a, custom_b));
    assert!(!can_pair_banlist_pods(standard, custom_a));
    assert!(!can_pair_banlist_pods(custom_a, custom_c));
}

#[test]
fn commander_tax_and_per_commander_21_damage_ledger() {
    assert_eq!(compute_commander_tax(0), 0);
    assert_eq!(compute_commander_tax(1), 2);
    assert_eq!(compute_commander_tax(4), 8);
    assert_eq!(LETHAL_COMMANDER_DAMAGE, 21);

    let mut ledger = CommanderDamageLedger::default();
    let self_hit = ledger.record_hit(0, 0, 25);
    assert!(self_hit.self_hit_ignored);
    assert!(!ledger.eliminated[0]);

    let first = ledger.record_hit(0, 1, 12);
    let second = ledger.record_hit(2, 1, 12);
    assert!(!first.defender_eliminated);
    assert!(!second.defender_eliminated);
    assert!(!ledger.eliminated[1]);

    let lethal = ledger.record_hit(0, 1, 9);
    assert_eq!(lethal.new_total, 21);
    assert!(lethal.defender_eliminated);
    assert!(ledger.eliminated[1]);
}

#[test]
fn hypergeom_draw_odds_and_keep_score_are_monotone_and_exact() {
    assert_eq!(hypergeom_at_least_one_bps(0, 5, 7), 0);
    assert_eq!(hypergeom_at_least_one_bps(60, 0, 7), 0);
    assert_eq!(hypergeom_at_least_one_bps(10, 5, 6), 10_000);
    assert_eq!(hypergeom_at_least_one_bps(10, 5, 1), 5_000);

    let p_low = hypergeom_at_least_one_bps(99, 25, 7);
    let p_mid = hypergeom_at_least_one_bps(99, 36, 7);
    let p_high = hypergeom_at_least_one_bps(99, 45, 7);
    assert!(p_low < p_mid && p_mid < p_high);

    let s_low = score_bot_keep_action_bps(p_low, 4_000, 5_000);
    let s_high = score_bot_keep_action_bps(p_high, 7_500, 5_000);
    assert!(s_low < s_high);
    assert_eq!(
        score_bot_keep_action_bps(u16::MAX, u16::MAX, u16::MAX),
        10_000
    );
}
