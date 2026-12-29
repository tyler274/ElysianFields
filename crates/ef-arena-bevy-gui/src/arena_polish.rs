//! First-class Desktop Bevy `0.20.1` mounting layer uniting the Arena-polish,
//! Commander politics, Limited Draft/Sealed, Replay Theater, Tabletop Audio/Haptics,
//! Deck Upgrade Advisor, and 7-pack / 8-precon HSR expansion (including `EFX` DFC/Sagas/PW)
//! crates into `ef-arena-bevy-gui`.

use std::collections::BTreeSet;

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::resource::Resource;
use bevy::text::{TextColor, TextFont};
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, Display, FlexDirection, FlexWrap, JustifyContent,
    Node, Overflow, RepeatedGridTrack, UiRect, Val,
};
use ef_arena_gui_state::{GuiTableView, PhaseStop};
use ef_combat_choreography_ux::{
    CombatCreature, CombatUxController, DefenderState, Keyword as CombatKeyword, OutcomeBadge,
    ViewportPoint,
};
use ef_commander_live_session::{
    ClientCommand, CommanderLiveSession, DeckId, SeatConfig, SeatRole, SessionConfig,
};
use ef_commander_politics_hud::{DealKind, PoliticsHudController, SeatBoardInput, UndercityRoom};
use ef_deck_upgrade_advisor::{DeckUpgradeAdvisor, DeckUpgradeReport, RevisionAdviceReport};
use ef_decklist_import::{DecklistFormat, import_decklist};
use ef_design_workbench::DesignPack;
use ef_draft_sealed_gui_ux::{
    CardPool, ColorMask, DraftCardInstance, DraftColor, LimitedArenaController, LimitedMode,
    PackSlot,
};
use ef_format_ruleset_engine::{
    FormatId, LobbyRulesetOverride, apply_ruleset_override, builtin_ruleset,
};
use ef_hsr_set_amphoreus_cosmos::{amphoreus_flamechase_pack, cosmic_paths_pack};
use ef_hsr_set_dfc_sagas::efx_dfc_sagas_pack;
use ef_hsr_set_herta_belobog::{belobog_jarilo_pack, herta_space_station_pack};
use ef_hsr_set_luofu_penacony::{penacony_reverie_pack, xianzhou_luofu_pack};
use ef_library_scry_tutor_ux::{
    CardType as LibCardType, LibraryCard, LibraryModalController, ModalViewForSeat,
    TutorDestination, TutorPredicate,
};
use ef_mtg_rules::PlayerId;
use ef_replay_match_theater::{
    ParsedReplay, PerspectiveMode, PlaybackControl, REPLAY_FORMAT_VERSION, ReplayCommandRecord,
    ReplayFooter, ReplayHeader, ReplayTheaterPlayer, apply_starting_life, export_efreplay_jsonl,
};
use ef_tabletop_audio_haptics::{
    DirectorConfig, EventDispatchReport, HsrPath, ManaColor as AudioManaColor, TabletopAudioEvent,
    TabletopAudioHapticsDirector,
};
use ef_turn_phase_cinema_ux::{
    AutoPassMode, EmoteKind, PhaseRailStep, StopPinScope, TurnPhaseCinemaState,
};

use crate::ui::{
    ArenaButtonAction, ArenaButtonStyle, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD,
    COLOR_CRIMSON, COLOR_EMERALD, COLOR_GOLD, COLOR_PANEL, COLOR_PANEL_ALT, COLOR_SAPPHIRE,
    COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED, spawn_button, spawn_label,
};

/// Compact summary of one of the 7 bundled HSR planetary expansion packs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HsrExpansionPackSummary {
    /// Uppercase set code (e.g., `HSS`, `BLB`, `XLF`, `PNC`, `AMP`, `COS`, `EFX`).
    pub set_code: String,
    /// Globally unique pack identifier.
    pub pack_id: String,
    /// Display title of the expansion pack.
    pub title: String,
    /// Story arc / cosmic region label.
    pub planet_arc: String,
    /// Total card blueprints in the pack.
    pub card_count: usize,
    /// Number of double-faced card face blueprints (notable for `EFX`).
    pub dfc_face_count: usize,
    /// Number of planeswalker cards.
    pub planeswalker_count: usize,
    /// Number of saga enchantments.
    pub saga_count: usize,
    /// Number of preconstructed Commander decks shipped in this pack.
    pub precon_count: usize,
}

/// Flattened selectable entry for one of the 8 HSR Commander precons across all 7 packs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HsrPreconEntry {
    /// Globally unique precon ID (e.g., `precon-efx-sams-superbreak-burn`).
    pub precon_id: String,
    /// Parent set code (e.g., `EFX`).
    pub set_code: String,
    /// Display deck title.
    pub title: String,
    /// Archetype summary tag.
    pub archetype_tag: String,
    /// Commander card names.
    pub commanders: Vec<String>,
    /// Brief strategy note.
    pub strategy_guide: String,
    /// Total mainboard + commander card count.
    pub total_cards: usize,
    /// MTGA plain-text decklist export for loading into the Desktop Deckbuilder / Advisor.
    pub mtga_export: String,
}

/// All 7 HSR planetary design packs in canonical release order (`EFX` included).
#[must_use]
pub fn load_all_hsr_expansion_packs() -> Vec<DesignPack> {
    vec![
        herta_space_station_pack(),
        belobog_jarilo_pack(),
        xianzhou_luofu_pack(),
        penacony_reverie_pack(),
        amphoreus_flamechase_pack(),
        cosmic_paths_pack(),
        efx_dfc_sagas_pack(),
    ]
}

/// Summarizes all 7 HSR planetary packs and extracts all 8 playable Commander precons.
#[must_use]
pub fn build_hsr_pack_catalog() -> (Vec<HsrExpansionPackSummary>, Vec<HsrPreconEntry>) {
    let packs = load_all_hsr_expansion_packs();
    let mut summaries = Vec::with_capacity(packs.len());
    let mut precons = Vec::new();

    for pack in packs {
        let dfc_face_count = pack
            .cards
            .iter()
            .filter(|c| c.collector_number.ends_with('a') || c.collector_number.ends_with('b'))
            .count();
        let planeswalker_count = pack.cards.iter().filter(|c| c.is_planeswalker()).count();
        let saga_count = pack
            .cards
            .iter()
            .filter(|c| c.card_types.contains(&ef_design_workbench::CardType::Saga))
            .count();

        summaries.push(HsrExpansionPackSummary {
            set_code: pack.header.set_code.clone(),
            pack_id: pack.header.pack_id.clone(),
            title: pack.header.title.clone(),
            planet_arc: pack.header.planet_arc.clone(),
            card_count: pack.cards.len(),
            dfc_face_count,
            planeswalker_count,
            saga_count,
            precon_count: pack.precons.len(),
        });

        for precon in &pack.precons {
            let main_qty: usize = precon.mainboard.iter().fold(0usize, |acc, s| {
                acc.saturating_add(usize::try_from(s.quantity).unwrap_or(usize::MAX))
            });
            precons.push(HsrPreconEntry {
                precon_id: precon.precon_id.clone(),
                set_code: pack.header.set_code.clone(),
                title: precon.title.clone(),
                archetype_tag: precon.archetype_tag.clone(),
                commanders: precon.commanders.clone(),
                strategy_guide: precon.strategy_guide.clone(),
                total_cards: main_qty + precon.commanders.len(),
                mtga_export: precon.export_mtga(),
            });
        }
    }

    (summaries, precons)
}

/// Bevy `Resource` hosting all Arena-polish, Commander politics, Limited, Replay Theater,
/// Audio/Haptics, Deck Upgrade Advisor, and 7-pack HSR expansion state for Desktop Bevy GUI.
#[allow(clippy::struct_excessive_bools)]
#[derive(Resource)]
pub struct ArenaPolishResource {
    /// Arena combat choreography controller (attack arrows, blockers, Skull/Crown badges).
    pub combat: CombatUxController,
    /// Last combat sync signature to avoid unnecessary churn.
    pub last_combat_turn_phase: (u32, PhaseStop),
    /// 11-step interactive phase rail, banners, flights, and HSR emote wheel controller.
    pub cinema: TurnPhaseCinemaState,
    /// Toggle for displaying the 10-emote HSR wheel overlay inside the tabletop.
    pub emote_wheel_open: bool,
    /// Multiplayer Commander politics HUD (deals, Oathbreaker, 4x4 partner damage, trackers, radar).
    pub politics: PoliticsHudController,
    /// Toggle for displaying the expandable Commander politics drawer during live matches.
    pub politics_panel_open: bool,
    /// Scry / Surveil / Tutor / Cascade seat-redacted modal picker controller.
    pub library_modal: LibraryModalController,
    /// Interactive `.efreplay` Match Replay Theater player (All-Modes Hub & Post-Match Summary).
    pub replay: ReplayTheaterPlayer,
    /// Toggle for showing the inline Replay Theater panel on the Post-Match Summary screen.
    pub summary_replay_open: bool,
    /// Deterministic pure-integer tabletop foley / OST / haptics director.
    pub audio: TabletopAudioHapticsDirector,
    /// Monotonic deterministic clock (ms) feeding audio/cinema dispatchers.
    pub logical_clock_ms: u64,
    /// Total foley/audio cues dispatched across the session.
    pub total_audio_cues_dispatched: u64,
    /// Last event name & outcome logged from `TabletopAudioHapticsDirector`.
    pub last_audio_cue_label: Option<String>,
    /// Most recent `EventDispatchReport` for inspection & verification.
    pub last_audio_report: Option<EventDispatchReport>,
    /// 8-player Booster Draft Pod & 6-pack Sealed Pool builder controller.
    pub limited: LimitedArenaController,
    /// Active Limited UI mode (`BoosterDraft` or `Sealed`).
    pub limited_mode: LimitedMode,
    /// Deterministic Commander deck diff changelog, pillar-ratio audit & mana-base advisor.
    pub advisor: DeckUpgradeAdvisor,
    /// Baseline decklist text used by the diff changelog inside the Deckbuilder screen.
    pub advisor_baseline_decklist: Option<String>,
    /// Most recent single-deck upgrade report.
    pub last_advice: Option<DeckUpgradeReport>,
    /// Most recent revision diff + before/after advice report.
    pub last_revision_advice: Option<RevisionAdviceReport>,
    /// Toggle for expanding the Deck Upgrade Advisor panel inside the Deckbuilder screen.
    pub advisor_panel_open: bool,
    /// All 7 HSR planetary expansion packs (including `EFX`).
    pub expansion_packs: Vec<HsrExpansionPackSummary>,
    /// All 8 HSR Commander precons across all 7 packs (including `EFX` SAM & Kafka).
    pub expansion_precons: Vec<HsrPreconEntry>,
    /// Currently selected expansion precon ID from the Desktop precon/pack selector.
    pub selected_precon_id: Option<String>,
    /// Optional set code filter inside the expansion pack browser (`None` = all 7 packs).
    pub selected_pack_filter: Option<String>,
    /// Last human-readable status message emitted by any polish subsystem.
    pub polish_status_message: Option<String>,
}

impl Default for ArenaPolishResource {
    fn default() -> Self {
        Self::new()
    }
}

