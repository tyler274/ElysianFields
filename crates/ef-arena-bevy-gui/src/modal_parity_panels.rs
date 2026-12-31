//! Deterministic Desktop Bevy `0.20.1` parity state and headless HUD panel builder
//! for the three verified modal contracts: `Modes` (`Draft/Story/Weather`),
//! `Politics` (`Truce/Goad/Monarch/Ante`), and `Replay` (`T1..=T8`).
//!
//! Design invariants:
//! - `#![forbid(unsafe_code)]`, pure ASCII, zero runtime network/API calls.
//! - Every spawned parent/child container carries `Node` (zero `B0004` hierarchy warnings).
//! - Pure integer arithmetic for draft rollover, thunder acoustic delay (`m * 1000 / 343` ms),
//!   truce countdowns, Monarch exclusivity, Ante starter-deck guards, and replay scrubbing.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::change_detection::DetectChanges;
use bevy::ecs::component::Component;
use bevy::ecs::entity::Entity;
use bevy::ecs::hierarchy::{ChildSpawnerCommands, Children};
use bevy::ecs::message::{Message, MessageReader, MessageWriter};
use bevy::ecs::query::{Added, Changed, With, Without};
use bevy::ecs::resource::Resource;
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::input::ButtonInput;
use bevy::input::keyboard::KeyCode;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, FlexWrap, JustifyContent,
    Node, Overflow, PositionType, Pressed, UiRect, Val, ZIndex,
};
use ef_arena_gui_state::ArenaScreen;
use serde::{Deserialize, Serialize};

use crate::plugin::ArenaGuiSessionResource;

use crate::ui::{
    COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD, COLOR_CRIMSON, COLOR_EMERALD, COLOR_GLASS_DRAWER,
    COLOR_GOLD, COLOR_PANEL_ALT, COLOR_SAPPHIRE, COLOR_TEXT, COLOR_TEXT_MUTED, spawn_label,
};

/// Canonical speed of sound denominator (m/s) used for thunder acoustic delay math.
pub const SPEED_OF_SOUND_MPS: u32 = 343;

/// Maximum modeled lightning-to-listener distance in meters (`20 km`).
pub const MAX_THUNDER_DISTANCE_M: u32 = 20_000;

/// Number of seats in the Draft parity state (`0..8`).
pub const DRAFT_SEAT_COUNT: u8 = 8;

/// Number of packs in a standard Draft (`P1..=P3`).
pub const DRAFT_PACK_COUNT: u8 = 3;

/// Number of picks per Draft pack (`P1..=P15`).
pub const DRAFT_PICKS_PER_PACK: u8 = 15;

/// Number of chapters in the HSR Story campaign parity state (`1..=6`).
pub const STORY_CHAPTER_COUNT: u8 = 6;

/// Number of seats in the 4-player Politics ledger (`0..4`).
pub const POLITICS_SEAT_COUNT: usize = 4;

/// First replay scrubber turn (`T1`).
pub const REPLAY_MIN_TURN: u8 = 1;

/// Last replay scrubber turn (`T8`).
pub const REPLAY_MAX_TURN: u8 = 8;

/// Computes exact integer lightning-to-thunder acoustic delay in milliseconds:
/// `min(distance_m, MAX_THUNDER_DISTANCE_M) * 1000 / 343`.
#[must_use]
pub const fn thunder_delay_ms_pure(distance_m: u32) -> u32 {
    let clamped = if distance_m > MAX_THUNDER_DISTANCE_M {
        MAX_THUNDER_DISTANCE_M
    } else {
        distance_m
    };
    clamped.saturating_mul(1_000) / SPEED_OF_SOUND_MPS
}

/// Active modal parity tab displayed by [`spawn_modal_parity_panel`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ModalParityTab {
    /// Draft rollover, 6-chapter story campaign with spoiler firewall, and weather acoustics.
    #[default]
    Modes,
    /// 4-seat truce ledger, goaded flags, single-holder Monarch crown, and Ante escrow.
    Politics,
    /// Monotonic `T1..=T8` replay scrubber with hidden-info redaction and playback speed.
    Replay,
}

impl ModalParityTab {
    /// Pure-ASCII tab label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Modes => "Modes",
            Self::Politics => "Politics",
            Self::Replay => "Replay",
        }
    }
}

/// Surface wetness tier displayed inside the Weather section of the `Modes` modal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeatherWetnessTier {
    /// Clear sky / zero surface moisture.
    #[default]
    Dry,
    /// Light drizzle / mist film.
    Damp,
    /// Steady rainfall / darkened stone.
    Wet,
    /// Active thunderstorm with acoustic thunder delay.
    Storm,
}

impl WeatherWetnessTier {
    /// Pure-ASCII label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dry => "Dry",
            Self::Damp => "Damp",
            Self::Wet => "Wet",
            Self::Storm => "Storm",
        }
    }
}

/// Replay playback speed multiplier (`1x`, `2x`, `4x`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplayPlaybackSpeed {
    /// Normal `1x` speed.
    #[default]
    X1,
    /// Fast `2x` speed.
    X2,
    /// Rapid `4x` speed.
    X4,
}

impl ReplayPlaybackSpeed {
    /// Cycles `1x -> 2x -> 4x -> 1x`.
    #[must_use]
    pub const fn cycle_next(self) -> Self {
        match self {
            Self::X1 => Self::X2,
            Self::X2 => Self::X4,
            Self::X4 => Self::X1,
        }
    }

    /// Pure-ASCII speed badge text.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::X1 => "1x",
            Self::X2 => "2x",
            Self::X4 => "4x",
        }
    }

    /// Numeric multiplier (`1`, `2`, or `4`).
    #[must_use]
    pub const fn multiplier(self) -> u8 {
        match self {
            Self::X1 => 1,
            Self::X2 => 2,
            Self::X4 => 4,
        }
    }
}

/// Deterministic Draft / Story / Weather parity state (`Modes` modal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModesModalState {
    /// Current draft pack (`1..=3`).
    pub draft_pack: u8,
    /// Current draft pick within the active pack (`1..=15`).
    pub draft_pick: u8,
    /// Active drafter seat index (`0..8`).
    pub draft_active_seat: u8,
    /// `true` once `P3P15` has been drafted.
    pub draft_complete: bool,
    /// Selected HSR story campaign chapter (`1..=6`).
    pub story_chapter: u8,
    /// Fail-closed spoiler firewall status (`true` keeps future-arc names hidden).
    pub spoiler_firewall_active: bool,
    /// Current weather wetness tier.
    pub wetness_tier: WeatherWetnessTier,
    /// Distance in meters from the nearest lightning bolt to the listener.
    pub thunder_distance_m: u32,
}

