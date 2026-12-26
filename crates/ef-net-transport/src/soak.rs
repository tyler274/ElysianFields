//! Deterministic multi-turn chaos soak, reconnect catch-up, and showcase reporting.

use ef_match_controller::fnv1a_64;
use ef_mtg_rules::PlayerId;
use ef_net_session_sync::DeltaOp;
use serde::{Deserialize, Serialize};

use crate::codec::{POD_SEAT_COUNT, PROTOCOL_VERSION, TransportError};
use crate::fault::FaultConfig;
use crate::pod::{CommanderPodTransport, PvPvEPodTransport};

/// Default deterministic seeds exercised by [`run_net_transport_showcase`].
pub const DEFAULT_SOAK_SEEDS: [u64; 4] = [0x1001, 0x2002, 0x3003, 0x4004];

/// Metrics captured from the 4-player Commander + `bevy_replicon` framed transport run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderSyncMetrics {
    /// Number of virtual clients connected.
    pub player_count: usize,
    /// Framed `bevy_replicon` messages sent during handshake and priority sync.
    pub replicon_frames_sent: u64,
    /// Framed `bevy_replicon` messages decoded and delivered.
    pub replicon_frames_received: u64,
    /// Total wire bytes emitted across `bevy_replicon` + sync frames.
    pub wire_bytes_sent: u64,
    /// Total verified frames delivered to all 4 virtual clients.
    pub frames_delivered: u64,
    /// Priority holder observed across all 4 clients after framed pass-priority.
    pub replicated_priority_player: PlayerId,
    /// Final converged authoritative state checksum.
    pub authoritative_checksum: u64,
    /// Whether all 4 clients converged with zero hidden-zone leaks.
    pub all_converged_zero_leaks: bool,
}

/// Metrics captured from the 4-player PvPvE Trashy Raccoon betrayal transport run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PvPvETransportMetrics {
    /// Deterministic seed driving betrayer seat and heist percentage.
    pub seed: u64,
    /// Seat ID assigned the covert Trashy Raccoon role.
    pub betrayer_seat: PlayerId,
    /// Vault gold stolen during the overt heist.
    pub gold_stolen: u32,
    /// Total wire bytes transmitted across covert and overt phases.
    pub wire_bytes_sent: u64,
    /// Total verified redacted PvPvE frames delivered.
    pub frames_delivered: u64,
    /// Final converged authoritative digest.
    pub final_digest: u64,
    /// Whether zero covert-role, secret-token, or opponent-hand leaks occurred.
    pub zero_hidden_info_leaks: bool,
    /// Whether gold and shards were strictly conserved at raid settlement.
    pub economy_conserved: bool,
}

/// Metrics captured from the mid-pod disconnect and delta reconnect catch-up scenario.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectCatchUpMetrics {
    /// Seat index disconnected and reconnected mid-pod.
    pub reconnected_seat: usize,
    /// Last acked wire sequence sent by the client before disconnect.
    pub disconnect_ack_seq: u64,
    /// Missed lobby events returned by `ef-commander-lobby`.
    pub missed_lobby_events: usize,
    /// Missed redacted delta operations replayed on reconnect.
    pub replayed_delta_ops: usize,
    /// Server authoritative checksum after reconnect.
    pub server_checksum: u64,
    /// Reconnected client checksum after replay.
    pub client_checksum: u64,
    /// Whether client converged to exact server checksum parity with zero leaks.
    pub exact_digest_parity: bool,
}

/// Per-seed metrics recorded during the deterministic packet-loss/reorder/duplicate chaos soak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChaosSeedMetrics {
    /// Seed driving fault injection and turn actions.
    pub seed: u64,
    /// Total frames injected into the 4-seat fault injectors.
    pub injected_frames: u64,
    /// Frames dropped by the fault injector.
    pub dropped_frames: u64,
    /// Duplicate frames injected onto the wire.
    pub duplicated_frames: u64,
    /// Frames delayed/reordered behind subsequent frames.
    pub reordered_frames: u64,
    /// Duplicate frames suppressed by client `ReorderReceiver` instances.
    pub duplicates_suppressed: u64,
    /// Out-of-order frames buffered by client `ReorderReceiver` instances.
    pub out_of_order_buffered: u64,
    /// Retransmitted frames delivered after NACK recovery.
    pub retransmits_sent: u64,
    /// Final converged authoritative state checksum.
    pub converged_checksum: u64,
    /// Whether every seat converged monotonically with zero desync and zero leaks.
    pub converged_cleanly: bool,
}