impl ArenaPolishResource {
    /// Builds a fresh Desktop polish resource pre-seeded with deterministic showcase data so
    /// every newly mounted panel is immediately inspectable and interactive offline.
    #[must_use]
    pub fn new() -> Self {
        let mut combat = CombatUxController::new();
        seed_default_combat_preview(&mut combat);

        let cinema = TurnPhaseCinemaState::new(1, 0, 0, PhaseRailStep::Main1, false);

        let mut politics = PoliticsHudController::new_commander_pod();
        let _ = politics.update_seat_board(SeatBoardInput {
            seat: 0,
            life: 40,
            total_power: 7,
            open_mana: 2,
            hand_count: 6,
        });
        let _ = politics.trackers_mut().set_monarch(0);
        let _ = politics.trackers_mut().take_initiative(1);
        let _ = politics
            .trackers_mut()
            .venture_undercity(1, Some(UndercityRoom::LostWell));

        let replay = build_default_replay_player();
        let audio = TabletopAudioHapticsDirector::new(DirectorConfig::default())
            .expect("default tabletop audio/haptics config valid");

        let pool = CardPool::from_hsr_combined();
        let limited = LimitedArenaController::new_standard_8p_draft(pool, 0xEF68_D4AF_0001)
            .expect("default 8-player HSR draft pod valid");

        let (expansion_packs, expansion_precons) = build_hsr_pack_catalog();
        let selected_precon_id = expansion_precons.first().map(|p| p.precon_id.clone());

        let mut res = Self {
            combat,
            last_combat_turn_phase: (1, PhaseStop::Main1),
            cinema,
            emote_wheel_open: false,
            politics,
            politics_panel_open: false,
            library_modal: LibraryModalController::new(),
            replay,
            summary_replay_open: false,
            audio,
            logical_clock_ms: 0,
            total_audio_cues_dispatched: 0,
            last_audio_cue_label: None,
            last_audio_report: None,
            limited,
            limited_mode: LimitedMode::BoosterDraft,
            advisor: DeckUpgradeAdvisor::default_commander(),
            advisor_baseline_decklist: None,
            last_advice: None,
            last_revision_advice: None,
            advisor_panel_open: false,
            expansion_packs,
            expansion_precons,
            selected_precon_id,
            selected_pack_filter: None,
            polish_status_message: None,
        };

        // Pre-seed the advisor with the first expansion precon so the Deckbuilder advisor panel
        // shows concrete pillar ratios and mana-base checks immediately when opened.
        if let Some(first) = res.expansion_precons.first().cloned() {
            res.advisor_baseline_decklist = Some(first.mtga_export.clone());
            res.run_advisor_on_mtga(&first.mtga_export);
        }

        res
    }

    /// Maps an `ef-arena-gui-state` [`PhaseStop`] to the 11-step [`PhaseRailStep`].
    #[must_use]
    pub const fn map_phase_stop(stop: PhaseStop) -> PhaseRailStep {
        match stop {
            PhaseStop::Upkeep => PhaseRailStep::Upkeep,
            PhaseStop::Draw => PhaseRailStep::Draw,
            PhaseStop::Main1 => PhaseRailStep::Main1,
            PhaseStop::Combat => PhaseRailStep::BeginCombat,
            PhaseStop::Attackers => PhaseRailStep::DeclareAttackers,
            PhaseStop::Blockers => PhaseRailStep::DeclareBlockers,
            PhaseStop::Damage => PhaseRailStep::CombatDamage,
            PhaseStop::Main2 => PhaseRailStep::Main2,
            PhaseStop::End => PhaseRailStep::EndStep,
        }
    }

    /// Synchronizes the combat preview, 11-step phase rail, and audio phase cue when the live
    /// tabletop snapshot advances turn or phase.
    pub fn sync_from_live_table(&mut self, table: &GuiTableView) {
        let key = (table.turn_number, table.current_phase);
        if key != self.last_combat_turn_phase {
            self.last_combat_turn_phase = key;
            let rail_step = Self::map_phase_stop(table.current_phase);
            self.cinema.phase_rail.turn_number = table.turn_number;
            self.cinema.phase_rail.active_seat = table.active_seat;
            self.cinema.phase_rail.priority_seat = table.priority_seat;
            self.cinema.phase_rail.active_step = rail_step;
            if table.current_phase == PhaseStop::Upkeep {
                let _ = self.cinema.trigger_turn_banner(
                    table.local_player.seat,
                    table.active_seat,
                    format!("P{}", u16::from(table.active_seat) + 1),
                    table.turn_number,
                );
                self.dispatch_audio_event("turn_start", TabletopAudioEvent::TurnStartChime);
            } else if table.current_phase == PhaseStop::Combat {
                let _ = self.cinema.trigger_combat_banner();
                self.dispatch_audio_event("phase_combat", TabletopAudioEvent::PriorityWarningTick);
            } else {
                self.dispatch_audio_event("phase_change", TabletopAudioEvent::PriorityWarningTick);
            }
        }

        // Keep Politics Threat Radar synced with live table board state.
        let local = &table.local_player;
        let _ = self.politics.update_seat_board(SeatBoardInput {
            seat: local.seat,
            life: local.life,
            total_power: local
                .battlefield
                .iter()
                .filter_map(|c| c.power)
                .fold(0_u32, |acc, p| {
                    acc.saturating_add(u32::try_from(p.max(0)).unwrap_or(u32::MAX))
                }),
            open_mana: u16::try_from(local.battlefield.iter().filter(|c| !c.tapped).count())
                .unwrap_or(u16::MAX),
            hand_count: u8::try_from(local.hand.len()).unwrap_or(u8::MAX),
        });
        for opp in &table.opponents {
            let _ = self.politics.update_seat_board(SeatBoardInput {
                seat: opp.seat,
                life: opp.life,
                total_power: opp
                    .battlefield
                    .iter()
                    .filter_map(|c| c.power)
                    .fold(0_u32, |acc, p| {
                        acc.saturating_add(u32::try_from(p.max(0)).unwrap_or(u32::MAX))
                    }),
                open_mana: u16::try_from(opp.battlefield.iter().filter(|c| !c.tapped).count())
                    .unwrap_or(u16::MAX),
                hand_count: u8::try_from(opp.hand_count).unwrap_or(u8::MAX),
            });
        }
    }

    /// Dispatches a deterministic foley/audio/haptics cue and advances the logical clock.
    pub fn dispatch_audio_event(&mut self, label: &str, event: TabletopAudioEvent) {
        self.logical_clock_ms = self.logical_clock_ms.saturating_add(75);
        if let Ok(report) = self.audio.trigger(self.logical_clock_ms, &event) {
            self.total_audio_cues_dispatched = self.total_audio_cues_dispatched.saturating_add(1);
            let haptic_bps = report.haptic.as_ref().map_or(0, |h| h.low_freq_bps);
            self.last_audio_cue_label = Some(format!(
                "{label} ({:?}, haptic={haptic_bps} bps)",
                report.outcome
            ));
            self.last_audio_report = Some(report);
        }
    }

    /// Dispatches a card-cast foley cue.
    pub fn cue_card_cast(&mut self, mana_value: u16, is_instant: bool) {
        self.dispatch_audio_event(
            "card_cast",
            TabletopAudioEvent::SpellCastWhoosh {
                mv: mana_value,
                instant: is_instant,
            },
        );
    }

    /// Dispatches a land-drop foley cue.
    pub fn cue_land_drop(&mut self, color: AudioManaColor) {
        self.dispatch_audio_event("land_drop", TabletopAudioEvent::LandDropThud { color });
    }

    /// Dispatches a combat attack impact foley cue.
    pub fn cue_attack(&mut self, damage: u32, lethal: bool) {
        self.dispatch_audio_event(
            "attack",
            TabletopAudioEvent::CombatImpact {
                damage,
                trample: false,
                lethal,
            },
        );
    }

    /// Dispatches a card-draw / hand-fan flick foley cue.
    pub fn cue_draw(&mut self) {
        self.dispatch_audio_event("draw", TabletopAudioEvent::HandFanFlick);
    }

    /// Dispatches a commander-summon fanfare & emote cue.
    pub fn cue_emote(&mut self, seat: u8, kind: EmoteKind) {
        self.logical_clock_ms = self.logical_clock_ms.saturating_add(120);
        let outcome = self
            .cinema
            .emotes
            .send_emote(seat, kind, self.logical_clock_ms);
        self.dispatch_audio_event(
            &format!("emote_{}", kind.label()),
            TabletopAudioEvent::CommanderSummonFanfare {
                hsr_path: HsrPath::Trailblaze,
            },
        );
        self.polish_status_message = Some(format!("Emote {} -> {:?}", kind.label(), outcome));
    }

    /// Toggles a stop pin on the 11-step phase rail for the local seat.
    pub fn toggle_phase_rail_pin(&mut self, seat: u8, step: PhaseRailStep) {
        let now_pinned = self
            .cinema
            .phase_rail
            .toggle_stop_pin(seat, step, StopPinScope::Both);
        self.dispatch_audio_event("phase_pin", TabletopAudioEvent::CardHoverRustle);
        self.polish_status_message = Some(format!(
            "Phase stop {:?}: {}",
            step,
            if now_pinned { "PINNED" } else { "cleared" }
        ));
    }

    /// Cycles auto-pass mode (`None -> PassUntilResponse -> PassTurn -> FullControl -> None`).
    pub fn cycle_auto_pass(&mut self, seat: u8) {
        let next = match self.cinema.phase_rail.auto_pass_mode(seat) {
            AutoPassMode::None => AutoPassMode::PassUntilResponse,
            AutoPassMode::PassUntilResponse => AutoPassMode::PassTurn,
            AutoPassMode::PassTurn => AutoPassMode::FullControl,
            AutoPassMode::FullControl => AutoPassMode::None,
        };
        self.cinema.phase_rail.set_auto_pass(seat, next);
        self.polish_status_message = Some(format!("Auto-pass mode: {next:?}"));
    }

    /// Opens a sample Scry 2 modal for the local seat.
    pub fn open_demo_scry(&mut self, seat: u8) {
        let cards = sample_library_cards();
        let _ = self
            .library_modal
            .open_scry(seat, "Astral Compass Scry 2", cards);
        self.dispatch_audio_event("scry_open", TabletopAudioEvent::HandFanFlick);
        self.polish_status_message = Some("Opened Scry 2 modal".to_owned());
    }

    /// Opens a sample Surveil 2 modal for the local seat.
    pub fn open_demo_surveil(&mut self, seat: u8) {
        let cards = sample_library_cards();
        let _ = self
            .library_modal
            .open_surveil(seat, "Memory Zone Surveil 2", cards);
        self.dispatch_audio_event("surveil_open", TabletopAudioEvent::HandFanFlick);
        self.polish_status_message = Some("Opened Surveil 2 modal".to_owned());
    }

    /// Opens a sample searchable Tutor modal (with CR 701.19b FailToFind) for the local seat.
    pub fn open_demo_tutor(&mut self, seat: u8) {
        let cards = sample_library_cards();
        let _ = self.library_modal.open_tutor(
            seat,
            "Express Supply Tutor",
            cards,
            TutorPredicate::BasicLand,
            TutorDestination::Hand,
            false,
        );
        self.dispatch_audio_event("tutor_open", TabletopAudioEvent::CardHoverRustle);
        self.polish_status_message =
            Some("Opened searchable Tutor modal (FailToFind ready)".to_owned());
    }

    /// Opens a sample Cascade reveal strip modal for the local seat.
    pub fn open_demo_cascade(&mut self, seat: u8) {
        let cards = sample_library_cards();
        let _ = self
            .library_modal
            .open_cascade(seat, "Stellaron Surge", 4, cards, 0xCA5C_AD31);
        self.dispatch_audio_event(
            "cascade_open",
            TabletopAudioEvent::SpellCastWhoosh {
                mv: 4,
                instant: false,
            },
        );
        self.polish_status_message = Some("Opened Cascade reveal strip".to_owned());
    }

    /// Switches Limited mode between 8-player Booster Draft Pod and 6-pack Sealed Pool builder.
    pub fn switch_limited_mode(&mut self, mode: LimitedMode) {
        let pool = CardPool::from_hsr_combined();
        let built = match mode {
            LimitedMode::BoosterDraft => {
                LimitedArenaController::new_standard_8p_draft(pool, 0xEF68_D4AF_0001)
            }
            LimitedMode::SealedPool => {
                LimitedArenaController::new_sealed_event(pool, 0xEF68_5EA1_0002)
            }
        };
        if let Ok(controller) = built {
            self.limited = controller;
            self.limited_mode = mode;
            self.polish_status_message = Some(format!("Switched Limited mode to {mode:?}"));
        }
    }

