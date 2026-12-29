//! First-class Desktop Bevy `0.20.1` mounting layer for the three `G76` UX crates:
//!
//! - `ef-mana-autotapper-ux`: Smart auto-tapper preview badge (highlighted mana sources,
//!   open colors left, life-cost warning, Full Control indicator).
//! - `ef-targeting-arrow-ux`: Scoped SVG targeting arrows & legality tooltip strip
//!   (Ward / Hexproof / Shroud / Protection badges with collision-free unique SVG IDs).
//! - `ef-arena-onboarding-quests`: 5-Color Challenge & HSR Trailblazer onboarding panel
//!   (`W` Gepard, `U` Dan Heng, `B` Kafka, `R` Himeko, `G` March 7th) with `0 ms` skip toggle.

use std::collections::HashSet;

use bevy::color::Color;
use bevy::ecs::component::Component;
use bevy::ecs::hierarchy::ChildSpawnerCommands;
use bevy::ecs::resource::Resource;
use bevy::text::{TextColor, TextFont};
#[allow(deprecated)]
use bevy::ui::Interaction;
use bevy::ui::widget::Text;
use bevy::ui::{
    AlignItems, BackgroundColor, BorderColor, FlexDirection, FlexWrap, JustifyContent, Node,
    Overflow, UiRect, Val,
};
use ef_arena_gui_state::TargetMode;
use ef_arena_onboarding_quests::{
    FRAME_NARRATOR_ID, ManaColor, OnboardingCatalog, OnboardingProgress, default_onboarding_catalog,
};
use ef_commander_live_session::RedactedTableSnapshot;
use ef_mana_autotapper_ux::{ManaAutoTapperShowcase, showcase_mana_autotapper};
use ef_mtg_rules::ActionTarget;
use ef_targeting_arrow_ux::{
    ArrowKind, ArrowLinkRequest, OverlayBuildOptions, Point2i, TargetHighlightState,
    TargetingOverlay, build_targeting_overlay, clear_overlay, showcase_targeting_arrow_ux,
};

use crate::ui::{
    ArenaButtonAction, ArenaButtonStyle, COLOR_AMBER, COLOR_BORDER_MUTED, COLOR_CARD,
    COLOR_CRIMSON, COLOR_EMERALD, COLOR_GOLD, COLOR_PANEL_ALT, COLOR_PANEL_HOVER,
    COLOR_PANEL_PRESSED, COLOR_SAPPHIRE, COLOR_TEAL, COLOR_TEXT, COLOR_TEXT_MUTED, spawn_button,
    spawn_label,
};

/// Fixed minimum height shared by all 5 WUBRG Color Challenge action buttons so
/// 1-line and 2-line lesson CTAs align horizontally across the row.
pub const COLOR_CHALLENGE_BUTTON_MIN_HEIGHT_PX: f32 = 46.0;

/// Maximum byte length retained for `G76UxResource::status_message`.
pub const MAX_G76_STATUS_BYTES: usize = 256;

fn sanitize_ascii_status(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().min(MAX_G76_STATUS_BYTES));
    for ch in raw.chars() {
        if out.len() >= MAX_G76_STATUS_BYTES {
            break;
        }
        if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
            out.push(ch);
        } else {
            out.push('?');
        }
    }
    out
}

/// Marker component on the 5-column WUBRG Color Challenge track row container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorChallengeTrackRow;

/// Marker component tagging each individual W/U/B/R/G track card.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorChallengeTrackCard(pub ManaColor);

/// Marker component tagging each W/U/B/R/G Color Challenge lesson action button.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorChallengeActionButton(pub ManaColor);

/// Color-identity visual accents for a W/U/B/R/G Color Challenge track card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WubrgCardAccent {
    /// Solid top accent bar color.
    pub stripe: Color,
    /// Outer card border and header divider color.
    pub border: Color,
    /// Subtle translucent background tint behind the card header.
    pub header_bg: Color,
    /// High-contrast mentor/code header text color.
    pub header_text: Color,
    /// Accent border for the lesson completion CTA button.
    pub button_border: Color,
}

