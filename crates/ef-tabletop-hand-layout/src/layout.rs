//! Dynamic arc hand-fan layout, hover lift with neighbor separation,
//! and legal-play neon aura classification using deterministic integer math.

use serde::{Deserialize, Serialize};

use crate::digest::json_digest;
use crate::error::HandLayoutError;
use crate::mana::{AutoTapPreview, ManaCost, ManaSource, preview_auto_tap};

/// Inclusive minimum viewport coordinate in basis points.
pub const VIEWPORT_MIN_BPS: i32 = 0;
/// Inclusive maximum viewport coordinate in basis points.
pub const VIEWPORT_MAX_BPS: i32 = 10_000;
/// Maximum hand card count supported cleanly by the arc layout engine.
pub const MAX_HAND_CARDS: usize = 25;
/// Hover scale in basis points (1.28x).
pub const HOVER_SCALE_BPS: u16 = 12_800;
/// Default resting card scale in basis points (1.00x).
pub const BASE_SCALE_BPS: u16 = 10_000;
/// Command zone anchor scale in basis points (1.04x).
pub const COMMAND_ZONE_SCALE_BPS: u16 = 10_400;

/// Integer viewport point in basis points (`0..=10000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ViewportPoint {
    pub x_bps: i32,
    pub y_bps: i32,
}

impl ViewportPoint {
    /// Creates a point and verifies it lies inside the `[0, 10000]` viewport bounds.
    pub fn try_new(x_bps: i32, y_bps: i32) -> Result<Self, HandLayoutError> {
        if !(VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&x_bps)
            || !(VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&y_bps)
        {
            return Err(HandLayoutError::CoordinateOutOfBounds { x_bps, y_bps });
        }
        Ok(Self { x_bps, y_bps })
    }

    /// Creates a point clamped to `[0, 10000]`.
    #[must_use]
    pub fn clamped(x_bps: i32, y_bps: i32) -> Self {
        Self {
            x_bps: x_bps.clamp(VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS),
            y_bps: y_bps.clamp(VIEWPORT_MIN_BPS, VIEWPORT_MAX_BPS),
        }
    }
}

/// Primary card type category for hand-fan layout and drag action dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CardKind {
    Land,
    Creature,
    Sorcery,
    Instant,
    Artifact,
    Enchantment,
    Planeswalker,
    Battle,
}

/// Whether the card lives in the player's hand or the Command Zone anchor slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HandOrCommandZone {
    #[default]
    Hand,
    CommandZone,
}

/// Timing window required to play or cast a card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastTiming {
    LandDrop,
    SorcerySpeed,
    InstantSpeed,
}

/// Targeting requirement status for legality and drag-arrow transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TargetingRequirement {
    #[default]
    None,
    RequiresTarget {
        has_legal_targets: bool,
    },
}

/// Special commander status tracking prior cast count for tax calculation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CardRole {
    #[default]
    Regular,
    Commander {
        previous_casts: u8,
    },
}

impl CardRole {
    /// Returns the number of prior casts for commander tax purposes.
    #[must_use]
    pub const fn commander_casts(self) -> u8 {
        match self {
            Self::Regular => 0,
            Self::Commander { previous_casts } => previous_casts,
        }
    }

    /// Returns true if this card is a commander.
    #[must_use]
    pub const fn is_commander(self) -> bool {
        matches!(self, Self::Commander { .. })
    }
}

/// Player turn / priority window context used for playability glow classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimingWindow {
    SorceryMainEmptyStack,
    InstantPriority,
    Locked,
}

/// Reason code explaining why a card cannot currently be played (fed into mechanic explainer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnplayableReason {
    NoPriority,
    WrongTiming,
    LandDropAlreadyUsed,
    NotEnoughMana,
    CommanderTaxTooHigh,
    NoLegalTargets,
}

impl UnplayableReason {
    /// Machine-readable reason code suitable for `ef-mechanic-explainer`.
    #[must_use]
    pub const fn reason_code(self) -> &'static str {
        match self {
            Self::NoPriority => "ERR_NO_PRIORITY",
            Self::WrongTiming => "ERR_WRONG_TIMING",
            Self::LandDropAlreadyUsed => "ERR_LAND_DROP_USED",
            Self::NotEnoughMana => "ERR_INSUFFICIENT_MANA",
            Self::CommanderTaxTooHigh => "ERR_COMMANDER_TAX_UNPAID",
            Self::NoLegalTargets => "ERR_NO_LEGAL_TARGETS",
        }
    }

    /// Human-readable short explanation for tooltip / coaching badges.
    #[must_use]
    pub const fn explanation(self) -> &'static str {
        match self {
            Self::NoPriority => "You do not currently hold priority.",
            Self::WrongTiming => "Only instants or flash spells can be cast right now.",
            Self::LandDropAlreadyUsed => "You have already played your land for this turn.",
            Self::NotEnoughMana => "Available mana sources cannot pay this spell's cost.",
            Self::CommanderTaxTooHigh => {
                "Available mana cannot cover the spell cost plus commander tax."
            }
            Self::NoLegalTargets => "No legal targets exist on the battlefield or stack.",
        }
    }
}