    /// Runs the Deck Upgrade Advisor on a raw MTGA decklist string (and diffs against baseline if set).
    pub fn run_advisor_on_mtga(&mut self, current_raw: &str) {
        let Ok(current) = import_decklist(current_raw, Some(DecklistFormat::MtgaText)) else {
            self.last_advice = None;
            self.last_revision_advice = None;
            self.polish_status_message =
                Some("Advisor: failed to parse current decklist".to_owned());
            return;
        };
        self.last_advice = Some(self.advisor.advise(&current));
        if let Some(baseline_raw) = self.advisor_baseline_decklist.as_deref()
            && let Ok(baseline) = import_decklist(baseline_raw, Some(DecklistFormat::MtgaText))
        {
            self.last_revision_advice = Some(self.advisor.compare_and_advise(&baseline, &current));
        } else {
            self.last_revision_advice = None;
        }
        self.polish_status_message = Some("Deck Upgrade Advisor audit refreshed".to_owned());
    }

    /// Snapshots the given raw decklist as the revision diff baseline.
    pub fn snapshot_advisor_baseline(&mut self, baseline_raw: &str) {
        self.advisor_baseline_decklist = Some(baseline_raw.to_owned());
        self.run_advisor_on_mtga(baseline_raw);
        self.polish_status_message = Some("Saved advisor revision diff baseline".to_owned());
    }

    /// Returns the currently selected precon entry from the 8-precon / 7-pack catalog.
    #[must_use]
    pub fn selected_precon(&self) -> Option<&HsrPreconEntry> {
        let id = self.selected_precon_id.as_deref()?;
        self.expansion_precons.iter().find(|p| p.precon_id == id)
    }

    /// Records a friendly truce deal in the Commander politics ledger.
    pub fn propose_and_accept_demo_truce(&mut self, a: u8, b: u8) {
        if let Ok(deal_id) =
            self.politics
                .propose_deal(a, b, DealKind::NonAggressionTruce { turns: 2 })
        {
            let _ = self.politics.accept_deal(deal_id, b);
            self.polish_status_message = Some(format!(
                "Truce accepted between P{} and P{}",
                u16::from(a) + 1,
                u16::from(b) + 1
            ));
        }
    }

    /// Clears match-scoped transient polish state for a clean match restart while preserving
    /// persistent user/catalog state (audio director & counters, Limited pool/mode, Advisor
    /// baseline/advice, expansion pack catalog & filter, and replay player).
    pub fn reset_for_new_match(&mut self) {
        self.combat = CombatUxController::new();
        self.last_combat_turn_phase = (1, PhaseStop::Main1);
        self.cinema = TurnPhaseCinemaState::new(1, 0, 0, PhaseRailStep::Main1, false);
        self.emote_wheel_open = false;
        self.politics = PoliticsHudController::new_commander_pod();
        self.politics_panel_open = false;
        self.library_modal = LibraryModalController::new();
        self.summary_replay_open = false;
        self.last_audio_cue_label = None;
        self.last_audio_report = None;
        self.polish_status_message = None;
    }
}

fn seed_default_combat_preview(combat: &mut CombatUxController) {
    let mut attacker = CombatCreature::new("atk-stelle", "Stelle, Trailblazer", 0, 4, 4);
    attacker.keywords = BTreeSet::from([CombatKeyword::Trample]);
    attacker.anchor_bps = ViewportPoint::new(3500, 6800);
    let blocker = CombatCreature::new("blk-gepard", "Gepard, Shield Captain", 1, 2, 5);
    let mut commander = CombatCreature::new("atk-firefly", "Firefly / SAM", 0, 5, 4);
    commander.is_commander = true;
    commander.anchor_bps = ViewportPoint::new(6200, 6800);

    combat.register_creature(attacker);
    combat.register_creature(blocker);
    combat.register_creature(commander);
    combat.register_defender(DefenderState::new(1, 32, ViewportPoint::new(5000, 1400)));
    combat.register_defender(DefenderState::new(2, 38, ViewportPoint::new(8200, 2200)));
    let _ = combat.attack_all_legal(0, 1);
    let _ = combat.declare_blocker("blk-gepard", "atk-stelle");
}

fn sample_library_cards() -> Vec<LibraryCard> {
    vec![
        LibraryCard {
            card_id: "lib-1".to_owned(),
            name: "Plains".to_owned(),
            mana_value: 0,
            mana_cost: String::new(),
            supertypes: vec![ef_library_scry_tutor_ux::Supertype::Basic],
            types: vec![LibCardType::Land],
            subtypes: vec!["Plains".to_owned()],
            colors: vec![],
            type_line: "Basic Land - Plains".to_owned(),
            oracle_text: "({T}: Add {W}.)".to_owned(),
            power_toughness: None,
        },
        LibraryCard {
            card_id: "lib-2".to_owned(),
            name: "Sol Ring".to_owned(),
            mana_value: 1,
            mana_cost: "{1}".to_owned(),
            supertypes: vec![],
            types: vec![LibCardType::Artifact],
            subtypes: vec![],
            colors: vec![],
            type_line: "Artifact".to_owned(),
            oracle_text: "{T}: Add {C}{C}.".to_owned(),
            power_toughness: None,
        },
        LibraryCard {
            card_id: "lib-3".to_owned(),
            name: "Swords to Plowshares".to_owned(),
            mana_value: 1,
            mana_cost: "{W}".to_owned(),
            supertypes: vec![],
            types: vec![LibCardType::Instant],
            subtypes: vec![],
            colors: vec![ef_library_scry_tutor_ux::CardColor::White],
            type_line: "Instant".to_owned(),
            oracle_text: "Exile target creature.".to_owned(),
            power_toughness: None,
        },
    ]
}

fn build_default_replay_player() -> ReplayTheaterPlayer {
    let seats = vec![
        SeatConfig {
            seat: PlayerId(0),
            display_name: "Stelle".to_owned(),
            role: SeatRole::Human,
            deck: DeckId::AstralExpress,
        },
        SeatConfig {
            seat: PlayerId(1),
            display_name: "March 7th".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::BelobogCitadel,
        },
        SeatConfig {
            seat: PlayerId(2),
            display_name: "Dan Heng".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::XianzhouLuofu,
        },
        SeatConfig {
            seat: PlayerId(3),
            display_name: "Kafka".to_owned(),
            role: SeatRole::Bot,
            deck: DeckId::PenaconyReverie,
        },
    ];
    let rule0_override = LobbyRulesetOverride {
        starting_life_override: Some(40),
        custom_label: Some("Standard Desktop Pod".to_owned()),
        ..LobbyRulesetOverride::default()
    };
    let base = builtin_ruleset(FormatId::Commander);
    let effective = apply_ruleset_override(&base, &rule0_override, 0, 0).expect("valid rule0");
    let seed = 0xEF68_0002_CAFE_BABE;

    let mut session = CommanderLiveSession::new(SessionConfig::new(seed, seats.clone()))
        .expect("default replay session init");
    apply_starting_life(&mut session, effective.ruleset.starting_life);

    let scripted = [
        (
            0_u8,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            1,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            2,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            3,
            ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            },
        ),
        (
            1,
            ClientCommand::ChatEmote {
                emote_id: "good_game".to_owned(),
                message: "Good game, Express crew!".to_owned(),
            },
        ),
        (2, ClientCommand::Concede),
        (3, ClientCommand::Concede),
        (1, ClientCommand::Concede),
    ];

    let mut commands = Vec::with_capacity(scripted.len());
    for (seq, (seat, cmd)) in (1_u64..).zip(scripted) {
        let outcome = session
            .submit_command(PlayerId(u32::from(seat)), cmd.clone())
            .expect("default replay command");
        commands.push(ReplayCommandRecord {
            seq,
            seat,
            command: cmd,
            state_digest_after: session.replay_digest(),
            turn_number: session.turn_number(),
            phase: session.phase(),
            summary: outcome.summary,
        });
    }

    let parsed = ParsedReplay {
        header: ReplayHeader {
            version: REPLAY_FORMAT_VERSION,
            room_id: "desktop-pod-replay".to_owned(),
            room_name: "Desktop Commander Match Replay".to_owned(),
            format: FormatId::Commander,
            seed,
            seats,
            rule0_override,
            effective_ruleset_hash: effective.effective_ruleset_hash,
            starting_life: effective.ruleset.starting_life,
            chess_clock_secs: 0,
            custom_decks: Vec::new(),
        },
        footer: ReplayFooter {
            total_commands: commands.len(),
            final_digest: session.replay_digest(),
            winner: session.winner(),
        },
        commands,
    };
    let jsonl = export_efreplay_jsonl(&parsed).expect("export default replay jsonl");
    ReplayTheaterPlayer::from_efreplay_jsonl(&jsonl).expect("load default replay player")
}

/// Renders the compact 11-step interactive phase rail, HSR emote wheel toggle/bubbles, and
/// foley audio/haptics readout inside the Live Tabletop view.
pub(crate) fn spawn_phase_rail_and_emote_bar(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
    local_seat: u8,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(5.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(4.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_label(row, "11-Step Rail:", 10.0, COLOR_GOLD);
                    for step in PhaseRailStep::ALL {
                        let active = polish.cinema.phase_rail.active_step == step;
                        let pinned = polish.cinema.phase_rail.is_stop_pinned(local_seat, step);
                        let short = match step {
                            PhaseRailStep::Untap => "UTP",
                            PhaseRailStep::Upkeep => "UPK",
                            PhaseRailStep::Draw => "DRW",
                            PhaseRailStep::Main1 => "M1",
                            PhaseRailStep::BeginCombat => "BC",
                            PhaseRailStep::DeclareAttackers => "ATK",
                            PhaseRailStep::DeclareBlockers => "BLK",
                            PhaseRailStep::CombatDamage => "DMG",
                            PhaseRailStep::Main2 => "M2",
                            PhaseRailStep::EndStep => "END",
                            PhaseRailStep::Cleanup => "CLN",
                        };
                        let label = if pinned {
                            format!("{short}*")
                        } else {
                            short.to_owned()
                        };
                        spawn_button(
                            row,
                            label,
                            ArenaButtonAction::PolishTogglePhasePin(step),
                            if active {
                                COLOR_EMERALD
                            } else if pinned {
                                COLOR_GOLD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if active { COLOR_CARD } else { COLOR_PANEL },
                        );
                    }
                    let pass_mode = polish.cinema.phase_rail.auto_pass_mode(local_seat);
                    spawn_button(
                        row,
                        format!("AutoPass: {pass_mode:?}"),
                        ArenaButtonAction::PolishCycleAutoPass,
                        COLOR_SAPPHIRE,
                        COLOR_PANEL,
                    );
                    spawn_button(
                        row,
                        if polish.emote_wheel_open {
                            "Hide Emotes"
                        } else {
                            "Emote Wheel"
                        },
                        ArenaButtonAction::PolishToggleEmoteWheel,
                        COLOR_TEAL,
                        COLOR_PANEL,
                    );
                    spawn_button(
                        row,
                        if polish.politics_panel_open {
                            "Hide Politics"
                        } else {
                            "Politics HUD"
                        },
                        ArenaButtonAction::PolishTogglePoliticsPanel,
                        COLOR_AMBER,
                        COLOR_PANEL,
                    );
                    let muted = polish.audio.config().accessibility.muted;
                    spawn_button(
                        row,
                        format!(
                            "Audio: {} ({} cues)",
                            if muted { "MUTED" } else { "ON" },
                            polish.total_audio_cues_dispatched
                        ),
                        ArenaButtonAction::PolishToggleAudioMute,
                        if muted { COLOR_CRIMSON } else { COLOR_EMERALD },
                        COLOR_PANEL,
                    );
                });

            if let Some(cue) = &polish.last_audio_cue_label {
                spawn_label(
                    panel,
                    format!("Last Foley/Haptic: {cue}"),
                    10.0,
                    COLOR_TEXT_MUTED,
                );
            }

            // Active emote bubbles
            let visible = polish.cinema.emotes.visible_emotes(polish.logical_clock_ms);
            if !visible.is_empty() {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(6.0),
                        ..Default::default()
                    })
                    .with_children(|bubbles| {
                        for ev in visible {
                            spawn_label(
                                bubbles,
                                format!(
                                    "[P{} Emote] \"{}\"",
                                    u16::from(ev.seat) + 1,
                                    ev.kind.label()
                                ),
                                11.0,
                                COLOR_GOLD,
                            );
                        }
                    });
            }

            // HSR Emote Wheel picker
            if polish.emote_wheel_open {
                panel
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|wheel| {
                        for kind in EmoteKind::ALL {
                            spawn_button(
                                wheel,
                                kind.label(),
                                ArenaButtonAction::PolishSendEmote(kind),
                                COLOR_GOLD,
                                COLOR_CARD,
                            );
                        }
                    });
            }
        });
}

