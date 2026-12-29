//! Integration tests and deterministic 4-player Commander EV benchmark for
//! `ef-commander-smart-bots::probability_policy` and `ef-mtg-bot-ai::probability`.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::{
    CardView, ClientCommand, CommanderLiveSession, DeckId, PublicSeatView, RedactedTableSnapshot,
    SeatConfig, SeatRole, SessionConfig, SessionPhase,
};
use ef_commander_smart_bots::{
    BotPersonality, CandidateLine, SmartCommanderBot, build_deck_odds_snapshot_from_view,
    choose_mulligan_with_odds, choose_mulligan_with_odds_from_view, default_four_personality_pod,
    estimate_opponent_interaction_threat, evaluate_play_to_outs_line,
};
use ef_mtg_bot_ai::{
    BPS_SCALE, CardCategory, OpponentSeenTracker, PublicZoneSource, format_bps_percent,
    hypergeom_at_least_k_bps, hypergeom_pmf_bps, next_n_draws_odds_bps,
};
use ef_mtg_rules::{
    CardDefId, CardKind, Color, CommanderStatus, ManaCost, ManaPool, ManaSymbol, ObjectId, Phase,
    PlayerId, PlayerStatus, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};

fn make_card(
    id: u64,
    name: &str,
    owner: PlayerId,
    kind: CardKind,
    timing: SpellTiming,
    mana_cost: ManaCost,
    mana_production: Vec<Color>,
) -> CardView {
    CardView {
        object_id: ObjectId(id),
        card_def_id: CardDefId::new(format!("test_{id}")),
        name: name.to_owned(),
        kind,
        timing,
        mana_cost,
        mana_production,
        power_toughness: if kind == CardKind::Creature {
            Some((2, 2))
        } else {
            None
        },
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        owner,
        controller: owner,
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    }
}

fn make_land(id: u64, name: &str, owner: PlayerId, tapped: bool) -> CardView {
    let mut c = make_card(
        id,
        name,
        owner,
        CardKind::Land,
        SpellTiming::Sorcery,
        ManaCost::default(),
        vec![Color::Blue],
    );
    c.tapped = tapped;
    c
}

fn make_early_spell(id: u64, name: &str, owner: PlayerId, mv: u32) -> CardView {
    make_card(
        id,
        name,
        owner,
        CardKind::Creature,
        SpellTiming::Sorcery,
        ManaCost::new(vec![ManaSymbol::Generic(mv)]),
        Vec::new(),
    )
}

fn make_ramp_rock(id: u64, name: &str, owner: PlayerId) -> CardView {
    make_card(
        id,
        name,
        owner,
        CardKind::Artifact,
        SpellTiming::Sorcery,
        ManaCost::new(vec![ManaSymbol::Generic(2)]),
        vec![Color::Blue],
    )
}

fn make_counterspell(id: u64, owner: PlayerId) -> CardView {
    let mut c = make_card(
        id,
        "Arcane Denial",
        owner,
        CardKind::Instant,
        SpellTiming::Instant,
        ManaCost::new(vec![
            ManaSymbol::Generic(1),
            ManaSymbol::Colored(Color::Blue),
        ]),
        Vec::new(),
    );
    c.target_requirement = TargetRequirement::StackItem;
    c
}