/// MTG Arena-style neon aura classification for each card in hand or Command Zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlayabilityGlow {
    /// Emerald glow for a playable land drop.
    PlayLand,
    /// Gold glow for a sorcery-speed main-phase spell.
    CastSorceryMain,
    /// Cyan glow for an instant-speed spell usable with priority.
    CastInstantPriority,
    /// Amber-violet glow for a castable commander from the Command Zone.
    CastCommander,
    /// Dimmed card with explicit machine-readable reason code.
    Unplayable { reason: UnplayableReason },
}

impl PlayabilityGlow {
    /// Primary hex aura color used by the tabletop renderer.
    #[must_use]
    pub const fn aura_hex(self) -> &'static str {
        match self {
            Self::PlayLand => "#22C55E",
            Self::CastSorceryMain => "#F59E0B",
            Self::CastInstantPriority => "#06B6D4",
            Self::CastCommander => "#A855F7",
            Self::Unplayable { .. } => "#334155",
        }
    }

    /// Secondary accent hex color (distinct for amber-violet commander aura).
    #[must_use]
    pub const fn accent_hex(self) -> &'static str {
        match self {
            Self::PlayLand => "#10B981",
            Self::CastSorceryMain => "#FBBF24",
            Self::CastInstantPriority => "#38BDF8",
            Self::CastCommander => "#F59E0B",
            Self::Unplayable { .. } => "#1E293B",
        }
    }

    /// Returns true if the card can be played or cast right now.
    #[must_use]
    pub const fn is_playable(self) -> bool {
        !matches!(self, Self::Unplayable { .. })
    }

    /// Returns the short display label for debugging and accessibility.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PlayLand => "emerald_land",
            Self::CastSorceryMain => "gold_sorcery",
            Self::CastInstantPriority => "cyan_instant",
            Self::CastCommander => "amber_violet_commander",
            Self::Unplayable { .. } => "dimmed_unplayable",
        }
    }
}

/// Input card descriptor passed to the hand-fan layout engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandCardInput {
    pub card_id: String,
    pub name: String,
    pub card_kind: CardKind,
    pub mana_cost: ManaCost,
    pub zone: HandOrCommandZone,
    pub timing: CastTiming,
    #[serde(default)]
    pub targeting: TargetingRequirement,
    #[serde(default)]
    pub role: CardRole,
}

impl HandCardInput {
    /// Convenience constructor for a basic land card in hand.
    #[must_use]
    pub fn land(card_id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            card_id: card_id.into(),
            name: name.into(),
            card_kind: CardKind::Land,
            mana_cost: ManaCost::zero(),
            zone: HandOrCommandZone::Hand,
            timing: CastTiming::LandDrop,
            targeting: TargetingRequirement::None,
            role: CardRole::Regular,
        }
    }

    /// Convenience constructor for a nonland spell in hand.
    #[must_use]
    pub fn spell(
        card_id: impl Into<String>,
        name: impl Into<String>,
        card_kind: CardKind,
        mana_cost: ManaCost,
        timing: CastTiming,
    ) -> Self {
        Self {
            card_id: card_id.into(),
            name: name.into(),
            card_kind,
            mana_cost,
            zone: HandOrCommandZone::Hand,
            timing,
            targeting: TargetingRequirement::None,
            role: CardRole::Regular,
        }
    }

    /// Convenience constructor for a commander in the Command Zone.
    #[must_use]
    pub fn commander(
        card_id: impl Into<String>,
        name: impl Into<String>,
        mana_cost: ManaCost,
        previous_casts: u8,
    ) -> Self {
        Self {
            card_id: card_id.into(),
            name: name.into(),
            card_kind: CardKind::Creature,
            mana_cost,
            zone: HandOrCommandZone::CommandZone,
            timing: CastTiming::SorcerySpeed,
            targeting: TargetingRequirement::None,
            role: CardRole::Commander { previous_casts },
        }
    }
}

