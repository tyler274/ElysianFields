//! Collapsible Untapped.gg-style Odds & Public-Only Opponent Tracker side-rail
//! (`ef-tabletop-hud-ux::odds_overlay`) paired with the compact HSR Persona &
//! Dynamic Aeon Aha Narrator ticker strip (`ef-live-ai-director` + `ef-voice-emote-director`).
//!
//! Design invariants:
//! - `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-ASCII UI text.
//! - Odds side-rail starts **collapsed** (`OverlayMode::Collapsed`) so existing `1280px` and
//!   `1440x900` zero-overflow guarantees stay intact.
//! - Opponent tracker ingests **strictly public** zones (battlefield, graveyard, exile,
//!   command zone, stack, revealed) and never inspects or leaks hidden hands or libraries.
//! - Offline-first `DeterministicPersonaFallback` (0 ms) feeds `route_dynamic_narration`,
//!   preserving the Commercial fallback narrator UUID `00613a3b-6460-4b4c-81df-13b06418310e`
//!   and enforcing the strict spoiler firewall.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::resource::Resource;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, JustifyContent, Node, Overflow,
    UiRect, Val,
};
use ef_arena_gui_state::{CombatStepMode, GuiCardView, GuiTableView, OpponentPanelView};
use ef_commander_dedicated_server::SeatDecklistView;
use ef_commander_live_session::{CommanderDeckBlueprint, RedactedTableSnapshot};
use ef_format_ruleset_engine::DecklistVisibility;
use ef_live_ai_director::{
    DeterministicPersonaFallback, HsrPersonaId, LocalLlmConfig, PersonaDirective, PersonaGameEvent,
    PersonaTurnPrompt, contains_spoiler_leak as director_contains_spoiler_leak,
    request_persona_directive,
};
use ef_mtg_bot_ai::probability::{
    CardCategory, DecklistVisibilityMode, OpenDecklistCard, OpponentSeenTracker, PublicZoneSource,
    format_bps_percent,
};
use ef_mtg_deckbuilder::DeckList;
use ef_mtg_rules::{CardKind, ObjectId, PlayerId};
use ef_tabletop_hud_ux::{
    HudDockSide, OddsOverlayRequest, OddsOverlayViewModel, OpponentPublicSeatState,
    OverlayCardInput, OverlayMode, VIEWPORT_1280X720, ViewportSize,
};
use ef_voice_emote_director::{
    DirectedAudioCue, DistributionProfile, DynamicNarrationContext, FALLBACK_VOICE_ID,
    PersonaDirectiveMirror, VoiceEventKind, contains_spoiler_leak as voice_contains_spoiler_leak,
    route_dynamic_narration,
};

use crate::ui::{
    ArenaButtonAction, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD, COLOR_EMERALD,
    COLOR_GLASS_DRAWER, COLOR_GOLD, COLOR_PANEL_ALT, COLOR_SAPPHIRE, COLOR_TEAL, COLOR_TEXT,
    COLOR_TEXT_MUTED, spawn_compact_pill_padded, spawn_label,
};

/// Canonical Commercial Aeon Aha narrator fallback UUID preserved across all builds.
pub const COMMERCIAL_NARRATOR_FALLBACK_UUID: &str = FALLBACK_VOICE_ID;

/// Width in pixels of the expanded Odds & Opponent Tracker side-rail.
pub const ODDS_SIDE_RAIL_WIDTH_PX: f32 = 264.0;

/// Default deterministic seed for persona banter and narrator variant selection.
pub const DEFAULT_PERSONA_SEED: u64 = 0x0047_3937_0000_073d;

/// Maximum number of retained character banter toast entries (never crowds tabletop cards).
pub const MAX_BANTER_HISTORY_LEN: usize = 3;

/// Number of mana-curve histogram buckets rendered in the Odds panel (`0, 1, 2, 3, 4, 5, 6+`).
pub const MANA_CURVE_BUCKET_COUNT: usize = 7;

/// Maximum visual pip glyphs rendered per mana-curve bucket inside the `264px` rail.
pub const MAX_MANA_CURVE_PIP_COUNT: usize = 6;

/// Marker component tagging the compact top-bar `[Odds]` toggle button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsToggleButtonMarker;

/// Marker component tagging the expanded Odds & Opponent Tracker side-rail root.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsSideRailRootMarker;

/// Marker component tagging the `Deck` / `Opp` mode tabs inside the Odds rail.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsTabButtonMarker(pub OverlayMode);

/// Marker component tagging the scrollable content body of the expanded Odds rail.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsRailBodyMarker;

/// Marker component tagging a public-only opponent row inside the `OpponentSeen` tab.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsOpponentSeatRowMarker(pub u8);

/// Marker component tagging the compact HSR Persona & Aeon Aha narrator ticker strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaNarratorTickerMarker;

/// Marker component tagging the active speaker badge text in the ticker strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaNarratorSpeakerTextMarker;

/// Marker component tagging the pure-ASCII spoken line text in the ticker strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaNarratorLineTextMarker;

/// Marker component tagging the button that cycles through all 10 HSR personas.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaCycleButtonMarker;

/// Marker component tagging the button that toggles Commercial / NonCommercial voice routing.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaProfileToggleButtonMarker;

/// Marker component tagging the Land / Removal / Wincon percentage summary row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsWinconSummaryMarker;

/// Marker component tagging the pure-ASCII mana-curve pip strip inside `MyDeckOdds`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OddsManaCurveStripMarker;

/// Marker component tagging the button that hides/shows the banter toast strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BanterStripToggleButtonMarker;

/// Marker component tagging the bounded history count badge (`n/3`) in the banter strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BanterHistoryBadgeMarker;

/// Pure integer mana-curve bucket surfaced inside the collapsible Odds panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ManaCurvePipBucket {
    /// Mana value bucket (`0..=5`, with `6` representing `6+`).
    pub mana_value: u32,
    /// Remaining copies in the local viewer's library at this mana value.
    pub copies_remaining: u32,
    /// Clamped pure-ASCII pip count (`0..=MAX_MANA_CURVE_PIP_COUNT`).
    pub pip_count: usize,
}

/// Lazily cached draw-odds summary computed strictly from the local viewer's library.
///
/// All probabilities are integer basis points clamped to `0..=10_000` (`0.0%..=100.0%`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawOddsHudSummary {
    /// Remaining card count in the local viewer's library.
    pub remaining_library: u32,
    /// Probability (bps) of drawing a land on the next draw (`0..=10_000`).
    pub land_draw_bps: u32,
    /// Probability (bps) of drawing removal on the next draw (`0..=10_000`).
    pub removal_draw_bps: u32,
    /// Probability (bps) of drawing a threat/wincon on the next draw (`0..=10_000`).
    pub wincon_draw_bps: u32,
    /// Pure-ASCII mana-curve pip buckets (`0, 1, 2, 3, 4, 5, 6+`).
    pub curve_pips: [ManaCurvePipBucket; MANA_CURVE_BUCKET_COUNT],
}

/// Bounded pure-ASCII banter toast entry retained for display/audit without crowding cards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanterToastEntry {
    /// Pure-ASCII speaker tag.
    pub speaker: String,
    /// Pure-ASCII narration/banter line.
    pub line: String,
    /// Active narrator voice UUID (Commercial fallback preserved).
    pub voice_id: String,
    /// `true` when fallback narrator routing was applied.
    pub fallback_applied: bool,
}

/// Public-safe decklist validation metadata for a single seat displayed in the `[Odds]` rail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatDecklistMeta {
    /// Whether the host server validated this seat's decklist against the active effective ruleset.
    pub deck_validated: bool,
    /// Total active card count (`commander + companion + mainboard`).
    pub deck_card_count: usize,
    /// Optional custom deck name (always `None` when redacted under `Closed`).
    pub custom_deck_name: Option<String>,
    /// `true` when this seat's decklist details are hidden from the local viewer.
    pub decklist_redacted: bool,
}

