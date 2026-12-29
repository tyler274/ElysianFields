//! Stateful `SummonChoreographer` orchestrating timelines, audio cues, token clusters, and frame budgets.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::builders::{build_combat_fx_timeline, build_summon_timeline};
use crate::governor::{ClarityThrottlePolicy, TokenCluster, TokenClusterKey};
use crate::keyframes::{AudioCueTrigger, SampledTimelinePose, SummonTimeline};
use crate::types::{
    CardArchetype, CombatFxKind, CombatFxRequest, Fnv1aHasher, FxMode, HsrElement, HsrPath,
    PowerToughness, SummonFxError, SummonRequest, Vec3Mm,
};

/// Hard upper bound on storm copies emitted per `submit_storm_spell` call to
/// prevent unbounded allocation and iteration on extreme inputs.
pub const MAX_STORM_BATCH_COUNT: u32 = 1_024;

/// Hard upper bound on per-call unclustered token timeline submissions.
const MAX_UNCLUSTERED_TOKEN_BATCH: u32 = 256;

/// Result returned when submitting a summon, token batch, or combat FX event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubmissionOutcome {
    pub timeline_id: u64,
    pub assigned_mode: FxMode,
    pub clustered_into_existing: bool,
    pub cluster_total_count: Option<u32>,
    pub cluster_badge: Option<String>,
    pub culled_oldest_count: u16,
}

/// Snapshot emitted after each deterministic `tick_ms(dt_ms)` step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameSnapshot {
    pub clock_ms: u64,
    pub dt_ms: u32,
    pub active_timelines: Vec<SampledTimelinePose>,
    pub triggered_audio_cues: Vec<AudioCueTrigger>,
    pub retired_timeline_ids: Vec<u64>,
    pub frame_cost_us: u32,
    pub active_emitters: u16,
    pub within_budget: bool,
    pub digest_fnv1a64: u64,
}

/// Cumulative runtime & clarity-governor telemetry for HUD/CI verification.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoreographerTelemetry {
    pub total_events_submitted: u64,
    pub total_tokens_submitted: u64,
    pub full_cinematic_count: u64,
    pub standard_hologram_count: u64,
    pub micro_flash_count: u64,
    pub batched_banner_count: u64,
    pub token_clusters_reused: u64,
    pub timelines_culled_for_budget: u64,
    pub peak_frame_cost_us: u32,
    pub peak_active_emitters: u16,
    pub peak_storm_count: u32,
}

/// Summary produced by `showcase_card_summon_3d_fx()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseReport {
    pub scenarios_executed: u32,
    pub commander_mode: FxMode,
    pub token_swarm_badge: String,
    pub token_swarm_cluster_count: usize,
    pub storm_40_batched_count: u32,
    pub peak_frame_cost_us: u32,
    pub max_frame_cost_us: u32,
    pub peak_active_emitters: u16,
    pub max_active_emitters: u16,
    pub total_audio_cues_fired: usize,
    pub final_digest_fnv1a64: u64,
}

/// Serializes `BTreeMap<TokenClusterKey, TokenCluster>` as deterministic sorted
/// `[key, value]` pairs so formats requiring string object keys (such as JSON)
/// round-trip cleanly with active token clusters.
mod serde_token_clusters {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    use crate::governor::{TokenCluster, TokenClusterKey};

    pub fn serialize<S>(
        map: &BTreeMap<TokenClusterKey, TokenCluster>,
        serializer: S,
    ) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        let entries: Vec<(&TokenClusterKey, &TokenCluster)> = map.iter().collect();
        entries.serialize(serializer)
    }

    pub fn deserialize<'de, D>(
        deserializer: D,
    ) -> Result<BTreeMap<TokenClusterKey, TokenCluster>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let entries: Vec<(TokenClusterKey, TokenCluster)> = Vec::deserialize(deserializer)?;
        Ok(entries.into_iter().collect())
    }
}

