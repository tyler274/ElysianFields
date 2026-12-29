//! First-class Desktop Bevy `0.20.1` mounting layer for the six `G77` & `G78` UX crates:
//!
//! - `ef-commander-synergy-graph`: Weighted synergy edges, combos, near-misses & Bracket 1-5 diagnostics.
//! - `ef-match-stats-profile-ux`: Pure-integer bps win-rates, commander leaderboard & `.efreplay` launcher.
//! - `ef-tabletop-shortcuts-a11y`: Rebindable chords, 8-wedge radial menu, WCAG contrast & screen-reader queue.
//! - `ef-deck-share-diff-ux`: Deterministic `EFDECK1:` share codes, CRC-32 validation & curve/pip diff viewer.
//! - `ef-table-chat-whispers`: 4-seat table chat, political callouts & strictly redacted whispers/alliances.
//! - `ef-stem-mixer-hud`: Live 7-stem HOYO-MiX & Voicebox mixer with fail-closed `Commercial` fallback gate.

use bevy::app::{App, Plugin};
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::resource::Resource;
use bevy::text::{TextColor, TextFont};
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
    Overflow, UiRect, Val,
};
use ef_commander_synergy_graph::{SynergyDiagnosticReport, showcase_commander_synergy_graph};
use ef_deck_share_diff_ux::{ShowcaseDeckShareDiff, decode_share_code, showcase_deck_share_diff};
use ef_match_stats_profile_ux::{
    MatchMode, PlayerProfileV1, ReplayFilter, showcase_match_stats_profile,
};
use ef_stem_mixer_hud::{
    CANONICAL_NARRATOR_FALLBACK_ID, CANONICAL_NARRATOR_NAME, DistributionProfile, MixerPreset,
    ScenePhase, StemChannel, StemMixerHud, StemMixerHudSnapshot, VoiceStemBinding, format_centi_db,
    showcase_stem_mixer_hud,
};
use ef_table_chat_whispers::{
    ProjectedEntry, ProjectedFeed, QuickCallout, SEAT_0, SEAT_1, SEAT_2, SEAT_3, SeatId,
    TableChatConfig, TableChatLog, WhisperPrivacyMode, verify_no_leak,
};
use ef_tabletop_shortcuts_a11y::{
    ColorblindMode, ColorblindPalette, TabletopShortcutsA11yBundle,
    showcase_tabletop_shortcuts_a11y,
};

use crate::ui::{
    ArenaButtonAction, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD, COLOR_CRIMSON, COLOR_EMERALD,
    COLOR_GOLD, COLOR_PANEL_ALT, COLOR_SAPPHIRE, COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED,
    spawn_button, spawn_label,
};

/// Maximum byte length for status and diagnostic lines shown in G77/G78 panels.
pub const MAX_G77_G78_STATUS_BYTES: usize = 256;