impl Default for ModesModalState {
    fn default() -> Self {
        Self {
            draft_pack: 1,
            draft_pick: 1,
            draft_active_seat: 0,
            draft_complete: false,
            story_chapter: 1,
            spoiler_firewall_active: true,
            wetness_tier: WeatherWetnessTier::Dry,
            thunder_distance_m: 343,
        }
    }
}

impl ModesModalState {
    /// Returns the pure-ASCII draft coordinate (e.g., `"P1P1"` or `"P3P15"`).
    #[must_use]
    pub fn draft_code(&self) -> String {
        format!("P{}P{}", self.draft_pack, self.draft_pick)
    }

    /// Advances the 8-seat draft by one pick (`P1P1..=P3P15`), rotating seats modulo `8`.
    pub fn advance_draft_pick(&mut self) {
        if self.draft_complete {
            return;
        }
        self.draft_active_seat = self.draft_active_seat.saturating_add(1) % DRAFT_SEAT_COUNT;
        if self.draft_pick < DRAFT_PICKS_PER_PACK {
            self.draft_pick = self.draft_pick.saturating_add(1);
        } else if self.draft_pack < DRAFT_PACK_COUNT {
            self.draft_pack = self.draft_pack.saturating_add(1);
            self.draft_pick = 1;
        } else {
            self.draft_complete = true;
        }
    }

    /// Selects a story chapter clamped strictly to `1..=6`.
    pub fn set_story_chapter(&mut self, chapter: u8) {
        self.story_chapter = chapter.clamp(1, STORY_CHAPTER_COUNT);
    }

    /// Returns exact acoustic lightning-to-thunder delay in milliseconds.
    #[must_use]
    pub const fn thunder_delay_ms(&self) -> u32 {
        thunder_delay_ms_pure(self.thunder_distance_m)
    }
}

/// Typed Politics action payload relayed over `WireMessage::PoliticsAction`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TcpPoliticsAction {
    /// Propose a table deal (such as a non-aggression truce) to `target_seat`.
    ProposeDeal {
        /// Monotonic deal identifier unique within the pod.
        deal_id: u32,
        /// Target seat index (`0..4`).
        target_seat: u8,
        /// Short pure-ASCII deal description.
        summary: String,
        /// Proposed duration in turns (`1..=9`).
        turns: u8,
    },
    /// Respond to a pending incoming deal addressed to the authenticated sender.
    RespondDeal {
        /// Deal identifier being accepted or rejected.
        deal_id: u32,
        /// `true` to accept and activate the truce; `false` to reject.
        accepted: bool,
    },
    /// Toggle the `Goaded` combat restriction flag on `target_seat`.
    ToggleGoad {
        /// Target seat index (`0..4`).
        target_seat: u8,
    },
    /// Transfer the exclusive Monarch crown to `target_seat`.
    TransferCrown {
        /// Target seat index (`0..4`).
        target_seat: u8,
    },
}

/// Resolution status for a Politics table deal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PoliticsDealStatus {
    /// Proposed and awaiting target seat response.
    Pending,
    /// Accepted by the target seat.
    Accepted,
    /// Rejected by the target seat.
    Rejected,
}

impl PoliticsDealStatus {
    /// Pure-ASCII status label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pending => "Pending",
            Self::Accepted => "Accepted",
            Self::Rejected => "Rejected",
        }
    }
}

/// Single replicated Politics table deal record stored in [`PoliticsModalState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoliticsDealRecord {
    /// Unique deal identifier.
    pub deal_id: u32,
    /// Server-authenticated proposing seat index (`0..4`).
    pub from_seat: u8,
    /// Recipient seat index (`0..4`) authorized to Accept/Reject.
    pub target_seat: u8,
    /// Short pure-ASCII summary string.
    pub summary: String,
    /// Duration in turns (`1..=9`).
    pub turns: u8,
    /// Current negotiation status.
    pub status: PoliticsDealStatus,
}

/// Deterministic 4-seat Politics parity state (`Truce/Goad/Monarch/Ante` modal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoliticsModalState {
    /// Per-seat remaining truce turn countdowns (`0` means expired/inactive).
    pub truce_turns_remaining: [u8; POLITICS_SEAT_COUNT],
    /// Per-seat `Goaded` combat restriction flags.
    pub goaded_seats: [bool; POLITICS_SEAT_COUNT],
    /// Strictly single-holder Monarch crown seat (`None` if unclaimed, else `0..4`).
    pub monarch_holder: Option<u8>,
    /// Whether optional Ante escrow wagering is toggled on.
    pub ante_escrow_enabled: bool,
    /// Active and historical table deals replicated across seats.
    pub deals: Vec<PoliticsDealRecord>,
    /// Next deal ID assigned when proposing a deal.
    pub next_deal_id: u32,
    /// Local viewer seat index (`0..4`) controlling Accept/Reject button visibility.
    pub local_seat: u8,
    /// When `true`, networked Politics actions queue in `pending_outbound` for TCP relay.
    pub tcp_relay_active: bool,
    /// Outbound TCP Politics actions drained by the Bevy TCP sync system.
    pub pending_outbound: Vec<TcpPoliticsAction>,
}

impl Default for PoliticsModalState {
    fn default() -> Self {
        Self {
            truce_turns_remaining: [0; POLITICS_SEAT_COUNT],
            goaded_seats: [false; POLITICS_SEAT_COUNT],
            monarch_holder: None,
            ante_escrow_enabled: false,
            deals: Vec::new(),
            next_deal_id: 1,
            local_seat: 0,
            tcp_relay_active: false,
            pending_outbound: Vec::new(),
        }
    }
}

impl PoliticsModalState {
    /// Clears all per-match Politics state while preserving local seat and TCP relay wiring.
    pub fn reset_for_new_match(&mut self) {
        self.truce_turns_remaining = [0; POLITICS_SEAT_COUNT];
        self.goaded_seats = [false; POLITICS_SEAT_COUNT];
        self.monarch_holder = None;
        self.ante_escrow_enabled = false;
        self.deals.clear();
        self.next_deal_id = 1;
        self.pending_outbound.clear();
    }

    /// Assigns a truce countdown for `seat` (`0..4`). Out-of-range seats are ignored.
    pub fn set_truce(&mut self, seat: usize, turns: u8) {
        if let Some(slot) = self.truce_turns_remaining.get_mut(seat) {
            *slot = turns;
        }
    }

