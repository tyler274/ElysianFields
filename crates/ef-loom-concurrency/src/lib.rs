#![forbid(unsafe_code)]
//! Lock-free and async concurrency primitives verified with Loom 0.7 (futures) and Miri.

pub mod asset_stream;
pub mod betrayal_and_subgame;
pub mod dual_tlas;
pub mod epoch_slot_and_backpressure_bounds;
pub mod fence_lru;
pub mod gpu_handoff;
pub mod net_handoff;
mod sync;
pub mod ui_arbiter;

use serde::{Deserialize, Serialize};

pub use asset_stream::{
    AssetHandle, AssetPayload, AssetResidencySlot, AssetStreamError, AssetStreamMetrics,
    WaitReadyFuture, pack_residency_state, unpack_residency_state,
};
pub use betrayal_and_subgame::{
    CurrencyWarsEscrowAuction, ESCROW_AUCTION_SEATS, EscrowAuctionError, EscrowAuctionSnapshot,
    HeelTurnViewPublisher, HeelTurnViewSnapshot, SubgameBarrierError, SubgameBarrierSnapshot,
    SubgameFrameGuard, SubgameGenBarrier, WaitAuctionSettledFuture, WaitHeelTurnRevealFuture,
    WaitSubgameUnwindFuture, compute_heel_turn_checksum,
};
pub use dual_tlas::{
    DualTlasError, DualTlasMetrics, DualTlasSwap, TlasReadLease, TlasSnapshot,
    WaitTlasGenerationFuture, compute_tlas_checksum,
};
pub use epoch_slot_and_backpressure_bounds::{
    BackpressureState, BackpressureWatermarks, DEFAULT_BACKPRESSURE_QUEUE_CAP,
    DEFAULT_EPOCH_SLOT_COUNT, EnqueueOutcome, MAX_BACKPRESSURE_QUEUE_CAP, MAX_EPOCH_SLOT_COUNT,
    MIN_BACKPRESSURE_QUEUE_CAP, QueueFlowAccounting, QueueFlowError,
    clamp_backpressure_watermarks_pure, clamp_epoch_slot_count_pure, clamp_queue_capacity_pure,
    classify_backpressure_pure, epoch_slot_index_pure, next_epoch_slot_index_pure,
    step_dequeue_one_pure, step_enqueue_pure,
};
pub use fence_lru::{
    EvictedSlot, FENCE_LRU_SLOT_COUNT, FenceLruError, FenceLruMetrics, FencePinnedLruCache,
    WaitEvictFuture,
};
pub use gpu_handoff::{
    AcquirePermitFuture, GpuFrameRing, GpuFrameSlot, GpuHandoffError, GpuHandoffMetrics,
    RecvFrameFuture, StagingPermit, compute_frame_checksum,
};
pub use net_handoff::{
    NetHandoffError, NetHandoffMetrics, RecvCommandFuture, SeatCommand, SeatCommandQueue,
    SendCommandFuture,
};
pub use ui_arbiter::{
    TransitionGuard, UiArbiterError, UiArbiterMetrics, UiMode, UiModeArbiter, UiModeSnapshot,
    WaitSettledFuture, is_valid_ui_transition,
};

/// Number of Loom model-checked concurrency tests defined in this crate (pre-G50 baseline).
pub const LOOM_MODEL_COUNT: usize = 12;

/// Number of async `loom::future::block_on` tests included in [`LOOM_MODEL_COUNT`].
pub const LOOM_ASYNC_FUTURE_COUNT: usize = 7;

/// Number of new Loom model-checked concurrency tests introduced in G50 (FV6).
pub const LOOM_FV6_MODEL_COUNT: usize = 3;

/// Number of new async `loom::future::block_on` tests introduced in G50 (FV6).
pub const LOOM_FV6_ASYNC_FUTURE_COUNT: usize = 3;

/// Total number of Loom model-checked concurrency tests across the crate (`15`).
pub const LOOM_TOTAL_MODEL_COUNT: usize = LOOM_MODEL_COUNT + LOOM_FV6_MODEL_COUNT;

/// Total number of async `loom::future::block_on` tests across the crate (`10`).
pub const LOOM_TOTAL_ASYNC_FUTURE_COUNT: usize =
    LOOM_ASYNC_FUTURE_COUNT + LOOM_FV6_ASYNC_FUTURE_COUNT;

/// Deterministic summary emitted by [`run_loom_concurrency_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoomAuditReport {
    pub loom_model_count: usize,
    pub async_future_test_count: usize,
    pub unsafe_blocks: usize,
    pub gpu_handoff: GpuHandoffMetrics,
    pub net_handoff: NetHandoffMetrics,
    pub asset_stream: AssetStreamMetrics,
    pub ui_arbiter: UiArbiterMetrics,
    pub all_invariants_passed: bool,
    pub digest: u64,
}

/// Folds a `u64` into an FNV-1a hash using `ef-core`.
fn mix_u64(hash: &mut u64, value: u64) {
    *hash = ef_core::digest::fnv1a_64_update(*hash, &value.to_le_bytes());
}