/// Returns crisp W/U/B/R/G color-identity accents for each Color Challenge card:
/// `W`=ivory-gold, `U`=sapphire, `B`=obsidian-violet, `R`=crimson-amber, `G`=emerald.
#[must_use]
pub const fn wubrg_card_accent(color: ManaColor) -> WubrgCardAccent {
    match color {
        ManaColor::White => WubrgCardAccent {
            stripe: Color::srgb(0.93, 0.85, 0.58),
            border: Color::srgb(0.88, 0.78, 0.48),
            header_bg: Color::srgba(0.95, 0.90, 0.72, 0.14),
            header_text: Color::srgb(0.95, 0.90, 0.72),
            button_border: Color::srgb(0.88, 0.78, 0.48),
        },
        ManaColor::Blue => WubrgCardAccent {
            stripe: COLOR_SAPPHIRE,
            border: COLOR_SAPPHIRE,
            header_bg: Color::srgba(0.22, 0.74, 0.97, 0.14),
            header_text: Color::srgb(0.42, 0.82, 0.99),
            button_border: COLOR_SAPPHIRE,
        },
        ManaColor::Black => WubrgCardAccent {
            stripe: Color::srgb(0.62, 0.42, 0.90),
            border: Color::srgb(0.56, 0.36, 0.84),
            header_bg: Color::srgba(0.38, 0.22, 0.60, 0.26),
            header_text: Color::srgb(0.78, 0.64, 0.99),
            button_border: Color::srgb(0.62, 0.42, 0.90),
        },
        ManaColor::Red => WubrgCardAccent {
            stripe: Color::srgb(0.94, 0.42, 0.20),
            border: Color::srgb(0.92, 0.34, 0.24),
            header_bg: Color::srgba(0.86, 0.22, 0.16, 0.18),
            header_text: Color::srgb(0.99, 0.58, 0.36),
            button_border: Color::srgb(0.94, 0.44, 0.22),
        },
        ManaColor::Green => WubrgCardAccent {
            stripe: COLOR_EMERALD,
            border: COLOR_EMERALD,
            header_bg: Color::srgba(0.20, 0.83, 0.60, 0.14),
            header_text: Color::srgb(0.36, 0.91, 0.69),
            button_border: COLOR_EMERALD,
        },
    }
}

/// Authoritative progress summary across all 5 Color Challenge tracks (lessons + finales).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnboardingProgressSummary {
    /// Completed lesson and finale nodes across all 5 tracks.
    pub completed_nodes: usize,
    /// Total lesson and finale nodes across all 5 tracks (expected: 25).
    pub total_nodes: usize,
    /// Integer completion percentage (`0..=100`).
    pub percent: u32,
    /// Commercial-safe narrator fallback UUID preserved in the header.
    pub fallback_voice_id: &'static str,
}

/// Source mode governing whether targeting arrows draw showcase fixtures or live match state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TargetingArrowMode {
    /// Non-live menu/preview screens showing canned showcase fixtures on toggle.
    #[default]
    Showcase,
    /// Active live tabletop match; never emits canned showcase arrows.
    LiveTabletop,
}

/// Bevy `Resource` uniting `ef-mana-autotapper-ux`, `ef-targeting-arrow-ux`, and
/// `ef-arena-onboarding-quests` inside the First-Class Desktop GUI.
#[derive(Resource)]
pub struct G76UxResource {
    /// Smart auto-tapper showcase previews.
    pub auto_tapper: ManaAutoTapperShowcase,
    /// Full Control manual override indicator.
    pub full_control: bool,
    /// Whether the targeting arrow & legality tooltip strip is toggled ON.
    pub arrows_enabled: bool,
    /// Strict source mode locking out canned showcase arrows during live gameplay.
    pub arrow_mode: TargetingArrowMode,
    /// Scoped targeting arrow overlay (rebuilt deterministically for `"desktop-tabletop"`).
    pub targeting_overlay: TargetingOverlay,
    /// Authoritative 5-Color HSR onboarding catalog.
    pub onboarding_catalog: OnboardingCatalog,
    /// Save/resume progression state for the local Trailblazer.
    pub onboarding_progress: OnboardingProgress,
    /// Whether the veteran `0 ms` skip toggle is active.
    pub veteran_skipped: bool,
    /// Last status line shown across G76 panels.
    pub status_message: Option<String>,
}

