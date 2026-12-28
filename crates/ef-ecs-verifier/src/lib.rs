#![forbid(unsafe_code)]
//! Static Bevy archetype ECS concurrent and residual-conflict verifier backed by
//! formal archetype ECS operational semantics and type-and-effect invariants.

pub mod archetype_and_invariant_bounds;
pub mod audits;
pub mod model;
pub mod verifier;

use serde::{Deserialize, Serialize};

pub use archetype_and_invariant_bounds::{
    ArchetypeSlotState, DEFAULT_MAX_ARCHETYPE_ENTITIES, ECS_VERIFIER_BOUNDS_KANI_HARNESS_COUNT,
    EcsVerifierBoundsError, INITIAL_ENTITY_GENERATION, InvariantCheckAccounting, InvariantOutcome,
    MAX_ARCHETYPE_ENTITIES, MIN_ARCHETYPE_ENTITIES, clamp_archetype_capacity, clamp_u64,
    next_entity_generation_checked, validate_archetype_entity_count, validate_invariant_accounting,
};
pub use audits::{build_ef_render_graph_schedule, build_live_client_loop_schedule};
pub use model::{
    ArchetypeId, BevyEcsProbeSummary, ConflictKind, ConflictReport, DeferredEventKind,
    DeferredEventSpec, ScheduleSpec, ScheduleStep, ScheduleVerificationReport, ScheduledWave,
    SyncBarrierSpec, SystemAccessSpec, VerifierError, WavePlan,
};
pub use verifier::{
    materialize_wave_plan, partition_into_waves, run_bevy_ecs_soundness_probe, verify_schedule,
};

/// Consolidated deterministic showcase readiness report produced by
/// [`run_ecs_verifier_showcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcsVerifierShowcaseReport {
    /// Verification report for the modeled 6-stage `EfRenderGraph`.
    pub render_graph_audit: ScheduleVerificationReport,
    /// Verification report for the modeled 10-screen `ef-live-client-loop` FSM.
    pub live_client_loop_audit: ScheduleVerificationReport,
    /// Verification report proving the residual-conflict detector catches unsynced dirty reads.
    pub synthetic_residual_conflict_probe: ScheduleVerificationReport,
    /// Whether both production-modeled schedules passed with zero conflicts and verified waves.
    pub all_production_audits_sound: bool,
    /// Whether the negative residual-conflict probe caught the injected `R & D != empty` hazard.
    pub residual_detector_verified: bool,
    /// Deterministic FNV-1a 64-bit digest summarizing the full showcase report.
    pub report_digest: u64,
}

/// Run the deterministic static ECS verifier showcase covering:
/// 1. The 6-stage `EfRenderGraph` schedule audit.
/// 2. The 10-screen `ef-live-client-loop` FSM schedule audit.
/// 3. A negative residual-conflict probe confirming `R & D != empty` detection and
///    automatic wave-partition remediation.
#[must_use]
pub fn run_ecs_verifier_showcase() -> EcsVerifierShowcaseReport {
    let render_graph_audit = verify_schedule(&build_ef_render_graph_schedule())
        .expect("modeled EfRenderGraph schedule must be structurally valid");
    let live_client_loop_audit = verify_schedule(&build_live_client_loop_schedule())
        .expect("modeled live client loop schedule must be structurally valid");

    let synthetic_unsynced = ScheduleSpec::new("synthetic_residual_probe")
        .with_system(
            SystemAccessSpec::new("spawn_card_proxies")
                .with_writes(["command_queue_state"])
                .with_deferred(DeferredEventKind::Create, "card_proxy_entities"),
        )
        .with_system(
            SystemAccessSpec::new("read_card_proxies_without_sync")
                .with_reads(["card_proxy_entities"])
                .with_writes(["frame_snapshot"]),
        );
    let synthetic_residual_conflict_probe =
        verify_schedule(&synthetic_unsynced).expect("synthetic probe must be structurally valid");

    let all_production_audits_sound = render_graph_audit.is_sound
        && render_graph_audit.wave_plan_verified_sound
        && live_client_loop_audit.is_sound
        && live_client_loop_audit.wave_plan_verified_sound;

    let residual_detector_verified = !synthetic_residual_conflict_probe.is_sound
        && synthetic_residual_conflict_probe
            .residual_conflicts
            .iter()
            .any(|c| c.kind == ConflictKind::ResidualDirtyRead)
        && synthetic_residual_conflict_probe.wave_plan_verified_sound;

    let mut report_digest = 0xcbf2_9ce4_8422_2325_u64;
    for part in [
        render_graph_audit.digest,
        live_client_loop_audit.digest,
        synthetic_residual_conflict_probe.digest,
        u64::from(all_production_audits_sound),
        u64::from(residual_detector_verified),
    ] {
        for &b in &part.to_le_bytes() {
            report_digest ^= u64::from(b);
            report_digest = report_digest.wrapping_mul(0x0100_0000_01b3_u64);
        }
    }

    EcsVerifierShowcaseReport {
        render_graph_audit,
        live_client_loop_audit,
        synthetic_residual_conflict_probe,
        all_production_audits_sound,
        residual_detector_verified,
        report_digest,
    }
}