/// Maps non-ASCII or control characters to `'?'` and truncates cleanly at `max_bytes`.
fn sanitize_ascii_bounded(raw: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(raw.len().min(max_bytes));
    for ch in raw.chars() {
        if out.len() >= max_bytes {
            break;
        }
        if ch.is_ascii() && (' '..='~').contains(&ch) {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Bevy `Plugin` registering [`G77G78UxResource`] inside `ArenaBevyGuiPlugin`.
#[derive(Debug, Default)]
pub struct G77G78UxPlugin;

impl Plugin for G77G78UxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<G77G78UxResource>();
    }
}

/// Bevy `Resource` uniting all six `G77` & `G78` UX crates in the Desktop client.
#[derive(Resource)]
pub struct G77G78UxResource {
    /// G77: Commander synergy graph, combos, near-misses, dead cards & Bracket flags.
    pub synergy_report: SynergyDiagnosticReport,
    /// G77: Tamper-detecting player profile, leaderboard & `.efreplay` launcher entries.
    pub profile: PlayerProfileV1,
    /// G77: Active match mode filter for the Profile & Replays tab.
    pub profile_mode_filter: Option<MatchMode>,
    /// G77: Rebindable keyboard shortcuts, 8-wedge radial menu, palette & SR queue.
    pub shortcuts_a11y: TabletopShortcutsA11yBundle,
    /// G77: Active colorblind palette preset.
    pub colorblind_mode: ColorblindMode,
    /// G78: Deterministic `EFDECK1:` share code & import diff report.
    pub share_diff: ShowcaseDeckShareDiff,
    /// G78: Last share-code decode verification message.
    pub share_verify_status: String,
    /// G78: Bounded 4-player Commander table chat & redacted whisper log.
    pub chat_log: TableChatLog,
    /// G78: Monotonic tick counter for local chat postings.
    pub chat_tick: u64,
    /// G78: Active viewer seat for redacted projection (`None` = Spectator).
    pub chat_viewer: Option<SeatId>,
    /// G78: Live 7-stem HOYO-MiX & Voicebox mixer HUD controller.
    pub stem_mixer: StemMixerHud,
    /// G78: Latest read-only snapshot from `stem_mixer`.
    pub stem_snapshot: StemMixerHudSnapshot,
    /// Last status line shown inside G77/G78 Desktop panels.
    pub status_message: Option<String>,
}

impl Default for G77G78UxResource {
    fn default() -> Self {
        let synergy_report = showcase_commander_synergy_graph()
            .expect("showcase_commander_synergy_graph must succeed offline");
        let profile = showcase_match_stats_profile();
        let shortcuts_a11y = showcase_tabletop_shortcuts_a11y();
        let share_diff =
            showcase_deck_share_diff().expect("showcase_deck_share_diff must succeed offline");
        let share_verify_status = format!(
            "Verified {} <-> {} ({} rows)",
            share_diff
                .before_share_code
                .chars()
                .take(18)
                .collect::<String>(),
            share_diff
                .after_share_code
                .chars()
                .take(18)
                .collect::<String>(),
            share_diff.report.rows.len()
        );
        let (chat_log, chat_tick) = build_default_chat_log();
        let base_snapshot = showcase_stem_mixer_hud();
        let stem_mixer = base_snapshot.mixer.clone();
        let stem_snapshot = stem_mixer.snapshot();

        Self {
            synergy_report,
            profile,
            profile_mode_filter: None,
            shortcuts_a11y,
            colorblind_mode: ColorblindMode::HighContrast,
            share_diff,
            share_verify_status,
            chat_log,
            chat_tick,
            chat_viewer: Some(SEAT_0),
            stem_mixer,
            stem_snapshot,
            status_message: None,
        }
    }
}

fn build_default_chat_log() -> (TableChatLog, u64) {
    let mut cfg = TableChatConfig::default();
    cfg.rate_limit.capacity_tokens = 24;
    cfg.rate_limit.refill_tokens = 12;
    cfg.rate_limit.window_ticks = 10;
    cfg.privacy_mode = WhisperPrivacyMode::StrictHidden;

    let mut log = TableChatLog::new(cfg).expect("default TableChatLog config must be valid");
    let _ = log.send_callout(SEAT_0, QuickCallout::Ready, None, 1);
    let _ = log.send_public(SEAT_0, 2, "Good luck everyone, keeping a steady hand.");
    let _ = log.send_callout(SEAT_1, QuickCallout::PayTheTax, Some(SEAT_0), 4);
    let _ = log.send_callout(SEAT_2, QuickCallout::Threat, Some(SEAT_1), 6);
    let _ = log.send_whisper(
        SEAT_0,
        SEAT_2,
        8,
        "Secret whisper: hold interaction for Seat 1.",
    );
    let _ = log.send_alliance(
        SEAT_1,
        &[SEAT_1, SEAT_3],
        10,
        "Secret alliance: truce against Seat 0 engine.",
    );
    let _ = log.send_callout(SEAT_3, QuickCallout::BoardWipeWarning, None, 12);
    (log, 12)
}

impl G77G78UxResource {
    /// Cycles the active match mode filter in Profile & Replays.
    pub fn cycle_profile_mode_filter(&mut self) {
        self.profile_mode_filter = match self.profile_mode_filter {
            None => Some(MatchMode::Commander4p),
            Some(MatchMode::Commander4p) => Some(MatchMode::Standard),
            Some(MatchMode::Standard) => Some(MatchMode::Story),
            Some(_) => None,
        };
        let label = self
            .profile_mode_filter
            .map_or("All Modes", MatchMode::as_tag);
        self.status_message = Some(format!("Profile mode filter: {label}"));
    }

    /// Cycles the active colorblind palette preset and updates WCAG contrast checks.
    pub fn cycle_colorblind_mode(&mut self) {
        self.colorblind_mode = match self.colorblind_mode {
            ColorblindMode::Default => ColorblindMode::Deuteranopia,
            ColorblindMode::Deuteranopia => ColorblindMode::Protanopia,
            ColorblindMode::Protanopia => ColorblindMode::Tritanopia,
            ColorblindMode::Tritanopia => ColorblindMode::HighContrast,
            ColorblindMode::HighContrast => ColorblindMode::Default,
        };
        self.shortcuts_a11y.palette = ColorblindPalette::preset(self.colorblind_mode);
        self.status_message = Some(format!("Colorblind palette: {:?}", self.colorblind_mode));
    }

    /// Resets transient filters, viewer selection, and status banners to fail-closed defaults.
    pub fn reset_transient_state(&mut self) {
        self.profile_mode_filter = None;
        self.chat_viewer = None;
        self.status_message = None;
        self.stem_snapshot = self.stem_mixer.snapshot();
    }

    /// Re-verifies the active `EFDECK1:` share codes using CRC-32 decoding.
    pub fn verify_active_share_codes(&mut self) {
        let msg = match (
            decode_share_code(&self.share_diff.before_share_code),
            decode_share_code(&self.share_diff.after_share_code),
        ) {
            (Ok(b), Ok(a)) => {
                let b_name = sanitize_ascii_bounded(&b.name, 64);
                let a_name = sanitize_ascii_bounded(&a.name, 64);
                format!(
                    "CRC-32 OK: '{b_name}' ({} cards) -> '{a_name}' ({} cards)",
                    b.cards.iter().map(|c| u32::from(c.quantity)).sum::<u32>(),
                    a.cards.iter().map(|c| u32::from(c.quantity)).sum::<u32>()
                )
            }
            (Err(e), _) | (_, Err(e)) => {
                let err_txt = sanitize_ascii_bounded(&e.to_string(), MAX_G77_G78_STATUS_BYTES);
                format!("CRC-32 verify failed: {err_txt}")
            }
        };
        self.share_verify_status = sanitize_ascii_bounded(&msg, MAX_G77_G78_STATUS_BYTES);
        self.status_message = Some(self.share_verify_status.clone());
    }

    /// Returns a strictly redacted projection for the active viewer (`None` = Spectator).
    ///
    /// Fails closed even in release builds: if a seated projection ever fails
    /// [`verify_no_leak`], falls back to the spectator projection, and if that
    /// also fails, returns an empty spectator feed.
    #[must_use]
    pub fn projected_chat_feed(&self) -> ProjectedFeed {
        let feed = match self.chat_viewer {
            Some(seat) => self.chat_log.project_for_seat(seat),
            None => self.chat_log.project_for_spectator(),
        };
        if verify_no_leak(&feed).is_ok() {
            return feed;
        }
        let spectator = self.chat_log.project_for_spectator();
        if verify_no_leak(&spectator).is_ok() {
            return spectator;
        }
        let privacy_mode = self.chat_log.config().privacy_mode;
        ProjectedFeed {
            viewer: None,
            privacy_mode,
            entries: Vec::new(),
            suppressed_by_mute_count: 0,
            digest: ProjectedFeed::compute_digest(None, privacy_mode, &[], 0),
        }
    }

    /// Switches the chat feed viewer seat (`None` = Spectator).
    pub fn set_chat_viewer(&mut self, viewer: Option<SeatId>) {
        self.chat_viewer = viewer;
        let label =
            viewer.map_or_else(|| "Spectator".to_owned(), |s| format!("Seat {}", s.index()));
        self.status_message = Some(format!("Table chat projection: {label}"));
    }

    /// Posts a political quick callout from Seat 0 into the bounded chat log.
    pub fn send_chat_callout(&mut self, callout: QuickCallout) {
        self.chat_tick = self.chat_tick.saturating_add(1);
        match self
            .chat_log
            .send_callout(SEAT_0, callout, Some(SEAT_1), self.chat_tick)
        {
            Ok(_) => {
                self.status_message = Some(format!("Sent callout: {}", callout.as_str()));
            }
            Err(err) => {
                let msg = format!("Callout rejected: {err}");
                self.status_message = Some(sanitize_ascii_bounded(&msg, MAX_G77_G78_STATUS_BYTES));
            }
        }
    }

    /// Toggles whisper privacy between `StrictHidden` and `RedactedStub`.
    pub fn toggle_chat_privacy_mode(&mut self) {
        let next = match self.chat_log.config().privacy_mode {
            WhisperPrivacyMode::StrictHidden => WhisperPrivacyMode::RedactedStub,
            WhisperPrivacyMode::RedactedStub => WhisperPrivacyMode::StrictHidden,
        };
        self.chat_log.set_privacy_mode(next);
        self.status_message = Some(format!("Chat privacy mode: {next:?}"));
    }

    /// Applies a mixer preset and refreshes `stem_snapshot`.
    pub fn apply_mixer_preset(&mut self, preset: MixerPreset) {
        self.stem_mixer.apply_preset(preset);
        self.stem_snapshot = self.stem_mixer.snapshot();
        self.status_message = Some(format!("Stem mixer preset: {}", preset.as_str()));
    }

    /// Transitions the stem mixer scene phase and refreshes `stem_snapshot`.
    pub fn set_mixer_phase(&mut self, phase: ScenePhase) {
        self.stem_mixer.set_phase(phase);
        self.stem_snapshot = self.stem_mixer.snapshot();
        self.status_message = Some(format!("Stem scene phase: {}", phase.as_str()));
    }

    /// Toggles mute on a single stem channel.
    pub fn toggle_stem_mute(&mut self, channel: StemChannel) {
        let muted = self.stem_mixer.channel(channel).muted;
        self.stem_mixer.set_muted(channel, !muted);
        self.stem_snapshot = self.stem_mixer.snapshot();
        self.status_message = Some(format!(
            "Stem {} mute: {}",
            channel.as_str(),
            if !muted { "ON" } else { "OFF" }
        ));
    }

    /// Toggles `Commercial` vs `NonCommercial` licensing profile (fails closed on leaks).
    pub fn toggle_mixer_distribution_profile(&mut self) {
        let next = match self.stem_mixer.distribution_profile() {
            DistributionProfile::Commercial => DistributionProfile::NonCommercial,
            DistributionProfile::NonCommercial => DistributionProfile::Commercial,
        };
        self.stem_mixer.set_distribution_profile(next);
        self.stem_snapshot = self.stem_mixer.snapshot();
        let compliance = self.stem_mixer.assert_commercial_safe();
        self.status_message = Some(match compliance {
            Ok(report) => format!(
                "Audio profile: {} (compliant={}, fallback_subs={})",
                next.as_str(),
                report.compliant,
                report.fallback_substituted_count
            ),
            Err(err) => {
                let msg = format!("Commercial gate blocked: {err}");
                sanitize_ascii_bounded(&msg, MAX_G77_G78_STATUS_BYTES)
            }
        });
    }

    /// Toggles instant `0 ms` accessibility fade skip on the stem mixer.
    pub fn toggle_mixer_instant_skip(&mut self) {
        let next = !self.stem_mixer.instant_skip_a11y();
        self.stem_mixer.set_instant_skip_a11y(next);
        self.stem_snapshot = self.stem_mixer.snapshot();
        self.status_message = Some(format!(
            "Mixer instant 0 ms skip: {}",
            if next { "ON" } else { "OFF" }
        ));
    }

    /// Ensures the canonical narrator fallback binding exists (useful for verification).
    #[must_use]
    pub fn canonical_narrator_fallback_active(&self) -> bool {
        let report = self.stem_mixer.licensing_report();
        report.compliant
            && report
                .entries
                .iter()
                .filter(|e| e.flagged_non_commercial)
                .all(|e| e.fallback_active && e.resolved_voice_id == CANONICAL_NARRATOR_FALLBACK_ID)
    }

    /// Registers a native voice binding on the mixer.
    pub fn register_native_fallback_stem(&mut self) {
        let _ = self
            .stem_mixer
            .register_voice_binding(VoiceStemBinding::native(
                "narrator.frame",
                StemChannel::Narrator,
                CANONICAL_NARRATOR_NAME,
                CANONICAL_NARRATOR_FALLBACK_ID,
            ));
        self.stem_snapshot = self.stem_mixer.snapshot();
    }
}

pub(crate) fn spawn_synergy_combos_panel(
    parent: &mut ChildSpawnerCommands,
    g77: &G77G78UxResource,
) {
    let r = &g77.synergy_report;
    spawn_label(
        parent,
        format!(
            "Deck: {} | Commander: {} | Bracket {} | Density: {} bps | Edges: {} | Dead: {}",
            r.deck_name,
            r.commander_name,
            r.bracket.recommended_bracket,
            r.synergy_density_bps,
            r.edges.len(),
            r.dead_cards.len()
        ),
        12.0,
        COLOR_GOLD,
    );
    spawn_label(
        parent,
        format!("Bracket Rationale: {}", r.bracket.reason),
        11.0,
        COLOR_TEXT_MUTED,
    );
    for combo in &r.present_combos {
        spawn_label(
            parent,
            format!(
                "[COMBO] {} ({:?}, impact B{}): {}",
                combo.name, combo.kind, combo.bracket_impact, combo.description
            ),
            11.0,
            COLOR_EMERALD,
        );
    }
    for miss in &r.near_miss_combos {
        spawn_label(
            parent,
            format!(
                "[NEAR MISS] {} - missing '{}': {}",
                miss.name, miss.missing_piece, miss.hint
            ),
            11.0,
            COLOR_AMBER,
        );
    }
    for dead in &r.dead_cards {
        spawn_label(
            parent,
            format!("[DEAD CARD] {} - {}", dead.name, dead.reason),
            10.5,
            COLOR_CRIMSON,
        );
    }
    for edge in r.edges.iter().take(6) {
        spawn_label(
            parent,
            format!(
                "Edge: {} <-> {} ({} bps | tags: {})",
                edge.from,
                edge.to,
                edge.weight_bps,
                edge.shared_tags.join(", ")
            ),
            10.5,
            COLOR_TEAL,
        );
    }
}

/// Marker component tagging the Desktop Profile `[STARTERS SAFE]` + `[CLOSED DECKLISTS]` strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProfilePrivacyPillsMarker;

/// Marker component tagging the `[CLOSED DECKLISTS]` pill inside the Profile panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosedDecklistsPillMarker;

/// Marker component tagging the Desktop Chat `[WHISPER ISOLATED]` + `[SPOILER FIREWALL: ACTIVE]` strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatGuardPillsMarker;

/// Marker component tagging the `[WHISPER ISOLATED]` pill inside the Chat panel.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WhisperIsolatedPillMarker;

pub(crate) fn spawn_profile_replays_panel(
    parent: &mut ChildSpawnerCommands,
    g77: &G77G78UxResource,
) {
    crate::desktop_hub::spawn_labeled_pill_pair(
        parent,
        ProfilePrivacyPillsMarker,
        (
            crate::desktop_hub::StartersSafePillMarker,
            "[STARTERS SAFE]",
            COLOR_EMERALD,
        ),
        (ClosedDecklistsPillMarker, "[CLOSED DECKLISTS]", COLOR_TEAL),
    );
    let summary = g77.profile.summary(g77.profile_mode_filter);
    let filter_label = g77
        .profile_mode_filter
        .map_or("All Modes", MatchMode::as_tag);
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..Default::default()
        })
        .with_children(|hdr| {
            spawn_label(
                hdr,
                format!(
                    "{} ({}) | Matches: {} | Win: {} bps (Fair: {} bps, d{:+}) | Streak: {} (Best {})",
                    summary.display_name,
                    summary.favorite_commander,
                    summary.total_matches,
                    summary.win_rate_bps,
                    summary.expected_fair_win_rate_bps,
                    summary.delta_vs_fair_bps,
                    summary.current_win_streak,
                    summary.best_win_streak
                ),
                11.5,
                COLOR_GOLD,
            );
            spawn_button(
                hdr,
                format!("Mode: {filter_label}"),
                ArenaButtonAction::G77CycleProfileMode,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
        });

    let leaderboard = g77.profile.commander_leaderboard(g77.profile_mode_filter);
    for row in leaderboard.iter().take(5) {
        spawn_label(
            parent,
            format!(
                "#{} {} - {} games, {} bps win (d{:+})",
                row.rank, row.commander_name, row.matches, row.win_rate_bps, row.delta_vs_fair_bps
            ),
            10.5,
            COLOR_TEXT,
        );
    }
    let replay_filter = ReplayFilter {
        mode: g77.profile_mode_filter,
        ..Default::default()
    };
    let replays = g77.profile.replay_launcher_entries(&replay_filter);
    spawn_label(
        parent,
        format!("Verified .efreplay Entries: {}", replays.len()),
        11.0,
        COLOR_TEAL,
    );
    for r in replays.iter().take(5) {
        spawn_label(
            parent,
            format!(
                "{} | {} | {} | {}",
                r.match_id,
                r.mode.as_tag(),
                r.commander_name,
                r.replay_ref.launcher_link
            ),
            10.0,
            COLOR_TEXT_MUTED,
        );
    }
}