impl Default for G76UxResource {
    fn default() -> Self {
        let base = showcase_targeting_arrow_ux();
        let requests = build_desktop_requests(&base);
        let opts = OverlayBuildOptions::new("desktop-tabletop");
        let built = build_targeting_overlay(&requests, &base.evaluations, &opts).unwrap_or(base);
        Self {
            auto_tapper: showcase_mana_autotapper(),
            full_control: false,
            arrows_enabled: false,
            arrow_mode: TargetingArrowMode::Showcase,
            targeting_overlay: clear_overlay(&built),
            onboarding_catalog: default_onboarding_catalog(),
            onboarding_progress: OnboardingProgress::new("trailblazer.desktop"),
            veteran_skipped: false,
            status_message: None,
        }
    }
}

fn build_desktop_requests(base: &TargetingOverlay) -> Vec<ArrowLinkRequest> {
    base.arrows
        .iter()
        .map(|a| ArrowLinkRequest {
            source_id: a.source_id,
            source_label: format!("Spell {}", a.source_id),
            source_anchor: Point2i::new(960, 920),
            target_id: a.target_id,
            target_label: format!("Target {}", a.target_id),
            target_anchor: a.curve.arrowhead_tip,
            kind: a.kind,
            order_index: a.order_index,
            highlight: a.highlight,
            tooltip: a.tooltip.clone(),
            ward_warning: a.ward_warning.clone(),
        })
        .collect()
}

impl G76UxResource {
    /// Toggles Full Control manual override on the Auto-Tapper preview badge.
    pub fn toggle_full_control(&mut self) {
        self.full_control = !self.full_control;
        self.status_message = Some(format!(
            "Auto-Tapper Full Control: {}",
            if self.full_control { "ON" } else { "OFF" }
        ));
    }

    /// Toggles the scoped SVG targeting arrows & legality tooltip overlay.
    ///
    /// On live tabletop sessions (`arrow_mode == TargetingArrowMode::LiveTabletop`),
    /// never falls back to canned showcase arrows; callers immediately invoke
    /// [`Self::sync_live_targeting_overlay`].
    pub fn toggle_targeting_arrows(&mut self) {
        self.arrows_enabled = !self.arrows_enabled;
        if self.arrow_mode == TargetingArrowMode::LiveTabletop {
            if !self.arrows_enabled {
                self.targeting_overlay = clear_overlay(&self.targeting_overlay);
            }
        } else {
            let base = showcase_targeting_arrow_ux();
            let requests = build_desktop_requests(&base);
            let opts = OverlayBuildOptions::new("desktop-tabletop");
            let built =
                build_targeting_overlay(&requests, &base.evaluations, &opts).unwrap_or(base);
            self.targeting_overlay = if self.arrows_enabled {
                built
            } else {
                clear_overlay(&built)
            };
        }
        self.status_message = Some(format!(
            "Targeting Arrows: {} ({} arrows)",
            if self.arrows_enabled { "ON" } else { "OFF" },
            self.targeting_overlay.arrows.len()
        ));
    }

    /// Clears the live tabletop 2D overlay and locks out canned showcase arrows.
    pub fn clear_live_targeting_overlay(&mut self) {
        self.arrow_mode = TargetingArrowMode::LiveTabletop;
        self.targeting_overlay = clear_overlay(&self.targeting_overlay);
    }