/// Runs a deterministic end-to-end showcase exercising all four concurrency primitives.
pub fn run_loom_concurrency_showcase() -> LoomAuditReport {
    // 1. GPU handoff ring + cancel-safe permit reclaim
    let gpu = GpuFrameRing::new(4, 2).expect("valid power-of-two capacity");
    let cancelled_permit = gpu.try_acquire_permit(4096).expect("permit available");
    drop(cancelled_permit);
    for idx in 1..=3_u64 {
        let permit = gpu.try_acquire_permit(1024 * idx).expect("permit");
        permit
            .commit(GpuFrameSlot::new(idx, idx * 10, 1024 * idx))
            .expect("commit succeeds");
        let popped = gpu.try_pop().expect("frame available");
        debug_assert!(popped.is_intact());
    }
    gpu.close();
    let gpu_handoff = gpu.metrics();

    // 2. Network seat command queue + abrupt disconnect drain
    let net = SeatCommandQueue::new(1, 4).expect("valid capacity");
    net.try_enqueue(SeatCommand::new(1, 1, 101)).expect("cmd 1");
    net.try_enqueue(SeatCommand::new(1, 2, 102)).expect("cmd 2");
    let first = net.try_dequeue().expect("first cmd");
    debug_assert_eq!(first.seq, 1);
    let drained = net.disconnect_and_drain();
    debug_assert_eq!(drained.len(), 1);
    let _ = net.try_enqueue(SeatCommand::new(1, 3, 103));
    let net_handoff = net.metrics();

    // 3. Asset streaming residency handle + recycle
    let slot = AssetResidencySlot::new();
    let h1 = slot.begin_load(42).expect("begin load gen 1");
    slot.publish(h1, 7).expect("publish gen 1");
    let p1 = slot.try_read(h1).expect("read gen 1");
    debug_assert_eq!(p1.version_tag, 7);
    let gen2 = slot.recycle(h1.generation).expect("recycle gen 1");
    let _ = slot.try_read(h1);
    let h2 = slot.begin_load(42).expect("begin load gen 2");
    debug_assert_eq!(h2.generation, gen2);
    slot.publish(h2, 8).expect("publish gen 2");
    let asset_stream = slot.metrics();

    // 4. UI mode arbiter + cancel rollback + committed transition
    let arbiter = UiModeArbiter::new(UiMode::Title);
    let aborted = arbiter.begin_transition(UiMode::Lobby).expect("begin");
    let _ = arbiter.request_cancel_or_pause();
    let _ = aborted.commit();
    let committed = arbiter
        .begin_transition(UiMode::ActiveMatch)
        .expect("begin match");
    let _ = committed.commit().expect("commit match");
    let _ = arbiter.request_cancel_or_pause();
    let ui_arbiter = arbiter.metrics();

    let all_invariants_passed = gpu_handoff.in_flight_permits == 0
        && gpu_handoff.available_permits == gpu_handoff.max_permits
        && gpu_handoff.published_frames == gpu_handoff.consumed_frames
        && gpu_handoff.completed_fence == 30
        && net_handoff.disconnected
        && net_handoff.drained_on_disconnect == 1
        && net_handoff.rejected_after_disconnect == 1
        && asset_stream.generation == 2
        && asset_stream.ready
        && asset_stream.stale_rejections == 1
        && ui_arbiter.mode == UiMode::Paused
        && !ui_arbiter.transitioning
        && ui_arbiter.transitions_rolled_back == 1
        && ui_arbiter.transitions_committed == 1;

    let mut hash = ef_core::digest::FNV1A_OFFSET_BASIS_64;
    mix_u64(&mut hash, LOOM_MODEL_COUNT as u64);
    mix_u64(&mut hash, LOOM_ASYNC_FUTURE_COUNT as u64);
    mix_u64(&mut hash, gpu_handoff.completed_fence);
    mix_u64(&mut hash, gpu_handoff.cancelled_permits);
    mix_u64(&mut hash, net_handoff.drained_on_disconnect);
    mix_u64(&mut hash, net_handoff.rejected_after_disconnect);
    mix_u64(&mut hash, asset_stream.generation);
    mix_u64(&mut hash, asset_stream.stale_rejections);
    mix_u64(&mut hash, ui_arbiter.epoch);
    mix_u64(&mut hash, ui_arbiter.mode as u64);

    LoomAuditReport {
        loom_model_count: LOOM_MODEL_COUNT,
        async_future_test_count: LOOM_ASYNC_FUTURE_COUNT,
        unsafe_blocks: 0,
        gpu_handoff,
        net_handoff,
        asset_stream,
        ui_arbiter,
        all_invariants_passed,
        digest: hash,
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;
    use crate::sync::block_on_local;

    #[test]
    fn gpu_ring_rejects_invalid_capacity() {
        assert_eq!(
            GpuFrameRing::new(0, 1).unwrap_err(),
            GpuHandoffError::CapacityMustBePowerOfTwo(0)
        );
        assert_eq!(
            GpuFrameRing::new(3, 1).unwrap_err(),
            GpuHandoffError::CapacityMustBePowerOfTwo(3)
        );
    }

    #[test]
    fn gpu_ring_fifo_order_and_checksum_integrity() {
        let ring = GpuFrameRing::new(4, 4).unwrap();
        for i in 1..=4_u64 {
            let permit = ring.try_acquire_permit(256 * i).unwrap();
            assert_eq!(permit.slot_bytes(), 256 * i);
            permit
                .commit(GpuFrameSlot::new(i, i * 100, 256 * i))
                .unwrap();
        }
        assert_eq!(ring.len(), 4);
        assert_eq!(
            ring.try_push(GpuFrameSlot::new(5, 500, 128)).unwrap_err(),
            GpuHandoffError::RingFull
        );
        for i in 1..=4_u64 {
            let frame = ring.try_pop().unwrap();
            assert!(frame.is_intact());
            assert_eq!(frame.frame_index, i);
            assert_eq!(frame.fence_value, i * 100);
        }
        assert!(ring.is_empty());
        assert_eq!(ring.completed_fence(), 400);
    }

    #[test]
    fn gpu_staging_permit_drop_and_cancel_reclaim_capacity() {
        let ring = GpuFrameRing::new(2, 1).unwrap();
        let p1 = ring.try_acquire_permit(512).unwrap();
        assert_eq!(
            ring.try_acquire_permit(512).unwrap_err(),
            GpuHandoffError::NoStagingPermits
        );
        drop(p1);
        let p2 = ring.try_acquire_permit(512).unwrap();
        p2.cancel();
        let m = ring.metrics();
        assert_eq!(m.available_permits, 1);
        assert_eq!(m.in_flight_permits, 0);
        assert_eq!(m.cancelled_permits, 2);
        assert_eq!(m.acquired_permits, m.released_permits);
    }

    #[test]
    fn gpu_ring_async_recv_and_close_drain() {
        let ring = GpuFrameRing::new(2, 2).unwrap();
        let prod = ring.clone();
        let handle = std::thread::spawn(move || {
            block_on_local(async {
                let p1 = prod.acquire_permit(128).await.unwrap();
                p1.commit(GpuFrameSlot::new(1, 11, 128)).unwrap();
                let p2 = prod.acquire_permit(256).await.unwrap();
                p2.commit(GpuFrameSlot::new(2, 22, 256)).unwrap();
                prod.close();
            });
        });

        let received = block_on_local(async {
            let mut out = Vec::new();
            while let Some(frame) = ring.recv_frame().await {
                assert!(frame.is_intact());
                out.push(frame.frame_index);
            }
            out
        });
        handle.join().unwrap();
        assert_eq!(received, vec![1, 2]);
        assert!(ring.is_closed());
    }

    #[test]
    fn net_queue_rejects_zero_capacity_and_enforces_bound() {
        assert_eq!(
            SeatCommandQueue::new(0, 0).unwrap_err(),
            NetHandoffError::ZeroCapacity
        );
        let q = SeatCommandQueue::new(2, 2).unwrap();
        q.try_enqueue(SeatCommand::new(2, 1, 10)).unwrap();
        q.try_enqueue(SeatCommand::new(2, 2, 20)).unwrap();
        assert_eq!(
            q.try_enqueue(SeatCommand::new(2, 3, 30)).unwrap_err(),
            NetHandoffError::QueueFull { capacity: 2 }
        );
        assert_eq!(q.try_dequeue().unwrap().seq, 1);
        assert_eq!(q.try_dequeue().unwrap().seq, 2);
        assert_eq!(q.metrics().peak_depth, 2);
        assert_eq!(q.metrics().rejected_full, 1);
    }

    #[test]
    fn net_queue_disconnect_drains_and_rejects_new_commands() {
        let q = SeatCommandQueue::new(3, 4).unwrap();
        q.try_enqueue(SeatCommand::new(3, 10, 1)).unwrap();
        q.try_enqueue(SeatCommand::new(3, 11, 2)).unwrap();
        let drained = q.disconnect_and_drain();
        assert_eq!(drained.iter().map(|c| c.seq).collect::<Vec<_>>(), [10, 11]);
        assert!(q.is_empty());
        assert_eq!(
            q.try_enqueue(SeatCommand::new(3, 12, 3)).unwrap_err(),
            NetHandoffError::SeatDisconnected { seat_id: 3 }
        );
        let m = q.metrics();
        assert!(m.disconnected);
        assert_eq!(m.drained_on_disconnect, 2);
        assert_eq!(m.rejected_after_disconnect, 1);
    }

    #[test]
    fn net_queue_async_send_and_recv_with_mark_disconnected() {
        let q = SeatCommandQueue::new(1, 2).unwrap();
        let sender = q.clone();
        let tx = std::thread::spawn(move || {
            block_on_local(async {
                for seq in 1..=4_u64 {
                    sender
                        .send(SeatCommand::new(1, seq, seq as u32))
                        .await
                        .unwrap();
                }
                sender.mark_disconnected();
            });
        });
        let seen = block_on_local(async {
            let mut out = Vec::new();
            while let Some(cmd) = q.recv().await {
                out.push(cmd.seq);
            }
            out
        });
        tx.join().unwrap();
        assert_eq!(seen, vec![1, 2, 3, 4]);
    }

    #[test]
    fn asset_stream_pack_unpack_roundtrip_and_overflow() {
        let word = pack_residency_state(42, true, false).unwrap();
        assert_eq!(unpack_residency_state(word), (42, true, false));
        assert_eq!(
            pack_residency_state(0, false, false).unwrap_err(),
            AssetStreamError::GenerationOverflow
        );
        assert_eq!(
            pack_residency_state(u64::MAX, false, false).unwrap_err(),
            AssetStreamError::GenerationOverflow
        );
    }

    #[test]
    fn asset_stream_rejects_stale_publish_and_aba_read() {
        let slot = AssetResidencySlot::new();
        let h1 = slot.begin_load(7).unwrap();
        assert_eq!(slot.begin_load(7).unwrap_err(), AssetStreamError::SlotBusy);
        let gen2 = slot.recycle(h1.generation).unwrap();
        assert_eq!(gen2, 2);
        assert_eq!(
            slot.publish(h1, 99).unwrap_err(),
            AssetStreamError::StaleHandle {
                expected_gen: 1,
                current_gen: 2
            }
        );
        let h2 = slot.begin_load(7).unwrap();
        slot.publish(h2, 100).unwrap();
        assert_eq!(slot.try_read(h1), None);
        assert_eq!(slot.try_read(h2).unwrap().version_tag, 100);
        assert_eq!(
            slot.recycle(1).unwrap_err(),
            AssetStreamError::StaleHandle {
                expected_gen: 1,
                current_gen: 2
            }
        );
    }

    #[test]
    fn asset_stream_async_wait_ready_resolves_or_reports_stale() {
        let slot = AssetResidencySlot::new();
        let h1 = slot.begin_load(9).unwrap();
        let loader = slot.clone();
        let th = std::thread::spawn(move || {
            loader.publish(h1, 555).unwrap();
        });
        let payload = block_on_local(slot.wait_ready(h1)).unwrap();
        th.join().unwrap();
        assert_eq!(payload.version_tag, 555);

        let h2_gen = slot.recycle(h1.generation).unwrap();
        let h2 = slot.begin_load(9).unwrap();
        assert_eq!(h2.generation, h2_gen);
        let recycler = slot.clone();
        let th2 = std::thread::spawn(move || {
            let _ = recycler.recycle(h2.generation);
        });
        let res = block_on_local(slot.wait_ready(h2));
        th2.join().unwrap();
        assert_eq!(
            res.unwrap_err(),
            AssetStreamError::StaleHandle {
                expected_gen: 2,
                current_gen: 3
            }
        );
    }

    #[test]
    fn ui_arbiter_rejects_illegal_and_overlapping_transitions() {
        let arbiter = UiModeArbiter::new(UiMode::Boot);
        assert_eq!(
            arbiter.begin_transition(UiMode::ActiveMatch).unwrap_err(),
            UiArbiterError::IllegalTransition {
                from: UiMode::Boot,
                target: UiMode::ActiveMatch
            }
        );
        let guard = arbiter.begin_transition(UiMode::Title).unwrap();
        assert_eq!(
            arbiter.begin_transition(UiMode::Shutdown).unwrap_err(),
            UiArbiterError::TransitionInProgress
        );
        let snap = guard.commit().unwrap();
        assert_eq!(snap.mode, UiMode::Title);
        assert!(!snap.transitioning);
    }

    #[test]
    fn ui_arbiter_drop_guard_rolls_back_cleanly() {
        let arbiter = UiModeArbiter::new(UiMode::Lobby);
        {
            let guard = arbiter.begin_transition(UiMode::ActiveMatch).unwrap();
            assert_eq!(guard.from_mode(), UiMode::Lobby);
            assert_eq!(guard.target_mode(), UiMode::ActiveMatch);
            assert!(arbiter.snapshot().transitioning);
        }
        let snap = arbiter.snapshot();
        assert_eq!(snap.mode, UiMode::Lobby);
        assert!(!snap.transitioning);
        assert!(!snap.cancel_requested);
        assert_eq!(arbiter.metrics().transitions_rolled_back, 1);
    }

    #[test]
    fn ui_arbiter_cancel_beats_commit_and_pause_interrupts_match() {
        let arbiter = UiModeArbiter::new(UiMode::Title);
        let g = arbiter.begin_transition(UiMode::ActiveMatch).unwrap();
        let cancel_snap = arbiter.request_cancel_or_pause();
        assert!(cancel_snap.cancel_requested);
        assert_eq!(g.commit().unwrap_err(), UiArbiterError::TransitionCancelled);
        assert_eq!(arbiter.snapshot().mode, UiMode::Title);
        assert!(!arbiter.snapshot().transitioning);

        let g2 = arbiter.begin_transition(UiMode::ActiveMatch).unwrap();
        assert_eq!(g2.commit().unwrap().mode, UiMode::ActiveMatch);
        let paused = arbiter.request_cancel_or_pause();
        assert_eq!(paused.mode, UiMode::Paused);
        assert!(!paused.transitioning);
    }

    #[test]
    fn ui_arbiter_async_wait_settled_wakes_on_cancel_rollback() {
        let arbiter = UiModeArbiter::new(UiMode::Lobby);
        let guard = arbiter.begin_transition(UiMode::ActiveMatch).unwrap();
        let active_epoch = guard.epoch();
        let waiter = arbiter.clone();
        let th =
            std::thread::spawn(move || block_on_local(waiter.wait_settled_after(active_epoch)));
        guard.cancel();
        let settled = th.join().unwrap();
        assert_eq!(settled.mode, UiMode::Lobby);
        assert!(!settled.transitioning);
        assert!(settled.epoch > active_epoch);
    }

    #[test]
    fn showcase_report_is_deterministic_and_serde_roundtrips() {
        let r1 = run_loom_concurrency_showcase();
        let r2 = run_loom_concurrency_showcase();
        assert_eq!(r1, r2);
        assert!(r1.all_invariants_passed);
        assert_eq!(r1.unsafe_blocks, 0);
        assert_eq!(r1.loom_model_count, LOOM_MODEL_COUNT);
        assert_eq!(r1.async_future_test_count, LOOM_ASYNC_FUTURE_COUNT);
        let json = serde_json::to_string(&r1).unwrap();
        let decoded: LoomAuditReport = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, r1);
    }

    #[test]
    fn gpu_frame_ring_closed_rejects_permit_without_leak() {
        let ring = GpuFrameRing::new(2, 2).unwrap();
        ring.close();
        assert_eq!(
            ring.try_acquire_permit(64).unwrap_err(),
            GpuHandoffError::Closed
        );
        assert_eq!(ring.metrics().in_flight_permits, 0);
        assert_eq!(ring.metrics().available_permits, 2);
    }

    #[test]
    fn fence_pinned_lru_evicts_only_after_fence_completion() {
        let cache = FencePinnedLruCache::new([10, 20], [1, 2]);
        assert_eq!(cache.try_evict_lru(), None);
        let waiter = cache.clone();
        let th = std::thread::spawn(move || block_on_local(waiter.wait_and_evict()));
        cache.advance_fence(10);
        let evicted = th.join().unwrap();
        assert_eq!(evicted.slot_index, 0);
        assert!(evicted.pinned_until_fence <= evicted.evicted_at_fence);
        let m = cache.metrics();
        assert_eq!(m.occupied_count, 1);
        assert_eq!(m.evicted_count, 1);
        assert_eq!(m.uaf_violations, 0);
    }

    #[test]
    fn dual_tlas_ping_pong_rejects_overwrite_while_lease_held() {
        let tlas = DualTlasSwap::new(32);
        let lease0 = tlas.acquire_front_lease();
        assert!(lease0.snapshot().is_intact());
        assert_eq!(lease0.snapshot().buffer_index, 0);

        let swap1 = tlas.try_publish_and_swap(64).unwrap();
        assert_eq!(swap1.buffer_index, 1);
        assert!(swap1.is_intact());

        assert_eq!(
            tlas.try_publish_and_swap(128).unwrap_err(),
            DualTlasError::BackBufferInUse {
                back_index: 0,
                active_readers: 1
            }
        );
        drop(lease0);
        let swap2 = tlas.try_publish_and_swap(128).unwrap();
        assert_eq!(swap2.buffer_index, 0);
        assert_eq!(swap2.generation, 3);
        assert!(swap2.is_intact());
        let m = tlas.metrics();
        assert_eq!(m.active_readers, 0);
        assert_eq!(m.front_index + m.back_index, 1);
    }

    #[test]
    fn subgame_gen_barrier_enforces_depth_and_unwinds_on_drop() {
        let barrier = SubgameGenBarrier::new(2);
        let g1 = barrier.begin_subgame().unwrap();
        let g2 = barrier.begin_subgame().unwrap();
        assert_eq!(
            barrier.begin_subgame().unwrap_err(),
            SubgameBarrierError::DepthLimitReached { max_depth: 2 }
        );
        assert_eq!(g1.frame_id(), 1);
        assert_eq!(g2.frame_id(), 2);
        assert_eq!(barrier.snapshot().depth, 2);

        let waiter = barrier.clone();
        let th = std::thread::spawn(move || block_on_local(waiter.wait_unwound_to_root(4)));
        drop(g2);
        let snap = g1.unwind();
        assert_eq!(snap.depth, 0);
        let observed = th.join().unwrap();
        assert_eq!(observed.depth, 0);
        assert!(observed.generation >= 4);
    }

    #[test]
    fn escrow_auction_refunds_prior_leader_and_conserves_gold() {
        let auction = CurrencyWarsEscrowAuction::new([20, 20, 20, 20]);
        let initial = auction.snapshot().total_gold();
        let s1 = auction.place_bid(0, 10).unwrap();
        assert_eq!(s1.wallets[0], 10);
        assert_eq!(s1.escrowed[0], 10);
        assert_eq!(s1.total_gold(), initial);

        assert_eq!(
            auction.place_bid(1, 10).unwrap_err(),
            EscrowAuctionError::BidTooLow {
                amount: 10,
                current_high: 10
            }
        );
        let s2 = auction.place_bid(1, 15).unwrap();
        assert_eq!(s2.wallets[0], 20);
        assert_eq!(s2.escrowed[0], 0);
        assert_eq!(s2.wallets[1], 5);
        assert_eq!(s2.escrowed[1], 15);
        assert_eq!(s2.total_gold(), initial);

        let settled = auction.settle();
        assert!(settled.settled);
        assert_eq!(settled.bank, 15);
        assert_eq!(settled.escrowed, [0; ESCROW_AUCTION_SEATS]);
        assert_eq!(settled.total_gold(), initial);
    }

    #[test]
    fn heel_turn_view_publisher_hides_betrayer_until_atomic_reveal() {
        let pub_view = HeelTurnViewPublisher::new(200, 3);
        let pre = pub_view.current_view();
        assert!(pre.is_intact());
        assert!(!pre.triggered);
        assert_eq!(pre.revealed_betrayer, None);

        let waiter = pub_view.clone();
        let th = std::thread::spawn(move || block_on_local(waiter.wait_reveal()));
        let published = pub_view.publish_reveal(100);
        assert!(published.is_intact());
        assert!(published.triggered);
        assert_eq!(published.revealed_betrayer, Some(3));
        assert_eq!(published.vault, 100);

        let seen = th.join().unwrap();
        assert!(seen.is_intact());
        assert_eq!(seen, published);
    }
}