/// Deterministic 3D hologram summon choreography and board-clarity governor engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SummonChoreographer {
    policy: ClarityThrottlePolicy,
    turn_number: u32,
    clock_ms: u64,
    next_timeline_id: u64,
    turn_event_count: u16,
    full_3d_used_this_turn: u16,
    active_timelines: Vec<SummonTimeline>,
    #[serde(with = "serde_token_clusters")]
    token_clusters: BTreeMap<TokenClusterKey, TokenCluster>,
    telemetry: ChoreographerTelemetry,
    emitted_zero_cues_for: Vec<u64>,
}

impl SummonChoreographer {
    pub fn new(policy: ClarityThrottlePolicy) -> Result<Self, SummonFxError> {
        policy.validate()?;
        Ok(Self {
            policy,
            turn_number: 1,
            clock_ms: 0,
            next_timeline_id: 1,
            turn_event_count: 0,
            full_3d_used_this_turn: 0,
            active_timelines: Vec::new(),
            token_clusters: BTreeMap::new(),
            telemetry: ChoreographerTelemetry::default(),
            emitted_zero_cues_for: Vec::new(),
        })
    }

    #[must_use]
    pub fn with_defaults() -> Self {
        Self {
            policy: ClarityThrottlePolicy::default(),
            turn_number: 1,
            clock_ms: 0,
            next_timeline_id: 1,
            turn_event_count: 0,
            full_3d_used_this_turn: 0,
            active_timelines: Vec::new(),
            token_clusters: BTreeMap::new(),
            telemetry: ChoreographerTelemetry::default(),
            emitted_zero_cues_for: Vec::new(),
        }
    }

    #[must_use]
    pub const fn policy(&self) -> &ClarityThrottlePolicy {
        &self.policy
    }

    #[must_use]
    pub const fn telemetry(&self) -> &ChoreographerTelemetry {
        &self.telemetry
    }

    #[must_use]
    pub const fn clock_ms(&self) -> u64 {
        self.clock_ms
    }

    #[must_use]
    pub fn active_count(&self) -> usize {
        self.active_timelines.len()
    }

    #[must_use]
    pub fn active_timelines(&self) -> &[SummonTimeline] {
        &self.active_timelines
    }

    #[must_use]
    pub fn cluster_count(&self) -> usize {
        self.token_clusters.len()
    }

    #[must_use]
    pub fn token_cluster(&self, key: &TokenClusterKey) -> Option<&TokenCluster> {
        self.token_clusters.get(key)
    }

    #[must_use]
    pub fn current_frame_cost_us(&self) -> u32 {
        self.active_timelines
            .iter()
            .fold(0u32, |acc, t| acc.saturating_add(t.frame_cost_us))
    }

    #[must_use]
    pub fn current_emitter_cap(&self) -> u16 {
        self.active_timelines
            .iter()
            .fold(0u16, |acc, t| acc.saturating_add(t.max_emitters))
    }

    /// Start a new game turn, resetting per-turn summon throttling counters.
    pub fn begin_turn(&mut self, turn_number: u32) {
        self.turn_number = turn_number;
        self.turn_event_count = 0;
        self.full_3d_used_this_turn = 0;
    }

    /// Submit a single summon or spell-cast request.
    pub fn submit_summon(
        &mut self,
        request: &SummonRequest,
    ) -> Result<SubmissionOutcome, SummonFxError> {
        if request.archetype.is_token() {
            return self.submit_token_batch(request, 1);
        }
        self.submit_non_token_summon(request, 1)
    }