    /// Synchronizes the 2D targeting arrow overlay strictly from live tabletop state.
    ///
    /// Produces 0 arrows when `arrows_enabled` is `false` or when combat, stack, and
    /// active target selection are empty. Never injects canned showcase arrows.
    pub fn sync_live_targeting_overlay(
        &mut self,
        snap: &RedactedTableSnapshot,
        target_mode: &TargetMode,
        hovered_card_id: Option<u64>,
    ) {
        self.arrow_mode = TargetingArrowMode::LiveTabletop;
        if !self.arrows_enabled {
            self.targeting_overlay = clear_overlay(&self.targeting_overlay);
            return;
        }
        let mut requests = Vec::new();
        let mut order: u32 = 1;

        for atk in &snap.combat.attackers {
            let def_seat = u64::from(atk.defender.0);
            let def_y = if atk.defender == snap.viewer {
                920
            } else {
                160
            };
            requests.push(ArrowLinkRequest {
                source_id: atk.attacker.0,
                source_label: format!("Attacker {}", atk.attacker.0),
                source_anchor: Point2i::new(720 + (order as i32) * 80, 680),
                target_id: def_seat,
                target_label: format!("Seat {}", atk.defender.0),
                target_anchor: Point2i::new(960, def_y),
                kind: ArrowKind::Attack,
                order_index: Some(order),
                highlight: TargetHighlightState::Legal,
                tooltip: format!("Attacking Seat {}", atk.defender.0),
                ward_warning: None,
            });
            order = order.saturating_add(1);
        }

        for blk in &snap.combat.blockers {
            requests.push(ArrowLinkRequest {
                source_id: blk.blocker.0,
                source_label: format!("Blocker {}", blk.blocker.0),
                source_anchor: Point2i::new(640 + (order as i32) * 80, 320),
                target_id: blk.attacker.0,
                target_label: format!("Attacker {}", blk.attacker.0),
                target_anchor: Point2i::new(720, 680),
                kind: ArrowKind::Block,
                order_index: Some(order),
                highlight: TargetHighlightState::Legal,
                tooltip: format!("Blocking Attacker {}", blk.attacker.0),
                ward_warning: None,
            });
            order = order.saturating_add(1);
        }

        if let TargetMode::Selecting(ctx) = target_mode {
            let active_target = hovered_card_id
                .filter(|id| ctx.valid_target_ids.contains(id))
                .or_else(|| ctx.selected_target_ids.last().copied());
            if let Some(target_id) = active_target {
                requests.push(ArrowLinkRequest {
                    source_id: ctx.source_object_id,
                    source_label: ctx.source_name.clone(),
                    source_anchor: Point2i::new(960, 840),
                    target_id,
                    target_label: format!("Target {target_id}"),
                    target_anchor: Point2i::new(960, 300),
                    kind: ArrowKind::SpellTarget,
                    order_index: Some(order),
                    highlight: TargetHighlightState::Legal,
                    tooltip: format!("Targeting {target_id}"),
                    ward_warning: None,
                });
                order = order.saturating_add(1);
            }
        }

        for item in &snap.stack_top_to_bottom {
            for tgt in &item.targets {
                let (target_id, target_label, target_y) = match tgt {
                    ActionTarget::Permanent(id) => (id.0, format!("Permanent {}", id.0), 340),
                    ActionTarget::Player(pid) => (
                        u64::from(pid.0),
                        format!("Seat {}", pid.0),
                        if *pid == snap.viewer { 920 } else { 160 },
                    ),
                    ActionTarget::StackItem(stack_idx) => {
                        (*stack_idx as u64, format!("Stack #{stack_idx}"), 480)
                    }
                };
                requests.push(ArrowLinkRequest {
                    source_id: item.stack_item_id.0,
                    source_label: item.name.clone(),
                    source_anchor: Point2i::new(1460, 500),
                    target_id,
                    target_label: target_label.clone(),
                    target_anchor: Point2i::new(960, target_y),
                    kind: ArrowKind::SpellTarget,
                    order_index: Some(order),
                    highlight: TargetHighlightState::Legal,
                    tooltip: format!("{} -> {}", item.name, target_label),
                    ward_warning: None,
                });
                order = order.saturating_add(1);
            }
        }

        if requests.is_empty() {
            self.targeting_overlay = clear_overlay(&self.targeting_overlay);
            return;
        }
        let opts = OverlayBuildOptions::new("desktop-tabletop");
        if let Ok(built) = build_targeting_overlay(&requests, &[], &opts) {
            self.targeting_overlay = built;
        }
    }

