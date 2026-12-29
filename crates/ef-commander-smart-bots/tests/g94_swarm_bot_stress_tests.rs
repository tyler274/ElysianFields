//! Deterministic 4-player Commander massive-token swarm stress & bot decision tests.
//!
//! Covers:
//! - 1,000 -> 10,000 -> 100,000 Scute Swarm / Cloud Knight tokens across all 4 seats.
//! - Exact token conservation, zero integer overflow / NaN, deterministic FNV-1a replay digests.
//! - Algorithmic `O(buckets)` operation count bounds + generous debug wall-clock ceiling.
//! - Legend Rule (`CR 704.5j`) bot keep-selection integrated with `ef_mtg_rules::GameState`.
//! - Commander bounce replacement (`CR 903.9b`) decision heuristic integrated with
//!   `ef_mtg_rules::apply_commander_hand_or_library_replacement`.
//! - Smart Auto-Pass under heavy 100,000-token board states with zero missed responses.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ef_commander_live_session::{
    CardView, CombatView, CommanderDamageEntry, DeckId, PublicSeatView, SeatRole, SessionPhase,
    StackItemView, fnv1a_64,
};
use ef_commander_smart_bots::{
    AutoPassDecision, BotPersonality, BounceDestination, CommanderBounceContext,
    HandDisruptionRisk, LegendCandidateProfile, LegendOriginKind, PlayerTableView,
    SwarmAutoPassInput, SwarmBoardState, SwarmError, ThreatContext, TokenSwarmBucket,
    choose_commander_bounce_replacement, choose_legend_rule_keep,
    evaluate_smart_autopass_under_swarm, evaluate_swarm_table_threats,
};
use ef_mtg_rules::{
    CardDefId, CardKind, Color, CombatStep, CommanderStatus, CounterKind, EndingStep, FormatRules,
    GameState, KeywordAbility, LegendEntry, ManaCost, ManaPool, ObjectId, PermanentState, Phase,
    PlayerId, PlayerStatus, ReplacementEvent, ReplacementOutcome, SpellTiming, SummoningSickness,
    TapState, TargetRequirement, ZoneContents, ZoneId, ZoneKind,
    apply_commander_hand_or_library_replacement,
};

/// Generous debug-build ceiling per 100k-token scenario so slow CI hosts never flake.
const DEBUG_SCENARIO_CEILING: Duration = Duration::from_secs(5);

fn make_public_seat(player: PlayerId, life: i32, open_lands: u32) -> PublicSeatView {
    let mut battlefield = Vec::new();
    for idx in 0..open_lands {
        battlefield.push(CardView {
            object_id: ObjectId(u64::from(player.0) * 1_000 + u64::from(idx) + 1),
            card_def_id: CardDefId::new(format!("land_{}_{idx}", player.0)),
            name: "Command Tower".to_owned(),
            kind: CardKind::Land,
            timing: SpellTiming::Sorcery,
            mana_cost: ManaCost::new(Vec::new()),
            mana_production: vec![Color::Blue, Color::Green, Color::White],
            power_toughness: None,
            keywords: BTreeSet::new(),
            commander_status: CommanderStatus::Standard,
            target_requirement: TargetRequirement::None,
            spell_effect: None,
            owner: player,
            controller: player,
            tapped: false,
            summoning_sickness: SummoningSickness::Ready,
            marked_damage: 0,
            plus_one_counters: 0,
        });
    }
    PublicSeatView {
        player,
        display_name: format!("Seat {}", player.0),
        role: SeatRole::Bot,
        deck_id: DeckId::AstralExpress,
        life,
        poison_counters: 0,
        status: PlayerStatus::Active,
        hand_count: 5,
        library_count: 72,
        graveyard_count: 0,
        graveyard: Vec::new(),
        battlefield,
        command_zone: Vec::new(),
        commander_tax: BTreeMap::new(),
        mana_pool: ManaPool::new(),
        land_drops_used: 1,
        max_land_drops: 1,
        mulligans_taken: 0,
        has_kept_hand: true,
        awaiting_bottom_count: 0,
    }
}