/// Renders combat attack arrows, blocker assignments, and predicted damage / Skull / Crown badges.
pub(crate) fn spawn_combat_choreography_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
) {
    let prediction = polish.combat.predict_combat_outcomes();
    let arrows = polish.combat.arrows();
    let attacker_count = polish.combat.attackers().len();
    let blocker_count: usize = polish
        .combat
        .blockers()
        .values()
        .fold(0usize, |acc, v| acc.saturating_add(v.len()));

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(6.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL),
            BorderColor::all(COLOR_AMBER),
        ))
        .with_children(|box_node| {
            box_node
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    spawn_label(
                        hdr,
                        format!(
                            "Combat Choreography - {} arrows | {} atk / {} blk",
                            arrows.len(),
                            attacker_count,
                            blocker_count
                        ),
                        11.0,
                        COLOR_AMBER,
                    );
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|btns| {
                        spawn_button(
                            btns,
                            "Attack All Legal",
                            ArenaButtonAction::PolishCombatAttackAll,
                            COLOR_CRIMSON,
                            COLOR_PANEL_ALT,
                        );
                        spawn_button(
                            btns,
                            "Auto-Block",
                            ArenaButtonAction::PolishCombatAutoBlock,
                            COLOR_SAPPHIRE,
                            COLOR_PANEL_ALT,
                        );
                        spawn_button(
                            btns,
                            "Clear Combat",
                            ArenaButtonAction::PolishCombatClear,
                            COLOR_BORDER_MUTED,
                            COLOR_PANEL_ALT,
                        );
                    });
                });

            // Predicted creature outcome badges (Skull / Crown / Damage)
            if !prediction.creatures.is_empty() {
                box_node
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        column_gap: Val::Px(8.0),
                        ..Default::default()
                    })
                    .with_children(|badges| {
                        for outcome in &prediction.creatures {
                            let badge = if outcome.badges.iter().any(|b| {
                                matches!(
                                    b,
                                    OutcomeBadge::LethalToDefender
                                        | OutcomeBadge::LethalCommanderDamage(_)
                                )
                            }) {
                                "[CROWN: Lethal!]"
                            } else if outcome
                                .badges
                                .iter()
                                .any(|b| matches!(b, OutcomeBadge::DiesInCombat))
                            {
                                "[SKULL: Dies]"
                            } else if outcome
                                .badges
                                .iter()
                                .any(|b| matches!(b, OutcomeBadge::UnblockedFor(_)))
                            {
                                "[Unblocked]"
                            } else {
                                "[Survives]"
                            };
                            spawn_label(
                                badges,
                                format!(
                                    "{} -> {} (dmg {}, life_hit {})",
                                    outcome.creature_id,
                                    badge,
                                    outcome.damage_received_total,
                                    outcome.damage_to_player
                                ),
                                10.0,
                                if badge.contains("CROWN") {
                                    COLOR_GOLD
                                } else if badge.contains("SKULL") {
                                    COLOR_CRIMSON
                                } else {
                                    COLOR_TEXT_MUTED
                                },
                            );
                        }
                    });
            }
            for def in &prediction.defenders {
                let lethal_tag = if def.lethal_by_life || def.lethal_by_commander {
                    " [CROWN LETHAL]"
                } else {
                    ""
                };
                spawn_label(
                    box_node,
                    format!(
                        "Seat {} predicted: -{} life (remaining {}){lethal_tag}",
                        u16::from(def.seat) + 1,
                        def.combat_damage_taken,
                        def.projected_life
                    ),
                    10.0,
                    COLOR_TEXT,
                );
            }
        });
}

/// Marker component tagging the Politics/Ante panel guarantee pills row.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoliticsGuaranteePillsMarker;

/// Renders the Commander Politics HUD (Table Deals / Oathbreaker, partner-aware 4x4 commander
/// damage matrix, Monarch/Initiative/Undercity/Poison/Storm trackers, and Threat Radar).
pub(crate) fn spawn_commander_politics_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
) {
    if !polish.politics_panel_open {
        return;
    }
    let snap = polish.politics.snapshot();
    let radar = &snap.threat_radar;
    let trackers = &snap.trackers;

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|panel| {
            crate::desktop_hub::spawn_guarantee_pills_row(panel, PoliticsGuaranteePillsMarker);
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(8.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    let archenemy = radar
                        .archenemy_seat
                        .map_or_else(|| "None".to_owned(), |s| format!("Seat {}", u16::from(s) + 1));
                    spawn_label(
                        hdr,
                        format!(
                            "Commander Politics HUD - Threat Radar Archenemy: {archenemy}"
                        ),
                        12.0,
                        COLOR_GOLD,
                    );
                    spawn_button(
                        hdr,
                        "Propose Truce (P1-P2)",
                        ArenaButtonAction::PolishProposeDemoTruce,
                        COLOR_EMERALD,
                        COLOR_CARD,
                    );
                });

            let monarch = trackers
                .monarch
                .map_or_else(|| "None".to_owned(), |s| format!("P{}", u16::from(s) + 1));
            let initiative = trackers
                .initiative
                .map_or_else(|| "None".to_owned(), |s| format!("P{}", u16::from(s) + 1));
            spawn_label(
                panel,
                format!(
                    "Monarch: {monarch}  |  Initiative: {initiative}  |  Day/Night: {:?}  |  Storm: {}",
                    trackers.day_night,
                    trackers.storm_count,
                ),
                11.0,
                COLOR_TEXT,
            );

            // Deals & Oathbreaker reputations
            let oathbreakers: Vec<String> = snap
                .reputations
                .iter()
                .filter(|r| r.oathbreaker_badge)
                .map(|r| format!("P{}", u16::from(r.seat) + 1))
                .collect();
            spawn_label(
                panel,
                format!(
                    "Table Deals: {}  |  Oathbreakers: {}",
                    snap.deals.len(),
                    if oathbreakers.is_empty() {
                        "None".to_owned()
                    } else {
                        oathbreakers.join(", ")
                    }
                ),
                11.0,
                COLOR_TEAL,
            );

            // Partner-aware 4x4 commander damage summary (slot 0 + slot 1 never pooled)
            for defender in 0..snap.seat_count {
                let mut parts = Vec::new();
                for attacker in 0..snap.seat_count {
                    let s0 = snap
                        .commander_damage
                        .damage_dealt(attacker, 0, defender)
                        .unwrap_or(0);
                    let s1 = snap
                        .commander_damage
                        .damage_dealt(attacker, 1, defender)
                        .unwrap_or(0);
                    if s0 > 0 || s1 > 0 || attacker != defender {
                        parts.push(format!("P{}[{s0}/{s1}]", u16::from(attacker) + 1));
                    }
                }
                let poison = trackers.counters_for(defender).map_or(0, |c| c.poison);
                let threat_bps = radar
                    .seats
                    .get(usize::from(defender))
                    .map_or(0, |s| s.score_bps);
                spawn_label(
                    panel,
                    format!(
                        "Def P{} | Poison: {poison} | Threat: {threat_bps} bps | CmdDmg: {}",
                        u16::from(defender) + 1,
                        parts.join(" ")
                    ),
                    10.0,
                    COLOR_TEXT_MUTED,
                );
            }
        });
}

/// Renders the Scry / Surveil / Tutor / Cascade picker trigger strip and active modal overlay.
pub(crate) fn spawn_library_modal_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
    local_seat: u8,
) {
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            align_items: AlignItems::Center,
            ..Default::default()
        })
        .with_children(|row| {
            spawn_label(row, "Library Modals:", 10.0, COLOR_TEXT_MUTED);
            spawn_button(
                row,
                "Scry 2",
                ArenaButtonAction::PolishOpenScry,
                COLOR_SAPPHIRE,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                row,
                "Surveil 2",
                ArenaButtonAction::PolishOpenSurveil,
                COLOR_TEAL,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                row,
                "Tutor",
                ArenaButtonAction::PolishOpenTutor,
                COLOR_GOLD,
                COLOR_PANEL_ALT,
            );
            spawn_button(
                row,
                "Cascade",
                ArenaButtonAction::PolishOpenCascade,
                COLOR_AMBER,
                COLOR_PANEL_ALT,
            );
        });

    let Some(view) = polish.library_modal.view_for_seat(local_seat) else {
        return;
    };

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(2.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_SAPPHIRE),
        ))
        .with_children(|modal| match view {
            ModalViewForSeat::ScrySurveil(v) => {
                spawn_label(
                    modal,
                    format!(
                        "Active {:?} Modal - {} (top: {}, secondary: {})",
                        v.kind, v.source_effect, v.top_count, v.secondary_count
                    ),
                    12.0,
                    COLOR_SAPPHIRE,
                );
                spawn_button(
                    modal,
                    "Confirm Scry/Surveil",
                    ArenaButtonAction::PolishConfirmLibraryModal,
                    COLOR_EMERALD,
                    COLOR_CARD,
                );
            }
            ModalViewForSeat::TutorSearch(v) => {
                spawn_label(
                    modal,
                    format!(
                        "Active Tutor Modal - {} (candidates: {}, fail_to_find_allowed: {})",
                        v.source_effect,
                        v.candidates.len(),
                        v.can_fail_to_find
                    ),
                    12.0,
                    COLOR_GOLD,
                );
                modal
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(6.0),
                        ..Default::default()
                    })
                    .with_children(|row| {
                        spawn_button(
                            row,
                            "Fail To Find (CR 701.19b)",
                            ArenaButtonAction::PolishTutorFailToFind,
                            COLOR_AMBER,
                            COLOR_CARD,
                        );
                        spawn_button(
                            row,
                            "Cancel",
                            ArenaButtonAction::PolishCancelLibraryModal,
                            COLOR_BORDER_MUTED,
                            COLOR_CARD,
                        );
                    });
            }
            ModalViewForSeat::CascadeReveal(v) => {
                spawn_label(
                    modal,
                    format!(
                        "Active Cascade Reveal - {} (MV < {}, revealed: {})",
                        v.source_spell_name,
                        v.cascade_mv,
                        v.revealed_strip.len()
                    ),
                    12.0,
                    COLOR_AMBER,
                );
                spawn_button(
                    modal,
                    "Close Cascade Strip",
                    ArenaButtonAction::PolishCancelLibraryModal,
                    COLOR_EMERALD,
                    COLOR_CARD,
                );
            }
            ModalViewForSeat::MulliganBottom(v) => {
                spawn_label(
                    modal,
                    format!(
                        "Mulligan Bottom Modal (bottom required: {})",
                        v.required_bottom
                    ),
                    12.0,
                    COLOR_TEXT,
                );
                spawn_button(
                    modal,
                    "Cancel",
                    ArenaButtonAction::PolishCancelLibraryModal,
                    COLOR_BORDER_MUTED,
                    COLOR_CARD,
                );
            }
        });
}

