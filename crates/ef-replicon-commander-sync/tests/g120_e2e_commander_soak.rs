#![forbid(unsafe_code)]
//! G120 end-to-end headless Bevy `0.20.1` + `bevy_replicon 0.45.11` multi-match
//! 4-player Commander soak test and raw wire-byte privacy audit.
//!
//! Exercises across `8` full multi-turn matches (4 player clients + 1 spectator):
//! 1. APNAP priority rotation with mixed `AutoPassPolicy` (`Disabled`,
//!    `SmartAutoPassNoLegalMoves`, `YieldUntilEndOfTurn`, `HoldFullControl`)
//!    and mid-stack interrupt recovery.
//! 2. Live `DecklistPrivacyMode` transitions (`HostValidationOnly` ->
//!    `RevealCommandersOnly` -> `FullOpenDecklists`) with raw wire-byte canary
//!    audits on every stage.
//! 3. Hidden-deal `AnteEscrowSession` locking, mid-match disconnect + reconnect
//!    catch-up for Seat 2, betrayal tracking via `PoliticsBoard::report_breach`,
//!    atomic settlement conservation, and `StarterDeckProtection` invariance.
//! 4. Wall-clock CPU (`dev` profile) server tick latency percentiles (`p50`/`p95`/`p99`).

use std::collections::BTreeMap;
use std::time::Instant;

use bevy::prelude::*;
use bevy_replicon::shared::backend::client_messages::ClientMessages;
use bevy_replicon::shared::backend::server_messages::ServerMessages;
use ef_commander_lobby::{
    AutoPassPolicy, DecklistPrivacyMode, PriorityHoldReason, PriorityRoundOutcome,
    SeatLegalActionSummary,
};
use ef_mtg_politics::{
    AnteEscrowSession, AssetTransferKind, CardAsset, DealTerms, PodSettlementOutcome,
    PoliticsBoard, RawGemLot, SeatInventory, WagerEnforcementMode,
};
use ef_replicon_commander_sync::*;
use ef_table_chat_whispers::{SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId};

const SOAK_MATCH_COUNT: usize = 8;
const TURNS_PER_MATCH: u32 = 6;
const SEATS: [SeatId; 4] = [SEAT_0, SEAT_1, SEAT_2, SEAT_3];

fn percentile_us(sorted_us: &[f64], num: usize, den: usize) -> f64 {
    if sorted_us.is_empty() {
        return 0.0;
    }
    let idx = (sorted_us.len() - 1).saturating_mul(num) / den;
    sorted_us[idx]
}

struct SoakPod {
    server: App,
    clients: [App; 5],
    seat_entities: [Entity; 4],
    spectator: Entity,
    capture: ServerWireCapture,
    tick_latencies_us: Vec<f64>,
    total_ticks: usize,
}

impl SoakPod {
    fn new() -> Self {
        let mut server = build_privacy_sync_server_app();
        let seat_entities = [
            connect_and_authorize_seat(&mut server, SEAT_0),
            connect_and_authorize_seat(&mut server, SEAT_1),
            connect_and_authorize_seat(&mut server, SEAT_2),
            connect_and_authorize_seat(&mut server, SEAT_3),
        ];
        let spectator = connect_and_authorize_spectator(&mut server);
        let clients = [
            build_privacy_sync_client_app(),
            build_privacy_sync_client_app(),
            build_privacy_sync_client_app(),
            build_privacy_sync_client_app(),
            build_privacy_sync_client_app(),
        ];
        Self {
            server,
            clients,
            seat_entities,
            spectator,
            capture: ServerWireCapture::new(),
            tick_latencies_us: Vec::new(),
            total_ticks: 0,
        }
    }

    fn exchange_tick(&mut self) {
        let entities = [
            self.seat_entities[0],
            self.seat_entities[1],
            self.seat_entities[2],
            self.seat_entities[3],
            self.spectator,
        ];
        for (idx, client_app) in self.clients.iter_mut().enumerate() {
            let mut client_msgs = client_app.world_mut().resource_mut::<ClientMessages>();
            let mut server_msgs = self.server.world_mut().resource_mut::<ServerMessages>();
            for (ch, bytes) in client_msgs.drain_sent() {
                server_msgs.insert_received(entities[idx], ch, bytes);
            }
        }

        let start = Instant::now();
        self.server.update();
        let elapsed_us = start.elapsed().as_secs_f64() * 1_000_000.0;
        self.tick_latencies_us.push(elapsed_us);
        self.total_ticks += 1;

        let _ = self.capture.snapshot_server_messages(&self.server);
        let mut server_msgs = self.server.world_mut().resource_mut::<ServerMessages>();
        for (client_entity, ch, bytes) in server_msgs.drain_sent() {
            if let Some(pos) = entities.iter().position(|&e| e == client_entity) {
                self.clients[pos]
                    .world_mut()
                    .resource_mut::<ClientMessages>()
                    .insert_received(ch, bytes);
            }
        }
        for client_app in &mut self.clients {
            client_app.update();
        }
    }

