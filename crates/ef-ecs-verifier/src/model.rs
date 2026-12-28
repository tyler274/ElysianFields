#![forbid(unsafe_code)]
//! Domain models for static archetype ECS schedule verification and wave partitioning.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Canonical identifier for an archetype bucket audited by the static verifier.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ArchetypeId(pub String);

impl ArchetypeId {
    /// Construct a new archetype identifier from a stable snake_case label.
    #[must_use]
    pub fn new(label: impl Into<String>) -> Self {
        Self(label.into())
    }

    /// Borrow the underlying label string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for ArchetypeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Four deferred structural event kinds matching the formal Archetype ECS calculus
/// (`E-Cre`, `E-Des`, `E-Add`, `E-Rem`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeferredEventKind {
    /// `E-Cre`: deferred entity spawn into the target archetype.
    Create,
    /// `E-Des`: deferred entity despawn from the target archetype.
    Destroy,
    /// `E-Add`: deferred component insertion moving an entity into a target archetype.
    AddComponent,
    /// `E-Rem`: deferred component removal moving an entity out of a target archetype.
    RemoveComponent,
}

impl DeferredEventKind {
    /// Stable formal calculus rule label.
    #[must_use]
    pub const fn rule_label(self) -> &'static str {
        match self {
            Self::Create => "E-Cre",
            Self::Destroy => "E-Des",
            Self::AddComponent => "E-Add",
            Self::RemoveComponent => "E-Rem",
        }
    }
}

/// A deferred structural mutation emitted by a system into the command queue.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct DeferredEventSpec {
    /// Structural command kind (`E-Cre`, `E-Des`, `E-Add`, `E-Rem`).
    pub kind: DeferredEventKind,
    /// Archetype dirtied by this queued command until the next `SyncBarrier`.
    pub archetype: ArchetypeId,
}

impl DeferredEventSpec {
    /// Create a deferred event descriptor.
    #[must_use]
    pub fn new(kind: DeferredEventKind, archetype: impl Into<String>) -> Self {
        Self {
            kind,
            archetype: ArchetypeId::new(archetype),
        }
    }
}

/// Static read/write/deferred-effect signature of one ECS system.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemAccessSpec {
    /// Unique system name inside the schedule.
    pub system_name: String,
    /// Archetypes read during iteration (`R`).
    pub reads: BTreeSet<ArchetypeId>,
    /// Archetypes mutated in place (`W`).
    pub writes: BTreeSet<ArchetypeId>,
    /// Deferred structural commands queued by this system (`D` contribution).
    pub deferred_events: Vec<DeferredEventSpec>,
    /// True when the system mutates archetype layout directly rather than via commands.
    pub immediate_structural_mutation: bool,
    /// Names of upstream systems that must execute in an earlier wave.
    pub explicit_after: Vec<String>,
}

impl SystemAccessSpec {
    /// Construct a new system specification with empty access sets.
    #[must_use]
    pub fn new(system_name: impl Into<String>) -> Self {
        Self {
            system_name: system_name.into(),
            reads: BTreeSet::new(),
            writes: BTreeSet::new(),
            deferred_events: Vec::new(),
            immediate_structural_mutation: false,
            explicit_after: Vec::new(),
        }
    }

    /// Add read-only archetype accesses.
    #[must_use]
    pub fn with_reads<I, S>(mut self, archetypes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for arch in archetypes {
            self.reads.insert(ArchetypeId::new(arch));
        }
        self
    }

    /// Add mutable archetype accesses.
    #[must_use]
    pub fn with_writes<I, S>(mut self, archetypes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for arch in archetypes {
            self.writes.insert(ArchetypeId::new(arch));
        }
        self
    }

    /// Attach a deferred structural command event.
    #[must_use]
    pub fn with_deferred(mut self, kind: DeferredEventKind, archetype: impl Into<String>) -> Self {
        self.deferred_events
            .push(DeferredEventSpec::new(kind, archetype));
        self
    }

    /// Mark this system as performing an immediate structural mutation.
    #[must_use]
    pub const fn with_immediate_structural_mutation(mut self) -> Self {
        self.immediate_structural_mutation = true;
        self
    }

