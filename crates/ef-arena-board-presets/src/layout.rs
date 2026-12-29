//! Camera and zone layout presets using pure deterministic integer basis points (`0..=10_000`).

use serde::{Deserialize, Serialize};

use crate::error::BoardPresetsError;

/// Minimum normalized viewport coordinate in basis points.
pub const VIEWPORT_MIN_BPS: u32 = 0;

/// Maximum normalized viewport coordinate in basis points.
pub const VIEWPORT_MAX_BPS: u32 = 10_000;

/// Normalized integer rectangle in viewport basis points (`0..=10_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NormalizedRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl NormalizedRect {
    /// Constructs a new normalized rectangle.
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Exclusive right edge in basis points.
    #[must_use]
    pub const fn right(&self) -> u32 {
        self.x.saturating_add(self.width)
    }

    /// Exclusive bottom edge in basis points.
    #[must_use]
    pub const fn bottom(&self) -> u32 {
        self.y.saturating_add(self.height)
    }

    /// Area in square basis points.
    #[must_use]
    pub const fn area(&self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }

    /// Center point in basis points.
    #[must_use]
    pub const fn center(&self) -> (u32, u32) {
        (
            self.x.saturating_add(self.width / 2),
            self.y.saturating_add(self.height / 2),
        )
    }

    /// Returns `true` when width/height are positive and edges stay within `[0, 10_000]`.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.right() <= VIEWPORT_MAX_BPS
            && self.bottom() <= VIEWPORT_MAX_BPS
    }

    /// Returns `true` when two rectangles have positive-area interior overlap.
    #[must_use]
    pub const fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// Returns `true` when `other` lies completely inside `self`.
    #[must_use]
    pub const fn contains_rect(&self, other: &Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }
}

/// Supported Arena camera and table layout presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraPreset {
    /// Classic 1v1 tabletop layout (2 seats).
    OneVsOne,
    /// Four-player Commander 2x2 grid (4 seats).
    #[serde(rename = "commander_2x2")]
    Commander2x2,
    /// Two-Headed Giant paired teams (4 seats, 2 teams).
    TwoHeadedGiant,
    /// Vertical portrait-friendly mobile layout (2 seats).
    CompactMobile,
    /// Broadcast spectator layout with ticker and stack sidebar (2 or 4 seats).
    SpectatorBroadcast,
}

impl CameraPreset {
    /// All supported camera presets in canonical order.
    pub const ALL: [Self; 5] = [
        Self::OneVsOne,
        Self::Commander2x2,
        Self::TwoHeadedGiant,
        Self::CompactMobile,
        Self::SpectatorBroadcast,
    ];

    /// Stable slug identifier for serialization and logs.
    #[must_use]
    pub const fn id_slug(&self) -> &'static str {
        match self {
            Self::OneVsOne => "one_vs_one",
            Self::Commander2x2 => "commander_2x2",
            Self::TwoHeadedGiant => "two_headed_giant",
            Self::CompactMobile => "compact_mobile",
            Self::SpectatorBroadcast => "spectator_broadcast",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn display_name(&self) -> &'static str {
        match self {
            Self::OneVsOne => "1v1 Duel",
            Self::Commander2x2 => "Commander 2x2",
            Self::TwoHeadedGiant => "Two-Headed Giant",
            Self::CompactMobile => "Compact Mobile",
            Self::SpectatorBroadcast => "Spectator Broadcast",
        }
    }

    /// Default seat count for this preset.
    #[must_use]
    pub const fn default_seat_count(&self) -> u8 {
        match self {
            Self::OneVsOne | Self::CompactMobile | Self::SpectatorBroadcast => 2,
            Self::Commander2x2 | Self::TwoHeadedGiant => 4,
        }
    }

    /// Returns `true` when `seat_count` is supported by this preset.
    #[must_use]
    pub const fn accepts_seat_count(&self, seat_count: u8) -> bool {
        match self {
            Self::OneVsOne | Self::CompactMobile => seat_count == 2,
            Self::Commander2x2 | Self::TwoHeadedGiant => seat_count == 4,
            Self::SpectatorBroadcast => seat_count == 2 || seat_count == 4,
        }
    }
}

