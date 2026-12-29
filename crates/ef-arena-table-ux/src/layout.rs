//! 1v1 and 3-6p Commander battlefield layout, opponent seat ribbons, and camera focus targets.

use std::collections::BTreeMap;

use ef_mtg_rules::{Color, ManaPool, ManaUnit, ObjectId, PlayerId};
use serde::{Deserialize, Serialize};

use crate::clustering::PermanentCluster;

/// Overall table layout geometry adapted to player count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TableViewportMode {
    /// Classic vertical split suited for 1v1 matches.
    #[default]
    Duel1v1Vertical,
    /// Adaptive multi-seat Commander layout supporting 3-6 players.
    CommanderAdaptiveSeats,
}

/// Camera focus target driving smooth tabletop framing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CameraFocusTarget {
    /// Full-table tactical overview.
    #[default]
    Overview,
    /// Framed tightly on the currently active seat.
    ActiveSeat(PlayerId),
    /// Framed on the central combat lane during attacker/blocker declaration.
    CombatLane,
    /// Framed on the center-screen LIFO stack.
    StackCenter,
    /// Close-up inspection of a specific permanent or stack card.
    InspectCard(ObjectId),
}

/// Compact static-ability shorthand badge displayed on opponent seat ribbons.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaticAbilityBadge {
    /// Spell cost tax effect (e.g. +1/+2 generic).
    Tax,
    /// Limits spells cast per turn.
    RuleOfLaw,
    /// Nonbasic lands behave as basic Mountains.
    NonbasicLandsAreMountains,
    /// Rest-in-Peace style graveyard replacement/hate.
    GraveyardHate,
    /// Player has hexproof.
    Hexproof,
    /// Creatures are goaded.
    Goaded,
    /// Any other compact custom static effect badge.
    Custom(String),
}

impl StaticAbilityBadge {
    /// Returns the short uppercase ribbon label for compact display.
    #[must_use]
    pub fn short_label(&self) -> String {
        match self {
            Self::Tax => "TAX".to_owned(),
            Self::RuleOfLaw => "ROL".to_owned(),
            Self::NonbasicLandsAreMountains => "BM".to_owned(),
            Self::GraveyardHate => "GY-HATE".to_owned(),
            Self::Hexproof => "HX".to_owned(),
            Self::Goaded => "GOAD".to_owned(),
            Self::Custom(label) => label.to_ascii_uppercase(),
        }
    }
}

/// Serializable mana pool breakdown shown on seat ribbons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ManaPoolSummary {
    /// White mana floating.
    pub white: u32,
    /// Blue mana floating.
    pub blue: u32,
    /// Black mana floating.
    pub black: u32,
    /// Red mana floating.
    pub red: u32,
    /// Green mana floating.
    pub green: u32,
    /// Colorless mana floating.
    pub colorless: u32,
}

impl ManaPoolSummary {
    /// Projects a rules-engine [`ManaPool`] into a UI summary.
    #[must_use]
    pub const fn from_mana_pool(pool: &ManaPool) -> Self {
        Self {
            white: pool.amount(ManaUnit::Colored(Color::White)),
            blue: pool.amount(ManaUnit::Colored(Color::Blue)),
            black: pool.amount(ManaUnit::Colored(Color::Black)),
            red: pool.amount(ManaUnit::Colored(Color::Red)),
            green: pool.amount(ManaUnit::Colored(Color::Green)),
            colorless: pool.amount(ManaUnit::Colorless),
        }
    }

    /// Total mana floating across all colors and colorless.
    #[must_use]
    pub const fn total(self) -> u32 {
        self.white
            .saturating_add(self.blue)
            .saturating_add(self.black)
            .saturating_add(self.red)
            .saturating_add(self.green)
            .saturating_add(self.colorless)
    }
}

/// Normalized screen-space rectangle (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NormalizedRect {
    /// Left X coordinate.
    pub x: f32,
    /// Top Y coordinate.
    pub y: f32,
    /// Rectangle width.
    pub width: f32,
    /// Rectangle height.
    pub height: f32,
}