/// Renders the Replay Theater scrubber, playback controls, perspective switcher, and highlights
/// inside both the All-Modes Hub and the Post-Match Summary screen.
pub(crate) fn spawn_replay_theater_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
) {
    let player = &polish.replay;
    let cur = player.current_frame();
    let max_frame = player.max_frame();
    let perspective = player.perspective();
    let playback_state = player.playback_state();
    let highlights = player.highlights();

    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_SAPPHIRE),
        ))
        .with_children(|panel| {
            spawn_label(
                panel,
                format!(
                    "Replay Theater - Frame {cur}/{max_frame}  |  State: {playback_state:?}  |  Perspective: {perspective:?}  |  Highlights: {}",
                    highlights.len()
                ),
                13.0,
                COLOR_GOLD,
            );
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|row| {
                    spawn_button(
                        row,
                        "Prev Frame",
                        ArenaButtonAction::PolishReplayStepBack,
                        COLOR_BORDER_MUTED,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Play",
                        ArenaButtonAction::PolishReplayPlay,
                        COLOR_EMERALD,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Pause",
                        ArenaButtonAction::PolishReplayPause,
                        COLOR_AMBER,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Next Frame",
                        ArenaButtonAction::PolishReplayStepForward,
                        COLOR_SAPPHIRE,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Spectator View",
                        ArenaButtonAction::PolishReplaySetPerspective(
                            PerspectiveMode::SpectatorPublic,
                        ),
                        COLOR_TEAL,
                        COLOR_CARD,
                    );
                    spawn_button(
                        row,
                        "Omniscient View",
                        ArenaButtonAction::PolishReplaySetPerspective(PerspectiveMode::Omniscient),
                        COLOR_GOLD,
                        COLOR_CARD,
                    );
                });

            if let Ok(view) = player.current_view() {
                spawn_label(
                    panel,
                    format!(
                        "Turn {} | Phase: {:?} | Seats: {} | Digest: 0x{:016x}",
                        view.turn_number,
                        view.phase,
                        view.seats.len(),
                        player.current_state_digest()
                    ),
                    11.0,
                    COLOR_TEXT_MUTED,
                );
            }
        });
}

/// Marker component attached to each clickable Booster Draft pick card.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftPickCard {
    /// Physical card UID picked when clicked.
    pub card_uid: u64,
    /// True when this card holds the highest heuristic pick rating among offered cards.
    pub is_priority: bool,
    /// True when this card matches one of the signaled open colors.
    pub on_signal: bool,
}

/// Marker component for the pick-timer bar outer track.
#[derive(Component, Debug, Clone, Copy)]
pub struct DraftTimerBarTrack;

/// Marker component for the proportional pick-timer progress bar fill.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DraftTimerBarFill {
    /// Seconds remaining on the active pick timer.
    pub remaining_secs: u32,
    /// Configured full pick timer limit in seconds.
    pub limit_secs: u32,
}

/// Marker component for the root panel of the Booster Draft & Sealed builder view.
#[derive(Component, Debug, Clone, Copy)]
pub struct DraftSealedPanelRoot;

/// Marker component for the Booster Draft / Sealed mode switcher button row.
#[derive(Component, Debug, Clone, Copy)]
pub struct DraftModeButtonBar;

/// Marker component for the draft pick footer action bar containing `Auto-Draft Remaining`.
#[derive(Component, Debug, Clone, Copy)]
pub struct DraftActionFooterBar;

/// Visual palette for one color- and rarity-accented Booster Draft pick card.
#[derive(Debug, Clone, Copy)]
pub struct DraftPickCardPalette {
    /// Card resting background fill.
    pub bg: Color,
    /// Card hover background fill.
    pub hover: Color,
    /// Card pressed background fill.
    pub pressed: Color,
    /// Card outer border tint (rarity + priority aware).
    pub border: Color,
    /// Primary color-identity accent used for top bar & tags.
    pub accent: Color,
    /// Upper band color of the pure Bevy UI art plate.
    pub art_top: Color,
    /// Lower band color of the pure Bevy UI art plate.
    pub art_bottom: Color,
    /// `PICK >` footer bar background.
    pub footer_bg: Color,
    /// `PICK >` footer label foreground.
    pub footer_fg: Color,
}

/// Computes the proportional fill (`0.0..=1.0`), color, and pure-ASCII urgency tag for the
/// Booster Draft pick timer bar:
/// - `> 20s`: emerald/green (`"SAFE"`)
/// - `10..=20s`: amber (`"WARN"`)
/// - `< 10s`: crimson (`"CRIT"`)
#[must_use]
pub fn draft_timer_bar_style(remaining_secs: u32, limit_secs: u32) -> (f32, Color, &'static str) {
    let fraction = if limit_secs == 0 {
        0.0
    } else {
        (remaining_secs as f32 / limit_secs as f32).clamp(0.0, 1.0)
    };
    let (color, tag) = if remaining_secs > 20 {
        (COLOR_EMERALD, "SAFE")
    } else if remaining_secs >= 10 {
        (COLOR_AMBER, "WARN")
    } else {
        (COLOR_CRIMSON, "CRIT")
    };
    (fraction, color, tag)
}

/// Pure-ASCII booster pack slot tag for a collated [`PackSlot`].
#[must_use]
pub const fn draft_pack_slot_tag(slot: PackSlot) -> &'static str {
    match slot {
        PackSlot::RareMythic => "[SLOT:R/M]",
        PackSlot::Uncommon => "[SLOT:U]",
        PackSlot::Common => "[SLOT:C]",
        PackSlot::LandWildcard => "[SLOT:L/W]",
    }
}

/// Maps a `CardRarity` debug name to a compact pure-ASCII label and rarity border tint.
#[must_use]
pub fn draft_rarity_tag_and_color(rarity_debug: &str) -> (&'static str, Color) {
    match rarity_debug {
        "Mythic" => ("MYTHIC", Color::srgb(0.95, 0.45, 0.16)),
        "Rare" => ("RARE", Color::srgb(0.90, 0.72, 0.24)),
        "Uncommon" => ("UNCOM", Color::srgb(0.62, 0.78, 0.90)),
        _ => ("COMMON", Color::srgb(0.46, 0.52, 0.62)),
    }
}

/// Formats a [`ColorMask`] as a pure-ASCII WUBRG code (`"W"`, `"UB"`, `"C"`, etc.).
#[must_use]
pub fn draft_color_code(color_mask: ColorMask) -> String {
    let colors = color_mask.colors();
    if colors.is_empty() {
        return "C".to_owned();
    }
    colors
        .into_iter()
        .map(|c| match c {
            DraftColor::White => 'W',
            DraftColor::Blue => 'U',
            DraftColor::Black => 'B',
            DraftColor::Red => 'R',
            DraftColor::Green => 'G',
        })
        .collect()
}

/// Sanitizes arbitrary card strings to printable pure ASCII to guarantee zero tofu glyphs.
#[must_use]
pub fn draft_ascii_clean(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\u{2013}' | '\u{2014}' | '\u{2212}' => out.push('-'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push('"'),
            '\u{2026}' => out.push_str("..."),
            '\u{00b7}' | '\u{2022}' => out.push('|'),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn draft_identity_colors(card: &DraftCardInstance) -> (Color, Color, Color, Color) {
    if card.template.is_land {
        return (
            Color::srgb(0.68, 0.58, 0.38),
            Color::srgb(0.16, 0.14, 0.11),
            Color::srgb(0.24, 0.20, 0.14),
            Color::srgb(0.11, 0.09, 0.07),
        );
    }
    let colors = card.template.color_mask.colors();
    match colors.as_slice() {
        [] => (
            Color::srgb(0.68, 0.74, 0.82),
            Color::srgb(0.14, 0.17, 0.22),
            Color::srgb(0.20, 0.25, 0.32),
            Color::srgb(0.10, 0.12, 0.16),
        ),
        [DraftColor::White] => (
            Color::srgb(0.92, 0.85, 0.58),
            Color::srgb(0.18, 0.17, 0.13),
            Color::srgb(0.28, 0.25, 0.17),
            Color::srgb(0.12, 0.11, 0.08),
        ),
        [DraftColor::Blue] => (
            Color::srgb(0.28, 0.74, 0.98),
            Color::srgb(0.09, 0.16, 0.26),
            Color::srgb(0.12, 0.27, 0.44),
            Color::srgb(0.06, 0.11, 0.18),
        ),
        [DraftColor::Black] => (
            Color::srgb(0.70, 0.48, 0.90),
            Color::srgb(0.14, 0.11, 0.20),
            Color::srgb(0.23, 0.16, 0.33),
            Color::srgb(0.09, 0.07, 0.13),
        ),
        [DraftColor::Red] => (
            Color::srgb(0.96, 0.42, 0.26),
            Color::srgb(0.22, 0.11, 0.10),
            Color::srgb(0.36, 0.15, 0.13),
            Color::srgb(0.14, 0.07, 0.07),
        ),
        [DraftColor::Green] => (
            Color::srgb(0.28, 0.84, 0.54),
            Color::srgb(0.09, 0.18, 0.14),
            Color::srgb(0.13, 0.30, 0.21),
            Color::srgb(0.06, 0.12, 0.09),
        ),
        _ => (
            Color::srgb(0.92, 0.74, 0.28),
            Color::srgb(0.20, 0.16, 0.10),
            Color::srgb(0.32, 0.25, 0.13),
            Color::srgb(0.13, 0.10, 0.06),
        ),
    }
}

/// Computes the color-identity + rarity + priority visual palette for a draft pick card.
#[must_use]
pub fn draft_pick_card_palette(
    card: &DraftCardInstance,
    is_priority: bool,
    on_signal: bool,
) -> DraftPickCardPalette {
    let rarity_dbg = format!("{:?}", card.template.rarity);
    let (_r_tag, rarity_tint) = draft_rarity_tag_and_color(&rarity_dbg);
    let (accent, bg, art_top, art_bottom) = draft_identity_colors(card);

    let border = if is_priority {
        COLOR_GOLD
    } else if matches!(rarity_dbg.as_str(), "Mythic" | "Rare") {
        rarity_tint
    } else if on_signal {
        COLOR_TEAL
    } else {
        accent
    };

    let (footer_bg, footer_fg) = if is_priority {
        (COLOR_GOLD, Color::srgb(0.08, 0.06, 0.03))
    } else {
        (accent, Color::srgb(0.06, 0.08, 0.11))
    };

    DraftPickCardPalette {
        bg,
        hover: Color::srgb(0.20, 0.26, 0.36),
        pressed: Color::srgb(0.26, 0.34, 0.46),
        border,
        accent,
        art_top,
        art_bottom,
        footer_bg,
        footer_fg,
    }
}

#[allow(deprecated)]
fn spawn_draft_pick_card(
    parent: &mut ChildSpawnerCommands,
    card: &DraftCardInstance,
    is_priority: bool,
    on_signal: bool,
    is_reserved: bool,
) {
    let palette = draft_pick_card_palette(card, is_priority, on_signal);
    let rarity_dbg = format!("{:?}", card.template.rarity);
    let (rarity_tag, rarity_color) = draft_rarity_tag_and_color(&rarity_dbg);
    let slot_tag = draft_pack_slot_tag(card.slot);
    let color_code = draft_color_code(card.template.color_mask);
    let card_name = draft_ascii_clean(&card.template.name);
    let type_line = draft_ascii_clean(&card.template.type_line);
    let path_badge = card
        .template
        .path_tag
        .as_deref()
        .map(draft_ascii_clean)
        .filter(|s| !s.is_empty());

    let border_width = if is_priority || is_reserved { 2.5 } else { 1.5 };

    parent
        .spawn((
            ArenaButtonAction::PolishDraftPickCard(card.uid),
            DraftPickCard {
                card_uid: card.uid,
                is_priority,
                on_signal,
            },
            bevy::ui::Interaction::default(),
            ArenaButtonStyle {
                normal: palette.bg,
                hover: palette.hover,
                pressed: palette.pressed,
            },
            Node {
                flex_grow: 1.0,
                flex_shrink: 1.0,
                flex_basis: Val::Px(210.0),
                min_width: Val::Px(176.0),
                max_width: Val::Px(320.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::SpaceBetween,
                border: UiRect::all(Val::Px(border_width)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(palette.bg),
            BorderColor::all(palette.border),
        ))
        .with_children(|card_node| {
            // Top color-identity accent bar
            card_node.spawn((
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(4.0),
                    ..Default::default()
                },
                BackgroundColor(palette.accent),
            ));

            // Card body
            card_node
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Column,
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                    row_gap: Val::Px(5.0),
                    ..Default::default()
                })
                .with_children(|body| {
                    // Slot + rarity + color identity row
                    body.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(2.0),
                        ..Default::default()
                    })
                    .with_children(|meta| {
                        spawn_label(meta, slot_tag, 9.5, palette.accent);
                        meta.spawn(Node {
                            flex_direction: FlexDirection::Row,
                            column_gap: Val::Px(4.0),
                            align_items: AlignItems::Center,
                            ..Default::default()
                        })
                        .with_children(|badges| {
                            spawn_label(badges, format!("[{color_code}]"), 9.5, COLOR_TEXT);
                            badges
                                .spawn((
                                    Node {
                                        padding: UiRect::axes(Val::Px(4.0), Val::Px(1.0)),
                                        border: UiRect::all(Val::Px(1.0)),
                                        ..Default::default()
                                    },
                                    BackgroundColor(COLOR_PANEL),
                                    BorderColor::all(rarity_color),
                                ))
                                .with_children(|pill| {
                                    spawn_label(pill, rarity_tag, 9.0, rarity_color);
                                });
                        });
                    });

                    // Pure Bevy UI layered art window
                    body.spawn((
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(44.0),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::SpaceBetween,
                            padding: UiRect::all(Val::Px(5.0)),
                            border: UiRect::all(Val::Px(1.0)),
                            overflow: Overflow::clip(),
                            ..Default::default()
                        },
                        BackgroundColor(palette.art_top),
                        BorderColor::all(palette.border),
                    ))
                    .with_children(|art| {
                        art.spawn(Node {
                            width: Val::Percent(100.0),
                            flex_direction: FlexDirection::Row,
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            ..Default::default()
                        })
                        .with_children(|top_row| {
                            spawn_label(
                                top_row,
                                format!("MV {}", card.template.mana_value),
                                9.5,
                                COLOR_TEXT,
                            );
                            if is_priority {
                                spawn_label(top_row, "[TOP PICK]", 9.0, COLOR_GOLD);
                            } else if is_reserved {
                                spawn_label(top_row, "[RSVD]", 9.0, COLOR_AMBER);
                            } else if on_signal {
                                spawn_label(top_row, "[ON-SIG]", 9.0, COLOR_TEAL);
                            } else {
                                spawn_label(
                                    top_row,
                                    format!("PWR {}", card.template.power_rating),
                                    9.0,
                                    COLOR_TEXT_MUTED,
                                );
                            }
                        });

                        // Lower tonal art band
                        art.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(14.0),
                                align_items: AlignItems::Center,
                                padding: UiRect::axes(Val::Px(4.0), Val::Px(0.0)),
                                ..Default::default()
                            },
                            BackgroundColor(palette.art_bottom),
                        ))
                        .with_children(|band| {
                            spawn_label(
                                band,
                                format!(
                                    "PWR {} | SET {}",
                                    card.template.power_rating,
                                    draft_ascii_clean(&card.template.set_code)
                                ),
                                9.0,
                                COLOR_TEXT_MUTED,
                            );
                        });
                    });

                    // Card title (shrink-safe wrapping)
                    body.spawn(Node {
                        width: Val::Percent(100.0),
                        min_width: Val::Px(0.0),
                        ..Default::default()
                    })
                    .with_children(|title_wrap| {
                        spawn_label(title_wrap, card_name, 12.5, COLOR_TEXT);
                    });

                    // Type line & optional Path tag
                    body.spawn(Node {
                        width: Val::Percent(100.0),
                        flex_direction: FlexDirection::Row,
                        flex_wrap: FlexWrap::Wrap,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: Val::Px(4.0),
                        row_gap: Val::Px(2.0),
                        ..Default::default()
                    })
                    .with_children(|trow| {
                        spawn_label(trow, type_line, 9.5, COLOR_TEXT_MUTED);
                        if let Some(path) = path_badge {
                            spawn_label(trow, format!("[{path}]"), 9.0, palette.accent);
                        }
                    });
                });

            // Crisp action footer
            card_node
                .spawn((
                    Node {
                        width: Val::Percent(100.0),
                        padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                        justify_content: JustifyContent::SpaceBetween,
                        align_items: AlignItems::Center,
                        ..Default::default()
                    },
                    BackgroundColor(palette.footer_bg),
                ))
                .with_children(|footer| {
                    let footer_label = if is_priority { "TOP PICK >" } else { "PICK >" };
                    spawn_label(footer, footer_label, 10.5, palette.footer_fg);
                    spawn_label(
                        footer,
                        format!("Draft #{}", card.uid % 1000),
                        9.0,
                        palette.footer_fg,
                    );
                });
        });
}

