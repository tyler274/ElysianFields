//! Bevy `0.20.1` bridge wiring live Deckbuilder analytics (`DeckAnalyticsPreview`),
//! Lobby Admin Rule-0 instant diffs (`Rule0InstantDiffPreview`), and Tabletop/Deckbuilder
//! card hover explainers (pure-ASCII fit summaries + bounded mechanics stacks, and
//! `ef_arena_table_ux::CardHoverExplainerTooltip` under `feature = "native-window"`)
//! into `ArenaBevyGuiPlugin`.

use bevy::app::{App, Plugin, Update};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Res, ResMut};
use ef_arena_deckbuilder_ui::DeckbuilderState;
use ef_arena_gui_state::ArenaScreen;
use ef_arena_ux::{
    MAX_EXPLAINER_CARDS, MAX_EXPLAINER_DEPTH, MechanicExplainerCard, build_explainer_stack_bounded,
    extract_mechanics_from_text,
};
use ef_card_renderer_core::{HoverCardFitSummary, build_hover_card_fit_summary};
use ef_format_ruleset_engine::{
    Rule0InstantDiffPreview, StarterFloorDecision, diff_effective_rulesets,
};
use ef_mtg_deckbuilder::{DeckAnalyticsPreview, DeckList, compute_deck_analytics_preview};
use serde::{Deserialize, Serialize};

use crate::plugin::ArenaGuiSessionResource;
use crate::ruleset_bridge::apply_config_to_effective_ruleset_with_visibility;

/// Ordered system sets executed by [`G143AnalyticsHoverBridgePlugin`] during `Update`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum G143AnalyticsHoverSystems {
    /// Refreshes `DeckAnalyticsPreview` (mana curve + WUBRG pips) from active deckbuilder state.
    SyncDeckAnalytics,
    /// Refreshes `Rule0InstantDiffPreview` comparing active ruleset against `rule0_draft`.
    SyncRule0Diff,
    /// Refreshes live card hover explainer tooltip/summary from `gui.inspected_card()`.
    SyncCardHoverExplainer,
}

/// Unconditional pure-Rust hover explanation summary suitable for headless,
/// WASM, and native HUD panels without adding optional feature dependencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuiCardHoverSummary {
    /// Pure-ASCII card title.
    pub title_ascii: String,
    /// Pure-ASCII type line.
    pub type_line_ascii: String,
    /// Pure-ASCII card fit summary (pip badges with colorblind shapes + folded reminders).
    pub fit_summary: HoverCardFitSummary,
    /// Bounded, duplicate-free keyword and mechanic explainer chain.
    pub keyword_chain: Vec<MechanicExplainerCard>,
    /// `true` when the explainer chain hit depth/card caps.
    pub chain_truncated_to_caps: bool,
    /// Deterministic 64-bit snapshot digest.
    pub digest_u64: u64,
}

/// Consolidated Bevy ECS resource carrying live Deckbuilder analytics,
/// Lobby Rule-0 instant diffs, and Tabletop/Deckbuilder hover explainers.
#[derive(Resource, Debug, Clone)]
pub struct G143AnalyticsHoverState {
    /// Latest live `DeckAnalyticsPreview` for the active deckbuilder list.
    pub deck_analytics: Option<DeckAnalyticsPreview>,
    /// Compact pure-ASCII mana-curve summary (`0:.. 1:.. ... 7+:..`).
    pub mana_curve_summary: String,
    /// Compact pure-ASCII WUBRG pip summary (`W:.. U:.. B:.. R:.. G:.. | C:.. M:.. L:..`).
    pub pips_badge_summary: String,
    /// Latest `Rule0InstantDiffPreview` comparing `active_ruleset` vs `rule0_draft`.
    pub rule0_diff: Option<Rule0InstantDiffPreview>,
    /// Single-line pure-ASCII Rule-0 diff summary for Lobby Admin badges.
    pub rule0_summary_line: String,
    /// `true` when the proposed Rule-0 draft keeps starter decks legal.
    pub starter_floor_safe: bool,
    /// Latest active card hover explainer summary on `LiveTabletop` / `Deckbuilder`.
    pub active_hover: Option<GuiCardHoverSummary>,
    /// Direct `ef_arena_table_ux::CardHoverExplainerTooltip` when `native-window` is enabled.
    #[cfg(feature = "native-window")]
    pub table_ux_tooltip: Option<ef_arena_table_ux::CardHoverExplainerTooltip>,
    /// Most recently observed active screen.
    pub last_screen: ArenaScreen,
    /// Total completed sync ticks.
    pub observed_ticks: u64,
    /// Deterministic 64-bit snapshot digest across analytics, diff, and hover state.
    pub snapshot_digest: u64,
    last_deck_fingerprint: u64,
    last_rule0_fingerprint: u64,
    last_hover_key: Option<(ArenaScreen, u64, String, String)>,
}