/// Bevy ECS resource managing the collapsible Odds & Opponent Tracker side-rail and the
/// compact HSR Persona & Dynamic Aeon Aha narrator ticker strip.
#[derive(Resource, Debug, Clone)]
pub struct OddsPersonaHudResource {
    /// Active overlay mode; defaults to [`OverlayMode::Collapsed`].
    pub overlay_mode: OverlayMode,
    /// Horizontal viewport docking edge (`Right` default).
    pub dock_side: HudDockSide,
    /// Reference viewport used for `ef-tabletop-hud-ux` layout computation.
    pub viewport: ViewportSize,
    /// Active peer/bot decklist visibility policy (`Closed` default).
    pub decklist_visibility: DecklistVisibility,
    /// Per-seat validation and count metadata (redacted names omitted when `Closed`).
    pub seat_decklist_meta: BTreeMap<u8, SeatDecklistMeta>,
    /// Baseline local decklist cards used to compute remaining library draw odds.
    pub local_deck_baseline: Vec<OverlayCardInput>,
    /// Public-only opponent seen-cards tracker (never contains hidden hand/library cards).
    pub opponent_tracker: OpponentSeenTracker,
    /// Per-opponent trackers initialized via `OpponentSeenTracker::from_open_decklist`
    /// strictly when [`DecklistVisibility::Open`] is active. Always empty when `Closed`.
    open_opponent_trackers: BTreeMap<u8, OpponentSeenTracker>,
    /// Latest validated open opponent decklist entries. Always empty when `Closed`.
    open_opponent_decklists: BTreeMap<u8, Vec<OpenDecklistCard>>,
    /// Latest computed `ef-tabletop-hud-ux` view-model snapshot.
    pub odds_view_model: Option<OddsOverlayViewModel>,
    /// Active HSR character persona (cycles across all 10 [`HsrPersonaId::ALL`]).
    pub active_persona: HsrPersonaId,
    /// Active licensing profile (`Commercial` default preserves fallback UUID).
    pub distribution_profile: DistributionProfile,
    /// Latest validated 0 ms offline persona directive.
    pub latest_directive: PersonaDirective,
    /// Latest routed Aeon Aha / persona audio cue.
    pub latest_cue: DirectedAudioCue,
    /// Deterministic seed for cue selection.
    pub seed: u64,
    /// Whether the compact ticker strip is displayed on Live Tabletop.
    pub ticker_visible: bool,
    /// Whether reduced-motion mode suppresses animated banter strip transitions.
    pub reduced_motion: bool,
    /// Bounded recent banter toast history (`len <= MAX_BANTER_HISTORY_LEN`).
    pub banter_history: VecDeque<BanterToastEntry>,
    /// Lazily cached viewer-only draw-odds summary (invalidated when deck baseline changes).
    cached_draw_summary: Option<DrawOddsHudSummary>,
    /// Last tracked turn number for reactive banter/narration updates.
    last_turn_number: u32,
    /// Last tracked priority seat for reactive banter/narration updates.
    last_priority_seat: u8,
    /// Last tracked combat mode for reactive banter/narration updates.
    last_combat_mode: CombatStepMode,
    /// Last tracked commander tax for tax-spike narration.
    last_commander_tax: u8,
    /// Last tracked max token count for 100K explosion narration.
    last_token_count: u32,
    /// Last tracked stack length for reactive banter updates.
    last_stack_len: usize,
    /// Deck name associated with the currently loaded `local_deck_baseline`.
    loaded_deck_name: String,
    /// Tracks whether at least one tabletop sync has occurred.
    has_synced: bool,
}

impl Default for OddsPersonaHudResource {
    fn default() -> Self {
        let active_persona = HsrPersonaId::Stelle;
        let distribution_profile = DistributionProfile::Commercial;
        let seed = DEFAULT_PERSONA_SEED;
        let prompt = PersonaTurnPrompt {
            character: active_persona,
            turn_number: 1,
            board_summary: "Opening tabletop ready.".to_owned(),
            outs_bps: 1_500,
            recent_event: PersonaGameEvent::StandardTurn,
            commander_tax: 0,
            token_count: 0,
            seed,
        };
        let latest_directive = request_persona_directive(
            &DeterministicPersonaFallback,
            &LocalLlmConfig::default(),
            &prompt,
        );
        let latest_cue = route_dynamic_narration(&DynamicNarrationContext {
            base_event: VoiceEventKind::MulliganKeep,
            topdeck_out_bps: None,
            token_count: 0,
            commander_tax: 0,
            pvpve_betrayal: false,
            distribution_profile,
            persona_directive: Some(mirror_persona_directive(active_persona, &latest_directive)),
            seed,
        });

        let initial_speaker =
            scrub_pure_ascii_no_spoiler(&if latest_cue.speaker_id == "aha_narrator" {
                format!("[AHA | {}]", active_persona.display_name())
            } else {
                format!("[{}]", active_persona.display_name())
            });
        let initial_line = scrub_pure_ascii_no_spoiler(&format!(
            "{} {}",
            latest_cue.omnivoice_tag, latest_cue.line
        ));
        let mut banter_history = VecDeque::with_capacity(MAX_BANTER_HISTORY_LEN);
        banter_history.push_back(BanterToastEntry {
            speaker: initial_speaker,
            line: initial_line,
            voice_id: latest_cue.voice_id.clone(),
            fallback_applied: latest_cue.fallback_applied,
        });

        Self {
            overlay_mode: OverlayMode::Collapsed,
            dock_side: HudDockSide::Right,
            viewport: VIEWPORT_1280X720,
            decklist_visibility: DecklistVisibility::Closed,
            seat_decklist_meta: BTreeMap::new(),
            local_deck_baseline: Vec::new(),
            opponent_tracker: OpponentSeenTracker::new(),
            open_opponent_trackers: BTreeMap::new(),
            open_opponent_decklists: BTreeMap::new(),
            odds_view_model: None,
            active_persona,
            distribution_profile,
            latest_directive,
            latest_cue,
            seed,
            ticker_visible: true,
            reduced_motion: false,
            banter_history,
            cached_draw_summary: None,
            last_turn_number: 0,
            last_priority_seat: u8::MAX,
            last_combat_mode: CombatStepMode::None,
            last_commander_tax: 0,
            last_token_count: 0,
            last_stack_len: 0,
            loaded_deck_name: String::new(),
            has_synced: false,
        }
    }
}

impl OddsPersonaHudResource {
    /// Returns `true` when the collapsible Odds & Opponent Tracker side-rail is expanded.
    #[must_use]
    pub const fn is_rail_expanded(&self) -> bool {
        !matches!(self.overlay_mode, OverlayMode::Collapsed)
    }

    /// Toggles the side-rail between `Collapsed` and `MyDeckOdds` (default expanded tab).
    pub fn toggle_odds_rail(&mut self) {
        self.overlay_mode = match self.overlay_mode {
            OverlayMode::Collapsed => OverlayMode::MyDeckOdds,
            OverlayMode::MyDeckOdds | OverlayMode::OpponentSeen => OverlayMode::Collapsed,
        };
        self.recompute_view_model_mode();
    }

    /// Sets the explicit overlay mode and recomputes the cached view-model layout/digest.
    pub fn set_overlay_mode(&mut self, mode: OverlayMode) {
        self.overlay_mode = mode;
        self.recompute_view_model_mode();
    }

    /// Cycles `Collapsed -> MyDeckOdds -> OpponentSeen -> Collapsed`.
    pub fn cycle_overlay_mode(&mut self) {
        self.overlay_mode = self.overlay_mode.cycle_next();
        self.recompute_view_model_mode();
    }

    /// Replaces the baseline local decklist used to derive remaining library counts.
    pub fn set_local_deck_baseline(&mut self, deck_name: &str, entries: Vec<OverlayCardInput>) {
        self.loaded_deck_name = scrub_pure_ascii_no_spoiler(deck_name);
        self.local_deck_baseline = entries;
        self.cached_draw_summary = None;
    }

    /// Toggles visibility of the character banter / narrator toast strip and returns the new state.
    pub fn toggle_banter_ticker(&mut self) -> bool {
        self.ticker_visible = !self.ticker_visible;
        self.ticker_visible
    }

    /// Explicitly sets whether the character banter / narrator toast strip is visible.
    pub fn set_banter_ticker_visible(&mut self, visible: bool) {
        self.ticker_visible = visible;
    }