    /// Declare explicit ordering predecessors.
    #[must_use]
    pub fn after<I, S>(mut self, predecessors: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        for pred in predecessors {
            self.explicit_after.push(pred.into());
        }
        self
    }

    /// Collect all archetypes dirtied by deferred events emitted by this system.
    #[must_use]
    pub fn dirty_archetypes(&self) -> BTreeSet<ArchetypeId> {
        self.deferred_events
            .iter()
            .map(|ev| ev.archetype.clone())
            .collect()
    }

    /// Returns `true` when this system emits at least one deferred structural event.
    #[must_use]
    pub fn emits_deferred(&self) -> bool {
        !self.deferred_events.is_empty()
    }
}

/// Explicit synchronization barrier (`T-Sync` / Bevy `ApplyDeferred`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncBarrierSpec {
    /// Unique barrier name for diagnostics and digests.
    pub name: String,
    /// When `true`, drains all pending deferred structural commands and clears `D`.
    pub flushes_all_deferred: bool,
}

impl SyncBarrierSpec {
    /// Construct a full `ApplyDeferred` synchronization barrier.
    #[must_use]
    pub fn full(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            flushes_all_deferred: true,
        }
    }

    /// Construct a non-flushing marker barrier (does not clear the dirty set).
    #[must_use]
    pub fn marker_only(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            flushes_all_deferred: false,
        }
    }
}

/// One ordered entry in a schedule specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum ScheduleStep {
    /// A system execution step.
    System(SystemAccessSpec),
    /// An explicit sync barrier step (`T-Sync`).
    SyncBarrier(SyncBarrierSpec),
}

/// Full schedule specification submitted to the static archetype ECS verifier.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleSpec {
    /// Human-readable schedule identifier.
    pub name: String,
    /// Ordered sequence of systems and sync barriers.
    pub steps: Vec<ScheduleStep>,
    /// Optional explicit parallel wave groups checked for concurrent R/W, W/W, and
    /// immediate structural conflicts.
    pub parallel_groups: Vec<Vec<String>>,
}

impl ScheduleSpec {
    /// Create an empty named schedule specification.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            steps: Vec::new(),
            parallel_groups: Vec::new(),
        }
    }

    /// Append a system step.
    #[must_use]
    pub fn with_system(mut self, sys: SystemAccessSpec) -> Self {
        self.steps.push(ScheduleStep::System(sys));
        self
    }

    /// Append an explicit sync barrier step.
    #[must_use]
    pub fn with_sync_barrier(mut self, barrier: SyncBarrierSpec) -> Self {
        self.steps.push(ScheduleStep::SyncBarrier(barrier));
        self
    }

    /// Declare an explicit parallel wave group to audit for concurrent conflicts.
    #[must_use]
    pub fn with_parallel_group<I, S>(mut self, systems: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.parallel_groups
            .push(systems.into_iter().map(Into::into).collect());
        self
    }

    /// Iterate all systems in declaration order.
    pub fn systems(&self) -> impl Iterator<Item = &SystemAccessSpec> {
        self.steps.iter().filter_map(|step| match step {
            ScheduleStep::System(sys) => Some(sys),
            ScheduleStep::SyncBarrier(_) => None,
        })
    }

    /// Count explicit sync barriers in the schedule.
    #[must_use]
    pub fn barrier_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|step| matches!(step, ScheduleStep::SyncBarrier(_)))
            .count()
    }
}

/// Classification of static archetype schedule conflicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    /// Concurrent read/write overlap inside a parallel wave group.
    ConcurrentReadWrite,
    /// Concurrent write/write overlap inside a parallel wave group.
    ConcurrentWriteWrite,
    /// Immediate structural mutation scheduled inside a multi-system parallel group.
    ImmediateStructuralInParallel,
    /// Downstream read/write overlaps an archetype dirtied by unsynced deferred commands (`R & D != empty`).
    ResidualDirtyRead,
}

/// Detailed diagnostic for a single static schedule conflict.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ConflictReport {
    /// Conflict classification.
    pub kind: ConflictKind,
    /// Archetype involved in the conflict (or `"<structural>"` for immediate layout mutations).
    pub archetype: ArchetypeId,
    /// Producing or first colliding system name.
    pub producer: String,
    /// Consuming or second colliding system name.
    pub consumer: String,
    /// Human-readable explanation of the conflict.
    pub message: String,
}