fn spawn_draft_timer_bar(parent: &mut ChildSpawnerCommands, remaining_secs: u32, limit_secs: u32) {
    let (fraction, fill_color, urgency_tag) = draft_timer_bar_style(remaining_secs, limit_secs);
    let pct = fraction * 100.0;

    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|wrap| {
            wrap.spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(8.0),
                ..Default::default()
            })
            .with_children(|row| {
                spawn_label(
                    row,
                    format!("Timer: {remaining_secs}s / {limit_secs}s [{urgency_tag}]"),
                    11.0,
                    fill_color,
                );
                spawn_label(
                    row,
                    format!("{:.0}% remaining", pct),
                    10.0,
                    COLOR_TEXT_MUTED,
                );
            });

            wrap.spawn((
                DraftTimerBarTrack,
                Node {
                    width: Val::Percent(100.0),
                    height: Val::Px(10.0),
                    border: UiRect::all(Val::Px(1.0)),
                    overflow: Overflow::clip(),
                    ..Default::default()
                },
                BackgroundColor(Color::srgb(0.06, 0.08, 0.12)),
                BorderColor::all(COLOR_BORDER_MUTED),
            ))
            .with_children(|track| {
                track.spawn((
                    DraftTimerBarFill {
                        remaining_secs,
                        limit_secs,
                    },
                    Node {
                        width: Val::Percent(pct),
                        height: Val::Percent(100.0),
                        ..Default::default()
                    },
                    BackgroundColor(fill_color),
                ));
            });
        });
}

/// Renders the 8-player Booster Draft Pod & 6-pack Sealed Pool builder panel in the All-Modes Hub.
pub(crate) fn spawn_draft_sealed_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
) {
    let draft_active = polish.limited_mode == LimitedMode::BoosterDraft;
    let sealed_active = polish.limited_mode == LimitedMode::SealedPool;

    parent
        .spawn((
            DraftSealedPanelRoot,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(12.0)),
                row_gap: Val::Px(10.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_EMERALD),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(12.0),
                    row_gap: Val::Px(8.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    spawn_label(
                        hdr,
                        format!(
                            "Limited Arena - {:?} (8-Player Draft Pod / 6-Pack Sealed)",
                            polish.limited_mode
                        ),
                        13.0,
                        COLOR_GOLD,
                    );
                    hdr.spawn((
                        DraftModeButtonBar,
                        Node {
                            flex_direction: FlexDirection::Row,
                            flex_wrap: FlexWrap::Wrap,
                            column_gap: Val::Px(10.0),
                            row_gap: Val::Px(6.0),
                            align_items: AlignItems::Center,
                            ..Default::default()
                        },
                    ))
                    .with_children(|btns| {
                        spawn_button(
                            btns,
                            "8p Booster Draft",
                            ArenaButtonAction::PolishLimitedSwitchMode(LimitedMode::BoosterDraft),
                            if draft_active {
                                COLOR_EMERALD
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if draft_active {
                                Color::srgb(0.09, 0.22, 0.18)
                            } else {
                                COLOR_CARD
                            },
                        );
                        spawn_button(
                            btns,
                            "6-Pack Sealed",
                            ArenaButtonAction::PolishLimitedSwitchMode(LimitedMode::SealedPool),
                            if sealed_active {
                                COLOR_SAPPHIRE
                            } else {
                                COLOR_BORDER_MUTED
                            },
                            if sealed_active {
                                Color::srgb(0.09, 0.19, 0.28)
                            } else {
                                COLOR_CARD
                            },
                        );
                    });
                });

            match polish.limited_mode {
                LimitedMode::BoosterDraft => {
                    if let Ok(view) = polish.limited.view_for_seat(0) {
                        let pack = view.active_pack.as_deref().unwrap_or(&[]);
                        let signal = draft_ascii_clean(&view.color_signal_hint.message);
                        let open_colors = &view.color_signal_hint.open_colors;

                        spawn_label(
                            panel,
                            format!(
                                "Round {} ({}) | Pick {} | Pack cards: {} | Signal: {signal}",
                                view.round_display,
                                draft_ascii_clean(&view.pass_code),
                                view.pick_display,
                                pack.len(),
                            ),
                            11.0,
                            COLOR_TEXT,
                        );

                        spawn_draft_timer_bar(
                            panel,
                            view.pick_timer_secs,
                            view.pick_timer_limit_secs,
                        );

                        let offered: Vec<&DraftCardInstance> = pack.iter().take(4).collect();
                        let top_card = offered
                            .iter()
                            .copied()
                            .max_by_key(|c| (c.template.power_rating, std::cmp::Reverse(c.uid)));
                        let top_uid = top_card.map(|c| c.uid);

                        panel
                            .spawn(Node {
                                width: Val::Percent(100.0),
                                flex_direction: FlexDirection::Row,
                                flex_wrap: FlexWrap::Wrap,
                                column_gap: Val::Px(10.0),
                                row_gap: Val::Px(8.0),
                                align_items: AlignItems::Stretch,
                                ..Default::default()
                            })
                            .with_children(|row| {
                                for card in &offered {
                                    let is_priority = top_uid == Some(card.uid);
                                    let on_signal = open_colors
                                        .iter()
                                        .any(|col| card.template.color_mask.contains(*col));
                                    let is_reserved = view.reserved_card_uid == Some(card.uid);
                                    spawn_draft_pick_card(
                                        row,
                                        card,
                                        is_priority,
                                        on_signal,
                                        is_reserved,
                                    );
                                }
                            });

                        panel
                            .spawn((
                                DraftActionFooterBar,
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Row,
                                    flex_wrap: FlexWrap::Wrap,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    margin: UiRect::top(Val::Px(4.0)),
                                    padding: UiRect::top(Val::Px(8.0)),
                                    border: UiRect::top(Val::Px(1.0)),
                                    column_gap: Val::Px(12.0),
                                    row_gap: Val::Px(6.0),
                                    ..Default::default()
                                },
                                BorderColor::all(COLOR_BORDER_MUTED),
                            ))
                            .with_children(|footer| {
                                let hint = if let Some(top) = top_card {
                                    format!(
                                        "Showing {} of {} pack cards | Priority: {} (PWR {})",
                                        offered.len(),
                                        pack.len(),
                                        draft_ascii_clean(&top.template.name),
                                        top.template.power_rating,
                                    )
                                } else {
                                    "Pack complete - draft finished or awaiting next pass"
                                        .to_owned()
                                };
                                spawn_label(footer, hint, 10.5, COLOR_TEXT_MUTED);
                                spawn_button(
                                    footer,
                                    "Auto-Draft Remaining",
                                    ArenaButtonAction::PolishDraftAutoFinish,
                                    COLOR_TEAL,
                                    COLOR_CARD,
                                );
                            });
                    }
                }
                LimitedMode::SealedPool => {
                    if let Some(db) = polish.limited.deckbuilder() {
                        let mainboard = db.mainboard_count();
                        let fill_pct = ((mainboard as f32 / 40.0).clamp(0.0, 1.0)) * 100.0;
                        let fill_color = if mainboard >= 40 {
                            COLOR_EMERALD
                        } else if mainboard >= 23 {
                            COLOR_AMBER
                        } else {
                            COLOR_SAPPHIRE
                        };
                        spawn_label(
                            panel,
                            format!(
                                "Sealed Pool: {} cards | Mainboard: {mainboard} / 40 | Legality: {:?}",
                                db.pool_size(),
                                db.legality_status()
                            ),
                            11.0,
                            COLOR_TEXT,
                        );
                        panel
                            .spawn((
                                Node {
                                    width: Val::Percent(100.0),
                                    height: Val::Px(10.0),
                                    border: UiRect::all(Val::Px(1.0)),
                                    overflow: Overflow::clip(),
                                    ..Default::default()
                                },
                                BackgroundColor(Color::srgb(0.06, 0.08, 0.12)),
                                BorderColor::all(COLOR_BORDER_MUTED),
                            ))
                            .with_children(|track| {
                                track.spawn((
                                    Node {
                                        width: Val::Percent(fill_pct),
                                        height: Val::Percent(100.0),
                                        ..Default::default()
                                    },
                                    BackgroundColor(fill_color),
                                ));
                            });
                        panel
                            .spawn((
                                DraftActionFooterBar,
                                Node {
                                    width: Val::Percent(100.0),
                                    flex_direction: FlexDirection::Row,
                                    flex_wrap: FlexWrap::Wrap,
                                    justify_content: JustifyContent::SpaceBetween,
                                    align_items: AlignItems::Center,
                                    margin: UiRect::top(Val::Px(4.0)),
                                    column_gap: Val::Px(12.0),
                                    row_gap: Val::Px(6.0),
                                    ..Default::default()
                                },
                            ))
                            .with_children(|footer| {
                                spawn_label(
                                    footer,
                                    "Target: 23 spells + 17 lands for a 40-card Limited deck",
                                    10.5,
                                    COLOR_TEXT_MUTED,
                                );
                                spawn_button(
                                    footer,
                                    "Auto-Suggest Basic Lands (40)",
                                    ArenaButtonAction::PolishSealedSuggestLands,
                                    COLOR_EMERALD,
                                    COLOR_CARD,
                                );
                            });
                    }
                }
            }
        });
}