#[cfg(all(loom, test))]
mod loom_tests {
    use super::*;
    use loom::future::block_on;
    use loom::thread;

    #[test]
    fn loom_gpu_ring_spsc_no_torn_reads() {
        loom::model(|| {
            let ring = GpuFrameRing::new(2, 2).unwrap();
            let prod = ring.clone();
            let tx = thread::spawn(move || {
                let mut idx = 1_u64;
                while idx <= 2 {
                    if let Ok(permit) = prod.try_acquire_permit(idx * 64) {
                        if permit
                            .commit(GpuFrameSlot::new(idx, idx * 10, idx * 64))
                            .is_ok()
                        {
                            idx += 1;
                        }
                    } else {
                        thread::yield_now();
                    }
                }
            });

            let mut received = Vec::new();
            while received.len() < 2 {
                if let Some(frame) = ring.try_pop() {
                    assert!(frame.is_intact(), "torn GPU frame read detected");
                    received.push(frame.frame_index);
                } else {
                    thread::yield_now();
                }
            }
            tx.join().unwrap();
            assert_eq!(received, vec![1, 2]);
            assert_eq!(ring.completed_fence(), 20);
            assert_eq!(ring.metrics().in_flight_permits, 0);
        });
    }

    #[test]
    fn loom_gpu_staging_permit_cancel_reclaims() {
        loom::model(|| {
            let ring = GpuFrameRing::new(2, 1).unwrap();
            let p_cancel = ring.clone();
            let p_worker = ring.clone();

            let t1 = thread::spawn(move || {
                block_on(async {
                    if let Ok(permit) = p_cancel.acquire_permit(128).await {
                        // Simulate async task cancellation before commit.
                        drop(permit);
                    }
                });
            });

            let t2 = thread::spawn(move || {
                block_on(async {
                    let permit = p_worker.acquire_permit(256).await.unwrap();
                    permit
                        .commit(GpuFrameSlot::new(1, 7, 256))
                        .expect("commit succeeds");
                });
            });

            t1.join().unwrap();
            t2.join().unwrap();

            let frame = block_on(ring.recv_frame()).unwrap();
            assert!(frame.is_intact());
            assert_eq!(frame.frame_index, 1);
            let m = ring.metrics();
            assert_eq!(m.available_permits, 1);
            assert_eq!(m.in_flight_permits, 0);
            assert_eq!(m.acquired_permits, m.released_permits);
        });
    }