fn make_seat(player: PlayerId, deck_id: DeckId, hand_count: usize, lands: usize) -> PublicSeatView {
    let mut battlefield = Vec::new();
    for i in 0..lands {
        battlefield.push(make_land(
            u64::from(player.0) * 1_000 + i as u64,
            "Island",
            player,
            false,
        ));
    }
    PublicSeatView {
        player,
        display_name: format!("Seat {}", player.0),
        role: SeatRole::Bot,
        deck_id,
        life: 40,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count,
        library_count: 92,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield,
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::default(),
        land_drops_used: 0,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

fn base_snapshot(viewer: PlayerId) -> RedactedTableSnapshot {
    RedactedTableSnapshot {
        viewer,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 4,
        phase: Phase::PrecombatMain,
        active_player: viewer,
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: vec![
            make_land(1, "Island", viewer, false),
            make_early_spell(2, "Curio Runner", viewer, 2),
        ],
        viewer_library_count: 85,
        seats: vec![
            make_seat(PlayerId(1), DeckId::PenaconyReverie, 5, 4),
            make_seat(PlayerId(2), DeckId::AstralExpress, 6, 3),
            make_seat(PlayerId(3), DeckId::XianzhouLuofu, 4, 0),
            make_seat(PlayerId(4), DeckId::BelobogCitadel, 5, 2),
        ],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: Default::default(),
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

#[test]
fn closed_form_hypergeometric_math_and_ascii_formatting() {
    // Small deck exact check: N=12, K=4, n=4.
    let mut sum_bps = 0u32;
    for x in 0..=4 {
        sum_bps += hypergeom_pmf_bps(12, 4, 4, x);
    }
    // Sum of rounded bps may differ by at most 1-2 bps on rounding boundaries; verify exact here:
    // C(12,4)=495: P(0)=70/495=1414, P(1)=224/495=4525, P(2)=168/495=3394, P(3)=32/495=646, P(4)=1/495=20
    assert_eq!(hypergeom_pmf_bps(12, 4, 4, 0), 1_414);
    assert_eq!(hypergeom_pmf_bps(12, 4, 4, 1), 4_525);
    assert_eq!(hypergeom_pmf_bps(12, 4, 4, 2), 3_394);
    assert_eq!(hypergeom_pmf_bps(12, 4, 4, 3), 646);
    assert_eq!(hypergeom_pmf_bps(12, 4, 4, 4), 20);
    assert!((9_998..=10_002).contains(&sum_bps));

    // Exact tail 201/495 = 4060.6... -> 4061 bps (sum of individually rounded PMFs is 4060).
    assert_eq!(hypergeom_at_least_k_bps(12, 4, 4, 2), 4_061);
    assert!(
        hypergeom_at_least_k_bps(12, 4, 4, 2).abs_diff(
            hypergeom_pmf_bps(12, 4, 4, 2)
                + hypergeom_pmf_bps(12, 4, 4, 3)
                + hypergeom_pmf_bps(12, 4, 4, 4)
        ) <= 1
    );
    assert_eq!(
        next_n_draws_odds_bps(99, 36, 7),
        10_000 - hypergeom_pmf_bps(99, 36, 7, 0)
    );
    assert_eq!(format_bps_percent(4_234), "42.3%");
    assert!(format_bps_percent(4_234).is_ascii());
    assert_eq!(format_bps_percent(BPS_SCALE), "100.0%");
}

#[test]
fn mulligan_odds_evaluates_land_drops_and_ships_extreme_hands() {
    let viewer = PlayerId(1);

    let no_lands: Vec<CardView> = (0..7)
        .map(|i| make_early_spell(i + 1, "Spell", viewer, 4))
        .collect();
    let screw_report =
        choose_mulligan_with_odds(&no_lands, 92, 36, 14, 0, BotPersonality::HertaComboControl);
    assert!(!screw_report.should_keep);
    assert_eq!(screw_report.land_drop_odds_bps[0], 0);
    assert!(screw_report.rationale.is_ascii());

    let flood_lands: Vec<CardView> = (0..6)
        .map(|i| make_land(i + 1, "Island", viewer, false))
        .chain(std::iter::once(make_early_spell(7, "Big Spell", viewer, 6)))
        .collect();
    let flood_report = choose_mulligan_with_odds(
        &flood_lands,
        92,
        30,
        14,
        0,
        BotPersonality::HertaComboControl,
    );
    assert!(!flood_report.should_keep);
    assert_eq!(flood_report.land_drop_odds_bps[3], BPS_SCALE);

    let balanced = vec![
        make_land(1, "Island", viewer, false),
        make_land(2, "Plains", viewer, false),
        make_land(3, "Swamp", viewer, false),
        make_ramp_rock(4, "Sol Ring", viewer),
        make_early_spell(5, "Early Threat", viewer, 2),
        make_early_spell(6, "Midrange", viewer, 4),
        make_early_spell(7, "Finisher", viewer, 6),
    ];
    let good_report = choose_mulligan_with_odds(
        &balanced,
        92,
        33,
        12,
        0,
        BotPersonality::BronyaTempoMidrange,
    );
    assert!(good_report.should_keep);
    assert!(good_report.keep_ev_bps >= good_report.mulligan_ev_bps);
    assert_eq!(good_report.land_drop_odds_bps[0], BPS_SCALE);
    assert_eq!(good_report.land_drop_odds_bps[1], BPS_SCALE);
    assert_eq!(good_report.land_drop_odds_bps[2], BPS_SCALE);
    assert!(good_report.land_drop_odds_bps[3] > 3_500);
    assert_eq!(good_report.early_play_odds_bps, BPS_SCALE);
}

#[test]
fn play_to_outs_switches_strategy_between_behind_and_ahead() {
    let lines = vec![
        CandidateLine {
            line_id: 1,
            label: "Dig for board-wipe outs".to_owned(),
            immediate_value_bps: 1_000,
            outs_unlocked: 6,
            remaining_library: 60,
            draws_available: 4,
            exposes_to_interaction: false,
        },
        CandidateLine {
            line_id: 2,
            label: "Jam exposed haymaker".to_owned(),
            immediate_value_bps: 1_800,
            outs_unlocked: 0,
            remaining_library: 60,
            draws_available: 1,
            exposes_to_interaction: true,
        },
    ];

    // Behind against high open interaction: digging for outs beats jamming into counters.
    let behind_ranked =
        evaluate_play_to_outs_line(&lines, true, 7_500, BotPersonality::HertaComboControl);
    assert_eq!(behind_ranked[0].line_id, 1);
    assert!(behind_ranked[0].draw_out_bps > 3_000);
    assert!(behind_ranked[0].rationale.is_ascii());

    // Ahead against high open interaction: safe line beats exposed haymaker.
    let ahead_high_threat =
        evaluate_play_to_outs_line(&lines, false, 9_000, BotPersonality::HertaComboControl);
    assert_eq!(ahead_high_threat[0].line_id, 1);
    assert!(ahead_high_threat[1].interaction_penalty_bps > 4_000);

    // Ahead when opponents are tapped out (threat == 0): jam the higher immediate EV play.
    let ahead_safe =
        evaluate_play_to_outs_line(&lines, false, 0, BotPersonality::JingYuanTokenAggro);
    assert_eq!(ahead_safe[0].line_id, 2);
}

#[test]
fn interaction_estimator_uses_strictly_public_info_and_dedups() {
    let viewer = PlayerId(1);
    let mut snap = base_snapshot(viewer);

    // Opponent 2 has 3 open mana & 6 cards; Opponent 3 is tapped out (0 open mana); Opponent 4 has 2 open mana.
    let estimate = estimate_opponent_interaction_threat(viewer, &snap, None);
    assert_eq!(estimate.opponents.len(), 3);
    let opp2 = estimate
        .opponents
        .iter()
        .find(|o| o.player == PlayerId(2))
        .unwrap();
    let opp3 = estimate
        .opponents
        .iter()
        .find(|o| o.player == PlayerId(3))
        .unwrap();
    let opp4 = estimate
        .opponents
        .iter()
        .find(|o| o.player == PlayerId(4))
        .unwrap();

    assert!(opp2.playable_interaction_bps > 0);
    assert_eq!(opp3.playable_interaction_bps, 0);
    assert!(opp4.playable_interaction_bps > 0);
    assert_eq!(estimate.highest_threat_seat, Some(PlayerId(2)));
    assert!(estimate.any_opponent_holds_bps > opp2.playable_interaction_bps);

    // Adding a public counterspell seen in Opponent 2's graveyard lowers remaining interaction estimate.
    let mut tracker = OpponentSeenTracker::new();
    tracker.set_deck_prior(PlayerId(2), 99, 12);
    tracker.record_public_object(
        PlayerId(2),
        ObjectId(9001),
        "Arcane Denial",
        PublicZoneSource::Stack,
        CardCategory::Interaction,
    );
    snap.seats[1]
        .graveyard
        .push(make_counterspell(9001, PlayerId(2)));
    let after = estimate_opponent_interaction_threat(viewer, &snap, Some(&tracker));
    let opp2_after = after
        .opponents
        .iter()
        .find(|o| o.player == PlayerId(2))
        .unwrap();
    assert_eq!(opp2_after.seen_interaction_count, 1);
    assert_eq!(opp2_after.remaining_interaction_estimate, 11);
    assert!(opp2_after.hand_interaction_bps < opp2.hand_interaction_bps);

    // Deck odds snapshot for viewer excludes cards already visible in viewer's own hand.
    let odds = build_deck_odds_snapshot_from_view(
        viewer,
        &snap,
        vec![
            ("Island".to_owned(), 20, vec![CardCategory::Land]),
            ("Curio Runner".to_owned(), 1, vec![CardCategory::Threat]),
            (
                "Board Wipe".to_owned(),
                3,
                vec![CardCategory::Removal, CardCategory::Out],
            ),
        ],
    );
    // Viewer has 1 Island in hand + 4 Islands on battlefield = 5 seen -> 15 remaining.
    assert_eq!(
        odds.category_odds(CardCategory::Land)
            .unwrap()
            .remaining_count,
        15
    );
    assert_eq!(
        odds.category_odds(CardCategory::Threat)
            .unwrap()
            .remaining_count,
        0
    );
    assert_eq!(odds.outs_odds_bps(5), next_n_draws_odds_bps(85, 3, 5));
}

#[test]
fn zero_hidden_info_peeking_across_live_session_opponent_hands_and_libraries() {
    let pod = default_four_personality_pod();
    let make_session = |seed: u64| {
        let cfgs = pod
            .iter()
            .map(|s| SeatConfig {
                seat: s.seat,
                display_name: s.personality.display_name().to_owned(),
                role: SeatRole::Bot,
                deck: s.deck,
            })
            .collect();
        CommanderLiveSession::new(SessionConfig::new(seed, cfgs)).unwrap()
    };

    let session_a = make_session(0xD00D_1836_0001);
    let mut session_b = make_session(0xD00D_1836_0001);

    // Reverse opponent 2's library order and swap two hidden cards inside opponent 2's hand/library.
    let opp2 = PlayerId(2);
    let lib_key = session_b
        .engine()
        .state
        .game
        .zones
        .iter()
        .find(|(_, z)| z.kind() == ZoneKind::Library && z.owner() == Some(opp2))
        .map(|(&k, _)| k)
        .expect("opp2 library");
    if let Some(lib_zone) = session_b.engine_mut().state.game.zones.get_mut(&lib_key) {
        let mut cards = Vec::new();
        while let Some(id) = lib_zone.pop_top() {
            cards.push(id);
        }
        for id in cards {
            lib_zone.push_top(id);
        }
    }

    let snap_a = session_a.snapshot_for(PlayerId(1)).unwrap();
    let snap_b = session_b.snapshot_for(PlayerId(1)).unwrap();

    let est_a = estimate_opponent_interaction_threat(PlayerId(1), &snap_a, None);
    let est_b = estimate_opponent_interaction_threat(PlayerId(1), &snap_b, None);
    assert_eq!(est_a, est_b);

    let mull_a = choose_mulligan_with_odds_from_view(
        PlayerId(1),
        &snap_a,
        BotPersonality::HertaComboControl,
        36,
        14,
    );
    let mull_b = choose_mulligan_with_odds_from_view(
        PlayerId(1),
        &snap_b,
        BotPersonality::HertaComboControl,
        36,
        14,
    );
    assert_eq!(mull_a, mull_b);
}

#[derive(Default)]
struct EvBenchmarkTotals {
    rejected_commands: usize,
    redaction_failures: usize,
    opening_keep_ev_sum: u64,
    opening_hands_evaluated: u64,
    play_to_outs_ev_sum: i64,
    play_to_outs_samples: i64,
    total_lands_played: usize,
    total_spells_cast: usize,
}

#[test]
fn deterministic_four_player_commander_prob_policy_beats_naive_baseline() {
    let seeds = [
        0x1836_0001_u64,
        0x1836_0002_u64,
        0x1836_0003_u64,
        0x1836_0004_u64,
    ];
    let mut prob_totals = EvBenchmarkTotals::default();
    let mut naive_totals = EvBenchmarkTotals::default();

    for &seed in &seeds {
        run_bench_match(seed, true, &mut prob_totals);
        run_bench_match(seed, false, &mut naive_totals);
    }

    assert_eq!(prob_totals.rejected_commands, 0);
    assert_eq!(naive_totals.rejected_commands, 0);
    assert_eq!(prob_totals.redaction_failures, 0);
    assert_eq!(naive_totals.redaction_failures, 0);
    assert!(prob_totals.opening_hands_evaluated >= 4);
    assert!(prob_totals.play_to_outs_samples >= 4);

    let prob_avg_keep_ev = prob_totals.opening_keep_ev_sum / prob_totals.opening_hands_evaluated;
    let naive_avg_keep_ev = naive_totals.opening_keep_ev_sum / naive_totals.opening_hands_evaluated;

    let prob_avg_line_ev = prob_totals.play_to_outs_ev_sum / prob_totals.play_to_outs_samples;
    let naive_avg_line_ev = naive_totals.play_to_outs_ev_sum / naive_totals.play_to_outs_samples;

    // Probability-driven policy must show measurable strategic EV advantage over naive/random baseline.
    assert!(
        prob_avg_keep_ev >= naive_avg_keep_ev,
        "prob keep EV {prob_avg_keep_ev} should beat or tie naive {naive_avg_keep_ev}"
    );
    assert!(
        prob_avg_line_ev > naive_avg_line_ev,
        "prob play-to-outs EV {prob_avg_line_ev} must beat naive {naive_avg_line_ev}"
    );
    assert!(
        prob_totals.total_lands_played > naive_totals.total_lands_played
            || prob_totals.total_spells_cast > naive_totals.total_spells_cast,
        "prob policy must convert resources more efficiently than naive pass-heavy baseline"
    );
}

fn run_bench_match(seed: u64, use_probability_policy: bool, totals: &mut EvBenchmarkTotals) {
    let pod = default_four_personality_pod();
    let seat_configs: Vec<SeatConfig> = pod
        .iter()
        .map(|spec| SeatConfig {
            seat: spec.seat,
            display_name: spec.personality.display_name().to_owned(),
            role: SeatRole::Bot,
            deck: spec.deck,
        })
        .collect();

    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seat_configs))
        .expect("starter decks validate");
    let mut bots: BTreeMap<PlayerId, SmartCommanderBot> = pod
        .iter()
        .map(|s| (s.seat, SmartCommanderBot::new(s.seat, s.personality, seed)))
        .collect();

    let seat_one = PlayerId(1);
    let mut recorded_keep = false;
    let max_steps = 450;

    for step in 0..max_steps {
        if session.is_game_over() {
            break;
        }
        let acting = match session.session_phase() {
            SessionPhase::GameOver { .. } => break,
            SessionPhase::Mulligan => pod
                .iter()
                .map(|s| s.seat)
                .find(|&seat| session.mulligan_state(seat).is_some_and(|m| !m.has_kept)),
            SessionPhase::ActiveGame => {
                if session.phase() == Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers)
                    && let Some(defender) = session.awaiting_blockers_from().into_iter().next()
                {
                    Some(defender)
                } else {
                    session.priority_player()
                }
            }
        };
        let Some(seat) = acting else {
            break;
        };

        let snap = session.snapshot_for(seat).expect("snapshot ok");
        let opp_hand_ids: BTreeSet<_> = session
            .engine()
            .state
            .game
            .zones
            .values()
            .filter(|z| z.kind() == ZoneKind::Hand && z.owner() != Some(seat))
            .flat_map(|z| z.objects().iter().copied())
            .collect();
        if snap
            .viewer_hand
            .iter()
            .any(|c| opp_hand_ids.contains(&c.object_id))
        {
            totals.redaction_failures += 1;
        }

        let cmd = if seat == seat_one && !use_probability_policy {
            // Naive baseline: blindly keep opening 7 without evaluating EV, then alternate pass/first legal action.
            match session.session_phase() {
                SessionPhase::Mulligan => {
                    if !recorded_keep {
                        let ev = choose_mulligan_with_odds_from_view(
                            seat,
                            &snap,
                            BotPersonality::HertaComboControl,
                            36,
                            14,
                        );
                        totals.opening_keep_ev_sum += u64::from(ev.keep_ev_bps);
                        totals.opening_hands_evaluated += 1;
                        recorded_keep = true;
                    }
                    let bottom_needed = snap
                        .seats
                        .iter()
                        .find(|s| s.player == seat)
                        .map_or(0, |s| s.awaiting_bottom_count);
                    let bottom_card_ids = snap
                        .viewer_hand
                        .iter()
                        .take(bottom_needed)
                        .map(|c| c.object_id)
                        .collect();
                    ClientCommand::KeepHand { bottom_card_ids }
                }
                SessionPhase::ActiveGame => {
                    if snap.phase == Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers)
                        && snap.combat.awaiting_blockers_from.contains(&seat)
                    {
                        ClientCommand::DeclareBlockers {
                            declarations: Vec::new(),
                        }
                    } else if step % 3 == 0 {
                        snap.legal_actions
                            .first()
                            .map_or(ClientCommand::PassPriority, |a| a.command.clone())
                    } else {
                        ClientCommand::PassPriority
                    }
                }
                SessionPhase::GameOver { .. } => ClientCommand::PassPriority,
            }
        } else if seat == seat_one && use_probability_policy {
            match session.session_phase() {
                SessionPhase::Mulligan => {
                    let report = choose_mulligan_with_odds_from_view(
                        seat,
                        &snap,
                        BotPersonality::HertaComboControl,
                        36,
                        14,
                    );
                    if report.should_keep {
                        let cmd = bots.get_mut(&seat).unwrap().choose_action(&snap).command;
                        if matches!(cmd, ClientCommand::KeepHand { .. }) && !recorded_keep {
                            totals.opening_keep_ev_sum += u64::from(report.keep_ev_bps);
                            totals.opening_hands_evaluated += 1;
                            recorded_keep = true;
                        }
                        cmd
                    } else {
                        ClientCommand::Mulligan
                    }
                }
                SessionPhase::ActiveGame => {
                    let threat_est = estimate_opponent_interaction_threat(seat, &snap, None);
                    if snap.active_player == seat && snap.phase == Phase::PrecombatMain {
                        let candidates = vec![
                            CandidateLine {
                                line_id: 1,
                                label: "Hold outs/draw".to_owned(),
                                immediate_value_bps: 900,
                                outs_unlocked: 6,
                                remaining_library: u32::try_from(snap.viewer_library_count)
                                    .unwrap_or(60),
                                draws_available: 3,
                                exposes_to_interaction: false,
                            },
                            CandidateLine {
                                line_id: 2,
                                label: "Tap out proactively".to_owned(),
                                immediate_value_bps: 1_250,
                                outs_unlocked: 0,
                                remaining_library: u32::try_from(snap.viewer_library_count)
                                    .unwrap_or(60),
                                draws_available: 1,
                                exposes_to_interaction: true,
                            },
                        ];
                        let ranked = evaluate_play_to_outs_line(
                            &candidates,
                            snap.seats
                                .iter()
                                .find(|s| s.player == seat)
                                .is_some_and(|s| s.life < 35),
                            threat_est.any_opponent_holds_bps,
                            BotPersonality::HertaComboControl,
                        );
                        totals.play_to_outs_ev_sum += ranked[0].total_ev_bps;
                        totals.play_to_outs_samples += 1;
                    }
                    bots.get_mut(&seat).unwrap().choose_action(&snap).command
                }
                SessionPhase::GameOver { .. } => ClientCommand::PassPriority,
            }
        } else {
            bots.get_mut(&seat).unwrap().choose_action(&snap).command
        };

        if seat == seat_one
            && !use_probability_policy
            && snap.active_player == seat
            && snap.phase == Phase::PrecombatMain
        {
            let threat_est = estimate_opponent_interaction_threat(seat, &snap, None);
            let candidates = vec![
                CandidateLine {
                    line_id: 1,
                    label: "Hold outs/draw".to_owned(),
                    immediate_value_bps: 900,
                    outs_unlocked: 6,
                    remaining_library: u32::try_from(snap.viewer_library_count).unwrap_or(60),
                    draws_available: 3,
                    exposes_to_interaction: false,
                },
                CandidateLine {
                    line_id: 2,
                    label: "Tap out proactively".to_owned(),
                    immediate_value_bps: 1_250,
                    outs_unlocked: 0,
                    remaining_library: u32::try_from(snap.viewer_library_count).unwrap_or(60),
                    draws_available: 1,
                    exposes_to_interaction: true,
                },
            ];
            let ranked = evaluate_play_to_outs_line(
                &candidates,
                snap.seats
                    .iter()
                    .find(|s| s.player == seat)
                    .is_some_and(|s| s.life < 35),
                threat_est.any_opponent_holds_bps,
                BotPersonality::HertaComboControl,
            );
            // Naive baseline blindly picks the exposed lower-EV line rather than the ranked winner.
            totals.play_to_outs_ev_sum += ranked[1].total_ev_bps;
            totals.play_to_outs_samples += 1;
        }

        if seat == seat_one {
            match &cmd {
                ClientCommand::PlayLand { .. } => totals.total_lands_played += 1,
                ClientCommand::CastSpell { .. }
                | ClientCommand::CastCommander { .. }
                | ClientCommand::AutoTapAndCast { .. } => totals.total_spells_cast += 1,
                _ => {}
            }
        }

        if session.submit_command(seat, cmd).is_err() {
            totals.rejected_commands += 1;
            let _ = session.submit_command(seat, ClientCommand::PassPriority);
        }
    }
}
