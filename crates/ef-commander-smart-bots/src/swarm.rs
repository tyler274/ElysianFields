//! Deterministic bucketed token-swarm evaluation, Legend Rule (`CR 704.5j`) keep selection,
//! Commander bounce replacement (`CR 903.9b`) decision heuristics, and Smart Auto-Pass gating
//! for 4-player Commander boards with 1,000 to 100,000+ tokens.
//!
//! All scoring uses checked/saturating pure integer arithmetic (zero floats, zero `NaN`, zero
//! silent overflow) and scales strictly as `O(buckets)` rather than `O(total_tokens)`.

use std::collections::{BTreeMap, BTreeSet};

use ef_commander_live_session::PublicSeatView;
use ef_core::digest::fnv1a_64;
use ef_mtg_rules::{
    CommanderStatus, KeywordAbility, LegendRuleSba, ObjectId, Phase, PlayerId, PlayerStatus,
    ReplacementEvent, ReplacementOutcome, SummoningSickness, ZoneKind,
    apply_commander_hand_or_library_replacement,
};
use serde::{Deserialize, Serialize};

use crate::personality::BotPersonality;
use crate::threat::{
    PlayerTableView, SeatThreatScore, TableThreatReport, ThreatContext,
    URGENT_COMMANDER_DAMAGE_THRESHOLD, estimate_open_mana, evaluate_table_threats,
};

/// Compact representation of identically characterized tokens controlled by one seat.
///
/// Represents any count up to `u64::MAX` in `O(1)` memory and `O(1)` evaluation time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSwarmBucket {
    /// Owner/controller seat ID.
    pub owner: PlayerId,
    /// Printed token name (for example `"Scute Swarm"` or `"Cloud Knight"`).
    pub token_name: String,
    /// Printed base power (before `+1/+1` counters).
    pub base_power: i32,
    /// Printed base toughness (before `+1/+1` counters).
    pub base_toughness: i32,
    /// Shared keyword abilities on every token in this bucket.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Shared tap state.
    pub tapped: bool,
    /// Shared summoning sickness state.
    pub summoning_sickness: SummoningSickness,
    /// Shared legendary supertype flag.
    pub is_legendary: bool,
    /// Shared `+1/+1` counter count per token.
    pub plus_one_counters: u32,
    /// Exact number of physical tokens represented by this bucket.
    pub count: u64,
    /// Representative object ID used for deterministic targeting and FNV-1a digests.
    pub representative_id: ObjectId,
}

impl TokenSwarmBucket {
    /// Effective per-token power (`base_power + plus_one_counters`), saturated cleanly.
    #[must_use]
    pub fn effective_power(&self) -> i32 {
        let delta = i32::try_from(self.plus_one_counters).unwrap_or(i32::MAX);
        self.base_power.saturating_add(delta)
    }

    /// Effective per-token toughness (`base_toughness + plus_one_counters`), saturated cleanly.
    #[must_use]
    pub fn effective_toughness(&self) -> i32 {
        let delta = i32::try_from(self.plus_one_counters).unwrap_or(i32::MAX);
        self.base_toughness.saturating_add(delta)
    }

    /// Canonical merge key ensuring identical buckets collapse into a single `O(1)` entry.
    #[must_use]
    pub fn merge_key(&self) -> TokenMergeKey {
        TokenMergeKey {
            owner: self.owner,
            token_name: self.token_name.clone(),
            base_power: self.base_power,
            base_toughness: self.base_toughness,
            keywords: self.keywords.clone(),
            tapped: self.tapped,
            is_summoning_sick: self.summoning_sickness == SummoningSickness::Sick,
            is_legendary: self.is_legendary,
            plus_one_counters: self.plus_one_counters,
        }
    }

    /// Exact total positive power represented by this bucket using widening `i128` arithmetic.
    #[must_use]
    pub fn total_power_i128(&self) -> i128 {
        i128::from(self.effective_power().max(0)).saturating_mul(i128::from(self.count))
    }

    /// Exact total positive toughness represented by this bucket using widening `i128` arithmetic.
    #[must_use]
    pub fn total_toughness_i128(&self) -> i128 {
        i128::from(self.effective_toughness().max(0)).saturating_mul(i128::from(self.count))
    }

    /// Returns `true` if tokens in this bucket can legally attack right now.
    #[must_use]
    pub fn can_attack(&self) -> bool {
        !self.tapped
            && !self.keywords.contains(&KeywordAbility::Defender)
            && (self.summoning_sickness == SummoningSickness::Ready
                || self.keywords.contains(&KeywordAbility::Haste))
            && self.effective_power() > 0
    }
}