    /// Updates reduced-motion preference for the banter strip.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
    }

    /// Returns `false` when reduced-motion mode disables animated banter transitions.
    #[must_use]
    pub const fn banter_animation_enabled(&self) -> bool {
        !self.reduced_motion
    }

    /// Appends a pure-ASCII, spoiler-scrubbed banter toast entry, evicting oldest entries so
    /// [`Self::banter_history`] never exceeds [`MAX_BANTER_HISTORY_LEN`].
    pub fn push_banter_entry(
        &mut self,
        speaker: &str,
        line: &str,
        voice_id: &str,
        fallback_applied: bool,
    ) {
        let entry = BanterToastEntry {
            speaker: scrub_pure_ascii_no_spoiler(speaker),
            line: scrub_pure_ascii_no_spoiler(line),
            voice_id: scrub_pure_ascii_no_spoiler(voice_id),
            fallback_applied,
        };
        while self.banter_history.len() >= MAX_BANTER_HISTORY_LEN {
            self.banter_history.pop_front();
        }
        self.banter_history.push_back(entry);
    }

    /// Returns the lazily cached viewer-only [`DrawOddsHudSummary`], computing and caching it
    /// on first request or after deck baseline / table invalidation.
    pub fn draw_odds_summary(&mut self) -> DrawOddsHudSummary {
        if let Some(cached) = self.cached_draw_summary.as_ref() {
            return cached.clone();
        }
        let summary = self.compute_draw_odds_summary();
        self.cached_draw_summary = Some(summary.clone());
        summary
    }

    /// Read-only access to the currently cached [`DrawOddsHudSummary`], if available.
    #[must_use]
    pub fn cached_draw_odds_summary(&self) -> Option<&DrawOddsHudSummary> {
        self.cached_draw_summary.as_ref()
    }

    /// Computes a bounded, viewer-only [`DrawOddsHudSummary`] purely from integer basis points.
    ///
    /// Never reads opponent decklists or hidden library ordering.
    #[must_use]
    pub fn compute_draw_odds_summary(&self) -> DrawOddsHudSummary {
        let mut remaining_library = 0_u32;
        let mut land_draw_bps = 0_u32;
        let mut removal_draw_bps = 0_u32;
        let mut wincon_draw_bps = 0_u32;
        let mut bucket_copies = [0_u32; MANA_CURVE_BUCKET_COUNT];

        if let Some(vm) = self.odds_view_model.as_ref() {
            remaining_library = vm.my_deck_odds.remaining_library;
            for bar in &vm.my_deck_odds.category_bars {
                let bps = bar.draw_one_bps.min(10_000);
                match bar.category {
                    CardCategory::Land => land_draw_bps = bps,
                    CardCategory::Removal => removal_draw_bps = bps,
                    CardCategory::Threat => wincon_draw_bps = bps,
                    _ => {}
                }
            }
            for row in &vm.my_deck_odds.cards_by_mv {
                let idx = usize::try_from(row.mana_value)
                    .unwrap_or(MANA_CURVE_BUCKET_COUNT - 1)
                    .min(MANA_CURVE_BUCKET_COUNT - 1);
                bucket_copies[idx] = bucket_copies[idx].saturating_add(row.copies_remaining);
            }
        }

        let max_copies = bucket_copies.iter().copied().max().unwrap_or(0);
        let curve_pips = std::array::from_fn(|idx| {
            let copies = bucket_copies[idx];
            let pip_count = if copies == 0 || max_copies == 0 {
                0
            } else {
                let scaled = (u64::from(copies) * (MAX_MANA_CURVE_PIP_COUNT as u64))
                    .div_ceil(u64::from(max_copies));
                usize::try_from(scaled)
                    .unwrap_or(MAX_MANA_CURVE_PIP_COUNT)
                    .clamp(1, MAX_MANA_CURVE_PIP_COUNT)
            };
            ManaCurvePipBucket {
                mana_value: u32::try_from(idx).unwrap_or(6),
                copies_remaining: copies,
                pip_count,
            }
        });

        DrawOddsHudSummary {
            remaining_library,
            land_draw_bps,
            removal_draw_bps,
            wincon_draw_bps,
            curve_pips,
        }
    }

    /// Pure-ASCII visibility banner rendered at the top of the `Opp` tab in the `[Odds]` rail.
    #[must_use]
    pub const fn opponent_rail_header_label(&self) -> &'static str {
        match self.decklist_visibility {
            DecklistVisibility::Closed => "Decklists: HIDDEN (Public Zones Only)",
            DecklistVisibility::Open => "Decklists: OPEN",
        }
    }

    /// Updates the active decklist visibility policy, failing closed by purging all cached
    /// open opponent decklists and trackers whenever `visibility` becomes `Closed`.
    pub fn set_decklist_visibility(&mut self, visibility: DecklistVisibility) {
        self.decklist_visibility = visibility;
        if visibility == DecklistVisibility::Closed {
            self.purge_open_opponent_data();
            for meta in self.seat_decklist_meta.values_mut() {
                if meta.decklist_redacted {
                    meta.custom_deck_name = None;
                }
            }
        }
    }

    /// Toggles [`DecklistVisibility`] between `Closed` and `Open` and returns the new state.
    pub fn toggle_decklist_visibility(&mut self) -> DecklistVisibility {
        let next = match self.decklist_visibility {
            DecklistVisibility::Closed => DecklistVisibility::Open,
            DecklistVisibility::Open => DecklistVisibility::Closed,
        };
        self.set_decklist_visibility(next);
        next
    }

    /// Replaces the open opponent decklist breakdown governed by `visibility`.
    ///
    /// Fails closed: under [`DecklistVisibility::Closed`], `seat_lists` is discarded completely
    /// and all open trackers are cleared so zero unplayed opponent card names remain in the
    /// view model. Under [`DecklistVisibility::Open`], builds each seat tracker via
    /// [`OpponentSeenTracker::from_open_decklist`] and replays known public observations into it.
    pub fn sync_open_opponent_decklists(
        &mut self,
        visibility: DecklistVisibility,
        seat_lists: BTreeMap<u8, Vec<OpenDecklistCard>>,
    ) {
        self.decklist_visibility = visibility;
        if visibility != DecklistVisibility::Open {
            self.purge_open_opponent_data();
            return;
        }

        let mut clean_lists = BTreeMap::new();
        let mut next_trackers = BTreeMap::new();
        for (seat, cards) in seat_lists {
            let sanitized: Vec<OpenDecklistCard> = cards
                .into_iter()
                .filter_map(|entry| {
                    let clean_name = scrub_pure_ascii_no_spoiler(&entry.card_name);
                    if clean_name.is_empty() || entry.total_copies == 0 {
                        None
                    } else {
                        Some(OpenDecklistCard {
                            card_name: clean_name,
                            total_copies: entry.total_copies,
                            category: entry.category,
                        })
                    }
                })
                .collect();
            let pid = PlayerId(u32::from(seat));
            let mut tracker = OpponentSeenTracker::from_open_decklist(
                DecklistVisibilityMode::Open,
                pid,
                &sanitized,
            );
            // Replay publicly observed records already captured for this seat.
            for seen in self.opponent_tracker.seen_cards(pid) {
                for _ in 0..seen.quantity {
                    tracker.record_public_card(
                        pid,
                        seen.card_name.clone(),
                        seen.zone,
                        seen.category,
                    );
                }
            }
            if !sanitized.is_empty() {
                clean_lists.insert(seat, sanitized);
                next_trackers.insert(seat, tracker);
            }
        }
        self.open_opponent_decklists = clean_lists;
        self.open_opponent_trackers = next_trackers;
    }

    /// Synchronizes server-projected [`SeatDecklistView`] entries for `local_seat`.
    ///
    /// Enforces client-side fail-closed redaction: even if a non-owning seat entry unexpectedly
    /// carries `visible_decklist` or `custom_deck_name` while `visibility == Closed`, both are
    /// stripped and discarded before entering the HUD view model.
    pub fn sync_seat_decklists(
        &mut self,
        local_seat: u8,
        visibility: DecklistVisibility,
        entries: &[SeatDecklistView],
    ) {
        self.seat_decklist_meta.clear();
        let mut open_map = BTreeMap::new();
        for entry in entries {
            let is_owner = entry.seat == local_seat;
            let allow_details = is_owner || visibility == DecklistVisibility::Open;
            let redacted = entry.decklist_redacted || !allow_details;
            let custom_deck_name = if redacted {
                None
            } else {
                entry
                    .custom_deck_name
                    .as_deref()
                    .map(scrub_pure_ascii_no_spoiler)
                    .filter(|s| !s.is_empty())
            };
            self.seat_decklist_meta.insert(
                entry.seat,
                SeatDecklistMeta {
                    deck_validated: entry.deck_validated,
                    deck_card_count: entry.deck_card_count,
                    custom_deck_name,
                    decklist_redacted: redacted,
                },
            );
            if visibility == DecklistVisibility::Open
                && !is_owner
                && let Some(deck) = entry.visible_decklist.as_ref()
            {
                let cards = open_decklist_cards_from_deck_list(deck);
                if !cards.is_empty() {
                    open_map.insert(entry.seat, cards);
                }
            }
        }
        self.sync_open_opponent_decklists(visibility, open_map);
    }

    /// Returns validated remaining unplayed opponent decklist rows derived from
    /// [`OpponentSeenTracker::from_open_decklist`]. Always returns an empty `Vec` under `Closed`.
    #[must_use]
    pub fn opponent_open_decklist_rows(&self, seat: u8) -> Vec<OpenDecklistCard> {
        if self.decklist_visibility != DecklistVisibility::Open {
            return Vec::new();
        }
        let Some(tracker) = self.open_opponent_trackers.get(&seat) else {
            return Vec::new();
        };
        if tracker.visibility() != DecklistVisibilityMode::Open {
            return Vec::new();
        }
        tracker
            .open_remaining_decklist(PlayerId(u32::from(seat)))
            .unwrap_or_default()
    }

    /// Returns exact remaining unplayed copies for `card_name` in opponent `seat`'s validated
    /// decklist, or `None` under [`DecklistVisibility::Closed`].
    #[must_use]
    pub fn remaining_unplayed_copies(&self, seat: u8, card_name: &str) -> Option<u32> {
        if self.decklist_visibility != DecklistVisibility::Open {
            return None;
        }
        self.open_opponent_trackers
            .get(&seat)?
            .remaining_unplayed_copies(PlayerId(u32::from(seat)), card_name)
    }

    /// Returns the number of cached open opponent decklists (always `0` when `Closed`).
    #[must_use]
    pub fn open_opponent_decklist_count(&self) -> usize {
        if self.decklist_visibility != DecklistVisibility::Open {
            return 0;
        }
        self.open_opponent_decklists.len()
    }

    fn purge_open_opponent_data(&mut self) {
        self.open_opponent_decklists.clear();
        self.open_opponent_trackers.clear();
        // Rebuild the primary tracker as strictly Closed if it was ever anything else.
        if self.opponent_tracker.visibility() != DecklistVisibilityMode::Closed {
            self.opponent_tracker = OpponentSeenTracker::new();
        }
    }

    /// Explicitly records a **publicly observed** opponent card in the tracker.
    ///
    /// Compile-time enforced by [`PublicZoneSource`] -- hidden `Hand` and `Library`
    /// variants do not exist.
    pub fn record_public_opponent_card(
        &mut self,
        seat: u8,
        object_id: Option<u64>,
        card_name: &str,
        zone: PublicZoneSource,
        category: CardCategory,
    ) {
        let player_id = PlayerId(u32::from(seat));
        let clean_name = scrub_pure_ascii_no_spoiler(card_name);
        if clean_name.is_empty() {
            return;
        }
        if let Some(oid) = object_id {
            self.opponent_tracker.record_public_object(
                player_id,
                ObjectId(oid),
                clean_name.clone(),
                zone,
                category,
            );
            if self.decklist_visibility == DecklistVisibility::Open
                && let Some(open_tracker) = self.open_opponent_trackers.get_mut(&seat)
            {
                open_tracker.record_public_object(
                    player_id,
                    ObjectId(oid),
                    clean_name,
                    zone,
                    category,
                );
            }
        } else {
            self.opponent_tracker
                .record_public_card(player_id, clean_name.clone(), zone, category);
            if self.decklist_visibility == DecklistVisibility::Open
                && let Some(open_tracker) = self.open_opponent_trackers.get_mut(&seat)
            {
                open_tracker.record_public_card(player_id, clean_name, zone, category);
            }
        }
    }

    /// Cycles to the next canonical HSR persona in [`HsrPersonaId::ALL`] and refreshes the
    /// ticker strip via the offline 0 ms [`DeterministicPersonaFallback`] path.
    pub fn cycle_persona(&mut self) {
        let all = HsrPersonaId::ALL;
        let current_idx = all
            .iter()
            .position(|&p| p == self.active_persona)
            .unwrap_or(0);
        self.active_persona = all[(current_idx + 1) % all.len()];
        self.seed = self.seed.wrapping_add(1);
        self.refresh_persona_and_narrator(
            PersonaGameEvent::StandardTurn,
            VoiceEventKind::EmoteTriggered,
            self.last_turn_number.max(1),
            "Persona commentary switched.",
            self.current_out_draw_bps(),
            self.last_commander_tax,
            self.last_token_count,
            false,
        );
    }

    /// Explicitly selects an HSR character persona and refreshes the ticker strip.
    pub fn select_persona(&mut self, persona: HsrPersonaId) {
        self.active_persona = persona;
        self.seed = self.seed.wrapping_add(1);
        self.refresh_persona_and_narrator(
            PersonaGameEvent::StandardTurn,
            VoiceEventKind::EmoteTriggered,
            self.last_turn_number.max(1),
            "Persona commentary active.",
            self.current_out_draw_bps(),
            self.last_commander_tax,
            self.last_token_count,
            false,
        );
    }

    /// Toggles `Commercial` <-> `NonCommercial` licensing profile and re-routes the current cue.
    pub fn toggle_distribution_profile(&mut self) {
        self.distribution_profile = match self.distribution_profile {
            DistributionProfile::Commercial => DistributionProfile::NonCommercial,
            DistributionProfile::NonCommercial => DistributionProfile::Commercial,
        };
        self.refresh_persona_and_narrator(
            PersonaGameEvent::StandardTurn,
            VoiceEventKind::EmoteTriggered,
            self.last_turn_number.max(1),
            "Distribution profile updated.",
            self.current_out_draw_bps(),
            self.last_commander_tax,
            self.last_token_count,
            false,
        );
    }

    /// Refreshes the persona directive (0 ms offline fallback) and routes it through the
    /// Dynamic Aeon Aha Narrator while enforcing pure ASCII and the spoiler firewall.
    #[allow(clippy::too_many_arguments)]
    pub fn refresh_persona_and_narrator(
        &mut self,
        persona_event: PersonaGameEvent,
        base_event: VoiceEventKind,
        turn_number: u32,
        board_summary: &str,
        outs_bps: u16,
        commander_tax: u8,
        token_count: u32,
        pvpve_betrayal: bool,
    ) {
        let clean_summary = scrub_pure_ascii_no_spoiler(board_summary);
        let prompt = PersonaTurnPrompt {
            character: self.active_persona,
            turn_number: turn_number.max(1),
            board_summary: if clean_summary.is_empty() {
                "Table state updated.".to_owned()
            } else {
                clean_summary
            },
            outs_bps: outs_bps.min(10_000),
            recent_event: persona_event,
            commander_tax,
            token_count,
            seed: self.seed,
        };
        let directive = request_persona_directive(
            &DeterministicPersonaFallback,
            &LocalLlmConfig::default(),
            &prompt,
        );
        let mirror = mirror_persona_directive(self.active_persona, &directive);
        let cue = route_dynamic_narration(&DynamicNarrationContext {
            base_event,
            topdeck_out_bps: (outs_bps > 0).then_some(outs_bps.min(10_000)),
            token_count,
            commander_tax,
            pvpve_betrayal,
            distribution_profile: self.distribution_profile,
            persona_directive: Some(mirror),
            seed: self.seed,
        });
        let speaker_label = if cue.speaker_id == "aha_narrator" {
            format!("[AHA | {}]", self.active_persona.display_name())
        } else {
            format!("[{}]", self.active_persona.display_name())
        };
        let line_text = format!("{} {}", cue.omnivoice_tag, cue.line);
        let voice_id = cue.voice_id.clone();
        let fallback_applied = cue.fallback_applied;
        self.latest_directive = directive;
        self.latest_cue = cue;
        self.push_banter_entry(&speaker_label, &line_text, &voice_id, fallback_applied);
    }

    /// Synchronizes local remaining-library odds, public-only opponent seen cards, and
    /// reactive HSR persona / Aeon Aha narrator lines from the live tabletop state.
    pub fn sync_from_table(
        &mut self,
        table: &GuiTableView,
        snapshot: Option<&RedactedTableSnapshot>,
    ) {
        if self.local_deck_baseline.is_empty()
            || self.loaded_deck_name != scrub_pure_ascii_no_spoiler(&table.local_player.deck_name)
        {
            let clean_deck = scrub_pure_ascii_no_spoiler(&table.local_player.deck_name);
            self.local_deck_baseline = build_default_baseline_deck(&clean_deck);
            self.loaded_deck_name = clean_deck;
        }

        // Subtract known local cards (hand, battlefield, graveyard preview, exile preview, commanders)
        // from the baseline decklist to derive remaining library counts.
        let mut seen_local_counts: BTreeMap<String, u32> = BTreeMap::new();
        for card in table
            .local_player
            .hand
            .iter()
            .chain(table.local_player.battlefield.iter())
            .chain(table.local_player.graveyard_preview.iter())
            .chain(table.local_player.exile_preview.iter())
            .chain(table.local_player.commanders.iter())
        {
            let key = scrub_pure_ascii_no_spoiler(&card.name);
            if !key.is_empty() {
                *seen_local_counts.entry(key).or_insert(0) += 1;
            }
        }

        let mut remaining_entries = Vec::with_capacity(self.local_deck_baseline.len());
        for entry in &self.local_deck_baseline {
            let key = scrub_pure_ascii_no_spoiler(&entry.card_name);
            let used = seen_local_counts.get(&key).copied().unwrap_or(0);
            let remaining = entry.copies_remaining.saturating_sub(used);
            if remaining > 0 {
                remaining_entries.push(OverlayCardInput::new(
                    key,
                    entry.mana_value,
                    remaining,
                    entry.categories.clone(),
                ));
            }
        }

        // Guarantee fail-closed invariant before computing any view model.
        if self.decklist_visibility != DecklistVisibility::Open {
            self.purge_open_opponent_data();
        }

        // Track strictly public opponent zones only. Never inspect hidden hands or libraries!
        let local_seat = table.local_player.seat;
        let mut opponent_seats = Vec::with_capacity(table.opponents.len());
        let mut opponent_seat_set: BTreeSet<u8> = BTreeSet::new();
        for opp in &table.opponents {
            opponent_seat_set.insert(opp.seat);
            let pid = PlayerId(u32::from(opp.seat));
            let prior_interaction = 12_u32;
            self.opponent_tracker.set_deck_prior(
                pid,
                opp.library_count.saturating_add(opp.hand_count),
                prior_interaction,
            );
            for card in &opp.battlefield {
                let cat = infer_primary_category(&card.type_line, &card.oracle_text);
                self.record_public_opponent_card(
                    opp.seat,
                    Some(card.object_id),
                    &card.name,
                    PublicZoneSource::Battlefield,
                    cat,
                );
            }
            for card in &opp.commanders {
                let cat = infer_primary_category(&card.type_line, &card.oracle_text);
                self.record_public_opponent_card(
                    opp.seat,
                    Some(card.object_id),
                    &card.name,
                    PublicZoneSource::CommandZone,
                    cat,
                );
            }
            let open_mana = count_public_open_mana(opp);
            opponent_seats.push(OpponentPublicSeatState::new(
                pid,
                scrub_pure_ascii_no_spoiler(&opp.player_name),
                opp.hand_count,
                open_mana,
            ));
        }

        // Public stack items controlled by opponents.
        for item in &table.stack {
            if item.controller_seat != local_seat
                && opponent_seat_set.contains(&item.controller_seat)
            {
                let cat = infer_primary_category(&item.kind_label, &item.oracle_preview);
                self.record_public_opponent_card(
                    item.controller_seat,
                    Some(item.source_object_id),
                    &item.label,
                    PublicZoneSource::Stack,
                    cat,
                );
            }
        }

        // Optional RedactedTableSnapshot public graveyard and exile zones (never hands/libraries).
        if let Some(snap) = snapshot {
            for seat in &snap.seats {
                let seat_idx = u8::try_from(seat.player.0).unwrap_or(u8::MAX);
                if seat_idx == local_seat || !opponent_seat_set.contains(&seat_idx) {
                    continue;
                }
                for gy_card in &seat.graveyard {
                    let cat = infer_category_from_card_view(gy_card);
                    self.record_public_opponent_card(
                        seat_idx,
                        Some(gy_card.object_id.0),
                        &gy_card.name,
                        PublicZoneSource::Graveyard,
                        cat,
                    );
                }
            }
            for ex_card in &snap.exile_zone {
                let owner_idx = u8::try_from(ex_card.owner.0).unwrap_or(u8::MAX);
                if owner_idx == local_seat || !opponent_seat_set.contains(&owner_idx) {
                    continue;
                }
                let cat = infer_category_from_card_view(ex_card);
                self.record_public_opponent_card(
                    owner_idx,
                    Some(ex_card.object_id.0),
                    &ex_card.name,
                    PublicZoneSource::Exile,
                    cat,
                );
            }
        }

        let vm = OddsOverlayViewModel::build(&OddsOverlayRequest {
            mode: self.overlay_mode,
            dock_side: self.dock_side,
            viewport: self.viewport,
            remaining_library: table.local_player.library_count,
            deck_entries: &remaining_entries,
            opponent_seats: &opponent_seats,
            opponent_tracker: &self.opponent_tracker,
        });
        let out_bps = u16::try_from(vm.collapsed_pill.out_draw_one_bps.min(10_000)).unwrap_or(0);
        self.odds_view_model = Some(vm);
        self.cached_draw_summary = Some(self.compute_draw_odds_summary());

        // Compute reactive narrator triggers from combat / turn / priority / tax / token state.
        let commander_tax = u8::try_from(table.local_player.commander_tax.min(255)).unwrap_or(0);
        let max_tokens = table
            .token_clusters
            .iter()
            .map(|c| c.count)
            .max()
            .unwrap_or(0);
        let stack_len = table.stack.len();

        let state_changed = !self.has_synced
            || table.turn_number != self.last_turn_number
            || table.priority_seat != self.last_priority_seat
            || table.combat_mode != self.last_combat_mode
            || commander_tax != self.last_commander_tax
            || max_tokens != self.last_token_count
            || stack_len != self.last_stack_len;

        if state_changed {
            let (persona_event, base_event, summary) = if max_tokens >= 100_000 {
                (
                    PersonaGameEvent::TokenSwarm100k,
                    VoiceEventKind::StackOverflowChain,
                    format!("Turn {} token swarm hit {max_tokens}.", table.turn_number),
                )
            } else if commander_tax >= 6 && commander_tax != self.last_commander_tax {
                (
                    PersonaGameEvent::CommanderRecast,
                    VoiceEventKind::CommanderCast,
                    format!(
                        "Turn {} commander tax climbed to +{commander_tax}.",
                        table.turn_number
                    ),
                )
            } else if table.combat_mode != CombatStepMode::None {
                (
                    PersonaGameEvent::StandardTurn,
                    VoiceEventKind::LethalSwing,
                    format!(
                        "Turn {} combat step {:?} active.",
                        table.turn_number, table.combat_mode
                    ),
                )
            } else if stack_len > self.last_stack_len {
                (
                    PersonaGameEvent::StandardTurn,
                    VoiceEventKind::StackOverflowChain,
                    format!(
                        "Turn {} stack depth grew to {stack_len}.",
                        table.turn_number
                    ),
                )
            } else if table.turn_number != self.last_turn_number {
                (
                    PersonaGameEvent::StandardTurn,
                    VoiceEventKind::EmoteTriggered,
                    format!(
                        "Turn {} began; priority P{}.",
                        table.turn_number,
                        table.priority_seat + 1
                    ),
                )
            } else {
                (
                    PersonaGameEvent::StandardTurn,
                    VoiceEventKind::EmoteTriggered,
                    format!(
                        "Turn {} priority shifted to P{}.",
                        table.turn_number,
                        table.priority_seat + 1
                    ),
                )
            };

            // Pick persona matching priority seat owner name when switching turns.
            if table.turn_number != self.last_turn_number {
                let seat_name = if table.priority_seat == local_seat {
                    table.local_player.player_name.as_str()
                } else {
                    table
                        .opponents
                        .iter()
                        .find(|o| o.seat == table.priority_seat)
                        .map_or("Stelle", |o| o.player_name.as_str())
                };
                self.active_persona = persona_for_seat_or_name(table.priority_seat, seat_name);
            }

            self.seed = self.seed.wrapping_add(1);
            self.refresh_persona_and_narrator(
                persona_event,
                base_event,
                table.turn_number,
                &summary,
                out_bps,
                commander_tax,
                max_tokens,
                false,
            );
            self.last_turn_number = table.turn_number;
            self.last_priority_seat = table.priority_seat;
            self.last_combat_mode = table.combat_mode;
            self.last_commander_tax = commander_tax;
            self.last_token_count = max_tokens;
            self.last_stack_len = stack_len;
            self.has_synced = true;
        }
    }

    /// Resolved narrator voice UUID (always `00613a3b-6460-4b4c-81df-13b06418310e` in Commercial mode).
    #[must_use]
    pub fn narrator_voice_id(&self) -> &str {
        &self.latest_cue.voice_id
    }

    /// Always [`COMMERCIAL_NARRATOR_FALLBACK_UUID`] (`00613a3b-6460-4b4c-81df-13b06418310e`).
    #[must_use]
    pub fn narrator_fallback_voice_id(&self) -> &str {
        &self.latest_cue.fallback_voice_id
    }

    /// Pure-ASCII speaker tag rendered in the ticker strip.
    #[must_use]
    pub fn ticker_speaker_label(&self) -> String {
        let raw = if self.latest_cue.speaker_id == "aha_narrator" {
            format!("[AHA | {}]", self.active_persona.display_name())
        } else {
            format!("[{}]", self.active_persona.display_name())
        };
        scrub_pure_ascii_no_spoiler(&raw)
    }

    /// Pure-ASCII spoken line + OmniVoice cue rendered in the ticker strip.
    #[must_use]
    pub fn ticker_line_text(&self) -> String {
        let raw = format!("{} {}", self.latest_cue.omnivoice_tag, self.latest_cue.line);
        scrub_pure_ascii_no_spoiler(&raw)
    }

    fn current_out_draw_bps(&self) -> u16 {
        self.odds_view_model
            .as_ref()
            .and_then(|vm| u16::try_from(vm.collapsed_pill.out_draw_one_bps.min(10_000)).ok())
            .unwrap_or(0)
    }

    fn recompute_view_model_mode(&mut self) {
        if let Some(vm) = self.odds_view_model.take() {
            self.odds_view_model = Some(vm.with_mode(self.overlay_mode));
        }
    }
}

