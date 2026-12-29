//! Collapsible side-rail decklist, exact hypergeometric draw-odds, and public-only
//! opponent seen-cards HUD view-model and deterministic viewport layout engine.
//!
//! Powered directly by [`ef_mtg_bot_ai::probability`] using integer basis-point math
//! (`0..=10_000`, zero floating-point arithmetic, zero `unsafe`, `wasm32`-clean, pure ASCII).

use std::collections::BTreeMap;

use ef_mtg_bot_ai::probability::{
    BPS_SCALE, CardCategory, CategoryOdds, DeckOddsSnapshot, OpponentSeenTracker, PublicZoneSource,
    combine_independent_any_bps, format_bps_percent, next_n_draws_odds_bps,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::hash_digest;

/// Canonical five category bars surfaced in the `MyDeckOdds` side rail.
pub const OVERLAID_CATEGORIES: [CardCategory; 5] = [
    CardCategory::Land,
    CardCategory::Removal,
    CardCategory::Ramp,
    CardCategory::Threat,
    CardCategory::Out,
];

/// Standard 1280x720 (720p) reference viewport.
pub const VIEWPORT_1280X720: ViewportSize = ViewportSize::new(1_280, 720);

/// Standard 1318x768 laptop reference viewport.
pub const VIEWPORT_1318X768: ViewportSize = ViewportSize::new(1_318, 768);

/// Standard 1440x900 (WXGA+) reference viewport.
pub const VIEWPORT_1440X900: ViewportSize = ViewportSize::new(1_440, 900);

/// Cell count for deterministic pure-ASCII category odds bars.
pub const DEFAULT_ASCII_BAR_WIDTH: usize = 10;

const OUTER_MARGIN_PX: u32 = 12;
const GUTTER_PX: u32 = 8;
const PHASE_STRIP_HEIGHT_PX: u32 = 40;
const OPPONENT_RIBBON_HEIGHT_PX: u32 = 64;
const PLAYER_HAND_HEIGHT_PX: u32 = 128;
const COLLAPSED_PILL_HEIGHT_PX: u32 = 36;
const PANEL_HEADER_HEIGHT_PX: u32 = 36;
const PANEL_TAB_BAR_HEIGHT_PX: u32 = 28;
const PANEL_FOOTER_HEIGHT_PX: u32 = 32;
const PANEL_INNER_GAP_PX: u32 = 4;
const PANEL_INNER_PAD_PX: u32 = 8;

/// Active display mode of the collapsible side-rail odds overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OverlayMode {
    /// Compact floating pill showing remaining library, land draw %, and out draw %.
    #[default]
    Collapsed,
    /// Expanded rail showing remaining cards by mana value, category bars, and flood/screw badge.
    MyDeckOdds,
    /// Expanded rail showing strictly public opponent seen cards and remaining interaction odds.
    OpponentSeen,
}

impl OverlayMode {
    /// All overlay modes in cycle order.
    pub const ALL: [Self; 3] = [Self::Collapsed, Self::MyDeckOdds, Self::OpponentSeen];

    /// Pure-ASCII tab/mode label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Collapsed => "Collapsed",
            Self::MyDeckOdds => "My Deck",
            Self::OpponentSeen => "Opponent Seen",
        }
    }

    /// Returns the next display mode in deterministic toggle order.
    #[must_use]
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::Collapsed => Self::MyDeckOdds,
            Self::MyDeckOdds => Self::OpponentSeen,
            Self::OpponentSeen => Self::Collapsed,
        }
    }
}

/// Horizontal edge where the collapsible overlay docks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HudDockSide {
    /// Right viewport rail (Untapped.gg / MTGA Assistant default).
    #[default]
    Right,
    /// Left viewport rail mirror.
    Left,
}

/// Land-draw health classification surfaced as a badge in `MyDeckOdds`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloodScrewRisk {
    /// Library has zero remaining cards.
    Unknown,
    /// Land draw probability is below 20.0%.
    CriticalScrew,
    /// Land draw probability is in `[20.0%, 31.9%]`.
    ScrewRisk,
    /// Land draw probability is in `[32.0%, 45.0%]`.
    Balanced,
    /// Land draw probability is in `[45.1%, 58.0%]`.
    FloodRisk,
    /// Land draw probability is above 58.0%.
    CriticalFlood,
}

impl FloodScrewRisk {
    /// Pure-ASCII badge label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Empty Library",
            Self::CriticalScrew => "Critical Screw",
            Self::ScrewRisk => "Screw Risk",
            Self::Balanced => "Balanced",
            Self::FloodRisk => "Flood Risk",
            Self::CriticalFlood => "Critical Flood",
        }
    }
}

/// Badge summarizing mana-flood / mana-screw risk derived from remaining land density.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FloodScrewRiskBadge {
    /// Classified risk tier.
    pub risk: FloodScrewRisk,
    /// Short pure-ASCII badge label.
    pub label: String,
    /// Exact next-draw land probability in basis points.
    pub land_draw_one_bps: u32,
    /// Formatted percentage string (e.g., `"38.1%"`).
    pub land_draw_one_text: String,
    /// One-line pure-ASCII explanation.
    pub summary: String,
}

/// Remaining library card entry supplied by the deck tracker into the overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayCardInput {
    /// Pure-ASCII card name.
    pub card_name: String,
    /// Printed mana value (`0` for lands and zero-cost spells).
    pub mana_value: u32,
    /// Copies currently remaining in the player's library.
    pub copies_remaining: u32,
    /// Functional categories assigned to this card.
    pub categories: Vec<CardCategory>,
}

impl OverlayCardInput {
    /// Constructs a new remaining-library card entry.
    #[must_use]
    pub fn new(
        card_name: impl Into<String>,
        mana_value: u32,
        copies_remaining: u32,
        categories: Vec<CardCategory>,
    ) -> Self {
        Self {
            card_name: card_name.into(),
            mana_value,
            copies_remaining,
            categories,
        }
    }
}

/// Remaining-library row rendered inside `MyDeckOdds`, sorted by mana value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayDeckCardRow {
    /// Pure-ASCII card name.
    pub card_name: String,
    /// Printed mana value (`0` for lands).
    pub mana_value: u32,
    /// Remaining copies in library.
    pub copies_remaining: u32,
    /// Sorted, deduplicated functional categories.
    pub categories: Vec<CardCategory>,
    /// Exact probability (bps) of drawing at least 1 copy in the next 1 draw.
    pub draw_one_bps: u32,
    /// Formatted next-1-draw percentage.
    pub draw_one_text: String,
    /// Exact probability (bps) of drawing at least 1 copy in the next 2 draws.
    pub draw_two_bps: u32,
    /// Formatted next-2-draw percentage.
    pub draw_two_text: String,
    /// Exact probability (bps) of drawing at least 1 copy in the next 3 draws.
    pub draw_three_bps: u32,
    /// Formatted next-3-draw percentage.
    pub draw_three_text: String,
}