impl Default for G143AnalyticsHoverState {
    fn default() -> Self {
        Self {
            deck_analytics: None,
            mana_curve_summary: String::new(),
            pips_badge_summary: String::new(),
            rule0_diff: None,
            rule0_summary_line: "No changes".to_owned(),
            starter_floor_safe: true,
            active_hover: None,
            #[cfg(feature = "native-window")]
            table_ux_tooltip: None,
            last_screen: ArenaScreen::MainMenu,
            observed_ticks: 0,
            snapshot_digest: 0,
            last_deck_fingerprint: 0,
            last_rule0_fingerprint: 0,
            last_hover_key: None,
        }
    }
}

fn mix_u64(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc ^= u64::from(b);
        acc = acc.wrapping_mul(0x0100_0000_01b3);
    }
    acc
}

fn scrub_ascii(raw: &str) -> String {
    raw.chars()
        .filter_map(|ch| {
            if ch.is_ascii() && !ch.is_ascii_control() {
                Some(ch)
            } else if ch.is_whitespace() {
                Some(' ')
            } else {
                None
            }
        })
        .collect()
}

/// Converts [`DeckbuilderState`] commander, partner, mainboard, and sideboard
/// entries into an [`ef_mtg_deckbuilder::DeckList`].
#[must_use]
pub fn deckbuilder_state_to_deck_list(state: &DeckbuilderState) -> DeckList {
    let mut deck = DeckList::new();
    deck.name = (!state.deck_name.trim().is_empty()).then(|| state.deck_name.clone());
    if let Some(cmdr) = &state.commander {
        deck.commander.push(cmdr.clone());
    }
    if let Some(partner) = &state.partner_commander {
        deck.commander.push(partner.clone());
    }
    deck.deck = state.mainboard.clone();
    deck.sideboard = state.sideboard.clone();
    deck
}

/// Formats an 8-bucket mana curve into a compact pure-ASCII HUD strip.
#[must_use]
pub fn format_mana_curve_summary(preview: &DeckAnalyticsPreview) -> String {
    const LABELS: [&str; 8] = ["0", "1", "2", "3", "4", "5", "6", "7+"];
    let mut parts = Vec::with_capacity(8);
    for (idx, bucket) in preview.curve_buckets.iter().enumerate() {
        parts.push(format!("{}:{}", LABELS[idx], bucket.count));
    }
    parts.join(" ")
}

/// Formats WUBRG pip counts and colorless/multicolor/land density into pure ASCII.
#[must_use]
pub fn format_pips_badge_summary(preview: &DeckAnalyticsPreview) -> String {
    let p = &preview.pips_summary;
    format!(
        "W:{} U:{} B:{} R:{} G:{} | C:{} M:{} L:{}",
        p.white_pips,
        p.blue_pips,
        p.black_pips,
        p.red_pips,
        p.green_pips,
        p.colorless_nonland_cards,
        p.multicolor_nonland_cards,
        p.land_cards
    )
}

/// Builds a pure-ASCII [`GuiCardHoverSummary`] reusing `ef-card-renderer-core`
/// hover layout fitting and `ef-arena-ux` bounded mechanics explainer stacks.
#[must_use]
pub fn build_gui_card_hover_summary(
    title: &str,
    mana_cost: &str,
    type_line: &str,
    oracle_text: &str,
    fold_reminders: bool,
) -> Option<GuiCardHoverSummary> {
    let fit_summary =
        build_hover_card_fit_summary(title, mana_cost, oracle_text, fold_reminders).ok()?;
    let title_ascii = fit_summary.title_ascii.clone();
    let type_line_ascii = scrub_ascii(type_line.trim());

    let mechanics = extract_mechanics_from_text(&[], &[], oracle_text, type_line);
    let raw_chain =
        build_explainer_stack_bounded(&mechanics, MAX_EXPLAINER_DEPTH, MAX_EXPLAINER_CARDS);
    let chain_truncated_to_caps = raw_chain.len() >= MAX_EXPLAINER_CARDS;

    let mut digest = 0xcbf2_9ce4_8422_2325_u64;
    digest = mix_u64(digest, title_ascii.as_bytes());
    digest = mix_u64(digest, type_line_ascii.as_bytes());
    digest = mix_u64(digest, &fit_summary.digest_u64.to_le_bytes());
    digest = mix_u64(digest, &(raw_chain.len() as u64).to_le_bytes());

    Some(GuiCardHoverSummary {
        title_ascii,
        type_line_ascii,
        fit_summary,
        keyword_chain: raw_chain,
        chain_truncated_to_caps,
        digest_u64: digest,
    })
}