/// Canonical deduplication key for [`TokenSwarmBucket`] merging.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TokenMergeKey {
    /// Owner/controller seat ID.
    pub owner: PlayerId,
    /// Printed token name.
    pub token_name: String,
    /// Base power.
    pub base_power: i32,
    /// Base toughness.
    pub base_toughness: i32,
    /// Keyword set.
    pub keywords: BTreeSet<KeywordAbility>,
    /// Tap state.
    pub tapped: bool,
    /// Summoning sickness flag (`true` when `SummoningSickness::Sick`).
    pub is_summoning_sick: bool,
    /// Legendary flag.
    pub is_legendary: bool,
    /// `+1/+1` counter count per token.
    pub plus_one_counters: u32,
}

/// Exact error returned when a swarm bucket operation would violate conservation or overflow `u64`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SwarmError {
    /// Referenced token bucket index was out of range.
    BucketNotFound,
    /// Requested split count exceeded available tokens in the bucket.
    InsufficientTokens {
        /// Tokens available.
        available: u64,
        /// Tokens requested.
        requested: u64,
    },
    /// Arithmetic overflow when doubling or merging token counts.
    CountOverflow,
}

/// Algorithmic work telemetry proving evaluation scales as `O(buckets)` rather than `O(tokens)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmWorkMetrics {
    /// Exact total physical tokens represented across all buckets.
    pub total_tokens: u64,
    /// Number of collapsed buckets scanned.
    pub bucket_count: usize,
    /// Exact loop iterations executed across bucket scans.
    pub operations_executed: usize,
}

/// Per-seat exact swarm aggregate computed in `O(buckets)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatSwarmTotals {
    /// Seat ID.
    pub player: PlayerId,
    /// Exact total token count controlled by this seat.
    pub token_count: u64,
    /// Exact number of distinct collapsed buckets owned by this seat.
    pub bucket_count: usize,
    /// Exact widening total power across all tokens controlled by this seat.
    pub total_power_i128: i128,
    /// Exact widening total toughness across all tokens controlled by this seat.
    pub total_toughness_i128: i128,
    /// Exact widening total power of tokens currently eligible to attack.
    pub attackable_power_i128: i128,
    /// Exact widening total power of flying/evasive tokens currently eligible to attack.
    pub flying_attackable_power_i128: i128,
    /// Exact count of untapped tokens able to chump-block.
    pub untapped_blocker_count: u64,
}

/// Complete compact swarm board state supporting exact conservation and `O(buckets)` queries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmBoardState {
    buckets: Vec<TokenSwarmBucket>,
}