/// Formats pure-ASCII mana-curve pips across buckets `0, 1, 2, 3, 4, 5, 6+`.
#[must_use]
pub fn format_mana_curve_pips_ascii(
    buckets: &[ManaCurvePipBucket; MANA_CURVE_BUCKET_COUNT],
) -> String {
    let mut parts = Vec::with_capacity(MANA_CURVE_BUCKET_COUNT);
    for bucket in buckets {
        let label = if bucket.mana_value >= 6 {
            "6+"
        } else {
            match bucket.mana_value {
                0 => "0",
                1 => "1",
                2 => "2",
                3 => "3",
                4 => "4",
                _ => "5",
            }
        };
        let pips: String =
            std::iter::repeat_n('#', bucket.pip_count.min(MAX_MANA_CURVE_PIP_COUNT)).collect();
        parts.push(format!("{label}:{pips}"));
    }
    format!("Curve {}", parts.join(" "))
}

/// Converts a validated [`PersonaDirective`] into a [`PersonaDirectiveMirror`] for
/// `ef-voice-emote-director::route_dynamic_narration`.
#[must_use]
pub fn mirror_persona_directive(
    persona: HsrPersonaId,
    directive: &PersonaDirective,
) -> PersonaDirectiveMirror {
    PersonaDirectiveMirror {
        speaker_id: persona.slug().to_owned(),
        banter_line: scrub_pure_ascii_no_spoiler(&directive.banter_line),
        emotion_tag: scrub_pure_ascii_no_spoiler(&directive.emotion_tag),
        omnivoice_cue: scrub_pure_ascii_no_spoiler(&directive.omnivoice_cue),
        qwen_tts_style: scrub_pure_ascii_no_spoiler(&directive.qwen_tts_style),
        stem_intensity_hint: directive.stem_intensity_hint,
        used_fallback: directive.used_fallback,
    }
}