/// Player turn context governing playability classification and auto-tap preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnContext {
    pub timing_window: TimingWindow,
    pub land_drops_remaining: u8,
    pub available_life: u16,
    pub mana_sources: Vec<ManaSource>,
}

/// Classifies a card's neon aura glow and computes its auto-tap mana preview if applicable.
#[must_use]
pub fn classify_card_playability(
    card: &HandCardInput,
    ctx: &TurnContext,
) -> (PlayabilityGlow, Option<AutoTapPreview>) {
    if ctx.timing_window == TimingWindow::Locked {
        return (
            PlayabilityGlow::Unplayable {
                reason: UnplayableReason::NoPriority,
            },
            None,
        );
    }

    if card.card_kind == CardKind::Land || card.timing == CastTiming::LandDrop {
        if ctx.timing_window != TimingWindow::SorceryMainEmptyStack {
            return (
                PlayabilityGlow::Unplayable {
                    reason: UnplayableReason::WrongTiming,
                },
                None,
            );
        }
        if ctx.land_drops_remaining == 0 {
            return (
                PlayabilityGlow::Unplayable {
                    reason: UnplayableReason::LandDropAlreadyUsed,
                },
                None,
            );
        }
        return (PlayabilityGlow::PlayLand, None);
    }

    if card.timing == CastTiming::SorcerySpeed
        && ctx.timing_window != TimingWindow::SorceryMainEmptyStack
    {
        return (
            PlayabilityGlow::Unplayable {
                reason: UnplayableReason::WrongTiming,
            },
            None,
        );
    }

    if let TargetingRequirement::RequiresTarget {
        has_legal_targets: false,
    } = card.targeting
    {
        return (
            PlayabilityGlow::Unplayable {
                reason: UnplayableReason::NoLegalTargets,
            },
            None,
        );
    }

    let commander_casts = card.role.commander_casts();
    let preview = preview_auto_tap(
        &card.mana_cost,
        commander_casts,
        &ctx.mana_sources,
        ctx.available_life,
    );

    if !preview.can_pay {
        let reason = if card.role.is_commander() && commander_casts > 0 {
            UnplayableReason::CommanderTaxTooHigh
        } else {
            UnplayableReason::NotEnoughMana
        };
        return (PlayabilityGlow::Unplayable { reason }, Some(preview));
    }

    let glow = if card.role.is_commander() || card.zone == HandOrCommandZone::CommandZone {
        PlayabilityGlow::CastCommander
    } else if card.timing == CastTiming::InstantSpeed {
        PlayabilityGlow::CastInstantPriority
    } else {
        PlayabilityGlow::CastSorceryMain
    };

    (glow, Some(preview))
}

/// Deterministic geometric parameters for the arc hand-fan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandFanConfig {
    /// Horizontal center of the hand fan in basis points.
    pub center_x_bps: i32,
    /// Vertical baseline for the center card of the fan in basis points.
    pub base_y_bps: i32,
    /// Vertical drop at the outer edges of the arc in basis points.
    pub arc_drop_bps: i32,
    /// Vertical position of a hovered card in basis points.
    pub hover_y_bps: i32,
    /// Maximum rotation angle at the outer edges in centidegrees.
    pub max_angle_cdeg: i32,
    /// Minimum center-to-center clearance gap between hovered card and adjacent card.
    pub hover_clearance_bps: i32,
    /// Anchor position for the Command Zone slot.
    pub command_zone_anchor_bps: ViewportPoint,
}

impl Default for HandFanConfig {
    fn default() -> Self {
        Self {
            center_x_bps: 5_000,
            base_y_bps: 8_650,
            arc_drop_bps: 720,
            hover_y_bps: 7_350,
            max_angle_cdeg: 1_800,
            hover_clearance_bps: 80,
            command_zone_anchor_bps: ViewportPoint {
                x_bps: 760,
                y_bps: 7_600,
            },
        }
    }
}

impl HandFanConfig {
    /// Validates configuration invariants.
    pub fn validate(&self) -> Result<(), HandLayoutError> {
        if !(VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&self.center_x_bps) {
            return Err(HandLayoutError::InvalidConfig("center_x_bps out of bounds"));
        }
        if !(VIEWPORT_MIN_BPS..=VIEWPORT_MAX_BPS).contains(&self.base_y_bps) {
            return Err(HandLayoutError::InvalidConfig("base_y_bps out of bounds"));
        }
        if self.arc_drop_bps < 0 {
            return Err(HandLayoutError::InvalidConfig("arc_drop_bps must be >= 0"));
        }
        if self.max_angle_cdeg < 0 || self.max_angle_cdeg > 4_500 {
            return Err(HandLayoutError::InvalidConfig(
                "max_angle_cdeg must be within 0..=4500",
            ));
        }
        if self.hover_clearance_bps < 0 {
            return Err(HandLayoutError::InvalidConfig(
                "hover_clearance_bps must be >= 0",
            ));
        }
        Ok(())
    }
}