    #[test]
    fn loom_gpu_ring_async_no_lost_wakeup() {
        loom::model(|| {
            let ring = GpuFrameRing::new(2, 2).unwrap();
            let prod = ring.clone();

            let tx = thread::spawn(move || {
                let p = prod.try_acquire_permit(512).unwrap();
                p.commit(GpuFrameSlot::new(1, 99, 512)).unwrap();
                prod.close();
            });

            let out = block_on(async {
                let mut frames = Vec::new();
                while let Some(frame) = ring.recv_frame().await {
                    assert!(frame.is_intact());
                    frames.push(frame.frame_index);
                }
                frames
            });

            tx.join().unwrap();
            assert_eq!(out, vec![1]);
            assert_eq!(ring.metrics().in_flight_permits, 0);
        });
    }

    #[test]
    fn loom_net_queue_fifo_and_bounded() {
        loom::model(|| {
            let q = SeatCommandQueue::new(1, 2).unwrap();
            let prod = q.clone();

            let tx = thread::spawn(move || {
                let mut seq = 1_u64;
                while seq <= 2 {
                    match prod.try_enqueue(SeatCommand::new(1, seq, seq as u32)) {
                        Ok(()) => seq += 1,
                        Err(NetHandoffError::QueueFull { .. }) => thread::yield_now(),
                        Err(other) => panic!("unexpected enqueue error: {other}"),
                    }
                }
            });

            let mut out = Vec::new();
            while out.len() < 2 {
                if let Some(cmd) = q.try_dequeue() {
                    out.push(cmd.seq);
                } else {
                    thread::yield_now();
                }
            }
            tx.join().unwrap();
            assert_eq!(out, vec![1, 2]);
            assert!(q.metrics().peak_depth <= 2);
        });
    }

