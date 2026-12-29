//! Opt-in Bevy `0.20.1` plugin exposing per-frame virtual-texture upload budgets,
//! fence-pinned LRU pool residency telemetry, `bevy_state` lifecycle states, and
//! non-blocking `IoTaskPool` async probe execution.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use bevy::state::app::AppExtStates;
use bevy::state::state::{NextState, State, States};
use bevy::tasks::{IoTaskPool, Task, futures::check_ready};
use ef_render_viewport_plan::PlatformRenderTarget;

use crate::budget::{BudgetDrainResult, FrameUploadBudget, UploadPriorityQueue};
use crate::eviction::FencePinnedLruPool;
use crate::virtual_texture::PageKey;

/// Ordered [`Update`] sets registered by [`AssetStreamingBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetStreamingSystemSet {
    /// Consume enqueue, fence-advance, and async I/O probe messages.
    Enqueue,
    /// Drain queued page uploads within the active per-frame byte budget.
    DrainBudget,
    /// Poll completed `IoTaskPool` background tasks without blocking.
    PollTasks,
    /// Refresh [`AssetResidencyTelemetry`] and drive [`AssetStreamingState`] transitions.
    UpdateTelemetry,
}

/// Lifecycle state machine managed via `bevy_state`.
#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AssetStreamingState {
    /// Queue empty and upload budget idle.
    #[default]
    Idle,
    /// Actively scheduling uploads inside the frame byte budget.
    Streaming,
    /// Pending requests remain deferred across frames due to byte cap saturation.
    Throttled,
    /// Physical LRU slot pool failed closed with `PoolExhausted`.
    Exhausted,
}

/// Plugin configuration resource controlling target upload budget and LRU capacity.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetStreamingConfig {
    /// Platform render target determining the hard per-frame byte budget.
    pub target: PlatformRenderTarget,
    /// Physical LRU slot pool capacity.
    pub pool_capacity: u32,
    /// Latest completed GPU fence value authorizing safe LRU eviction.
    pub completed_fence: u64,
}

impl Default for AssetStreamingConfig {
    fn default() -> Self {
        Self {
            target: PlatformRenderTarget::DesktopHardwareRt,
            pool_capacity: 64,
            completed_fence: 0,
        }
    }
}

/// ECS message enqueueing a virtual page upload request.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnqueuePageUploadEvent {
    /// Virtual texture page key.
    pub page: PageKey,
    /// Exact padded tile upload size in bytes.
    pub byte_len: u64,
    /// Screen-space coverage priority in pixels.
    pub screen_coverage_px: u32,
    /// Mip urgency priority.
    pub mip_urgency: u16,
}

/// ECS message advancing the completed GPU fence.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdvanceGpuFenceEvent {
    /// Monotonically increasing completed fence value.
    pub completed_fence: u64,
}

/// ECS message scheduling an asynchronous `IoTaskPool` page checksum/size probe.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduleAsyncIoProbeEvent {
    /// Page key to probe asynchronously.
    pub page: PageKey,
    /// Simulated payload byte size hashed on the `IoTaskPool`.
    pub byte_len: u64,
}

/// Canonical ECS resource owning the upload budget ledger, priority queue, and LRU pool.
#[derive(Resource, Debug, Clone)]
pub struct AssetStreamingBudgetResource {
    /// Per-frame checked upload byte ledger.
    pub budget: FrameUploadBudget,
    /// Deterministic upload priority queue.
    pub queue: UploadPriorityQueue,
    /// Fence-pinned LRU physical slot pool.
    pub pool: FencePinnedLruPool,
    /// Result emitted by the most recent frame drain.
    pub last_drain: Option<BudgetDrainResult>,
    /// Cumulative count of oversized requests rejected so they cannot head-of-line block.
    pub oversized_rejected_total: u64,
    /// Cumulative count of completed `IoTaskPool` async probe jobs.
    pub completed_async_jobs: u64,
    /// Most recent pool/budget error string, if any.
    pub last_error: Option<String>,
}

