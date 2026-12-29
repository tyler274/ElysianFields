//! Weather-synced tabletop presets, 4-seat Commander escrow/extraction zone geometry,
//! and bounded GPU-instancing token-swarm batching.
//!
//! All numeric parameters use pure deterministic integer basis points (`0..=10_000`)
//! and 8-bit sRGB channels with zero floating-point math.

use serde::{Deserialize, Serialize};

use crate::digest::{fnv1a_64, json_digest_u64};
use crate::error::BoardPresetsError;
use crate::layout::{NormalizedRect, VIEWPORT_MAX_BPS};
use crate::tokens::GroupedTokenStack;

/// Maximum allowed basis-point intensity or depth value (`100%`).
pub const MAX_BPS: u16 = 10_000;

/// Minimum allowed token-swarm draw-call budget.
pub const MIN_TOKEN_DRAW_CALLS: u32 = 1;

/// Default GPU draw-call budget for token-swarm instancing.
pub const DEFAULT_MAX_TOKEN_DRAW_CALLS: u32 = 32;

/// Hard upper bound on GPU draw calls emitted by the token-swarm batch solver.
pub const HARD_MAX_TOKEN_DRAW_CALLS: u32 = 64;

/// Default instance count cap per GPU-instanced token batch.
pub const DEFAULT_MAX_INSTANCES_PER_BATCH: u32 = 256;

/// Hard upper bound on instances emitted in a single GPU-instanced token batch.
pub const HARD_MAX_INSTANCES_PER_BATCH: u32 = 1_024;

/// Canonical 4-seat Commander player count.
pub const COMMANDER_SEAT_COUNT: usize = 4;

/// Clamps a `u16` value into `[lo, hi]` without relying on non-const trait methods.
#[must_use]
pub const fn clamp_u16(value: u16, lo: u16, hi: u16) -> u16 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps a `u32` value into `[lo, hi]` without relying on non-const trait methods.
#[must_use]
pub const fn clamp_u32(value: u32, lo: u32, hi: u32) -> u32 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// Clamps a basis-point value into `0..=10_000`.
#[must_use]
pub const fn clamp_bps(value: u16) -> u16 {
    clamp_u16(value, 0, MAX_BPS)
}

/// Pure-integer 8-bit RGB tint for tabletop lightning flashes and weather lighting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RgbTint8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbTint8 {
    /// Constructs an 8-bit RGB tint.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Weather-synced tabletop visual presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeatherPresetKind {
    ClearDaylight,
    OvercastDrizzle,
    MonsoonStorm,
    LightningSquall,
    DenseSeaFog,
    TwilightEmbers,
}

impl WeatherPresetKind {
    /// All supported weather presets in canonical order.
    pub const ALL: [Self; 6] = [
        Self::ClearDaylight,
        Self::OvercastDrizzle,
        Self::MonsoonStorm,
        Self::LightningSquall,
        Self::DenseSeaFog,
        Self::TwilightEmbers,
    ];

    /// Stable slug identifier for serialization and digests.
    #[must_use]
    pub const fn id_slug(&self) -> &'static str {
        match self {
            Self::ClearDaylight => "clear_daylight",
            Self::OvercastDrizzle => "overcast_drizzle",
            Self::MonsoonStorm => "monsoon_storm",
            Self::LightningSquall => "lightning_squall",
            Self::DenseSeaFog => "dense_sea_fog",
            Self::TwilightEmbers => "twilight_embers",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(&self) -> &'static str {
        match self {
            Self::ClearDaylight => "Clear Daylight",
            Self::OvercastDrizzle => "Overcast Drizzle",
            Self::MonsoonStorm => "Monsoon Storm",
            Self::LightningSquall => "Lightning Squall",
            Self::DenseSeaFog => "Dense Sea Fog",
            Self::TwilightEmbers => "Twilight Embers",
        }
    }
}

/// Pure-integer tabletop material and atmospheric parameters driven by weather.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeatherTabletopPreset {
    pub kind: WeatherPresetKind,
    pub rain_puddle_intensity_bps: u16,
    pub fog_depth_bps: u16,
    pub lightning_flash_tint: RgbTint8,
    pub lightning_flash_intensity_bps: u16,
    pub wetness_specular_bps: u16,
    pub ambient_occlusion_bps: u16,
    pub reduced_motion_capped: bool,
}