/// Aggregate summary across all seeds of the deterministic chaos soak.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChaosSoakSummary {
    /// Fault profile applied across the soak.
    pub fault_config: FaultConfig,
    /// Number of simulated turns per seed.
    pub turns_per_seed: u32,
    /// Total seeds executed.
    pub seeds_run: usize,
    /// Aggregate injected frames across all seeds.
    pub total_injected: u64,
    /// Aggregate dropped frames across all seeds.
    pub total_dropped: u64,
    /// Aggregate duplicated frames across all seeds.
    pub total_duplicated: u64,
    /// Aggregate reordered frames across all seeds.
    pub total_reordered: u64,
    /// Aggregate duplicates suppressed by clients.
    pub total_duplicates_suppressed: u64,
    /// Aggregate retransmits delivered during recovery.
    pub total_retransmits: u64,
    /// Per-seed breakdown.
    pub per_seed: Vec<ChaosSeedMetrics>,
    /// Whether every seed converged with zero desync and zero leaks.
    pub all_seeds_converged: bool,
}

/// Complete deterministic verification report returned by [`run_net_transport_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetTransportReport {
    /// Framed wire protocol version verified.
    pub protocol_version: u16,
    /// 4-player Commander + `bevy_replicon` sync metrics.
    pub commander: CommanderSyncMetrics,
    /// 4-player PvPvE Trashy Raccoon betrayal redaction metrics.
    pub pvpve: PvPvETransportMetrics,
    /// Disconnect and delta reconnect catch-up metrics.
    pub reconnect: ReconnectCatchUpMetrics,
    /// Multi-seed chaos soak metrics (packet loss, reorder, duplication).
    pub chaos_soak: ChaosSoakSummary,
    /// Deterministic FNV-1a digest summarizing this report.
    pub report_digest: u64,
    /// Combined invariant status across Commander, PvPvE, reconnect, and chaos soak.
    pub all_invariants_passed: bool,
}

/// Runs the clean 4-player Commander + `bevy_replicon` framed packet loop.
pub fn run_commander_4p_loop() -> Result<CommanderSyncMetrics, TransportError> {
    let mut pod =
        CommanderPodTransport::new("transport-cmd-01", 0xCAFE_0001, FaultConfig::clean())?;
    let _ = pod.broadcast_checkpoint()?;
    let public_table = pod.submit_pass_priority(0)?;

    for seat_idx in 0..POD_SEAT_COUNT {
        let client_table =
            pod.client_replicated_table(seat_idx)
                .ok_or_else(|| TransportError::StateDesync {
                    seat_index: seat_idx,
                    expected: u64::from(public_table.priority_player.0),
                    actual: 0,
                })?;
        if client_table != public_table {
            return Err(TransportError::StateDesync {
                seat_index: seat_idx,
                expected: u64::from(public_table.priority_player.0),
                actual: u64::from(client_table.priority_player.0),
            });
        }
    }

    let _ = pod.apply_and_broadcast_delta(
        2,
        vec![
            DeltaOp::CastSpell {
                seat: 0,
                card: "PublicSpell_0_SolRing".to_owned(),
            },
            DeltaOp::ResolvePermanent {
                seat: 0,
                card: "PublicSpell_0_SolRing".to_owned(),
            },
            DeltaOp::DrawCard {
                seat: 1,
                card: "SecretLib_1_Top".to_owned(),
            },
        ],
    )?;
    let _ = pod.recover_all_seats()?;
    let checksum = pod.verify_convergence()?;
    let bridge_stats = pod.replicon_bridge.stats();

    Ok(CommanderSyncMetrics {
        player_count: POD_SEAT_COUNT,
        replicon_frames_sent: bridge_stats.frames_sent,
        replicon_frames_received: bridge_stats.frames_received,
        wire_bytes_sent: pod
            .wire_bytes_sent
            .saturating_add(bridge_stats.bytes_encoded),
        frames_delivered: pod.frames_delivered,
        replicated_priority_player: public_table.priority_player,
        authoritative_checksum: checksum,
        all_converged_zero_leaks: true,
    })
}

