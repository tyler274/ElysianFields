//! Focused audit and regression tests for `ef-live-ai-director`.

#![forbid(unsafe_code)]

use ef_live_ai_director::{
    AiProfile, BanterBudgetConfig, BanterBudgetGuard, BanterEmitRequest, BoardSnapshot,
    DIRECTOR_COMMERCIAL_FALLBACK_UUID, DeterministicPersonaFallback, DifficultyTier,
    DirectorDistributionMode, HsrPersonaId, LocalLlmConfig, MAX_ODDS_BPS, MAX_TIMEOUT_MS,
    PersonaGameEvent, PersonaTurnPrompt, build_decision_trace, effective_persona_timeout_ms,
    format_trace_markdown, hypergeom_hit_bps_pure, request_persona_directive_with_deadline,
    scrub_director_line_ascii, search_best_action, ucb1_score,
};
use ef_mtg_bot_ai::{LegalActionFlags, SeatBoardSummary};
use ef_mtg_rules::PlayerId;

#[test]
fn hypergeom_hit_bps_avoids_u128_saturation_distortion() {
    // Previously saturated both num and den to u128::MAX and returned 9_999 instead of 10_000.
    assert_eq!(hypergeom_hit_bps_pure(250, 50, 100), MAX_ODDS_BPS);
    assert_eq!(hypergeom_hit_bps_pure(250, 125, 125), MAX_ODDS_BPS);
    assert_eq!(hypergeom_hit_bps_pure(250, 1, 125), 5_000);
    assert_eq!(hypergeom_hit_bps_pure(250, 250, 1), MAX_ODDS_BPS);
    assert_eq!(hypergeom_hit_bps_pure(250, 0, 10), 0);
}

#[test]
fn commercial_banter_fails_closed_for_empty_or_local_clone_voice_ids() {
    let mut guard = BanterBudgetGuard::new(BanterBudgetConfig {
        cooldown_ticks: 0,
        max_emits_per_pod: 4,
    });

    for bad_voice in ["", "   ", "local-clone-herta"] {
        let decision = guard
            .try_emit(&BanterEmitRequest {
                current_tick: 10,
                spoiler_book_index: 5,
                distribution_mode: DirectorDistributionMode::Commercial,
                voice_uuid: bad_voice.to_owned(),
                voice_non_commercial_only: false,
                raw_line: "Hold priority.".to_owned(),
            })
            .expect("emits via commercial fallback");
        assert!(decision.voice_fallback_used);
        assert_eq!(
            decision.active_voice_uuid,
            DIRECTOR_COMMERCIAL_FALLBACK_UUID
        );
    }

    // Explicit valid commercial voice ID is preserved when non_commercial_only is false.
    let explicit = guard
        .try_emit(&BanterEmitRequest {
            current_tick: 10,
            spoiler_book_index: 5,
            distribution_mode: DirectorDistributionMode::Commercial,
            voice_uuid: "11111111-2222-3333-4444-555555555555".to_owned(),
            voice_non_commercial_only: false,
            raw_line: "Approved voice.".to_owned(),
        })
        .expect("approved voice emits");
    assert!(!explicit.voice_fallback_used);
    assert_eq!(
        explicit.active_voice_uuid,
        "11111111-2222-3333-4444-555555555555"
    );
}

#[test]
fn scrub_director_line_ascii_and_markdown_trace_are_strictly_pure_ascii() {
    let token = concat!("ni", "hilux");
    let mixed = format!("Aeon {token} \u{2014} whisper");
    let (clean, redacted) = scrub_director_line_ascii(&mixed, 4);
    assert!(redacted);
    assert!(clean.is_ascii());
    assert!(!clean.to_ascii_lowercase().contains(token));

    let seats = vec![
        SeatBoardSummary {
            player: PlayerId(1),
            life: 40,
            commander_damage_dealt_max: 0,
            total_power: 6,
            creature_count: 2,
            cards_in_hand: 5,
            open_mana: 4,
            combo_pieces_in_play: 0,
            is_monarch: false,
            has_initiative: false,
            is_goaded_by: None,
        },
        SeatBoardSummary {
            player: PlayerId(2),
            life: 36,
            commander_damage_dealt_max: 4,
            total_power: 8,
            creature_count: 3,
            cards_in_hand: 4,
            open_mana: 5,
            combo_pieces_in_play: 1,
            is_monarch: true,
            has_initiative: false,
            is_goaded_by: None,
        },
    ];
    let flags = LegalActionFlags::PLAY_LAND
        .union(LegalActionFlags::CAST_SPELL)
        .union(LegalActionFlags::ATTACK);
    let snapshot = BoardSnapshot::from_seats(PlayerId(1), 4, seats, flags);
    let profile = DifficultyTier::CommanderPolitician.default_profile(0xA11D_0001);
    let result = search_best_action(&snapshot, &profile).expect("search succeeds");
    let trace = build_decision_trace(&snapshot, &result, DifficultyTier::CommanderPolitician, 3);
    let md = format_trace_markdown(&trace);
    assert!(md.is_ascii(), "markdown trace must remain pure ASCII: {md}");

    // Ensure profile seed setter stays deterministic and valid.
    let _other: AiProfile = profile.with_seed(42);
}

#[test]
fn ucb1_score_and_persona_deadline_reject_non_finite_and_expired_inputs() {
    assert_eq!(ucb1_score(f64::NAN, 10, 2, 1.4), 0.0);
    assert_eq!(ucb1_score(f64::INFINITY, 10, 2, 1.4), 0.0);
    assert_eq!(ucb1_score(f64::NEG_INFINITY, 10, 2, 1.4), 0.0);
    assert!(ucb1_score(1.5, 1, 2, f64::INFINITY).is_finite());
    assert_eq!(ucb1_score(1.5, 1, 2, f64::INFINITY), 1.5);
    assert_eq!(ucb1_score(1.0, 10, 0, 1.4), f64::INFINITY);

    assert_eq!(effective_persona_timeout_ms(u64::MAX), MAX_TIMEOUT_MS);
    assert_eq!(effective_persona_timeout_ms(0), 0);

    let cfg = LocalLlmConfig::enabled_localhost("qwen2.5-7b-instruct-q4_k_m", 7);
    let prompt = PersonaTurnPrompt {
        character: HsrPersonaId::DanHeng,
        turn_number: 3,
        board_summary: "Two blockers up.".to_owned(),
        outs_bps: 800,
        recent_event: PersonaGameEvent::StandardTurn,
        commander_tax: 0,
        token_count: 0,
        seed: 7,
    };
    let expired = request_persona_directive_with_deadline(
        &DeterministicPersonaFallback,
        &cfg,
        &prompt,
        MAX_TIMEOUT_MS + 1,
    );
    assert!(expired.used_fallback);
    assert!(expired.banter_line.is_ascii());
}