impl WeatherTabletopPreset {
    /// Builds the canonical tabletop preset for a weather kind.
    #[must_use]
    pub const fn from_kind(kind: WeatherPresetKind) -> Self {
        match kind {
            WeatherPresetKind::ClearDaylight => Self {
                kind,
                rain_puddle_intensity_bps: 0,
                fog_depth_bps: 300,
                lightning_flash_tint: RgbTint8::new(255, 250, 240),
                lightning_flash_intensity_bps: 0,
                wetness_specular_bps: 500,
                ambient_occlusion_bps: 3_200,
                reduced_motion_capped: false,
            },
            WeatherPresetKind::OvercastDrizzle => Self {
                kind,
                rain_puddle_intensity_bps: 3_400,
                fog_depth_bps: 2_600,
                lightning_flash_tint: RgbTint8::new(200, 214, 232),
                lightning_flash_intensity_bps: 400,
                wetness_specular_bps: 4_800,
                ambient_occlusion_bps: 5_100,
                reduced_motion_capped: false,
            },
            WeatherPresetKind::MonsoonStorm => Self {
                kind,
                rain_puddle_intensity_bps: 8_200,
                fog_depth_bps: 5_400,
                lightning_flash_tint: RgbTint8::new(178, 206, 255),
                lightning_flash_intensity_bps: 5_600,
                wetness_specular_bps: 8_700,
                ambient_occlusion_bps: 7_200,
                reduced_motion_capped: false,
            },
            WeatherPresetKind::LightningSquall => Self {
                kind,
                rain_puddle_intensity_bps: 9_400,
                fog_depth_bps: 4_100,
                lightning_flash_tint: RgbTint8::new(224, 240, 255),
                lightning_flash_intensity_bps: 9_200,
                wetness_specular_bps: 9_600,
                ambient_occlusion_bps: 7_600,
                reduced_motion_capped: false,
            },
            WeatherPresetKind::DenseSeaFog => Self {
                kind,
                rain_puddle_intensity_bps: 2_200,
                fog_depth_bps: 9_100,
                lightning_flash_tint: RgbTint8::new(190, 205, 215),
                lightning_flash_intensity_bps: 0,
                wetness_specular_bps: 3_900,
                ambient_occlusion_bps: 6_400,
                reduced_motion_capped: false,
            },
            WeatherPresetKind::TwilightEmbers => Self {
                kind,
                rain_puddle_intensity_bps: 600,
                fog_depth_bps: 3_300,
                lightning_flash_tint: RgbTint8::new(255, 168, 96),
                lightning_flash_intensity_bps: 1_800,
                wetness_specular_bps: 2_600,
                ambient_occlusion_bps: 6_900,
                reduced_motion_capped: false,
            },
        }
    }

    /// Applies bounded optional overrides for rain puddles, fog depth, and flash intensity.
    #[must_use]
    pub const fn with_overrides(
        mut self,
        rain_puddle_override: Option<u16>,
        fog_depth_override: Option<u16>,
        flash_override: Option<u16>,
    ) -> Self {
        if let Some(rain) = rain_puddle_override {
            self.rain_puddle_intensity_bps = clamp_bps(rain);
            // Wetness floor tracks rain puddle coverage cleanly.
            if self.wetness_specular_bps < self.rain_puddle_intensity_bps {
                self.wetness_specular_bps = self.rain_puddle_intensity_bps;
            }
        }
        if let Some(fog) = fog_depth_override {
            self.fog_depth_bps = clamp_bps(fog);
        }
        if let Some(flash) = flash_override {
            self.lightning_flash_intensity_bps = clamp_bps(flash);
        }
        self
    }

    /// Enforces reduced-motion accessibility by clamping lightning flash intensity to zero.
    #[must_use]
    pub const fn apply_reduced_motion(mut self) -> Self {
        self.lightning_flash_intensity_bps = 0;
        self.reduced_motion_capped = true;
        self
    }

    /// Returns `true` when every basis-point field stays inside `0..=10_000`.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.rain_puddle_intensity_bps <= MAX_BPS
            && self.fog_depth_bps <= MAX_BPS
            && self.lightning_flash_intensity_bps <= MAX_BPS
            && self.wetness_specular_bps <= MAX_BPS
            && self.ambient_occlusion_bps <= MAX_BPS
    }
}