/// Aggregated category odds bar rendered inside `MyDeckOdds`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryOddsBar {
    /// Functional card category.
    pub category: CardCategory,
    /// Pure-ASCII category label (`"Lands"`, `"Removal"`, `"Ramp"`, `"Threats"`, `"Outs"`).
    pub label: String,
    /// Remaining copies in library matching this category.
    pub remaining_count: u32,
    /// Progress bar fill amount in basis points (`0..=10_000`, equal to `draw_one_bps`).
    pub fill_bps: u32,
    /// Exact next-1-draw probability (bps).
    pub draw_one_bps: u32,
    /// Formatted next-1-draw percentage.
    pub draw_one_text: String,
    /// Exact next-2-draw probability (bps).
    pub draw_two_bps: u32,
    /// Formatted next-2-draw percentage.
    pub draw_two_text: String,
    /// Exact next-3-draw probability (bps).
    pub draw_three_bps: u32,
    /// Formatted next-3-draw percentage.
    pub draw_three_text: String,
    /// Deterministic pure-ASCII meter bar (e.g., `"[####......]"`).
    pub bar_ascii: String,
}

/// Compact floating pill view-model rendered when [`OverlayMode::Collapsed`] is active.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollapsedPillView {
    /// Remaining cards in the player's library.
    pub remaining_library: u32,
    /// Exact next-draw land probability (bps).
    pub land_draw_one_bps: u32,
    /// Exact next-draw out probability (bps).
    pub out_draw_one_bps: u32,
    /// Pure-ASCII pill text, e.g., `"Lib: 84 | Land: 38.1% | Out: 14.3%"`.
    pub text: String,
}

/// Expanded `MyDeckOdds` view-model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MyDeckOddsView {
    /// Remaining cards in the player's library.
    pub remaining_library: u32,
    /// Remaining card rows sorted by ascending `(mana_value, card_name)`.
    pub cards_by_mv: Vec<OverlayDeckCardRow>,
    /// Five category bars in [`OVERLAID_CATEGORIES`] order.
    pub category_bars: Vec<CategoryOddsBar>,
    /// Flood/screw risk badge computed from land density.
    pub flood_screw_badge: FloodScrewRiskBadge,
    /// Underlying exact hypergeometric snapshot from `ef-mtg-bot-ai`.
    pub snapshot: DeckOddsSnapshot,
}

/// Strictly public seat state supplied for an opponent in the `OpponentSeen` tab.
///
/// Intentionally carries zero hidden card identities (no hand list, no library contents).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentPublicSeatState {
    /// Opponent seat identifier.
    pub player_id: PlayerId,
    /// Pure-ASCII display label for the seat.
    pub display_name: String,
    /// Publicly visible count of cards in hand.
    pub public_hand_count: u32,
    /// Publicly visible count of untapped mana sources available.
    pub public_open_mana: u32,
}

impl OpponentPublicSeatState {
    /// Constructs a public-only opponent seat descriptor.
    #[must_use]
    pub fn new(
        player_id: PlayerId,
        display_name: impl Into<String>,
        public_hand_count: u32,
        public_open_mana: u32,
    ) -> Self {
        Self {
            player_id,
            display_name: display_name.into(),
            public_hand_count,
            public_open_mana,
        }
    }
}

/// Publicly observed card row for one opponent seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentSeenCardRow {
    /// Pure-ASCII card name.
    pub card_name: String,
    /// Last public zone in which the card was observed.
    pub zone: PublicZoneSource,
    /// Primary functional category.
    pub category: CardCategory,
    /// Distinct public object count observed.
    pub quantity: u32,
}

/// Public-only opponent tracking view-model for a single seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentSeatOddsView {
    /// Opponent seat identifier.
    pub player_id: PlayerId,
    /// Pure-ASCII display label.
    pub display_name: String,
    /// Public card count in hand.
    pub public_hand_count: u32,
    /// Public open mana count.
    pub public_open_mana: u32,
    /// Total distinct public cards seen for this seat.
    pub seen_count: u32,
    /// Publicly seen interaction/removal cards for this seat.
    pub seen_interaction_count: u32,
    /// Prior-adjusted estimate of unseen interaction remaining in deck + hand.
    pub estimated_remaining_interaction: u32,
    /// Estimated unseen card pool size (hand + library).
    pub estimated_unseen_pool: u32,
    /// Exact hypergeometric bps that the hidden hand holds at least one interaction card.
    pub interaction_in_hand_bps: u32,
    /// Formatted `interaction_in_hand_bps` percentage.
    pub interaction_in_hand_text: String,
    /// Mana-adjusted estimate (bps) that the opponent holds *playable* instant interaction.
    pub playable_interaction_bps: u32,
    /// Formatted `playable_interaction_bps` percentage.
    pub playable_interaction_text: String,
    /// Deterministically sorted public seen cards.
    pub seen_cards: Vec<OpponentSeenCardRow>,
}

/// Expanded `OpponentSeen` view-model covering all tracked opponent seats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentSeenView {
    /// Per-opponent public tracking views sorted by ascending `player_id`.
    pub seats: Vec<OpponentSeatOddsView>,
    /// Combined probability (bps) that at least one opponent holds playable interaction.
    pub table_any_playable_interaction_bps: u32,
    /// Formatted `table_any_playable_interaction_bps` percentage.
    pub table_any_playable_interaction_text: String,
}

/// Integer pixel dimensions of a target viewport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ViewportSize {
    /// Viewport width in pixels.
    pub width: u32,
    /// Viewport height in pixels.
    pub height: u32,
}

impl ViewportSize {
    /// Constructs a new viewport dimension pair.
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }
}

/// Exact integer screen-space rectangle anchored at `(x, y)` from top-left `(0, 0)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PixelRect {
    /// Left edge X coordinate in pixels.
    pub x: u32,
    /// Top edge Y coordinate in pixels.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