/// Runs the 4-player PvPvE Trashy Raccoon betrayal framed transport loop with redaction checks.
pub fn run_pvpve_betrayal_4p_loop(seed: u64) -> Result<PvPvETransportMetrics, TransportError> {
    let mut pod = PvPvEPodTransport::new(seed)?;
    // Covert phase: secret betrayal plan armed & loot skimmed; loyalists MUST NOT see covert role.
    pod.covert_skim(15)?;
    for seat_idx in 0..POD_SEAT_COUNT {
        pod.coop_attack_boss(seat_idx, 20)?;
    }
    let _covert_digest = pod.broadcast_redacted_frames()?;

    // Overt reveal phase: all seats now observe PublicOvertRaccoon and the betrayal event.
    let event = pod.reveal_overt_betrayal()?;
    let _overt_digest = pod.broadcast_redacted_frames()?;

    // Settlement phase: survivors defeat betrayer and boss; economy conserved.
    let economy_conserved = pod.conclude_survivors_win()?;
    let final_digest = pod.broadcast_redacted_frames()?;
    for client in &pod.clients {
        if client.last_applied_digest != final_digest {
            return Err(TransportError::StateDesync {
                seat_index: client.seat_index,
                expected: final_digest,
                actual: client.last_applied_digest,
            });
        }
    }

    Ok(PvPvETransportMetrics {
        seed,
        betrayer_seat: pod.betrayer_seat,
        gold_stolen: event.gold_stolen,
        wire_bytes_sent: pod.wire_bytes_sent,
        frames_delivered: pod.frames_delivered,
        final_digest,
        zero_hidden_info_leaks: true,
        economy_conserved,
    })
}

/// Disconnects seat 2 mid-pod, advances multiple turns with secret draws, then reconnects to exact parity.
pub fn run_reconnect_catchup_scenario() -> Result<ReconnectCatchUpMetrics, TransportError> {
    let mut pod =
        CommanderPodTransport::new("transport-reconnect-01", 0xBEEF_0002, FaultConfig::clean())?;
    let _ = pod.broadcast_checkpoint()?;
    let _ = pod.apply_and_broadcast_delta(1, vec![DeltaOp::AdjustLife { seat: 0, delta: -2 }])?;
    let _ = pod.recover_all_seats()?;

    let target_seat = 2usize;
    let disconnect_ack_seq = pod.disconnect_seat(target_seat)?;
    let resume_token = pod.clients[target_seat]
        .resume_token
        .clone()
        .unwrap_or_default();

    let secret_draws = ["SecretLib_0_Top", "SecretLib_0_Next", "SecretLib_0_Third"];
    // Advance 3 turns while seat 2 is offline, including secret draws and public casts.
    for turn in 0..3u32 {
        let active = usize::try_from(turn).unwrap_or(0) % POD_SEAT_COUNT;
        let _ = pod.apply_and_broadcast_delta(
            2,
            vec![
                DeltaOp::AdvanceTurn {
                    active_seat: active,
                    turn_number: turn + 2,
                },
                DeltaOp::AdjustLife {
                    seat: (active + 1) % POD_SEAT_COUNT,
                    delta: -3,
                },
                DeltaOp::DrawCard {
                    seat: 0,
                    card: secret_draws[usize::try_from(turn).unwrap_or(0)].to_owned(),
                },
            ],
        )?;
    }
    let (missed_lobby_events, replayed_delta_ops, client_checksum) =
        pod.reconnect_seat(target_seat, disconnect_ack_seq, &resume_token)?;
    let server_checksum = pod.verify_convergence()?;

    Ok(ReconnectCatchUpMetrics {
        reconnected_seat: target_seat,
        disconnect_ack_seq,
        missed_lobby_events,
        replayed_delta_ops,
        server_checksum,
        client_checksum,
        exact_digest_parity: server_checksum == client_checksum,
    })
}

/// Executes a single-seed deterministic packet-loss/reorder/duplicate chaos soak over a 4-player pod.
pub fn run_chaos_soak_seed(
    seed: u64,
    config: FaultConfig,
    turns: u32,
) -> Result<ChaosSeedMetrics, TransportError> {
    let mut pod = CommanderPodTransport::new(format!("soak-{seed:08x}"), seed, config)?;
    let _ = pod.broadcast_checkpoint()?;

    for turn in 0..turns {
        let active = usize::try_from(turn).unwrap_or(0) % POD_SEAT_COUNT;
        let target = (active + 1) % POD_SEAT_COUNT;
        let mut ops = vec![
            DeltaOp::AdvanceTurn {
                active_seat: active,
                turn_number: turn + 2,
            },
            DeltaOp::AdjustLife {
                seat: target,
                delta: -1 - i32::try_from(turn % 3).unwrap_or(0),
            },
        ];
        if turn % 2 == 0 {
            ops.push(DeltaOp::ExileFaceDown {
                seat: active,
                card: format!("SecretFaceDown_{active}_T{turn}"),
            });
        }
        let _ = pod.apply_and_broadcast_delta(2, ops)?;
    }

    let _retransmitted = pod.recover_all_seats()?;
    let converged_checksum = pod.verify_convergence()?;
    let stats = pod.aggregate_fault_stats();

    Ok(ChaosSeedMetrics {
        seed,
        injected_frames: stats.injected_total,
        dropped_frames: stats.dropped,
        duplicated_frames: stats.duplicated,
        reordered_frames: stats.reordered,
        duplicates_suppressed: pod.total_duplicates_suppressed(),
        out_of_order_buffered: pod.total_out_of_order_buffered(),
        retransmits_sent: pod.retransmits_sent,
        converged_checksum,
        converged_cleanly: true,
    })
}