    /// Decrements every active truce countdown by 1 turn, auto-expiring at `0`.
    pub fn tick_truce_turn(&mut self) {
        for turns in &mut self.truce_turns_remaining {
            *turns = turns.saturating_sub(1);
        }
    }

    /// Sets the `Goaded` flag for `seat` (`0..4`). Out-of-range seats are ignored.
    pub fn set_goaded(&mut self, seat: usize, goaded: bool) {
        if let Some(flag) = self.goaded_seats.get_mut(seat) {
            *flag = goaded;
        }
    }

    /// Transfers the exclusive Monarch crown to `seat` (`0..4`), leaving at most 1 holder.
    ///
    /// Returns `false` if `seat >= 4`.
    pub fn transfer_monarch(&mut self, seat: u8) -> bool {
        if usize::from(seat) >= POLITICS_SEAT_COUNT {
            return false;
        }
        self.monarch_holder = Some(seat);
        true
    }

    /// Active Monarch crown count (always `0` or `1`, never `> 1`).
    #[must_use]
    pub const fn active_monarch_count(&self) -> u8 {
        if self.monarch_holder.is_some() { 1 } else { 0 }
    }

    /// Toggles Ante escrow state. Starter decks remain protected unconditionally.
    pub fn set_ante_escrow_enabled(&mut self, enabled: bool) {
        self.ante_escrow_enabled = enabled;
    }

    /// Fails closed on starter decks even when Ante escrow wagering is enabled.
    #[must_use]
    pub const fn can_wager_card(&self, is_starter_deck_card: bool) -> bool {
        self.ante_escrow_enabled && !is_starter_deck_card
    }

    /// Returns all pending incoming deals addressed to `seat`.
    #[must_use]
    pub fn pending_deals_for(&self, seat: u8) -> Vec<&PoliticsDealRecord> {
        self.deals
            .iter()
            .filter(|d| d.status == PoliticsDealStatus::Pending && d.target_seat == seat)
            .collect()
    }

    /// Applies an authenticated [`TcpPoliticsAction`] received from `from_seat`.
    pub fn apply_tcp_action(&mut self, from_seat: u8, action: TcpPoliticsAction) {
        if usize::from(from_seat) >= POLITICS_SEAT_COUNT {
            return;
        }
        match action {
            TcpPoliticsAction::ProposeDeal {
                deal_id,
                target_seat,
                summary,
                turns,
            } => {
                if usize::from(target_seat) >= POLITICS_SEAT_COUNT
                    || self.deals.iter().any(|d| d.deal_id == deal_id)
                {
                    return;
                }
                let clean_summary: String = summary
                    .chars()
                    .filter(|c| c.is_ascii() && !c.is_ascii_control())
                    .take(80)
                    .collect();
                self.deals.push(PoliticsDealRecord {
                    deal_id,
                    from_seat,
                    target_seat,
                    summary: if clean_summary.is_empty() {
                        "Truce".to_owned()
                    } else {
                        clean_summary
                    },
                    turns: turns.clamp(1, 9),
                    status: PoliticsDealStatus::Pending,
                });
                self.next_deal_id = self.next_deal_id.max(deal_id.saturating_add(1));
            }
            TcpPoliticsAction::RespondDeal { deal_id, accepted } => {
                let mut activated: Option<(u8, u8, u8)> = None;
                if let Some(deal) = self.deals.iter_mut().find(|d| d.deal_id == deal_id)
                    && deal.status == PoliticsDealStatus::Pending
                    && deal.target_seat == from_seat
                {
                    deal.status = if accepted {
                        PoliticsDealStatus::Accepted
                    } else {
                        PoliticsDealStatus::Rejected
                    };
                    if accepted {
                        activated = Some((deal.from_seat, deal.target_seat, deal.turns));
                    }
                }
                if let Some((proposer, responder, turns)) = activated {
                    self.set_truce(usize::from(proposer), turns);
                    self.set_truce(usize::from(responder), turns);
                }
            }
            TcpPoliticsAction::ToggleGoad { target_seat } => {
                let idx = usize::from(target_seat);
                if let Some(flag) = self.goaded_seats.get(idx).copied() {
                    self.set_goaded(idx, !flag);
                }
            }
            TcpPoliticsAction::TransferCrown { target_seat } => {
                let _ = self.transfer_monarch(target_seat);
            }
        }
    }
}

/// Deterministic Replay parity state (`T1..=T8` modal).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayModalState {
    /// Current scrubbed turn clamped to `1..=8`.
    pub current_turn: u8,
    /// `true` when playback is running; `false` when paused.
    pub playing: bool,
    /// Active playback speed multiplier (`1x`, `2x`, `4x`).
    pub speed: ReplayPlaybackSpeed,
    /// Fail-closed hidden information redaction flag (always `true` for shared replays).
    pub hidden_info_redacted: bool,
}

impl Default for ReplayModalState {
    fn default() -> Self {
        Self {
            current_turn: REPLAY_MIN_TURN,
            playing: false,
            speed: ReplayPlaybackSpeed::X1,
            hidden_info_redacted: true,
        }
    }
}

impl ReplayModalState {
    /// Sets the scrubber turn clamped strictly to `T1..=T8`.
    pub fn set_turn(&mut self, turn: u8) {
        self.current_turn = turn.clamp(REPLAY_MIN_TURN, REPLAY_MAX_TURN);
    }

    /// Monotonically advances the replay scrubber by one turn, stopping at `T8`.
    pub fn step_forward(&mut self) {
        if self.current_turn < REPLAY_MAX_TURN {
            self.current_turn = self.current_turn.saturating_add(1);
        } else {
            self.playing = false;
        }
    }

    /// Steps the replay scrubber backward by one turn, clamping at `T1`.
    pub fn step_backward(&mut self) {
        if self.current_turn > REPLAY_MIN_TURN {
            self.current_turn = self.current_turn.saturating_sub(1);
        }
    }

    /// Toggles between `Play` and `Pause`, returning the new `playing` state.
    pub fn toggle_playing(&mut self) -> bool {
        self.playing = !self.playing;
        self.playing
    }

    /// Cycles playback speed `1x -> 2x -> 4x -> 1x`.
    pub fn cycle_speed(&mut self) -> ReplayPlaybackSpeed {
        self.speed = self.speed.cycle_next();
        self.speed
    }

    /// Pure-ASCII turn scrubber label (`"T1"`..=`"T8"`).
    #[must_use]
    pub fn turn_label(&self) -> String {
        format!("T{}", self.current_turn)
    }