pub(crate) fn spawn_shortcuts_a11y_panel(
    parent: &mut ChildSpawnerCommands,
    g77: &G77G78UxResource,
) {
    let b = &g77.shortcuts_a11y;
    let conflicts = b.bindings.detect_conflicts();
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..Default::default()
        })
        .with_children(|hdr| {
            spawn_label(
                hdr,
                format!(
                    "Bindings: {} | Conflicts: {} | Radial Wedges: {} | Palette: {:?} | Queue: {}",
                    b.bindings.len(),
                    conflicts.len(),
                    b.radial_menu.wedges().len(),
                    g77.colorblind_mode,
                    b.announcements.len()
                ),
                11.5,
                COLOR_GOLD,
            );
            spawn_button(
                hdr,
                "Cycle Colorblind Palette",
                ArenaButtonAction::G77CycleColorblindMode,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
        });

    if let Ok(report) = b.palette.contrast_report() {
        parent
            .spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(4.0),
                ..Default::default()
            })
            .with_children(|row| {
                for (mana, ratio_x100, level) in report {
                    spawn_label(
                        row,
                        format!(
                            "{mana:?}: {}.{:02}:1 ({level:?})",
                            ratio_x100 / 100,
                            ratio_x100 % 100
                        ),
                        10.5,
                        COLOR_EMERALD,
                    );
                }
            });
    }

    for wedge in b.radial_menu.wedges() {
        spawn_label(
            parent,
            format!(
                "Radial {:?}: {:?} ({})",
                wedge.sector, wedge.action, wedge.label
            ),
            10.0,
            COLOR_TEXT_MUTED,
        );
    }
}