impl PixelRect {
    /// Constructs a new integer pixel rectangle.
    #[must_use]
    pub const fn new(x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Exclusive right edge (`x + width`).
    #[must_use]
    pub const fn right(&self) -> u32 {
        self.x.saturating_add(self.width)
    }

    /// Exclusive bottom edge (`y + height`).
    #[must_use]
    pub const fn bottom(&self) -> u32 {
        self.y.saturating_add(self.height)
    }

    /// Returns `true` when both dimensions are strictly positive.
    #[must_use]
    pub const fn is_non_empty(&self) -> bool {
        self.width > 0 && self.height > 0
    }

    /// Returns `true` when this rectangle lies entirely within `viewport` without overflow.
    #[must_use]
    pub const fn fits_within(&self, viewport: ViewportSize) -> bool {
        let Some(right) = self.x.checked_add(self.width) else {
            return false;
        };
        let Some(bottom) = self.y.checked_add(self.height) else {
            return false;
        };
        right <= viewport.width && bottom <= viewport.height
    }

    /// Returns `true` when `self` and `other` share strictly positive interior area.
    ///
    /// Touching edges (`self.right() == other.x`) do not count as overlapping.
    #[must_use]
    pub const fn intersects(&self, other: &Self) -> bool {
        if !self.is_non_empty() || !other.is_non_empty() {
            return false;
        }
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

/// Core tabletop HUD regions that must never overlap with the odds overlay rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReservedBoardRegions {
    /// Horizontal top phase/turn strip.
    pub phase_strip: PixelRect,
    /// Opponent seat ribbon row above the battlefield.
    pub opponent_ribbon: PixelRect,
    /// Opposite side rail reserved for the LIFO stack visualizer.
    pub stack_rail: PixelRect,
    /// Primary battlefield playfield.
    pub battlefield: PixelRect,
    /// Local player hand tray along the bottom edge.
    pub player_hand_tray: PixelRect,
}

impl ReservedBoardRegions {
    /// Returns all five reserved regions paired with pure-ASCII names.
    #[must_use]
    pub const fn all_named(&self) -> [(&'static str, PixelRect); 5] {
        [
            ("phase_strip", self.phase_strip),
            ("opponent_ribbon", self.opponent_ribbon),
            ("stack_rail", self.stack_rail),
            ("battlefield", self.battlefield),
            ("player_hand_tray", self.player_hand_tray),
        ]
    }
}

/// Internal panel subdivision rects for the odds overlay container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OddsOverlayPanelRects {
    /// Bounding container rect for the active mode (pill when collapsed, rail when expanded).
    pub outer: PixelRect,
    /// Header / pill bar rect inside `outer`.
    pub header: PixelRect,
    /// Mode switch tab bar rect (only present when expanded).
    pub tab_bar: Option<PixelRect>,
    /// Scrollable content body rect (only present when expanded).
    pub body: Option<PixelRect>,
    /// Footer badge / summary rect (only present when expanded).
    pub footer: Option<PixelRect>,
}

impl OddsOverlayPanelRects {
    /// Verifies every sub-rect lies inside `outer` and no two sub-rects overlap.
    #[must_use]
    pub fn all_sub_rects_disjoint_and_inside(&self) -> bool {
        let mut rects = vec![self.header];
        if let Some(tab) = self.tab_bar {
            rects.push(tab);
        }
        if let Some(body) = self.body {
            rects.push(body);
        }
        if let Some(footer) = self.footer {
            rects.push(footer);
        }

        for r in &rects {
            if !r.is_non_empty() {
                return false;
            }
            if r.x < self.outer.x
                || r.y < self.outer.y
                || r.right() > self.outer.right()
                || r.bottom() > self.outer.bottom()
            {
                return false;
            }
        }

        for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                if rects[i].intersects(&rects[j]) {
                    return false;
                }
            }
        }
        true
    }
}

/// Complete deterministic viewport docking geometry for the odds overlay and core board HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OddsOverlayLayout {
    /// Target viewport pixel dimensions.
    pub viewport: ViewportSize,
    /// Active overlay display mode.
    pub mode: OverlayMode,
    /// Docked horizontal edge.
    pub dock_side: HudDockSide,
    /// Overlay panel and sub-component rects.
    pub panel: OddsOverlayPanelRects,
    /// Non-overlapping core tabletop regions.
    pub reserved: ReservedBoardRegions,
}

impl OddsOverlayLayout {
    /// Returns `true` iff every region fits inside `viewport`, is non-empty, has zero
    /// pairwise overlaps across overlay and board regions, and panel sub-rects are disjoint.
    #[must_use]
    pub fn is_non_overlapping(&self) -> bool {
        if !self.panel.outer.is_non_empty() || !self.panel.outer.fits_within(self.viewport) {
            return false;
        }
        if !self.panel.all_sub_rects_disjoint_and_inside() {
            return false;
        }

        let mut all = Vec::with_capacity(6);
        all.push(self.panel.outer);
        for (_, rect) in self.reserved.all_named() {
            if !rect.is_non_empty() || !rect.fits_within(self.viewport) {
                return false;
            }
            all.push(rect);
        }

        for i in 0..all.len() {
            for j in (i + 1)..all.len() {
                if all[i].intersects(&all[j]) {
                    return false;
                }
            }
        }
        true
    }
}

/// Input bundle for constructing [`OddsOverlayViewModel`].
#[derive(Debug, Clone, Copy)]
pub struct OddsOverlayRequest<'a> {
    /// Active display mode.
    pub mode: OverlayMode,
    /// Docked horizontal viewport edge.
    pub dock_side: HudDockSide,
    /// Target viewport size.
    pub viewport: ViewportSize,
    /// Total cards remaining in the local player's library.
    pub remaining_library: u32,
    /// Remaining card entries in the local player's library.
    pub deck_entries: &'a [OverlayCardInput],
    /// Strictly public opponent seat states.
    pub opponent_seats: &'a [OpponentPublicSeatState],
    /// Strictly public opponent seen-cards tracker from `ef-mtg-bot-ai`.
    pub opponent_tracker: &'a OpponentSeenTracker,
}

/// Combined view-model and layout snapshot for the Untapped-style side-rail odds overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OddsOverlayViewModel {
    /// Active display mode.
    pub mode: OverlayMode,
    /// Docked horizontal edge.
    pub dock_side: HudDockSide,
    /// Compact pill payload used when [`OverlayMode::Collapsed`] is active.
    pub collapsed_pill: CollapsedPillView,
    /// Remaining library odds payload used when [`OverlayMode::MyDeckOdds`] is active.
    pub my_deck_odds: MyDeckOddsView,
    /// Public-only opponent tracker payload used when [`OverlayMode::OpponentSeen`] is active.
    pub opponent_seen: OpponentSeenView,
    /// Deterministic viewport docking layout.
    pub layout: OddsOverlayLayout,
    /// Deterministic FNV-1a 64-bit digest over the active view-model state.
    pub state_digest: u64,
}

impl OddsOverlayViewModel {
    /// Builds a complete deterministic view-model and layout snapshot from `request`.
    #[must_use]
    pub fn build(request: &OddsOverlayRequest<'_>) -> Self {
        let my_deck_odds = build_my_deck_odds_view(request.remaining_library, request.deck_entries);
        let collapsed_pill = build_collapsed_pill(&my_deck_odds.snapshot);
        let opponent_seen =
            build_opponent_seen_view(request.opponent_seats, request.opponent_tracker);
        let layout = compute_odds_overlay_layout(request.viewport, request.mode, request.dock_side);

        let mut vm = Self {
            mode: request.mode,
            dock_side: request.dock_side,
            collapsed_pill,
            my_deck_odds,
            opponent_seen,
            layout,
            state_digest: 0,
        };
        vm.state_digest = compute_overlay_digest(&vm);
        vm
    }

    /// Returns a cloned view-model switched to `mode`, recomputing layout and digest.
    #[must_use]
    pub fn with_mode(&self, mode: OverlayMode) -> Self {
        let mut next = self.clone();
        next.mode = mode;
        next.layout = compute_odds_overlay_layout(self.layout.viewport, mode, self.dock_side);
        next.state_digest = compute_overlay_digest(&next);
        next
    }

    /// Advances to the next mode in [`OverlayMode::cycle_next`] order.
    #[must_use]
    pub fn cycle_mode(&self) -> Self {
        self.with_mode(self.mode.cycle_next())
    }

    /// Returns a cloned view-model redocked to `dock_side`, recomputing layout and digest.
    #[must_use]
    pub fn with_dock_side(&self, dock_side: HudDockSide) -> Self {
        let mut next = self.clone();
        next.dock_side = dock_side;
        next.layout = compute_odds_overlay_layout(self.layout.viewport, self.mode, dock_side);
        next.state_digest = compute_overlay_digest(&next);
        next
    }