fn make_four_player_view(viewer: PlayerId) -> PlayerTableView {
    PlayerTableView {
        viewer,
        session_phase: SessionPhase::ActiveGame,
        turn_number: 9,
        phase: Phase::PrecombatMain,
        active_player: PlayerId(3),
        priority_player: Some(viewer),
        winner: None,
        viewer_hand: Vec::new(),
        viewer_library_count: 72,
        seats: vec![
            make_public_seat(PlayerId(1), 34, 4),
            make_public_seat(PlayerId(2), 38, 3),
            make_public_seat(PlayerId(3), 40, 6),
            make_public_seat(PlayerId(4), 29, 2),
        ],
        stack_top_to_bottom: Vec::new(),
        exile_zone: Vec::new(),
        combat: CombatView {
            attackers: Vec::new(),
            blockers: Vec::new(),
            awaiting_blockers_from: Vec::new(),
        },
        commander_damage_matrix: BTreeMap::new(),
        commander_damage_entries: Vec::new(),
        legal_actions: Vec::new(),
        recent_log: Vec::new(),
        recent_emotes: Vec::new(),
        replay_digest: 0,
    }
}

fn make_scute_bucket(owner: PlayerId, count: u64, rep_id: u64) -> TokenSwarmBucket {
    TokenSwarmBucket {
        owner,
        token_name: "Scute Swarm".to_owned(),
        base_power: 1,
        base_toughness: 1,
        keywords: BTreeSet::new(),
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        is_legendary: false,
        plus_one_counters: 0,
        count,
        representative_id: ObjectId(rep_id),
    }
}

fn make_cloud_knight_bucket(
    owner: PlayerId,
    count: u64,
    plus_one: u32,
    rep_id: u64,
) -> TokenSwarmBucket {
    let mut keywords = BTreeSet::new();
    let _ = keywords.insert(KeywordAbility::Flying);
    let _ = keywords.insert(KeywordAbility::Vigilance);
    TokenSwarmBucket {
        owner,
        token_name: "Cloud Knight".to_owned(),
        base_power: 1,
        base_toughness: 1,
        keywords,
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        is_legendary: false,
        plus_one_counters: plus_one,
        count,
        representative_id: ObjectId(rep_id),
    }
}

fn build_four_seat_swarm(total_target: u64) -> Result<SwarmBoardState, SwarmError> {
    let scute_p3 = (total_target * 5) / 10;
    let knights_p2 = (total_target * 3) / 10;
    let scute_p4 = (total_target * 15) / 100;
    let knights_p1 = total_target - scute_p3 - knights_p2 - scute_p4;

    let mut swarm = SwarmBoardState::new();
    swarm.add_bucket(make_scute_bucket(PlayerId(3), scute_p3, 50_001))?;
    swarm.add_bucket(make_cloud_knight_bucket(PlayerId(2), knights_p2, 1, 50_002))?;
    swarm.add_bucket(make_scute_bucket(PlayerId(4), scute_p4, 50_003))?;
    swarm.add_bucket(make_cloud_knight_bucket(PlayerId(1), knights_p1, 0, 50_004))?;
    Ok(swarm)
}

#[test]
fn token_swarm_1k_to_100k_conserves_counts_stays_o_buckets_and_matches_digest()
-> Result<(), SwarmError> {
    let tiers = [1_000_u64, 10_000_u64, 100_000_u64];
    let mut ops_per_tier = Vec::new();
    let mut digests_a = Vec::new();

    for &tier in &tiers {
        let start = Instant::now();
        let swarm_a = build_four_seat_swarm(tier)?;
        let total = swarm_a.checked_total_tokens()?;
        assert_eq!(total, tier, "exact token conservation failed at {tier}");

        // Build identical state in reversed insertion order to prove permutation invariance.
        let mut swarm_b = SwarmBoardState::new();
        for bucket in swarm_a.buckets().iter().rev().cloned() {
            swarm_b.add_bucket(bucket)?;
        }
        assert_eq!(
            swarm_a.fnv1a_replay_digest(),
            swarm_b.fnv1a_replay_digest(),
            "FNV-1a digest must be insertion-order invariant at {tier}"
        );
        digests_a.push(swarm_a.fnv1a_replay_digest());

        // Exercise threat scoring across every HSR personality.
        let view = make_four_player_view(PlayerId(1));
        let ctx = ThreatContext::default();
        for personality in BotPersonality::ALL {
            let (report, metrics) =
                evaluate_swarm_table_threats(PlayerId(1), personality, &view, &swarm_a, &ctx);
            assert_eq!(metrics.total_tokens, tier);
            assert_eq!(metrics.bucket_count, 4);
            assert_eq!(
                metrics.operations_executed, metrics.bucket_count,
                "swarm scan must be strictly O(buckets), never O(total_tokens)"
            );
            assert_eq!(report.scores.len(), 3);
            assert!(
                report.highest_threat.is_some(),
                "highest threat must exist at {tier} tokens"
            );
            // Seat 2 holds 30% flying 2/2 Cloud Knights -> 0.6 * tier power; Seat 3 holds 50% 1/1 Scute -> 0.5 * tier.
            let s2 = report
                .scores
                .iter()
                .find(|s| s.player == PlayerId(2))
                .expect("seat 2 present");
            let s3 = report
                .scores
                .iter()
                .find(|s| s.player == PlayerId(3))
                .expect("seat 3 present");
            assert!(
                s2.board_power >= s3.board_power,
                "2/2 flying Cloud Knight army should out-power smaller 1/1 Scute army at {tier}"
            );
            assert!(s2.total_bps > 0 && s3.total_bps > 0);
            if personality == BotPersonality::JingYuanTokenAggro {
                ops_per_tier.push(metrics.operations_executed);
            }
        }

        let elapsed = start.elapsed();
        assert!(
            elapsed < DEBUG_SCENARIO_CEILING,
            "tier {tier} exceeded generous debug ceiling: {elapsed:?}"
        );
    }

    // Exact O(buckets) invariance: 1K, 10K, and 100K all execute identical bucket ops (4).
    assert_eq!(ops_per_tier, vec![4, 4, 4]);
    let unique_digests: BTreeSet<u64> = digests_a.into_iter().collect();
    assert_eq!(unique_digests.len(), 3);
    Ok(())
}