    #[test]
    fn loom_net_queue_async_disconnect_drain_and_reject() {
        loom::model(|| {
            let q = SeatCommandQueue::new(2, 2).unwrap();
            let prod = q.clone();
            let disc = q.clone();

            let t_prod = thread::spawn(move || {
                let _ = prod.try_enqueue(SeatCommand::new(2, 1, 10));
            });

            let t_disc = thread::spawn(move || {
                let drained = disc.disconnect_and_drain();
                for cmd in &drained {
                    assert_eq!(cmd.seat_id, 2);
                }
                assert_eq!(
                    disc.try_enqueue(SeatCommand::new(2, 99, 99)).unwrap_err(),
                    NetHandoffError::SeatDisconnected { seat_id: 2 }
                );
                drained.len()
            });

            let received = block_on(async {
                let mut count = 0usize;
                while q.recv().await.is_some() {
                    count += 1;
                }
                count
            });

            t_prod.join().unwrap();
            let drained_count = t_disc.join().unwrap();
            assert!(received + drained_count <= 1);
            assert!(q.is_disconnected());
            assert!(q.is_empty());
        });
    }

    #[test]
    fn loom_net_queue_async_mark_disconnected_drains_fifo() {
        loom::model(|| {
            let q = SeatCommandQueue::new(3, 2).unwrap();
            let prod = q.clone();

            let tx = thread::spawn(move || {
                prod.try_enqueue(SeatCommand::new(3, 1, 1)).unwrap();
                prod.mark_disconnected();
            });

            let seen = block_on(async {
                let mut out = Vec::new();
                while let Some(cmd) = q.recv().await {
                    out.push(cmd.seq);
                }
                out
            });

            tx.join().unwrap();
            assert_eq!(seen, vec![1]);
            assert!(q.is_disconnected());
        });
    }