    /// Completes a lesson in the 5-Color Challenge & claims its reward idempotently.
    ///
    /// Fails closed on unknown or out-of-order lessons without reporting false success.
    pub fn complete_lesson(&mut self, lesson_id: &str) {
        if let Err(err) = self
            .onboarding_progress
            .record_lesson_completion(&self.onboarding_catalog, lesson_id)
        {
            self.status_message = Some(sanitize_ascii_status(&format!(
                "Onboarding lesson rejected: {err}"
            )));
            return;
        }
        if let Some(challenge) = self
            .onboarding_catalog
            .challenges
            .iter()
            .find(|c| c.lessons.iter().any(|l| l.lesson_id == lesson_id))
            && let Some(lesson) = challenge.lessons.iter().find(|l| l.lesson_id == lesson_id)
        {
            let _ = self
                .onboarding_progress
                .claim_reward(&self.onboarding_catalog, &lesson.reward_id);
        }
        self.status_message = Some(sanitize_ascii_status(&format!(
            "Completed onboarding lesson: {lesson_id}"
        )));
    }

    /// Clears transient tabletop overlay flags (`full_control`, `arrows_enabled`,
    /// targeting arrows, and `status_message`) while preserving onboarding progress.
    pub fn reset_transient_state(&mut self) {
        self.full_control = false;
        self.arrows_enabled = false;
        self.arrow_mode = TargetingArrowMode::Showcase;
        self.targeting_overlay = clear_overlay(&self.targeting_overlay);
        self.status_message = None;
    }

    /// Toggles the veteran `0 ms` onboarding skip state.
    pub fn toggle_veteran_skip(&mut self) {
        self.veteran_skipped = !self.veteran_skipped;
        if self.veteran_skipped {
            let decks = self
                .onboarding_progress
                .skip_tutorial(&self.onboarding_catalog);
            self.status_message = Some(format!(
                "Veteran skip ON (0 ms) - unlocked {decks} starter decks"
            ));
        } else {
            self.onboarding_progress = OnboardingProgress::new("trailblazer.desktop");
            self.status_message = Some("Veteran skip OFF - guided onboarding reset".to_owned());
        }
    }

    /// Computes the authoritative progress summary across all 5 Color Challenge tracks.
    ///
    /// Uses `OnboardingCatalog::total_node_count()` so the denominator matches the
    /// per-track `Lessons: X/5` counters and `OnboardingProgress::completion_bps()`
    /// (20 lessons + 5 mentor duel finales = 25 total nodes).
    #[must_use]
    pub fn onboarding_progress_summary(&self) -> OnboardingProgressSummary {
        let total_nodes = self.onboarding_catalog.total_node_count();
        let completed_nodes = self
            .onboarding_catalog
            .challenges
            .iter()
            .flat_map(|c| c.lessons.iter())
            .filter(|l| {
                self.onboarding_progress
                    .completed_lessons
                    .contains(&l.lesson_id)
            })
            .count();
        let percent = self
            .onboarding_progress
            .completion_bps(&self.onboarding_catalog)
            / 100;
        OnboardingProgressSummary {
            completed_nodes,
            total_nodes,
            percent,
            fallback_voice_id: FRAME_NARRATOR_ID,
        }
    }

    /// Formats the Color Challenge header progress line with the commercial fallback UUID.
    #[must_use]
    pub fn onboarding_header_line(&self) -> String {
        let summary = self.onboarding_progress_summary();
        format!(
            "Progress: {}/{} lessons ({}%) | Fallback Voice: {}",
            summary.completed_nodes,
            summary.total_nodes,
            summary.percent,
            summary.fallback_voice_id
        )
    }