/// Renders the Deck Diff Changelog & Commander ratio/mana-base upgrade advisor inside Deckbuilder.
pub(crate) fn spawn_deck_upgrade_advisor_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(8.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.5)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_TEAL),
        ))
        .with_children(|panel| {
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::SpaceBetween,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(6.0),
                    ..Default::default()
                })
                .with_children(|hdr| {
                    spawn_label(
                        hdr,
                        "Deck Upgrade Advisor & Revision Diff Changelog",
                        12.0,
                        COLOR_TEAL,
                    );
                    hdr.spawn(Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(4.0),
                        ..Default::default()
                    })
                    .with_children(|btns| {
                        spawn_button(
                            btns,
                            "Run Advisor Audit",
                            ArenaButtonAction::PolishAdvisorRunAudit,
                            COLOR_EMERALD,
                            COLOR_CARD,
                        );
                        spawn_button(
                            btns,
                            "Snapshot Baseline",
                            ArenaButtonAction::PolishAdvisorSnapshotBaseline,
                            COLOR_GOLD,
                            COLOR_CARD,
                        );
                    });
                });

            if let Some(report) = &polish.last_advice {
                spawn_label(
                    panel,
                    format!(
                        "Ratio Findings: {} | Mana-Base Findings: {} | Digest: 0x{:016x}",
                        report.ratio_audit.findings.len(),
                        report.mana_base_audit.findings.len(),
                        report.digest
                    ),
                    11.0,
                    COLOR_TEXT,
                );
                for rec in report.ratio_audit.recommendations.iter().take(2) {
                    spawn_label(
                        panel,
                        format!(
                            "Upgrade [{:?}]: +{} - {}",
                            rec.pillar, rec.card_name, rec.reason
                        ),
                        10.0,
                        COLOR_GOLD,
                    );
                }
            }
            if let Some(rev) = &polish.last_revision_advice {
                spawn_label(
                    panel,
                    format!(
                        "Diff Changelog: +{} added / -{} removed | Ratio issues {} -> {}",
                        rev.diff.added.len(),
                        rev.diff.removed.len(),
                        rev.old_ratio_findings,
                        rev.new_ratio_findings
                    ),
                    10.0,
                    COLOR_TEXT_MUTED,
                );
            }
        });
}

/// Subtle dark-fantasy badge tint palette `(text, background, border)` for each HSR expansion set.
#[must_use]
pub const fn expansion_set_badge_tint(set_code: &str) -> (Color, Color, Color) {
    let bytes = set_code.as_bytes();
    match bytes {
        b"HSS" => (
            Color::srgb(0.36, 0.90, 0.96),
            Color::srgb(0.09, 0.22, 0.27),
            Color::srgb(0.24, 0.68, 0.76),
        ),
        b"BLB" => (
            Color::srgb(0.58, 0.82, 1.00),
            Color::srgb(0.11, 0.19, 0.30),
            Color::srgb(0.36, 0.62, 0.88),
        ),
        b"XLF" => (
            Color::srgb(0.52, 0.88, 0.66),
            Color::srgb(0.11, 0.22, 0.19),
            Color::srgb(0.64, 0.74, 0.38),
        ),
        b"PNC" => (
            Color::srgb(0.84, 0.74, 0.96),
            Color::srgb(0.19, 0.15, 0.28),
            Color::srgb(0.72, 0.58, 0.74),
        ),
        b"AMP" => (
            Color::srgb(0.98, 0.68, 0.46),
            Color::srgb(0.25, 0.16, 0.14),
            Color::srgb(0.86, 0.48, 0.32),
        ),
        b"COS" => (
            Color::srgb(0.95, 0.80, 0.42),
            Color::srgb(0.23, 0.20, 0.12),
            Color::srgb(0.79, 0.64, 0.30),
        ),
        b"EFX" => (
            Color::srgb(0.96, 0.58, 0.44),
            Color::srgb(0.27, 0.13, 0.15),
            Color::srgb(0.84, 0.44, 0.24),
        ),
        _ => (COLOR_GOLD, COLOR_PANEL_ALT, COLOR_BORDER_MUTED),
    }
}

/// Marker component tagging the 4x2 expansion precon selector grid container.
#[derive(bevy::ecs::component::Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExpansionPreconGrid;

/// Marker component tagging an individual expansion precon card in the selector grid.
#[derive(bevy::ecs::component::Component, Debug, Clone, PartialEq, Eq)]
pub struct ExpansionPreconCard {
    /// Uppercase set code (e.g. `HSS`, `BLB`, `XLF`, `PNC`, `AMP`, `COS`, `EFX`).
    pub set_code: String,
    /// Unique precon identifier.
    pub precon_id: String,
}

/// Marker component tagging an expansion set badge pill (`[HSS]`, `[BLB]`, etc.).
#[derive(bevy::ecs::component::Component, Debug, Clone, PartialEq, Eq)]
pub struct ExpansionSetBadge {
    /// Uppercase set code.
    pub set_code: String,
}

/// Renders all **7 HSR planetary packs / 8 precons** (including `EFX` DFC/Sagas/Planeswalkers)
/// with set filtering and one-click loading into the Deckbuilder + Advisor.
pub(crate) fn spawn_expansion_packs_panel(
    parent: &mut ChildSpawnerCommands,
    polish: &ArenaPolishResource,
) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.5)),
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_GOLD),
        ))
        .with_children(|panel| {
            spawn_label(
                panel,
                format!(
                    "HSR Expansion Packs ({} Packs / {} Commander Precons - includes EFX DFC, Sagas & Planeswalkers)",
                    polish.expansion_packs.len(),
                    polish.expansion_precons.len()
                ),
                13.0,
                COLOR_GOLD,
            );

            // Pack filter chips
            panel
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    ..Default::default()
                })
                .with_children(|chips| {
                    spawn_button(
                        chips,
                        "All 7 Packs",
                        ArenaButtonAction::PolishSelectPackFilter(None),
                        if polish.selected_pack_filter.is_none() {
                            COLOR_EMERALD
                        } else {
                            COLOR_BORDER_MUTED
                        },
                        COLOR_CARD,
                    );
                    for pack in &polish.expansion_packs {
                        let active = polish.selected_pack_filter.as_deref() == Some(&pack.set_code);
                        let (_, _, set_border) = expansion_set_badge_tint(&pack.set_code);
                        let badge = if pack.set_code == "EFX" {
                            format!(
                                "EFX ({}c, {} DFC, {} PW, {} Sagas)",
                                pack.card_count,
                                pack.dfc_face_count,
                                pack.planeswalker_count,
                                pack.saga_count
                            )
                        } else {
                            format!("{} ({}c)", pack.set_code, pack.card_count)
                        };
                        spawn_button(
                            chips,
                            badge,
                            ArenaButtonAction::PolishSelectPackFilter(Some(pack.set_code.clone())),
                            if active {
                                COLOR_EMERALD
                            } else {
                                set_border
                            },
                            COLOR_CARD,
                        );
                    }
                });

            // 8 Precon Selector Cards in a balanced 4x2 CSS Grid
            panel
                .spawn((
                    ExpansionPreconGrid,
                    Node {
                        display: Display::Grid,
                        width: Val::Percent(100.0),
                        grid_template_columns: vec![RepeatedGridTrack::flex(4, 1.0)],
                        column_gap: Val::Px(8.0),
                        row_gap: Val::Px(6.0),
                        ..Default::default()
                    },
                ))
                .with_children(|grid| {
                    for precon in polish.expansion_precons.iter().filter(|p| {
                        polish
                            .selected_pack_filter
                            .as_deref()
                            .is_none_or(|f| f == p.set_code)
                    }) {
                        let selected =
                            polish.selected_precon_id.as_deref() == Some(&precon.precon_id);
                        let (badge_fg, badge_bg, badge_border) =
                            expansion_set_badge_tint(&precon.set_code);
                        grid.spawn((
                            ExpansionPreconCard {
                                set_code: precon.set_code.clone(),
                                precon_id: precon.precon_id.clone(),
                            },
                            Node {
                                width: Val::Percent(100.0),
                                min_width: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::SpaceBetween,
                                padding: UiRect::all(Val::Px(8.0)),
                                row_gap: Val::Px(6.0),
                                border: UiRect::all(Val::Px(1.5)),
                                ..Default::default()
                            },
                            BackgroundColor(COLOR_CARD),
                            BorderColor::all(if selected {
                                COLOR_EMERALD
                            } else if precon.set_code == "EFX" {
                                COLOR_GOLD
                            } else {
                                badge_border
                            }),
                        ))
                        .with_children(|card| {
                            card.spawn(Node {
                                width: Val::Percent(100.0),
                                min_width: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                row_gap: Val::Px(3.0),
                                ..Default::default()
                            })
                            .with_children(|info| {
                                info.spawn(Node {
                                    width: Val::Percent(100.0),
                                    min_width: Val::Px(0.0),
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::FlexStart,
                                    column_gap: Val::Px(5.0),
                                    ..Default::default()
                                })
                                .with_children(|header| {
                                    header
                                        .spawn((
                                            ExpansionSetBadge {
                                                set_code: precon.set_code.clone(),
                                            },
                                            Node {
                                                flex_shrink: 0.0,
                                                padding: UiRect::axes(Val::Px(5.0), Val::Px(1.0)),
                                                border: UiRect::all(Val::Px(1.0)),
                                                ..Default::default()
                                            },
                                            BackgroundColor(badge_bg),
                                            BorderColor::all(badge_border),
                                        ))
                                        .with_children(|pill| {
                                            spawn_label(
                                                pill,
                                                draft_ascii_clean(&format!("[{}]", precon.set_code)),
                                                10.0,
                                                badge_fg,
                                            );
                                        });
                                    header.spawn((
                                        Node {
                                            flex_grow: 1.0,
                                            flex_shrink: 1.0,
                                            min_width: Val::Px(0.0),
                                            ..Default::default()
                                        },
                                        Text::new(draft_ascii_clean(&precon.title)),
                                        TextFont {
                                            font_size: bevy::text::FontSize::Px(12.0),
                                            ..Default::default()
                                        },
                                        TextColor(COLOR_GOLD),
                                    ));
                                });
                                spawn_label(
                                    info,
                                    draft_ascii_clean(&format!(
                                        "Commander: {} ({} cards)",
                                        precon.commanders.join(" / "),
                                        precon.total_cards
                                    )),
                                    10.0,
                                    COLOR_TEXT,
                                );
                                spawn_label(
                                    info,
                                    draft_ascii_clean(&precon.archetype_tag),
                                    10.0,
                                    COLOR_TEXT_MUTED,
                                );
                            });
                            spawn_button(
                                card,
                                if selected {
                                    "Selected (Active)"
                                } else {
                                    "Select & Load Precon"
                                },
                                ArenaButtonAction::PolishSelectExpansionPrecon(
                                    precon.precon_id.clone(),
                                ),
                                if selected { COLOR_EMERALD } else { COLOR_TEAL },
                                COLOR_PANEL_ALT,
                            );
                        });
                    }
                });
        });
}