impl NormalizedRect {
    /// Constructs a new normalized rectangle.
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Input snapshot describing one seated player for ribbon layout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatSnapshotInput {
    /// Player identifier.
    pub player_id: PlayerId,
    /// Display name for the seat ribbon.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Commander combat damage received per attacking commander object ID.
    pub commander_damage_received: BTreeMap<ObjectId, u32>,
    /// Cards currently in hand.
    pub hand_count: usize,
    /// Cards remaining in library.
    pub library_count: usize,
    /// Cards in graveyard.
    pub graveyard_count: usize,
    /// Floating mana pool summary.
    pub mana_pool: ManaPoolSummary,
    /// Active static-ability shorthand badges affecting this seat.
    pub static_badges: Vec<StaticAbilityBadge>,
    /// Hex color identifying this seat across arrows, ribbons, and stack frames.
    pub seat_color_hex: String,
    /// Whether it is currently this seat's turn.
    pub is_active_turn: bool,
    /// Whether this seat currently holds priority.
    pub has_priority: bool,
}

/// Rendered compact ribbon representing an opponent seat along the top viewport edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpponentSeatRibbon {
    /// Zero-based opponent ribbon index from left to right.
    pub seat_index: usize,
    /// Player identifier.
    pub player_id: PlayerId,
    /// Display name.
    pub display_name: String,
    /// Current life total.
    pub life: i32,
    /// Commander combat damage pips received per attacker commander.
    pub commander_damage_pips: BTreeMap<ObjectId, u32>,
    /// Cards in hand.
    pub hand_count: usize,
    /// Cards in library.
    pub library_count: usize,
    /// Cards in graveyard.
    pub graveyard_count: usize,
    /// Floating mana pool summary.
    pub mana_pool: ManaPoolSummary,
    /// Static-ability shorthand badges active on this seat.
    pub static_badges: Vec<StaticAbilityBadge>,
    /// Seat hex color.
    pub seat_color_hex: String,
    /// Whether it is this seat's turn.
    pub is_active_turn: bool,
    /// Whether this seat holds priority.
    pub has_priority: bool,
    /// Normalized bounding rectangle along the top perimeter.
    pub bounds: NormalizedRect,
}

/// Group of land clusters organized by mana color for clean battlefield readability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LandColorGroup {
    /// Color bucket key (`"W"`, `"U"`, `"B"`, `"R"`, `"G"`, `"C"`, or `"Multi"`).
    pub color_key: String,
    /// Cluster IDs belonging to this land color group.
    pub cluster_ids: Vec<u64>,
    /// Total land count represented in this group.
    pub total_lands: u64,
    /// Normalized bounding box inside the land row.
    pub bounds: NormalizedRect,
}

/// Complete adaptive battlefield geometry snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BattlefieldLayout {
    /// Viewport mode selected from seat count.
    pub viewport_mode: TableViewportMode,
    /// Active camera framing target.
    pub camera_focus: CameraFocusTarget,
    /// Local player anchored at the bottom of the screen.
    pub local_player: PlayerId,
    /// Compact opponent seat ribbons anchored along the upper viewport.
    pub opponent_ribbons: Vec<OpponentSeatRibbon>,
    /// Local player land clusters grouped by inferred mana color.
    pub land_groups: Vec<LandColorGroup>,
    /// Local player creature clusters positioned in the front row.
    pub creature_front_row_ids: Vec<u64>,
    /// Local player non-creature, non-land clusters positioned in the back row.
    pub noncreature_back_row_ids: Vec<u64>,
    /// Normalized rectangle of the creature front row.
    pub creature_row_bounds: NormalizedRect,
    /// Normalized rectangle of the non-creature back row.
    pub noncreature_row_bounds: NormalizedRect,
    /// Normalized rectangle of the land row.
    pub land_row_bounds: NormalizedRect,
    /// Normalized rectangle of the central combat lane.
    pub combat_lane_bounds: NormalizedRect,
}