/// Deterministically maps a seat index or display name to one of the 10 canonical HSR personas.
#[must_use]
pub fn persona_for_seat_or_name(seat: u8, name: &str) -> HsrPersonaId {
    let lower = name.to_ascii_lowercase();
    if lower.contains("herta") {
        HsrPersonaId::Herta
    } else if lower.contains("bronya") {
        HsrPersonaId::Bronya
    } else if lower.contains("jing") {
        HsrPersonaId::JingYuan
    } else if lower.contains("aventurine") {
        HsrPersonaId::Aventurine
    } else if lower.contains("kafka") {
        HsrPersonaId::Kafka
    } else if lower.contains("firefly") {
        HsrPersonaId::Firefly
    } else if lower.contains("march") {
        HsrPersonaId::March7th
    } else if lower.contains("dan heng") || lower.contains("dan_heng") {
        HsrPersonaId::DanHeng
    } else if lower.contains("welt") {
        HsrPersonaId::Welt
    } else if lower.contains("stelle") || lower.contains("trailblazer") {
        HsrPersonaId::Stelle
    } else {
        HsrPersonaId::ALL[usize::from(seat) % HsrPersonaId::ALL.len()]
    }
}

/// Replaces non-ASCII characters and fails closed against the restricted frame-narrator
/// spoiler token.
#[must_use]
pub fn scrub_pure_ascii_no_spoiler(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201C}' | '\u{201D}' => out.push('"'),
            '\u{00B7}' => out.push('|'),
            '\u{2022}' => out.push('*'),
            c if c.is_ascii() && (0x20..=0x7e).contains(&(c as u8)) => out.push(c),
            c if c.is_ascii_control() => out.push(' '),
            _ => out.push('?'),
        }
    }
    let trimmed = out.trim();
    if director_contains_spoiler_leak(trimmed) || voice_contains_spoiler_leak(trimmed) {
        return "[REDACTED]".to_owned();
    }
    trimmed.to_owned()
}