/// Visual status for a seat's Ante Escrow tray.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EscrowTrayStatus {
    Empty,
    Staked,
    Locked,
    Disputed,
    Settled,
}

/// Visual status for a seat's Raid Satchel extraction indicator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaidSatchelStatus {
    Empty,
    CarryingRawGems,
    ExtractionReady,
    ExtractedSafe,
    ForfeitedOnDefeat,
}

/// Per-seat escrow and extraction metadata aligned with starter-deck protection invariants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatEscrowStatus {
    pub seat: u8,
    pub escrow_status: EscrowTrayStatus,
    pub staked_ante_cards: u16,
    pub starter_protected_count: u16,
    pub learned_designs_risked: u16,
    pub raid_status: RaidSatchelStatus,
    pub raw_gems_in_satchel: u32,
}

impl SeatEscrowStatus {
    /// Creates an empty, starter-safe seat escrow status.
    #[must_use]
    pub const fn empty(seat: u8) -> Self {
        Self {
            seat,
            escrow_status: EscrowTrayStatus::Empty,
            staked_ante_cards: 0,
            starter_protected_count: 0,
            learned_designs_risked: 0,
            raid_status: RaidSatchelStatus::Empty,
            raw_gems_in_satchel: 0,
        }
    }

    /// Returns `true` when learned designs risked is strictly zero.
    #[must_use]
    pub const fn respects_permanent_design_lock(&self) -> bool {
        self.learned_designs_risked == 0
    }
}

/// Fixed-size geometry bundle for a single seat inside a 4-seat Commander escrow board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatEscrowRects {
    pub seat: u8,
    pub relative_slot: u8,
    pub bounds: NormalizedRect,
    pub command_zone: NormalizedRect,
    pub partner_slot: NormalizedRect,
    pub background_slot: NormalizedRect,
    pub ante_escrow_tray: NormalizedRect,
    pub raid_satchel_indicator: NormalizedRect,
}

impl SeatEscrowRects {
    /// Returns all 5 leaf zone rectangles belonging to this seat.
    #[must_use]
    pub const fn leaf_rects(&self) -> [NormalizedRect; 5] {
        [
            self.command_zone,
            self.partner_slot,
            self.background_slot,
            self.ante_escrow_tray,
            self.raid_satchel_indicator,
        ]
    }
}

/// Full fixed-size 4-seat Commander escrow geometry (zero heap allocation, Kani-friendly).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderEscrowRects {
    pub viewer_seat: u8,
    pub seats: [SeatEscrowRects; COMMANDER_SEAT_COUNT],
    pub shared_escrow_corridor: NormalizedRect,
    pub weather_hud_rail: NormalizedRect,
}

/// Builds the exact non-overlapping 4-seat Commander escrow zones for `viewer_seat % 4`.
///
/// Quadrant outer bounds match `Commander2x2`:
/// - slot 0 (viewer, bottom-left): `(100, 5_350, 3_900, 4_550)`
/// - slot 1 (top-left): `(100, 100, 3_900, 4_550)`
/// - slot 2 (top-right): `(4_100, 100, 3_900, 4_550)`
/// - slot 3 (bottom-right): `(4_100, 5_350, 3_900, 4_550)`
#[must_use]
pub const fn build_four_seat_escrow_rects(viewer_seat: u8) -> CommanderEscrowRects {
    let viewer = viewer_seat % (COMMANDER_SEAT_COUNT as u8);
    let slot_specs: [(NormalizedRect, bool); COMMANDER_SEAT_COUNT] = [
        (NormalizedRect::new(100, 5_350, 3_900, 4_550), true),
        (NormalizedRect::new(100, 100, 3_900, 4_550), false),
        (NormalizedRect::new(4_100, 100, 3_900, 4_550), false),
        (NormalizedRect::new(4_100, 5_350, 3_900, 4_550), true),
    ];

    let s0 = partition_escrow_quadrant(viewer, 0, slot_specs[0].0, slot_specs[0].1);
    let s1 = partition_escrow_quadrant((viewer + 1) % 4, 1, slot_specs[1].0, slot_specs[1].1);
    let s2 = partition_escrow_quadrant((viewer + 2) % 4, 2, slot_specs[2].0, slot_specs[2].1);
    let s3 = partition_escrow_quadrant((viewer + 3) % 4, 3, slot_specs[3].0, slot_specs[3].1);

    CommanderEscrowRects {
        viewer_seat: viewer,
        seats: [s0, s1, s2, s3],
        shared_escrow_corridor: NormalizedRect::new(100, 4_750, 7_900, 500),
        weather_hud_rail: NormalizedRect::new(8_100, 100, 1_800, 9_800),
    }
}