/// Deterministic camera rig parameters in integer basis points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CameraRigBps {
    /// Camera tilt pitch in basis points (`0` = top-down, `10_000` = horizon).
    pub pitch_bps: i32,
    /// Camera yaw rotation in basis points (`-10_000..=10_000`).
    pub yaw_bps: i32,
    /// Camera zoom factor (`10_000` = neutral 1.0x).
    pub zoom_bps: u32,
    /// Horizontal focus point in basis points.
    pub focus_x_bps: u32,
    /// Vertical focus point in basis points.
    pub focus_y_bps: u32,
}

/// Per-seat zone slot identifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneSlotKind {
    Battlefield,
    Lands,
    Hand,
    Library,
    Graveyard,
    Exile,
    CommandZone,
    LifeBadge,
}

impl ZoneSlotKind {
    /// All per-seat zone slots in canonical order.
    pub const ALL: [Self; 8] = [
        Self::Battlefield,
        Self::Lands,
        Self::Hand,
        Self::Library,
        Self::Graveyard,
        Self::Exile,
        Self::CommandZone,
        Self::LifeBadge,
    ];
}

/// Shared viewport-level HUD / overlay regions guaranteed not to overlap seat zones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GlobalRegionKind {
    StackOverlay,
    PhaseBar,
    BroadcastTicker,
    ActionBar,
}

/// Positioned zone rectangle belonging to a single seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatZoneRect {
    pub seat: u8,
    pub zone: ZoneSlotKind,
    pub rect: NormalizedRect,
}

/// Positioned global UI region.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GlobalRegionRect {
    pub kind: GlobalRegionKind,
    pub rect: NormalizedRect,
}

/// Layout bounds and zone slots for a single rotated seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatLayout {
    /// Logical seat index in the match.
    pub seat: u8,
    /// Relative slot index after rotating around `viewer_seat` (`0` = primary viewer slot).
    pub relative_slot: u8,
    /// Optional team index (populated for `TwoHeadedGiant`: `0` = viewer's team, `1` = opposing).
    pub team: Option<u8>,
    /// Outer bounding rectangle for this seat.
    pub bounds: NormalizedRect,
    /// Exact non-overlapping zone slots partitioned inside `bounds`.
    pub zones: Vec<SeatZoneRect>,
}

/// Full deterministic viewport layout plan for a preset and viewer seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardLayoutPlan {
    pub preset: CameraPreset,
    pub viewer_seat: u8,
    pub seat_count: u8,
    pub camera: CameraRigBps,
    pub seat_layouts: Vec<SeatLayout>,
    pub global_regions: Vec<GlobalRegionRect>,
}

impl BoardLayoutPlan {
    /// Returns all leaf rectangles (all seat zone slots plus all global regions).
    #[must_use]
    pub fn all_leaf_rects(&self) -> Vec<NormalizedRect> {
        let mut rects = Vec::new();
        for seat in &self.seat_layouts {
            for z in &seat.zones {
                rects.push(z.rect);
            }
        }
        for g in &self.global_regions {
            rects.push(g.rect);
        }
        rects
    }

    /// Looks up the layout for a specific logical seat.
    #[must_use]
    pub fn seat_layout(&self, seat: u8) -> Option<&SeatLayout> {
        self.seat_layouts.iter().find(|s| s.seat == seat)
    }

    /// Looks up a zone rectangle for a specific seat and zone slot.
    #[must_use]
    pub fn zone_rect(&self, seat: u8, zone: ZoneSlotKind) -> Option<NormalizedRect> {
        self.seat_layout(seat)?
            .zones
            .iter()
            .find(|z| z.zone == zone)
            .map(|z| z.rect)
    }