/// Serialize [`run_ecs_verifier_showcase`] into a deterministic JSON string.
///
/// # Errors
/// Returns `serde_json::Error` if JSON serialization fails.
pub fn run_ecs_verifier_showcase_json() -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(&run_ecs_verifier_showcase())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ef_bevy_renderer::EfRenderNodeKind;
    use ef_live_client_loop::ClientScreen;

    #[test]
    fn render_graph_6_stage_audit_is_sound_and_covers_all_nodes() {
        let spec = build_ef_render_graph_schedule();
        assert_eq!(spec.systems().count(), EfRenderNodeKind::ALL.len());
        let report = verify_schedule(&spec).expect("render graph verification");
        assert!(report.is_sound, "unexpected conflicts: {report:?}");
        assert!(report.concurrent_conflicts.is_empty());
        assert!(report.residual_conflicts.is_empty());
        assert!(report.wave_plan_verified_sound);
        assert_eq!(report.bevy_probe.system_entities_verified, 6);
        assert_eq!(report.bevy_probe.remaining_dirty_markers, 0);
    }

    #[test]
    fn live_client_loop_10_screen_audit_is_sound_and_covers_all_screens() {
        let spec = build_live_client_loop_schedule();
        assert_eq!(spec.systems().count(), ClientScreen::ALL.len());
        let report = verify_schedule(&spec).expect("live client loop verification");
        assert!(report.is_sound, "unexpected conflicts: {report:?}");
        assert!(report.concurrent_conflicts.is_empty());
        assert!(report.residual_conflicts.is_empty());
        assert!(report.wave_plan_verified_sound);
        assert_eq!(report.bevy_probe.system_entities_verified, 10);
        assert_eq!(report.bevy_probe.remaining_dirty_markers, 0);
    }

    #[test]
    fn detects_residual_dirty_read_before_sync_barrier() {
        let spec = ScheduleSpec::new("unsynced_residual")
            .with_system(
                SystemAccessSpec::new("creator").with_deferred(DeferredEventKind::Create, "units"),
            )
            .with_system(SystemAccessSpec::new("reader").with_reads(["units"]));

        let report = verify_schedule(&spec).expect("verify unsynced");
        assert!(!report.is_sound);
        assert_eq!(report.residual_conflicts.len(), 1);
        assert_eq!(
            report.residual_conflicts[0].kind,
            ConflictKind::ResidualDirtyRead
        );
        assert_eq!(report.residual_conflicts[0].archetype.as_str(), "units");
        assert_eq!(report.residual_conflicts[0].producer, "creator");
        assert_eq!(report.residual_conflicts[0].consumer, "reader");
        assert!(report.wave_plan_verified_sound);
    }

    #[test]
    fn full_sync_barrier_clears_dirty_set_and_eliminates_residual_conflict() {
        let spec = ScheduleSpec::new("synced_residual")
            .with_system(
                SystemAccessSpec::new("creator").with_deferred(DeferredEventKind::Create, "units"),
            )
            .with_sync_barrier(SyncBarrierSpec::full("apply_deferred"))
            .with_system(SystemAccessSpec::new("reader").with_reads(["units"]));

        let report = verify_schedule(&spec).expect("verify synced");
        assert!(report.is_sound);
        assert!(report.residual_conflicts.is_empty());
        assert_eq!(report.bevy_probe.remaining_dirty_markers, 0);
    }

    #[test]
    fn marker_only_barrier_does_not_clear_dirty_set() {
        let spec = ScheduleSpec::new("marker_only")
            .with_system(
                SystemAccessSpec::new("adder")
                    .with_deferred(DeferredEventKind::AddComponent, "shields"),
            )
            .with_sync_barrier(SyncBarrierSpec::marker_only("no_flush"))
            .with_system(SystemAccessSpec::new("shield_reader").with_reads(["shields"]));

        let report = verify_schedule(&spec).expect("verify marker only");
        assert!(!report.is_sound);
        assert_eq!(report.residual_conflicts.len(), 1);
        assert_eq!(
            report.residual_conflicts[0].kind,
            ConflictKind::ResidualDirtyRead
        );
    }

    #[test]
    fn detects_all_four_deferred_event_kinds_in_dirty_set() {
        for kind in [
            DeferredEventKind::Create,
            DeferredEventKind::Destroy,
            DeferredEventKind::AddComponent,
            DeferredEventKind::RemoveComponent,
        ] {
            let spec = ScheduleSpec::new(format!("deferred_{}", kind.rule_label()))
                .with_system(SystemAccessSpec::new("mutator").with_deferred(kind, "cards"))
                .with_system(SystemAccessSpec::new("observer").with_reads(["cards"]));
            let report = verify_schedule(&spec).expect("verify deferred event kind");
            assert!(
                !report.is_sound,
                "expected conflict for {}",
                kind.rule_label()
            );
            assert_eq!(report.residual_conflicts.len(), 1);
            assert!(report.wave_plan.sync_barriers_inserted >= 1);
            assert!(report.wave_plan_verified_sound);
        }
    }

    #[test]
    fn detects_residual_write_after_deferred_dirty_without_sync() {
        let spec = ScheduleSpec::new("residual_write")
            .with_system(
                SystemAccessSpec::new("destroyer")
                    .with_deferred(DeferredEventKind::Destroy, "tokens"),
            )
            .with_system(SystemAccessSpec::new("mutator").with_writes(["tokens"]));

        let report = verify_schedule(&spec).expect("verify residual write");
        assert!(!report.is_sound);
        assert_eq!(report.residual_conflicts.len(), 1);
        assert_eq!(report.residual_conflicts[0].archetype.as_str(), "tokens");
    }

    #[test]
    fn detects_concurrent_read_write_conflict_in_parallel_group() {
        let spec = ScheduleSpec::new("concurrent_rw")
            .with_system(SystemAccessSpec::new("writer").with_writes(["transforms"]))
            .with_system(SystemAccessSpec::new("reader").with_reads(["transforms"]))
            .with_parallel_group(["writer", "reader"]);

        let report = verify_schedule(&spec).expect("verify concurrent rw");
        assert!(!report.is_sound);
        assert_eq!(report.concurrent_conflicts.len(), 1);
        assert_eq!(
            report.concurrent_conflicts[0].kind,
            ConflictKind::ConcurrentReadWrite
        );
        assert_eq!(report.wave_plan.waves.len(), 2);
        assert!(report.wave_plan_verified_sound);
    }

    #[test]
    fn detects_concurrent_write_write_conflict_in_parallel_group() {
        let spec = ScheduleSpec::new("concurrent_ww")
            .with_system(SystemAccessSpec::new("physics").with_writes(["velocities"]))
            .with_system(SystemAccessSpec::new("wind").with_writes(["velocities"]))
            .with_parallel_group(["physics", "wind"]);

        let report = verify_schedule(&spec).expect("verify concurrent ww");
        assert!(!report.is_sound);
        assert_eq!(report.concurrent_conflicts.len(), 1);
        assert_eq!(
            report.concurrent_conflicts[0].kind,
            ConflictKind::ConcurrentWriteWrite
        );
        assert_eq!(report.wave_plan.waves.len(), 2);
        assert!(report.wave_plan_verified_sound);
    }

    #[test]
    fn detects_immediate_structural_mutation_inside_parallel_group() {
        let spec = ScheduleSpec::new("immediate_parallel")
            .with_system(SystemAccessSpec::new("direct_spawn").with_immediate_structural_mutation())
            .with_system(SystemAccessSpec::new("other").with_reads(["camera"]))
            .with_parallel_group(["direct_spawn", "other"]);

        let report = verify_schedule(&spec).expect("verify immediate structural");
        assert!(!report.is_sound);
        assert!(
            report
                .concurrent_conflicts
                .iter()
                .any(|c| c.kind == ConflictKind::ImmediateStructuralInParallel)
        );
        assert_eq!(report.wave_plan.waves.len(), 2);
        assert!(report.wave_plan_verified_sound);
    }

    #[test]
    fn allows_disjoint_reads_and_shared_read_only_parallel_group() {
        let spec = ScheduleSpec::new("safe_parallel")
            .with_system(
                SystemAccessSpec::new("sys_a")
                    .with_reads(["shared_config"])
                    .with_writes(["buf_a"]),
            )
            .with_system(
                SystemAccessSpec::new("sys_b")
                    .with_reads(["shared_config"])
                    .with_writes(["buf_b"]),
            )
            .with_parallel_group(["sys_a", "sys_b"]);

        let report = verify_schedule(&spec).expect("verify safe parallel");
        assert!(report.is_sound);
        assert_eq!(report.wave_plan.waves.len(), 1);
        assert_eq!(report.wave_plan.waves[0].systems.len(), 2);
    }

    #[test]
    fn wave_partitioner_respects_explicit_after_dependencies() {
        let spec = ScheduleSpec::new("ordered_chain")
            .with_system(SystemAccessSpec::new("a").with_writes(["x"]))
            .with_system(SystemAccessSpec::new("b").with_writes(["y"]).after(["a"]))
            .with_system(SystemAccessSpec::new("c").with_writes(["z"]).after(["b"]));

        let plan = partition_into_waves(&spec).expect("partition ordered chain");
        assert_eq!(plan.waves.len(), 3);
        assert_eq!(plan.waves[0].systems, vec!["a"]);
        assert_eq!(plan.waves[1].systems, vec!["b"]);
        assert_eq!(plan.waves[2].systems, vec!["c"]);
    }

    #[test]
    fn wave_partitioner_isolates_intra_wave_deferred_dirty_from_reader() {
        let spec = ScheduleSpec::new("intra_wave_isolation")
            .with_system(
                SystemAccessSpec::new("emitter")
                    .with_deferred(DeferredEventKind::AddComponent, "auras"),
            )
            .with_system(SystemAccessSpec::new("reader").with_reads(["auras"]))
            .with_system(SystemAccessSpec::new("unrelated").with_reads(["audio"]));

        let report = verify_schedule(&spec).expect("verify isolation");
        assert!(report.wave_plan_verified_sound);
        assert_eq!(report.wave_plan.waves.len(), 2);
        assert!(report.wave_plan.waves[0].followed_by_sync_barrier);
        assert!(
            report.wave_plan.waves[0]
                .systems
                .contains(&"emitter".to_owned())
        );
        assert!(
            report.wave_plan.waves[0]
                .systems
                .contains(&"unrelated".to_owned())
        );
        assert_eq!(report.wave_plan.waves[1].systems, vec!["reader"]);
    }

    #[test]
    fn rejects_duplicate_system_names() {
        let spec = ScheduleSpec::new("dup_sys")
            .with_system(SystemAccessSpec::new("dup"))
            .with_system(SystemAccessSpec::new("dup"));
        assert_eq!(
            verify_schedule(&spec),
            Err(VerifierError::DuplicateSystem("dup".to_owned()))
        );
    }

    #[test]
    fn rejects_duplicate_barrier_names() {
        let spec = ScheduleSpec::new("dup_barrier")
            .with_sync_barrier(SyncBarrierSpec::full("b1"))
            .with_sync_barrier(SyncBarrierSpec::full("b1"));
        assert_eq!(
            verify_schedule(&spec),
            Err(VerifierError::DuplicateBarrier("b1".to_owned()))
        );
    }

    #[test]
    fn rejects_unknown_dependency_and_parallel_group_member() {
        let bad_dep =
            ScheduleSpec::new("bad_dep").with_system(SystemAccessSpec::new("a").after(["missing"]));
        assert_eq!(
            verify_schedule(&bad_dep),
            Err(VerifierError::UnknownDependency {
                system: "a".to_owned(),
                dependency: "missing".to_owned(),
            })
        );

        let bad_group = ScheduleSpec::new("bad_group")
            .with_system(SystemAccessSpec::new("a"))
            .with_parallel_group(["a", "ghost"]);
        assert_eq!(
            verify_schedule(&bad_group),
            Err(VerifierError::UnknownSystemInParallelGroup(
                "ghost".to_owned()
            ))
        );
    }

    #[test]
    fn rejects_dependency_cycle_during_wave_partitioning() {
        let spec = ScheduleSpec::new("cycle")
            .with_system(SystemAccessSpec::new("a").after(["b"]))
            .with_system(SystemAccessSpec::new("b").after(["a"]));
        assert_eq!(
            partition_into_waves(&spec),
            Err(VerifierError::DependencyCycle("cycle".to_owned()))
        );
    }

    #[test]
    fn showcase_report_is_deterministic_and_roundtrips_json() {
        let a = run_ecs_verifier_showcase();
        let b = run_ecs_verifier_showcase();
        assert_eq!(a, b);
        assert!(a.all_production_audits_sound);
        assert!(a.residual_detector_verified);
        assert_ne!(a.report_digest, 0);

        let json = run_ecs_verifier_showcase_json().expect("serialize showcase json");
        let parsed: EcsVerifierShowcaseReport =
            serde_json::from_str(&json).expect("deserialize showcase json");
        assert_eq!(a, parsed);
    }

    #[test]
    fn deferred_event_kind_rule_labels_match_formal_calculus() {
        assert_eq!(DeferredEventKind::Create.rule_label(), "E-Cre");
        assert_eq!(DeferredEventKind::Destroy.rule_label(), "E-Des");
        assert_eq!(DeferredEventKind::AddComponent.rule_label(), "E-Add");
        assert_eq!(DeferredEventKind::RemoveComponent.rule_label(), "E-Rem");
    }

    #[test]
    fn bevy_ecs_probe_tracks_deferred_flushes_accurately() {
        let spec = ScheduleSpec::new("probe_test")
            .with_system(
                SystemAccessSpec::new("s1").with_deferred(DeferredEventKind::Create, "arch_one"),
            )
            .with_sync_barrier(SyncBarrierSpec::full("barrier_1"))
            .with_system(SystemAccessSpec::new("s2").with_reads(["arch_one"]));

        let probe = run_bevy_ecs_soundness_probe(&spec);
        assert_eq!(probe.archetype_entities_spawned, 1);
        assert_eq!(probe.system_entities_verified, 2);
        assert_eq!(probe.apply_deferred_barriers_run, 1);
        assert_eq!(probe.remaining_dirty_markers, 0);
    }
}