/// Infers all functional [`CardCategory`] tags from printed type and oracle text.
#[must_use]
pub fn infer_card_categories(type_line: &str, oracle_text: &str) -> Vec<CardCategory> {
    let ty = type_line.to_ascii_lowercase();
    let oracle = oracle_text.to_ascii_lowercase();
    let mut cats = Vec::new();
    if ty.contains("land") {
        cats.push(CardCategory::Land);
    }
    if oracle.contains("destroy target")
        || oracle.contains("exile target")
        || oracle.contains("destroy all")
        || oracle.contains("exile all")
        || oracle.contains("deals ") && oracle.contains("damage to")
    {
        cats.push(CardCategory::Removal);
        cats.push(CardCategory::Out);
    }
    if oracle.contains("counter target")
        || ty.contains("instant")
        || oracle.contains("hexproof")
        || oracle.contains("indestructible")
    {
        cats.push(CardCategory::Interaction);
        if oracle.contains("counter target") {
            cats.push(CardCategory::Out);
        }
    }
    if !ty.contains("land")
        && (oracle.contains("add {")
            || oracle.contains("search your library for a") && oracle.contains("land"))
    {
        cats.push(CardCategory::Ramp);
    }
    if oracle.contains("draw ") {
        cats.push(CardCategory::Draw);
    }
    if ty.contains("creature") || ty.contains("planeswalker") {
        cats.push(CardCategory::Threat);
    }
    cats.sort();
    cats.dedup();
    cats
}

/// Returns the single primary [`CardCategory`] used for public opponent seen tracking.
#[must_use]
pub fn infer_primary_category(type_line: &str, oracle_text: &str) -> CardCategory {
    let cats = infer_card_categories(type_line, oracle_text);
    if cats.contains(&CardCategory::Interaction) {
        CardCategory::Interaction
    } else if cats.contains(&CardCategory::Removal) {
        CardCategory::Removal
    } else if cats.contains(&CardCategory::Land) {
        CardCategory::Land
    } else if cats.contains(&CardCategory::Ramp) {
        CardCategory::Ramp
    } else if cats.contains(&CardCategory::Draw) {
        CardCategory::Draw
    } else {
        CardCategory::Threat
    }
}

/// Maps a redacted [`ef_commander_live_session::CardView`] to a primary [`CardCategory`].
#[must_use]
pub fn infer_category_from_card_view(card: &ef_commander_live_session::CardView) -> CardCategory {
    use ef_mtg_rules::{CardKind, SpellTiming};

    match card.kind {
        CardKind::Land => CardCategory::Land,
        CardKind::Instant => CardCategory::Interaction,
        CardKind::Sorcery => CardCategory::Removal,
        CardKind::Artifact if !card.mana_production.is_empty() => CardCategory::Ramp,
        CardKind::Creature
        | CardKind::Planeswalker
        | CardKind::Enchantment
        | CardKind::Artifact
            if card.timing == SpellTiming::Instant =>
        {
            CardCategory::Interaction
        }
        _ => CardCategory::Threat,
    }
}

/// Converts a starter [`CommanderDeckBlueprint`] into pure-ASCII [`OpenDecklistCard`] entries
/// with exact [`CardCategory`] classifications derived from each template's `CardKind`.
#[must_use]
pub fn open_decklist_cards_from_blueprint(
    blueprint: &CommanderDeckBlueprint,
) -> Vec<OpenDecklistCard> {
    let mut grouped: BTreeMap<(String, CardCategory), u32> = BTreeMap::new();
    for card in std::iter::once(&blueprint.commander).chain(blueprint.main_deck.iter()) {
        let clean_name = scrub_pure_ascii_no_spoiler(&card.name);
        if clean_name.is_empty() {
            continue;
        }
        let category = match card.kind {
            CardKind::Land => CardCategory::Land,
            CardKind::Instant => CardCategory::Interaction,
            CardKind::Sorcery => CardCategory::Removal,
            CardKind::Artifact if !card.mana_production.is_empty() => CardCategory::Ramp,
            _ => CardCategory::Threat,
        };
        grouped
            .entry((clean_name, category))
            .and_modify(|qty| *qty = qty.saturating_add(1))
            .or_insert(1);
    }
    grouped
        .into_iter()
        .map(|((card_name, category), total_copies)| OpenDecklistCard {
            card_name,
            total_copies,
            category,
        })
        .collect()
}

/// Converts a server-validated [`DeckList`] into pure-ASCII [`OpenDecklistCard`] entries
/// preserving total registered copy counts without draw order or hand contents.
#[must_use]
pub fn open_decklist_cards_from_deck_list(deck: &DeckList) -> Vec<OpenDecklistCard> {
    let mut grouped: BTreeMap<(String, CardCategory), u32> = BTreeMap::new();
    for entry in deck
        .commander
        .iter()
        .chain(deck.companion.iter())
        .chain(deck.deck.iter())
    {
        let clean_name = scrub_pure_ascii_no_spoiler(&entry.name);
        if clean_name.is_empty() || entry.quantity == 0 {
            continue;
        }
        let category = infer_open_deck_category(&clean_name);
        grouped
            .entry((clean_name, category))
            .and_modify(|qty| *qty = qty.saturating_add(entry.quantity))
            .or_insert(entry.quantity);
    }
    grouped
        .into_iter()
        .map(|((card_name, category), total_copies)| OpenDecklistCard {
            card_name,
            total_copies,
            category,
        })
        .collect()
}

fn infer_open_deck_category(card_name: &str) -> CardCategory {
    let lower = card_name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "plains" | "island" | "swamp" | "mountain" | "forest" | "wastes" | "command tower"
    ) || lower.contains("tower")
        || lower.contains("gate")
        || lower.contains("temple")
        || lower.contains("land")
    {
        CardCategory::Land
    } else if lower.contains("sol ring")
        || lower.contains("signet")
        || lower.contains("talisman")
        || lower.contains("lotus")
        || lower.contains("crypt")
    {
        CardCategory::Ramp
    } else if lower.contains("counter")
        || lower.contains("negate")
        || lower.contains("swan song")
        || lower.contains("plowshares")
        || lower.contains("dispatch")
    {
        CardCategory::Interaction
    } else if lower.contains("wrath")
        || lower.contains("wipe")
        || lower.contains("doom")
        || lower.contains("verdict")
    {
        CardCategory::Removal
    } else {
        CardCategory::Threat
    }
}