    /// Validates that every outer seat bound, zone slot, and global region lies within
    /// `[0, 10_000]`, every zone slot stays inside its owning seat bound, and no two
    /// distinct leaf rectangles or seat outer bounds overlap.
    pub fn verify_non_overlapping(&self) -> Result<(), BoardPresetsError> {
        for seat in &self.seat_layouts {
            if !seat.bounds.is_valid() {
                return Err(BoardPresetsError::InvalidLayout(
                    "seat bounds out of viewport range",
                ));
            }
            for z in &seat.zones {
                if !z.rect.is_valid() {
                    return Err(BoardPresetsError::InvalidLayout(
                        "zone rect out of viewport range",
                    ));
                }
                if !seat.bounds.contains_rect(&z.rect) {
                    return Err(BoardPresetsError::InvalidLayout(
                        "zone rect escapes seat bounds",
                    ));
                }
            }
        }

        for i in 0..self.seat_layouts.len() {
            for j in (i + 1)..self.seat_layouts.len() {
                if self.seat_layouts[i]
                    .bounds
                    .overlaps(&self.seat_layouts[j].bounds)
                {
                    return Err(BoardPresetsError::InvalidLayout("seat bounds overlap"));
                }
            }
        }

        for g in &self.global_regions {
            if !g.rect.is_valid() {
                return Err(BoardPresetsError::InvalidLayout(
                    "global region out of viewport range",
                ));
            }
        }

        let leaves = self.all_leaf_rects();
        for i in 0..leaves.len() {
            for j in (i + 1)..leaves.len() {
                if leaves[i].overlaps(&leaves[j]) {
                    return Err(BoardPresetsError::InvalidLayout("leaf rects overlap"));
                }
            }
        }

        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
enum SeatOrientation {
    BottomFacing,
    TopFacing,
    QuadrantBottom,
    QuadrantTop,
}

/// Computes a deterministic, strictly non-overlapping layout plan for the given preset,
/// seat count, and viewer seat.
pub fn compute_layout_plan(
    preset: CameraPreset,
    seat_count: u8,
    viewer_seat: u8,
) -> Result<BoardLayoutPlan, BoardPresetsError> {
    if !preset.accepts_seat_count(seat_count) {
        return Err(BoardPresetsError::InvalidSeatCount {
            preset: preset.id_slug(),
            seat_count,
        });
    }
    if viewer_seat >= seat_count {
        return Err(BoardPresetsError::InvalidViewerSeat {
            viewer_seat,
            seat_count,
        });
    }

    let plan = match preset {
        CameraPreset::OneVsOne => build_one_vs_one(viewer_seat),
        CameraPreset::Commander2x2 => build_commander_2x2(viewer_seat),
        CameraPreset::TwoHeadedGiant => build_two_headed_giant(viewer_seat),
        CameraPreset::CompactMobile => build_compact_mobile(viewer_seat),
        CameraPreset::SpectatorBroadcast => build_spectator_broadcast(seat_count, viewer_seat),
    };

    plan.verify_non_overlapping()?;
    Ok(plan)
}

fn build_one_vs_one(viewer_seat: u8) -> BoardLayoutPlan {
    let opponent = (viewer_seat + 1) % 2;
    let top_bounds = NormalizedRect::new(100, 100, 7_900, 4_550);
    let bottom_bounds = NormalizedRect::new(100, 5_350, 7_900, 4_550);

    BoardLayoutPlan {
        preset: CameraPreset::OneVsOne,
        viewer_seat,
        seat_count: 2,
        camera: CameraRigBps {
            pitch_bps: 3_200,
            yaw_bps: 0,
            zoom_bps: 10_000,
            focus_x_bps: 4_050,
            focus_y_bps: 5_000,
        },
        seat_layouts: vec![
            SeatLayout {
                seat: viewer_seat,
                relative_slot: 0,
                team: None,
                bounds: bottom_bounds,
                zones: partition_seat_zones(
                    viewer_seat,
                    bottom_bounds,
                    SeatOrientation::BottomFacing,
                ),
            },
            SeatLayout {
                seat: opponent,
                relative_slot: 1,
                team: None,
                bounds: top_bounds,
                zones: partition_seat_zones(opponent, top_bounds, SeatOrientation::TopFacing),
            },
        ],
        global_regions: vec![
            GlobalRegionRect {
                kind: GlobalRegionKind::PhaseBar,
                rect: NormalizedRect::new(100, 4_750, 7_900, 500),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::StackOverlay,
                rect: NormalizedRect::new(8_100, 100, 1_800, 7_400),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::ActionBar,
                rect: NormalizedRect::new(8_100, 7_600, 1_800, 2_300),
            },
        ],
    }
}

fn build_commander_2x2(viewer_seat: u8) -> BoardLayoutPlan {
    // Viewer sits bottom-left (slot 0); remaining seats rotate clockwise:
    // top-left (slot 1), top-right (slot 2), bottom-right (slot 3).
    let slot_bounds = [
        (
            NormalizedRect::new(100, 5_350, 3_900, 4_550),
            SeatOrientation::QuadrantBottom,
        ),
        (
            NormalizedRect::new(100, 100, 3_900, 4_550),
            SeatOrientation::QuadrantTop,
        ),
        (
            NormalizedRect::new(4_100, 100, 3_900, 4_550),
            SeatOrientation::QuadrantTop,
        ),
        (
            NormalizedRect::new(4_100, 5_350, 3_900, 4_550),
            SeatOrientation::QuadrantBottom,
        ),
    ];

    let mut seat_layouts = Vec::with_capacity(4);
    for (slot, (bounds, orientation)) in slot_bounds.into_iter().enumerate() {
        let rel = slot as u8;
        let seat = (viewer_seat + rel) % 4;
        seat_layouts.push(SeatLayout {
            seat,
            relative_slot: rel,
            team: None,
            bounds,
            zones: partition_seat_zones(seat, bounds, orientation),
        });
    }

    BoardLayoutPlan {
        preset: CameraPreset::Commander2x2,
        viewer_seat,
        seat_count: 4,
        camera: CameraRigBps {
            pitch_bps: 2_600,
            yaw_bps: 0,
            zoom_bps: 8_200,
            focus_x_bps: 4_050,
            focus_y_bps: 5_000,
        },
        seat_layouts,
        global_regions: vec![
            GlobalRegionRect {
                kind: GlobalRegionKind::PhaseBar,
                rect: NormalizedRect::new(100, 4_750, 7_900, 500),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::StackOverlay,
                rect: NormalizedRect::new(8_100, 100, 1_800, 7_600),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::ActionBar,
                rect: NormalizedRect::new(8_100, 7_800, 1_800, 2_100),
            },
        ],
    }
}

fn build_two_headed_giant(viewer_seat: u8) -> BoardLayoutPlan {
    // Default teams: seats {0, 1} = team A, seats {2, 3} = team B.
    // Viewer and their teammate occupy the bottom row; opposing team occupies the top row.
    let viewer_team_raw = viewer_seat / 2;
    let teammate = if viewer_seat.is_multiple_of(2) {
        viewer_seat + 1
    } else {
        viewer_seat - 1
    };
    let opp_base = (1 - viewer_team_raw) * 2;
    let opp_left = opp_base;
    let opp_right = opp_base + 1;

    let seats_spec = [
        (
            viewer_seat,
            0u8,
            0u8,
            NormalizedRect::new(100, 5_350, 3_900, 4_550),
            SeatOrientation::QuadrantBottom,
        ),
        (
            teammate,
            1u8,
            0u8,
            NormalizedRect::new(4_100, 5_350, 3_900, 4_550),
            SeatOrientation::QuadrantBottom,
        ),
        (
            opp_left,
            2u8,
            1u8,
            NormalizedRect::new(100, 100, 3_900, 4_550),
            SeatOrientation::QuadrantTop,
        ),
        (
            opp_right,
            3u8,
            1u8,
            NormalizedRect::new(4_100, 100, 3_900, 4_550),
            SeatOrientation::QuadrantTop,
        ),
    ];

    let seat_layouts = seats_spec
        .into_iter()
        .map(|(seat, rel, team, bounds, orientation)| SeatLayout {
            seat,
            relative_slot: rel,
            team: Some(team),
            bounds,
            zones: partition_seat_zones(seat, bounds, orientation),
        })
        .collect();

    BoardLayoutPlan {
        preset: CameraPreset::TwoHeadedGiant,
        viewer_seat,
        seat_count: 4,
        camera: CameraRigBps {
            pitch_bps: 2_900,
            yaw_bps: 0,
            zoom_bps: 8_600,
            focus_x_bps: 4_050,
            focus_y_bps: 5_000,
        },
        seat_layouts,
        global_regions: vec![
            GlobalRegionRect {
                kind: GlobalRegionKind::PhaseBar,
                rect: NormalizedRect::new(100, 4_750, 7_900, 500),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::StackOverlay,
                rect: NormalizedRect::new(8_100, 100, 1_800, 7_600),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::ActionBar,
                rect: NormalizedRect::new(8_100, 7_800, 1_800, 2_100),
            },
        ],
    }
}

fn build_compact_mobile(viewer_seat: u8) -> BoardLayoutPlan {
    // Portrait-friendly vertical stacking with full-width bottom action strip and compact top stack.
    let opponent = (viewer_seat + 1) % 2;
    let top_bounds = NormalizedRect::new(100, 100, 9_800, 3_750);
    let bottom_bounds = NormalizedRect::new(100, 5_100, 9_800, 3_950);

    BoardLayoutPlan {
        preset: CameraPreset::CompactMobile,
        viewer_seat,
        seat_count: 2,
        camera: CameraRigBps {
            pitch_bps: 1_800,
            yaw_bps: 0,
            zoom_bps: 10_800,
            focus_x_bps: 5_000,
            focus_y_bps: 5_100,
        },
        seat_layouts: vec![
            SeatLayout {
                seat: viewer_seat,
                relative_slot: 0,
                team: None,
                bounds: bottom_bounds,
                zones: partition_seat_zones(
                    viewer_seat,
                    bottom_bounds,
                    SeatOrientation::BottomFacing,
                ),
            },
            SeatLayout {
                seat: opponent,
                relative_slot: 1,
                team: None,
                bounds: top_bounds,
                zones: partition_seat_zones(opponent, top_bounds, SeatOrientation::TopFacing),
            },
        ],
        global_regions: vec![
            GlobalRegionRect {
                kind: GlobalRegionKind::PhaseBar,
                rect: NormalizedRect::new(100, 3_950, 6_400, 1_050),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::StackOverlay,
                rect: NormalizedRect::new(6_600, 3_950, 3_300, 1_050),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::ActionBar,
                rect: NormalizedRect::new(100, 9_150, 9_800, 750),
            },
        ],
    }
}

fn build_spectator_broadcast(seat_count: u8, viewer_seat: u8) -> BoardLayoutPlan {
    // Dedicated broadcast ticker at the bottom, phase bar in the middle, stack sidebar on right.
    let seat_layouts = if seat_count == 2 {
        let opponent = (viewer_seat + 1) % 2;
        let top_bounds = NormalizedRect::new(100, 100, 7_700, 4_150);
        let bottom_bounds = NormalizedRect::new(100, 4_850, 7_700, 4_150);
        vec![
            SeatLayout {
                seat: viewer_seat,
                relative_slot: 0,
                team: None,
                bounds: bottom_bounds,
                zones: partition_seat_zones(
                    viewer_seat,
                    bottom_bounds,
                    SeatOrientation::BottomFacing,
                ),
            },
            SeatLayout {
                seat: opponent,
                relative_slot: 1,
                team: None,
                bounds: top_bounds,
                zones: partition_seat_zones(opponent, top_bounds, SeatOrientation::TopFacing),
            },
        ]
    } else {
        let slot_bounds = [
            (
                NormalizedRect::new(100, 4_850, 3_800, 4_150),
                SeatOrientation::QuadrantBottom,
            ),
            (
                NormalizedRect::new(100, 100, 3_800, 4_150),
                SeatOrientation::QuadrantTop,
            ),
            (
                NormalizedRect::new(4_000, 100, 3_800, 4_150),
                SeatOrientation::QuadrantTop,
            ),
            (
                NormalizedRect::new(4_000, 4_850, 3_800, 4_150),
                SeatOrientation::QuadrantBottom,
            ),
        ];
        slot_bounds
            .into_iter()
            .enumerate()
            .map(|(slot, (bounds, orientation))| {
                let rel = slot as u8;
                let seat = (viewer_seat + rel) % 4;
                SeatLayout {
                    seat,
                    relative_slot: rel,
                    team: None,
                    bounds,
                    zones: partition_seat_zones(seat, bounds, orientation),
                }
            })
            .collect()
    };

    BoardLayoutPlan {
        preset: CameraPreset::SpectatorBroadcast,
        viewer_seat,
        seat_count,
        camera: CameraRigBps {
            pitch_bps: 2_400,
            yaw_bps: 0,
            zoom_bps: if seat_count == 2 { 9_400 } else { 8_000 },
            focus_x_bps: 3_950,
            focus_y_bps: 4_550,
        },
        seat_layouts,
        global_regions: vec![
            GlobalRegionRect {
                kind: GlobalRegionKind::PhaseBar,
                rect: NormalizedRect::new(100, 4_330, 7_700, 440),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::StackOverlay,
                rect: NormalizedRect::new(7_900, 100, 2_000, 7_000),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::ActionBar,
                rect: NormalizedRect::new(7_900, 7_200, 2_000, 1_800),
            },
            GlobalRegionRect {
                kind: GlobalRegionKind::BroadcastTicker,
                rect: NormalizedRect::new(100, 9_100, 9_800, 800),
            },
        ],
    }
}

/// Partitions a seat's bounding rectangle into 8 exact, non-overlapping zone rectangles.
fn partition_seat_zones(
    seat: u8,
    bounds: NormalizedRect,
    orientation: SeatOrientation,
) -> Vec<SeatZoneRect> {
    let gap = 20u32;
    let total_h = bounds.height;
    let usable_h = total_h.saturating_sub(gap * 2);

    let (bf_h, mid_h, hand_h) = match orientation {
        SeatOrientation::BottomFacing | SeatOrientation::TopFacing => {
            let bf = usable_h * 48 / 100;
            let mid = usable_h * 26 / 100;
            let hand = usable_h.saturating_sub(bf + mid);
            (bf, mid, hand)
        }
        SeatOrientation::QuadrantBottom | SeatOrientation::QuadrantTop => {
            let bf = usable_h * 46 / 100;
            let mid = usable_h * 30 / 100;
            let hand = usable_h.saturating_sub(bf + mid);
            (bf, mid, hand)
        }
    };

    let (row_bf, row_mid, row_hand) = match orientation {
        SeatOrientation::BottomFacing | SeatOrientation::QuadrantBottom => {
            let y_bf = bounds.y;
            let y_mid = y_bf + bf_h + gap;
            let y_hand = y_mid + mid_h + gap;
            (
                NormalizedRect::new(bounds.x, y_bf, bounds.width, bf_h),
                NormalizedRect::new(bounds.x, y_mid, bounds.width, mid_h),
                NormalizedRect::new(bounds.x, y_hand, bounds.width, hand_h),
            )
        }
        SeatOrientation::TopFacing | SeatOrientation::QuadrantTop => {
            let y_hand = bounds.y;
            let y_mid = y_hand + hand_h + gap;
            let y_bf = y_mid + mid_h + gap;
            (
                NormalizedRect::new(bounds.x, y_bf, bounds.width, bf_h),
                NormalizedRect::new(bounds.x, y_mid, bounds.width, mid_h),
                NormalizedRect::new(bounds.x, y_hand, bounds.width, hand_h),
            )
        }
    };

    // Middle row splits horizontally into 6 exact non-overlapping segments:
    // [Library, Graveyard, Lands, Exile, CommandZone, LifeBadge] (mirrored for top seats).
    let weights_bottom = [
        (ZoneSlotKind::Library, 11u32),
        (ZoneSlotKind::Graveyard, 11u32),
        (ZoneSlotKind::Lands, 45u32),
        (ZoneSlotKind::Exile, 11u32),
        (ZoneSlotKind::CommandZone, 11u32),
        (ZoneSlotKind::LifeBadge, 11u32),
    ];
    let weights_top = [
        (ZoneSlotKind::LifeBadge, 11u32),
        (ZoneSlotKind::CommandZone, 11u32),
        (ZoneSlotKind::Exile, 11u32),
        (ZoneSlotKind::Lands, 45u32),
        (ZoneSlotKind::Graveyard, 11u32),
        (ZoneSlotKind::Library, 11u32),
    ];

    let weights = match orientation {
        SeatOrientation::BottomFacing | SeatOrientation::QuadrantBottom => &weights_bottom,
        SeatOrientation::TopFacing | SeatOrientation::QuadrantTop => &weights_top,
    };

    let mut zones = Vec::with_capacity(8);
    zones.push(SeatZoneRect {
        seat,
        zone: ZoneSlotKind::Battlefield,
        rect: row_bf,
    });
    zones.push(SeatZoneRect {
        seat,
        zone: ZoneSlotKind::Hand,
        rect: row_hand,
    });

    let count = weights.len() as u32;
    let total_gaps = gap * (count - 1);
    let usable_w = row_mid.width.saturating_sub(total_gaps);
    let mut cursor_x = row_mid.x;
    let mut remaining_w = usable_w;

    for (idx, (kind, pct)) in weights.iter().enumerate() {
        let seg_w = if idx + 1 == weights.len() {
            remaining_w
        } else {
            let w = usable_w * *pct / 100;
            remaining_w = remaining_w.saturating_sub(w);
            w
        };
        zones.push(SeatZoneRect {
            seat,
            zone: *kind,
            rect: NormalizedRect::new(cursor_x, row_mid.y, seg_w, row_mid.height),
        });
        cursor_x = cursor_x + seg_w + gap;
    }

    zones
}