    /// Submit a batch of identical tokens; clusters into a single representative monolith hologram
    /// when `policy.cluster_identical_tokens` is enabled.
    pub fn submit_token_batch(
        &mut self,
        request: &SummonRequest,
        count: u32,
    ) -> Result<SubmissionOutcome, SummonFxError> {
        if count == 0 {
            return Err(SummonFxError::ZeroTokenCount);
        }
        if request.card_name.trim().is_empty() {
            return Err(SummonFxError::EmptyCardName);
        }

        self.telemetry.total_tokens_submitted = self
            .telemetry
            .total_tokens_submitted
            .saturating_add(count as u64);

        if self.policy.cluster_identical_tokens {
            let key = TokenClusterKey::from_request(request);
            let existing_cluster_total = self.token_clusters.get(&key).map(|c| c.count);
            let is_reuse = existing_cluster_total.is_some();
            let new_total = existing_cluster_total.unwrap_or(0).saturating_add(count);

            let mode = if is_reuse || count >= 4 {
                FxMode::BatchedBanner
            } else {
                self.policy.select_summon_mode(
                    CardArchetype::TokenCreature,
                    self.turn_event_count,
                    self.full_3d_used_this_turn,
                    self.current_frame_cost_us(),
                    self.current_emitter_cap(),
                )
            };

            let tl_id = if let Some(cluster) = self.token_clusters.get(&key) {
                let rep_id = cluster.representative_timeline_id;
                if let Some(existing_tl) = self.active_timelines.iter_mut().find(|t| t.id == rep_id)
                {
                    existing_tl.stack_count = new_total;
                    existing_tl.nameplate.stack_badge = format!("x{new_total}");
                    existing_tl.nameplate.scale_permille =
                        crate::governor::monolith_scale_for_count(new_total);
                    existing_tl.elapsed_ms = 0;
                    rep_id
                } else {
                    self.allocate_id()
                }
            } else {
                self.allocate_id()
            };

            let already_active = self.active_timelines.iter().any(|t| t.id == tl_id);
            let mut culled = 0u16;
            if !already_active {
                let timeline = build_summon_timeline(tl_id, request, mode, new_total)?;
                self.record_mode_metrics(timeline.mode);
                self.active_timelines.push(timeline);
                self.emitted_zero_cues_for.push(tl_id);
                culled = self.enforce_budgets();
            } else {
                self.telemetry.total_events_submitted =
                    self.telemetry.total_events_submitted.saturating_add(1);
                self.turn_event_count = self.turn_event_count.saturating_add(1);
            }

            if is_reuse {
                self.telemetry.token_clusters_reused =
                    self.telemetry.token_clusters_reused.saturating_add(1);
            }

            let badge = match self.token_clusters.get_mut(&key) {
                Some(cluster) => {
                    cluster.add_tokens(count, tl_id);
                    cluster.badge_label.clone()
                }
                None => {
                    let cluster = TokenCluster::new(key.clone(), tl_id, count);
                    let badge = cluster.badge_label.clone();
                    let _ = self.token_clusters.insert(key, cluster);
                    badge
                }
            };

            return Ok(SubmissionOutcome {
                timeline_id: tl_id,
                assigned_mode: mode,
                clustered_into_existing: is_reuse,
                cluster_total_count: Some(new_total),
                cluster_badge: Some(badge),
                culled_oldest_count: culled,
            });
        }

        // Non-clustered fallback: bounded and budget-capped safely.
        let spawn_count = count.min(MAX_UNCLUSTERED_TOKEN_BATCH);
        let mut last = None;
        for _ in 0..spawn_count {
            last = Some(self.submit_non_token_summon(request, 1)?);
        }
        last.ok_or(SummonFxError::ZeroTokenCount)
    }