    /// Pure-ASCII transport label (`"Play"` or `"Pause"`).
    #[must_use]
    pub const fn transport_label(&self) -> &'static str {
        if self.playing { "Pause" } else { "Play" }
    }
}

/// Consolidated Bevy ECS resource backing the 3 desktop parity modal panels.
#[derive(Resource, Debug, Clone, PartialEq, Eq, Default)]
pub struct DesktopModalParityState {
    /// Currently selected modal parity tab.
    pub active_tab: ModalParityTab,
    /// Currently open modal tab enforcing strict mutual exclusion (`<= 1` open at any time).
    pub open_modal: Option<ModalParityTab>,
    /// `Modes` (`Draft/Story/Weather`) contract state.
    pub modes: ModesModalState,
    /// `Politics` (`Truce/Goad/Monarch/Ante`) contract state.
    pub politics: PoliticsModalState,
    /// `Replay` (`T1..=T8`) contract state.
    pub replay: ReplayModalState,
}

impl DesktopModalParityState {
    /// Opens `tab` exclusively (closing any previously open modal).
    pub fn open_only(&mut self, tab: ModalParityTab) {
        self.active_tab = tab;
        self.open_modal = Some(tab);
    }

    /// Closes all parity modals (`Escape` / dismiss).
    pub fn close_all(&mut self) {
        self.open_modal = None;
    }

    /// Resets all modal parity tabs and closes any open overlay, restoring fail-closed
    /// spoiler firewall and replay redaction defaults with zero stale state.
    pub fn reset_all(&mut self) {
        *self = Self::default();
    }

    /// Toggles `tab`: closes if already open on `tab`, otherwise opens `tab` exclusively.
    pub fn toggle_modal(&mut self, tab: ModalParityTab) {
        if self.open_modal == Some(tab) {
            self.open_modal = None;
        } else {
            self.open_only(tab);
        }
    }

    /// Number of currently open modals (always `0` or `1`).
    #[must_use]
    pub const fn open_modal_count(&self) -> usize {
        if self.open_modal.is_some() { 1 } else { 0 }
    }

    /// Applies one deterministic [`ModalParityAction`] to this state.
    pub fn apply_action(&mut self, action: ModalParityAction) {
        match action {
            ModalParityAction::OpenModal(tab) => self.open_only(tab),
            ModalParityAction::ToggleModal(tab) => self.toggle_modal(tab),
            ModalParityAction::CloseAllModals => self.close_all(),
            ModalParityAction::DraftAdvancePick => self.modes.advance_draft_pick(),
            ModalParityAction::DraftReset => {
                self.modes.draft_pack = 1;
                self.modes.draft_pick = 1;
                self.modes.draft_active_seat = 0;
                self.modes.draft_complete = false;
            }
            ModalParityAction::StorySetChapter(chapter) => self.modes.set_story_chapter(chapter),
            ModalParityAction::StoryNextChapter => {
                let next = if self.modes.story_chapter >= STORY_CHAPTER_COUNT {
                    1
                } else {
                    self.modes.story_chapter.saturating_add(1)
                };
                self.modes.set_story_chapter(next);
            }
            ModalParityAction::WeatherSetDistanceMeters(distance_m) => {
                self.modes.thunder_distance_m = distance_m.min(MAX_THUNDER_DISTANCE_M);
            }
            ModalParityAction::WeatherStrikeLightning => {
                self.modes.wetness_tier = WeatherWetnessTier::Storm;
                self.modes.thunder_distance_m = match self.modes.thunder_distance_m {
                    343 => 686,
                    686 => 1_029,
                    1_029 => 85,
                    _ => 343,
                };
            }
            ModalParityAction::WeatherSetWetness(tier) => {
                self.modes.wetness_tier = tier;
            }
            ModalParityAction::PoliticsSetTruce { seat, turns } => {
                self.politics.set_truce(usize::from(seat), turns);
            }
            ModalParityAction::PoliticsAddTruce => {
                let cur = self.politics.truce_turns_remaining[0];
                self.politics.set_truce(0, cur.saturating_add(2).min(9));
            }
            ModalParityAction::PoliticsTickTruceTurn => self.politics.tick_truce_turn(),
            ModalParityAction::PoliticsToggleGoad { seat } => {
                if self.politics.tcp_relay_active {
                    self.politics
                        .pending_outbound
                        .push(TcpPoliticsAction::ToggleGoad { target_seat: seat });
                } else {
                    let idx = usize::from(seat);
                    if let Some(flag) = self.politics.goaded_seats.get(idx).copied() {
                        self.politics.set_goaded(idx, !flag);
                    }
                }
            }
            ModalParityAction::PoliticsTransferMonarch { seat } => {
                if self.politics.tcp_relay_active {
                    self.politics
                        .pending_outbound
                        .push(TcpPoliticsAction::TransferCrown { target_seat: seat });
                } else {
                    let _ = self.politics.transfer_monarch(seat);
                }
            }
            ModalParityAction::PoliticsTransferCrownNext => {
                let next = match self.politics.monarch_holder {
                    Some(seat) => (seat.saturating_add(1)) % (POLITICS_SEAT_COUNT as u8),
                    None => 0,
                };
                if self.politics.tcp_relay_active {
                    self.politics
                        .pending_outbound
                        .push(TcpPoliticsAction::TransferCrown { target_seat: next });
                } else {
                    let _ = self.politics.transfer_monarch(next);
                }
            }
            ModalParityAction::PoliticsProposeDeal { target_seat, turns } => {
                let deal_id = self.politics.next_deal_id;
                let action = TcpPoliticsAction::ProposeDeal {
                    deal_id,
                    target_seat,
                    summary: "Non-aggression truce".to_owned(),
                    turns: turns.clamp(1, 9),
                };
                if self.politics.tcp_relay_active {
                    self.politics.pending_outbound.push(action);
                } else {
                    self.politics
                        .apply_tcp_action(self.politics.local_seat, action);
                }
            }
            ModalParityAction::PoliticsAcceptDeal { deal_id } => {
                let action = TcpPoliticsAction::RespondDeal {
                    deal_id,
                    accepted: true,
                };
                if self.politics.tcp_relay_active {
                    self.politics.pending_outbound.push(action);
                } else {
                    self.politics
                        .apply_tcp_action(self.politics.local_seat, action);
                }
            }
            ModalParityAction::PoliticsRejectDeal { deal_id } => {
                let action = TcpPoliticsAction::RespondDeal {
                    deal_id,
                    accepted: false,
                };
                if self.politics.tcp_relay_active {
                    self.politics.pending_outbound.push(action);
                } else {
                    self.politics
                        .apply_tcp_action(self.politics.local_seat, action);
                }
            }
            ModalParityAction::PoliticsToggleAnteEscrow => {
                self.politics
                    .set_ante_escrow_enabled(!self.politics.ante_escrow_enabled);
            }
            ModalParityAction::ReplayStepBack => self.replay.step_backward(),
            ModalParityAction::ReplayStepNext => self.replay.step_forward(),
            ModalParityAction::ReplayTogglePlaying => {
                let _ = self.replay.toggle_playing();
            }
            ModalParityAction::ReplayPlay => self.replay.playing = true,
            ModalParityAction::ReplayPause => self.replay.playing = false,
            ModalParityAction::ReplayCycleSpeed => {
                let _ = self.replay.cycle_speed();
            }
        }
    }
}