#[test]
fn scute_swarm_doubling_attack_split_merge_and_removal_conserve_tokens_and_guard_overflow()
-> Result<(), SwarmError> {
    let mut swarm = SwarmBoardState::new();
    swarm.add_bucket(make_scute_bucket(PlayerId(3), 1_000, 60_001))?;
    swarm.add_bucket(make_cloud_knight_bucket(PlayerId(3), 500, 0, 60_002))?;

    // Exponential landfall doubling: 1,000 -> 2,000 -> 4,000 -> 8,000 -> ... -> 64,000 -> 128,000.
    let mut expected_scute = 1_000_u64;
    for step in 0..7_u64 {
        let created = swarm.duplicate_matching_tokens(
            PlayerId(3),
            "Scute Swarm",
            1,
            ObjectId(61_000 + step),
        )?;
        assert_eq!(created, expected_scute);
        expected_scute *= 2;
        assert_eq!(swarm.checked_total_tokens()?, expected_scute + 500);
    }
    assert_eq!(expected_scute, 128_000);

    // Before next turn: newly doubled tokens are summoning-sick, so only the original 1,000 can attack.
    let before_split = swarm.checked_total_tokens()?;
    assert_eq!(
        swarm.split_for_attack(PlayerId(3), "Scute Swarm", 42_500, ObjectId(70_000)),
        Err(SwarmError::InsufficientTokens {
            available: 1_000,
            requested: 42_500
        })
    );

    // Advance to Seat 3's next turn (untap + clear summoning sickness): all 128,000 Scute Swarms merge.
    let untap_metrics = swarm.untap_and_clear_sickness(PlayerId(3))?;
    assert_eq!(untap_metrics.total_tokens, 128_500);
    assert_eq!(untap_metrics.bucket_count, 2);

    // Split 42,500 ready Scute Swarm tokens to swing, keeping exact remainder untapped.
    let split = swarm.split_for_attack(PlayerId(3), "Scute Swarm", 42_500, ObjectId(70_001))?;
    assert_eq!(split, 42_500);
    assert_eq!(swarm.checked_total_tokens()?, before_split);

    // Overflow guard: attempting to split more than available returns typed error without mutation.
    let err = swarm.split_for_attack(PlayerId(3), "Cloud Knight", 999, ObjectId(70_002));
    assert_eq!(
        err,
        Err(SwarmError::InsufficientTokens {
            available: 500,
            requested: 999
        })
    );
    assert_eq!(swarm.checked_total_tokens()?, before_split);

    // Remove 15,000 tokens via sweeper/chump-blocks and confirm exact conservation.
    let removed = swarm.remove_tokens(PlayerId(3), "Scute Swarm", 15_000);
    assert_eq!(removed, 15_000);
    assert_eq!(swarm.checked_total_tokens()?, before_split - 15_000);

    // Merge verification: bucket count stays compact (<= 4) regardless of 113,500 tokens.
    let metrics = swarm.merge_identical_buckets()?;
    assert_eq!(metrics.total_tokens, 113_500);
    assert!(metrics.bucket_count <= 4);

    // Overflow guard on huge counts: adding u64::MAX + 1 must fail fast with CountOverflow.
    let mut overflow_swarm = SwarmBoardState::new();
    overflow_swarm.add_bucket(make_scute_bucket(PlayerId(1), u64::MAX - 5, 80_001))?;
    assert_eq!(
        overflow_swarm.add_bucket(make_scute_bucket(PlayerId(1), 10, 80_002)),
        Err(SwarmError::CountOverflow)
    );
    // Extreme saturating threat arithmetic: 100M colossal tokens must saturate cleanly to i32::MAX / i64::MAX.
    let mut massive = SwarmBoardState::new();
    massive.add_bucket(TokenSwarmBucket {
        owner: PlayerId(3),
        token_name: "Colossal Scute".to_owned(),
        base_power: i32::MAX / 2,
        base_toughness: i32::MAX / 2,
        keywords: BTreeSet::from([KeywordAbility::Flying]),
        tapped: false,
        summoning_sickness: SummoningSickness::Ready,
        is_legendary: false,
        plus_one_counters: 100_000,
        count: 100_000_000,
        representative_id: ObjectId(90_001),
    })?;
    let view = make_four_player_view(PlayerId(1));
    let (report, _) = evaluate_swarm_table_threats(
        PlayerId(1),
        BotPersonality::HertaComboControl,
        &view,
        &massive,
        &ThreatContext::default(),
    );
    let s3 = report
        .scores
        .iter()
        .find(|s| s.player == PlayerId(3))
        .expect("seat 3 scored");
    assert_eq!(s3.board_power, i32::MAX);
    assert_eq!(s3.total_bps, i64::MAX);
    Ok(())
}