impl SwarmBoardState {
    /// Creates an empty swarm board state.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            buckets: Vec::new(),
        }
    }

    /// Inserts a bucket and returns its current list of buckets collapsed canonically.
    pub fn add_bucket(&mut self, bucket: TokenSwarmBucket) -> Result<(), SwarmError> {
        if bucket.count == 0 {
            return Ok(());
        }
        let key = bucket.merge_key();
        if let Some(existing) = self.buckets.iter_mut().find(|b| b.merge_key() == key) {
            existing.count = existing
                .count
                .checked_add(bucket.count)
                .ok_or(SwarmError::CountOverflow)?;
            if bucket.representative_id.0 < existing.representative_id.0 {
                existing.representative_id = bucket.representative_id;
            }
            return Ok(());
        }
        self.buckets.push(bucket);
        self.sort_canonical();
        Ok(())
    }

    /// Borrows all collapsed buckets in deterministic canonical order.
    #[must_use]
    pub fn buckets(&self) -> &[TokenSwarmBucket] {
        &self.buckets
    }

    /// Exact total token count across all seats using checked summation.
    pub fn checked_total_tokens(&self) -> Result<u64, SwarmError> {
        self.buckets.iter().try_fold(0_u64, |acc, b| {
            acc.checked_add(b.count).ok_or(SwarmError::CountOverflow)
        })
    }

    /// Collapses any duplicate buckets sharing an identical [`TokenMergeKey`].
    pub fn merge_identical_buckets(&mut self) -> Result<SwarmWorkMetrics, SwarmError> {
        let input_len = self.buckets.len();
        let mut merged: BTreeMap<TokenMergeKey, TokenSwarmBucket> = BTreeMap::new();
        for bucket in self.buckets.drain(..) {
            if bucket.count == 0 {
                continue;
            }
            let key = bucket.merge_key();
            if let Some(existing) = merged.get_mut(&key) {
                existing.count = existing
                    .count
                    .checked_add(bucket.count)
                    .ok_or(SwarmError::CountOverflow)?;
                if bucket.representative_id.0 < existing.representative_id.0 {
                    existing.representative_id = bucket.representative_id;
                }
            } else {
                let _ = merged.insert(key, bucket);
            }
        }
        self.buckets = merged.into_values().collect();
        let total_tokens = self.checked_total_tokens()?;
        Ok(SwarmWorkMetrics {
            total_tokens,
            bucket_count: self.buckets.len(),
            operations_executed: input_len,
        })
    }

    /// Duplicates matching Scute Swarm / Cloud Knight tokens via landfall or spell trigger
    /// with exact conservation checks (for example, `factor = 2` models a Scute Swarm landfall).
    ///
    /// Newly created tokens enter summoning-sick and untapped; returns exact newly created count.
    pub fn duplicate_matching_tokens(
        &mut self,
        owner: PlayerId,
        token_name: &str,
        extra_copies_per_existing: u64,
        next_representative_id: ObjectId,
    ) -> Result<u64, SwarmError> {
        if extra_copies_per_existing == 0 {
            return Ok(0);
        }
        let mut total_existing = 0_u64;
        let mut template: Option<TokenSwarmBucket> = None;
        for bucket in &self.buckets {
            if bucket.owner == owner && bucket.token_name == token_name {
                total_existing = total_existing
                    .checked_add(bucket.count)
                    .ok_or(SwarmError::CountOverflow)?;
                if template.is_none() {
                    template = Some(bucket.clone());
                }
            }
        }
        if total_existing == 0 {
            return Ok(0);
        }
        let created = total_existing
            .checked_mul(extra_copies_per_existing)
            .ok_or(SwarmError::CountOverflow)?;
        if let Some(mut new_bucket) = template {
            new_bucket.tapped = false;
            new_bucket.summoning_sickness = SummoningSickness::Sick;
            new_bucket.plus_one_counters = 0;
            new_bucket.count = created;
            new_bucket.representative_id = next_representative_id;
            self.add_bucket(new_bucket)?;
        }
        Ok(created)
    }

    /// Splits `split_count` tokens out of a matching bucket into a tapped attacking bucket,
    /// conserving `remaining + split_count == original_count` exactly.
    pub fn split_for_attack(
        &mut self,
        owner: PlayerId,
        token_name: &str,
        split_count: u64,
        attacker_representative_id: ObjectId,
    ) -> Result<u64, SwarmError> {
        if split_count == 0 {
            return Ok(0);
        }
        let idx = self
            .buckets
            .iter()
            .position(|b| b.owner == owner && b.token_name == token_name && b.can_attack())
            .ok_or(SwarmError::BucketNotFound)?;
        let available = self.buckets[idx].count;
        if split_count > available {
            return Err(SwarmError::InsufficientTokens {
                available,
                requested: split_count,
            });
        }
        let mut tapped_copy = self.buckets[idx].clone();
        tapped_copy.tapped = true;
        tapped_copy.count = split_count;
        tapped_copy.representative_id = attacker_representative_id;
        if split_count == available {
            let _ = self.buckets.remove(idx);
        } else {
            self.buckets[idx].count = available - split_count;
        }
        self.add_bucket(tapped_copy)?;
        Ok(split_count)
    }

    /// Clears summoning sickness and untaps all tokens owned by `owner` (start-of-turn untap step),
    /// then collapses newly identical buckets so bucket count remains minimal.
    pub fn untap_and_clear_sickness(
        &mut self,
        owner: PlayerId,
    ) -> Result<SwarmWorkMetrics, SwarmError> {
        for bucket in &mut self.buckets {
            if bucket.owner == owner {
                bucket.tapped = false;
                bucket.summoning_sickness = SummoningSickness::Ready;
            }
        }
        self.merge_identical_buckets()
    }

    /// Removes up to `remove_count` tokens matching `(owner, token_name)` deterministically
    /// (for example, chump-blocks or targeted sweepers), returning the exact count removed.
    pub fn remove_tokens(&mut self, owner: PlayerId, token_name: &str, remove_count: u64) -> u64 {
        let mut remaining_to_remove = remove_count;
        let mut removed = 0_u64;
        for bucket in &mut self.buckets {
            if remaining_to_remove == 0 {
                break;
            }
            if bucket.owner == owner && bucket.token_name == token_name {
                let take = bucket.count.min(remaining_to_remove);
                bucket.count -= take;
                remaining_to_remove -= take;
                removed = removed.saturating_add(take);
            }
        }
        self.buckets.retain(|b| b.count > 0);
        removed
    }

    /// Computes exact per-seat swarm totals in a single `O(buckets)` pass.
    #[must_use]
    pub fn summarize_by_seat(&self) -> (BTreeMap<PlayerId, SeatSwarmTotals>, SwarmWorkMetrics) {
        let mut totals: BTreeMap<PlayerId, SeatSwarmTotals> = BTreeMap::new();
        let mut total_tokens = 0_u64;
        let mut ops = 0_usize;

        for bucket in &self.buckets {
            ops = ops.saturating_add(1);
            total_tokens = total_tokens.saturating_add(bucket.count);
            let entry = totals
                .entry(bucket.owner)
                .or_insert_with(|| SeatSwarmTotals {
                    player: bucket.owner,
                    token_count: 0,
                    bucket_count: 0,
                    total_power_i128: 0,
                    total_toughness_i128: 0,
                    attackable_power_i128: 0,
                    flying_attackable_power_i128: 0,
                    untapped_blocker_count: 0,
                });
            entry.token_count = entry.token_count.saturating_add(bucket.count);
            entry.bucket_count = entry.bucket_count.saturating_add(1);
            let pow = bucket.total_power_i128();
            let tgh = bucket.total_toughness_i128();
            entry.total_power_i128 = entry.total_power_i128.saturating_add(pow);
            entry.total_toughness_i128 = entry.total_toughness_i128.saturating_add(tgh);
            if bucket.can_attack() {
                entry.attackable_power_i128 = entry.attackable_power_i128.saturating_add(pow);
                if bucket.keywords.contains(&KeywordAbility::Flying) {
                    entry.flying_attackable_power_i128 =
                        entry.flying_attackable_power_i128.saturating_add(pow);
                }
            }
            if !bucket.tapped {
                entry.untapped_blocker_count =
                    entry.untapped_blocker_count.saturating_add(bucket.count);
            }
        }

        let metrics = SwarmWorkMetrics {
            total_tokens,
            bucket_count: self.buckets.len(),
            operations_executed: ops,
        };
        (totals, metrics)
    }

    /// Computes a deterministic, permutation-invariant FNV-1a 64-bit replay digest over the swarm.
    #[must_use]
    pub fn fnv1a_replay_digest(&self) -> u64 {
        let mut ordered = self.buckets.clone();
        ordered.sort_by_key(TokenSwarmBucket::merge_key);
        let mut payload = String::new();
        for bucket in ordered {
            payload.push_str(&format!(
                "owner={};name={};p={};t={};tap={};sick={:?};leg={};c={};n={};rep={}|",
                bucket.owner.0,
                bucket.token_name,
                bucket.base_power,
                bucket.base_toughness,
                u8::from(bucket.tapped),
                bucket.summoning_sickness,
                u8::from(bucket.is_legendary),
                bucket.plus_one_counters,
                bucket.count,
                bucket.representative_id.0
            ));
            for kw in &bucket.keywords {
                payload.push_str(&format!("kw={kw:?};"));
            }
        }
        fnv1a_64(payload.as_bytes())
    }

    fn sort_canonical(&mut self) {
        self.buckets.sort_by_key(TokenSwarmBucket::merge_key);
    }
}