    /// Returns a cloned view-model resized for `viewport`, recomputing layout and digest.
    #[must_use]
    pub fn with_viewport(&self, viewport: ViewportSize) -> Self {
        let mut next = self.clone();
        next.layout = compute_odds_overlay_layout(viewport, self.mode, self.dock_side);
        next.state_digest = compute_overlay_digest(&next);
        next
    }

    /// Renders the currently active mode as deterministic pure-ASCII lines.
    #[must_use]
    pub fn render_ascii_lines(&self) -> Vec<String> {
        match self.mode {
            OverlayMode::Collapsed => vec![self.collapsed_pill.text.clone()],
            OverlayMode::MyDeckOdds => {
                let mut lines = vec![
                    format!(
                        "My Deck | Lib: {} | {}",
                        self.my_deck_odds.remaining_library,
                        self.my_deck_odds.flood_screw_badge.label
                    ),
                    self.my_deck_odds.flood_screw_badge.summary.clone(),
                ];
                for bar in &self.my_deck_odds.category_bars {
                    lines.push(format!(
                        "{}: {} {} ({} | 1d:{} 2d:{} 3d:{})",
                        bar.label,
                        bar.bar_ascii,
                        bar.draw_one_text,
                        bar.remaining_count,
                        bar.draw_one_text,
                        bar.draw_two_text,
                        bar.draw_three_text
                    ));
                }
                for row in &self.my_deck_odds.cards_by_mv {
                    lines.push(format!(
                        "MV {} | x{} {} | 1d:{} 2d:{} 3d:{}",
                        row.mana_value,
                        row.copies_remaining,
                        row.card_name,
                        row.draw_one_text,
                        row.draw_two_text,
                        row.draw_three_text
                    ));
                }
                lines
            }
            OverlayMode::OpponentSeen => {
                let mut lines = vec![format!(
                    "Opponent Seen | Table Playable Int: {}",
                    self.opponent_seen.table_any_playable_interaction_text
                )];
                for seat in &self.opponent_seen.seats {
                    lines.push(format!(
                        "Seat {} ({}) | Hand:{} Mana:{} Seen:{} RemInt:{} Hit:{} Playable:{}",
                        seat.player_id,
                        seat.display_name,
                        seat.public_hand_count,
                        seat.public_open_mana,
                        seat.seen_count,
                        seat.estimated_remaining_interaction,
                        seat.interaction_in_hand_text,
                        seat.playable_interaction_text
                    ));
                    for card in &seat.seen_cards {
                        lines.push(format!(
                            "  x{} {} [{} / {}]",
                            card.quantity,
                            card.card_name,
                            public_zone_label(card.zone),
                            card.category.label()
                        ));
                    }
                }
                lines
            }
        }
    }

    /// Returns `true` iff all rendered text strings across all modes are pure ASCII.
    #[must_use]
    pub fn is_pure_ascii(&self) -> bool {
        if !self.collapsed_pill.text.is_ascii()
            || !self.my_deck_odds.flood_screw_badge.label.is_ascii()
            || !self
                .my_deck_odds
                .flood_screw_badge
                .land_draw_one_text
                .is_ascii()
            || !self.my_deck_odds.flood_screw_badge.summary.is_ascii()
            || !self
                .opponent_seen
                .table_any_playable_interaction_text
                .is_ascii()
        {
            return false;
        }
        for bar in &self.my_deck_odds.category_bars {
            if !bar.label.is_ascii()
                || !bar.draw_one_text.is_ascii()
                || !bar.draw_two_text.is_ascii()
                || !bar.draw_three_text.is_ascii()
                || !bar.bar_ascii.is_ascii()
            {
                return false;
            }
        }
        for row in &self.my_deck_odds.cards_by_mv {
            if !row.card_name.is_ascii()
                || !row.draw_one_text.is_ascii()
                || !row.draw_two_text.is_ascii()
                || !row.draw_three_text.is_ascii()
            {
                return false;
            }
        }
        for seat in &self.opponent_seen.seats {
            if !seat.display_name.is_ascii()
                || !seat.interaction_in_hand_text.is_ascii()
                || !seat.playable_interaction_text.is_ascii()
            {
                return false;
            }
            if seat.seen_cards.iter().any(|c| !c.card_name.is_ascii()) {
                return false;
            }
        }
        for mode in OverlayMode::ALL {
            if self
                .with_mode(mode)
                .render_ascii_lines()
                .iter()
                .any(|line| !line.is_ascii())
            {
                return false;
            }
        }
        true
    }
}

/// Builds the compact floating pill view-model from a [`DeckOddsSnapshot`].
#[must_use]
pub fn build_collapsed_pill(snapshot: &DeckOddsSnapshot) -> CollapsedPillView {
    let land_draw_one_bps = snapshot
        .category_odds(CardCategory::Land)
        .map_or(0, |c| c.draw_one_bps);
    let out_draw_one_bps = snapshot.outs_odds_bps(1);
    let text = format!(
        "Lib: {} | Land: {} | Out: {}",
        snapshot.remaining_library,
        format_bps_percent(land_draw_one_bps),
        format_bps_percent(out_draw_one_bps)
    );
    CollapsedPillView {
        remaining_library: snapshot.remaining_library,
        land_draw_one_bps,
        out_draw_one_bps,
        text,
    }
}

/// Classifies mana-flood / mana-screw risk from remaining library size and land category odds.
#[must_use]
pub fn classify_flood_screw_risk(
    remaining_library: u32,
    land_odds: &CategoryOdds,
) -> FloodScrewRiskBadge {
    let land_draw_one_bps = land_odds.draw_one_bps;
    let land_draw_one_text = format_bps_percent(land_draw_one_bps);

    let (risk, summary) = if remaining_library == 0 {
        (
            FloodScrewRisk::Unknown,
            "No cards remaining in library".to_owned(),
        )
    } else if land_draw_one_bps < 2_000 {
        (
            FloodScrewRisk::CriticalScrew,
            format!("Land density low ({land_draw_one_text}); severe screw risk"),
        )
    } else if land_draw_one_bps < 3_200 {
        (
            FloodScrewRisk::ScrewRisk,
            format!("Land density below ideal ({land_draw_one_text}); screw risk"),
        )
    } else if land_draw_one_bps <= 4_500 {
        (
            FloodScrewRisk::Balanced,
            format!("Land density healthy ({land_draw_one_text})"),
        )
    } else if land_draw_one_bps <= 5_800 {
        (
            FloodScrewRisk::FloodRisk,
            format!("Land density elevated ({land_draw_one_text}); flood risk"),
        )
    } else {
        (
            FloodScrewRisk::CriticalFlood,
            format!("Land density high ({land_draw_one_text}); severe flood risk"),
        )
    };

    FloodScrewRiskBadge {
        risk,
        label: risk.label().to_owned(),
        land_draw_one_bps,
        land_draw_one_text,
        summary,
    }
}