    /// Returns `(duplicate_count, missing_refs)` for the current targeting SVG markup.
    #[must_use]
    pub fn audit_targeting_svg(&self) -> (usize, Vec<String>) {
        let svg = &self.targeting_overlay.svg_markup;
        let mut seen = HashSet::new();
        let mut duplicates = 0usize;
        let mut rest = svg.as_str();
        while let Some(pos) = rest.find("id=\"") {
            let is_attr = pos == 0
                || rest
                    .as_bytes()
                    .get(pos - 1)
                    .is_some_and(u8::is_ascii_whitespace);
            let after = &rest[pos + 4..];
            if let Some(end) = after.find('"') {
                if is_attr && !seen.insert(after[..end].to_owned()) {
                    duplicates += 1;
                }
                rest = &after[end + 1..];
            } else {
                break;
            }
        }
        let mut missing = Vec::new();
        let mut url_rest = svg.as_str();
        while let Some(pos) = url_rest.find("url(#") {
            let after = &url_rest[pos + 5..];
            if let Some(end) = after.find(')') {
                let target = &after[..end];
                if !seen.contains(target) {
                    missing.push(target.to_owned());
                }
                url_rest = &after[end + 1..];
            } else {
                break;
            }
        }
        (duplicates, missing)
    }

    /// Concise Auto-Tapper summary line for the Tabletop strip.
    #[must_use]
    pub fn auto_tapper_summary_line(&self) -> String {
        let preview = &self.auto_tapper.basic_vs_utility_preview;
        let sources: Vec<String> = preview
            .planned_taps
            .iter()
            .map(|t| format!("{} ({})", t.source_name, t.produced.code()))
            .collect();
        let open: Vec<&str> = preview.colors_left_open.iter().map(|c| c.code()).collect();
        let life = preview
            .total_life_cost
            .max(self.auto_tapper.hybrid_phyrexian_preview.total_life_cost);
        let life_part = if life > 0 {
            format!(" | Life Cost: -{life}")
        } else {
            String::new()
        };
        let fc_part = if self.full_control {
            " | FULL CONTROL"
        } else {
            ""
        };
        format!(
            "Auto-Tap: {} | Open: {}{life_part}{fc_part}",
            sources.join(", "),
            open.join(" ")
        )
    }
}