/// Builds a pure-ASCII deterministic 99-card Commander deck baseline for draw-odds tracking.
#[must_use]
pub fn build_default_baseline_deck(deck_name: &str) -> Vec<OverlayCardInput> {
    let lower = deck_name.to_ascii_lowercase();
    let (primary_land, secondary_land, signature_threat) = if lower.contains("belobog") {
        ("Plains", "Mountain", "Bronya, Supreme Guardian")
    } else if lower.contains("luofu") || lower.contains("xianzhou") {
        ("Island", "Forest", "Jing Yuan, Lightning Lord")
    } else if lower.contains("penacony") {
        ("Swamp", "Island", "Aventurine, All-In Gambler")
    } else {
        ("Island", "Plains", "Pom-Pom, Astral Conductor")
    };
    vec![
        OverlayCardInput::new(primary_land, 0, 18, vec![CardCategory::Land]),
        OverlayCardInput::new(secondary_land, 0, 18, vec![CardCategory::Land]),
        OverlayCardInput::new("Sol Ring", 1, 1, vec![CardCategory::Ramp]),
        OverlayCardInput::new(
            "Starlight Dispatch",
            1,
            4,
            vec![CardCategory::Removal, CardCategory::Out],
        ),
        OverlayCardInput::new("Astral Signet", 2, 10, vec![CardCategory::Ramp]),
        OverlayCardInput::new(
            "Warp Counter",
            2,
            6,
            vec![CardCategory::Interaction, CardCategory::Out],
        ),
        OverlayCardInput::new("Data Bank Archive", 3, 10, vec![CardCategory::Draw]),
        OverlayCardInput::new(
            "Supernova Wipe",
            4,
            4,
            vec![CardCategory::Removal, CardCategory::Out],
        ),
        OverlayCardInput::new("Trailblaze Vanguard", 3, 14, vec![CardCategory::Threat]),
        OverlayCardInput::new(signature_threat, 5, 14, vec![CardCategory::Threat]),
    ]
}

fn count_public_open_mana(opp: &OpponentPanelView) -> u32 {
    opp.battlefield
        .iter()
        .filter(|card| !card.tapped && is_mana_source_card(card))
        .count() as u32
}

fn is_mana_source_card(card: &GuiCardView) -> bool {
    let ty = card.type_line.to_ascii_lowercase();
    let oracle = card.oracle_text.to_ascii_lowercase();
    ty.contains("land") || oracle.contains("add {")
}

const fn public_zone_short_tag(zone: PublicZoneSource) -> &'static str {
    match zone {
        PublicZoneSource::Battlefield => "BF",
        PublicZoneSource::Graveyard => "GY",
        PublicZoneSource::Exile => "EX",
        PublicZoneSource::CommandZone => "CZ",
        PublicZoneSource::Stack => "STK",
        PublicZoneSource::Revealed => "REV",
    }
}

/// Spawns the compact top-bar `[Odds]` toggle button directly as a toolbar child
/// with [`OddsToggleButtonMarker`] attached to the button entity itself.
#[allow(deprecated)]
pub fn spawn_odds_toggle_pill(parent: &mut ChildSpawnerCommands, expanded: bool) {
    let border = if expanded {
        COLOR_GOLD
    } else {
        COLOR_BORDER_MUTED
    };
    parent
        .spawn((
            OddsToggleButtonMarker,
            ArenaButtonAction::ToggleOddsRail,
            bevy::ui::Interaction::default(),
            crate::ui::ArenaButtonStyle {
                normal: COLOR_CARD,
                hover: Color::srgb(0.18, 0.24, 0.34),
                pressed: Color::srgb(0.24, 0.32, 0.44),
            },
            Node {
                padding: UiRect::axes(Val::Px(5.0), Val::Px(3.0)),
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
            spawn_label(btn, "Odds", 10.0, COLOR_TEXT);
        });
}

/// Spawns a compact reopen pill for the banter strip when hidden so it adds zero width
/// to the `1280px` top toolbar.
pub fn spawn_banter_reopen_pill(parent: &mut ChildSpawnerCommands) {
    parent
        .spawn((
            BanterStripToggleButtonMarker,
            Node {
                flex_shrink: 0.0,
                ..Default::default()
            },
        ))
        .with_children(|slot| {
            spawn_compact_pill_padded(
                slot,
                "Banter",
                ArenaButtonAction::ToggleBanterTicker,
                COLOR_BORDER_MUTED,
                COLOR_CARD,
                8.5,
                (5.0, 2.0),
            );
        });
}

/// Spawns the compact, non-overlapping HSR Persona & Dynamic Aeon Aha Narrator ticker strip.
pub fn spawn_persona_narrator_ticker(
    parent: &mut ChildSpawnerCommands,
    hud: &OddsPersonaHudResource,
) {
    if !hud.ticker_visible {
        spawn_banter_reopen_pill(parent);
        return;
    }
    let speaker = hud.ticker_speaker_label();
    let line = hud.ticker_line_text();
    let profile_tag = match hud.distribution_profile {
        DistributionProfile::Commercial => "COM",
        DistributionProfile::NonCommercial => "NC",
    };
    let history_badge = format!(
        "{}/{}",
        hud.banter_history.len().min(MAX_BANTER_HISTORY_LEN),
        MAX_BANTER_HISTORY_LEN
    );
    let accent = if hud.reduced_motion {
        COLOR_BORDER_MUTED
    } else if hud.latest_cue.fallback_applied {
        COLOR_GOLD
    } else {
        COLOR_SAPPHIRE
    };

    parent
        .spawn((
            PersonaNarratorTickerMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: Val::Px(6.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_DRAWER),
            BorderColor::all(accent),
        ))
        .with_children(|row| {
            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                flex_grow: 1.0,
                flex_shrink: 1.0,
                min_width: Val::Px(0.0),
                overflow: Overflow::clip(),
                ..Default::default()
            })
            .with_children(|left| {
                left.spawn((
                    PersonaNarratorSpeakerTextMarker,
                    bevy::ui::widget::Text::new(speaker),
                    bevy::text::TextFont {
                        font_size: bevy::text::FontSize::Px(9.5),
                        ..Default::default()
                    },
                    bevy::text::TextColor(accent),
                ));
                left.spawn((
                    PersonaNarratorLineTextMarker,
                    bevy::ui::widget::Text::new(line),
                    bevy::text::TextFont {
                        font_size: bevy::text::FontSize::Px(9.5),
                        ..Default::default()
                    },
                    bevy::text::TextColor(COLOR_TEXT),
                ));
            });

            row.spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(3.0),
                flex_shrink: 0.0,
                ..Default::default()
            })
            .with_children(|controls| {
                if hud.reduced_motion {
                    spawn_label(controls, "STATIC", 8.0, COLOR_TEXT_MUTED);
                }
                controls.spawn((
                    BanterHistoryBadgeMarker,
                    bevy::ui::widget::Text::new(history_badge),
                    bevy::text::TextFont {
                        font_size: bevy::text::FontSize::Px(8.5),
                        ..Default::default()
                    },
                    bevy::text::TextColor(COLOR_TEXT_MUTED),
                ));
                controls
                    .spawn((
                        PersonaCycleButtonMarker,
                        Node {
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    ))
                    .with_children(|slot| {
                        spawn_compact_pill_padded(
                            slot,
                            "Persona",
                            ArenaButtonAction::PersonaCycleNext,
                            COLOR_BORDER_MUTED,
                            COLOR_CARD,
                            8.5,
                            (4.0, 2.0),
                        );
                    });
                controls
                    .spawn((
                        PersonaProfileToggleButtonMarker,
                        Node {
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    ))
                    .with_children(|slot| {
                        spawn_compact_pill_padded(
                            slot,
                            profile_tag,
                            ArenaButtonAction::PersonaToggleProfile,
                            if hud.distribution_profile == DistributionProfile::Commercial {
                                COLOR_EMERALD
                            } else {
                                COLOR_AMBER
                            },
                            COLOR_CARD,
                            8.5,
                            (4.0, 2.0),
                        );
                    });
                controls
                    .spawn((
                        BanterStripToggleButtonMarker,
                        Node {
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    ))
                    .with_children(|slot| {
                        spawn_compact_pill_padded(
                            slot,
                            "Hide",
                            ArenaButtonAction::ToggleBanterTicker,
                            COLOR_BORDER_MUTED,
                            COLOR_PANEL_ALT,
                            8.5,
                            (4.0, 2.0),
                        );
                    });
            });
        });
}