/// Deterministic Bevy `Message` driving interactive toggle and state updates across
/// the `Modes`, `Politics`, and `Replay` modal parity panels.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalParityAction {
    /// Open `tab` exclusively (closing any other open parity modal).
    OpenModal(ModalParityTab),
    /// Toggle `tab` open/closed while enforcing mutual exclusion.
    ToggleModal(ModalParityTab),
    /// Close every open parity modal (`Escape` / Close button).
    CloseAllModals,
    /// Advance the 8-seat draft pick (`P1P1..=P3P15`).
    DraftAdvancePick,
    /// Reset the 8-seat draft back to `P1P1`, seat `0`.
    DraftReset,
    /// Select a story campaign chapter clamped to `1..=6`.
    StorySetChapter(u8),
    /// Advance to the next story chapter (`1..=6`, wrapping back to `1`).
    StoryNextChapter,
    /// Set lightning-to-listener distance in meters (delay computed as `d * 1000 / 343` ms).
    WeatherSetDistanceMeters(u32),
    /// Trigger a storm lightning strike cycling distance (`343 -> 686 -> 1029 -> 85 -> 343` m).
    WeatherStrikeLightning,
    /// Set the weather surface wetness tier.
    WeatherSetWetness(WeatherWetnessTier),
    /// Set remaining truce countdown turns for a seat (`0..4`).
    PoliticsSetTruce {
        /// Target seat index (`0..4`).
        seat: u8,
        /// Turn countdown (`0` expires/clears).
        turns: u8,
    },
    /// Add 2 truce turns to seat `P1` (capped at 9 turns).
    PoliticsAddTruce,
    /// Advance one turn on the truce ledger, auto-expiring at `0`.
    PoliticsTickTruceTurn,
    /// Toggle the `Goaded` combat flag for a seat (`0..4`).
    PoliticsToggleGoad {
        /// Target seat index (`0..4`).
        seat: u8,
    },
    /// Transfer the exclusive Monarch crown to a seat (`0..4`).
    PoliticsTransferMonarch {
        /// Target seat index (`0..4`).
        seat: u8,
    },
    /// Transfer the exclusive Monarch crown to the next seat (`None -> 0 -> 1 -> 2 -> 3 -> 0`).
    PoliticsTransferCrownNext,
    /// Toggle Ante escrow (starter decks remain protected unconditionally).
    PoliticsToggleAnteEscrow,
    /// Propose a cross-seat truce deal to `target_seat`.
    PoliticsProposeDeal {
        /// Recipient seat index (`0..4`).
        target_seat: u8,
        /// Duration in turns (`1..=9`).
        turns: u8,
    },
    /// Accept a pending incoming Politics deal addressed to the local seat.
    PoliticsAcceptDeal {
        /// Deal identifier to accept.
        deal_id: u32,
    },
    /// Reject a pending incoming Politics deal addressed to the local seat.
    PoliticsRejectDeal {
        /// Deal identifier to reject.
        deal_id: u32,
    },
    /// Step replay scrubber back by one turn (clamped at `T1`).
    ReplayStepBack,
    /// Step replay scrubber forward by one turn (clamped at `T8`).
    ReplayStepNext,
    /// Toggle replay `Play`/`Pause`.
    ReplayTogglePlaying,
    /// Start replay playback.
    ReplayPlay,
    /// Pause replay playback.
    ReplayPause,
    /// Cycle replay playback speed (`1x -> 2x -> 4x -> 1x`).
    ReplayCycleSpeed,
}

/// Bevy `Update` system consuming queued [`ModalParityAction`] messages in FIFO order.
pub fn apply_modal_parity_actions(
    mut reader: MessageReader<ModalParityAction>,
    mut state: ResMut<DesktopModalParityState>,
) {
    for &action in reader.read() {
        state.apply_action(action);
    }
}

/// Headless-safe Bevy plugin registering [`DesktopModalParityState`], [`ModalParityAction`],
/// and [`apply_modal_parity_actions`].
#[derive(Debug, Default, Clone, Copy)]
pub struct ModalParityPlugin;

impl Plugin for ModalParityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DesktopModalParityState>()
            .add_message::<ModalParityAction>()
            .add_systems(Update, apply_modal_parity_actions);
    }
}

/// Marker on the dedicated absolute overlay root node hosting the live parity modal.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityOverlayRootMarker;

/// Marker on the compact non-overlapping `Modes [F7] / Politics [F8] / Replay [F9]` toggle bar.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityToggleBarMarker;

/// Marker on an individual toggle button in [`ModalParityToggleBarMarker`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityToggleButtonMarker(pub ModalParityTab);

/// Marker on an interactive inner action button inside the `Modes`, `Politics`, or `Replay` panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityInnerButtonMarker(pub ModalParityAction);

/// Emits [`ModalParityAction`] when any inner panel action button is pressed/clicked.
///
/// Deduplicates per entity within a frame so simultaneous `Added<Pressed>` and
/// `Changed<Interaction::Pressed>` transitions never fire an action twice.
#[allow(deprecated)]
pub fn modal_parity_inner_button_system(
    pressed_q: Query<(Entity, &ModalParityInnerButtonMarker), Added<Pressed>>,
    interacted_q: Query<
        (
            Entity,
            &ModalParityInnerButtonMarker,
            &bevy::ui::Interaction,
        ),
        Changed<bevy::ui::Interaction>,
    >,
    mut writer: MessageWriter<ModalParityAction>,
) {
    let mut emitted = Vec::new();
    for (entity, marker) in &pressed_q {
        emitted.push(entity);
        writer.write(marker.0);
    }
    for (entity, marker, interaction) in &interacted_q {
        if matches!(*interaction, bevy::ui::Interaction::Pressed) && !emitted.contains(&entity) {
            emitted.push(entity);
            writer.write(marker.0);
        }
    }
}