/// Evaluates 4-player Commander threat scores folding in `O(buckets)` swarm totals with
/// saturating `i128 -> i64`/`i32` arithmetic (guaranteed zero overflow and zero `NaN`).
#[must_use]
pub fn evaluate_swarm_table_threats(
    viewer: PlayerId,
    personality: BotPersonality,
    view: &PlayerTableView,
    swarm: &SwarmBoardState,
    context: &ThreatContext,
) -> (TableThreatReport, SwarmWorkMetrics) {
    let mut report = evaluate_table_threats(viewer, personality, view, context);
    let profile = personality.profile();
    let (seat_totals, metrics) = swarm.summarize_by_seat();

    for score in &mut report.scores {
        let Some(totals) = seat_totals.get(&score.player) else {
            continue;
        };
        let extra_power_i32 = clamp_i128_to_i32(totals.total_power_i128);
        let extra_toughness_i32 = clamp_i128_to_i32(totals.total_toughness_i128);
        score.board_power = score.board_power.saturating_add(extra_power_i32);
        score.board_toughness = score.board_toughness.saturating_add(extra_toughness_i32);

        let power_bps_i128 = totals
            .total_power_i128
            .saturating_mul(i128::from(profile.board_power_weight_bps));
        let toughness_bps_i128 = totals
            .total_toughness_i128
            .saturating_mul(i128::from(profile.board_toughness_weight_bps));
        let flying_bps_i128 = totals.flying_attackable_power_i128.saturating_mul(120_i128);

        let power_bps = clamp_i128_to_i64(power_bps_i128);
        let toughness_bps = clamp_i128_to_i64(toughness_bps_i128);
        let flying_bps = clamp_i128_to_i64(flying_bps_i128);

        score.breakdown.board_power_bps = score.breakdown.board_power_bps.saturating_add(power_bps);
        score.breakdown.board_toughness_bps = score
            .breakdown
            .board_toughness_bps
            .saturating_add(toughness_bps);
        score.breakdown.keyword_bps = score.breakdown.keyword_bps.saturating_add(flying_bps);
        score.total_bps = sum_threat_breakdown_saturating(score);
    }

    // Recompute Archenemy cleanly if swarm power shifted the runaway leader.
    if context.archenemy.is_none() && report.scores.len() >= 2 {
        for score in &mut report.scores {
            score.breakdown.archenemy_bps = 0;
            score.total_bps = sum_threat_breakdown_saturating(score);
        }
        report
            .scores
            .sort_by_key(|s| (std::cmp::Reverse(s.total_bps), s.player.0));
        if report.scores[0].total_bps >= report.scores[1].total_bps.saturating_add(1_800) {
            let lead = report.scores[0].player;
            report.archenemy = Some(lead);
            report.scores[0].breakdown.archenemy_bps = profile.archenemy_bps;
            report.scores[0].total_bps = sum_threat_breakdown_saturating(&report.scores[0]);
        } else {
            report.archenemy = None;
        }
    }

    report
        .scores
        .sort_by_key(|s| (std::cmp::Reverse(s.total_bps), s.player.0));
    report.highest_threat = report.scores.first().map(|s| s.player);
    report.urgent_commander_threats = report
        .scores
        .iter()
        .filter(|s| s.urgent_commander_damage)
        .map(|s| s.player)
        .collect();

    (report, metrics)
}