/// Builds the expanded `MyDeckOdds` view-model backed by [`DeckOddsSnapshot`].
#[must_use]
pub fn build_my_deck_odds_view(
    remaining_library: u32,
    entries: &[OverlayCardInput],
) -> MyDeckOddsView {
    // Merge duplicate card names deterministically so snapshot rows and MV rows match 1:1.
    let mut merged: BTreeMap<String, (u32, u32, Vec<CardCategory>)> = BTreeMap::new();
    for entry in entries {
        merged
            .entry(entry.card_name.clone())
            .and_modify(|(mv, copies, cats)| {
                *mv = (*mv).min(entry.mana_value);
                *copies = copies.saturating_add(entry.copies_remaining);
                cats.extend_from_slice(&entry.categories);
                cats.sort();
                cats.dedup();
            })
            .or_insert_with(|| {
                let mut cats = entry.categories.clone();
                cats.sort();
                cats.dedup();
                (entry.mana_value, entry.copies_remaining, cats)
            });
    }

    let snapshot_inputs: Vec<(String, u32, Vec<CardCategory>)> = merged
        .iter()
        .map(|(name, (_, copies, cats))| (name.clone(), *copies, cats.clone()))
        .collect();
    let snapshot = DeckOddsSnapshot::from_remaining(remaining_library, snapshot_inputs);

    let mut mv_by_name: BTreeMap<&str, u32> = BTreeMap::new();
    for (name, (mv, _, _)) in &merged {
        mv_by_name.insert(name.as_str(), *mv);
    }

    let mut cards_by_mv: Vec<OverlayDeckCardRow> = snapshot
        .cards
        .iter()
        .map(|entry| {
            let mana_value = mv_by_name
                .get(entry.card_name.as_str())
                .copied()
                .unwrap_or(0);
            let draw_two_bps =
                next_n_draws_odds_bps(snapshot.remaining_library, entry.copies_remaining, 2);
            OverlayDeckCardRow {
                card_name: entry.card_name.clone(),
                mana_value,
                copies_remaining: entry.copies_remaining,
                categories: entry.categories.clone(),
                draw_one_bps: entry.draw_one_bps,
                draw_one_text: format_bps_percent(entry.draw_one_bps),
                draw_two_bps,
                draw_two_text: format_bps_percent(draw_two_bps),
                draw_three_bps: entry.next_three_bps,
                draw_three_text: format_bps_percent(entry.next_three_bps),
            }
        })
        .collect();

    cards_by_mv.sort_by(|left, right| {
        left.mana_value
            .cmp(&right.mana_value)
            .then_with(|| left.card_name.cmp(&right.card_name))
    });

    let category_bars: Vec<CategoryOddsBar> = OVERLAID_CATEGORIES
        .iter()
        .map(|&cat| {
            let fallback = CategoryOdds {
                category: cat,
                remaining_count: 0,
                draw_one_bps: 0,
                next_three_bps: 0,
                next_five_bps: 0,
            };
            let cat_odds = snapshot.category_odds(cat).unwrap_or(&fallback);
            let draw_two_bps =
                next_n_draws_odds_bps(snapshot.remaining_library, cat_odds.remaining_count, 2);
            CategoryOddsBar {
                category: cat,
                label: cat.label().to_owned(),
                remaining_count: cat_odds.remaining_count,
                fill_bps: cat_odds.draw_one_bps,
                draw_one_bps: cat_odds.draw_one_bps,
                draw_one_text: format_bps_percent(cat_odds.draw_one_bps),
                draw_two_bps,
                draw_two_text: format_bps_percent(draw_two_bps),
                draw_three_bps: cat_odds.next_three_bps,
                draw_three_text: format_bps_percent(cat_odds.next_three_bps),
                bar_ascii: render_ascii_bar(cat_odds.draw_one_bps, DEFAULT_ASCII_BAR_WIDTH),
            }
        })
        .collect();

    let default_land_odds = CategoryOdds {
        category: CardCategory::Land,
        remaining_count: 0,
        draw_one_bps: 0,
        next_three_bps: 0,
        next_five_bps: 0,
    };
    let land_odds = snapshot
        .category_odds(CardCategory::Land)
        .unwrap_or(&default_land_odds);
    let flood_screw_badge = classify_flood_screw_risk(snapshot.remaining_library, land_odds);

    MyDeckOddsView {
        remaining_library: snapshot.remaining_library,
        cards_by_mv,
        category_bars,
        flood_screw_badge,
        snapshot,
    }
}

/// Builds the strictly public `OpponentSeen` view-model from seat counts and [`OpponentSeenTracker`].
#[must_use]
pub fn build_opponent_seen_view(
    seats: &[OpponentPublicSeatState],
    tracker: &OpponentSeenTracker,
) -> OpponentSeenView {
    let mut sorted_seats: Vec<&OpponentPublicSeatState> = seats.iter().collect();
    sorted_seats.sort_by_key(|seat| seat.player_id);

    let mut seat_views = Vec::with_capacity(sorted_seats.len());
    let mut playable_probs = Vec::with_capacity(sorted_seats.len());

    for seat in sorted_seats {
        let seen_count = tracker.seen_count(seat.player_id);
        let seen_interaction_count = tracker.seen_interaction_count(seat.player_id);
        let estimated_remaining_interaction =
            tracker.estimated_remaining_interaction(seat.player_id);
        let estimated_unseen_pool =
            tracker.estimated_unseen_pool(seat.player_id, seat.public_hand_count);
        let interaction_in_hand_bps =
            tracker.interaction_in_hand_bps(seat.player_id, seat.public_hand_count);
        let playable_interaction_bps = tracker.probability_holds_playable_interaction_bps(
            seat.player_id,
            seat.public_hand_count,
            seat.public_open_mana,
        );
        playable_probs.push(playable_interaction_bps);

        let seen_cards: Vec<OpponentSeenCardRow> = tracker
            .seen_cards(seat.player_id)
            .into_iter()
            .map(|rec| OpponentSeenCardRow {
                card_name: rec.card_name,
                zone: rec.zone,
                category: rec.category,
                quantity: rec.quantity,
            })
            .collect();

        seat_views.push(OpponentSeatOddsView {
            player_id: seat.player_id,
            display_name: seat.display_name.clone(),
            public_hand_count: seat.public_hand_count,
            public_open_mana: seat.public_open_mana,
            seen_count,
            seen_interaction_count,
            estimated_remaining_interaction,
            estimated_unseen_pool,
            interaction_in_hand_bps,
            interaction_in_hand_text: format_bps_percent(interaction_in_hand_bps),
            playable_interaction_bps,
            playable_interaction_text: format_bps_percent(playable_interaction_bps),
            seen_cards,
        });
    }

    let table_any_playable_interaction_bps = combine_independent_any_bps(&playable_probs);
    OpponentSeenView {
        seats: seat_views,
        table_any_playable_interaction_bps,
        table_any_playable_interaction_text: format_bps_percent(table_any_playable_interaction_bps),
    }
}