impl AssetStreamingBudgetResource {
    /// Constructs a streaming resource from an explicit [`AssetStreamingConfig`].
    #[must_use]
    pub fn from_config(config: &AssetStreamingConfig) -> Self {
        let pool = FencePinnedLruPool::new(config.pool_capacity.max(1))
            .unwrap_or_else(|err| panic!("pool capacity >= 1 must succeed: {err}"));
        Self {
            budget: FrameUploadBudget::for_target(config.target),
            queue: UploadPriorityQueue::new(),
            pool,
            last_drain: None,
            oversized_rejected_total: 0,
            completed_async_jobs: 0,
            last_error: None,
        }
    }
}

impl Default for AssetStreamingBudgetResource {
    fn default() -> Self {
        Self::from_config(&AssetStreamingConfig::default())
    }
}

/// Read-only residency and upload-budget telemetry resource refreshed every [`Update`] tick.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct AssetResidencyTelemetry {
    /// Current frame index from [`FrameUploadBudget`].
    pub frame_index: u64,
    /// Platform render target governing upload budget limits.
    pub target: PlatformRenderTarget,
    /// Bytes admitted during the most recent frame drain.
    pub uploaded_bytes_last_frame: u64,
    /// Configured hard upload byte cap per frame.
    pub budget_limit_bytes: u64,
    /// Peak single-frame utilization in basis points (`0..=10_000`).
    pub peak_utilization_bps: u32,
    /// Pending upload requests remaining in queue.
    pub queued_requests: usize,
    /// Cumulative count of deferred requests across frames.
    pub deferred_requests_total: u64,
    /// Cumulative count of permanently rejected oversized requests.
    pub oversized_rejected_total: u64,
    /// Count of occupied resident slots in the LRU pool.
    pub resident_slots: usize,
    /// Count of free slots available in the LRU pool.
    pub free_slots: usize,
    /// Count of slots pinned beyond the completed GPU fence.
    pub pinned_slots: usize,
    /// Cumulative completed `IoTaskPool` jobs.
    pub completed_async_jobs: u64,
    /// Current lifecycle state mirroring [`AssetStreamingState`].
    pub current_state: AssetStreamingState,
    /// Active pool exhaustion flag.
    pub pool_exhausted: bool,
    /// Last error diagnostic string, if any.
    pub last_error: Option<String>,
}

impl Default for AssetResidencyTelemetry {
    fn default() -> Self {
        let cfg = AssetStreamingConfig::default();
        let budget = FrameUploadBudget::for_target(cfg.target);
        Self {
            frame_index: 0,
            target: cfg.target,
            uploaded_bytes_last_frame: 0,
            budget_limit_bytes: budget.limit_bytes(),
            peak_utilization_bps: 0,
            queued_requests: 0,
            deferred_requests_total: 0,
            oversized_rejected_total: 0,
            resident_slots: 0,
            free_slots: cfg.pool_capacity as usize,
            pinned_slots: 0,
            completed_async_jobs: 0,
            current_state: AssetStreamingState::Idle,
            pool_exhausted: false,
            last_error: None,
        }
    }
}

#[derive(Resource, Default)]
struct InFlightIoTasks {
    tasks: Vec<Task<(PageKey, u64)>>,
}

/// Opt-in Bevy `0.20.1` plugin driving streaming upload budgets, fence-pinned LRU
/// residency telemetry, `bevy_state` lifecycle states, and `IoTaskPool` async probes.
#[derive(Debug, Default, Clone, Copy)]
pub struct AssetStreamingBevyPlugin {
    /// Initial streaming configuration.
    pub config: AssetStreamingConfig,
}

impl AssetStreamingBevyPlugin {
    /// Constructs a plugin with an explicit [`AssetStreamingConfig`].
    #[must_use]
    pub const fn with_config(config: AssetStreamingConfig) -> Self {
        Self { config }
    }
}

