//! Guaranteed minimum card and token interactive hitboxes under 1,024+ token swarms.

use ef_arena_table_ux::{Board3dBudget, PermanentVisualSnapshot, TacticalClarityMode};
use ef_arena_telemetry_hud::recommended_clarity_mode;
use ef_tabletop_hud_ux::{BoardGroupingResult, group_board_permanents};
use serde::{Deserialize, Serialize};

use crate::error::BoardClarityError;
use crate::hash_digest;

/// Minimum interactive card hitbox width in logical pixels.
pub const MIN_CARD_HITBOX_WIDTH_PX: f32 = 48.0;

/// Minimum interactive card hitbox height in logical pixels.
pub const MIN_CARD_HITBOX_HEIGHT_PX: f32 = 64.0;

/// Minimum interactive token cluster badge hitbox size (width and height) in logical pixels.
pub const MIN_TOKEN_BADGE_HITBOX_PX: f32 = 44.0;

/// Permanent count at or above which swarm hitbox compression is strictly required.
pub const MIN_SWARM_CLUSTER_THRESHOLD: usize = 1_024;

/// Horizontal and vertical gutter separating adjacent interactive hitboxes in logical pixels.
const HITBOX_GUTTER_PX: f32 = 6.0;

/// Outer margin framing interactive board rows inside the viewport in logical pixels.
const VIEWPORT_MARGIN_PX: f32 = 12.0;

/// Logical pixel dimensions of the target viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewportDimensions {
    /// Viewport width in logical pixels.
    pub width_px: u32,
    /// Viewport height in logical pixels.
    pub height_px: u32,
}

impl ViewportDimensions {
    /// Desktop 1080p reference viewport (`1920x1080`).
    pub const DESKTOP_1080P: Self = Self {
        width_px: 1920,
        height_px: 1080,
    };

    /// Compact 720p laptop viewport (`1280x720`).
    pub const LAPTOP_720P: Self = Self {
        width_px: 1280,
        height_px: 720,
    };

    /// Portrait mobile reference viewport (`390x844`).
    pub const MOBILE_PORTRAIT: Self = Self {
        width_px: 390,
        height_px: 844,
    };

    /// Validates that the viewport can contain at least one minimum card hitbox plus margins.
    pub fn validate(self) -> Result<(), BoardClarityError> {
        if self.width_px == 0 || self.height_px == 0 {
            return Err(BoardClarityError::InvalidViewport {
                width_px: self.width_px,
                height_px: self.height_px,
                reason: "width and height must be > 0",
            });
        }
        #[allow(clippy::cast_precision_loss)]
        let min_w = (MIN_CARD_HITBOX_WIDTH_PX + VIEWPORT_MARGIN_PX * 2.0) as u32;
        #[allow(clippy::cast_precision_loss)]
        let min_h = (MIN_CARD_HITBOX_HEIGHT_PX + VIEWPORT_MARGIN_PX * 2.0) as u32;
        if self.width_px < min_w || self.height_px < min_h {
            return Err(BoardClarityError::InvalidViewport {
                width_px: self.width_px,
                height_px: self.height_px,
                reason: "viewport is smaller than a single minimum card hitbox",
            });
        }
        Ok(())
    }
}

impl Default for ViewportDimensions {
    fn default() -> Self {
        Self::DESKTOP_1080P
    }
}

/// Classification determining which interactive hitbox floor applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractiveElementKind {
    /// Non-token battlefield permanent card.
    Card,
    /// Clustered token swarm badge representing 1+ identical tokens.
    TokenClusterBadge,
    /// Designated Commander permanent plate.
    CommanderPlate,
}

impl InteractiveElementKind {
    /// Minimum `(width_px, height_px)` guaranteed for this element kind.
    #[must_use]
    pub const fn min_size_px(self) -> (f32, f32) {
        match self {
            Self::Card | Self::CommanderPlate => {
                (MIN_CARD_HITBOX_WIDTH_PX, MIN_CARD_HITBOX_HEIGHT_PX)
            }
            Self::TokenClusterBadge => (MIN_TOKEN_BADGE_HITBOX_PX, MIN_TOKEN_BADGE_HITBOX_PX),
        }
    }
}