pub(crate) fn spawn_deck_share_diff_panel(
    parent: &mut ChildSpawnerCommands,
    g77: &G77G78UxResource,
) {
    let sd = &g77.share_diff;
    let s = &sd.report.summary;
    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..Default::default()
        })
        .with_children(|hdr| {
            spawn_label(
                hdr,
                format!(
                    "{} -> {} | +{} / -{} / dqty {} / moved {} | Avg MV: {}.{:02} -> {}.{:02}",
                    sd.report.before_name,
                    sd.report.after_name,
                    s.added_rows,
                    s.removed_rows,
                    s.quantity_changed_rows,
                    s.moved_section_rows,
                    s.avg_mv_x100_before / 100,
                    s.avg_mv_x100_before % 100,
                    s.avg_mv_x100_after / 100,
                    s.avg_mv_x100_after % 100,
                ),
                11.5,
                COLOR_GOLD,
            );
            spawn_button(
                hdr,
                "Verify CRC-32 Codes",
                ArenaButtonAction::G78VerifyShareCodes,
                COLOR_TEAL,
                COLOR_CARD,
            );
        });
    spawn_label(parent, g77.share_verify_status.clone(), 10.5, COLOR_TEAL);
    for warn in &sd.report.warnings {
        spawn_label(
            parent,
            format!("[{:?}] {}", warn.severity, warn.message),
            10.5,
            COLOR_AMBER,
        );
    }
    for row in sd.report.rows.iter().take(12) {
        let color = match row.marker {
            '+' => COLOR_EMERALD,
            '-' => COLOR_CRIMSON,
            _ => COLOR_TEXT,
        };
        spawn_label(parent, row.display_line.clone(), 10.5, color);
    }
}