#[allow(deprecated)]
fn spawn_modal_inner_action_button(
    parent: &mut ChildSpawnerCommands,
    label: &str,
    action: ModalParityAction,
    border: bevy::color::Color,
) {
    parent
        .spawn((
            ModalParityInnerButtonMarker(action),
            bevy::ui::Interaction::default(),
            Node {
                height: Val::Px(22.0),
                padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                border: UiRect::all(Val::Px(1.0)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(border),
        ))
        .with_children(|btn| {
            spawn_label(btn, label, 8.5, COLOR_TEXT);
        });
}

fn spawn_inner_button_row(
    panel: &mut ChildSpawnerCommands,
    build: impl FnOnce(&mut ChildSpawnerCommands),
) {
    panel
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: Val::Px(4.0),
            row_gap: Val::Px(4.0),
            flex_shrink: 0.0,
            ..Default::default()
        })
        .with_children(build);
}

/// Tracks the last open modal tab materialized under [`ModalParityOverlayRootMarker`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModalParitySyncedTab(pub Option<ModalParityTab>);

/// Spawns the compact non-overlapping top-left corner toggle bar (`Modes [F7]`, `Politics [F8]`,
/// `Replay [F9]`) positioned strictly below the `38px` top bar and above the `74px` modal overlay.
#[allow(deprecated)]
pub fn setup_modal_parity_toggle_bar(mut commands: Commands) {
    commands
        .spawn((
            ModalParityToggleBarMarker,
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(12.0),
                top: Val::Px(46.0),
                height: Val::Px(24.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                flex_shrink: 0.0,
                display: Display::None,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            ZIndex(61),
        ))
        .with_children(|bar| {
            for (tab, label) in [
                (ModalParityTab::Modes, "Modes [F7]"),
                (ModalParityTab::Politics, "Politics [F8]"),
                (ModalParityTab::Replay, "Replay [F9]"),
            ] {
                bar.spawn((
                    ModalParityToggleButtonMarker(tab),
                    bevy::ui::Interaction::default(),
                    Node {
                        height: Val::Px(22.0),
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_CARD),
                    BorderColor::all(COLOR_BORDER_MUTED),
                ))
                .with_children(|btn| {
                    spawn_label(btn, label, 9.0, COLOR_TEXT);
                });
            }
        });
}

/// Spawns the dedicated, initially hidden overlay root node inside `ArenaBevyGuiPlugin`.
pub fn setup_modal_parity_overlay_root(mut commands: Commands) {
    commands.spawn((
        ModalParityOverlayRootMarker,
        ModalParitySyncedTab(None),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            top: Val::Px(74.0),
            width: Val::Px(340.0),
            max_width: Val::Percent(92.0),
            display: Display::None,
            flex_direction: FlexDirection::Column,
            overflow: Overflow::clip(),
            ..Default::default()
        },
        ZIndex(60),
    ));
}

/// Emits [`ModalParityAction::ToggleModal`] on `F7` (`Modes`), `F8` (`Politics`), or `F9` (`Replay`).
pub fn modal_parity_toggle_hotkey_system(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    mut writer: MessageWriter<ModalParityAction>,
) {
    let Some(keys) = keys else {
        return;
    };
    if keys.just_pressed(KeyCode::F7) {
        writer.write(ModalParityAction::ToggleModal(ModalParityTab::Modes));
    }
    if keys.just_pressed(KeyCode::F8) {
        writer.write(ModalParityAction::ToggleModal(ModalParityTab::Politics));
    }
    if keys.just_pressed(KeyCode::F9) {
        writer.write(ModalParityAction::ToggleModal(ModalParityTab::Replay));
    }
}

/// Emits [`ModalParityAction::ToggleModal`] when any toggle bar button is clicked/pressed.
///
/// Deduplicates per entity within a frame so simultaneous `Added<Pressed>` and
/// `Changed<Interaction::Pressed>` transitions never toggle a modal open and closed at once.
#[allow(deprecated)]
pub fn modal_parity_toggle_button_system(
    pressed_q: Query<(Entity, &ModalParityToggleButtonMarker), Added<Pressed>>,
    interacted_q: Query<
        (
            Entity,
            &ModalParityToggleButtonMarker,
            &bevy::ui::Interaction,
        ),
        Changed<bevy::ui::Interaction>,
    >,
    mut writer: MessageWriter<ModalParityAction>,
) {
    let mut emitted = Vec::new();
    for (entity, marker) in &pressed_q {
        emitted.push(entity);
        writer.write(ModalParityAction::ToggleModal(marker.0));
    }
    for (entity, marker, interaction) in &interacted_q {
        if matches!(*interaction, bevy::ui::Interaction::Pressed) && !emitted.contains(&entity) {
            emitted.push(entity);
            writer.write(ModalParityAction::ToggleModal(marker.0));
        }
    }
}

/// Emits [`ModalParityAction::CloseAllModals`] when `Escape` is pressed.
pub fn modal_parity_escape_hotkey_system(
    keys: Option<Res<ButtonInput<KeyCode>>>,
    state: Res<DesktopModalParityState>,
    mut writer: MessageWriter<ModalParityAction>,
) {
    let Some(keys) = keys else {
        return;
    };
    if state.open_modal.is_some() && keys.just_pressed(KeyCode::Escape) {
        writer.write(ModalParityAction::CloseAllModals);
    }
}

/// Pure screen-aware layout for the compact toggle bar and modal parity overlay root.
///
/// Returns `(bar_display, bar_top_px, overlay_top_px)`:
/// - `MainMenu`: hidden (`Display::None`) to clear the decorative `ELYSIAN FIELDS` watermark
///   while `F7`/`F8`/`F9`/`Escape` hotkeys remain active; overlay anchor stays at `y = 74px`.
/// - `LiveTabletop`: visible at `y = 86px` (strictly below the banter ticker at `y = 54..80`),
///   overlay at `y = 114px`.
/// - `Deckbuilder`, `MultiplayerLobby`, `MulliganModal`, and all other screens: bar hidden
///   (`Display::None`) to eliminate header/button overlap while hotkeys remain active.
#[must_use]
pub const fn modal_parity_layout_for_screen(screen: ArenaScreen) -> (Display, f32, f32) {
    match screen {
        ArenaScreen::LiveTabletop => (Display::Flex, 86.0, 114.0),
        _ => (Display::None, 46.0, 74.0),
    }
}