    /// Submit a storm spell cascade (`storm_count` copies), batching excess copies automatically.
    pub fn submit_storm_spell(
        &mut self,
        request: &SummonRequest,
        storm_count: u32,
    ) -> Result<Vec<SubmissionOutcome>, SummonFxError> {
        if storm_count == 0 {
            return Err(SummonFxError::ZeroStormCount);
        }
        let eff_storm_count = storm_count.min(MAX_STORM_BATCH_COUNT);
        if eff_storm_count > self.telemetry.peak_storm_count {
            self.telemetry.peak_storm_count = eff_storm_count;
        }
        let mut outcomes = Vec::with_capacity(eff_storm_count as usize);
        let force_batch_after = u32::from(self.policy.min_storm_batch_count);

        for i in 0..eff_storm_count {
            let outcome = if i < force_batch_after {
                self.submit_non_token_summon(request, i + 1)?
            } else {
                // Directly collapse excess storm copies into BatchedBanner mode.
                let tl_id = self.allocate_id();
                let timeline = build_summon_timeline(tl_id, request, FxMode::BatchedBanner, i + 1)?;
                self.record_mode_metrics(FxMode::BatchedBanner);
                self.active_timelines.push(timeline);
                self.emitted_zero_cues_for.push(tl_id);
                let culled = self.enforce_budgets();
                SubmissionOutcome {
                    timeline_id: tl_id,
                    assigned_mode: FxMode::BatchedBanner,
                    clustered_into_existing: false,
                    cluster_total_count: Some(i + 1),
                    cluster_badge: Some(format!("STORM x{}", i + 1)),
                    culled_oldest_count: culled,
                }
            };
            outcomes.push(outcome);
        }
        Ok(outcomes)
    }

    /// Submit a combat clash or spell-stack FX event (lunge, intercept, trample, counter, wipe, dissolve).
    pub fn submit_combat_event(
        &mut self,
        request: &CombatFxRequest,
    ) -> Result<SubmissionOutcome, SummonFxError> {
        let mode = match request.kind {
            CombatFxKind::BoardWipeSweep { .. }
            | CombatFxKind::LethalTrampleShockwave { .. }
            | CombatFxKind::CounterspellShatter { .. } => {
                if self.turn_event_count >= self.policy.batched_banner_threshold_turn_events {
                    FxMode::MicroFlash
                } else {
                    FxMode::FullCinematic
                }
            }
            _ => {
                if self.turn_event_count >= self.policy.batched_banner_threshold_turn_events {
                    FxMode::BatchedBanner
                } else if self.turn_event_count >= self.policy.micro_flash_threshold_turn_events {
                    FxMode::MicroFlash
                } else {
                    FxMode::StandardHologram
                }
            }
        };

        let tl_id = self.allocate_id();
        let mut timeline = build_combat_fx_timeline(tl_id, request, mode)?;
        let active_cost = self.current_frame_cost_us();
        let active_emitters = self.current_emitter_cap();
        while timeline.mode != FxMode::BatchedBanner
            && (active_cost.saturating_add(timeline.frame_cost_us) > self.policy.max_frame_cost_us
                || active_emitters.saturating_add(timeline.max_emitters)
                    > self.policy.max_active_particle_emitters)
        {
            timeline.demote_mode();
        }
        let assigned_mode = timeline.mode;
        self.record_mode_metrics(assigned_mode);
        self.active_timelines.push(timeline);
        self.emitted_zero_cues_for.push(tl_id);
        let culled = self.enforce_budgets();

        Ok(SubmissionOutcome {
            timeline_id: tl_id,
            assigned_mode,
            clustered_into_existing: false,
            cluster_total_count: None,
            cluster_badge: None,
            culled_oldest_count: culled,
        })
    }