/// Computes deterministic non-overlapping docking rects for `viewport`, `mode`, and `dock_side`.
#[must_use]
pub fn compute_odds_overlay_layout(
    viewport: ViewportSize,
    mode: OverlayMode,
    dock_side: HudDockSide,
) -> OddsOverlayLayout {
    let margin = OUTER_MARGIN_PX;
    let gutter = GUTTER_PX;

    let rail_width = if viewport.width >= 1_400 {
        300
    } else if viewport.width >= 1_300 {
        276
    } else {
        264.min(viewport.width / 4)
    };

    let stack_width = if viewport.width >= 1_400 {
        200
    } else if viewport.width >= 1_300 {
        192
    } else {
        188.min(viewport.width / 5)
    };

    let phase_strip = PixelRect::new(
        margin,
        margin,
        viewport.width.saturating_sub(margin.saturating_mul(2)),
        PHASE_STRIP_HEIGHT_PX,
    );

    let content_y = phase_strip.bottom().saturating_add(gutter);
    let content_height = viewport
        .height
        .saturating_sub(content_y.saturating_add(margin));

    let (overlay_x, play_x) = match dock_side {
        HudDockSide::Right => (
            viewport
                .width
                .saturating_sub(margin.saturating_add(rail_width)),
            margin,
        ),
        HudDockSide::Left => (
            margin,
            margin.saturating_add(rail_width).saturating_add(gutter),
        ),
    };

    let play_width = viewport
        .width
        .saturating_sub(margin.saturating_mul(2))
        .saturating_sub(rail_width)
        .saturating_sub(gutter);

    let opponent_ribbon = PixelRect::new(play_x, content_y, play_width, OPPONENT_RIBBON_HEIGHT_PX);

    let hand_y = viewport
        .height
        .saturating_sub(margin.saturating_add(PLAYER_HAND_HEIGHT_PX));
    let player_hand_tray = PixelRect::new(play_x, hand_y, play_width, PLAYER_HAND_HEIGHT_PX);

    let mid_y = opponent_ribbon.bottom().saturating_add(gutter);
    let mid_height = hand_y.saturating_sub(mid_y.saturating_add(gutter));
    let battlefield_width = play_width.saturating_sub(stack_width.saturating_add(gutter));

    let (stack_x, battlefield_x) = match dock_side {
        HudDockSide::Right => (
            play_x,
            play_x.saturating_add(stack_width).saturating_add(gutter),
        ),
        HudDockSide::Left => (
            play_x
                .saturating_add(battlefield_width)
                .saturating_add(gutter),
            play_x,
        ),
    };

    let stack_rail = PixelRect::new(stack_x, mid_y, stack_width, mid_height);
    let battlefield = PixelRect::new(battlefield_x, mid_y, battlefield_width, mid_height);

    let panel = match mode {
        OverlayMode::Collapsed => {
            let outer = PixelRect::new(
                overlay_x,
                content_y,
                rail_width,
                COLLAPSED_PILL_HEIGHT_PX.min(content_height),
            );
            let header = inset_rect(outer, 4);
            OddsOverlayPanelRects {
                outer,
                header,
                tab_bar: None,
                body: None,
                footer: None,
            }
        }
        OverlayMode::MyDeckOdds | OverlayMode::OpponentSeen => {
            let outer = PixelRect::new(overlay_x, content_y, rail_width, content_height);
            let inner_x = outer.x.saturating_add(PANEL_INNER_PAD_PX);
            let inner_w = outer
                .width
                .saturating_sub(PANEL_INNER_PAD_PX.saturating_mul(2));

            let header = PixelRect::new(
                inner_x,
                outer.y.saturating_add(PANEL_INNER_PAD_PX),
                inner_w,
                PANEL_HEADER_HEIGHT_PX,
            );
            let tab_bar = PixelRect::new(
                inner_x,
                header.bottom().saturating_add(PANEL_INNER_GAP_PX),
                inner_w,
                PANEL_TAB_BAR_HEIGHT_PX,
            );
            let footer_y = outer
                .bottom()
                .saturating_sub(PANEL_INNER_PAD_PX.saturating_add(PANEL_FOOTER_HEIGHT_PX));
            let footer = PixelRect::new(inner_x, footer_y, inner_w, PANEL_FOOTER_HEIGHT_PX);
            let body_y = tab_bar.bottom().saturating_add(PANEL_INNER_GAP_PX);
            let body_h = footer_y.saturating_sub(body_y.saturating_add(PANEL_INNER_GAP_PX));
            let body = PixelRect::new(inner_x, body_y, inner_w, body_h);

            OddsOverlayPanelRects {
                outer,
                header,
                tab_bar: Some(tab_bar),
                body: Some(body),
                footer: Some(footer),
            }
        }
    };

    OddsOverlayLayout {
        viewport,
        mode,
        dock_side,
        panel,
        reserved: ReservedBoardRegions {
            phase_strip,
            opponent_ribbon,
            stack_rail,
            battlefield,
            player_hand_tray,
        },
    }
}

fn inset_rect(rect: PixelRect, pad: u32) -> PixelRect {
    PixelRect::new(
        rect.x.saturating_add(pad),
        rect.y.saturating_add(pad),
        rect.width.saturating_sub(pad.saturating_mul(2)),
        rect.height.saturating_sub(pad.saturating_mul(2)),
    )
}

fn render_ascii_bar(fill_bps: u32, width: usize) -> String {
    let clamped = u64::from(fill_bps.min(BPS_SCALE));
    let w = width as u64;
    let filled =
        (clamped.saturating_mul(w).saturating_add(5_000) / u64::from(BPS_SCALE)).min(w) as usize;
    let mut out = String::with_capacity(width + 2);
    out.push('[');
    for idx in 0..width {
        if idx < filled {
            out.push('#');
        } else {
            out.push('.');
        }
    }
    out.push(']');
    out
}

const fn public_zone_label(zone: PublicZoneSource) -> &'static str {
    match zone {
        PublicZoneSource::Battlefield => "Battlefield",
        PublicZoneSource::Graveyard => "Graveyard",
        PublicZoneSource::Exile => "Exile",
        PublicZoneSource::CommandZone => "Command Zone",
        PublicZoneSource::Stack => "Stack",
        PublicZoneSource::Revealed => "Revealed",
    }
}

fn compute_overlay_digest(vm: &OddsOverlayViewModel) -> u64 {
    let mut parts = vec![
        vm.mode.label().to_owned(),
        format!("{:?}", vm.dock_side),
        format!("{}x{}", vm.layout.viewport.width, vm.layout.viewport.height),
        vm.collapsed_pill.text.clone(),
        vm.my_deck_odds.flood_screw_badge.label.clone(),
        vm.opponent_seen.table_any_playable_interaction_text.clone(),
    ];
    for bar in &vm.my_deck_odds.category_bars {
        parts.push(format!(
            "bar:{}:{}:{}:{}",
            bar.label, bar.remaining_count, bar.draw_one_bps, bar.draw_two_bps
        ));
    }
    for row in &vm.my_deck_odds.cards_by_mv {
        parts.push(format!(
            "card:{}:{}:{}:{}",
            row.mana_value, row.card_name, row.copies_remaining, row.draw_one_bps
        ));
    }
    for seat in &vm.opponent_seen.seats {
        parts.push(format!(
            "opp:{}:{}:{}:{}:{}",
            seat.player_id,
            seat.seen_count,
            seat.estimated_remaining_interaction,
            seat.interaction_in_hand_bps,
            seat.playable_interaction_bps
        ));
    }
    hash_digest(&parts)
}

#[cfg(test)]
mod tests {
    use ef_mtg_rules::ObjectId;