/// Origin category for a legendary permanent competing under CR 704.5j.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LegendOriginKind {
    /// Original cardboard permanent (non-token).
    CardPermanent,
    /// Created token copy (ceases to exist in graveyard under CR 704.5d).
    TokenCopy,
}

/// Candidate metadata describing one colliding legendary permanent in a CR 704.5j conflict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendCandidateProfile {
    /// Object ID participating in the conflict.
    pub object_id: ObjectId,
    /// Commander status (`Commander` receives decisive retention priority).
    pub commander_status: CommanderStatus,
    /// Card vs token copy origin.
    pub origin_kind: LegendOriginKind,
    /// Effective power on battlefield.
    pub power: i32,
    /// Effective toughness on battlefield.
    pub toughness: i32,
    /// Number of `+1/+1` counters currently on this permanent.
    pub plus_one_counters: u32,
    /// Number of attached auras/equipment that would fall off if lost.
    pub attached_permanents: u32,
    /// Damage currently marked on this permanent.
    pub marked_damage: u32,
    /// Whether this permanent is currently untapped.
    pub untapped: bool,
    /// Summoning sickness state.
    pub summoning_sickness: SummoningSickness,
    /// Keyword abilities present on this permanent.
    pub keywords: BTreeSet<KeywordAbility>,
}

/// Result of the bot's CR 704.5j Legend Rule keep-selection heuristic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegendKeepDecision {
    /// Chosen permanent ID to keep (guaranteed member of `conflict.permanents`).
    pub keep_id: ObjectId,
    /// Remaining colliding permanent IDs sent to graveyards under CR 704.5j.
    pub sacrificed_ids: Vec<ObjectId>,
    /// Integer basis-point score of the winning permanent.
    pub winning_score_bps: i64,
    /// ASCII-safe explanation string.
    pub rationale: String,
}

/// Chooses which legendary permanent a bot retains when resolving a CR 704.5j conflict.
///
/// Always selects an `ObjectId` belonging to `conflict.permanents`. Breaks exact ties
/// deterministically by lowest `ObjectId` so replays are reproducible across runs.
#[must_use]
pub fn choose_legend_rule_keep(
    personality: BotPersonality,
    conflict: &LegendRuleSba,
    profiles: &[LegendCandidateProfile],
) -> Option<LegendKeepDecision> {
    if conflict.permanents.is_empty() {
        return None;
    }

    let profile_map: BTreeMap<ObjectId, &LegendCandidateProfile> =
        profiles.iter().map(|p| (p.object_id, p)).collect();

    let mut ranked: Vec<(i64, ObjectId)> = conflict
        .permanents
        .iter()
        .copied()
        .map(|id| {
            let score = profile_map
                .get(&id)
                .map_or(0_i64, |p| score_legend_candidate(personality, p));
            (score, id)
        })
        .collect();

    ranked.sort_by_key(|&(score, id)| (std::cmp::Reverse(score), id.0));
    let (winning_score_bps, keep_id) = ranked[0];
    let sacrificed_ids: Vec<ObjectId> = conflict
        .permanents
        .iter()
        .copied()
        .filter(|&id| id != keep_id)
        .collect();

    Some(LegendKeepDecision {
        keep_id,
        sacrificed_ids,
        winning_score_bps,
        rationale: format!(
            "CR 704.5j keep object {} for '{}' under {} (score={winning_score_bps} bps)",
            keep_id.0,
            conflict.name,
            personality.slug()
        ),
    })
}