    /// Advance all active timelines deterministically by `dt_ms` milliseconds.
    pub fn tick_ms(&mut self, dt_ms: u32) -> FrameSnapshot {
        self.clock_ms = self.clock_ms.saturating_add(u64::from(dt_ms));
        let _ = self.enforce_budgets();

        let mut triggered_cues = Vec::new();
        let mut poses = Vec::with_capacity(self.active_timelines.len());
        let mut retired = Vec::new();
        let mut active_emitters = 0u16;
        let mut frame_cost_us = 0u32;

        let mut still_active = Vec::with_capacity(self.active_timelines.len());
        for mut tl in self.active_timelines.drain(..) {
            let prev = tl.elapsed_ms;
            let next = prev.saturating_add(dt_ms).min(tl.total_duration_ms);
            tl.elapsed_ms = next;

            let include_zero = if let Some(pos) = self
                .emitted_zero_cues_for
                .iter()
                .position(|id| *id == tl.id)
            {
                let _ = self.emitted_zero_cues_for.swap_remove(pos);
                true
            } else {
                false
            };

            triggered_cues.extend(tl.collect_triggered_cues(prev, next, include_zero));

            let pose = tl.sample();
            active_emitters = active_emitters.saturating_add(pose.active_emitters);
            frame_cost_us = frame_cost_us.saturating_add(tl.frame_cost_us);
            poses.push(pose);

            if tl.is_finished() {
                retired.push(tl.id);
            } else {
                still_active.push(tl);
            }
        }
        self.active_timelines = still_active;

        if frame_cost_us > self.telemetry.peak_frame_cost_us {
            self.telemetry.peak_frame_cost_us = frame_cost_us;
        }
        if active_emitters > self.telemetry.peak_active_emitters {
            self.telemetry.peak_active_emitters = active_emitters;
        }

        let within_budget = frame_cost_us <= self.policy.max_frame_cost_us
            && active_emitters <= self.policy.max_active_particle_emitters;

        let mut h = Fnv1aHasher::new();
        h.write_u64(self.clock_ms);
        h.write_u32(dt_ms);
        h.write_u32(frame_cost_us);
        h.write_u16(active_emitters);
        h.write_u16(poses.len() as u16);
        for p in &poses {
            p.hash_into(&mut h);
        }
        h.write_u16(triggered_cues.len() as u16);
        for c in &triggered_cues {
            c.hash_into(&mut h);
        }
        h.write_u16(retired.len() as u16);
        for r in &retired {
            h.write_u64(*r);
        }

        FrameSnapshot {
            clock_ms: self.clock_ms,
            dt_ms,
            active_timelines: poses,
            triggered_audio_cues: triggered_cues,
            retired_timeline_ids: retired,
            frame_cost_us,
            active_emitters,
            within_budget,
            digest_fnv1a64: h.finish(),
        }
    }

    /// Compute a full deterministic FNV-1a digest of the choreographer's current state.
    #[must_use]
    pub fn digest_fnv1a64(&self) -> u64 {
        let mut h = Fnv1aHasher::new();
        h.write_u32(self.turn_number);
        h.write_u64(self.clock_ms);
        h.write_u64(self.next_timeline_id);
        h.write_u16(self.turn_event_count);
        h.write_u16(self.full_3d_used_this_turn);
        h.write_u16(self.active_timelines.len() as u16);
        for tl in &self.active_timelines {
            h.write_u64(tl.digest_fnv1a64());
        }
        h.write_u16(self.token_clusters.len() as u16);
        for (k, c) in &self.token_clusters {
            h.write_u8(k.owner_seat);
            h.write_str(&k.card_name);
            h.write_u32(c.count);
            h.write_u16(c.visual_scale_permille);
        }
        h.write_u64(self.telemetry.total_events_submitted);
        h.write_u64(self.telemetry.total_tokens_submitted);
        h.write_u32(self.telemetry.peak_frame_cost_us);
        h.write_u16(self.telemetry.peak_active_emitters);
        h.finish()
    }

    fn submit_non_token_summon(
        &mut self,
        request: &SummonRequest,
        stack_count: u32,
    ) -> Result<SubmissionOutcome, SummonFxError> {
        let mode = self.policy.select_summon_mode(
            request.archetype,
            self.turn_event_count,
            self.full_3d_used_this_turn,
            self.current_frame_cost_us(),
            self.current_emitter_cap(),
        );
        let tl_id = self.allocate_id();
        let timeline = build_summon_timeline(tl_id, request, mode, stack_count)?;
        self.record_mode_metrics(timeline.mode);
        self.active_timelines.push(timeline);
        self.emitted_zero_cues_for.push(tl_id);
        let culled = self.enforce_budgets();

        Ok(SubmissionOutcome {
            timeline_id: tl_id,
            assigned_mode: mode,
            clustered_into_existing: false,
            cluster_total_count: None,
            cluster_badge: None,
            culled_oldest_count: culled,
        })
    }