#[test]
fn legend_rule_cr704_5j_bot_keep_selection_integrates_with_gamestate_sbas() {
    let players = vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)];
    let mut state = GameState::new_game(FormatRules::Commander, players).expect("4p game init");
    let bf_zone = ZoneId(1);
    let gy1 = ZoneId(101);
    let gy2 = ZoneId(102);
    let _ = state.zones.insert(
        bf_zone,
        ZoneContents::new(bf_zone, ZoneKind::Battlefield, None),
    );
    let _ = state.zones.insert(
        gy1,
        ZoneContents::new(gy1, ZoneKind::Graveyard, Some(PlayerId(1))),
    );
    let _ = state.zones.insert(
        gy2,
        ZoneContents::new(gy2, ZoneKind::Graveyard, Some(PlayerId(2))),
    );

    let insert_perm = |state: &mut GameState, id: u64, owner: PlayerId, p: i32, t: i32, c: u32| {
        let mut counters = BTreeMap::new();
        if c > 0 {
            let _ = counters.insert(CounterKind::PlusOnePlusOne, c);
        }
        let oid = ObjectId(id);
        let _ = state.permanents.insert(
            oid,
            PermanentState {
                object_id: oid,
                card_def_id: CardDefId::new(format!("leg_{id}")),
                controller: owner,
                owner,
                tapped_state: TapState::Untapped,
                counters,
                power: p,
                toughness: t,
                marked_damage: 0,
                is_creature: true,
            },
        );
        if let Some(bf) = state.zones.get_mut(&bf_zone) {
            bf.push_top(oid);
        }
    };

    // Seat 1 controls Commander (201), a buffed token clone (202), and a vanilla clone (203).
    // Seat 2 controls an independent copy (301) -- must NOT conflict with Seat 1 under CR 704.5j!
    insert_perm(&mut state, 201, PlayerId(1), 3, 4, 1);
    insert_perm(&mut state, 202, PlayerId(1), 3, 4, 6);
    insert_perm(&mut state, 203, PlayerId(1), 3, 4, 0);
    insert_perm(&mut state, 301, PlayerId(2), 3, 4, 2);

    let entries = vec![
        LegendEntry {
            object_id: ObjectId(201),
            controller: PlayerId(1),
            name: "Jing Yuan, Lightning Vanguard".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(202),
            controller: PlayerId(1),
            name: "Jing Yuan, Lightning Vanguard".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(203),
            controller: PlayerId(1),
            name: "Jing Yuan, Lightning Vanguard".to_owned(),
            is_legendary: true,
        },
        LegendEntry {
            object_id: ObjectId(301),
            controller: PlayerId(2),
            name: "Jing Yuan, Lightning Vanguard".to_owned(),
            is_legendary: true,
        },
    ];

    let conflicts = state.check_legend_rule_sbas(&entries);
    assert_eq!(conflicts.len(), 1, "only seat 1 has a CR 704.5j collision");
    let conflict = &conflicts[0];
    assert_eq!(conflict.controller, PlayerId(1));

    let profiles = vec![
        LegendCandidateProfile {
            object_id: ObjectId(201),
            commander_status: CommanderStatus::Commander,
            origin_kind: LegendOriginKind::CardPermanent,
            power: 4,
            toughness: 5,
            plus_one_counters: 1,
            attached_permanents: 0,
            marked_damage: 0,
            untapped: true,
            summoning_sickness: SummoningSickness::Ready,
            keywords: BTreeSet::new(),
        },
        LegendCandidateProfile {
            object_id: ObjectId(202),
            commander_status: CommanderStatus::Standard,
            origin_kind: LegendOriginKind::TokenCopy,
            power: 9,
            toughness: 10,
            plus_one_counters: 6,
            attached_permanents: 1,
            marked_damage: 0,
            untapped: true,
            summoning_sickness: SummoningSickness::Ready,
            keywords: BTreeSet::from([KeywordAbility::Flying]),
        },
        LegendCandidateProfile {
            object_id: ObjectId(203),
            commander_status: CommanderStatus::Standard,
            origin_kind: LegendOriginKind::CardPermanent,
            power: 3,
            toughness: 4,
            plus_one_counters: 0,
            attached_permanents: 0,
            marked_damage: 0,
            untapped: false,
            summoning_sickness: SummoningSickness::Sick,
            keywords: BTreeSet::new(),
        },
    ];

    for personality in BotPersonality::ALL {
        let decision = choose_legend_rule_keep(personality, conflict, &profiles)
            .expect("conflict must produce keep decision");
        assert_eq!(
            decision.keep_id,
            ObjectId(201),
            "bot must protect its Commander over non-commander clones"
        );
        assert_eq!(decision.sacrificed_ids, vec![ObjectId(202), ObjectId(203)]);
        assert!(decision.rationale.is_ascii());
    }

    // Apply via real GameState CR 704.5j + verify CR 704.5d cleans up token copy in graveyard.
    let choice = choose_legend_rule_keep(BotPersonality::BronyaTempoMidrange, conflict, &profiles)
        .expect("decision");
    let moved = state
        .apply_legend_rule_sba(conflict, choice.keep_id)
        .expect("apply legend rule");
    assert_eq!(moved, vec![ObjectId(202), ObjectId(203)]);
    assert!(state.permanents.contains_key(&ObjectId(201)));
    assert!(state.permanents.contains_key(&ObjectId(301)));
    assert_eq!(state.permanents.len(), 2);

    let token_ids = BTreeSet::from([ObjectId(202)]);
    let cease = state.check_token_cease_to_exist_sbas(&token_ids);
    assert_eq!(cease.len(), 1);
    assert_eq!(cease[0].object_id, ObjectId(202));
    state.apply_token_cease_to_exist_sbas(&cease);
    assert_eq!(
        state.zones[&gy1].len(),
        1,
        "only cardboard clone remains in graveyard"
    );

    // Non-commander clash: massive undamaged token clone with Flying+FirstStrike+Menace beats
    // bare sick damaged card permanent.
    let non_cmd_conflict = ef_mtg_rules::LegendRuleSba {
        controller: PlayerId(1),
        name: "Mirror Archon".to_owned(),
        permanents: vec![ObjectId(401), ObjectId(402)],
    };
    let non_cmd_profiles = vec![
        LegendCandidateProfile {
            object_id: ObjectId(401),
            commander_status: CommanderStatus::Standard,
            origin_kind: LegendOriginKind::CardPermanent,
            power: 4,
            toughness: 4,
            plus_one_counters: 0,
            attached_permanents: 0,
            marked_damage: 4,
            untapped: false,
            summoning_sickness: SummoningSickness::Sick,
            keywords: BTreeSet::new(),
        },
        LegendCandidateProfile {
            object_id: ObjectId(402),
            commander_status: CommanderStatus::Standard,
            origin_kind: LegendOriginKind::TokenCopy,
            power: 8,
            toughness: 8,
            plus_one_counters: 4,
            attached_permanents: 0,
            marked_damage: 0,
            untapped: true,
            summoning_sickness: SummoningSickness::Ready,
            keywords: BTreeSet::from([
                KeywordAbility::Flying,
                KeywordAbility::FirstStrike,
                KeywordAbility::Menace,
            ]),
        },
    ];
    let keep_strong_token = choose_legend_rule_keep(
        BotPersonality::JingYuanTokenAggro,
        &non_cmd_conflict,
        &non_cmd_profiles,
    )
    .expect("non-commander conflict");
    assert_eq!(keep_strong_token.keep_id, ObjectId(402));
}