const fn partition_escrow_quadrant(
    seat: u8,
    relative_slot: u8,
    bounds: NormalizedRect,
    is_bottom_row: bool,
) -> SeatEscrowRects {
    let pad = 60u32;
    let gap = 40u32;
    let x0 = bounds.x + pad;
    let row_a_h = 1_000u32;
    let row_b_h = 920u32;

    let (row_a_y, row_b_y) = if is_bottom_row {
        // Bottom seats keep upper quadrant clear for the battlefield.
        (bounds.y + 2_450, bounds.y + 3_510)
    } else {
        // Top seats mirror escrow/extraction near the top edge.
        (bounds.y + 1_200, bounds.y + 120)
    };

    // Row A: 1300 + 40 + 1180 + 40 + 1220 = 3780 (fits inside 3900 - 2*60).
    let command_zone = NormalizedRect::new(x0, row_a_y, 1_300, row_a_h);
    let partner_slot = NormalizedRect::new(x0 + 1_300 + gap, row_a_y, 1_180, row_a_h);
    let background_slot =
        NormalizedRect::new(x0 + 1_300 + gap + 1_180 + gap, row_a_y, 1_220, row_a_h);

    // Row B: 2140 + 40 + 1600 = 3780 (fits inside 3900 - 2*60).
    let ante_escrow_tray = NormalizedRect::new(x0, row_b_y, 2_140, row_b_h);
    let raid_satchel_indicator = NormalizedRect::new(x0 + 2_140 + gap, row_b_y, 1_600, row_b_h);

    SeatEscrowRects {
        seat,
        relative_slot,
        bounds,
        command_zone,
        partner_slot,
        background_slot,
        ante_escrow_tray,
        raid_satchel_indicator,
    }
}

/// Validates that a 4-seat escrow layout has valid, non-overlapping geometry within `[0, 10_000]`.
pub fn verify_escrow_rects(layout: &CommanderEscrowRects) -> Result<(), BoardPresetsError> {
    let viewport = NormalizedRect::new(0, 0, VIEWPORT_MAX_BPS, VIEWPORT_MAX_BPS);
    if !layout.shared_escrow_corridor.is_valid()
        || !viewport.contains_rect(&layout.shared_escrow_corridor)
    {
        return Err(BoardPresetsError::InvalidLayout(
            "shared escrow corridor out of viewport",
        ));
    }
    if !layout.weather_hud_rail.is_valid() || !viewport.contains_rect(&layout.weather_hud_rail) {
        return Err(BoardPresetsError::InvalidLayout(
            "weather HUD rail out of viewport",
        ));
    }
    if layout
        .shared_escrow_corridor
        .overlaps(&layout.weather_hud_rail)
    {
        return Err(BoardPresetsError::InvalidLayout(
            "shared escrow corridor overlaps weather rail",
        ));
    }

    for i in 0..COMMANDER_SEAT_COUNT {
        let seat = &layout.seats[i];
        if !seat.bounds.is_valid() || !viewport.contains_rect(&seat.bounds) {
            return Err(BoardPresetsError::InvalidLayout(
                "escrow seat bounds out of viewport",
            ));
        }
        if seat.bounds.overlaps(&layout.shared_escrow_corridor)
            || seat.bounds.overlaps(&layout.weather_hud_rail)
        {
            return Err(BoardPresetsError::InvalidLayout(
                "escrow seat overlaps global region",
            ));
        }
        let leaves = seat.leaf_rects();
        for a in 0..leaves.len() {
            if !leaves[a].is_valid() || !seat.bounds.contains_rect(&leaves[a]) {
                return Err(BoardPresetsError::InvalidLayout(
                    "escrow zone leaf escapes seat bounds",
                ));
            }
            for b in (a + 1)..leaves.len() {
                if leaves[a].overlaps(&leaves[b]) {
                    return Err(BoardPresetsError::InvalidLayout(
                        "escrow zone leaves overlap inside seat",
                    ));
                }
            }
        }
        for j in (i + 1)..COMMANDER_SEAT_COUNT {
            if seat.bounds.overlaps(&layout.seats[j].bounds) {
                return Err(BoardPresetsError::InvalidLayout(
                    "escrow seat bounds overlap",
                ));
            }
        }
    }
    Ok(())
}

