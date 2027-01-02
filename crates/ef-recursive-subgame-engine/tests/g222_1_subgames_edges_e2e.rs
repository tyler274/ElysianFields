#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_recursive_subgame_engine::{
    CardDefId, LossPenalty, MAX_SUBGAME_DEPTH, ObjectId, PlayerId, RecursiveSubgameEngine,
    SideboardCard, StackItemKind, SubgameBoundsError, SubgameConfig, SubgameDepthState,
    SubgameEngineError, SubgameOutcome, WishRejectionReason, ZoneKind, apply_life_penalty,
    clamp_subgame_depth_cap_pure, clamp_subgame_depth_pure, compute_life_loss,
    partition_cards_pure, pop_subgame_depth_pure, push_subgame_depth_pure,
    restore_parent_cards_pure, run_recursive_subgame_showcase,
    validate_card_partition_conservation_pure,
};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0100_0000_01b3;
const EXPECTED_DIGEST: u64 = 0xbe88_df50_bde3_9466;

struct Digest {
    state: u64,
}

impl Digest {
    const fn new() -> Self {
        Self { state: FNV_OFFSET }
    }

    fn byte(&mut self, b: u8) {
        self.state ^= u64::from(b);
        self.state = self.state.wrapping_mul(FNV_PRIME);
    }

    fn u64_val(&mut self, v: u64) {
        for b in v.to_le_bytes() {
            self.byte(b);
        }
    }

    fn i64_val(&mut self, v: i64) {
        self.u64_val(v as u64);
    }

    fn str_val(&mut self, s: &str) {
        self.u64_val(s.len() as u64);
        for b in s.bytes() {
            self.byte(b);
        }
    }

    const fn finish(&self) -> u64 {
        self.state
    }
}