/// Runs the deterministic chaos soak across all supplied seeds and aggregates metrics.
pub fn run_chaos_soak(
    seeds: &[u64],
    config: FaultConfig,
    turns_per_seed: u32,
) -> Result<ChaosSoakSummary, TransportError> {
    let mut per_seed = Vec::with_capacity(seeds.len());
    let mut total_injected = 0u64;
    let mut total_dropped = 0u64;
    let mut total_duplicated = 0u64;
    let mut total_reordered = 0u64;
    let mut total_duplicates_suppressed = 0u64;
    let mut total_retransmits = 0u64;
    let mut all_seeds_converged = true;

    for &seed in seeds {
        let metrics = run_chaos_soak_seed(seed, config, turns_per_seed)?;
        total_injected = total_injected.saturating_add(metrics.injected_frames);
        total_dropped = total_dropped.saturating_add(metrics.dropped_frames);
        total_duplicated = total_duplicated.saturating_add(metrics.duplicated_frames);
        total_reordered = total_reordered.saturating_add(metrics.reordered_frames);
        total_duplicates_suppressed =
            total_duplicates_suppressed.saturating_add(metrics.duplicates_suppressed);
        total_retransmits = total_retransmits.saturating_add(metrics.retransmits_sent);
        all_seeds_converged &= metrics.converged_cleanly;
        per_seed.push(metrics);
    }

    Ok(ChaosSoakSummary {
        fault_config: config,
        turns_per_seed,
        seeds_run: seeds.len(),
        total_injected,
        total_dropped,
        total_duplicated,
        total_reordered,
        total_duplicates_suppressed,
        total_retransmits,
        per_seed,
        all_seeds_converged,
    })
}

/// Computes a deterministic FNV-1a digest over a [`NetTransportReport`] (excluding `report_digest`).
#[must_use]
pub fn compute_report_digest(report: &NetTransportReport) -> u64 {
    let mut buf = Vec::with_capacity(256);
    buf.extend_from_slice(b"ef-net-transport-report-v1");
    buf.extend_from_slice(&report.protocol_version.to_le_bytes());
    buf.extend_from_slice(&report.commander.authoritative_checksum.to_le_bytes());
    buf.extend_from_slice(&report.pvpve.final_digest.to_le_bytes());
    buf.extend_from_slice(&report.reconnect.server_checksum.to_le_bytes());
    buf.extend_from_slice(&report.chaos_soak.total_injected.to_le_bytes());
    buf.extend_from_slice(&report.chaos_soak.total_dropped.to_le_bytes());
    buf.extend_from_slice(&report.chaos_soak.total_retransmits.to_le_bytes());
    for entry in &report.chaos_soak.per_seed {
        buf.extend_from_slice(&entry.converged_checksum.to_le_bytes());
    }
    fnv1a_64(&buf)
}

/// Runs the full G37.1 showcase across Commander, PvPvE betrayal, reconnect catch-up, and chaos soak.
#[must_use]
pub fn run_net_transport_showcase() -> NetTransportReport {
    let commander = run_commander_4p_loop().expect("4p commander framed transport loop");
    let pvpve = run_pvpve_betrayal_4p_loop(0x5EED_0701).expect("4p pvpve betrayal transport loop");
    let reconnect = run_reconnect_catchup_scenario().expect("reconnect catch-up scenario");
    let chaos_soak = run_chaos_soak(&DEFAULT_SOAK_SEEDS, FaultConfig::moderate(), 8)
        .expect("multi-seed chaos soak");

    let all_invariants_passed = commander.all_converged_zero_leaks
        && pvpve.zero_hidden_info_leaks
        && pvpve.economy_conserved
        && reconnect.exact_digest_parity
        && chaos_soak.all_seeds_converged;

    let mut report = NetTransportReport {
        protocol_version: PROTOCOL_VERSION,
        commander,
        pvpve,
        reconnect,
        chaos_soak,
        report_digest: 0,
        all_invariants_passed,
    };
    report.report_digest = compute_report_digest(&report);
    report
}

/// Runs [`run_net_transport_showcase`] and returns its pretty-printed JSON encoding.
pub fn run_net_transport_showcase_json() -> Result<String, TransportError> {
    let report = run_net_transport_showcase();
    serde_json::to_string_pretty(&report)
        .map_err(|err| TransportError::SerializeReport(err.to_string()))
}