fn deck_fingerprint(state: &DeckbuilderState) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    h = mix_u64(h, state.deck_name.as_bytes());
    if let Some(c) = &state.commander {
        h = mix_u64(h, c.name.as_bytes());
        h = mix_u64(h, &c.quantity.to_le_bytes());
    }
    if let Some(p) = &state.partner_commander {
        h = mix_u64(h, p.name.as_bytes());
        h = mix_u64(h, &p.quantity.to_le_bytes());
    }
    for entry in &state.mainboard {
        h = mix_u64(h, entry.name.as_bytes());
        h = mix_u64(h, &entry.quantity.to_le_bytes());
    }
    for entry in &state.sideboard {
        h = mix_u64(h, entry.name.as_bytes());
        h = mix_u64(h, &entry.quantity.to_le_bytes());
    }
    h = mix_u64(h, &(state.catalog.cards().len() as u64).to_le_bytes());
    h
}

fn rule0_fingerprint(session: &ArenaGuiSessionResource) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    h = mix_u64(
        h,
        &session.active_ruleset.effective_ruleset_hash.to_le_bytes(),
    );
    let d = &session.rule0_draft;
    h = mix_u64(h, d.format_id.as_bytes());
    h = mix_u64(h, &[u8::from(d.disable_banlist)]);
    h = mix_u64(h, &d.starting_life.to_le_bytes());
    h = mix_u64(h, &d.min_deck_size.to_le_bytes());
    h = mix_u64(
        h,
        &[u8::from(
            session.rule0_draft_decklist_visibility
                == ef_format_ruleset_engine::DecklistVisibility::Open,
        )],
    );
    for c in &d.house_banned_cards {
        h = mix_u64(h, b"B");
        h = mix_u64(h, c.as_bytes());
    }
    for c in &d.unbanned_cards {
        h = mix_u64(h, b"U");
        h = mix_u64(h, c.as_bytes());
    }
    for c in &d.house_restricted_cards {
        h = mix_u64(h, b"R");
        h = mix_u64(h, c.as_bytes());
    }
    h
}

impl G143AnalyticsHoverState {
    fn recompute_digest(&mut self) {
        let mut h = 0xcbf2_9ce4_8422_2325_u64;
        h = mix_u64(h, self.mana_curve_summary.as_bytes());
        h = mix_u64(h, self.pips_badge_summary.as_bytes());
        h = mix_u64(h, self.rule0_summary_line.as_bytes());
        h = mix_u64(h, &[u8::from(self.starter_floor_safe)]);
        if let Some(ref diff) = self.rule0_diff {
            h = mix_u64(h, &diff.proposed_ruleset_hash.to_le_bytes());
        }
        if let Some(ref hover) = self.active_hover {
            h = mix_u64(h, &hover.digest_u64.to_le_bytes());
        }
        self.snapshot_digest = h;
    }
}

/// Syncs live Deckbuilder `DeckAnalyticsPreview` (mana curve + WUBRG pips).
pub fn sync_g143_deck_analytics_system(
    session: Option<Res<ArenaGuiSessionResource>>,
    mut state: ResMut<G143AnalyticsHoverState>,
) {
    let Some(session) = session else {
        return;
    };
    let fp = deck_fingerprint(&session.deckbuilder);
    if state.deck_analytics.is_some() && state.last_deck_fingerprint == fp {
        return;
    }
    let deck = deckbuilder_state_to_deck_list(&session.deckbuilder);
    let preview = compute_deck_analytics_preview(&deck, &session.deckbuilder.catalog);
    state.mana_curve_summary = format_mana_curve_summary(&preview);
    state.pips_badge_summary = format_pips_badge_summary(&preview);
    state.deck_analytics = Some(preview);
    state.last_deck_fingerprint = fp;
    state.recompute_digest();
}