/// Axis-aligned interactive hitbox rectangle in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HitboxRect {
    /// Left edge in logical pixels.
    pub x_px: f32,
    /// Top edge in logical pixels.
    pub y_px: f32,
    /// Rectangle width in logical pixels.
    pub width_px: f32,
    /// Rectangle height in logical pixels.
    pub height_px: f32,
}

impl HitboxRect {
    /// Returns `true` when the entire rectangle lies inside `viewport`.
    #[must_use]
    pub fn within_viewport(self, viewport: ViewportDimensions) -> bool {
        #[allow(clippy::cast_precision_loss)]
        let vw = viewport.width_px as f32;
        #[allow(clippy::cast_precision_loss)]
        let vh = viewport.height_px as f32;
        self.x_px >= 0.0
            && self.y_px >= 0.0
            && self.width_px > 0.0
            && self.height_px > 0.0
            && (self.x_px + self.width_px) <= vw + 0.01
            && (self.y_px + self.height_px) <= vh + 0.01
    }
}

/// Governed hitbox placement emitted for one clustered board stack sub-bucket.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GovernedHitbox {
    /// Deterministic bucket identifier matching `ef_tabletop_hud_ux::BoardSubBucket::bucket_id`.
    pub bucket_id: u64,
    /// Representative object ID anchoring focus/hover.
    pub representative_object_id: u64,
    /// Human-readable display name.
    pub display_name: String,
    /// Compact count badge (`"×1"`, `"×256"`, `"×1k"`).
    pub badge_label: String,
    /// Number of permanents represented inside this single clickable target.
    pub member_count: u64,
    /// Element classification controlling the minimum floor.
    pub kind: InteractiveElementKind,
    /// Zero-based pagination page index when board rows overflow viewport capacity.
    pub page_index: u32,
    /// Final clamped interactive rectangle in logical pixels.
    pub rect: HitboxRect,
    /// `true` when this hitbox had to be clamped upward from its naive swarm slot size.
    pub clamped_to_floor: bool,
}

/// Consolidated hitbox governance report emitted by [`govern_board_hitboxes`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HitboxGovernorReport {
    /// Target viewport used for pixel geometry.
    pub viewport: ViewportDimensions,
    /// Clarity mode recommended by `ef-arena-telemetry-hud` for this permanent count.
    pub clarity_mode: TacticalClarityMode,
    /// Raw input permanent count before clustering.
    pub input_permanent_count: usize,
    /// Number of top-level grouped stacks from `ef-tabletop-hud-ux`.
    pub grouped_stack_count: usize,
    /// Number of distinguishable interactive hitbox sub-buckets emitted.
    pub hitbox_count: usize,
    /// Lossless compression ratio scaled by 100 (`input / max(hitboxes, 1) * 100`).
    pub compression_ratio_x100: u32,
    /// Minimum observed hitbox width across all emitted elements (in logical pixels).
    pub min_observed_width_px: f32,
    /// Minimum observed hitbox height across all emitted elements (in logical pixels).
    pub min_observed_height_px: f32,
    /// Number of pagination pages required so hitboxes never shrink below their floor.
    pub pages_required: u32,
    /// Count of elements whose naive slot size fell below the floor and was clamped upward.
    pub clamped_up_count: usize,
    /// `true` iff every emitted hitbox satisfies its element-kind minimum width/height floor.
    pub all_meet_minimum_floor: bool,
    /// `true` iff every emitted hitbox fits completely inside `viewport`.
    pub all_within_viewport: bool,
    /// `true` iff every input permanent ID survived lossless grouping intact.
    pub all_member_ids_preserved: bool,
    /// Deterministic ordered list of governed hitboxes.
    pub hitboxes: Vec<GovernedHitbox>,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Groups `snapshots` via `ef-tabletop-hud-ux` and allocates guaranteed minimum interactive