fn score_legend_candidate(personality: BotPersonality, p: &LegendCandidateProfile) -> i64 {
    let mut score = 0_i64;
    if p.commander_status == CommanderStatus::Commander {
        score = score.saturating_add(100_000);
    }
    if p.origin_kind == LegendOriginKind::CardPermanent {
        score = score.saturating_add(1_500);
    }

    let (pow_w, tgh_w, counter_w, haste_w, untap_w) = match personality {
        BotPersonality::JingYuanTokenAggro => (420_i64, 140_i64, 300_i64, 800_i64, 650_i64),
        BotPersonality::HertaComboControl => (180_i64, 320_i64, 420_i64, 180_i64, 400_i64),
        BotPersonality::BronyaTempoMidrange => (320_i64, 280_i64, 520_i64, 400_i64, 500_i64),
        BotPersonality::AventurineHighRollPolitics => (280_i64, 260_i64, 360_i64, 350_i64, 450_i64),
        BotPersonality::StelleTrashPandaOpportunist => {
            (350_i64, 220_i64, 340_i64, 550_i64, 480_i64)
        }
    };

    score = score.saturating_add(i64::from(p.power.max(0)).saturating_mul(pow_w));
    score = score.saturating_add(i64::from(p.toughness.max(0)).saturating_mul(tgh_w));
    score = score.saturating_add(i64::from(p.plus_one_counters).saturating_mul(counter_w));
    score = score.saturating_add(i64::from(p.attached_permanents).saturating_mul(1_200));

    if p.untapped {
        score = score.saturating_add(untap_w);
    }
    if p.summoning_sickness == SummoningSickness::Ready
        || p.keywords.contains(&KeywordAbility::Haste)
    {
        score = score.saturating_add(haste_w);
    }
    if p.keywords.contains(&KeywordAbility::Flying) {
        score = score.saturating_add(450);
    }
    if p.keywords.contains(&KeywordAbility::FirstStrike) {
        score = score.saturating_add(360);
    }
    if p.keywords.contains(&KeywordAbility::Menace) {
        score = score.saturating_add(340);
    }
    if p.keywords.contains(&KeywordAbility::Trample) {
        score = score.saturating_add(310);
    }
    if p.keywords.contains(&KeywordAbility::Vigilance) {
        score = score.saturating_add(280);
    }
    if p.keywords.contains(&KeywordAbility::Lifelink) {
        score = score.saturating_add(320);
    }
    if p.keywords.contains(&KeywordAbility::Deathtouch) {
        score = score.saturating_add(300);
    }

    // Penalize near-lethal marked damage relative to toughness.
    if p.marked_damage > 0 {
        let eff_t = p.toughness.max(0) as u32;
        if p.marked_damage >= eff_t {
            score = score.saturating_sub(4_000);
        } else {
            score = score.saturating_sub(i64::from(p.marked_damage).saturating_mul(120));
        }
    }

    score
}

/// Destination class for a CR 903.9b bounce/tuck event targeting a commander.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BounceDestination {
    /// Owner's hand (allows dodging commander tax unless discard/wheel risk applies).
    Hand,
    /// Top of owner's library (draw next turn unless shuffled away).
    LibraryTop,
    /// Bottom of owner's library (tucked unless owner redirects to Command Zone).
    LibraryBottom,
    /// Shuffled into owner's library (almost always redirected to Command Zone).
    LibraryShuffle,
}

impl BounceDestination {
    /// Converts this destination into its corresponding `ef_mtg_rules::ZoneKind`.
    #[must_use]
    pub const fn zone_kind(self) -> ZoneKind {
        match self {
            Self::Hand => ZoneKind::Hand,
            Self::LibraryTop | Self::LibraryBottom | Self::LibraryShuffle => ZoneKind::Library,
        }
    }
}

/// Risk level of opponent discard/wheel effects threatening a commander sent to hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HandDisruptionRisk {
    /// No visible discard/wheel threat.
    Low,
    /// Moderate threat (for example, an opponent holding open blue/black mana).
    Moderate,
    /// Explicit wheel/forced-discard effect on board or stack.
    High,
}

/// Decision inputs for evaluating the optional CR 903.9b commander replacement heuristic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderBounceContext {
    /// Commander object ID changing zones.
    pub commander_id: ObjectId,
    /// Origin zone (typically `Battlefield`, `Graveyard`, or `Stack`).
    pub from_zone: ZoneKind,
    /// Intended hand/library destination before CR 903.9b choice.
    pub destination: BounceDestination,
    /// Current accrued generic commander tax (`0, 2, 4, 6, ...`).
    pub current_commander_tax: u32,
    /// Commander printed mana value without tax.
    pub printed_mana_value: u32,
    /// Owner's currently available/projected next-turn mana.
    pub available_mana: u32,
    /// Owner's current hand size (before the bounce lands).
    pub hand_size: usize,
    /// Owner's maximum hand size (usually `7`).
    pub max_hand_size: usize,
    /// Observed wheel/discard pressure on the table.
    pub hand_disruption_risk: HandDisruptionRisk,
    /// Synthetic replacement effect ID passed to `apply_commander_hand_or_library_replacement`.
    pub effect_id: u64,
}