/// Dispatches `PlaybackControl` cleanly onto the Replay Theater player.
pub fn apply_replay_control(polish: &mut ArenaPolishResource, control: PlaybackControl) {
    match polish.replay.apply_control(control) {
        Ok(outcome) => {
            polish.polish_status_message = Some(format!(
                "Replay frame {} / {}",
                outcome.frame_idx,
                polish.replay.max_frame()
            ));
        }
        Err(err) => {
            polish.polish_status_message = Some(format!("Replay notice: {err}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use ef_arena_gui_state::{
        CardKindFlag, CardZone, CombatStepMode, GuiCardView, GuiTableView, LegalityStatus,
        LocalPlayerView, OpponentPanelView, PhaseStop, SeatTurnState,
    };

    use super::*;

    fn sample_card(id: u64, power: Option<i32>, tapped: bool, seat: u8) -> GuiCardView {
        GuiCardView {
            object_id: id,
            name: "Colossus".to_owned(),
            mana_cost: "{6}".to_owned(),
            mana_value: 6,
            type_line: "Artifact Creature".to_owned(),
            oracle_text: String::new(),
            power,
            toughness: power,
            controller_seat: seat,
            owner_seat: seat,
            zone: CardZone::Battlefield,
            legality: LegalityStatus::NotPlayable,
            tapped,
            kind_flag: CardKindFlag::Standard,
            token_count: 1,
            commander_tax: 0,
            counters: BTreeMap::new(),
            badges: Vec::new(),
            art_key: String::new(),
            color_identity: "C".to_owned(),
        }
    }

    #[test]
    fn draft_timer_bar_style_clamps_and_thresholds() {
        let (f0, c0, t0) = draft_timer_bar_style(0, 0);
        assert_eq!(f0, 0.0);
        assert_eq!(c0, COLOR_CRIMSON);
        assert_eq!(t0, "CRIT");

        let (f_over, c_over, t_over) = draft_timer_bar_style(120, 45);
        assert_eq!(f_over, 1.0);
        assert_eq!(c_over, COLOR_EMERALD);
        assert_eq!(t_over, "SAFE");

        let (_, c21, t21) = draft_timer_bar_style(21, 60);
        assert_eq!((c21, t21), (COLOR_EMERALD, "SAFE"));

        let (_, c20, t20) = draft_timer_bar_style(20, 60);
        assert_eq!((c20, t20), (COLOR_AMBER, "WARN"));

        let (_, c10, t10) = draft_timer_bar_style(10, 60);
        assert_eq!((c10, t10), (COLOR_AMBER, "WARN"));

        let (_, c9, t9) = draft_timer_bar_style(9, 60);
        assert_eq!((c9, t9), (COLOR_CRIMSON, "CRIT"));
    }

    #[test]
    fn draft_ascii_clean_scrubs_unicode_and_controls() {
        let raw = "  Stelle\u{2014}Trailblazer \u{2013} \u{201c}Rules\u{201d} \u{2018}Test\u{2019}\u{2026} \u{00b7} \u{2022} \x07\x1b \u{2605}  ";
        let cleaned = draft_ascii_clean(raw);
        assert!(
            cleaned
                .chars()
                .all(|c| c.is_ascii() && !c.is_ascii_control())
        );
        assert_eq!(cleaned, "Stelle-Trailblazer - \"Rules\" 'Test'... | |");
    }

    #[test]
    fn draft_helpers_cover_slots_rarities_colors_and_badges() {
        assert_eq!(draft_pack_slot_tag(PackSlot::RareMythic), "[SLOT:R/M]");
        assert_eq!(draft_pack_slot_tag(PackSlot::Uncommon), "[SLOT:U]");
        assert_eq!(draft_pack_slot_tag(PackSlot::Common), "[SLOT:C]");
        assert_eq!(draft_pack_slot_tag(PackSlot::LandWildcard), "[SLOT:L/W]");

        assert_eq!(draft_rarity_tag_and_color("Mythic").0, "MYTHIC");
        assert_eq!(draft_rarity_tag_and_color("Rare").0, "RARE");
        assert_eq!(draft_rarity_tag_and_color("Uncommon").0, "UNCOM");
        assert_eq!(draft_rarity_tag_and_color("Common").0, "COMMON");

        assert_eq!(draft_color_code(ColorMask::EMPTY), "C");

        assert_ne!(
            expansion_set_badge_tint("EFX").0,
            expansion_set_badge_tint("UNKNOWN").0
        );
    }

    #[test]
    fn sync_from_live_table_handles_extreme_seat_and_power() {
        let mut polish = ArenaPolishResource::new();
        let table = GuiTableView {
            turn_number: 9,
            active_seat: u8::MAX,
            priority_seat: 0,
            current_phase: PhaseStop::Upkeep,
            combat_mode: CombatStepMode::None,
            local_player: LocalPlayerView {
                seat: 0,
                player_name: "Stelle".to_owned(),
                deck_name: "Test".to_owned(),
                life: 40,
                poison: 0,
                commander_tax: 0,
                commander_damage_taken: BTreeMap::new(),
                mana_pool_summary: String::new(),
                available_mana: 0,
                land_drops_remaining: 1,
                library_count: 50,
                graveyard_count: 0,
                exile_count: 0,
                hand: Vec::new(),
                battlefield: vec![
                    sample_card(1, Some(i32::MAX), false, 0),
                    sample_card(2, Some(i32::MAX), false, 0),
                    sample_card(3, Some(-5), true, 0),
                ],
                commanders: Vec::new(),
                graveyard_preview: Vec::new(),
                exile_preview: Vec::new(),
                turn_state: SeatTurnState::ActiveWithPriority,
            },
            opponents: vec![OpponentPanelView {
                seat: 1,
                player_name: "March".to_owned(),
                deck_name: "Test".to_owned(),
                life: 40,
                poison: 0,
                commander_tax: 0,
                commander_damage_taken: BTreeMap::new(),
                hand_count: 1000,
                library_count: 50,
                graveyard_count: 0,
                exile_count: 0,
                battlefield: vec![
                    sample_card(4, Some(i32::MAX), false, 1),
                    sample_card(5, Some(i32::MAX), false, 1),
                ],
                commanders: Vec::new(),
                turn_state: SeatTurnState::Idle,
            }],
            stack: Vec::new(),
            token_clusters: Vec::new(),
            legal_attacker_ids: Vec::new(),
            legal_blocker_ids: Vec::new(),
            legal_target_ids: Vec::new(),
            auto_tap_preview_ids: Vec::new(),
            action_log_entries: Vec::new(),
            winner_seat: None,
        };

        polish.sync_from_live_table(&table);
        assert_eq!(polish.last_combat_turn_phase, (9, PhaseStop::Upkeep));
        assert_eq!(polish.cinema.phase_rail.active_seat, u8::MAX);
    }

    #[test]
    fn cycle_auto_pass_cycles_all_four_modes() {
        let mut polish = ArenaPolishResource::new();
        assert_eq!(
            polish.cinema.phase_rail.auto_pass_mode(0),
            AutoPassMode::None
        );
        polish.cycle_auto_pass(0);
        assert_eq!(
            polish.cinema.phase_rail.auto_pass_mode(0),
            AutoPassMode::PassUntilResponse
        );
        polish.cycle_auto_pass(0);
        assert_eq!(
            polish.cinema.phase_rail.auto_pass_mode(0),
            AutoPassMode::PassTurn
        );
        polish.cycle_auto_pass(0);
        assert_eq!(
            polish.cinema.phase_rail.auto_pass_mode(0),
            AutoPassMode::FullControl
        );
        polish.cycle_auto_pass(0);
        assert_eq!(
            polish.cinema.phase_rail.auto_pass_mode(0),
            AutoPassMode::None
        );
    }

    #[test]
    fn run_advisor_on_mtga_clears_stale_state_on_parse_error() {
        let mut polish = ArenaPolishResource::new();
        assert!(polish.last_advice.is_some());
        assert!(polish.last_revision_advice.is_some());

        polish.run_advisor_on_mtga("not a valid decklist !!! @@@");
        assert!(polish.last_advice.is_none());
        assert!(polish.last_revision_advice.is_none());
        assert_eq!(
            polish.polish_status_message.as_deref(),
            Some("Advisor: failed to parse current decklist")
        );

        let valid = polish.expansion_precons[0].mtga_export.clone();
        polish.advisor_baseline_decklist = Some("invalid baseline !!! @@@".to_owned());
        polish.run_advisor_on_mtga(&valid);
        assert!(polish.last_advice.is_some());
        assert!(polish.last_revision_advice.is_none());
    }

    #[test]
    fn reset_for_new_match_clears_transient_and_preserves_catalog() {
        let mut polish = ArenaPolishResource::new();
        let pack_count = polish.expansion_packs.len();
        let precon_count = polish.expansion_precons.len();
        let baseline = polish.advisor_baseline_decklist.clone();

        polish.emote_wheel_open = true;
        polish.politics_panel_open = true;
        polish.summary_replay_open = true;
        polish.last_combat_turn_phase = (7, PhaseStop::Damage);
        polish.dispatch_audio_event("test_cue", TabletopAudioEvent::TurnStartChime);
        let clock_before = polish.logical_clock_ms;
        let cues_before = polish.total_audio_cues_dispatched;
        polish.polish_status_message = Some("busy".to_owned());

        polish.reset_for_new_match();

        assert!(!polish.emote_wheel_open);
        assert!(!polish.politics_panel_open);
        assert!(!polish.summary_replay_open);
        assert_eq!(polish.last_combat_turn_phase, (1, PhaseStop::Main1));
        assert!(polish.last_audio_cue_label.is_none());
        assert!(polish.last_audio_report.is_none());
        assert!(polish.polish_status_message.is_none());
        assert!(polish.combat.attackers().is_empty());

        assert_eq!(polish.logical_clock_ms, clock_before);
        assert_eq!(polish.total_audio_cues_dispatched, cues_before);
        assert_eq!(polish.expansion_packs.len(), pack_count);
        assert_eq!(polish.expansion_precons.len(), precon_count);
        assert_eq!(polish.advisor_baseline_decklist, baseline);
    }

    #[test]
    fn propose_and_accept_demo_truce_handles_max_seat() {
        let mut polish = ArenaPolishResource::new();
        polish.propose_and_accept_demo_truce(0, 1);
        assert_eq!(
            polish.polish_status_message.as_deref(),
            Some("Truce accepted between P1 and P2")
        );
        // Should not panic on out-of-range seats either.
        polish.propose_and_accept_demo_truce(u8::MAX, 1);
    }
}