    fn allocate_id(&mut self) -> u64 {
        let id = self.next_timeline_id;
        self.next_timeline_id = self.next_timeline_id.saturating_add(1);
        id
    }

    fn record_mode_metrics(&mut self, mode: FxMode) {
        self.telemetry.total_events_submitted =
            self.telemetry.total_events_submitted.saturating_add(1);
        self.turn_event_count = self.turn_event_count.saturating_add(1);
        match mode {
            FxMode::FullCinematic => {
                self.full_3d_used_this_turn = self.full_3d_used_this_turn.saturating_add(1);
                self.telemetry.full_cinematic_count =
                    self.telemetry.full_cinematic_count.saturating_add(1);
            }
            FxMode::StandardHologram => {
                self.telemetry.standard_hologram_count =
                    self.telemetry.standard_hologram_count.saturating_add(1);
            }
            FxMode::MicroFlash => {
                self.telemetry.micro_flash_count =
                    self.telemetry.micro_flash_count.saturating_add(1);
            }
            FxMode::BatchedBanner => {
                self.telemetry.batched_banner_count =
                    self.telemetry.batched_banner_count.saturating_add(1);
            }
        }
    }

    /// Demote older high-cost timelines and cull oldest excess items so frame cost and emitter
    /// count strictly satisfy `self.policy`.
    fn enforce_budgets(&mut self) -> u16 {
        let mut culled = 0u16;

        // Pass 1: demote oldest timelines if over cost or emitter cap.
        for i in 0..self.active_timelines.len() {
            if self.current_frame_cost_us() <= self.policy.max_frame_cost_us
                && self.current_emitter_cap() <= self.policy.max_active_particle_emitters
            {
                break;
            }
            while self.active_timelines[i].mode != FxMode::BatchedBanner
                && (self.current_frame_cost_us() > self.policy.max_frame_cost_us
                    || self.current_emitter_cap() > self.policy.max_active_particle_emitters)
            {
                self.active_timelines[i].demote_mode();
            }
        }

        // Pass 2: drop oldest timelines if still exceeding concurrent, cost, or emitter limits.
        while self.active_timelines.len() > usize::from(self.policy.max_concurrent_timelines)
            || self.current_frame_cost_us() > self.policy.max_frame_cost_us
            || self.current_emitter_cap() > self.policy.max_active_particle_emitters
        {
            if self.active_timelines.is_empty() {
                break;
            }
            let removed = self.active_timelines.remove(0);
            if let Some(pos) = self
                .emitted_zero_cues_for
                .iter()
                .position(|id| *id == removed.id)
            {
                let _ = self.emitted_zero_cues_for.swap_remove(pos);
            }
            culled = culled.saturating_add(1);
            self.telemetry.timelines_culled_for_budget =
                self.telemetry.timelines_culled_for_budget.saturating_add(1);
        }

        culled
    }
}

