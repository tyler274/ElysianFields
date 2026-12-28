//! Redacted 8-seat Booster Draft pod UI state, seating ring visualizer, and signal hints.

use std::collections::BTreeMap;

use ef_draft_sealed_engine::{
    BotStrategy, ColorMask, DraftCardInstance, DraftColor, DraftPhase, PassDirection,
};
use ef_hsr_sets::CardRarity;
use serde::{Deserialize, Serialize};

/// Role assigned to a seat in the 8-player Booster Draft pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeatRole {
    /// Human-controlled drafter seat.
    Human,
    /// Tactical AI drafter running the configured bot evaluation strategy.
    Bot(BotStrategy),
}

impl SeatRole {
    /// Short display label suitable for seating-ring badges.
    #[must_use]
    pub const fn badge_label(self) -> &'static str {
        match self {
            Self::Human => "You",
            Self::Bot(BotStrategy::Balanced) => "Bot (Balanced)",
            Self::Bot(BotStrategy::SignalReader) => "Bot (Signals)",
            Self::Bot(BotStrategy::HateDrafter) => "Bot (Hate)",
            Self::Bot(BotStrategy::PathSynergy) => "Bot (Path)",
        }
    }
}

/// Formatted pass-direction code for a draft round (e.g., `"P1L"`, `"P2R"`, `"P3L"`).
#[must_use]
pub fn format_pass_code(round: usize, direction: PassDirection) -> String {
    let arrow = match direction {
        PassDirection::Left => 'L',
        PassDirection::Right => 'R',
    };
    format!("P{}{arrow}", round + 1)
}

/// Full display name for a [`DraftColor`].
#[must_use]
pub const fn color_display_name(color: DraftColor) -> &'static str {
    match color {
        DraftColor::White => "White",
        DraftColor::Blue => "Blue",
        DraftColor::Black => "Black",
        DraftColor::Red => "Red",
        DraftColor::Green => "Green",
    }
}

/// Computes the seat index that receives a pack passed from `seat`.
#[must_use]
pub const fn pass_target_seat(seat: usize, seat_count: usize, direction: PassDirection) -> usize {
    if seat_count == 0 {
        return 0;
    }
    let s = seat % seat_count;
    match direction {
        PassDirection::Left => {
            if s == seat_count - 1 {
                0
            } else {
                s + 1
            }
        }
        PassDirection::Right => {
            if s == 0 {
                seat_count - 1
            } else {
                s - 1
            }
        }
    }
}

/// Computes the seat index that passes a pack to `seat`.
#[must_use]
pub const fn passing_from_seat(seat: usize, seat_count: usize, direction: PassDirection) -> usize {
    if seat_count == 0 {
        return 0;
    }
    let s = seat % seat_count;
    match direction {
        PassDirection::Left => {
            if s == 0 {
                seat_count - 1
            } else {
                s - 1
            }
        }
        PassDirection::Right => {
            if s == seat_count - 1 {
                0
            } else {
                s + 1
            }
        }
    }
}

/// Public per-seat node displayed inside the Pod Seating Ring Visualizer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PodSeatNode {
    /// Zero-based seat index in the pod.
    pub seat_index: usize,
    /// Human-readable seat label.
    pub display_name: String,
    /// Whether this seat is human- or bot-controlled.
    pub role: SeatRole,
    /// Angular position in degrees around the ring (0..360; seat 0 sits at bottom `180.0`).
    pub angle_deg: f32,
    /// Whether this seat has locked in its pick for the current step.
    pub has_picked_this_step: bool,
    /// Number of packs currently waiting in this seat's queue (0 or 1+ during async passing).
    pub queued_packs_count: usize,
    /// Count of cards in this seat's active pack without exposing card identities.
    pub active_pack_size: Option<usize>,
    /// Total cards drafted by this seat so far.
    pub drafted_count: usize,
    /// Seat's primary colors - strictly `None` for other seats until the draft ends.
    pub primary_colors: Option<Vec<DraftColor>>,
    /// Neighbor receiving packs from this seat in the active round.
    pub pass_target_seat: usize,
    /// Neighbor passing packs to this seat in the active round.
    pub passing_from_seat: usize,
    /// True only when this node matches the viewing seat.
    pub is_viewer: bool,
}

/// Ring-layout snapshot for rendering all seats and queued pack arrows in desktop/WASM UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PodSeatingRingView {
    /// Total seats seated at the table.
    pub seat_count: usize,
    /// One-based round number (`1..=3`).
    pub round_number: usize,
    /// One-based pick number within the current pack (`1..=15`).
    pub pick_number: usize,
    /// Active passing direction (`Left` / `Right`).
    pub pass_direction: PassDirection,
    /// Compact label (`"P1L"`, `"P2R"`, `"P3L"`).
    pub pass_code: String,
    /// Ordered ring nodes around the table.
    pub seats: Vec<PodSeatNode>,
}

