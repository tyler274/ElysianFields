//! G140 audit regression tests for `ef-mtg-bot-ai`.
//!
//! Covers obfuscated spoiler scrubbing, `i32::MIN` life-delta overflow safety
//! in MCTS planning, non-finite config/UCT sanitization, and bounded soak caps.

#![forbid(unsafe_code)]

use ef_mtg_bot_ai::{
    BotActionChoice, CommanderDeckPrivacy, CommanderMctsConfig, CommanderMctsPlanner,
    DeckArchetype, DrawOddsContext, MctsActionCandidate, OpponentDeckInput, SeatBoardSummary,
    contains_restricted_spoiler, is_printable_ascii, redact_opponent_deck_view, scrub_spoiler_text,
};
use ef_mtg_rules::PlayerId;

fn gated_token() -> String {
    const ENC: [u8; 7] = [0x34, 0x33, 0x32, 0x33, 0x36, 0x2f, 0x22];
    ENC.iter().map(|b| char::from(b ^ 0x5a)).collect::<String>()
}

fn sample_seats() -> Vec<SeatBoardSummary> {
    (1..=4)
        .map(|id| SeatBoardSummary {
            player: PlayerId(id),
            life: 40,
            commander_damage_dealt_max: 0,
            total_power: 4,
            creature_count: 2,
            cards_in_hand: 5,
            open_mana: 4,
            combo_pieces_in_play: 0,
            is_monarch: id == 2,
            has_initiative: false,
            is_goaded_by: None,
        })
        .collect()
}

#[test]
fn scrub_spoiler_text_redacts_obfuscated_and_split_tokens() {
    let tok = gated_token();
    let chars: Vec<char> = tok.chars().collect();
    let zw_split = format!(
        "prefix {}{}\u{200b}{}{}{}{}{} suffix",
        chars[0], chars[1], chars[2], chars[3], chars[4], chars[5], chars[6]
    );
    let punct_split = format!(
        "{}-{}_{}.{} / {}*{}{}",
        chars[0], chars[1], chars[2], chars[3], chars[4], chars[5], chars[6]
    );
    let spaced_mixed = format!(
        "  {} {} {} {} {} {} {}  ",
        chars[0].to_ascii_uppercase(),
        chars[1],
        chars[2].to_ascii_uppercase(),
        chars[3],
        chars[4].to_ascii_uppercase(),
        chars[5],
        chars[6].to_ascii_uppercase()
    );

    for raw in [tok.as_str(), &zw_split, &punct_split, &spaced_mixed] {
        assert!(contains_restricted_spoiler(raw), "expected detect: {raw:?}");
        let scrubbed = scrub_spoiler_text(raw);
        assert!(is_printable_ascii(&scrubbed), "non-ASCII: {scrubbed:?}");
        assert!(
            !contains_restricted_spoiler(&scrubbed),
            "bypass after scrub: {scrubbed:?}"
        );
        assert!(scrubbed.contains("[redacted]"), "missing tag: {scrubbed:?}");
    }
}

#[test]
fn mcts_handles_extreme_negative_life_delta_and_nan_config_safely() {
    let seats = sample_seats();
    let opp_views = vec![redact_opponent_deck_view(
        &OpponentDeckInput {
            seat: PlayerId(2),
            commander_names: vec!["Secret Cmdr".to_owned()],
            hidden_decklist_cards: vec!["Secret Combo".to_owned()],
            public_seen_cards: Vec::new(),
            remaining_library_count: 75,
            estimated_interaction_copies: 8,
        },
        CommanderDeckPrivacy::HostValidationOnly,
    )];
    let candidates = vec![
        MctsActionCandidate {
            action: BotActionChoice::AttackTarget,
            target: Some(PlayerId(2)),
            mana_cost: 0,
            power_delta: i32::MAX,
            life_delta: i32::MIN,
            draws_cards: 0,
            claims_crown: true,
            combo_progress: 0,
            removes_threat_piece: false,
        },
        MctsActionCandidate::simple(BotActionChoice::PassPriority, None),
    ];
    let planner = CommanderMctsPlanner::new(CommanderMctsConfig {
        simulations: 16,
        exploration_c: f64::NAN,
        rollout_depth: 2,
        draw_odds_weight: f64::INFINITY,
        politics_weight: f64::NEG_INFINITY,
        max_players: 4,
    });
    let plan = planner.plan_turn(
        PlayerId(1),
        DeckArchetype::VoltronCommanderDamage,
        &seats,
        &opp_views,
        DrawOddsContext::default(),
        &candidates,
        0x1234_5678,
    );
    assert!(plan.chosen.mean_value.is_finite());
    assert!(plan.chosen.uct_score.is_finite());
    assert_eq!(plan.privacy_mode, CommanderDeckPrivacy::HostValidationOnly);
    assert!(opp_views[0].visible_commanders.is_empty());
    assert!(opp_views[0].visible_decklist_cards.is_empty());
}