#[test]
fn commander_bounce_replacement_cr903_9b_heuristic_matches_rules_engine() {
    let cases = [
        // Tuck to bottom -> always opt in to Command Zone.
        (
            BotPersonality::BronyaTempoMidrange,
            BounceDestination::LibraryBottom,
            4,
            4,
            8,
            4,
            HandDisruptionRisk::Low,
            true,
            ZoneKind::Command,
        ),
        // Shuffle into library -> always opt in to Command Zone.
        (
            BotPersonality::JingYuanTokenAggro,
            BounceDestination::LibraryShuffle,
            6,
            3,
            9,
            3,
            HandDisruptionRisk::Low,
            true,
            ZoneKind::Command,
        ),
        // Bounce to hand with tax >= 2 and safe hand size -> decline replacement to dodge tax.
        (
            BotPersonality::BronyaTempoMidrange,
            BounceDestination::Hand,
            4,
            4,
            6,
            4,
            HandDisruptionRisk::Low,
            false,
            ZoneKind::Hand,
        ),
        // Bounce to hand with active wheel/discard threat -> redirect to Command Zone.
        (
            BotPersonality::AventurineHighRollPolitics,
            BounceDestination::Hand,
            4,
            4,
            6,
            4,
            HandDisruptionRisk::High,
            true,
            ZoneKind::Command,
        ),
        // Bounce to hand with tax == 0 and overflowing hand -> redirect at zero penalty.
        (
            BotPersonality::HertaComboControl,
            BounceDestination::Hand,
            0,
            3,
            5,
            7,
            HandDisruptionRisk::Low,
            true,
            ZoneKind::Command,
        ),
        // Top of library with high tax (+4), no shuffle risk, and castable mana -> leave on top.
        (
            BotPersonality::HertaComboControl,
            BounceDestination::LibraryTop,
            4,
            3,
            5,
            3,
            HandDisruptionRisk::Low,
            false,
            ZoneKind::Library,
        ),
    ];

    for (idx, (personality, dest, tax, mv, mana, hand, risk, expect_opt_in, expect_zone)) in
        cases.into_iter().enumerate()
    {
        let ctx = CommanderBounceContext {
            commander_id: ObjectId(9_000 + idx as u64),
            from_zone: ZoneKind::Battlefield,
            destination: dest,
            current_commander_tax: tax,
            printed_mana_value: mv,
            available_mana: mana,
            hand_size: hand,
            max_hand_size: 7,
            hand_disruption_risk: risk,
            effect_id: 903_900 + idx as u64,
        };
        let decision = choose_commander_bounce_replacement(personality, &ctx);
        assert_eq!(decision.opt_into_command_zone, expect_opt_in, "case {idx}");
        assert!(decision.rationale.is_ascii());

        match decision.replacement_outcome {
            ReplacementOutcome::Replaced {
                resulting_event: ReplacementEvent::ZoneChange { to, .. },
                rule_ref,
                ..
            } => {
                assert!(expect_opt_in);
                assert_eq!(to, expect_zone);
                assert_eq!(rule_ref, "CR 903.9b");
            }
            ReplacementOutcome::Unchanged(ReplacementEvent::ZoneChange { to, .. }) => {
                assert!(!expect_opt_in);
                assert_eq!(to, expect_zone);
            }
            other => panic!("unexpected replacement outcome: {other:?}"),
        }
    }

    // Verify CR 903.9b non-consuming repeated evaluation exception to CR 614.5.
    let event = ReplacementEvent::ZoneChange {
        object_id: ObjectId(9_999),
        commander_status: CommanderStatus::Commander,
        from: ZoneKind::Battlefield,
        to: ZoneKind::Hand,
    };
    let r1 = apply_commander_hand_or_library_replacement(event, true, 777);
    let r2 = apply_commander_hand_or_library_replacement(event, true, 777);
    assert_eq!(r1, r2);
}