/// hitboxes inside `viewport`, paginating rather than shrinking below the accessibility floor.
pub fn govern_board_hitboxes(
    viewport: ViewportDimensions,
    snapshots: &[PermanentVisualSnapshot],
    _budget: &Board3dBudget,
) -> Result<HitboxGovernorReport, BoardClarityError> {
    viewport.validate()?;

    let token_count_u32 = u32::try_from(snapshots.len()).unwrap_or(u32::MAX);
    let clarity_mode = recommended_clarity_mode(token_count_u32);
    let grouping: BoardGroupingResult = group_board_permanents(snapshots)?;

    #[allow(clippy::cast_precision_loss)]
    let usable_width = (viewport.width_px as f32 - VIEWPORT_MARGIN_PX * 2.0).max(1.0);
    #[allow(clippy::cast_precision_loss)]
    let usable_height = (viewport.height_px as f32 - VIEWPORT_MARGIN_PX * 2.0).max(1.0);

    // Flatten grouped sub-buckets deterministically while preserving stack order.
    let mut items = Vec::with_capacity(grouping.sub_bucket_count);
    for stack in &grouping.stacks {
        let kind = if stack.is_commander {
            InteractiveElementKind::CommanderPlate
        } else if stack.is_token {
            InteractiveElementKind::TokenClusterBadge
        } else {
            InteractiveElementKind::Card
        };
        for bucket in &stack.sub_buckets {
            items.push((stack.display_name.as_str(), kind, bucket));
        }
    }

    let raw_count = snapshots.len().max(1);
    #[allow(clippy::cast_precision_loss)]
    let naive_slot_w = usable_width / raw_count as f32;

    // Choose a deterministic grid stride sized so every slot accommodates the largest floor present.
    let max_floor_w = items
        .iter()
        .map(|(_, kind, _)| kind.min_size_px().0)
        .fold(MIN_TOKEN_BADGE_HITBOX_PX, f32::max);
    let max_floor_h = items
        .iter()
        .map(|(_, kind, _)| kind.min_size_px().1)
        .fold(MIN_TOKEN_BADGE_HITBOX_PX, f32::max);

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cols_per_page = (((usable_width + HITBOX_GUTTER_PX) / (max_floor_w + HITBOX_GUTTER_PX))
        .floor() as usize)
        .max(1);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rows_per_page = (((usable_height + HITBOX_GUTTER_PX) / (max_floor_h + HITBOX_GUTTER_PX))
        .floor() as usize)
        .max(1);
    let slots_per_page = cols_per_page.saturating_mul(rows_per_page).max(1);

    let active_cols = items.len().clamp(1, cols_per_page);
    #[allow(clippy::cast_precision_loss)]
    let distributed_w = ((usable_width - HITBOX_GUTTER_PX * active_cols.saturating_sub(1) as f32)
        / active_cols as f32)
        .clamp(max_floor_w, 132.0);
    let distributed_h = (distributed_w * 1.33).clamp(max_floor_h, 176.0);

    let mut hitboxes = Vec::with_capacity(items.len());
    let mut clamped_up_count = 0usize;
    let mut max_page_seen = 0u32;

    for (idx, (display_name, kind, bucket)) in items.into_iter().enumerate() {
        let (floor_w, floor_h) = kind.min_size_px();
        let page_index = u32::try_from(idx / slots_per_page).unwrap_or(u32::MAX);
        if page_index > max_page_seen {
            max_page_seen = page_index;
        }
        let page_slot = idx % slots_per_page;
        let col = page_slot % cols_per_page;
        let row = page_slot / cols_per_page;

        let target_w = if kind == InteractiveElementKind::TokenClusterBadge {
            distributed_w.min(96.0).max(floor_w)
        } else {
            distributed_w.max(floor_w)
        };
        let target_h = if kind == InteractiveElementKind::TokenClusterBadge {
            distributed_w.min(96.0).max(floor_h)
        } else {
            distributed_h.max(floor_h)
        };

        let clamped_to_floor =
            naive_slot_w < floor_w || snapshots.len() >= MIN_SWARM_CLUSTER_THRESHOLD;
        if clamped_to_floor {
            clamped_up_count += 1;
        }

        #[allow(clippy::cast_precision_loss)]
        let cell_x =
            VIEWPORT_MARGIN_PX + col as f32 * (max_floor_w.max(distributed_w) + HITBOX_GUTTER_PX);
        #[allow(clippy::cast_precision_loss)]
        let cell_y =
            VIEWPORT_MARGIN_PX + row as f32 * (max_floor_h.max(distributed_h) + HITBOX_GUTTER_PX);

        // Clamp cell origins conservatively so no single element ever spills across the right/bottom edge.
        #[allow(clippy::cast_precision_loss)]
        let max_x = (viewport.width_px as f32 - target_w).max(0.0);
        #[allow(clippy::cast_precision_loss)]
        let max_y = (viewport.height_px as f32 - target_h).max(0.0);
        let rect = HitboxRect {
            x_px: cell_x.clamp(0.0, max_x),
            y_px: cell_y.clamp(0.0, max_y),
            width_px: target_w,
            height_px: target_h,
        };

        hitboxes.push(GovernedHitbox {
            bucket_id: bucket.bucket_id,
            representative_object_id: bucket.representative_id.0,
            display_name: display_name.to_owned(),
            badge_label: bucket.badge_label.clone(),
            member_count: bucket.count,
            kind,
            page_index,
            rect,
            clamped_to_floor,
        });
    }

    let (min_observed_width_px, min_observed_height_px) = if hitboxes.is_empty() {
        (0.0, 0.0)
    } else {
        (
            hitboxes
                .iter()
                .map(|hb| hb.rect.width_px)
                .fold(f32::INFINITY, f32::min),
            hitboxes
                .iter()
                .map(|hb| hb.rect.height_px)
                .fold(f32::INFINITY, f32::min),
        )
    };

    let all_meet_minimum_floor = hitboxes.iter().all(|hb| {
        let (fw, fh) = hb.kind.min_size_px();
        hb.rect.width_px >= fw && hb.rect.height_px >= fh
    });
    let all_within_viewport = hitboxes.iter().all(|hb| hb.rect.within_viewport(viewport));
    let pages_required = if hitboxes.is_empty() {
        0
    } else {
        max_page_seen.saturating_add(1)
    };

    let mut digest_parts = vec![
        format!("vp={}x{}", viewport.width_px, viewport.height_px),
        format!("in={}", grouping.input_permanent_count),
        format!("stacks={}", grouping.grouped_stack_count),
        format!("hb={}", hitboxes.len()),
        format!("pages={pages_required}"),
        format!("floor={}", u8::from(all_meet_minimum_floor)),
        format!("fit={}", u8::from(all_within_viewport)),
        format!("kept={}", u8::from(grouping.all_member_ids_preserved)),
    ];
    for hb in &hitboxes {
        digest_parts.push(format!(
            "HB:{}:p{}:{:.0}x{:.0}:x{}",
            hb.bucket_id, hb.page_index, hb.rect.width_px, hb.rect.height_px, hb.member_count
        ));
    }

    Ok(HitboxGovernorReport {
        viewport,
        clarity_mode,
        input_permanent_count: grouping.input_permanent_count,
        grouped_stack_count: grouping.grouped_stack_count,
        hitbox_count: hitboxes.len(),
        compression_ratio_x100: grouping.compression_ratio_x100,
        min_observed_width_px,
        min_observed_height_px,
        pages_required,
        clamped_up_count,
        all_meet_minimum_floor,
        all_within_viewport,
        all_member_ids_preserved: grouping.all_member_ids_preserved,
        hitboxes,
        digest: hash_digest(&digest_parts),
    })
}