/// Spawns the collapsible Untapped.gg-style Odds & Public-Only Opponent Tracker side-rail.
///
/// Renders zero nodes when [`OddsPersonaHudResource::overlay_mode`] is [`OverlayMode::Collapsed`]
/// so default startup keeps the 3D battlefield unobstructed and preserves `1280px` fit guarantees.
pub fn spawn_odds_side_rail(parent: &mut ChildSpawnerCommands, hud: &OddsPersonaHudResource) {
    if !hud.is_rail_expanded() {
        return;
    }

    parent
        .spawn((
            OddsSideRailRootMarker,
            Node {
                width: Val::Px(ODDS_SIDE_RAIL_WIDTH_PX),
                max_height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(6.0),
                border: UiRect::all(Val::Px(1.5)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_GLASS_DRAWER),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|rail| {
            // Header + Deck / Opp / Collapse tabs
            rail.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(4.0),
                flex_shrink: 0.0,
                ..Default::default()
            })
            .with_children(|hdr| {
                spawn_label(hdr, "Odds Tracker", 11.5, COLOR_GOLD);
                hdr.spawn(Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: Val::Px(3.0),
                    ..Default::default()
                })
                .with_children(|tabs| {
                    tabs.spawn((
                        OddsTabButtonMarker(OverlayMode::MyDeckOdds),
                        Node {
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    ))
                    .with_children(|slot| {
                        spawn_compact_pill_padded(
                            slot,
                            "Deck",
                            ArenaButtonAction::OddsSetMode(OverlayMode::MyDeckOdds),
                            if hud.overlay_mode == OverlayMode::MyDeckOdds {
                                COLOR_SAPPHIRE
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            COLOR_CARD,
                            9.0,
                            (4.0, 2.0),
                        );
                    });
                    tabs.spawn((
                        OddsTabButtonMarker(OverlayMode::OpponentSeen),
                        Node {
                            flex_shrink: 0.0,
                            ..Default::default()
                        },
                    ))
                    .with_children(|slot| {
                        spawn_compact_pill_padded(
                            slot,
                            "Opp",
                            ArenaButtonAction::OddsSetMode(OverlayMode::OpponentSeen),
                            if hud.overlay_mode == OverlayMode::OpponentSeen {
                                COLOR_SAPPHIRE
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            COLOR_CARD,
                            9.0,
                            (4.0, 2.0),
                        );
                    });
                    spawn_compact_pill_padded(
                        tabs,
                        "X",
                        ArenaButtonAction::ToggleOddsRail,
                        COLOR_BORDER_MUTED,
                        COLOR_PANEL_ALT,
                        9.0,
                        (4.0, 2.0),
                    );
                });
            });

            // Scrollable content body
            rail.spawn((
                OddsRailBodyMarker,
                Node {
                    width: Val::Percent(100.0),
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    row_gap: Val::Px(4.0),
                    overflow: Overflow::scroll_y(),
                    ..Default::default()
                },
            ))
            .with_children(|body| {
                let Some(vm) = hud.odds_view_model.as_ref() else {
                    spawn_label(
                        body,
                        "Waiting for live deck state...",
                        9.5,
                        COLOR_TEXT_MUTED,
                    );
                    return;
                };

                match hud.overlay_mode {
                    OverlayMode::Collapsed => {}
                    OverlayMode::MyDeckOdds => {
                        spawn_label(
                            body,
                            scrub_pure_ascii_no_spoiler(&format!(
                                "Lib: {} | {}",
                                vm.my_deck_odds.remaining_library,
                                vm.my_deck_odds.flood_screw_badge.label
                            )),
                            10.0,
                            COLOR_EMERALD,
                        );
                        spawn_label(
                            body,
                            scrub_pure_ascii_no_spoiler(&vm.my_deck_odds.flood_screw_badge.summary),
                            8.5,
                            COLOR_TEXT_MUTED,
                        );
                        let summary = hud
                            .cached_draw_odds_summary()
                            .cloned()
                            .unwrap_or_else(|| hud.compute_draw_odds_summary());
                        body.spawn((
                            OddsWinconSummaryMarker,
                            bevy::ui::widget::Text::new(scrub_pure_ascii_no_spoiler(&format!(
                                "Land: {} | Rem: {} | Wincon: {}",
                                format_bps_percent(summary.land_draw_bps),
                                format_bps_percent(summary.removal_draw_bps),
                                format_bps_percent(summary.wincon_draw_bps),
                            ))),
                            bevy::text::TextFont {
                                font_size: bevy::text::FontSize::Px(8.5),
                                ..Default::default()
                            },
                            bevy::text::TextColor(COLOR_GOLD),
                        ));
                        let curve_line = format_mana_curve_pips_ascii(&summary.curve_pips);
                        body.spawn((
                            OddsManaCurveStripMarker,
                            bevy::ui::widget::Text::new(scrub_pure_ascii_no_spoiler(&curve_line)),
                            bevy::text::TextFont {
                                font_size: bevy::text::FontSize::Px(8.0),
                                ..Default::default()
                            },
                            bevy::text::TextColor(COLOR_SAPPHIRE),
                        ));
                        for bar in &vm.my_deck_odds.category_bars {
                            spawn_label(
                                body,
                                scrub_pure_ascii_no_spoiler(&format!(
                                    "{}: {} {} ({})",
                                    bar.label,
                                    bar.bar_ascii,
                                    bar.draw_one_text,
                                    bar.remaining_count
                                )),
                                8.5,
                                COLOR_TEXT,
                            );
                        }
                        spawn_label(body, "Remaining Deck (by MV)", 9.5, COLOR_GOLD);
                        for row in &vm.my_deck_odds.cards_by_mv {
                            spawn_label(
                                body,
                                scrub_pure_ascii_no_spoiler(&format!(
                                    "MV{} x{} {} | 1d:{} 3d:{}",
                                    row.mana_value,
                                    row.copies_remaining,
                                    row.card_name,
                                    row.draw_one_text,
                                    row.draw_three_text
                                )),
                                8.5,
                                COLOR_TEXT_MUTED,
                            );
                        }
                    }
                    OverlayMode::OpponentSeen => {
                        let vis_color = match hud.decklist_visibility {
                            DecklistVisibility::Closed => COLOR_AMBER,
                            DecklistVisibility::Open => COLOR_TEAL,
                        };
                        spawn_label(body, hud.opponent_rail_header_label(), 8.5, vis_color);
                        spawn_label(
                            body,
                            scrub_pure_ascii_no_spoiler(&format!(
                                "Table Playable Int: {}",
                                vm.opponent_seen.table_any_playable_interaction_text
                            )),
                            9.5,
                            COLOR_SAPPHIRE,
                        );
                        for seat in &vm.opponent_seen.seats {
                            let seat_u8 = u8::try_from(seat.player_id.0).unwrap_or(0);
                            let meta = hud.seat_decklist_meta.get(&seat_u8);
                            body.spawn((
                                OddsOpponentSeatRowMarker(seat_u8),
                                Node {
                                    width: Val::Percent(100.0),
                                    min_width: Val::Px(0.0),
                                    flex_direction: FlexDirection::Column,
                                    padding: UiRect::all(Val::Px(4.0)),
                                    row_gap: Val::Px(2.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    ..Default::default()
                                },
                                BackgroundColor(COLOR_PANEL_ALT),
                                BorderColor::all(COLOR_BORDER_MUTED),
                            ))
                            .with_children(|card| {
                                spawn_label(
                                    card,
                                    scrub_pure_ascii_no_spoiler(&format!(
                                        "P{} {} | H:{} M:{} Int:{}",
                                        seat_u8 + 1,
                                        seat.display_name,
                                        seat.public_hand_count,
                                        seat.public_open_mana,
                                        seat.playable_interaction_text
                                    )),
                                    9.0,
                                    COLOR_TEXT,
                                );
                                if let Some(info) = meta {
                                    let status = if info.deck_validated {
                                        "valid"
                                    } else {
                                        "invalid"
                                    };
                                    let label = if let Some(name) =
                                        info.custom_deck_name.as_deref().filter(|_| {
                                            hud.decklist_visibility == DecklistVisibility::Open
                                                && !info.decklist_redacted
                                        }) {
                                        format!(
                                            "  {} ({} cards, {status})",
                                            name, info.deck_card_count
                                        )
                                    } else {
                                        format!("  Deck: {} cards, {status}", info.deck_card_count)
                                    };
                                    spawn_label(
                                        card,
                                        scrub_pure_ascii_no_spoiler(&label),
                                        8.5,
                                        COLOR_EMERALD,
                                    );
                                }
                                if seat.seen_cards.is_empty() {
                                    spawn_label(
                                        card,
                                        "  No public cards seen yet",
                                        8.5,
                                        COLOR_TEXT_MUTED,
                                    );
                                } else {
                                    for seen in &seat.seen_cards {
                                        spawn_label(
                                            card,
                                            scrub_pure_ascii_no_spoiler(&format!(
                                                "  x{} {} [{}]",
                                                seen.quantity,
                                                seen.card_name,
                                                public_zone_short_tag(seen.zone)
                                            )),
                                            8.5,
                                            COLOR_TEXT_MUTED,
                                        );
                                    }
                                }
                                if hud.decklist_visibility == DecklistVisibility::Open {
                                    let open_rows = hud.opponent_open_decklist_rows(seat_u8);
                                    if !open_rows.is_empty() {
                                        spawn_label(
                                            card,
                                            "  Open Decklist (Remaining):",
                                            8.5,
                                            COLOR_TEAL,
                                        );
                                        for row in open_rows {
                                            spawn_label(
                                                card,
                                                scrub_pure_ascii_no_spoiler(&format!(
                                                    "  rem x{} {} [{}]",
                                                    row.total_copies,
                                                    row.card_name,
                                                    row.category.label()
                                                )),
                                                8.0,
                                                COLOR_TEXT,
                                            );
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
            });

            // Footer: narrator voice UUID indicator (pure ASCII, zero spoilers)
            let footer_color: Color = if hud.distribution_profile == DistributionProfile::Commercial
            {
                COLOR_EMERALD
            } else {
                COLOR_AMBER
            };
            spawn_label(
                rail,
                scrub_pure_ascii_no_spoiler(&format!(
                    "Narrator Fallback: {}",
                    &COMMERCIAL_NARRATOR_FALLBACK_UUID[..8]
                )),
                8.0,
                footer_color,
            );
        });
}