/// Computed layout placement and aura state for one card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandCardLayout {
    pub card_id: String,
    pub slot_index: usize,
    pub x_bps: i32,
    pub y_bps: i32,
    pub angle_cdeg: i32,
    pub scale_bps: u16,
    pub z_index: i32,
    pub hovered: bool,
    pub glow: PlayabilityGlow,
    pub auto_tap_preview: Option<AutoTapPreview>,
}

/// Complete arc hand-fan layout including optional Command Zone anchor slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandFanLayout {
    pub cards: Vec<HandCardLayout>,
    pub command_zone_slot: Option<HandCardLayout>,
    pub hovered_card_id: Option<String>,
    pub nominal_card_width_bps: i32,
    pub nominal_card_height_bps: i32,
    pub digest: String,
}

/// Returns a smoothly scaled nominal card width in basis points for hand size `n`.
#[must_use]
const fn nominal_card_width(count: usize) -> i32 {
    if count <= 7 {
        1_020
    } else if count <= 15 {
        // Interpolates smoothly from 960 down to 680.
        let extra = (count - 7) as i32;
        960 - (extra * 35)
    } else {
        // Interpolates smoothly from 660 down to 480 at 25 cards.
        let capped = if count > MAX_HAND_CARDS {
            MAX_HAND_CARDS
        } else {
            count
        };
        let extra = (capped - 15) as i32;
        660 - (extra * 18)
    }
}

/// Computes the target total horizontal half-span for hand size `n`.
#[must_use]
const fn target_half_span(count: usize) -> i32 {
    if count <= 1 {
        0
    } else if count <= 7 {
        let steps = (count - 1) as i32;
        steps * 480
    } else if count <= 15 {
        2_950 + ((count - 7) as i32 * 45)
    } else {
        let capped = if count > MAX_HAND_CARDS {
            MAX_HAND_CARDS
        } else {
            count
        };
        3_310 + ((capped - 15) as i32 * 24)
    }
}

/// Computes the effective outer edge angle in centidegrees for hand size `n`.
#[must_use]
const fn effective_max_angle(count: usize, configured_max_cdeg: i32) -> i32 {
    if count <= 1 {
        0
    } else if count <= 3 {
        configured_max_cdeg / 3
    } else if count <= 7 {
        (configured_max_cdeg * (count as i32)) / 7
    } else {
        configured_max_cdeg
    }
}