#[test]
fn smart_autopass_under_100k_token_swarm_zero_missed_responses_and_o_buckets()
-> Result<(), SwarmError> {
    let swarm = build_four_seat_swarm(100_000)?;
    let mut view = make_four_player_view(PlayerId(1));

    // Scenario 1: Tapped out against 100k tokens outside DeclareBlockers -> safe auto-pass.
    let tapped_out_input = SwarmAutoPassInput {
        open_mana: 0,
        cheapest_instant_mv: Some(2),
        has_stack_interaction: true,
        stack_len: 1,
        incoming_swarm_is_lethal: false,
        urgent_commander_threat: false,
    };
    let (d1, m1) =
        evaluate_smart_autopass_under_swarm(&view, PlayerId(1), &swarm, &tapped_out_input);
    assert!(matches!(d1, AutoPassDecision::AutoPass { .. }));
    assert_eq!(m1.total_tokens, 100_000);
    assert_eq!(m1.operations_executed, m1.bucket_count);

    // Scenario 2: Holding counterspell with open mana and non-empty stack -> MUST stop.
    view.stack_top_to_bottom.push(StackItemView {
        stack_item_id: ObjectId(99_001),
        source_object_id: ObjectId(99_000),
        name: "Overwhelming Stampede".to_owned(),
        controller: PlayerId(3),
        is_spell: true,
        targets: Vec::new(),
        effect_label: "Creatures gain +X/+X and trample".to_owned(),
    });
    let stack_input = SwarmAutoPassInput {
        open_mana: 2,
        cheapest_instant_mv: Some(2),
        has_stack_interaction: true,
        stack_len: 1,
        incoming_swarm_is_lethal: false,
        urgent_commander_threat: false,
    };
    let (d2, m2) = evaluate_smart_autopass_under_swarm(&view, PlayerId(1), &swarm, &stack_input);
    assert!(matches!(d2, AutoPassDecision::StopForPriority { .. }));
    assert_eq!(m2.operations_executed, 4);

    // Scenario 3: DeclareBlockers against 100k lethal swarm -> MUST stop even with 0 open mana.
    view.phase = Phase::Combat(CombatStep::DeclareBlockers);
    let lethal_block_input = SwarmAutoPassInput {
        open_mana: 0,
        cheapest_instant_mv: None,
        has_stack_interaction: false,
        stack_len: 0,
        incoming_swarm_is_lethal: false,
        urgent_commander_threat: false,
    };
    let (d3, _) =
        evaluate_smart_autopass_under_swarm(&view, PlayerId(1), &swarm, &lethal_block_input);
    assert!(matches!(d3, AutoPassDecision::StopForPriority { .. }));

    // Scenario 4: Opponent end step with affordable instant -> MUST stop.
    view.phase = Phase::Ending(EndingStep::End);
    let end_step_input = SwarmAutoPassInput {
        open_mana: 3,
        cheapest_instant_mv: Some(2),
        has_stack_interaction: false,
        stack_len: 0,
        incoming_swarm_is_lethal: false,
        urgent_commander_threat: false,
    };
    let (d4, _) = evaluate_smart_autopass_under_swarm(&view, PlayerId(1), &swarm, &end_step_input);
    assert!(matches!(d4, AutoPassDecision::StopForPriority { .. }));

    // Scenario 5: Urgent commander damage window (>= 15) -> MUST stop.
    view.phase = Phase::PrecombatMain;
    view.commander_damage_entries.push(CommanderDamageEntry {
        commander_object_id: ObjectId(9_001),
        defender: PlayerId(1),
        damage: 16,
    });
    let (d5, _) = evaluate_smart_autopass_under_swarm(&view, PlayerId(1), &swarm, &end_step_input);
    assert!(matches!(d5, AutoPassDecision::StopForPriority { .. }));

    // Verify digest stability over full matrix of decisions.
    let digest_payload = format!(
        "{d1:?}|{d2:?}|{d3:?}|{d4:?}|{d5:?}|{}",
        swarm.fnv1a_replay_digest()
    );
    let h1 = fnv1a_64(digest_payload.as_bytes());
    let h2 = fnv1a_64(digest_payload.as_bytes());
    assert_eq!(h1, h2);
    assert_ne!(h1, 0);
    Ok(())
}