/// Execute a deterministic end-to-end showcase demonstrating Commander summon, combat clashes,
/// counterspell shatter, 500-token swarm clustering, and storm-40 throttling.
#[must_use]
pub fn showcase_card_summon_3d_fx() -> ShowcaseReport {
    let mut choreo = SummonChoreographer::with_defaults();
    let mut audio_cues_fired = 0usize;

    let commander = SummonRequest {
        card_id: 1001,
        card_name: "Trailblazer, Lance of Preservation".to_string(),
        owner_seat: 0,
        archetype: CardArchetype::Commander,
        path: HsrPath::Preservation,
        element: HsrElement::Fire,
        origin_mm: Vec3Mm::new(0, 0, 2200),
        target_mm: Vec3Mm::new(0, 0, 400),
        stats: Some(PowerToughness::new(4, 6)),
        loyalty_or_counters: None,
        keywords: vec!["Vigilance".to_string(), "Ward 2".to_string()],
        voice_cue_id: Some("vo.commander.preservation_enter".to_string()),
        ost_stinger_id: Some("hoyomix.wildfire.drop".to_string()),
    };
    let commander_mode = choreo
        .submit_summon(&commander)
        .map(|o| o.assigned_mode)
        .unwrap_or(FxMode::BatchedBanner);

    let combat = CombatFxRequest {
        kind: CombatFxKind::MultiBlockerIntercept {
            attacker_id: 1001,
            blocker_count: 3,
        },
        label: "Triple Block Intercept".to_string(),
        owner_seat: 1,
        path: HsrPath::Hunt,
        element: HsrElement::Lightning,
        origin_mm: Vec3Mm::new(0, 0, 400),
        target_mm: Vec3Mm::new(0, 0, -400),
    };
    let _ = choreo.submit_combat_event(&combat);

    let counter = CombatFxRequest {
        kind: CombatFxKind::CounterspellShatter {
            countered_card_id: 2042,
        },
        label: "Spell Shatter".to_string(),
        owner_seat: 0,
        path: HsrPath::Erudition,
        element: HsrElement::Quantum,
        origin_mm: Vec3Mm::new(400, 600, 0),
        target_mm: Vec3Mm::new(400, 0, 0),
    };
    let _ = choreo.submit_combat_event(&counter);

    for _ in 0..8 {
        audio_cues_fired += choreo.tick_ms(250).triggered_audio_cues.len();
    }

    // Turn 2: 500 identical tokens clustered into a single monolith hologram badge.
    choreo.begin_turn(2);
    let token_req = SummonRequest {
        card_id: 5000,
        card_name: "Silvermane Drone".to_string(),
        owner_seat: 0,
        archetype: CardArchetype::TokenCreature,
        path: HsrPath::Elation,
        element: HsrElement::Physical,
        origin_mm: Vec3Mm::new(-1200, 0, 500),
        target_mm: Vec3Mm::new(-1200, 0, 500),
        stats: Some(PowerToughness::new(1, 1)),
        loyalty_or_counters: None,
        keywords: vec!["Haste".to_string()],
        voice_cue_id: None,
        ost_stinger_id: None,
    };
    let swarm_badge = choreo
        .submit_token_batch(&token_req, 500)
        .ok()
        .and_then(|o| o.cluster_badge)
        .unwrap_or_else(|| "x0".to_string());
    audio_cues_fired += choreo.tick_ms(120).triggered_audio_cues.len();

    // Turn 3: Storm count 40 combo spell cascade.
    choreo.begin_turn(3);
    let storm_req = SummonRequest {
        card_id: 7777,
        card_name: "Starburst Volley".to_string(),
        owner_seat: 0,
        archetype: CardArchetype::Instant,
        path: HsrPath::Destruction,
        element: HsrElement::Imaginary,
        origin_mm: Vec3Mm::new(0, 800, 0),
        target_mm: Vec3Mm::new(0, 0, -1400),
        stats: None,
        loyalty_or_counters: None,
        keywords: vec!["Storm".to_string()],
        voice_cue_id: None,
        ost_stinger_id: None,
    };
    let storm_batched = choreo
        .submit_storm_spell(&storm_req, 40)
        .map(|outcomes| {
            outcomes
                .iter()
                .filter(|o| o.assigned_mode == FxMode::BatchedBanner)
                .count() as u32
        })
        .unwrap_or(0);
    for _ in 0..4 {
        audio_cues_fired += choreo.tick_ms(100).triggered_audio_cues.len();
    }

    ShowcaseReport {
        scenarios_executed: 5,
        commander_mode,
        token_swarm_badge: swarm_badge,
        token_swarm_cluster_count: choreo.cluster_count(),
        storm_40_batched_count: storm_batched,
        peak_frame_cost_us: choreo.telemetry().peak_frame_cost_us,
        max_frame_cost_us: choreo.policy().max_frame_cost_us,
        peak_active_emitters: choreo.telemetry().peak_active_emitters,
        max_active_emitters: choreo.policy().max_active_particle_emitters,
        total_audio_cues_fired: audio_cues_fired,
        final_digest_fnv1a64: choreo.digest_fnv1a64(),
    }
}