/// Syncs live Lobby Admin `Rule0InstantDiffPreview` comparing `active_ruleset` vs `rule0_draft`.
pub fn sync_g143_rule0_diff_system(
    session: Option<Res<ArenaGuiSessionResource>>,
    mut state: ResMut<G143AnalyticsHoverState>,
) {
    let Some(session) = session else {
        return;
    };
    let fp = rule0_fingerprint(&session);
    if state.rule0_diff.is_some() && state.last_rule0_fingerprint == fp {
        return;
    }
    if let Ok(proposed) = apply_config_to_effective_ruleset_with_visibility(
        0,
        0,
        &session.rule0_draft,
        session.rule0_draft_decklist_visibility,
    ) {
        let preview = diff_effective_rulesets(&session.active_ruleset, &proposed, &[], false);
        state.starter_floor_safe = matches!(
            preview.starter_floor_decision,
            StarterFloorDecision::LegalBaseFormat | StarterFloorDecision::LegalStarterFloor
        );
        state.rule0_summary_line = scrub_ascii(&preview.summary_line);
        state.rule0_diff = Some(preview);
    } else {
        state.rule0_diff = None;
        state.starter_floor_safe = false;
        state.rule0_summary_line = "Invalid Rule-0 draft".to_owned();
    }
    state.last_rule0_fingerprint = fp;
    state.recompute_digest();
}

/// Syncs active Tabletop/Deckbuilder card hover explainer summary (and full
/// `ef_arena_table_ux::CardHoverExplainerTooltip` when `feature = "native-window"`).
pub fn sync_g143_card_hover_explainer_system(
    session: Option<Res<ArenaGuiSessionResource>>,
    mut state: ResMut<G143AnalyticsHoverState>,
) {
    let Some(session) = session else {
        return;
    };
    let screen = session.gui.screen;
    state.last_screen = screen;
    state.observed_ticks = state.observed_ticks.saturating_add(1);

    let inspected = matches!(screen, ArenaScreen::LiveTabletop | ArenaScreen::Deckbuilder)
        .then(|| session.gui.inspected_card())
        .flatten();

    if let Some(card) = inspected {
        let key = (
            screen,
            card.object_id,
            card.name.clone(),
            card.oracle_text.clone(),
        );
        if state.last_hover_key.as_ref() == Some(&key) && state.active_hover.is_some() {
            return;
        }
        state.active_hover = build_gui_card_hover_summary(
            &card.name,
            &card.mana_cost,
            &card.type_line,
            &card.oracle_text,
            true,
        );
        #[cfg(feature = "native-window")]
        {
            let input = ef_arena_table_ux::CardHoverExplainerInput {
                title: card.name.clone(),
                mana_cost: card.mana_cost.clone(),
                type_line: card.type_line.clone(),
                oracle_text: card.oracle_text.clone(),
                fold_reminders: true,
                ..Default::default()
            };
            state.table_ux_tooltip = Some(ef_arena_table_ux::build_card_hover_explainer(&input));
        }
        state.last_hover_key = Some(key);
        state.recompute_digest();
    } else if state.last_hover_key.take().is_some() || state.active_hover.is_some() {
        state.active_hover = None;
        #[cfg(feature = "native-window")]
        {
            state.table_ux_tooltip = None;
        }
        state.recompute_digest();
    }
}

/// Headless-safe Bevy plugin wiring live Deckbuilder analytics, Rule-0 instant diffs,
/// and Tabletop/Deckbuilder card hover explainers into `ArenaBevyGuiPlugin`.
#[derive(Debug, Default, Clone, Copy)]
pub struct G143AnalyticsHoverBridgePlugin;

impl Plugin for G143AnalyticsHoverBridgePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<G143AnalyticsHoverState>()
            .configure_sets(
                Update,
                (
                    G143AnalyticsHoverSystems::SyncDeckAnalytics,
                    G143AnalyticsHoverSystems::SyncRule0Diff,
                    G143AnalyticsHoverSystems::SyncCardHoverExplainer,
                )
                    .chain(),
            )
            .add_systems(
                Update,
                (
                    sync_g143_deck_analytics_system
                        .in_set(G143AnalyticsHoverSystems::SyncDeckAnalytics),
                    sync_g143_rule0_diff_system.in_set(G143AnalyticsHoverSystems::SyncRule0Diff),
                    sync_g143_card_hover_explainer_system
                        .in_set(G143AnalyticsHoverSystems::SyncCardHoverExplainer),
                ),
            );
    }
}