/// One deterministic conflict-free wave emitted by the wave partitioner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduledWave {
    /// Zero-based execution wave index.
    pub wave_index: usize,
    /// Systems eligible to execute concurrently inside this wave.
    pub systems: Vec<String>,
    /// Union of archetypes read across systems in this wave.
    pub reads: BTreeSet<ArchetypeId>,
    /// Union of archetypes written across systems in this wave.
    pub writes: BTreeSet<ArchetypeId>,
    /// Union of archetypes dirtied by deferred commands in this wave.
    pub dirty_emitted: BTreeSet<ArchetypeId>,
    /// Whether an explicit `SyncBarrier` is inserted immediately after this wave.
    pub followed_by_sync_barrier: bool,
}

/// Complete deterministic wave partition plan for a schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WavePlan {
    /// Source schedule name.
    pub schedule_name: String,
    /// Ordered conflict-free waves.
    pub waves: Vec<ScheduledWave>,
    /// Number of explicit `SyncBarrier`s inserted after dirtying waves.
    pub sync_barriers_inserted: usize,
    /// Total number of systems placed across all waves.
    pub total_systems: usize,
}

/// Summary of the live upstream `bevy::ecs` execution probe run for a schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BevyEcsProbeSummary {
    /// Number of archetype marker entities spawned in the real `bevy::ecs::world::World`.
    pub archetype_entities_spawned: usize,
    /// Number of system marker entities tracked and executed via `bevy::ecs::schedule::Schedule`.
    pub system_entities_verified: usize,
    /// Number of `ApplyDeferred` sync barriers executed in the Bevy schedule.
    pub apply_deferred_barriers_run: usize,
    /// Remaining dirty marker components after the final `ApplyDeferred` flush.
    pub remaining_dirty_markers: usize,
}

/// Complete verification verdict emitted for one schedule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleVerificationReport {
    /// Verified schedule name.
    pub schedule_name: String,
    /// Total systems audited.
    pub system_count: usize,
    /// Total explicit sync barriers present in the input schedule.
    pub barrier_count: usize,
    /// Distinct archetypes referenced by reads, writes, or deferred events.
    pub archetype_count: usize,
    /// Concurrent conflicts detected across explicit parallel groups.
    pub concurrent_conflicts: Vec<ConflictReport>,
    /// Residual dirty-set conflicts detected (`R & D != empty`).
    pub residual_conflicts: Vec<ConflictReport>,
    /// True iff both concurrent and residual conflict lists are empty.
    pub is_sound: bool,
    /// Deterministic conflict-free wave plan synthesized for the schedule.
    pub wave_plan: WavePlan,
    /// Confirmation that the wave-partitioned schedule passes re-verification cleanly.
    pub wave_plan_verified_sound: bool,
    /// Summary from executing the modeled schedule in upstream `bevy::ecs`.
    pub bevy_probe: BevyEcsProbeSummary,
    /// Deterministic FNV-1a 64-bit digest over conflicts, waves, and probe counters.
    pub digest: u64,
}

/// Typed errors emitted when a schedule specification is structurally invalid.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VerifierError {
    /// Duplicate system name in the schedule.
    #[error("duplicate system name '{0}' in schedule")]
    DuplicateSystem(String),
    /// Duplicate sync barrier name in the schedule.
    #[error("duplicate sync barrier name '{0}' in schedule")]
    DuplicateBarrier(String),
    /// A system declared an ordering dependency on an unknown system.
    #[error("system '{system}' depends on unknown system '{dependency}'")]
    UnknownDependency {
        /// Dependent system name.
        system: String,
        /// Missing predecessor name.
        dependency: String,
    },
    /// A parallel group referenced an unknown system.
    #[error("parallel group references unknown system '{0}'")]
    UnknownSystemInParallelGroup(String),
    /// Dependency graph contains a cycle preventing wave partitioning.
    #[error("cycle detected while wave-partitioning schedule '{0}'")]
    DependencyCycle(String),
}