/// Synchronizes [`DesktopModalParityState`] and active [`ArenaScreen`] layout into
/// [`ModalParityToggleBarMarker`] and [`ModalParityOverlayRootMarker`].
///
/// Leaves zero child entities and `Display::None` when no modal is open, enforcing mutual
/// exclusion (`<= 1` open) and zero `B0004` hierarchy warnings.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn sync_modal_parity_overlay_system(
    mut commands: Commands,
    state: Res<DesktopModalParityState>,
    session: Option<Res<ArenaGuiSessionResource>>,
    mut bar_q: Query<
        &mut Node,
        (
            With<ModalParityToggleBarMarker>,
            Without<ModalParityOverlayRootMarker>,
        ),
    >,
    mut root_q: Query<
        (Entity, &mut Node, &mut ModalParitySyncedTab),
        (
            With<ModalParityOverlayRootMarker>,
            Without<ModalParityToggleBarMarker>,
        ),
    >,
    mut btn_q: Query<(&ModalParityToggleButtonMarker, &mut BorderColor)>,
    children_q: Query<&Children>,
) {
    let screen = session
        .as_ref()
        .map_or(ArenaScreen::MainMenu, |s| s.gui.screen);
    let (bar_display, bar_top_px, overlay_top_px) = modal_parity_layout_for_screen(screen);

    for mut bar_node in &mut bar_q {
        bar_node.display = bar_display;
        bar_node.left = Val::Px(12.0);
        bar_node.top = Val::Px(bar_top_px);
    }

    let Ok((root_entity, mut node, mut synced)) = root_q.single_mut() else {
        return;
    };
    node.left = Val::Px(12.0);
    node.top = Val::Px(overlay_top_px);

    if !state.is_changed() && synced.0 == state.open_modal {
        return;
    }
    for (marker, mut border) in &mut btn_q {
        *border = BorderColor::all(if state.open_modal == Some(marker.0) {
            COLOR_GOLD
        } else {
            COLOR_BORDER_MUTED
        });
    }
    if let Ok(children) = children_q.get(root_entity) {
        for child in children.iter() {
            commands.entity(*child).despawn();
        }
    }
    synced.0 = state.open_modal;
    if state.open_modal.is_some() {
        node.display = Display::Flex;
        commands.entity(root_entity).with_children(|root| {
            spawn_open_modal_parity_panel(root, &state);
        });
    } else {
        node.display = Display::None;
    }
}

/// Spawns the active modal parity panel ONLY when [`DesktopModalParityState::open_modal`] is `Some`.
///
/// Renders zero nodes when no modal is open, enforcing strict mutual exclusion (`<= 1` open).
pub fn spawn_open_modal_parity_panel(
    parent: &mut ChildSpawnerCommands,
    state: &DesktopModalParityState,
) {
    let Some(tab) = state.open_modal else {
        return;
    };
    let mut scoped = state.clone();
    scoped.active_tab = tab;
    spawn_modal_parity_panel(parent, &scoped);
}

/// Marker on the root container emitted by [`spawn_modal_parity_panel`].
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityRootMarker;

/// Marker on the modal parity header bar.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityHeaderMarker;

/// Marker on the `Modes` (`Draft/Story/Weather`) panel container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityModesPanelMarker;

/// Marker on the `Politics` (`Truce/Goad/Monarch/Ante`) panel container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityPoliticsPanelMarker;

/// Marker on the `Replay` (`T1..=T8`) panel container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityReplayPanelMarker;

/// Marker on the `Spoiler Firewall: Active` badge inside the `Modes` panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParitySpoilerBadgeMarker;

/// Marker on the `Starter Decks Protected` badge inside the `Politics` panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityStarterProtectionBadgeMarker;

/// Marker on the `Hidden Info Redacted` badge inside the `Replay` panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModalParityRedactedBadgeMarker;

/// Spawns the headless-safe desktop modal parity panel for the active tab.
///
/// Every parent/child container carries `Node` so zero Bevy `B0004` hierarchy warnings are emitted.
pub fn spawn_modal_parity_panel(
    parent: &mut ChildSpawnerCommands,
    state: &DesktopModalParityState,
) {
    parent
        .spawn((
            ModalParityRootMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(10.0)),
                row_gap: Val::Px(8.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_DRAWER),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|root| {
            root.spawn((
                ModalParityHeaderMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    flex_shrink: 0.0,
                    ..Default::default()
                },
            ))
            .with_children(|hdr| {
                spawn_label(
                    hdr,
                    format!("Modal Parity: {}", state.active_tab.label()),
                    12.0,
                    COLOR_GOLD,
                );
                spawn_label(hdr, "Modes | Politics | Replay", 9.0, COLOR_TEXT_MUTED);
            });

            match state.active_tab {
                ModalParityTab::Modes => spawn_modes_section(root, &state.modes),
                ModalParityTab::Politics => spawn_politics_section(root, &state.politics),
                ModalParityTab::Replay => spawn_replay_section(root, &state.replay),
            }
        });
}

fn spawn_modes_section(parent: &mut ChildSpawnerCommands, modes: &ModesModalState) {
    parent
        .spawn((
            ModalParityModesPanelMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(5.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_SAPPHIRE),
        ))
        .with_children(|panel| {
            let draft_status = if modes.draft_complete {
                "Complete"
            } else {
                "Active"
            };
            spawn_label(
                panel,
                format!(
                    "Draft: {} | Seat {}/{} | {}",
                    modes.draft_code(),
                    modes.draft_active_seat.saturating_add(1),
                    DRAFT_SEAT_COUNT,
                    draft_status
                ),
                10.0,
                COLOR_TEXT,
            );
            spawn_label(
                panel,
                format!(
                    "Story Campaign: Chapter {}/{}",
                    modes.story_chapter, STORY_CHAPTER_COUNT
                ),
                10.0,
                COLOR_TEXT,
            );
            panel
                .spawn((
                    ModalParitySpoilerBadgeMarker,
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_CARD),
                    BorderColor::all(if modes.spoiler_firewall_active {
                        COLOR_EMERALD
                    } else {
                        COLOR_AMBER
                    }),
                ))
                .with_children(|badge| {
                    let (text, color) = if modes.spoiler_firewall_active {
                        ("Spoiler Firewall: Active", COLOR_EMERALD)
                    } else {
                        ("Spoiler Firewall: Off", COLOR_AMBER)
                    };
                    spawn_label(badge, text, 9.0, color);
                });
            spawn_label(
                panel,
                format!(
                    "Weather: {} | Thunder Delay: {} ms ({} m)",
                    modes.wetness_tier.label(),
                    modes.thunder_delay_ms(),
                    modes.thunder_distance_m
                ),
                10.0,
                COLOR_SAPPHIRE,
            );
            spawn_inner_button_row(panel, |row| {
                spawn_modal_inner_action_button(
                    row,
                    "Pick Card",
                    ModalParityAction::DraftAdvancePick,
                    COLOR_SAPPHIRE,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Reset Draft",
                    ModalParityAction::DraftReset,
                    COLOR_BORDER_MUTED,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Next Chapter",
                    ModalParityAction::StoryNextChapter,
                    COLOR_EMERALD,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Strike Lightning",
                    ModalParityAction::WeatherStrikeLightning,
                    COLOR_GOLD,
                );
            });
        });
}