    #[test]
    fn loom_asset_stream_no_stale_read_on_recycle() {
        loom::model(|| {
            let slot = AssetResidencySlot::new();
            let h1 = slot.begin_load(5).unwrap();
            slot.publish(h1, 100).unwrap();

            let recycler = slot.clone();
            let t_recycle = thread::spawn(move || {
                let next_gen = recycler.recycle(h1.generation).unwrap();
                let h2 = recycler.begin_load(5).unwrap();
                assert_eq!(h2.generation, next_gen);
                recycler.publish(h2, 200).unwrap();
            });

            if let Some(payload) = slot.try_read(h1) {
                assert_eq!(payload.generation, 1);
                assert_eq!(payload.version_tag, 100);
            }

            t_recycle.join().unwrap();
            assert_eq!(slot.try_read(h1), None);
        });
    }

    #[test]
    fn loom_asset_stream_async_wait_ready_and_recycle() {
        loom::model(|| {
            let slot = AssetResidencySlot::new();
            let h1 = slot.begin_load(8).unwrap();
            let actor = slot.clone();

            let t_actor = thread::spawn(move || {
                let _ = actor.recycle(h1.generation);
            });

            let res = block_on(slot.wait_ready(h1));
            t_actor.join().unwrap();

            match res {
                Ok(payload) => assert_eq!(payload.generation, h1.generation),
                Err(AssetStreamError::StaleHandle {
                    expected_gen,
                    current_gen,
                }) => {
                    assert_eq!(expected_gen, 1);
                    assert_eq!(current_gen, 2);
                }
                Err(other) => panic!("unexpected error: {other}"),
            }
        });
    }