    use super::*;

    fn sample_deck_84() -> Vec<OverlayCardInput> {
        vec![
            OverlayCardInput::new("Island", 0, 16, vec![CardCategory::Land]),
            OverlayCardInput::new("Plains", 0, 16, vec![CardCategory::Land]),
            OverlayCardInput::new(
                "Swords to Plowshares",
                1,
                3,
                vec![CardCategory::Removal, CardCategory::Out],
            ),
            OverlayCardInput::new("Sol Ring", 1, 1, vec![CardCategory::Ramp]),
            OverlayCardInput::new("Arcane Signet", 2, 8, vec![CardCategory::Ramp]),
            OverlayCardInput::new(
                "Counterspell",
                2,
                4,
                vec![CardCategory::Interaction, CardCategory::Out],
            ),
            OverlayCardInput::new(
                "Wrath of God",
                4,
                5,
                vec![CardCategory::Removal, CardCategory::Out],
            ),
            OverlayCardInput::new("Baneslayer Angel", 5, 10, vec![CardCategory::Threat]),
            OverlayCardInput::new("Filler Creature", 3, 21, Vec::new()),
        ]
    }

    fn sample_tracker() -> OpponentSeenTracker {
        let mut tracker = OpponentSeenTracker::new();
        tracker.set_deck_prior(PlayerId(2), 99, 12);
        tracker.record_public_object(
            PlayerId(2),
            ObjectId(101),
            "Counterspell",
            PublicZoneSource::Stack,
            CardCategory::Interaction,
        );
        // Same ObjectId moving Stack -> Graveyard must not double-count.
        tracker.record_public_object(
            PlayerId(2),
            ObjectId(101),
            "Counterspell",
            PublicZoneSource::Graveyard,
            CardCategory::Interaction,
        );
        tracker.record_public_object(
            PlayerId(2),
            ObjectId(102),
            "Island",
            PublicZoneSource::Battlefield,
            CardCategory::Land,
        );
        tracker.record_public_card(
            PlayerId(3),
            "Beast Within",
            PublicZoneSource::Graveyard,
            CardCategory::Removal,
        );
        tracker
    }

    fn sample_seats() -> Vec<OpponentPublicSeatState> {
        vec![
            OpponentPublicSeatState::new(PlayerId(3), "SeatThree", 4, 2),
            OpponentPublicSeatState::new(PlayerId(2), "SeatTwo", 5, 3),
        ]
    }

    #[test]
    fn collapsed_mode_formats_exact_bps_pill_text() {
        let deck = sample_deck_84();
        let tracker = sample_tracker();
        let seats = sample_seats();
        let vm = OddsOverlayViewModel::build(&OddsOverlayRequest {
            mode: OverlayMode::Collapsed,
            dock_side: HudDockSide::Right,
            viewport: VIEWPORT_1280X720,
            remaining_library: 84,
            deck_entries: &deck,
            opponent_seats: &seats,
            opponent_tracker: &tracker,
        });

        assert_eq!(vm.collapsed_pill.remaining_library, 84);
        assert_eq!(vm.collapsed_pill.land_draw_one_bps, 3_810);
        assert_eq!(vm.collapsed_pill.out_draw_one_bps, 1_429);
        assert_eq!(vm.collapsed_pill.text, "Lib: 84 | Land: 38.1% | Out: 14.3%");
        assert_eq!(
            vm.render_ascii_lines(),
            vec![vm.collapsed_pill.text.clone()]
        );
        assert!(vm.layout.panel.tab_bar.is_none());
        assert!(vm.layout.panel.body.is_none());
        assert!(vm.layout.panel.footer.is_none());
        assert!(vm.is_pure_ascii());
    }

    #[test]
    fn my_deck_odds_mode_sorts_by_mv_and_populates_all_five_category_bars() {
        let deck = sample_deck_84();
        let tracker = sample_tracker();
        let seats = sample_seats();
        let vm = OddsOverlayViewModel::build(&OddsOverlayRequest {
            mode: OverlayMode::MyDeckOdds,
            dock_side: HudDockSide::Right,
            viewport: VIEWPORT_1440X900,
            remaining_library: 84,
            deck_entries: &deck,
            opponent_seats: &seats,
            opponent_tracker: &tracker,
        });

        // Cards strictly sorted by ascending (mana_value, card_name).
        let keys: Vec<(u32, &str)> = vm
            .my_deck_odds
            .cards_by_mv
            .iter()
            .map(|r| (r.mana_value, r.card_name.as_str()))
            .collect();
        let mut expected = keys.clone();
        expected.sort();
        assert_eq!(keys, expected);
        assert_eq!(keys[0], (0, "Island"));
        assert_eq!(keys[1], (0, "Plains"));
        assert_eq!(keys[2], (1, "Sol Ring"));
        assert_eq!(keys[3], (1, "Swords to Plowshares"));

        // Exact 1/2/3-draw bps check for Wrath of God (5 copies in 84).
        let wrath = vm
            .my_deck_odds
            .cards_by_mv
            .iter()
            .find(|r| r.card_name == "Wrath of God")
            .expect("wrath present");
        assert_eq!(wrath.draw_one_bps, next_n_draws_odds_bps(84, 5, 1));
        assert_eq!(wrath.draw_two_bps, next_n_draws_odds_bps(84, 5, 2));
        assert_eq!(wrath.draw_three_bps, next_n_draws_odds_bps(84, 5, 3));
        assert_eq!(wrath.draw_one_text, format_bps_percent(wrath.draw_one_bps));
        assert_eq!(wrath.draw_two_text, format_bps_percent(wrath.draw_two_bps));
        assert_eq!(
            wrath.draw_three_text,
            format_bps_percent(wrath.draw_three_bps)
        );
        assert!(wrath.draw_one_bps <= wrath.draw_two_bps);
        assert!(wrath.draw_two_bps <= wrath.draw_three_bps);

        // Five category bars in canonical order: Lands, Removal, Ramp, Threats, Outs.
        let labels: Vec<&str> = vm
            .my_deck_odds
            .category_bars
            .iter()
            .map(|b| b.label.as_str())
            .collect();
        assert_eq!(labels, vec!["Lands", "Removal", "Ramp", "Threats", "Outs"]);

        let land_bar = &vm.my_deck_odds.category_bars[0];
        assert_eq!(land_bar.remaining_count, 32);
        assert_eq!(land_bar.fill_bps, 3_810);
        assert_eq!(land_bar.draw_one_text, "38.1%");
        assert_eq!(land_bar.bar_ascii, "[####......]");

        assert_eq!(
            vm.my_deck_odds.flood_screw_badge.risk,
            FloodScrewRisk::Balanced
        );
        assert!(vm.is_pure_ascii());
    }