fn spawn_politics_section(parent: &mut ChildSpawnerCommands, politics: &PoliticsModalState) {
    parent
        .spawn((
            ModalParityPoliticsPanelMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(5.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|panel| {
            let monarch_label = match politics.monarch_holder {
                Some(seat) => format!(
                    "Monarch: P{} ({}/1 Active)",
                    seat.saturating_add(1),
                    politics.active_monarch_count()
                ),
                None => "Monarch: Unclaimed (0/1 Active)".to_owned(),
            };
            spawn_label(panel, monarch_label, 10.0, COLOR_GOLD);

            for seat in 0..POLITICS_SEAT_COUNT {
                let truce = politics.truce_turns_remaining[seat];
                let truce_label = if truce == 0 {
                    "Expired".to_owned()
                } else {
                    format!("{truce}t")
                };
                let goad_label = if politics.goaded_seats[seat] {
                    "Goaded"
                } else {
                    "Clear"
                };
                spawn_label(
                    panel,
                    format!(
                        "Seat P{} | Truce: {} | {}",
                        seat + 1,
                        truce_label,
                        goad_label
                    ),
                    9.5,
                    COLOR_TEXT,
                );
            }

            let ante_label = if politics.ante_escrow_enabled {
                "Ante Escrow: ON"
            } else {
                "Ante Escrow: OFF"
            };
            spawn_label(panel, ante_label, 9.5, COLOR_AMBER);
            panel
                .spawn((
                    ModalParityStarterProtectionBadgeMarker,
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_CARD),
                    BorderColor::all(COLOR_EMERALD),
                ))
                .with_children(|badge| {
                    spawn_label(badge, "Starter Decks Protected", 9.0, COLOR_EMERALD);
                });
            let next_target = (politics.local_seat.saturating_add(1)) % (POLITICS_SEAT_COUNT as u8);
            for deal in &politics.deals {
                spawn_label(
                    panel,
                    format!(
                        "Deal #{}: P{}->P{} ({}t) [{}]",
                        deal.deal_id,
                        deal.from_seat.saturating_add(1),
                        deal.target_seat.saturating_add(1),
                        deal.turns,
                        deal.status.label()
                    ),
                    9.0,
                    match deal.status {
                        PoliticsDealStatus::Pending => COLOR_AMBER,
                        PoliticsDealStatus::Accepted => COLOR_EMERALD,
                        PoliticsDealStatus::Rejected => COLOR_CRIMSON,
                    },
                );
                if deal.status == PoliticsDealStatus::Pending
                    && deal.target_seat == politics.local_seat
                {
                    let did = deal.deal_id;
                    spawn_inner_button_row(panel, |row| {
                        spawn_modal_inner_action_button(
                            row,
                            "Accept Deal",
                            ModalParityAction::PoliticsAcceptDeal { deal_id: did },
                            COLOR_EMERALD,
                        );
                        spawn_modal_inner_action_button(
                            row,
                            "Reject Deal",
                            ModalParityAction::PoliticsRejectDeal { deal_id: did },
                            COLOR_CRIMSON,
                        );
                    });
                }
            }
            spawn_inner_button_row(panel, |row| {
                spawn_modal_inner_action_button(
                    row,
                    &format!("Propose Truce (P{})", next_target.saturating_add(1)),
                    ModalParityAction::PoliticsProposeDeal {
                        target_seat: next_target,
                        turns: 2,
                    },
                    COLOR_EMERALD,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Add Truce",
                    ModalParityAction::PoliticsAddTruce,
                    COLOR_SAPPHIRE,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Tick Truce",
                    ModalParityAction::PoliticsTickTruceTurn,
                    COLOR_BORDER_MUTED,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Toggle Goad",
                    ModalParityAction::PoliticsToggleGoad { seat: 0 },
                    COLOR_AMBER,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Transfer Crown",
                    ModalParityAction::PoliticsTransferCrownNext,
                    COLOR_GOLD,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Toggle Ante",
                    ModalParityAction::PoliticsToggleAnteEscrow,
                    COLOR_EMERALD,
                );
            });
        });
}

fn spawn_replay_section(parent: &mut ChildSpawnerCommands, replay: &ReplayModalState) {
    parent
        .spawn((
            ModalParityReplayPanelMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(5.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|panel| {
            spawn_label(
                panel,
                format!(
                    "Replay Scrubber: {} / T{} | {} | {}",
                    replay.turn_label(),
                    REPLAY_MAX_TURN,
                    replay.transport_label(),
                    replay.speed.label()
                ),
                10.0,
                COLOR_TEXT,
            );
            panel
                .spawn((
                    ModalParityRedactedBadgeMarker,
                    Node {
                        padding: UiRect::axes(Val::Px(6.0), Val::Px(2.0)),
                        border: UiRect::all(Val::Px(1.0)),
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_CARD),
                    BorderColor::all(if replay.hidden_info_redacted {
                        COLOR_EMERALD
                    } else {
                        COLOR_AMBER
                    }),
                ))
                .with_children(|badge| {
                    let (text, color) = if replay.hidden_info_redacted {
                        ("Hidden Info Redacted", COLOR_EMERALD)
                    } else {
                        ("Hidden Info Exposed", COLOR_AMBER)
                    };
                    spawn_label(badge, text, 9.0, color);
                });
            spawn_inner_button_row(panel, |row| {
                spawn_modal_inner_action_button(
                    row,
                    "Step Back",
                    ModalParityAction::ReplayStepBack,
                    COLOR_BORDER_MUTED,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Step Next",
                    ModalParityAction::ReplayStepNext,
                    COLOR_SAPPHIRE,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Play/Pause",
                    ModalParityAction::ReplayTogglePlaying,
                    COLOR_EMERALD,
                );
                spawn_modal_inner_action_button(
                    row,
                    "Cycle Speed",
                    ModalParityAction::ReplayCycleSpeed,
                    COLOR_GOLD,
                );
            });
        });
}