impl Plugin for AssetStreamingBevyPlugin {
    fn build(&self, app: &mut App) {
        // Ensure Bevy's IoTaskPool is initialized in headless test apps.
        let _ = IoTaskPool::get_or_init(bevy::tasks::TaskPool::new);

        if !app.world().contains_resource::<AssetStreamingConfig>() {
            app.insert_resource(self.config);
        }
        if !app
            .world()
            .contains_resource::<AssetStreamingBudgetResource>()
        {
            app.insert_resource(AssetStreamingBudgetResource::from_config(&self.config));
        }
        if !app.world().contains_resource::<AssetResidencyTelemetry>() {
            app.insert_resource(AssetResidencyTelemetry {
                target: self.config.target,
                budget_limit_bytes: FrameUploadBudget::for_target(self.config.target).limit_bytes(),
                free_slots: self.config.pool_capacity.max(1) as usize,
                ..AssetResidencyTelemetry::default()
            });
        }
        if !app.world().contains_resource::<InFlightIoTasks>() {
            app.init_resource::<InFlightIoTasks>();
        }

        // Only register bevy_state when StatesPlugin is already present, OR initialize state cleanly.
        if !app.is_plugin_added::<bevy::state::app::StatesPlugin>() {
            app.add_plugins(bevy::state::app::StatesPlugin);
        }
        if !app
            .world()
            .contains_resource::<State<AssetStreamingState>>()
        {
            app.init_state::<AssetStreamingState>();
        }

        app.add_message::<EnqueuePageUploadEvent>()
            .add_message::<AdvanceGpuFenceEvent>()
            .add_message::<ScheduleAsyncIoProbeEvent>()
            .configure_sets(
                Update,
                (
                    AssetStreamingSystemSet::Enqueue.before(AssetStreamingSystemSet::DrainBudget),
                    AssetStreamingSystemSet::DrainBudget.before(AssetStreamingSystemSet::PollTasks),
                    AssetStreamingSystemSet::PollTasks
                        .before(AssetStreamingSystemSet::UpdateTelemetry),
                ),
            )
            .add_systems(
                Update,
                (enqueue_page_uploads, schedule_async_io_probes)
                    .in_set(AssetStreamingSystemSet::Enqueue),
            )
            .add_systems(
                Update,
                drain_upload_budget_and_allocate.in_set(AssetStreamingSystemSet::DrainBudget),
            )
            .add_systems(
                Update,
                poll_async_io_tasks.in_set(AssetStreamingSystemSet::PollTasks),
            )
            .add_systems(
                Update,
                update_residency_telemetry_and_state
                    .in_set(AssetStreamingSystemSet::UpdateTelemetry),
            );
    }
}

fn enqueue_page_uploads(
    mut cfg: ResMut<AssetStreamingConfig>,
    mut res: ResMut<AssetStreamingBudgetResource>,
    mut upload_events: MessageReader<EnqueuePageUploadEvent>,
    mut fence_events: MessageReader<AdvanceGpuFenceEvent>,
) {
    for fence in fence_events.read() {
        if fence.completed_fence > cfg.completed_fence {
            cfg.completed_fence = fence.completed_fence;
        }
    }

    let frame = res.budget.frame_index();
    for event in upload_events.read() {
        if let Err(err) = res.queue.push(
            event.page,
            event.byte_len,
            event.screen_coverage_px,
            event.mip_urgency,
            frame,
        ) {
            res.last_error = Some(err.to_string());
        }
    }
}

fn schedule_async_io_probes(
    mut probes: MessageReader<ScheduleAsyncIoProbeEvent>,
    mut tasks: ResMut<InFlightIoTasks>,
) {
    let pool = IoTaskPool::get();
    for probe in probes.read() {
        let page = probe.page;
        let len = probe.byte_len;
        let task = pool.spawn(async move {
            let digest = crate::io_backends::fnv1a_64(&len.to_le_bytes());
            (page, digest)
        });
        tasks.tasks.push(task);
    }
}