/// Spawns the compact G76 Tabletop strip (Auto-Tapper preview badge + Targeting Arrows/Legality tooltip strip).
pub(crate) fn spawn_g76_tabletop_strip(parent: &mut ChildSpawnerCommands, g76: &G76UxResource) {
    parent
        .spawn((
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                padding: UiRect::axes(Val::Px(10.0), Val::Px(5.0)),
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(4.0),
                border: UiRect::all(Val::Px(1.0)),
                ..Default::default()
            },
            BackgroundColor(COLOR_PANEL_ALT),
            BorderColor::all(COLOR_BORDER_MUTED),
        ))
        .with_children(|bar| {
            spawn_label(bar, g76.auto_tapper_summary_line(), 11.0, COLOR_GOLD);
            bar.spawn(Node {
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(6.0),
                ..Default::default()
            })
            .with_children(|btns| {
                spawn_button(
                    btns,
                    if g76.full_control {
                        "Auto-Tap FC: ON"
                    } else {
                        "Auto-Tap FC: OFF"
                    },
                    ArenaButtonAction::G76ToggleFullControl,
                    if g76.full_control {
                        COLOR_AMBER
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
                spawn_button(
                    btns,
                    if g76.arrows_enabled {
                        "Arrows: ON"
                    } else {
                        "Arrows: OFF"
                    },
                    ArenaButtonAction::G76ToggleTargetingArrows,
                    if g76.arrows_enabled {
                        COLOR_EMERALD
                    } else {
                        COLOR_BORDER_MUTED
                    },
                    COLOR_CARD,
                );
            });
        });

    if g76.arrows_enabled && !g76.targeting_overlay.arrows.is_empty() {
        parent
            .spawn((
                Node {
                    width: Val::Percent(100.0),
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    column_gap: Val::Px(6.0),
                    row_gap: Val::Px(4.0),
                    padding: UiRect::axes(Val::Px(10.0), Val::Px(4.0)),
                    border: UiRect::all(Val::Px(1.0)),
                    ..Default::default()
                },
                BackgroundColor(COLOR_CARD),
                BorderColor::all(COLOR_TEAL),
            ))
            .with_children(|strip| {
                for arrow in &g76.targeting_overlay.arrows {
                    let color = match arrow.highlight {
                        TargetHighlightState::Legal => COLOR_EMERALD,
                        TargetHighlightState::LegalWithWard => COLOR_AMBER,
                        TargetHighlightState::Illegal => COLOR_CRIMSON,
                    };
                    let tip = arrow.ward_warning.as_deref().unwrap_or(&arrow.tooltip);
                    spawn_label(
                        strip,
                        format!("Obj #{}: {tip}", arrow.target_id),
                        10.5,
                        color,
                    );
                }
            });
    }
}

#[allow(deprecated)]
fn spawn_color_challenge_action_button(
    parent: &mut ChildSpawnerCommands,
    color: ManaColor,
    label: String,
    action: ArenaButtonAction,
    border: Color,
    bg: Color,
) {
    parent
        .spawn((
            ColorChallengeActionButton(color),
            action,
            Interaction::default(),
            ArenaButtonStyle {
                normal: bg,
                hover: COLOR_PANEL_HOVER,
                pressed: COLOR_PANEL_PRESSED,
            },
            Node {
                width: Val::Percent(100.0),
                min_height: Val::Px(COLOR_CHALLENGE_BUTTON_MIN_HEIGHT_PX),
                padding: UiRect::axes(Val::Px(12.0), Val::Px(7.0)),
                border: UiRect::all(Val::Px(1.5)),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..Default::default()
            },
            BackgroundColor(bg),
            BorderColor::all(border),
        ))
        .with_children(|b| {
            spawn_label(b, label, 13.0, COLOR_TEXT);
        });
}

/// Marker component tagging the Desktop Onboarding WUBRG progress pill container.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingWubrgProgressPillMarker;

/// Marker component tagging the Desktop Onboarding WUBRG progress text label.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardingWubrgProgressTextMarker;

/// Formats the pure-ASCII Desktop Onboarding WUBRG progress readout matching Browser WASM `G144.38`.
#[must_use]
pub fn format_onboarding_wubrg_progress(g76: &G76UxResource) -> String {
    let total = g76.onboarding_catalog.challenges.len();
    let done = g76
        .onboarding_catalog
        .challenges
        .iter()
        .filter(|c| {
            !c.lessons.is_empty()
                && c.lessons.iter().all(|l| {
                    g76.onboarding_progress
                        .completed_lessons
                        .contains(&l.lesson_id)
                })
        })
        .count();
    format!("Completed {done} / {total} WUBRG Challenges | Skip Latency: 0 ms")
}

/// Spawns the 5-Color Challenge & HSR Onboarding panel inside the Desktop Mode Hub.
pub(crate) fn spawn_color_challenge_panel(parent: &mut ChildSpawnerCommands, g76: &G76UxResource) {
    parent
        .spawn((
            OnboardingWubrgProgressPillMarker,
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                column_gap: Val::Px(6.0),
                row_gap: Val::Px(2.0),
                padding: UiRect::axes(Val::Px(8.0), Val::Px(3.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_shrink: 0.0,
                overflow: Overflow::clip(),
                ..Default::default()
            },
            BackgroundColor(COLOR_CARD),
            BorderColor::all(COLOR_EMERALD),
        ))
        .with_children(|pill| {
            pill.spawn((
                OnboardingWubrgProgressTextMarker,
                Text::new(format_onboarding_wubrg_progress(g76)),
                TextFont {
                    font_size: bevy::text::FontSize::Px(10.5),
                    ..Default::default()
                },
                TextColor(COLOR_EMERALD),
            ));
        });

    parent
        .spawn(Node {
            width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: Val::Px(12.0),
            row_gap: Val::Px(6.0),
            ..Default::default()
        })
        .with_children(|hdr| {
            spawn_label(hdr, g76.onboarding_header_line(), 12.0, COLOR_TEXT);
            spawn_button(
                hdr,
                if g76.veteran_skipped {
                    "Veteran Skip (0 ms): ON"
                } else {
                    "Veteran Skip (0 ms): OFF"
                },
                ArenaButtonAction::G76ToggleOnboardingSkip,
                if g76.veteran_skipped {
                    COLOR_AMBER
                } else {
                    COLOR_SAPPHIRE
                },
                COLOR_CARD,
            );
        });

    if let Some(msg) = &g76.status_message {
        spawn_label(parent, msg.clone(), 11.0, COLOR_TEAL);
    }

    parent
        .spawn((
            ColorChallengeTrackRow,
            Node {
                width: Val::Percent(100.0),
                min_width: Val::Px(0.0),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::NoWrap,
                align_items: AlignItems::Stretch,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(8.0),
                ..Default::default()
            },
        ))
        .with_children(|grid| {
            for c in &g76.onboarding_catalog.challenges {
                let accent = wubrg_card_accent(c.color);
                let c_done = c
                    .lessons
                    .iter()
                    .filter(|l| {
                        g76.onboarding_progress
                            .completed_lessons
                            .contains(&l.lesson_id)
                    })
                    .count();
                let next = c.lessons.iter().find(|l| {
                    !g76.onboarding_progress
                        .completed_lessons
                        .contains(&l.lesson_id)
                });
                grid.spawn((
                    ColorChallengeTrackCard(c.color),
                    Node {
                        flex_grow: 1.0,
                        flex_shrink: 1.0,
                        flex_basis: Val::Px(0.0),
                        min_width: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        border: UiRect::all(Val::Px(1.5)),
                        ..Default::default()
                    },
                    BackgroundColor(COLOR_CARD),
                    BorderColor::all(accent.border),
                ))
                .with_children(|card| {
                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        min_width: Val::Px(0.0),
                        flex_direction: FlexDirection::Column,
                        ..Default::default()
                    })
                    .with_children(|top| {
                        top.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                height: Val::Px(4.0),
                                ..Default::default()
                            },
                            BackgroundColor(accent.stripe),
                        ));
                        top.spawn((
                            Node {
                                width: Val::Percent(100.0),
                                min_width: Val::Px(0.0),
                                flex_direction: FlexDirection::Column,
                                padding: UiRect::axes(Val::Px(8.0), Val::Px(6.0)),
                                row_gap: Val::Px(2.0),
                                border: UiRect::bottom(Val::Px(1.0)),
                                ..Default::default()
                            },
                            BackgroundColor(accent.header_bg),
                            BorderColor::all(accent.border),
                        ))
                        .with_children(|ch_hdr| {
                            spawn_label(
                                ch_hdr,
                                format!("[{}] {}", c.color.code(), c.mentor.name),
                                12.5,
                                accent.header_text,
                            );
                            spawn_label(ch_hdr, c.title.clone(), 10.5, COLOR_TEXT);
                        });
                    });

                    card.spawn(Node {
                        width: Val::Percent(100.0),
                        min_width: Val::Px(0.0),
                        flex_grow: 1.0,
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::SpaceBetween,
                        padding: UiRect::all(Val::Px(8.0)),
                        row_gap: Val::Px(8.0),
                        ..Default::default()
                    })
                    .with_children(|body| {
                        spawn_label(
                            body,
                            format!(
                                "Lessons: {c_done}/{} | Deck: {}",
                                c.lessons.len(),
                                c.starter_deck_id
                            ),
                            10.5,
                            COLOR_TEXT_MUTED,
                        );
                        if let Some(lesson) = next {
                            spawn_color_challenge_action_button(
                                body,
                                c.color,
                                format!("Complete: {}", lesson.title),
                                ArenaButtonAction::G76CompleteOnboardingLesson(
                                    lesson.lesson_id.clone(),
                                ),
                                accent.button_border,
                                COLOR_PANEL_ALT,
                            );
                        } else {
                            body.spawn(Node {
                                width: Val::Percent(100.0),
                                min_height: Val::Px(COLOR_CHALLENGE_BUTTON_MIN_HEIGHT_PX),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                ..Default::default()
                            })
                            .with_children(|done| {
                                spawn_label(done, "Track Complete", 10.5, accent.header_text);
                            });
                        }
                    });
                });
            }
        });
}