/// Output of [`choose_commander_bounce_replacement`], paired with the exact engine outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderBounceDecision {
    /// `true` to redirect to the Command Zone under CR 903.9b; `false` to accept hand/library.
    pub opt_into_command_zone: bool,
    /// Authoritative `ef_mtg_rules` replacement outcome produced by the decision.
    pub replacement_outcome: ReplacementOutcome,
    /// ASCII-safe explanation string.
    pub rationale: String,
}

/// Evaluates whether a bot should opt into CR 903.9b command-zone replacement when its commander
/// would be put into its owner's hand or library.
#[must_use]
pub fn choose_commander_bounce_replacement(
    personality: BotPersonality,
    ctx: &CommanderBounceContext,
) -> CommanderBounceDecision {
    let opt_in = match ctx.destination {
        BounceDestination::LibraryBottom | BounceDestination::LibraryShuffle => true,
        BounceDestination::LibraryTop => {
            // Keep on top only when dodging significant tax (>= 4) with low disruption risk
            // and projected mana can recast it cleanly; otherwise secure it in Command Zone.
            let tax_savings_worth_draw_skip = ctx.current_commander_tax >= 4
                && ctx.hand_disruption_risk == HandDisruptionRisk::Low
                && ctx.available_mana >= ctx.printed_mana_value;
            !tax_savings_worth_draw_skip
        }
        BounceDestination::Hand => {
            let post_bounce_hand_size = ctx.hand_size.saturating_add(1);
            let would_overflow_hand = post_bounce_hand_size > ctx.max_hand_size;
            let wheel_threat = ctx.hand_disruption_risk == HandDisruptionRisk::High;
            let control_caution = personality == BotPersonality::HertaComboControl
                && ctx.hand_disruption_risk == HandDisruptionRisk::Moderate
                && ctx.current_commander_tax == 0;

            if wheel_threat
                || (ctx.current_commander_tax == 0 && (would_overflow_hand || control_caution))
            {
                true
            } else if ctx.current_commander_tax >= 2 {
                // Dodging +2/+4/+6 tax is strongly preferred unless hand is actively full
                // and mana allows an easy zero-effort recast - Aventurine/Jing Yuan still take hand.
                would_overflow_hand && ctx.current_commander_tax < 4
            } else {
                would_overflow_hand
            }
        }
    };

    let event = ReplacementEvent::ZoneChange {
        object_id: ctx.commander_id,
        commander_status: CommanderStatus::Commander,
        from: ctx.from_zone,
        to: ctx.destination.zone_kind(),
    };
    let replacement_outcome =
        apply_commander_hand_or_library_replacement(event, opt_in, ctx.effect_id);

    let action_label = if opt_in {
        "redirect to command zone"
    } else {
        "accept destination"
    };
    let rationale = format!(
        "CR 903.9b {action_label} for cmd {} ({:?}, tax=+{}, hand={}/{}, risk={:?}, {})",
        ctx.commander_id.0,
        ctx.destination,
        ctx.current_commander_tax,
        ctx.hand_size,
        ctx.max_hand_size,
        ctx.hand_disruption_risk,
        personality.slug()
    );

    CommanderBounceDecision {
        opt_into_command_zone: opt_in,
        replacement_outcome,
        rationale,
    }
}

/// Priority-pass decision emitted by [`evaluate_smart_autopass_under_swarm`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoPassDecision {
    /// Safe to auto-pass priority immediately without risking a missed legal response.
    AutoPass {
        /// ASCII-safe explanation.
        reason: String,
    },
    /// Must halt auto-pass and hand priority to the seat.
    StopForPriority {
        /// ASCII-safe explanation.
        reason: String,
    },
}

/// Inputs for `O(hand + stack + buckets)` Smart Auto-Pass evaluation under massive token swarms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmAutoPassInput {
    /// Seat's available open mana (already computed in `O(1)` / public summary).
    pub open_mana: u32,
    /// Cheapest affordable instant-speed interaction in hand, if any (`Some(0)` for free spells).
    pub cheapest_instant_mv: Option<u32>,
    /// Whether the seat has a relevant stack-interaction spell (counterspell/trick/redirect).
    pub has_stack_interaction: bool,
    /// Number of objects currently on the LIFO stack.
    pub stack_len: usize,
    /// Whether incoming swarm combat damage during `DeclareBlockers` could be lethal.
    pub incoming_swarm_is_lethal: bool,
    /// Whether an opponent's commander has reached urgent commander damage (`>= 15`).
    pub urgent_commander_threat: bool,
}