/// Human-readable color-signal hint inferred strictly from packs passed to the viewer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColorSignalHint {
    /// Up to two most-open colors signaled by passed packs.
    pub open_colors: Vec<DraftColor>,
    /// Number of Rare/Mythic cards passed to this seat on pick >= 2.
    pub passed_rare_signals: usize,
    /// Number of passed packs observed so far.
    pub packs_observed: usize,
    /// Ready-to-display hint string (e.g., `"Open colors: Blue/White"`).
    pub message: String,
}

impl ColorSignalHint {
    /// Formats a clean Arena-style signal banner from observed open colors.
    #[must_use]
    pub fn from_signals(
        open_colors: Vec<DraftColor>,
        passed_rare_signals: usize,
        packs_observed: usize,
    ) -> Self {
        let message = match open_colors.as_slice() {
            [] => "Signals forming - observe passed packs".to_owned(),
            [first] => format!("Open colors: {}", color_display_name(*first)),
            [first, second, ..] => format!(
                "Open colors: {}/{}",
                color_display_name(*first),
                color_display_name(*second)
            ),
        };
        Self {
            open_colors,
            passed_rare_signals,
            packs_observed,
            message,
        }
    }
}

/// Inspection/preview card data for hover and reserve-selection states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDraftPreview {
    /// Physical card instance UID.
    pub uid: u64,
    /// Printed card name.
    pub name: String,
    /// Color identity mask.
    pub color_mask: ColorMask,
    /// Mana value (CMC).
    pub mana_value: u32,
    /// Printed rarity tier.
    pub rarity: CardRarity,
    /// Full type line.
    pub type_line: String,
    /// Rules text.
    pub oracle_text: String,
    /// Limited evaluation rating (`1..=100`).
    pub power_rating: u16,
    /// Whether this card matches at least one signaled open color.
    pub on_signal: bool,
    /// Whether this card is currently reserved (soft-selected) before locking.
    pub is_reserved: bool,
}

/// Strictly redacted view of an 8-player Booster Draft pod for a single viewing seat.
///
/// While `phase == DraftPhase::WaitingForPicks`, this struct NEVER contains other seats'
/// active pack cards or private drafted pools. `revealed_all_pools` stays `None` until
/// `phase == DraftPhase::Complete`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoosterDraftUiState {
    /// Current draft lifecycle phase.
    pub phase: DraftPhase,
    /// Seat index for which this redacted snapshot was produced.
    pub viewer_seat: usize,
    /// Zero-based round index (`0..packs_per_seat`).
    pub round: usize,
    /// One-based display round number (`1..=packs_per_seat`).
    pub round_display: usize,
    /// Zero-based pick index within the active round (`0..pack_size`).
    pub pick_in_round: usize,
    /// One-based display pick number (`1..=pack_size`).
    pub pick_display: usize,
    /// Active pack passing direction (`Left` / `Right`).
    pub pass_direction: PassDirection,
    /// Compact round-direction code (`"P1L"`, `"P2R"`, `"P3L"`).
    pub pass_code: String,
    /// Countdown timer remaining in seconds.
    pub pick_timer_secs: u32,
    /// Full configured pick timer limit in seconds.
    pub pick_timer_limit_secs: u32,
    /// Whether the pick timer expired on the current step.
    pub pick_timer_timed_out: bool,
    /// Whether the viewing seat has already submitted its pick for the current step.
    pub viewer_has_picked: bool,
    /// Active pack cards visible strictly to the viewing seat (`None` if complete or picked).
    pub active_pack: Option<Vec<DraftCardInstance>>,
    /// Card UID currently hovered by the viewer.
    pub hovered_card_uid: Option<u64>,
    /// Card UID soft-selected / reserved by the viewer before locking.
    pub reserved_card_uid: Option<u64>,
    /// Preview details for the hovered card (falls back to reserved card if none hovered).
    pub hovered_preview: Option<CardDraftPreview>,
    /// Cards already drafted by the viewing seat.
    pub viewer_picks: Vec<DraftCardInstance>,
    /// Color distribution counts of the viewer's drafted pool.
    pub viewer_color_counts: BTreeMap<DraftColor, usize>,
    /// Signal hint inferred strictly from packs passed to the viewer.
    pub color_signal_hint: ColorSignalHint,
    /// Ring visualizer state for all seats around the table.
    pub pod_ring: PodSeatingRingView,
    /// All seats' drafted pools - strictly `None` until the draft reaches `DraftPhase::Complete`.
    pub revealed_all_pools: Option<Vec<Vec<DraftCardInstance>>>,
    /// Most recent card UID auto-picked for the viewer (e.g., on timer timeout).
    pub last_auto_picked_card_uid: Option<u64>,
    /// Card UIDs that wheeled back to the viewing seat.
    pub wheeled_card_uids: Vec<u64>,
    /// Deterministic FNV-1a digest computed over the redacted state payload.
    pub digest: u64,
}