/// GPU-instancing token-swarm batching cap configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBatchConfig {
    pub max_draw_calls: u32,
    pub max_instances_per_batch: u32,
    pub compact_overflow_threshold: u32,
}

impl Default for TokenBatchConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl TokenBatchConfig {
    /// Default balanced batching caps (`32` draw calls, `256` instances/batch).
    pub const DEFAULT: Self = Self {
        max_draw_calls: DEFAULT_MAX_TOKEN_DRAW_CALLS,
        max_instances_per_batch: DEFAULT_MAX_INSTANCES_PER_BATCH,
        compact_overflow_threshold: 64,
    };

    /// Returns a copy with all caps clamped inside safe hard limits.
    #[must_use]
    pub const fn normalized(self) -> Self {
        Self {
            max_draw_calls: clamp_u32(
                self.max_draw_calls,
                MIN_TOKEN_DRAW_CALLS,
                HARD_MAX_TOKEN_DRAW_CALLS,
            ),
            max_instances_per_batch: clamp_u32(
                self.max_instances_per_batch,
                1,
                HARD_MAX_INSTANCES_PER_BATCH,
            ),
            compact_overflow_threshold: clamp_u32(
                self.compact_overflow_threshold,
                1,
                HARD_MAX_INSTANCES_PER_BATCH,
            ),
        }
    }
}

/// Pure scalar model for bounded token-swarm draw calls (used by solver and Kani proofs).
#[must_use]
pub const fn model_capped_draw_calls(input_stacks: u32, requested_cap: u32) -> u32 {
    let effective_cap = clamp_u32(
        requested_cap,
        MIN_TOKEN_DRAW_CALLS,
        HARD_MAX_TOKEN_DRAW_CALLS,
    );
    if input_stacks > effective_cap {
        effective_cap
    } else {
        input_stacks
    }
}

/// Single GPU-instanced draw batch emitted by [`solve_token_swarm_batches`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSwarmBatch {
    pub batch_key: String,
    pub owner_seat: u8,
    pub representative_name: String,
    pub instance_count: u64,
    pub gpu_instances_emitted: u32,
    pub overflow_badge_count: u64,
    pub merged_group_count: u32,
    pub is_overflow_aggregate: bool,
}

/// Output of the GPU-instancing token-swarm batching cap solver.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBatchPlan {
    pub max_draw_calls_cap: u32,
    pub max_instances_per_batch_cap: u32,
    pub total_input_stacks: usize,
    pub total_logical_tokens: u64,
    pub total_draw_calls: u32,
    pub total_gpu_instances: u64,
    pub overflow_collapsed_groups: usize,
    pub overflow_hidden_instances: u64,
    pub batches: Vec<TokenSwarmBatch>,
}