fn drain_upload_budget_and_allocate(
    cfg: Res<AssetStreamingConfig>,
    mut res: ResMut<AssetStreamingBudgetResource>,
) {
    let res = &mut *res;
    let frame = res.budget.frame_index();
    let drain = res.queue.drain_within_budget(&mut res.budget);
    res.oversized_rejected_total = res
        .oversized_rejected_total
        .saturating_add(drain.oversized_rejected.len() as u64);

    let mut had_error = None;
    for req in &drain.scheduled {
        if let Some(existing) = res.pool.slot_for_page(req.page) {
            if let Err(err) = res.pool.touch_slot(existing, frame) {
                had_error = Some(err.to_string());
            }
            if let Err(err) = res
                .pool
                .pin_slot(existing, cfg.completed_fence.saturating_add(1))
            {
                had_error = Some(err.to_string());
            }
            continue;
        }

        if res.pool.free_count() == 0
            && let Err(err) = res.pool.evict_lru(cfg.completed_fence, 1)
        {
            had_error = Some(err.to_string());
            continue;
        }

        if let Err(err) =
            res.pool
                .allocate_slot(req.page, frame, cfg.completed_fence.saturating_add(1))
        {
            had_error = Some(err.to_string());
        }
    }

    res.last_error = had_error;
    res.last_drain = Some(drain);
    res.budget.advance_frame();
}

fn poll_async_io_tasks(
    mut tasks: ResMut<InFlightIoTasks>,
    mut res: ResMut<AssetStreamingBudgetResource>,
) {
    let mut still_pending = Vec::with_capacity(tasks.tasks.len());
    for mut task in tasks.tasks.drain(..) {
        if check_ready(&mut task).is_some() {
            res.completed_async_jobs = res.completed_async_jobs.saturating_add(1);
        } else {
            still_pending.push(task);
        }
    }
    tasks.tasks = still_pending;
}

fn update_residency_telemetry_and_state(
    cfg: Res<AssetStreamingConfig>,
    res: Res<AssetStreamingBudgetResource>,
    mut telemetry: ResMut<AssetResidencyTelemetry>,
    state: Option<Res<State<AssetStreamingState>>>,
    mut next_state: Option<ResMut<NextState<AssetStreamingState>>>,
) {
    let (uploaded_last, deferred_count) = res
        .last_drain
        .as_ref()
        .map(|d| (d.scheduled_bytes, d.deferred_count))
        .unwrap_or((0, 0));
    let pool_exhausted = res
        .last_error
        .as_deref()
        .is_some_and(|e| e.contains("pool exhausted"));

    let desired_state = if pool_exhausted {
        AssetStreamingState::Exhausted
    } else if deferred_count > 0 {
        AssetStreamingState::Throttled
    } else if uploaded_last > 0 || !res.queue.is_empty() {
        AssetStreamingState::Streaming
    } else {
        AssetStreamingState::Idle
    };

    telemetry.frame_index = res.budget.frame_index();
    telemetry.target = cfg.target;
    telemetry.uploaded_bytes_last_frame = uploaded_last;
    telemetry.budget_limit_bytes = res.budget.limit_bytes();
    telemetry.peak_utilization_bps = ef_gpu_arena_verifier::high_water_ratio_bps(
        res.budget.peak_uploaded_bytes(),
        res.budget.limit_bytes(),
    );
    telemetry.queued_requests = res.queue.len();
    telemetry.deferred_requests_total = res.budget.deferred_requests();
    telemetry.oversized_rejected_total = res.oversized_rejected_total;
    telemetry.resident_slots = res.pool.occupied_count();
    telemetry.free_slots = res.pool.free_count();
    telemetry.pinned_slots = res.pool.pinned_count(cfg.completed_fence);
    telemetry.completed_async_jobs = res.completed_async_jobs;
    telemetry.current_state = desired_state;
    telemetry.pool_exhausted = pool_exhausted;
    telemetry.last_error = res.last_error.clone();

    if let (Some(current), Some(next)) = (state, next_state.as_deref_mut())
        && *current.get() != desired_state
    {
        next.set(desired_state);
    }
}