    #[test]
    fn loom_ui_arbiter_cancel_beats_commit_no_torn_state() {
        loom::model(|| {
            let arbiter = UiModeArbiter::new(UiMode::Title);
            let canceller = arbiter.clone();

            let g = arbiter.begin_transition(UiMode::ActiveMatch).unwrap();
            let t_cancel = thread::spawn(move || {
                let _ = canceller.request_cancel_or_pause();
            });

            let outcome = g.commit();
            t_cancel.join().unwrap();

            let snap = arbiter.snapshot();
            assert!(!snap.transitioning, "torn transitioning state");
            match outcome {
                Ok(committed) => {
                    assert_eq!(committed.mode, UiMode::ActiveMatch);
                    assert!(matches!(snap.mode, UiMode::ActiveMatch | UiMode::Paused));
                }
                Err(UiArbiterError::TransitionCancelled) => {
                    assert_eq!(snap.mode, UiMode::Title);
                }
                Err(other) => panic!("unexpected commit error: {other}"),
            }
        });
    }

    #[test]
    fn loom_ui_arbiter_drop_guard_rolls_back_and_wakes_waiter() {
        loom::model(|| {
            let arbiter = UiModeArbiter::new(UiMode::Lobby);
            let guard = arbiter.begin_transition(UiMode::ActiveMatch).unwrap();
            let active_epoch = guard.epoch();
            let waiter = arbiter.clone();

            let t_wait = thread::spawn(move || block_on(waiter.wait_settled_after(active_epoch)));

            // Simulate async task cancellation dropping TransitionGuard before commit.
            drop(guard);

            let settled = t_wait.join().unwrap();
            assert_eq!(settled.mode, UiMode::Lobby);
            assert!(!settled.transitioning);
            assert!(!settled.cancel_requested);
            assert!(settled.epoch > active_epoch);
        });
    }

    #[test]
    fn loom_fence_pinned_lru_eviction_no_uaf() {
        loom::model(|| {
            let cache = FencePinnedLruCache::new([10, 20], [1, 2]);
            let gpu = cache.clone();

            let t_gpu = thread::spawn(move || {
                let _ = gpu.pin_slot(1, 25, 3);
                gpu.advance_fence(10);
            });

            let evicted = block_on(cache.wait_and_evict());
            t_gpu.join().unwrap();

            assert_eq!(evicted.slot_index, 0);
            assert!(
                evicted.pinned_until_fence <= evicted.evicted_at_fence,
                "UAF detected: evicted slot pinned past completed fence"
            );
            let m = cache.metrics();
            assert_eq!(m.occupied_count, 1);
            assert_eq!(m.evicted_count, 1);
            assert_eq!(m.uaf_violations, 0);
        });
    }