    #[test]
    fn opponent_seen_mode_enforces_public_only_tracking_and_deduplicates_zones() {
        let deck = sample_deck_84();
        let tracker = sample_tracker();
        let seats = sample_seats();
        let vm = OddsOverlayViewModel::build(&OddsOverlayRequest {
            mode: OverlayMode::OpponentSeen,
            dock_side: HudDockSide::Right,
            viewport: VIEWPORT_1318X768,
            remaining_library: 84,
            deck_entries: &deck,
            opponent_seats: &seats,
            opponent_tracker: &tracker,
        });

        // Sorted deterministically by player_id despite reversed input order.
        let ids: Vec<PlayerId> = vm.opponent_seen.seats.iter().map(|s| s.player_id).collect();
        assert_eq!(ids, vec![PlayerId(2), PlayerId(3)]);

        let seat2 = &vm.opponent_seen.seats[0];
        assert_eq!(seat2.seen_count, 2);
        assert_eq!(seat2.seen_interaction_count, 1);
        assert_eq!(seat2.estimated_remaining_interaction, 11);
        assert_eq!(seat2.estimated_unseen_pool, 97);
        assert_eq!(
            seat2.interaction_in_hand_bps,
            tracker.interaction_in_hand_bps(PlayerId(2), 5)
        );
        assert_eq!(
            seat2.playable_interaction_bps,
            tracker.probability_holds_playable_interaction_bps(PlayerId(2), 5, 3)
        );
        assert_eq!(
            seat2.seen_cards.len(),
            2,
            "zone transition Stack->Graveyard must not duplicate Counterspell"
        );
        assert_eq!(
            seat2.seen_cards[0].zone,
            PublicZoneSource::Graveyard,
            "latest public zone retained"
        );

        let seat3 = &vm.opponent_seen.seats[1];
        assert_eq!(seat3.seen_count, 1);
        assert_eq!(seat3.seen_interaction_count, 1);
        assert_eq!(
            seat3.playable_interaction_bps,
            tracker.probability_holds_playable_interaction_bps(PlayerId(3), 4, 2)
        );

        let expected_table = combine_independent_any_bps(&[
            seat2.playable_interaction_bps,
            seat3.playable_interaction_bps,
        ]);
        assert_eq!(
            vm.opponent_seen.table_any_playable_interaction_bps,
            expected_table
        );
        assert_eq!(
            vm.opponent_seen.table_any_playable_interaction_text,
            format_bps_percent(expected_table)
        );

        let rendered = vm.render_ascii_lines().join("\n");
        assert!(rendered.contains("Counterspell"));
        assert!(rendered.contains("Beast Within"));
        assert!(!rendered.contains("Hand card"));
        assert!(vm.is_pure_ascii());
    }

    #[test]
    fn layout_rects_are_strictly_non_overlapping_across_target_viewports() {
        let viewports = [VIEWPORT_1280X720, VIEWPORT_1318X768, VIEWPORT_1440X900];
        let dock_sides = [HudDockSide::Right, HudDockSide::Left];

        for viewport in viewports {
            for mode in OverlayMode::ALL {
                for dock_side in dock_sides {
                    let layout = compute_odds_overlay_layout(viewport, mode, dock_side);
                    assert!(
                        layout.is_non_overlapping(),
                        "overlap or bounds violation for {viewport:?} {mode:?} {dock_side:?}: {layout:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn flood_screw_risk_thresholds_and_empty_library() {
        let make_odds = |remaining_lib: u32, lands: u32| CategoryOdds {
            category: CardCategory::Land,
            remaining_count: lands,
            draw_one_bps: next_n_draws_odds_bps(remaining_lib, lands, 1),
            next_three_bps: next_n_draws_odds_bps(remaining_lib, lands, 3),
            next_five_bps: next_n_draws_odds_bps(remaining_lib, lands, 5),
        };

        assert_eq!(
            classify_flood_screw_risk(0, &make_odds(0, 0)).risk,
            FloodScrewRisk::Unknown
        );
        assert_eq!(
            classify_flood_screw_risk(50, &make_odds(50, 5)).risk,
            FloodScrewRisk::CriticalScrew
        );
        assert_eq!(
            classify_flood_screw_risk(50, &make_odds(50, 12)).risk,
            FloodScrewRisk::ScrewRisk
        );
        assert_eq!(
            classify_flood_screw_risk(50, &make_odds(50, 19)).risk,
            FloodScrewRisk::Balanced
        );
        assert_eq!(
            classify_flood_screw_risk(50, &make_odds(50, 26)).risk,
            FloodScrewRisk::FloodRisk
        );
        assert_eq!(
            classify_flood_screw_risk(50, &make_odds(50, 35)).risk,
            FloodScrewRisk::CriticalFlood
        );
    }

    #[test]
    fn mode_cycling_and_digest_determinism() {
        let deck = sample_deck_84();
        let tracker = sample_tracker();
        let seats = sample_seats();
        let req = OddsOverlayRequest {
            mode: OverlayMode::Collapsed,
            dock_side: HudDockSide::Right,
            viewport: VIEWPORT_1280X720,
            remaining_library: 84,
            deck_entries: &deck,
            opponent_seats: &seats,
            opponent_tracker: &tracker,
        };
        let a = OddsOverlayViewModel::build(&req);
        let b = OddsOverlayViewModel::build(&req);
        assert_eq!(a, b);
        assert_eq!(a.state_digest, b.state_digest);

        let m1 = a.cycle_mode();
        assert_eq!(m1.mode, OverlayMode::MyDeckOdds);
        assert_ne!(m1.state_digest, a.state_digest);

        let m2 = m1.cycle_mode();
        assert_eq!(m2.mode, OverlayMode::OpponentSeen);
        assert_ne!(m2.state_digest, m1.state_digest);

        let m3 = m2.cycle_mode();
        assert_eq!(m3.mode, OverlayMode::Collapsed);
        assert_eq!(m3.state_digest, a.state_digest);

        let left = a.with_dock_side(HudDockSide::Left);
        assert_ne!(left.state_digest, a.state_digest);
        assert!(left.layout.is_non_overlapping());
    }

    #[test]
    fn duplicate_card_inputs_merge_consistently_with_snapshot() {
        let entries = vec![
            OverlayCardInput::new("Forest", 0, 10, vec![CardCategory::Land]),
            OverlayCardInput::new("Forest", 0, 8, vec![CardCategory::Land, CardCategory::Ramp]),
            OverlayCardInput::new("Cultivate", 3, 2, vec![CardCategory::Ramp]),
        ];
        let view = build_my_deck_odds_view(40, &entries);
        assert_eq!(view.cards_by_mv.len(), 2);
        let forest = &view.cards_by_mv[0];
        assert_eq!(forest.card_name, "Forest");
        assert_eq!(forest.copies_remaining, 18);
        assert_eq!(forest.draw_one_bps, next_n_draws_odds_bps(40, 18, 1));
        assert_eq!(forest.draw_one_text, "45.0%");
        assert_eq!(
            view.snapshot
                .category_odds(CardCategory::Land)
                .unwrap()
                .remaining_count,
            18
        );
        assert_eq!(
            view.snapshot
                .category_odds(CardCategory::Ramp)
                .unwrap()
                .remaining_count,
            20
        );
    }

    #[test]
    fn ascii_bar_clamps_and_rounds_deterministically() {
        assert_eq!(render_ascii_bar(0, 10), "[..........]");
        assert_eq!(render_ascii_bar(5_000, 10), "[#####.....]");
        assert_eq!(render_ascii_bar(10_000, 10), "[##########]");
        assert_eq!(render_ascii_bar(15_000, 10), "[##########]");
    }
}