/// Computes an adaptive 1v1 or 3-6p Commander battlefield layout from seats and clusters.
#[must_use]
pub fn build_battlefield_layout(
    local_player: PlayerId,
    seats: &[SeatSnapshotInput],
    clusters: &[PermanentCluster],
    camera_focus: CameraFocusTarget,
) -> BattlefieldLayout {
    let viewport_mode = if seats.len() > 2 {
        TableViewportMode::CommanderAdaptiveSeats
    } else {
        TableViewportMode::Duel1v1Vertical
    };

    let opponents: Vec<&SeatSnapshotInput> = seats
        .iter()
        .filter(|seat| seat.player_id != local_player)
        .collect();

    let ribbon_count = opponents.len().max(1);
    #[allow(clippy::cast_precision_loss)]
    let gap = if ribbon_count > 3 { 0.012 } else { 0.02 };
    #[allow(clippy::cast_precision_loss)]
    let usable_width = (0.96 - gap * (ribbon_count.saturating_sub(1) as f32)).max(0.2);
    #[allow(clippy::cast_precision_loss)]
    let ribbon_width = usable_width / ribbon_count as f32;

    let opponent_ribbons: Vec<OpponentSeatRibbon> = opponents
        .into_iter()
        .enumerate()
        .map(|(idx, seat)| {
            #[allow(clippy::cast_precision_loss)]
            let x = 0.02 + idx as f32 * (ribbon_width + gap);
            OpponentSeatRibbon {
                seat_index: idx,
                player_id: seat.player_id,
                display_name: seat.display_name.clone(),
                life: seat.life,
                commander_damage_pips: seat.commander_damage_received.clone(),
                hand_count: seat.hand_count,
                library_count: seat.library_count,
                graveyard_count: seat.graveyard_count,
                mana_pool: seat.mana_pool,
                static_badges: seat.static_badges.clone(),
                seat_color_hex: seat.seat_color_hex.clone(),
                is_active_turn: seat.is_active_turn,
                has_priority: seat.has_priority,
                bounds: NormalizedRect::new(x, 0.02, ribbon_width, 0.12),
            }
        })
        .collect();

    let mut land_buckets: BTreeMap<String, (Vec<u64>, u64)> = BTreeMap::new();
    let mut creature_front_row_ids = Vec::new();
    let mut noncreature_back_row_ids = Vec::new();

    for cluster in clusters {
        if cluster.signature.controller != local_player {
            continue;
        }
        if cluster.is_creature {
            creature_front_row_ids.push(cluster.cluster_id);
        } else if cluster.is_land {
            let color_key =
                infer_land_color_key(&cluster.display_name, &cluster.signature.card_def_id.0);
            let entry = land_buckets.entry(color_key).or_default();
            entry.0.push(cluster.cluster_id);
            entry.1 = entry.1.saturating_add(cluster.count);
        } else {
            noncreature_back_row_ids.push(cluster.cluster_id);
        }
    }

    let land_row_bounds = NormalizedRect::new(0.06, 0.69, 0.56, 0.12);
    let group_count = land_buckets.len().max(1);
    #[allow(clippy::cast_precision_loss)]
    let group_width = land_row_bounds.width / group_count as f32;

    let land_groups: Vec<LandColorGroup> = land_buckets
        .into_iter()
        .enumerate()
        .map(|(idx, (color_key, (cluster_ids, total_lands)))| {
            #[allow(clippy::cast_precision_loss)]
            let x = land_row_bounds.x + idx as f32 * group_width;
            LandColorGroup {
                color_key,
                cluster_ids,
                total_lands,
                bounds: NormalizedRect::new(
                    x,
                    land_row_bounds.y,
                    (group_width - 0.008).max(0.04),
                    land_row_bounds.height,
                ),
            }
        })
        .collect();

    BattlefieldLayout {
        viewport_mode,
        camera_focus,
        local_player,
        opponent_ribbons,
        land_groups,
        creature_front_row_ids,
        noncreature_back_row_ids,
        creature_row_bounds: NormalizedRect::new(0.06, 0.49, 0.88, 0.16),
        noncreature_row_bounds: NormalizedRect::new(0.64, 0.69, 0.30, 0.12),
        land_row_bounds,
        combat_lane_bounds: NormalizedRect::new(0.06, 0.30, 0.88, 0.16),
    }
}

fn infer_land_color_key(name: &str, card_def_id: &str) -> String {
    let lower = format!(
        "{} {}",
        name.to_ascii_lowercase(),
        card_def_id.to_ascii_lowercase()
    );
    let mut hits = 0u8;
    let mut last = "C";
    if lower.contains("plains") || lower.contains("_w_") {
        hits += 1;
        last = "W";
    }
    if lower.contains("island") || lower.contains("_u_") {
        hits += 1;
        last = "U";
    }
    if lower.contains("swamp") || lower.contains("_b_") {
        hits += 1;
        last = "B";
    }
    if lower.contains("mountain") || lower.contains("_r_") {
        hits += 1;
        last = "R";
    }
    if lower.contains("forest") || lower.contains("_g_") {
        hits += 1;
        last = "G";
    }
    if hits > 1 {
        "Multi".to_owned()
    } else {
        last.to_owned()
    }
}