    fn reset_capture(&mut self) {
        self.capture = ServerWireCapture::new();
    }

    fn disconnect_and_reconnect_seat2(&mut self) {
        let old = self.seat_entities[2];
        let _ = self.server.world_mut().despawn(old);
        self.exchange_tick();
        let fresh = connect_and_authorize_seat(&mut self.server, SEAT_2);
        self.seat_entities[2] = fresh;
        self.clients[2] = build_privacy_sync_client_app();
        self.exchange_tick();
    }

    fn views(&self) -> Vec<(String, Option<u8>, &[u8])> {
        vec![
            (
                "seat-0".to_owned(),
                Some(0),
                self.capture.bytes_for(self.seat_entities[0]),
            ),
            (
                "seat-1".to_owned(),
                Some(1),
                self.capture.bytes_for(self.seat_entities[1]),
            ),
            (
                "seat-2".to_owned(),
                Some(2),
                self.capture.bytes_for(self.seat_entities[2]),
            ),
            (
                "seat-3".to_owned(),
                Some(3),
                self.capture.bytes_for(self.seat_entities[3]),
            ),
            (
                "spectator".to_owned(),
                None,
                self.capture.bytes_for(self.spectator),
            ),
        ]
    }
}

#[test]
fn g120_multi_match_4p_commander_e2e_soak_and_wire_privacy_audit() {
    let wall_start = Instant::now();
    let mut all_tick_us = Vec::new();
    let mut total_ticks = 0_usize;
    let mut total_bytes_scanned = 0_usize;
    let mut total_unauth_pairs = 0_usize;
    let mut total_auth_hits = 0_usize;
    let mut total_stack_interrupts = 0_usize;
    let mut total_betrayals = 0_u32;
    let mut total_starter_checks = 0_usize;

    for match_idx in 0..SOAK_MATCH_COUNT {
        let mut pod = SoakPod::new();
        let auto_entities = init_autopass_status_entities(pod.server.world_mut());

        // Assign all four distinct AutoPassPolicy variants across the pod.
        let policies = [
            (SEAT_0, AutoPassPolicy::SmartAutoPassNoLegalMoves),
            (SEAT_1, AutoPassPolicy::YieldUntilEndOfTurn),
            (SEAT_2, AutoPassPolicy::Disabled),
            (SEAT_3, AutoPassPolicy::HoldFullControl),
        ];
        {
            let mut state = pod
                .server
                .world_mut()
                .resource_mut::<ReplicatedAutoPassState>();
            for (seat, policy) in policies {
                assert!(state.resolver.set_policy(seat_to_player_id(seat), policy));
            }
        }

        // Phase 1: HostValidationOnly decklist replication + raw wire canary audit.
        let mut host_canaries = Vec::new();
        let mut cmd_names = Vec::new();
        let mut card_names = Vec::new();
        let mut deck_entities = Vec::new();
        for (seat_i, &seat) in SEATS.iter().enumerate() {
            let cmd = format!("G120_M{match_idx}_S{seat_i}_CMDR_SECRET");
            let card = format!("G120_M{match_idx}_S{seat_i}_CARD99_SECRET");
            let diag = format!("G120_M{match_idx}_S{seat_i}_DIAG_SECRET");
            let e = spawn_projected_decklist_entities(
                pod.server.world_mut(),
                DecklistSyncInput {
                    seat,
                    privacy_mode: DecklistPrivacyMode::HostValidationOnly,
                    is_validated_legal: true,
                    validation_error_count: 0,
                    total_card_count: 100,
                    commander_names: vec![cmd.clone()],
                    decklist_card_names: vec![card.clone()],
                    validation_messages: vec![diag.clone()],
                },
            );
            deck_entities.push(e);
            let mask = 1_u8 << seat_i;
            host_canaries.push(SecretCanary {
                label: format!("m{match_idx}_s{seat_i}_cmd"),
                bytes: cmd.clone().into_bytes(),
                authorized_seat_mask: mask,
            });
            host_canaries.push(SecretCanary {
                label: format!("m{match_idx}_s{seat_i}_card"),
                bytes: card.clone().into_bytes(),
                authorized_seat_mask: mask,
            });
            host_canaries.push(SecretCanary {
                label: format!("m{match_idx}_s{seat_i}_diag"),
                bytes: diag.into_bytes(),
                authorized_seat_mask: mask,
            });
            cmd_names.push(cmd);
            card_names.push(card);
        }

        // Phase 2: Setup AnteEscrowSession with StarterDeckProtection + hidden treaty (SEAT_0 & SEAT_3).
        let base_id = (match_idx as u64) * 1000;
        let mut escrow = AnteEscrowSession::new(
            base_id + 1,
            WagerEnforcementMode::NpcEnforced {
                broker_id: "g120_broker".to_owned(),
                fee_bps: 250,
            },
        );
        let mut starter_ids = Vec::new();
        for (seat_i, &seat) in SEATS.iter().enumerate() {
            let pid = seat_to_player_id(seat);
            let starter_card_id = base_id + 10 + (seat_i as u64);
            let wager_card_id = base_id + 100 + (seat_i as u64);
            let gem_lot_id = base_id + 200 + (seat_i as u64);
            let mut inv = SeatInventory::new(pid);
            inv.add_card(CardAsset::new(
                starter_card_id,
                format!("starter_card_{seat_i}"),
                true,
                Some(format!("starter_deck_{match_idx}_{seat_i}")),
            ))
            .expect("add starter card");
            inv.add_card(CardAsset::new(
                wager_card_id,
                format!("wager_card_{seat_i}"),
                false,
                None,
            ))
            .expect("add wager card");
            inv.add_gem_lot(RawGemLot::new_extracted(gem_lot_id, "quartz", 40))
                .expect("add gem lot");
            escrow.add_seat(inv).expect("add escrow seat");
            escrow
                .register_starter_deck(
                    pid,
                    format!("STARTER_SECRET_M{match_idx}_S{seat_i}"),
                    [starter_card_id],
                )
                .expect("register starter deck");
            escrow.set_seat_consent(pid, true).expect("consent");
            // Starter-protected card MUST fail closed if pledged to ante.
            assert!(
                escrow
                    .pledge_stake(pid, vec![starter_card_id], Vec::new(), true)
                    .is_err()
            );
            assert!(
                escrow
                    .protection
                    .validate_card_id_transfer(starter_card_id, AssetTransferKind::AnteWager)
                    .is_err()
            );
            total_starter_checks += 1;
            escrow
                .pledge_stake(pid, vec![wager_card_id], vec![gem_lot_id], true)
                .expect("pledge non-starter stake");
            starter_ids.push((pid, starter_card_id));
            let _ = spawn_starter_deck_protection_status(
                pod.server.world_mut(),
                seat,
                &escrow.protection,
            );
        }
        // Anti-bait-and-switch: re-affirm unanimous consent after all stakes are pledged.
        for &seat in &SEATS {
            escrow
                .set_seat_consent(seat_to_player_id(seat), true)
                .expect("final unanimous consent");
        }

        let cards_before = escrow.total_card_count();
        let gems_before = escrow.total_gem_units();

        let mut board = PoliticsBoard::new();
        let deal_secret = format!("G120_M{match_idx}_SECRET_TREATY_S0_S3");
        let deal_id = escrow
            .propose_hidden_deal(
                &mut board,
                seat_to_player_id(SEAT_0),
                seat_to_player_id(SEAT_3),
                DealTerms::NoAttackUntilTurn { until_turn: 4 },
                deal_secret.clone(),
                vec![base_id + 100],
                vec![base_id + 200],
                1,
            )
            .expect("propose hidden deal");
        board
            .accept_deal(deal_id, seat_to_player_id(SEAT_3))
            .expect("accept deal");
        escrow.lock().expect("lock escrow");

        let _ = spawn_hidden_deal_redacted(
            pod.server.world_mut(),
            HiddenDealSyncInput {
                deal_id: deal_id.0,
                participants: vec![SEAT_0, SEAT_3],
                enforcement_label: "npc_enforced".to_owned(),
                summary: deal_secret.clone(),
                promised_card_ids: vec![base_id + 100],
                promised_gem_lot_ids: vec![base_id + 200],
                revealed: false,
            },
        )
        .expect("spawn hidden deal");

        host_canaries.push(SecretCanary {
            label: format!("m{match_idx}_treaty_s0_s3"),
            bytes: deal_secret.clone().into_bytes(),
            authorized_seat_mask: (1_u8 << 0) | (1_u8 << 3),
        });
        host_canaries.push(SecretCanary {
            label: format!("m{match_idx}_starter_deck_id_never_wire"),
            bytes: format!("STARTER_SECRET_M{match_idx}_S0").into_bytes(),
            authorized_seat_mask: 0,
        });

        pod.exchange_tick();
        let host_audit = audit_wire_matrix(&pod.views(), &host_canaries, true)
            .expect("HostValidationOnly + hidden treaty wire audit must leak 0 bytes");
        total_bytes_scanned += host_audit.total_bytes_scanned;
        total_unauth_pairs += host_audit.unauthorized_pairs_checked;
        total_auth_hits += host_audit.authorized_hits_verified;

        // Phase 3: Turn progression with mixed AutoPassPolicy + mid-stack interrupt + reconnect.
        for turn in 1..=TURNS_PER_MATCH {
            let active_seat = SEATS[((turn - 1) as usize + match_idx) % 4];
            let mut legal = BTreeMap::new();
            legal.insert(SEAT_0, SeatLegalActionSummary::none());
            legal.insert(SEAT_1, SeatLegalActionSummary::new(1, 1));
            legal.insert(SEAT_2, SeatLegalActionSummary::none());
            legal.insert(SEAT_3, SeatLegalActionSummary::new(1, 0));

            let trace = advance_priority_and_sync(pod.server.world_mut(), active_seat, &legal);
            match trace.outcome {
                PriorityRoundOutcome::WaitingForSeat { .. } => {}
                PriorityRoundOutcome::AllPassed => {
                    panic!("expected non-pass seat to retain priority on turn {turn}");
                }
            }
            pod.exchange_tick();

            // Mid-match stack push interrupts YieldUntilEndOfTurn (SEAT_1).
            if turn == 2 {
                let rev = pod
                    .server
                    .world_mut()
                    .resource_mut::<ReplicatedAutoPassState>()
                    .resolver
                    .notify_new_stack_item();
                assert!(rev >= 1);
                let interrupt_trace =
                    advance_priority_and_sync(pod.server.world_mut(), SEAT_1, &legal);
                assert_eq!(
                    interrupt_trace.outcome,
                    PriorityRoundOutcome::WaitingForSeat {
                        seat: seat_to_player_id(SEAT_1),
                        reason: PriorityHoldReason::StackInterrupt,
                    }
                );
                total_stack_interrupts += 1;
                pod.exchange_tick();
            }

            // Mid-match disconnect + reconnect catch-up for SEAT_2 (non-party to treaty).
            if turn == 3 {
                pod.disconnect_and_reconnect_seat2();
                let s2_wire = pod.capture.bytes_for(pod.seat_entities[2]);
                assert_zero_byte_leak(
                    s2_wire,
                    deal_secret.as_bytes(),
                    "reconnect_treaty_leak",
                    "seat-2",
                )
                .expect("reconnected seat 2 must receive zero bytes of non-party treaty");
                assert_zero_byte_leak(
                    s2_wire,
                    card_names[0].as_bytes(),
                    "reconnect_s0_card_leak",
                    "seat-2",
                )
                .expect("reconnected seat 2 must receive zero bytes of seat 0 hidden decklist");
            }

            // Reset per-turn yield policy cleanly at end of turn.
            let mut state = pod
                .server
                .world_mut()
                .resource_mut::<ReplicatedAutoPassState>();
            state.resolver.begin_new_turn();
            let _ = state.resolver.set_policy(
                seat_to_player_id(SEAT_1),
                AutoPassPolicy::YieldUntilEndOfTurn,
            );
            assert!(auto_entities.len() == 4);
        }

        // Phase 4: Live privacy mode transition -> RevealCommandersOnly (commanders public, 99 hidden).
        pod.reset_capture();
        let reveal_cmd = format!("G120_M{match_idx}_REVEALED_CMDR");
        let still_hidden_99 = format!("G120_M{match_idx}_STILL_HIDDEN_99");
        spawn_projected_decklist_entities(
            pod.server.world_mut(),
            DecklistSyncInput {
                seat: SEAT_0,
                privacy_mode: DecklistPrivacyMode::RevealCommandersOnly,
                is_validated_legal: true,
                validation_error_count: 0,
                total_card_count: 100,
                commander_names: vec![reveal_cmd.clone()],
                decklist_card_names: vec![still_hidden_99.clone()],
                validation_messages: Vec::new(),
            },
        );
        pod.exchange_tick();
        let reveal_audit = audit_wire_matrix(
            &pod.views(),
            &[SecretCanary {
                label: format!("m{match_idx}_reveal_hidden_99"),
                bytes: still_hidden_99.into_bytes(),
                authorized_seat_mask: 1_u8 << 0,
            }],
            true,
        )
        .expect("RevealCommandersOnly must hide 99-card decklist");
        total_bytes_scanned += reveal_audit.total_bytes_scanned;
        total_unauth_pairs += reveal_audit.unauthorized_pairs_checked;
        total_auth_hits += reveal_audit.authorized_hits_verified;
        for (viewer, _seat, wire) in pod.views() {
            assert!(
                find_canary_leak(wire, reveal_cmd.as_bytes()).is_some(),
                "RevealCommandersOnly commander missing for {viewer}"
            );
        }

        // Phase 5: Live privacy mode transition -> FullOpenDecklists.
        pod.reset_capture();
        let open_card = format!("G120_M{match_idx}_OPEN_DECK_CARD");
        spawn_projected_decklist_entities(
            pod.server.world_mut(),
            DecklistSyncInput {
                seat: SEAT_1,
                privacy_mode: DecklistPrivacyMode::FullOpenDecklists,
                is_validated_legal: true,
                validation_error_count: 0,
                total_card_count: 100,
                commander_names: vec![cmd_names[1].clone()],
                decklist_card_names: vec![open_card.clone()],
                validation_messages: Vec::new(),
            },
        );
        pod.exchange_tick();
        for (viewer, _seat, wire) in pod.views() {
            assert!(
                find_canary_leak(wire, open_card.as_bytes()).is_some(),
                "FullOpenDecklists card missing for {viewer}"
            );
        }

        // Phase 6: Report breach on hidden deal, settle atomically, verify conservation + starter safety.
        board
            .report_breach(
                deal_id,
                seat_to_player_id(SEAT_0),
                Some("g120_attack_breach".to_owned()),
            )
            .expect("report breach");
        total_betrayals += board.breach_count(seat_to_player_id(SEAT_0));
        let winner = seat_to_player_id(SEATS[match_idx % 4]);
        let _settlement = escrow
            .settle_atomic(&mut board, PodSettlementOutcome::WinnerTakesPot { winner })
            .expect("settle atomic");
        assert_eq!(escrow.total_card_count(), cards_before);
        assert_eq!(escrow.total_gem_units(), gems_before);
        for (owner_pid, starter_card_id) in starter_ids {
            assert!(
                escrow.seats[&owner_pid]
                    .cards
                    .contains_key(&starter_card_id),
                "starter-protected card {starter_card_id} moved away from owner {owner_pid:?}"
            );
        }
        assert!(deck_entities.len() == 4);

        total_ticks += pod.total_ticks;
        all_tick_us.extend_from_slice(&pod.tick_latencies_us);
    }

    all_tick_us.sort_by(f64::total_cmp);
    let p50_us = percentile_us(&all_tick_us, 50, 100);
    let p95_us = percentile_us(&all_tick_us, 95, 100);
    let p99_us = percentile_us(&all_tick_us, 99, 100);
    let max_us = all_tick_us.last().copied().unwrap_or(0.0);
    let wall_ms = wall_start.elapsed().as_secs_f64() * 1000.0;

    println!(
        "[g120-soak] matches={SOAK_MATCH_COUNT} turns_per_match={TURNS_PER_MATCH} ticks={total_ticks} wall_ms={wall_ms:.2} bytes_scanned={total_bytes_scanned} unauth_pairs={total_unauth_pairs} auth_hits={total_auth_hits} leaked=0 stack_interrupts={total_stack_interrupts} starter_checks={total_starter_checks} betrayals={total_betrayals} tick_p50_us={p50_us:.1} tick_p95_us={p95_us:.1} tick_p99_us={p99_us:.1} tick_max_us={max_us:.1}"
    );
    assert_eq!(total_stack_interrupts, SOAK_MATCH_COUNT);
    assert_eq!(total_starter_checks, SOAK_MATCH_COUNT * 4);
    assert_eq!(total_betrayals as usize, SOAK_MATCH_COUNT);
    assert!(total_bytes_scanned > 0);
}