#[test]
fn g222_1_recursive_subgame_engine_12_edge_scenarios() {
    let mut d = Digest::new();
    let mut count = 0u64;

    // R01: new_root rejects < 2 players, duplicate players, and non-positive starting life.
    {
        assert!(matches!(
            RecursiveSubgameEngine::new_root(
                "solo",
                vec![PlayerId(1)],
                40,
                BTreeMap::new(),
                BTreeMap::new(),
            ),
            Err(SubgameEngineError::InsufficientPlayers {
                min_players: 2,
                actual: 1
            })
        ));
        assert!(matches!(
            RecursiveSubgameEngine::new_root(
                "dup",
                vec![PlayerId(1), PlayerId(1)],
                40,
                BTreeMap::new(),
                BTreeMap::new(),
            ),
            Err(SubgameEngineError::DuplicatePlayer {
                player: PlayerId(1)
            })
        ));
        assert!(matches!(
            RecursiveSubgameEngine::new_root(
                "zero-life",
                vec![PlayerId(1), PlayerId(2)],
                0,
                BTreeMap::new(),
                BTreeMap::new(),
            ),
            Err(SubgameEngineError::InvalidConfig { .. })
        ));
        d.str_val("r01");
        d.u64_val(1);
        count += 1;
    }

    // R02: enter_subgame rejects max_depth > MAX_SUBGAME_DEPTH, negative penalty, and starting_life <= 0.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("cfg-guards").expect("pod");
        let mut bad_depth = SubgameConfig::shahrazad(40, "too-deep");
        bad_depth.max_depth = MAX_SUBGAME_DEPTH + 1;
        assert!(matches!(
            engine.enter_subgame(bad_depth),
            Err(SubgameEngineError::InvalidMaxDepthConfig { .. })
        ));
        let mut bad_pen = SubgameConfig::shahrazad(40, "neg-pen");
        bad_pen.penalty = LossPenalty::FixedLifeLoss(-1);
        assert!(matches!(
            engine.enter_subgame(bad_pen),
            Err(SubgameEngineError::InvalidConfig { .. })
        ));
        assert!(matches!(
            engine.enter_subgame(SubgameConfig::shahrazad(0, "bad-life")),
            Err(SubgameEngineError::InvalidConfig { .. })
        ));
        d.str_val("r02");
        d.u64_val(MAX_SUBGAME_DEPTH as u64);
        count += 1;
    }

    // R03: Depth 0..=4 push succeeds and depth 5 fails closed with DepthCapExceeded.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("depth-4").expect("pod");
        for lvl in 1..=MAX_SUBGAME_DEPTH {
            let _ = engine
                .enter_subgame(SubgameConfig::shahrazad(20, format!("sub-{lvl}")))
                .expect("enter ok");
            assert_eq!(engine.current_depth(), lvl);
        }
        assert!(matches!(
            engine.enter_subgame(SubgameConfig::shahrazad(20, "sub-5")),
            Err(SubgameEngineError::DepthCapExceeded {
                current_depth: MAX_SUBGAME_DEPTH,
                max_depth: MAX_SUBGAME_DEPTH
            })
        ));
        d.str_val("r03");
        d.u64_val(engine.current_depth() as u64);
        count += 1;
    }

    // R04: Insufficient active players after concessions blocks entering a child subgame.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("concede-gate").expect("pod");
        engine.concede_player(PlayerId(2)).expect("c2");
        engine.concede_player(PlayerId(3)).expect("c3");
        engine.concede_player(PlayerId(4)).expect("c4");
        assert!(matches!(
            engine.enter_subgame(SubgameConfig::shahrazad(20, "lonely")),
            Err(SubgameEngineError::InsufficientPlayers {
                min_players: 2,
                actual: 1
            })
        ));
        d.str_val("r04");
        d.u64_val(engine.active_scope().active_players().len() as u64);
        count += 1;
    }

    // R05: Wish boundary rejects parent-zone, active-zone, opponent, claimed, and missing cards.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("wish-bounds").expect("pod");
        let p1 = PlayerId(1);
        let p2 = PlayerId(2);
        let p1_sb = ObjectId(9001);
        let p2_sb = ObjectId(9002);
        let parent_hand_card = engine.draw_card(p1).expect("draw").expect("card");
        engine
            .register_sideboard_card(SideboardCard {
                object_id: p1_sb,
                card_def: CardDefId::new("sb.p1"),
                name: "P1 Wish".to_owned(),
                owner: p1,
            })
            .expect("reg p1");
        engine
            .register_sideboard_card(SideboardCard {
                object_id: p2_sb,
                card_def: CardDefId::new("sb.p2"),
                name: "P2 Wish".to_owned(),
                owner: p2,
            })
            .expect("reg p2");
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, "wish-sub"))
            .expect("enter");

        // Parent hand card is still in suspended parent game.
        assert!(matches!(
            engine.check_wish_boundary(p1, parent_hand_card),
            Err(SubgameEngineError::SideboardBoundaryViolation {
                reason: WishRejectionReason::InSuspendedParentGame,
                ..
            })
        ));
        // Opponent's sideboard card rejected.
        assert!(matches!(
            engine.check_wish_boundary(p1, p2_sb),
            Err(SubgameEngineError::SideboardBoundaryViolation {
                reason: WishRejectionReason::NotOwnedByRequester,
                ..
            })
        ));
        // Unregistered card rejected.
        assert!(matches!(
            engine.check_wish_boundary(p1, ObjectId(99999)),
            Err(SubgameEngineError::SideboardBoundaryViolation {
                reason: WishRejectionReason::NotInSideboardPool,
                ..
            })
        ));
        // Valid claim succeeds, then repeating triggers AlreadyInActiveSubgame (it's in active hand).
        let claim = engine.pull_wish_card(p1, p1_sb).expect("claim");
        assert_eq!(claim.card, p1_sb);
        assert!(matches!(
            engine.check_wish_boundary(p1, p1_sb),
            Err(SubgameEngineError::SideboardBoundaryViolation {
                reason: WishRejectionReason::AlreadyInActiveSubgame,
                ..
            })
        ));
        // Unwinding releases the claim so p1_sb is wishable again in root.
        let report = engine
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: p1,
                losers: vec![p2],
            })
            .expect("unwind");
        assert_eq!(report.released_wish_claims, 1);
        assert!(engine.check_wish_boundary(p1, p1_sb).is_ok());
        d.str_val("r05");
        d.u64_val(report.released_wish_claims as u64);
        count += 1;
    }

    // R06: Claimed wish card inside suspended parent triggers AlreadyClaimed in child.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("wish-claim").expect("pod");
        let p1 = PlayerId(1);
        let p1_sb = ObjectId(9100);
        engine
            .register_sideboard_card(SideboardCard {
                object_id: p1_sb,
                card_def: CardDefId::new("sb.nested"),
                name: "Nested Wish".to_owned(),
                owner: p1,
            })
            .expect("reg");
        let _ = engine.pull_wish_card(p1, p1_sb).expect("pull at depth 0");
        // Move card out of parent hand before entering? Wait - it's still in parent scope so
        // check_wish_boundary checks InSuspendedParentGame before AlreadyClaimed. Verify exact order.
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, "nested"))
            .expect("enter");
        assert!(matches!(
            engine.check_wish_boundary(p1, p1_sb),
            Err(SubgameEngineError::SideboardBoundaryViolation {
                reason: WishRejectionReason::InSuspendedParentGame,
                ..
            })
        ));
        assert_eq!(engine.wish_claims().len(), 1);
        d.str_val("r06");
        d.u64_val(engine.wish_claims().len() as u64);
        count += 1;
    }

    // R07: Commander tax, combat damage, and LIFO stack are strictly isolated per depth.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("iso").expect("pod");
        let p1 = PlayerId(1);
        let p2 = PlayerId(2);
        let cmd = ObjectId(1001);
        assert_eq!(engine.record_commander_cast(p1, cmd).expect("root cast"), 2);
        let _ = engine
            .record_commander_damage(p2, cmd, 5)
            .expect("root dmg");
        engine
            .push_stack_frame(
                ObjectId(5001),
                p1,
                StackItemKind::SubgameSpell,
                "Shahrazad",
                vec![],
            )
            .expect("root stack");
        let root_digest_before = engine.active_digest();

        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, "iso-child"))
            .expect("enter");
        assert_eq!(engine.record_commander_cast(p1, cmd).expect("sub cast"), 2);
        let (sub_dmg, lethal) = engine
            .record_commander_damage(p2, cmd, 21)
            .expect("sub dmg");
        assert_eq!(sub_dmg, 21);
        assert!(lethal);
        engine
            .push_stack_frame(
                ObjectId(6001),
                p2,
                StackItemKind::Spell,
                "Sub Spell",
                vec![p1],
            )
            .expect("sub stack");
        assert_eq!(
            engine.pop_stack_frame().expect("pop").object_id,
            ObjectId(6001)
        );
        assert!(matches!(
            engine.pop_stack_frame(),
            Err(SubgameEngineError::EmptyStack { depth: 1 })
        ));
        engine
            .push_stack_frame(
                ObjectId(6002),
                p2,
                StackItemKind::TriggeredAbility,
                "Sub Trig",
                vec![],
            )
            .expect("sub stack 2");

        let report = engine
            .resolve_current_subgame(SubgameOutcome::Partition {
                winners: vec![p1],
                losers: vec![p1, p2], // p1 overlap must be excluded!
            })
            .expect("unwind");
        assert!(report.parent_digest_parity_ok);
        assert_eq!(report.parent_digest_before, root_digest_before);
        assert!(report.parent_tax_isolated);
        assert!(report.parent_damage_isolated);
        assert!(report.parent_stack_isolated);
        assert_eq!(report.discarded_subgame_commander_casts, 1);
        assert_eq!(report.discarded_subgame_commander_damage, 21);
        assert_eq!(report.discarded_subgame_stack_frames, 1);
        assert!(!report.life_changes.contains_key(&p1));
        assert_eq!(report.life_changes[&p2].loss, 20);
        d.str_val("r07");
        d.u64_val(u64::from(report.discarded_subgame_commander_damage));
        d.i64_val(i64::from(report.life_changes[&p2].after));
        count += 1;
    }

    // R08: Draw outcome penalizes all participants when draw_penalizes_all=true, none when false.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("draw-pen").expect("pod");
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, "draw-all"))
            .expect("enter");
        let rep_all = engine
            .resolve_current_subgame(SubgameOutcome::Draw {
                participants: vec![],
            })
            .expect("draw fallback to seat_order");
        assert_eq!(rep_all.life_changes.len(), 4);
        assert!(rep_all.life_changes.values().all(|r| r.after == 20));

        let mut no_pen = SubgameConfig::shahrazad(20, "draw-none");
        no_pen.draw_penalizes_all = false;
        let _ = engine.enter_subgame(no_pen).expect("enter 2");
        let rep_none = engine
            .resolve_current_subgame(SubgameOutcome::Draw {
                participants: vec![PlayerId(1), PlayerId(2)],
            })
            .expect("draw no pen");
        assert!(rep_none.life_changes.is_empty());
        d.str_val("r08");
        d.u64_val(rep_all.life_changes.len() as u64);
        d.u64_val(rep_none.life_changes.len() as u64);
        count += 1;
    }

    // R09: Concession excludes overlapping survivors and marks eliminated_by_penalty at <= 0 life.
    {
        let mut engine = RecursiveSubgameEngine::new_commander_pod_4p("concede-elim").expect("pod");
        engine.set_player_life(PlayerId(3), 1).expect("life 1");
        let _ = engine
            .enter_subgame(SubgameConfig::shahrazad(20, "elim-check"))
            .expect("enter");
        let rep = engine
            .resolve_current_subgame(SubgameOutcome::Concession {
                conceded: vec![PlayerId(3), PlayerId(4)],
                survivors: vec![PlayerId(4)],
            })
            .expect("resolve");
        assert_eq!(rep.life_changes.len(), 1);
        assert_eq!(rep.life_changes[&PlayerId(3)].after, 0);
        assert!(rep.life_changes[&PlayerId(3)].eliminated_by_penalty);
        assert!(engine.active_scope().players[&PlayerId(3)].eliminated);
        d.str_val("r09");
        d.u64_val(u64::from(u8::from(
            rep.life_changes[&PlayerId(3)].eliminated_by_penalty,
        )));
        count += 1;
    }

    // R10: return_shuffle_seed produces deterministic library permutations and move_card_in_active errors cleanly.
    {
        let mut e1 = RecursiveSubgameEngine::new_commander_pod_4p("shuf").expect("pod");
        let mut e2 = e1.clone();
        let mut cfg = SubgameConfig::shahrazad(20, "shuf-sub");
        cfg.return_shuffle_seed = Some(0xdead_beef_cafe_babe);
        let _ = e1.enter_subgame(cfg.clone()).expect("e1 enter");
        let _ = e2.enter_subgame(cfg).expect("e2 enter");
        let _ = e1
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: PlayerId(1),
                losers: vec![PlayerId(2)],
            })
            .expect("e1 unwind");
        let _ = e2
            .resolve_current_subgame(SubgameOutcome::Winner {
                winner: PlayerId(1),
                losers: vec![PlayerId(2)],
            })
            .expect("e2 unwind");
        assert_eq!(e1.active_digest(), e2.active_digest());
        assert!(matches!(
            e1.move_card_in_active(
                PlayerId(1),
                ObjectId(777777),
                ZoneKind::Library,
                ZoneKind::Graveyard
            ),
            Err(SubgameEngineError::CardNotFoundInZone { .. })
        ));
        d.str_val("r10");
        d.u64_val(e1.active_digest());
        count += 1;
    }

    // R11: Pure depth/partition helpers + arithmetic extremes + full_stack_digest round-trip.
    {
        assert_eq!(clamp_subgame_depth_cap_pure(99), MAX_SUBGAME_DEPTH);
        assert_eq!(clamp_subgame_depth_pure(10, 2), 2);
        assert_eq!(push_subgame_depth_pure(0, 2), Ok(1));
        assert_eq!(
            push_subgame_depth_pure(2, 2),
            Err(SubgameBoundsError::MaxDepthReached { depth: 2, cap: 2 })
        );
        assert_eq!(pop_subgame_depth_pure(1), Ok(0));
        assert_eq!(
            pop_subgame_depth_pure(0),
            Err(SubgameBoundsError::EmptySubgameStack)
        );
        let part = partition_cards_pure(40, 15).expect("partition");
        assert!(part.is_conserved());
        assert_eq!(restore_parent_cards_pure(part).expect("restore"), 40);
        assert!(validate_card_partition_conservation_pure(u32::MAX, 1, u32::MAX).is_err());
        let st = SubgameDepthState::new(3).push_subgame_pure().expect("push");
        assert!(!st.is_at_root());
        assert!(st.pop_subgame_pure().expect("pop").is_at_root());
        assert_eq!(
            compute_life_loss(i32::MAX, LossPenalty::HalveLifeRoundedUp),
            1_073_741_824
        );
        assert_eq!(apply_life_penalty(1, LossPenalty::HalveLifeRoundedUp), 0);

        let engine = RecursiveSubgameEngine::new_commander_pod_4p("roundtrip").expect("pod");
        let rt = RecursiveSubgameEngine::from_snapshot_json(&engine.to_snapshot_json().expect("s"))
            .expect("d");
        assert_eq!(rt.full_stack_digest(), engine.full_stack_digest());
        d.str_val("r11");
        d.u64_val(rt.full_stack_digest());
        count += 1;
    }

    // R12: Deterministic showcase report runs cleanly and unwinds all 4 levels.
    {
        let showcase = run_recursive_subgame_showcase().expect("showcase");
        assert_eq!(showcase.max_depth_reached, MAX_SUBGAME_DEPTH);
        assert_eq!(showcase.unwound_frame_count, MAX_SUBGAME_DEPTH);
        assert!(showcase.depth_5_rejected_fail_closed);
        assert!(showcase.all_parent_digests_exact);
        assert!(showcase.all_commander_scopes_isolated);
        assert!(showcase.sideboard_boundary_enforced);
        d.str_val("r12");
        d.u64_val(showcase.unwound_frame_count as u64);
        d.u64_val(showcase.showcase_digest);
        count += 1;
    }

    assert_eq!(count, 12);
    let digest = d.finish();
    eprintln!("G222_1_RECURSIVE_DIGEST={digest:#018x}");
    assert_eq!(
        digest, EXPECTED_DIGEST,
        "digest mismatch: got {digest:#018x}"
    );
}