/// Solves deterministic, bounded GPU-instanced token-swarm batches for arbitrarily large boards.
///
/// Guarantees:
/// - `plan.total_draw_calls <= config.normalized().max_draw_calls <= HARD_MAX_TOKEN_DRAW_CALLS`.
/// - Every batch satisfies `batch.gpu_instances_emitted <= config.normalized().max_instances_per_batch`.
/// - Logical token counts are conserved exactly: `sum(batch.instance_count) == total_logical_tokens`.
#[must_use]
pub fn solve_token_swarm_batches(
    stacks: &[GroupedTokenStack],
    config: TokenBatchConfig,
) -> TokenBatchPlan {
    let cfg = config.normalized();
    if stacks.is_empty() {
        return TokenBatchPlan {
            max_draw_calls_cap: cfg.max_draw_calls,
            max_instances_per_batch_cap: cfg.max_instances_per_batch,
            total_input_stacks: 0,
            total_logical_tokens: 0,
            total_draw_calls: 0,
            total_gpu_instances: 0,
            overflow_collapsed_groups: 0,
            overflow_hidden_instances: 0,
            batches: Vec::new(),
        };
    }

    // Sort deterministically: largest swarms first, then owner seat, then group_id.
    let mut ordered: Vec<&GroupedTokenStack> = stacks.iter().collect();
    ordered.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.owner_seat.cmp(&b.owner_seat))
            .then_with(|| a.group_id.cmp(&b.group_id))
    });

    let total_logical_tokens: u64 = ordered
        .iter()
        .fold(0u64, |acc, s| acc.saturating_add(s.count as u64));
    let max_draws = cfg.max_draw_calls as usize;
    let dedicated_limit = if ordered.len() > max_draws {
        max_draws.saturating_sub(1)
    } else {
        ordered.len()
    };

    let mut batches = Vec::with_capacity(model_capped_draw_calls(
        ordered.len().min(u32::MAX as usize) as u32,
        cfg.max_draw_calls,
    ) as usize);

    for stack in ordered.iter().take(dedicated_limit) {
        let logical = stack.count as u64;
        let emitted_cap = if logical > cfg.compact_overflow_threshold as u64 {
            cfg.compact_overflow_threshold
                .min(cfg.max_instances_per_batch)
        } else {
            cfg.max_instances_per_batch
        };
        let emitted = logical.min(emitted_cap as u64) as u32;
        batches.push(TokenSwarmBatch {
            batch_key: stack.group_id.clone(),
            owner_seat: stack.owner_seat,
            representative_name: stack.name.clone(),
            instance_count: logical,
            gpu_instances_emitted: emitted,
            overflow_badge_count: logical.saturating_sub(emitted as u64),
            merged_group_count: 1,
            is_overflow_aggregate: false,
        });
    }

    let tail = &ordered[dedicated_limit..];
    let overflow_collapsed_groups = tail.len();
    if !tail.is_empty() {
        let tail_tokens: u64 = tail
            .iter()
            .fold(0u64, |acc, s| acc.saturating_add(s.count as u64));
        let emitted = tail_tokens.min(cfg.max_instances_per_batch as u64) as u32;
        let mut key_buf = String::from("overflow");
        for stack in tail {
            key_buf.push(':');
            key_buf.push_str(&stack.group_id);
        }
        let overflow_id = format!("tokovf-{:016x}", fnv1a_64(key_buf.as_bytes()));
        batches.push(TokenSwarmBatch {
            batch_key: overflow_id,
            owner_seat: tail[0].owner_seat,
            representative_name: format!("Overflow Swarm ({} groups)", tail.len()),
            instance_count: tail_tokens,
            gpu_instances_emitted: emitted,
            overflow_badge_count: tail_tokens.saturating_sub(emitted as u64),
            merged_group_count: tail.len().min(u32::MAX as usize) as u32,
            is_overflow_aggregate: true,
        });
    }

    let total_draw_calls = batches.len() as u32;
    let total_gpu_instances: u64 = batches.iter().fold(0u64, |acc, b| {
        acc.saturating_add(b.gpu_instances_emitted as u64)
    });
    let overflow_hidden_instances: u64 = batches
        .iter()
        .fold(0u64, |acc, b| acc.saturating_add(b.overflow_badge_count));

    TokenBatchPlan {
        max_draw_calls_cap: cfg.max_draw_calls,
        max_instances_per_batch_cap: cfg.max_instances_per_batch,
        total_input_stacks: stacks.len(),
        total_logical_tokens,
        total_draw_calls,
        total_gpu_instances,
        overflow_collapsed_groups,
        overflow_hidden_instances,
        batches,
    }
}

/// Deterministic combined bundle coupling weather tabletop presets, 4-seat escrow geometry,
/// per-seat extraction status, and bounded token-swarm batching.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderWeatherEscrowBundle {
    pub weather: WeatherTabletopPreset,
    pub layout: CommanderEscrowRects,
    pub seat_statuses: [SeatEscrowStatus; COMMANDER_SEAT_COUNT],
    pub token_batch_plan: TokenBatchPlan,
    pub digest_fnv1a: u64,
    pub digest_hex: String,
}

#[derive(Serialize)]
struct BundleDigestPayload<'a> {
    weather: &'a WeatherTabletopPreset,
    layout: &'a CommanderEscrowRects,
    seat_statuses: &'a [SeatEscrowStatus; COMMANDER_SEAT_COUNT],
    token_batch_plan: &'a TokenBatchPlan,
}