    #[test]
    fn loom_dual_tlas_ping_pong_swap_conservation() {
        loom::model(|| {
            let tlas = DualTlasSwap::new(32);
            let lease0 = tlas.acquire_front_lease();
            assert_eq!(lease0.snapshot().buffer_index, 0);
            assert!(lease0.snapshot().is_intact());

            let builder = tlas.clone();
            let t_build = thread::spawn(move || {
                let first = builder.try_publish_and_swap(64).expect("back 1 free");
                assert_eq!(first.buffer_index, 1);
                assert!(first.is_intact());
                builder.try_publish_and_swap(128)
            });

            let observed = block_on(tlas.wait_for_generation(2));
            assert!(observed.is_intact());
            assert!(observed.generation >= 2);
            assert!(lease0.snapshot().is_intact());
            drop(lease0);

            let second = t_build.join().unwrap();
            match second {
                Ok(snap) => {
                    assert_eq!(snap.buffer_index, 0);
                    assert_eq!(snap.generation, 3);
                    assert_eq!(snap.instance_count, 128);
                    assert!(snap.is_intact());
                }
                Err(DualTlasError::BackBufferInUse {
                    back_index,
                    active_readers,
                }) => {
                    assert_eq!(back_index, 0);
                    assert_eq!(active_readers, 1);
                }
            }

            let m = tlas.metrics();
            assert_eq!(m.active_readers, 0);
            assert_eq!(m.front_index + m.back_index, 1);
            assert!(m.front_snapshot.is_intact());
        });
    }

    #[test]
    fn loom_subgame_gen_barrier_async_unwind_no_lost_wakeup() {
        loom::model(|| {
            let barrier = SubgameGenBarrier::new(2);
            let outer = barrier.begin_subgame().unwrap();
            let nested = barrier.begin_subgame().unwrap();
            let target_gen = nested.generation() + 2;

            let unlocker = barrier.clone();
            let t_unwind = thread::spawn(move || {
                // Verify depth limit holds while both guards are live.
                assert_eq!(
                    unlocker.begin_subgame().unwrap_err(),
                    SubgameBarrierError::DepthLimitReached { max_depth: 2 }
                );
                // Drop nested frame to model cancellation unwind, then explicitly unwind outer.
                drop(nested);
                let _ = outer.unwind();
            });

            let root = block_on(barrier.wait_unwound_to_root(target_gen));
            t_unwind.join().unwrap();

            assert_eq!(root.depth, 0);
            assert_eq!(root.active_frames, 0);
            assert!(root.generation >= target_gen);
        });
    }

    #[test]
    fn loom_currency_wars_escrow_auction_no_double_spend() {
        loom::model(|| {
            let auction = CurrencyWarsEscrowAuction::new([20, 20, 10, 10]);
            let initial_total = auction.snapshot().total_gold();

            let b0 = auction.clone();
            let b1 = auction.clone();
            let t0 = thread::spawn(move || {
                let _ = b0.place_bid(0, 12);
                b0.settle()
            });
            let t1 = thread::spawn(move || {
                let _ = b1.place_bid(1, 15);
            });

            let settled = block_on(auction.wait_settled());
            let settled_from_t0 = t0.join().unwrap();
            t1.join().unwrap();

            assert!(settled.settled);
            assert!(settled_from_t0.settled);
            assert_eq!(settled.total_gold(), initial_total);
            assert_eq!(settled.escrowed, [0; ESCROW_AUCTION_SEATS]);
            assert!(settled.bank <= 15);
            if let Some(winner) = settled.highest_bidder {
                assert!(winner == 0 || winner == 1);
                assert_eq!(settled.bank, settled.highest_bid);
                assert_eq!(settled.wallets[winner], 20 - settled.highest_bid);
            }
        });
    }

    #[test]
    fn loom_heel_turn_view_publish_no_torn_traitor_flag() {
        loom::model(|| {
            let publisher = HeelTurnViewPublisher::new(200, 2);
            let pre = publisher.current_view();
            assert!(pre.is_intact());
            assert!(!pre.triggered);
            assert_eq!(pre.revealed_betrayer, None);

            let revealer = publisher.clone();
            let t_reveal = thread::spawn(move || {
                let snap = revealer.publish_reveal(100);
                assert!(snap.is_intact());
                assert_eq!(snap.revealed_betrayer, Some(2));
            });

            let mid = publisher.current_view();
            assert!(mid.is_intact(), "torn Heel-Turn snapshot detected");
            if mid.triggered {
                assert_eq!(mid.revealed_betrayer, Some(2));
                assert_eq!(mid.vault, 100);
            } else {
                assert_eq!(mid.revealed_betrayer, None);
                assert_eq!(mid.vault, 200);
            }

            let revealed = block_on(publisher.wait_reveal());
            t_reveal.join().unwrap();

            assert!(revealed.is_intact());
            assert!(revealed.triggered);
            assert_eq!(revealed.revealed_betrayer, Some(2));
            assert_eq!(revealed.vault, 100);
            assert!(revealed.generation >= 2);
        });
    }
}