/// Decides whether Smart Auto-Pass can safely skip priority for `seat` even with 100,000 tokens
/// on the battlefield, running strictly in `O(buckets)` time with zero missed responses.
#[must_use]
pub fn evaluate_smart_autopass_under_swarm(
    view: &PlayerTableView,
    seat: PlayerId,
    swarm: &SwarmBoardState,
    input: &SwarmAutoPassInput,
) -> (AutoPassDecision, SwarmWorkMetrics) {
    let (seat_totals, metrics) = swarm.summarize_by_seat();

    if !view.phase.grants_normal_priority() {
        return (
            AutoPassDecision::AutoPass {
                reason: "phase_no_normal_priority".to_owned(),
            },
            metrics,
        );
    }

    let Some(me): Option<&PublicSeatView> = view.seats.iter().find(|s| s.player == seat) else {
        return (
            AutoPassDecision::AutoPass {
                reason: "seat_not_in_view".to_owned(),
            },
            metrics,
        );
    };
    if me.status != PlayerStatus::Active {
        return (
            AutoPassDecision::AutoPass {
                reason: "seat_eliminated".to_owned(),
            },
            metrics,
        );
    }

    // Active combat lethal incoming check uses widening i128 power so 100k tokens never overflow.
    if view.phase == Phase::Combat(ef_mtg_rules::CombatStep::DeclareBlockers) {
        let opp_attack_power_i128: i128 = seat_totals
            .values()
            .filter(|t| t.player != seat)
            .fold(0_i128, |acc, t| acc.saturating_add(t.attackable_power_i128));
        let my_life_i128 = i128::from(me.life.max(0));
        if input.incoming_swarm_is_lethal || opp_attack_power_i128 >= my_life_i128 {
            return (
                AutoPassDecision::StopForPriority {
                    reason: format!(
                        "declare_blockers_lethal_swarm(opp_pow={opp_attack_power_i128},life={my_life_i128})"
                    ),
                },
                metrics,
            );
        }
    }

    // Non-empty stack stop when seat can respond.
    let can_cast_instant = input
        .cheapest_instant_mv
        .is_some_and(|mv| input.open_mana >= mv);
    if input.stack_len > 0 && can_cast_instant && input.has_stack_interaction {
        return (
            AutoPassDecision::StopForPriority {
                reason: format!(
                    "stack_response_available(stack={},open_mana={})",
                    input.stack_len, input.open_mana
                ),
            },
            metrics,
        );
    }

    // Urgent commander damage window.
    let max_cmd_dmg = view
        .commander_damage_entries
        .iter()
        .filter(|e| e.defender == seat)
        .map(|e| e.damage)
        .max()
        .unwrap_or(0);
    if (input.urgent_commander_threat || max_cmd_dmg >= URGENT_COMMANDER_DAMAGE_THRESHOLD)
        && can_cast_instant
    {
        return (
            AutoPassDecision::StopForPriority {
                reason: format!("urgent_commander_damage_window(cmd_dmg={max_cmd_dmg})"),
            },
            metrics,
        );
    }

    // End step of another player with an affordable instant ready to deploy.
    if view.active_player != seat
        && matches!(view.phase, Phase::Ending(ef_mtg_rules::EndingStep::End))
        && can_cast_instant
    {
        return (
            AutoPassDecision::StopForPriority {
                reason: format!("end_step_instant_window(open_mana={})", input.open_mana),
            },
            metrics,
        );
    }

    // Safe auto-pass even when 100,000 tokens sit on the battlefield.
    let effective_open = input.open_mana.max(estimate_open_mana(me));
    let reason = if !can_cast_instant {
        format!("no_affordable_instant(open_mana={effective_open})")
    } else {
        "no_urgent_window_smart_autopass".to_owned()
    };
    (AutoPassDecision::AutoPass { reason }, metrics)
}

const fn clamp_i128_to_i32(value: i128) -> i32 {
    if value > i32::MAX as i128 {
        i32::MAX
    } else if value < i32::MIN as i128 {
        i32::MIN
    } else {
        value as i32
    }
}

const fn clamp_i128_to_i64(value: i128) -> i64 {
    if value > i64::MAX as i128 {
        i64::MAX
    } else if value < i64::MIN as i128 {
        i64::MIN
    } else {
        value as i64
    }
}

const fn sum_threat_breakdown_saturating(score: &SeatThreatScore) -> i64 {
    let b = &score.breakdown;
    b.life_bps
        .saturating_add(b.board_power_bps)
        .saturating_add(b.board_toughness_bps)
        .saturating_add(b.keyword_bps)
        .saturating_add(b.commander_presence_bps)
        .saturating_add(b.commander_damage_bps)
        .saturating_add(b.hand_size_bps)
        .saturating_add(b.mana_available_bps)
        .saturating_add(b.monarch_bps)
        .saturating_add(b.archenemy_bps)
        .saturating_add(b.tapped_out_bonus_bps)
        .saturating_add(b.finish_bonus_bps)
        .saturating_add(b.deal_discount_bps)
}