/// Builds and digests a validated [`CommanderWeatherEscrowBundle`].
pub fn build_commander_weather_escrow_bundle(
    weather: WeatherTabletopPreset,
    viewer_seat: u8,
    seat_statuses: [SeatEscrowStatus; COMMANDER_SEAT_COUNT],
    token_stacks: &[GroupedTokenStack],
    token_config: TokenBatchConfig,
) -> Result<CommanderWeatherEscrowBundle, BoardPresetsError> {
    if viewer_seat as usize >= COMMANDER_SEAT_COUNT {
        return Err(BoardPresetsError::InvalidViewerSeat {
            viewer_seat,
            seat_count: COMMANDER_SEAT_COUNT as u8,
        });
    }
    if !weather.is_valid() {
        return Err(BoardPresetsError::InvalidLayout(
            "weather preset parameter exceeds 10_000 bps",
        ));
    }
    for status in &seat_statuses {
        if !status.respects_permanent_design_lock() {
            return Err(BoardPresetsError::InvalidLayout(
                "learned designs cannot be risked in ante escrow",
            ));
        }
    }

    let layout = build_four_seat_escrow_rects(viewer_seat);
    verify_escrow_rects(&layout)?;
    let token_batch_plan = solve_token_swarm_batches(token_stacks, token_config);

    let payload = BundleDigestPayload {
        weather: &weather,
        layout: &layout,
        seat_statuses: &seat_statuses,
        token_batch_plan: &token_batch_plan,
    };
    let digest_fnv1a = json_digest_u64(&payload);
    let digest_hex = format!("{digest_fnv1a:016x}");

    Ok(CommanderWeatherEscrowBundle {
        weather,
        layout,
        seat_statuses,
        token_batch_plan,
        digest_fnv1a,
        digest_hex,
    })
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Proves unconditionally that bounded token-swarm draw calls never exceed the hard cap,
    /// the clamped requested cap, or the input stack count.
    #[kani::proof]
    fn verify_token_batch_draw_count_bounded() {
        let input_stacks: u32 = kani::any();
        let requested_cap: u32 = kani::any();
        let draws = model_capped_draw_calls(input_stacks, requested_cap);
        let effective_cap = clamp_u32(
            requested_cap,
            MIN_TOKEN_DRAW_CALLS,
            HARD_MAX_TOKEN_DRAW_CALLS,
        );
        assert!(draws <= HARD_MAX_TOKEN_DRAW_CALLS);
        assert!(draws <= effective_cap);
        assert!(draws <= input_stacks);
        if input_stacks == 0 {
            assert!(draws == 0);
        } else {
            assert!(draws >= 1);
        }
    }

    /// Proves unconditionally that for every viewer rotation, all 4-seat Commander escrow
    /// zone rectangles remain strictly inside the viewport and pairwise non-overlapping.
    #[kani::proof]
    fn verify_four_seat_escrow_zones_disjoint_in_viewport() {
        let raw_viewer: u8 = kani::any();
        let viewer_seat = raw_viewer % (COMMANDER_SEAT_COUNT as u8);
        let layout = build_four_seat_escrow_rects(viewer_seat);
        let viewport = NormalizedRect::new(0, 0, VIEWPORT_MAX_BPS, VIEWPORT_MAX_BPS);

        assert!(layout.shared_escrow_corridor.is_valid());
        assert!(viewport.contains_rect(&layout.shared_escrow_corridor));
        assert!(layout.weather_hud_rail.is_valid());
        assert!(viewport.contains_rect(&layout.weather_hud_rail));
        assert!(
            !layout
                .shared_escrow_corridor
                .overlaps(&layout.weather_hud_rail)
        );

        let mut i = 0;
        while i < COMMANDER_SEAT_COUNT {
            let seat = layout.seats[i];
            assert!(seat.bounds.is_valid());
            assert!(viewport.contains_rect(&seat.bounds));
            assert!(!seat.bounds.overlaps(&layout.shared_escrow_corridor));
            assert!(!seat.bounds.overlaps(&layout.weather_hud_rail));

            let leaves = seat.leaf_rects();
            let mut a = 0;
            while a < leaves.len() {
                assert!(leaves[a].is_valid());
                assert!(seat.bounds.contains_rect(&leaves[a]));
                let mut b = a + 1;
                while b < leaves.len() {
                    assert!(!leaves[a].overlaps(&leaves[b]));
                    b += 1;
                }
                a += 1;
            }

            let mut j = i + 1;
            while j < COMMANDER_SEAT_COUNT {
                assert!(!seat.bounds.overlaps(&layout.seats[j].bounds));
                j += 1;
            }
            i += 1;
        }
    }
}