pub(crate) fn spawn_table_chat_panel(parent: &mut ChildSpawnerCommands, g77: &G77G78UxResource) {
    crate::desktop_hub::spawn_labeled_pill_pair(
        parent,
        ChatGuardPillsMarker,
        (
            WhisperIsolatedPillMarker,
            "[WHISPER ISOLATED]",
            COLOR_EMERALD,
        ),
        (
            crate::desktop_hub::SpoilerFirewallPillMarker,
            "[SPOILER FIREWALL: ACTIVE]",
            COLOR_TEAL,
        ),
    );
    let feed = g77.projected_chat_feed();
    let viewer_label = g77
        .chat_viewer
        .map_or_else(|| "Spectator".to_owned(), |s| format!("Seat {}", s.index()));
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
        .with_children(|bar| {
            spawn_label(
                bar,
                format!(
                    "Viewer: {viewer_label} | Privacy: {:?} | Visible: {}",
                    feed.privacy_mode,
                    feed.entries.len()
                ),
                11.5,
                COLOR_GOLD,
            );
            for (label, viewer) in [
                ("Seat 0", Some(SEAT_0)),
                ("Seat 1", Some(SEAT_1)),
                ("Seat 2", Some(SEAT_2)),
                ("Seat 3", Some(SEAT_3)),
                ("Spectator", None),
            ] {
                let active = g77.chat_viewer == viewer;
                spawn_button(
                    bar,
                    label,
                    ArenaButtonAction::G78SetChatViewer(viewer.map(SeatId::index)),
                    if active {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
            }
            spawn_button(
                bar,
                "Toggle Privacy Mode",
                ArenaButtonAction::G78ToggleChatPrivacy,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
            spawn_button(
                bar,
                "Callout: Truce",
                ArenaButtonAction::G78SendCallout(QuickCallout::Truce),
                COLOR_TEAL,
                COLOR_CARD,
            );
            spawn_button(
                bar,
                "Callout: Threat",
                ArenaButtonAction::G78SendCallout(QuickCallout::Threat),
                COLOR_CRIMSON,
                COLOR_CARD,
            );
        });

    for entry in &feed.entries {
        match entry {
            ProjectedEntry::Visible {
                display_index,
                sender,
                channel,
                text,
                ..
            } => {
                spawn_label(
                    parent,
                    format!(
                        "#{display_index} Seat {} [{channel:?}]: {}",
                        sender.index(),
                        sanitize_ascii_bounded(text, MAX_G77_G78_STATUS_BYTES)
                    ),
                    10.5,
                    COLOR_TEXT,
                );
            }
            ProjectedEntry::Redacted {
                display_index,
                redacted_kind,
                ..
            } => {
                spawn_label(
                    parent,
                    format!("#{display_index} [REDACTED {redacted_kind:?}]"),
                    10.5,
                    COLOR_TEXT_MUTED,
                );
            }
        }
    }
}

/// Canonical Woodworth default head radius in meters (matching `bevy-binaural-dsp`).
pub const WOODWORTH_DEFAULT_HEAD_RADIUS_M: f32 = 0.0875;

/// Canonical Woodworth maximum clamped head radius in meters (matching `bevy-binaural-dsp`).
pub const WOODWORTH_MAX_HEAD_RADIUS_M: f32 = 0.15;

/// Maximum thunder distance represented in the Mixer readout (meters, 10 s @ 343 m/s).
pub const THUNDER_MAX_DISTANCE_M: f32 = 3_430.0;

/// Marker component tagging the Audio Mixer thunder distance / Woodworth ITD strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemMixerThunderItdStripMarker;

/// Marker component tagging the Audio Mixer thunder distance / Woodworth ITD text label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemMixerThunderItdReadoutMarker;

/// Marker component tagging the Audio Mixer Weather Preset & Thunder Distance controls strip.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemMixerWeatherControlsMarker;

/// Marker component tagging an individual quick weather preset selector button in Audio Mixer.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherPresetButtonMarker(pub bevy_weather_core::WeatherPreset);

/// Marker component tagging an individual thunder distance stepper button (in meters).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThunderDistanceButtonMarker(pub u32);

/// Computes bounded `(distance_m, delay_ms, left_itd_ms, right_itd_ms)` using the canonical
/// `343 m/s` speed of sound and Woodworth spherical-head ITD formula (`head_radius_m <= 0.15 m`).
#[must_use]
pub fn compute_thunder_woodworth_itd_ms(
    distance_m: f32,
    azimuth_deg: f32,
    head_radius_m: f32,
) -> (u32, u32, f32, f32) {
    let speed = bevy_weather_core::SPEED_OF_SOUND_MPS;
    let dist = if distance_m.is_finite() {
        distance_m.clamp(0.0, THUNDER_MAX_DISTANCE_M)
    } else {
        0.0
    };
    let delay_ms = ((dist / speed) * 1_000.0).round() as u32;
    let radius = if head_radius_m.is_finite() && head_radius_m > 0.0 {
        head_radius_m.min(WOODWORTH_MAX_HEAD_RADIUS_M)
    } else {
        WOODWORTH_DEFAULT_HEAD_RADIUS_M
    };
    let az = if azimuth_deg.is_finite() {
        azimuth_deg.clamp(-90.0, 90.0)
    } else {
        0.0
    };
    let theta = az.abs().to_radians();
    let itd_ms = ((radius / speed) * (theta + theta.sin())) * 1_000.0;
    let (left_ms, right_ms) = if az < 0.0 {
        (0.0, itd_ms)
    } else if az > 0.0 {
        (itd_ms, 0.0)
    } else {
        (0.0, 0.0)
    };
    (dist.round() as u32, delay_ms, left_ms, right_ms)
}

/// Formats the pure-ASCII Audio Mixer thunder distance + Woodworth binaural ITD readout.
#[must_use]
pub fn format_thunder_binaural_readout(
    distance_m: f32,
    azimuth_deg: f32,
    head_radius_m: f32,
) -> String {
    let (dist_m, delay_ms, left_ms, right_ms) =
        compute_thunder_woodworth_itd_ms(distance_m, azimuth_deg, head_radius_m);
    format!(
        "Dist: {dist_m} m | Delay: {delay_ms} ms @ 343 m/s | ITD: L +{left_ms:.3} ms / R +{right_ms:.3} ms"
    )
}

pub(crate) fn spawn_stem_mixer_panel(
    parent: &mut ChildSpawnerCommands,
    g77: &G77G78UxResource,
    g144_weather: Option<&crate::g144_weather_hud_bridge::G144WeatherHudState>,
) {
    let thunder_dist_m = g144_weather.map_or(0.0, |w| {
        (w.thunder_delay_ms as f32 / 1_000.0) * bevy_weather_core::SPEED_OF_SOUND_MPS
    });
    let azimuth_deg = if thunder_dist_m > 0.0 { -45.0 } else { 0.0 };
    let thunder_readout = format_thunder_binaural_readout(
        thunder_dist_m,
        azimuth_deg,
        WOODWORTH_DEFAULT_HEAD_RADIUS_M,
    );
    parent
        .spawn((
            StemMixerThunderItdStripMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|strip| {
            spawn_label(strip, "Thunder Acoustics:", 10.5, COLOR_GOLD);
            strip.spawn((
                StemMixerThunderItdReadoutMarker,
                Text::new(thunder_readout),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.5),
                    ..Default::default()
                },
                TextColor(COLOR_TEAL),
            ));
        });

    let active_wx =
        g144_weather.map_or(bevy_weather_core::WeatherPreset::Clear, |w| w.active_preset);
    let active_dist_m = g144_weather.and_then(|w| w.preview_thunder_distance_m);
    parent
        .spawn((
            StemMixerWeatherControlsMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(5.0),
                row_gap: Val::Px(4.0),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
        ))
        .with_children(|row| {
            spawn_label(row, "Weather:", 10.0, COLOR_TEXT_MUTED);
            for preset in crate::g144_weather_hud_bridge::QUICK_WEATHER_PRESETS {
                let active = active_wx == preset;
                let border = if active {
                    COLOR_GOLD
                } else {
                    COLOR_BORDER_MUTED
                };
                let bg = if active { COLOR_CARD } else { COLOR_PANEL_ALT };
                let short_label = match preset {
                    bevy_weather_core::WeatherPreset::Thunderstorm => "Storm",
                    other => other.name(),
                };
                #[allow(deprecated)]
                row.spawn((
                    WeatherPresetButtonMarker(preset),
                    ArenaButtonAction::SetWeatherPreset(preset),
                    bevy::ui::Interaction::default(),
                    crate::ui::ArenaButtonStyle::from_base(bg),
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(border),
                ))
                .with_children(|b| {
                    spawn_label(
                        b,
                        short_label,
                        10.0,
                        if active { COLOR_GOLD } else { COLOR_TEXT },
                    );
                });
            }
            spawn_label(row, "Thunder Dist:", 10.0, COLOR_TEXT_MUTED);
            for dist_m in crate::g144_weather_hud_bridge::THUNDER_DISTANCE_PRESETS_M {
                let active = active_dist_m == Some(dist_m);
                let border = if active {
                    COLOR_TEAL
                } else {
                    COLOR_BORDER_MUTED
                };
                let bg = if active { COLOR_CARD } else { COLOR_PANEL_ALT };
                #[allow(deprecated)]
                row.spawn((
                    ThunderDistanceButtonMarker(dist_m),
                    ArenaButtonAction::SetThunderDistanceMeters(dist_m),
                    bevy::ui::Interaction::default(),
                    crate::ui::ArenaButtonStyle::from_base(bg),
                    Node {
                        padding: UiRect::axes(Val::Px(7.0), Val::Px(2.5)),
                        border: UiRect::all(Val::Px(1.0)),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        flex_shrink: 0.0,
                        overflow: Overflow::clip(),
                        ..Default::default()
                    },
                    BackgroundColor(bg),
                    BorderColor::all(border),
                ))
                .with_children(|b| {
                    spawn_label(
                        b,
                        format!("{dist_m}m"),
                        10.0,
                        if active { COLOR_TEAL } else { COLOR_TEXT },
                    );
                });
            }
        });

    let snap = &g77.stem_snapshot;
    let lic = &snap.licensing;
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
        .with_children(|bar| {
            spawn_label(
                bar,
                format!(
                    "Profile: {} | Compliant: {} | Fallback Subs: {} | Phase: {} | 0ms Skip: {}",
                    lic.profile.as_str(),
                    lic.compliant,
                    lic.fallback_substituted_count,
                    snap.active_phase.as_str(),
                    snap.instant_skip_a11y
                ),
                11.5,
                if lic.compliant {
                    COLOR_EMERALD
                } else {
                    COLOR_CRIMSON
                },
            );
            spawn_button(
                bar,
                "Toggle Commercial Gate",
                ArenaButtonAction::G78ToggleMixerProfile,
                COLOR_AMBER,
                COLOR_CARD,
            );
            spawn_button(
                bar,
                "Toggle 0 ms Skip",
                ArenaButtonAction::G78ToggleMixerSkip,
                COLOR_SAPPHIRE,
                COLOR_CARD,
            );
        });

    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            column_gap: Val::Px(6.0),
            row_gap: Val::Px(4.0),
            ..Default::default()
        })
        .with_children(|row| {
            for preset in MixerPreset::ALL {
                let active = g77.stem_mixer.active_preset() == Some(preset);
                spawn_button(
                    row,
                    preset.as_str(),
                    ArenaButtonAction::G78SetMixerPreset(preset),
                    if active {
                        COLOR_GOLD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
            }
            for phase in ScenePhase::ALL {
                let active = snap.active_phase == phase;
                spawn_button(
                    row,
                    format!("Phase: {}", phase.as_str()),
                    ArenaButtonAction::G78SetMixerPhase(phase),
                    if active { COLOR_TEAL } else { COLOR_PANEL_ALT },
                    COLOR_CARD,
                );
            }
        });

    for ch in StemChannel::ALL {
        let state = g77.stem_mixer.channel(ch);
        let eff = snap
            .effective_gains
            .channels
            .get(&ch)
            .and_then(|g| g.output_cdb)
            .map_or_else(|| "SILENT".to_owned(), format_centi_db);
        parent
            .spawn(Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(2.0)),
                ..Default::default()
            })
            .with_children(|row| {
                spawn_label(
                    row,
                    format!(
                        "{}: fader {} -> eff {eff}{}",
                        ch.as_str(),
                        format_centi_db(state.gain.centi_db()),
                        if state.muted { " [MUTED]" } else { "" }
                    ),
                    10.5,
                    if state.muted {
                        COLOR_TEXT_MUTED
                    } else {
                        COLOR_TEXT
                    },
                );
                spawn_button(
                    row,
                    if state.muted { "Unmute" } else { "Mute" },
                    ArenaButtonAction::G78ToggleStemMute(ch),
                    if state.muted {
                        COLOR_CRIMSON
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
            });
    }

    spawn_label(
        parent,
        format!(
            "Commercial Fallback Voice: {CANONICAL_NARRATOR_NAME} ({CANONICAL_NARRATOR_FALLBACK_ID})"
        ),
        10.0,
        COLOR_TEXT_MUTED,
    );
}