/// Computes the full deterministic arc hand-fan layout for `1..=25` cards (or empty hand)
/// plus optional Command Zone anchor card.
#[must_use]
pub fn compute_hand_fan(
    hand: &[HandCardInput],
    command_zone_card: Option<&HandCardInput>,
    ctx: &TurnContext,
    hovered_card_id: Option<&str>,
    config: &HandFanConfig,
) -> HandFanLayout {
    let clamped_len = hand.len().min(MAX_HAND_CARDS);
    let card_width_bps = nominal_card_width(clamped_len);
    let card_height_bps = (card_width_bps * 14) / 10;
    let half_span = target_half_span(clamped_len);
    let max_angle = effective_max_angle(clamped_len, config.max_angle_cdeg);

    let mut cards: Vec<HandCardLayout> = Vec::with_capacity(clamped_len);
    let hovered_index =
        hovered_card_id.and_then(|id| hand[..clamped_len].iter().position(|c| c.card_id == id));

    for (idx, card) in hand[..clamped_len].iter().enumerate() {
        // Signed normalized position in [-10000, 10000], strictly antisymmetric.
        let norm_t: i32 = if clamped_len <= 1 {
            0
        } else {
            let denom = (clamped_len - 1) as i64;
            let numer = (2 * idx as i64) - denom;
            ((numer * 10_000) / denom) as i32
        };

        let x_bps = config.center_x_bps + ((norm_t as i64 * half_span as i64) / 10_000) as i32;
        let t_sq = (norm_t as i64 * norm_t as i64) / 10_000; // in [0, 10000]
        let y_bps = config.base_y_bps + ((t_sq * config.arc_drop_bps as i64) / 10_000) as i32;
        let angle_cdeg = ((norm_t as i64 * max_angle as i64) / 10_000) as i32;

        let (glow, auto_tap_preview) = classify_card_playability(card, ctx);
        let is_hovered = hovered_index == Some(idx);

        cards.push(HandCardLayout {
            card_id: card.card_id.clone(),
            slot_index: idx,
            x_bps,
            y_bps,
            angle_cdeg,
            scale_bps: BASE_SCALE_BPS,
            z_index: (idx as i32) * 10,
            hovered: is_hovered,
            glow,
            auto_tap_preview,
        });
    }

    // Apply hover lift & neighbor push so the hovered card is completely unobstructed.
    if let Some(h_idx) = hovered_index {
        let hover_half_w = (card_width_bps * i32::from(HOVER_SCALE_BPS) / 10_000) / 2;
        let neighbor_half_w = card_width_bps / 2;
        let min_center_sep = hover_half_w + neighbor_half_w + config.hover_clearance_bps;
        let hover_x = cards[h_idx].x_bps;

        cards[h_idx].y_bps = config.hover_y_bps;
        cards[h_idx].angle_cdeg = 0;
        cards[h_idx].scale_bps = HOVER_SCALE_BPS;
        cards[h_idx].z_index = 1_000;

        // Calculate required outward shift on left and right sides independently.
        let left_push = if h_idx > 0 {
            let current_sep = hover_x - cards[h_idx - 1].x_bps;
            (min_center_sep - current_sep).max(0)
        } else {
            0
        };
        let right_push = if h_idx + 1 < cards.len() {
            let current_sep = cards[h_idx + 1].x_bps - hover_x;
            (min_center_sep - current_sep).max(0)
        } else {
            0
        };

        for (idx, card_layout) in cards.iter_mut().enumerate() {
            if idx < h_idx && left_push > 0 {
                let dist = (h_idx - idx) as i32;
                // Immediate neighbor receives full push; outer neighbors smoothly retain
                // at least enough push to keep ordering monotonic and uncrushed.
                let decay_bps = (10_000 - ((dist - 1) * 1_200)).max(3_500);
                let shift = ((i64::from(left_push) * i64::from(decay_bps)) / 10_000) as i32;
                card_layout.x_bps = card_layout.x_bps.saturating_sub(shift).max(200);
                // Keep outer neighbors strictly to the left of the immediate neighbor.
                if dist > 1 {
                    let max_allowed = hover_x
                        .saturating_sub(min_center_sep)
                        .saturating_sub(dist.saturating_sub(1).saturating_mul(160));
                    card_layout.x_bps = card_layout.x_bps.min(max_allowed.max(200));
                }
            } else if idx > h_idx && right_push > 0 {
                let dist = (idx - h_idx) as i32;
                let decay_bps = (10_000 - ((dist - 1) * 1_200)).max(3_500);
                let shift = ((i64::from(right_push) * i64::from(decay_bps)) / 10_000) as i32;
                card_layout.x_bps = card_layout
                    .x_bps
                    .saturating_add(shift)
                    .min(VIEWPORT_MAX_BPS - 200);
                if dist > 1 {
                    let min_allowed = hover_x
                        .saturating_add(min_center_sep)
                        .saturating_add(dist.saturating_sub(1).saturating_mul(160));
                    card_layout.x_bps = card_layout
                        .x_bps
                        .max(min_allowed.min(VIEWPORT_MAX_BPS - 200));
                }
            }
        }
    }

    let command_zone_slot = command_zone_card.map(|card| {
        let (glow, auto_tap_preview) = classify_card_playability(card, ctx);
        let is_hovered = hovered_card_id == Some(card.card_id.as_str());
        HandCardLayout {
            card_id: card.card_id.clone(),
            slot_index: clamped_len,
            x_bps: config.command_zone_anchor_bps.x_bps,
            y_bps: if is_hovered {
                config.command_zone_anchor_bps.y_bps - 420
            } else {
                config.command_zone_anchor_bps.y_bps
            },
            angle_cdeg: 0,
            scale_bps: if is_hovered {
                HOVER_SCALE_BPS
            } else {
                COMMAND_ZONE_SCALE_BPS
            },
            z_index: if is_hovered { 1_050 } else { 500 },
            hovered: is_hovered,
            glow,
            auto_tap_preview,
        }
    });

    let mut layout = HandFanLayout {
        cards,
        command_zone_slot,
        hovered_card_id: hovered_card_id.map(str::to_owned),
        nominal_card_width_bps: card_width_bps,
        nominal_card_height_bps: card_height_bps,
        digest: String::new(),
    };
    layout.digest = json_digest(&layout);
    layout
}
