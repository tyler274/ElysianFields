//! G73 mounted MTG Arena features for the browser WASM client:
//! 1. Smart Auto-Pass When No Legal Moves + Full Control (`ef-stack-trigger-ux`)
//! 2. LIFO Stack Tower Overlay with `Resolves Next` & CR 603.3b trigger ordering (`ef-stack-trigger-ux`)
//! 3. Scryfall-Syntax Card Search & Live Facets (`ef-card-search-filter`)
//! 4. Deck Vault, Bracket 1-5 Badge & London Mulligan Goldfish Drawer (`ef-deck-collection-manager`)
//! 5. Procedural SVG Sleeves & Planetary Playmat Theme Switcher (`ef-cosmetics-playmats`)
//! 6. Seat-Redacted Zone Browser Modal (`ef-arena-board-presets`)

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use ef_arena_board_presets::{
    BrowsableZone, CardColor, ExileSubFilter, ZoneBrowserState, ZoneCardEntry, ZoneFilter,
    ZoneSortOrder,
};
use ef_card_search_filter::{SearchCard, SortOrder, sample_catalog, search_cards};
use ef_commander_live_session::{
    CardView, ClientCommand, CommanderLiveSession, RedactedTableSnapshot, SessionPhase,
};
use ef_cosmetics_playmats::{
    CosmeticsCatalog, DEFAULT_PLAYMAT_ID, DEFAULT_SLEEVE_ID, PlaymatPaletteTokens,
    render_sleeve_svg,
};
use ef_deck_collection_manager::{
    CardRole, Color as VaultColor, DeckCard, MulliganPolicy, VaultDeck, estimate_bracket,
    goldfish_opening_hand, simulate_mulligans,
};
use ef_mtg_rules::{BeginningStep, CombatStep, EndingStep, Phase, PlayerId};
use ef_mulligan_keep_coach::{
    CardRole as CoachCardRole, ColorMask as CoachColorMask, FormatKind as CoachFormatKind,
    HandCard as CoachHandCard, HandContext as CoachHandContext, ManaColor as CoachManaColor,
    ManaPips as CoachManaPips, MulliganKeepCoach, SeatRole as CoachSeatRole,
};
use ef_stack_trigger_ux::{
    LegalMovesSummary, PhaseId, PriorityHoldMode, PriorityPreferences, SeatId,
    should_auto_pass_priority,
};
use ef_turn_phase_cinema_ux::{PhaseRailState, PhaseRailStep};
use serde::{Deserialize, Serialize};

/// Hard cap on consecutive automatic Seat 0 priority passes in one command dispatch.
pub const MAX_SMART_AUTO_PASSES: usize = 64;

/// Default number of simulated London mulligan iterations for Goldfish curve stats.
pub const DEFAULT_GOLDFISH_ITERATIONS: u32 = 200;

/// Toolbar & priority state projection for Smart Auto-Pass and Full Control.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PriorityControlsView {
    /// When `true` (default), Seat 0 automatically passes priority with zero meaningful moves.
    pub auto_pass_no_moves: bool,
    /// When `true`, `HoldFullControl` overrides smart auto-pass at every window.
    pub full_control: bool,
    /// Human-readable hold mode label (`"Normal"`, `"HoldFullControl"`, etc.).
    pub hold_mode: String,
    /// Total automatic passes performed during the most recent action/advance.
    pub last_auto_passed_count: u32,
    /// Concise status line for the latest auto-pass event (if any).
    #[serde(default)]
    pub last_auto_pass_reason: Option<String>,
    /// Seat 0's current non-mana legal move summary (empty when no match is active).
    pub seat0_legal_moves: LegalMovesSummary,
    /// Whether the active step currently has a manual stop pin for the active player.
    pub current_step_pinned: bool,
}

/// One rendered item in the bottom-to-top LIFO Stack Tower overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackTowerItemView {
    /// Stack entry object ID.
    pub stack_id: u64,
    /// 1-based bottom-to-top position (`1` = bottom, `total_items` = top / resolves next).
    pub position: usize,
    /// Display name of the spell or ability.
    pub name: String,
    /// Controlling seat ID.
    pub controller_seat: u8,
    /// `"Spell"` or `"Ability"`.
    pub kind: String,
    /// True only for the top-most LIFO item that resolves next.
    pub resolves_next: bool,
    /// True when multiple triggered/ability items share a controller (CR 603.3b ordering).
    pub cr_603_3b_grouped: bool,
    /// Short effect summary label.
    pub summary: String,
    /// Number of chosen targets on this stack item.
    pub target_count: usize,
}

/// Complete bottom-to-top LIFO Stack Tower overlay projection.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct StackTowerView {
    /// Items ordered bottom-to-top (last element resolves next).
    pub items_bottom_to_top: Vec<StackTowerItemView>,
    /// Total items currently on the stack.
    pub total_items: usize,
    /// Count of non-spell ability items currently on the stack.
    pub ability_count: usize,
    /// True when CR 603.3b simultaneous trigger-order guidance is relevant.
    pub cr_603_3b_active: bool,
    /// Optional concise CR 603.3b indicator text.
    #[serde(default)]
    pub cr_603_3b_note: Option<String>,
}

/// One matched card entry returned by Scryfall-syntax search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSearchHitView {
    pub card_id: String,
    pub name: String,
    pub mana_cost: String,
    pub mana_value: u32,
    pub type_line: String,
    pub colors: String,
    pub rarity: String,
    pub set_code: String,
    pub is_commander: bool,
}

/// Clickable live facet pill computed by `ef-card-search-filter`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FacetPillView {
    pub label: String,
    pub count: usize,
    pub query_snippet: String,
}

/// Live Scryfall-syntax card search view for the Browser Deckbuilder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSearchView {
    pub query: String,
    pub total_scanned: usize,
    pub match_count: usize,
    pub matches: Vec<CardSearchHitView>,
    pub facet_pills: Vec<FacetPillView>,
    #[serde(default)]
    pub error: Option<String>,
}

/// Summary descriptor for one Vault deck option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultDeckOptionView {
    pub id: String,
    pub name: String,
    pub commander_name: String,
    pub bracket: u8,
    pub bracket_label: String,
    pub card_count: u32,
    pub land_count: u32,
}

/// Single London mulligan bottom-card choice emitted by `ef-mulligan-keep-coach`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganCoachBottomChoiceView {
    pub card_id: u32,
    pub card_name: String,
    pub mana_value: u8,
    pub is_land: bool,
    pub rationale: String,
}

/// Live deterministic opening-hand coaching verdict emitted by `ef-mulligan-keep-coach`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MulliganCoachView {
    pub verdict_badge: String,
    pub score_bps: u32,
    pub land_count: usize,
    pub color_screw: bool,
    pub free_mulligan_available: bool,
    pub expected_bottom_count: u8,
    pub coaching_tip: String,
    #[serde(default)]
    pub bottom_summary: Option<String>,
    #[serde(default)]
    pub bottom_choices: Vec<MulliganCoachBottomChoiceView>,
}

/// Simulated London Mulligan opening hand snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldfishHandView {
    pub opening_drawn: Vec<String>,
    pub kept_hand: Vec<String>,
    pub bottomed: Vec<String>,
    pub mulligans_taken: u8,
    pub land_count: u8,
    pub color_screw: bool,
    pub playable_turns: [bool; 4],
    #[serde(default)]
    pub coach: Option<MulliganCoachView>,
}

/// Aggregate basis-point curve statistics for the selected Vault deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoldfishStatsView {
    pub seed: u64,
    pub iterations: u32,
    pub avg_mulligans_x100: u32,
    pub keep_at_7_bps: u32,
    pub avg_lands_x100: u32,
    pub land_screw_bps: u32,
    pub land_flood_bps: u32,
    pub color_screw_bps: u32,
    pub t1_play_bps: u32,
    pub t2_play_bps: u32,
    pub t3_play_bps: u32,
    pub t4_play_bps: u32,
}

/// Complete Deck Vault, Bracket 1-5 Badge & London Mulligan Goldfish projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckVaultView {
    pub decks: Vec<VaultDeckOptionView>,
    pub selected_deck_id: String,
    pub bracket: u8,
    pub bracket_label: String,
    pub bracket_description: String,
    pub bracket_score: u32,
    pub bracket_reasons: Vec<String>,
    pub goldfish_seed: u64,
    pub goldfish_mulligans: u8,
    pub goldfish_kept: bool,
    #[serde(default)]
    pub goldfish_hand: Option<GoldfishHandView>,
    #[serde(default)]
    pub goldfish_stats: Option<GoldfishStatsView>,
}

/// Selectable procedural SVG card sleeve option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SleeveOptionView {
    pub id: String,
    pub name: String,
    pub rarity: String,
    pub commercial_safe: bool,
}

/// Selectable planetary playmat theme option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaymatOptionView {
    pub id: String,
    pub name: String,
    pub world_label: String,
    pub palette: PlaymatPaletteTokens,
}

/// Active cosmetics loadout projection (12 SVG sleeves + 7 planetary playmats).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticsView {
    pub sleeves: Vec<SleeveOptionView>,
    pub playmats: Vec<PlaymatOptionView>,
    pub selected_sleeve_id: String,
    pub selected_sleeve_name: String,
    pub selected_sleeve_svg: String,
    pub selected_playmat_id: String,
    pub selected_playmat_name: String,
    pub selected_playmat_world: String,
    pub active_palette: PlaymatPaletteTokens,
}

/// Zone counts displayed as pills inside the Zone Browser modal.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ZoneCountsView {
    pub graveyard: usize,
    pub exile: usize,
    pub exile_face_up: usize,
    pub exile_face_down: usize,
    pub command_zone: usize,
}

/// One seat-redacted card entry inside the Zone Browser modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneBrowserCardView {
    pub card_id: String,
    pub name: String,
    pub owner_seat: u8,
    pub zone: String,
    pub is_redacted: bool,
    pub mana_value: u32,
    pub card_type: String,
    pub command_tax_casts: u32,
}

/// Seat-redacted Graveyard / Exile / Command Zone browser modal projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneBrowserModalView {
    pub is_open: bool,
    pub active_zone: String,
    #[serde(default)]
    pub seat_filter: Option<u8>,
    pub exile_sub_filter: String,
    pub search_query: String,
    pub counts: ZoneCountsView,
    pub cards: Vec<ZoneBrowserCardView>,
}

/// Maps an engine [`Phase`] to the corresponding `ef-turn-phase-cinema-ux` rail step.
#[must_use]
pub const fn phase_to_rail_step(phase: Phase) -> PhaseRailStep {
    match phase {
        Phase::Beginning(BeginningStep::Untap) => PhaseRailStep::Untap,
        Phase::Beginning(BeginningStep::Upkeep) => PhaseRailStep::Upkeep,
        Phase::Beginning(BeginningStep::Draw) => PhaseRailStep::Draw,
        Phase::PrecombatMain => PhaseRailStep::Main1,
        Phase::Combat(CombatStep::BeginningOfCombat) => PhaseRailStep::BeginCombat,
        Phase::Combat(CombatStep::DeclareAttackers) => PhaseRailStep::DeclareAttackers,
        Phase::Combat(CombatStep::DeclareBlockers) => PhaseRailStep::DeclareBlockers,
        Phase::Combat(CombatStep::CombatDamage | CombatStep::EndOfCombat) => {
            PhaseRailStep::CombatDamage
        }
        Phase::PostcombatMain => PhaseRailStep::Main2,
        Phase::Ending(EndingStep::End) => PhaseRailStep::EndStep,
        Phase::Ending(EndingStep::Cleanup) => PhaseRailStep::Cleanup,
    }
}

/// Maps an engine [`Phase`] to `ef-stack-trigger-ux`'s [`PhaseId`].
#[must_use]
pub const fn phase_to_ux_phase_id(phase: Phase) -> PhaseId {
    match phase {
        Phase::Beginning(BeginningStep::Untap) => PhaseId::Untap,
        Phase::Beginning(BeginningStep::Upkeep) => PhaseId::Upkeep,
        Phase::Beginning(BeginningStep::Draw) => PhaseId::Draw,
        Phase::PrecombatMain => PhaseId::FirstMain,
        Phase::Combat(CombatStep::BeginningOfCombat) => PhaseId::BeginCombat,
        Phase::Combat(CombatStep::DeclareAttackers) => PhaseId::DeclareAttackers,
        Phase::Combat(CombatStep::DeclareBlockers) => PhaseId::DeclareBlockers,
        Phase::Combat(CombatStep::CombatDamage) => PhaseId::CombatDamage,
        Phase::Combat(CombatStep::EndOfCombat) => PhaseId::EndCombat,
        Phase::PostcombatMain => PhaseId::SecondMain,
        Phase::Ending(EndingStep::End) => PhaseId::EndStep,
        Phase::Ending(EndingStep::Cleanup) => PhaseId::Cleanup,
    }
}

/// Returns `true` when the viewer has pinned a manual stop on the current turn step.
#[must_use]
pub fn is_current_step_pinned(
    phase_rail: &PhaseRailState,
    viewer_seat: u8,
    _active_seat: u8,
    phase: Phase,
) -> bool {
    let step = phase_to_rail_step(phase);
    phase_rail.is_stop_pinned(viewer_seat, step)
}

/// Computes `ef-stack-trigger-ux`'s [`LegalMovesSummary`] for `seat` from a redacted snapshot.
///
/// Pure mana abilities (`TapForMana`) are intentionally excluded so tapping lands alone never
/// holds priority.
#[must_use]
pub fn compute_legal_moves_for_seat(
    snap: &RedactedTableSnapshot,
    seat: PlayerId,
) -> LegalMovesSummary {
    let mut summary = LegalMovesSummary::default();
    if snap.session_phase == SessionPhase::Mulligan {
        if snap
            .seats
            .iter()
            .any(|s| s.player == seat && !s.has_kept_hand)
        {
            summary.pending_choice = true;
        }
        return summary;
    }
    if matches!(snap.session_phase, SessionPhase::GameOver { .. }) {
        return summary;
    }

    if snap.combat.awaiting_blockers_from.contains(&seat) {
        summary.pending_choice = true;
    }

    for action in &snap.legal_actions {
        match &action.command {
            ClientCommand::PlayLand { .. } => {
                summary.playable_lands = summary.playable_lands.saturating_add(1);
            }
            ClientCommand::CastSpell { .. }
            | ClientCommand::CastCommander { .. }
            | ClientCommand::AutoTapAndCast { .. } => {
                summary.castable_spells = summary.castable_spells.saturating_add(1);
            }
            ClientCommand::ActivateAbility { .. } => {
                summary.non_mana_abilities = summary.non_mana_abilities.saturating_add(1);
            }
            ClientCommand::DeclareAttackers { declarations } => {
                summary.legal_attackers = summary
                    .legal_attackers
                    .saturating_add(declarations.len().max(1));
            }
            ClientCommand::DeclareBlockers { declarations } => {
                summary.legal_blockers = summary
                    .legal_blockers
                    .saturating_add(declarations.len().max(1));
            }
            ClientCommand::KeepHand { .. } | ClientCommand::Mulligan => {
                summary.pending_choice = true;
            }
            ClientCommand::TapForMana { .. }
            | ClientCommand::PassPriority
            | ClientCommand::Concede
            | ClientCommand::ChatEmote { .. }
            | ClientCommand::UpdateLobbyRuleset { .. }
            | ClientCommand::SubmitCustomDeck { .. } => {}
        }
    }

    summary
}

/// Runs the bounded Smart Auto-Pass loop for Seat 0 using `ef-stack-trigger-ux::should_auto_pass_priority`.
///
/// Stops cleanly on:
/// - `auto_pass_when_no_legal_moves == false`
/// - Full Control (`HoldFullControl` / `FullControlThisPhase`)
/// - Pinned manual stop on the current step
/// - Any pending choice or non-mana legal move for Seat 0
/// - Any opponent with priority (bots advance through `run_bots_until_human_or_end` only while
///   they are active; Seat 0 never passes on another seat's behalf)
/// - `MAX_SMART_AUTO_PASSES` (64) cap reached or match over.
///
/// Returns `(auto_passed_count, bot_steps_executed, toast_reason)`.
pub fn run_smart_auto_pass_loop(
    session: &mut CommanderLiveSession,
    prefs: &PriorityPreferences,
    phase_rail: &PhaseRailState,
    max_auto_passes: usize,
) -> (usize, usize, Option<String>) {
    let cap = max_auto_passes.min(MAX_SMART_AUTO_PASSES);
    if !prefs.auto_pass_when_no_legal_moves() || cap == 0 {
        return (0, 0, None);
    }

    let human = PlayerId(0);
    let mut auto_passed = 0usize;
    let mut bot_steps = 0usize;

    while auto_passed < cap && session.session_phase() == SessionPhase::ActiveGame {
        if session.priority_player() != Some(human) {
            break;
        }
        let Ok(snap) = session.snapshot_for(human) else {
            break;
        };
        let moves = compute_legal_moves_for_seat(&snap, human);
        let pinned = is_current_step_pinned(
            phase_rail,
            human.0 as u8,
            snap.active_player.0 as u8,
            snap.phase,
        );
        if !should_auto_pass_priority(SeatId(human.0 as u8), prefs, pinned, &moves) {
            break;
        }

        if session
            .submit_command(human, ClientCommand::PassPriority)
            .is_err()
        {
            break;
        }
        auto_passed = auto_passed.saturating_add(1);

        if session.session_phase() == SessionPhase::ActiveGame {
            match session.run_bots_until_human_or_end(60) {
                Ok(steps) => bot_steps = bot_steps.saturating_add(steps),
                Err(_) => break,
            }
        }
    }

    let reason = if auto_passed > 0 {
        Some(if auto_passed == 1 {
            "Auto-passed (no legal moves)".to_owned()
        } else {
            format!("Auto-passed {auto_passed}x (no legal moves)")
        })
    } else {
        None
    };

    (auto_passed, bot_steps, reason)
}

/// Builds the [`PriorityControlsView`] for `WasmSnapshot`.
#[must_use]
pub fn build_priority_controls_view(
    prefs: &PriorityPreferences,
    phase_rail: &PhaseRailState,
    tabletop_snap: Option<&RedactedTableSnapshot>,
    last_auto_passed_count: u32,
    last_auto_pass_reason: Option<&str>,
) -> PriorityControlsView {
    let full_control = matches!(
        prefs.mode(),
        PriorityHoldMode::HoldFullControl | PriorityHoldMode::FullControlThisPhase
    );
    let (seat0_legal_moves, current_step_pinned) = match tabletop_snap {
        Some(snap) => (
            compute_legal_moves_for_seat(snap, PlayerId(0)),
            is_current_step_pinned(phase_rail, 0, snap.active_player.0 as u8, snap.phase),
        ),
        None => (LegalMovesSummary::default(), false),
    };
    PriorityControlsView {
        auto_pass_no_moves: prefs.auto_pass_when_no_legal_moves(),
        full_control,
        hold_mode: format!("{:?}", prefs.mode()),
        last_auto_passed_count,
        last_auto_pass_reason: last_auto_pass_reason.map(str::to_owned),
        seat0_legal_moves,
        current_step_pinned,
    }
}

/// Builds a bottom-to-top LIFO [`StackTowerView`] from the active redacted snapshot.
#[must_use]
pub fn build_stack_tower_view(tabletop_snap: Option<&RedactedTableSnapshot>) -> StackTowerView {
    let Some(snap) = tabletop_snap else {
        return StackTowerView::default();
    };
    let top_to_bottom = &snap.stack_top_to_bottom;
    let total_items = top_to_bottom.len();
    if total_items == 0 {
        return StackTowerView::default();
    }

    let ability_count = top_to_bottom.iter().filter(|item| !item.is_spell).count();
    let mut ability_controllers = BTreeSet::new();
    let mut duplicate_controller_ability = false;
    for item in top_to_bottom.iter().filter(|item| !item.is_spell) {
        if !ability_controllers.insert(item.controller.0) {
            duplicate_controller_ability = true;
        }
    }
    let cr_603_3b_active = ability_count >= 2 && duplicate_controller_ability;
    let cr_603_3b_note = if cr_603_3b_active {
        Some(
            "CR 603.3b: simultaneous triggers ordered by controller (top resolves first)"
                .to_owned(),
        )
    } else if ability_count >= 2 {
        Some("CR 603.3b: APNAP trigger ordering active on stack".to_owned())
    } else {
        None
    };

    let mut items_bottom_to_top = Vec::with_capacity(total_items);
    for (idx, item) in top_to_bottom.iter().rev().enumerate() {
        let position = idx + 1;
        let resolves_next = position == total_items;
        items_bottom_to_top.push(StackTowerItemView {
            stack_id: item.stack_item_id.0,
            position,
            name: item.name.clone(),
            controller_seat: item.controller.0 as u8,
            kind: if item.is_spell {
                "Spell".to_owned()
            } else {
                "Ability".to_owned()
            },
            resolves_next,
            cr_603_3b_grouped: cr_603_3b_active && !item.is_spell,
            summary: item.effect_label.clone(),
            target_count: item.targets.len(),
        });
    }

    StackTowerView {
        items_bottom_to_top,
        total_items,
        ability_count,
        cr_603_3b_active,
        cr_603_3b_note,
    }
}

/// Returns the deterministic offline card catalog backing the Browser Deckbuilder search.
#[must_use]
pub fn default_search_catalog() -> Vec<SearchCard> {
    sample_catalog()
}

/// Evaluates a Scryfall-syntax query via `ef-card-search-filter` and returns a UI snapshot
/// with live facet pills and graceful syntax error reporting.
#[must_use]
pub fn run_card_search(catalog: &[SearchCard], query: &str) -> CardSearchView {
    match search_cards(catalog, query, SortOrder::Name) {
        Ok(result) => {
            let matches = result
                .matches
                .iter()
                .map(|c| CardSearchHitView {
                    card_id: c.card_id.clone(),
                    name: c.name.clone(),
                    mana_cost: c.mana_cost.clone(),
                    mana_value: c.mana_value,
                    type_line: c.type_line.clone(),
                    colors: c.colors.to_string(),
                    rarity: format!("{:?}", c.rarity),
                    set_code: c.set_code.clone(),
                    is_commander: c.is_commander(),
                })
                .collect();

            let f = &result.facets;
            let facet_pills = vec![
                FacetPillView {
                    label: "W".to_owned(),
                    count: f.by_color.white,
                    query_snippet: "c:w".to_owned(),
                },
                FacetPillView {
                    label: "U".to_owned(),
                    count: f.by_color.blue,
                    query_snippet: "c:u".to_owned(),
                },
                FacetPillView {
                    label: "B".to_owned(),
                    count: f.by_color.black,
                    query_snippet: "c:b".to_owned(),
                },
                FacetPillView {
                    label: "R".to_owned(),
                    count: f.by_color.red,
                    query_snippet: "c:r".to_owned(),
                },
                FacetPillView {
                    label: "G".to_owned(),
                    count: f.by_color.green,
                    query_snippet: "c:g".to_owned(),
                },
                FacetPillView {
                    label: "Commander".to_owned(),
                    count: result.matches.iter().filter(|c| c.is_commander()).count(),
                    query_snippet: "is:commander".to_owned(),
                },
                FacetPillView {
                    label: "Creature".to_owned(),
                    count: f.by_type.creature,
                    query_snippet: "t:creature".to_owned(),
                },
                FacetPillView {
                    label: "Instant".to_owned(),
                    count: f.by_type.instant,
                    query_snippet: "t:instant".to_owned(),
                },
                FacetPillView {
                    label: "Artifact".to_owned(),
                    count: f.by_type.artifact,
                    query_snippet: "t:artifact".to_owned(),
                },
            ];

            CardSearchView {
                query: query.to_owned(),
                total_scanned: result.total_scanned,
                match_count: result.matched_ids.len(),
                matches,
                facet_pills,
                error: None,
            }
        }
        Err(err) => CardSearchView {
            query: query.to_owned(),
            total_scanned: catalog.len(),
            match_count: 0,
            matches: Vec::new(),
            facet_pills: Vec::new(),
            error: Some(err.to_string()),
        },
    }
}

fn make_card(
    name: &str,
    qty: u32,
    mv: u8,
    colors: &[VaultColor],
    produced: &[VaultColor],
    roles: &[CardRole],
) -> DeckCard {
    let mut card = DeckCard::new(name, qty, mv);
    for &c in colors {
        let _ = card.colors.insert(c);
    }
    for &p in produced {
        let _ = card.produced_colors.insert(p);
    }
    for &r in roles {
        let _ = card.roles.insert(r);
    }
    card
}

/// Builds the built-in offline Vault deck catalog backing Bracket badges and Goldfish draws.
#[must_use]
pub fn default_vault_decks() -> Vec<VaultDeck> {
    let astral = VaultDeck {
        id: "astral_express".to_owned(),
        name: "Astral Express - Tempo".to_owned(),
        format: "commander".to_owned(),
        description: "Built-in starter vault deck.".to_owned(),
        commanders: vec![make_card(
            "Trailblazer, Galactic Pioneer",
            1,
            3,
            &[VaultColor::W, VaultColor::U],
            &[],
            &[CardRole::Creature],
        )],
        mainboard: vec![
            make_card(
                "Plains",
                16,
                0,
                &[],
                &[VaultColor::W],
                &[CardRole::Land, CardRole::BasicLand],
            ),
            make_card(
                "Island",
                16,
                0,
                &[],
                &[VaultColor::U],
                &[CardRole::Land, CardRole::BasicLand],
            ),
            make_card(
                "Command Tower",
                1,
                0,
                &[],
                &[VaultColor::W, VaultColor::U],
                &[CardRole::Land],
            ),
            make_card(
                "Hallowed Fountain",
                1,
                0,
                &[],
                &[VaultColor::W, VaultColor::U],
                &[CardRole::Land],
            ),
            make_card("Reliquary Tower", 1, 0, &[], &[], &[CardRole::Land]),
            make_card(
                "Sol Ring",
                1,
                1,
                &[],
                &[],
                &[CardRole::FastMana, CardRole::Ramp],
            ),
            make_card(
                "Arcane Signet",
                1,
                2,
                &[],
                &[VaultColor::W, VaultColor::U],
                &[CardRole::Ramp],
            ),
            make_card(
                "Azorius Signet",
                1,
                2,
                &[],
                &[VaultColor::W, VaultColor::U],
                &[CardRole::Ramp],
            ),
            make_card(
                "Swords to Plowshares",
                1,
                1,
                &[VaultColor::W],
                &[],
                &[CardRole::Removal],
            ),
            make_card(
                "Counterspell",
                1,
                2,
                &[VaultColor::U],
                &[],
                &[CardRole::Removal],
            ),
            make_card("Ponder", 1, 1, &[VaultColor::U], &[], &[CardRole::Draw]),
            make_card("Opt", 1, 1, &[VaultColor::U], &[], &[CardRole::Draw]),
            make_card("Thought Vessel", 1, 2, &[], &[], &[CardRole::Ramp]),
            make_card(
                "Ghostly Prison",
                1,
                3,
                &[VaultColor::W],
                &[],
                &[CardRole::Other],
            ),
            make_card(
                "Starlight Courier",
                18,
                2,
                &[VaultColor::W],
                &[],
                &[CardRole::Creature],
            ),
            make_card(
                "Express Navigator",
                18,
                3,
                &[VaultColor::U],
                &[],
                &[CardRole::Creature, CardRole::Draw],
            ),
            make_card(
                "Celestial Warden",
                19,
                4,
                &[VaultColor::W, VaultColor::U],
                &[],
                &[CardRole::Creature],
            ),
        ],
        sideboard: Vec::new(),
        tags: ["tempo", "azorius"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        favorite: true,
        revision: 1,
        updated_seq: 1,
    };

    let penacony = VaultDeck {
        id: "penacony_reverie".to_owned(),
        name: "Penacony Reverie - Dimir Control".to_owned(),
        format: "commander".to_owned(),
        description: "High-power optimized dimir list.".to_owned(),
        commanders: vec![make_card(
            "Acheron, Horizon Blade",
            1,
            4,
            &[VaultColor::U, VaultColor::B],
            &[],
            &[CardRole::Creature],
        )],
        mainboard: vec![
            make_card(
                "Island",
                15,
                0,
                &[],
                &[VaultColor::U],
                &[CardRole::Land, CardRole::BasicLand],
            ),
            make_card(
                "Swamp",
                15,
                0,
                &[],
                &[VaultColor::B],
                &[CardRole::Land, CardRole::BasicLand],
            ),
            make_card(
                "Watery Grave",
                1,
                0,
                &[],
                &[VaultColor::U, VaultColor::B],
                &[CardRole::Land],
            ),
            make_card(
                "Command Tower",
                1,
                0,
                &[],
                &[VaultColor::U, VaultColor::B],
                &[CardRole::Land],
            ),
            make_card(
                "Sol Ring",
                1,
                1,
                &[],
                &[],
                &[CardRole::FastMana, CardRole::Ramp],
            ),
            make_card(
                "Mana Crypt",
                1,
                0,
                &[],
                &[],
                &[CardRole::FastMana, CardRole::Ramp],
            ),
            make_card(
                "Arcane Signet",
                1,
                2,
                &[],
                &[VaultColor::U, VaultColor::B],
                &[CardRole::Ramp],
            ),
            make_card(
                "Demonic Tutor",
                1,
                2,
                &[VaultColor::B],
                &[],
                &[CardRole::Tutor, CardRole::GameChanger],
            ),
            make_card(
                "Vampiric Tutor",
                1,
                1,
                &[VaultColor::B],
                &[],
                &[CardRole::Tutor, CardRole::GameChanger],
            ),
            make_card(
                "Force of Will",
                1,
                5,
                &[VaultColor::U],
                &[],
                &[CardRole::FreeInteraction, CardRole::GameChanger],
            ),
            make_card(
                "Fierce Guardianship",
                1,
                3,
                &[VaultColor::U],
                &[],
                &[CardRole::FreeInteraction, CardRole::GameChanger],
            ),
            make_card(
                "Rhystic Study",
                1,
                3,
                &[VaultColor::U],
                &[],
                &[CardRole::Draw, CardRole::GameChanger],
            ),
            make_card(
                "Cyclonic Rift",
                1,
                2,
                &[VaultColor::U],
                &[],
                &[CardRole::Removal, CardRole::GameChanger],
            ),
            make_card(
                "Thassa's Oracle",
                1,
                2,
                &[VaultColor::U],
                &[],
                &[CardRole::ComboPiece, CardRole::GameChanger],
            ),
            make_card(
                "Dreamscape Spy",
                18,
                2,
                &[VaultColor::U],
                &[],
                &[CardRole::Creature],
            ),
            make_card(
                "Nocturne Duelist",
                19,
                3,
                &[VaultColor::B],
                &[],
                &[CardRole::Creature, CardRole::Removal],
            ),
            make_card(
                "Reverie Archivist",
                20,
                4,
                &[VaultColor::U, VaultColor::B],
                &[],
                &[CardRole::Draw],
            ),
        ],
        sideboard: Vec::new(),
        tags: ["control", "dimir"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        favorite: false,
        revision: 1,
        updated_seq: 1,
    };

    let belobog = VaultDeck {
        id: "belobog_citadel".to_owned(),
        name: "Belobog Citadel - Boros Fortress".to_owned(),
        format: "commander".to_owned(),
        description: "Casual theme-forward fortress list.".to_owned(),
        commanders: vec![make_card(
            "Gepard, Silvermane Shield",
            1,
            4,
            &[VaultColor::W, VaultColor::R],
            &[],
            &[CardRole::Creature],
        )],
        mainboard: vec![
            make_card(
                "Plains",
                18,
                0,
                &[],
                &[VaultColor::W],
                &[CardRole::Land, CardRole::BasicLand],
            ),
            make_card(
                "Mountain",
                17,
                0,
                &[],
                &[VaultColor::R],
                &[CardRole::Land, CardRole::BasicLand],
            ),
            make_card(
                "Command Tower",
                1,
                0,
                &[],
                &[VaultColor::W, VaultColor::R],
                &[CardRole::Land],
            ),
            make_card(
                "Arcane Signet",
                1,
                2,
                &[],
                &[VaultColor::W, VaultColor::R],
                &[CardRole::Ramp],
            ),
            make_card(
                "Lightning Bolt",
                1,
                1,
                &[VaultColor::R],
                &[],
                &[CardRole::Removal],
            ),
            make_card(
                "Swords to Plowshares",
                1,
                1,
                &[VaultColor::W],
                &[],
                &[CardRole::Removal],
            ),
            make_card(
                "Silvermane Guard",
                20,
                2,
                &[VaultColor::W],
                &[],
                &[CardRole::Creature],
            ),
            make_card(
                "Frostline Lancer",
                20,
                3,
                &[VaultColor::R],
                &[],
                &[CardRole::Creature],
            ),
            make_card(
                "Bastion Golem",
                20,
                4,
                &[VaultColor::W, VaultColor::R],
                &[],
                &[CardRole::Creature],
            ),
        ],
        sideboard: Vec::new(),
        tags: ["midrange", "boros"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        favorite: false,
        revision: 1,
        updated_seq: 1,
    };

    vec![astral, penacony, belobog]
}

fn vault_colors_to_mask(colors: &BTreeSet<VaultColor>) -> CoachColorMask {
    let mut mask = CoachColorMask::NONE;
    for color in colors {
        let mapped = match color {
            VaultColor::W => CoachManaColor::White,
            VaultColor::U => CoachManaColor::Blue,
            VaultColor::B => CoachManaColor::Black,
            VaultColor::R => CoachManaColor::Red,
            VaultColor::G => CoachManaColor::Green,
        };
        mask = mask.with(mapped);
    }
    mask
}

fn vault_colors_to_pips(colors: &BTreeSet<VaultColor>) -> CoachManaPips {
    let mut pips = CoachManaPips::default();
    for color in colors {
        match color {
            VaultColor::W => pips.white = pips.white.saturating_add(1),
            VaultColor::U => pips.blue = pips.blue.saturating_add(1),
            VaultColor::B => pips.black = pips.black.saturating_add(1),
            VaultColor::R => pips.red = pips.red.saturating_add(1),
            VaultColor::G => pips.green = pips.green.saturating_add(1),
        }
    }
    pips
}

fn vault_card_to_coach_card(id: u32, name: &str, card: Option<&DeckCard>) -> CoachHandCard {
    let Some(card) = card else {
        return CoachHandCard::spell(
            id,
            name,
            2,
            CoachCardRole::Utility,
            CoachManaPips::default(),
        );
    };
    if card.is_land() {
        let produces = vault_colors_to_mask(&card.produced_colors);
        return CoachHandCard::land(id, name, produces);
    }
    let role = if card.roles.contains(&CardRole::Ramp) || card.roles.contains(&CardRole::FastMana) {
        CoachCardRole::Ramp
    } else if card.roles.contains(&CardRole::Removal) {
        CoachCardRole::Removal
    } else if card.roles.contains(&CardRole::FreeInteraction) {
        CoachCardRole::Counter
    } else if card.roles.contains(&CardRole::Draw) {
        CoachCardRole::Draw
    } else if card.roles.contains(&CardRole::Creature) {
        CoachCardRole::Creature
    } else {
        CoachCardRole::Utility
    };
    let mut hc = CoachHandCard::spell(
        id,
        name,
        card.mana_value,
        role,
        vault_colors_to_pips(&card.colors),
    );
    let produced = vault_colors_to_mask(&card.produced_colors);
    if !produced.is_empty() || role.is_ramp() {
        let ramp_amt = if card.roles.contains(&CardRole::FastMana) {
            2
        } else {
            1
        };
        hc = hc.with_mana_production(produced, ramp_amt);
    }
    hc
}

/// Scores a simulated Goldfish opening hand with `ef-mulligan-keep-coach` and computes
/// recommended London mulligan bottom cards when `mulligans_taken` requires bottoming.
#[must_use]
pub fn evaluate_goldfish_hand_with_coach(
    deck: &VaultDeck,
    card_names: &[String],
    mulligans_taken: u8,
) -> Option<MulliganCoachView> {
    let hand: Vec<CoachHandCard> = card_names
        .iter()
        .enumerate()
        .map(|(idx, name)| {
            let found = deck
                .mainboard
                .iter()
                .chain(&deck.commanders)
                .find(|c| c.name == *name);
            vault_card_to_coach_card(idx as u32 + 1, name, found)
        })
        .collect();

    let mut deck_colors = CoachColorMask::NONE;
    for cmd in &deck.commanders {
        deck_colors = deck_colors.union(vault_colors_to_mask(&cmd.colors));
    }

    let ctx = CoachHandContext {
        format: CoachFormatKind::Commander,
        seat: CoachSeatRole::OnThePlay,
        mulligan_count: mulligans_taken,
        deck_colors,
    };

    let coach = MulliganKeepCoach::new();
    let eval = coach.evaluate_hand(&hand, &ctx).ok()?;
    let bottom_rec = if eval.expected_bottom_count > 0 {
        let count = usize::from(eval.expected_bottom_count).min(hand.len());
        coach.recommend_bottom_cards(&hand, count, &ctx).ok()
    } else {
        None
    };

    let (bottom_summary, bottom_choices) = match bottom_rec {
        Some(rec) => (
            Some(rec.summary),
            rec.bottomed
                .into_iter()
                .map(|c| MulliganCoachBottomChoiceView {
                    card_id: c.card_id,
                    card_name: c.card_name,
                    mana_value: c.mana_value,
                    is_land: c.is_land,
                    rationale: c.rationale,
                })
                .collect(),
        ),
        None => (None, Vec::new()),
    };

    Some(MulliganCoachView {
        verdict_badge: eval.verdict.badge().to_owned(),
        score_bps: eval.score_bps,
        land_count: eval.land_count,
        color_screw: eval.color_screw,
        free_mulligan_available: eval.free_mulligan_available,
        expected_bottom_count: eval.expected_bottom_count,
        coaching_tip: eval.coaching_tip,
        bottom_summary,
        bottom_choices,
    })
}

/// Builds the [`DeckVaultView`] including live Bracket 1-5 badge and Goldfish hand/stats.
#[must_use]
pub fn build_deck_vault_view(
    vault_decks: &[VaultDeck],
    selected_deck_id: &str,
    goldfish_seed: u64,
    goldfish_mulligans: u8,
    goldfish_kept: bool,
    goldfish_drawn: bool,
) -> DeckVaultView {
    let options: Vec<VaultDeckOptionView> = vault_decks
        .iter()
        .map(|d| {
            let est = estimate_bracket(d);
            let card_count: u32 = d
                .commanders
                .iter()
                .chain(&d.mainboard)
                .map(|c| c.quantity)
                .sum();
            let land_count: u32 = d
                .mainboard
                .iter()
                .filter(|c| c.is_land())
                .map(|c| c.quantity)
                .sum();
            VaultDeckOptionView {
                id: d.id.clone(),
                name: d.name.clone(),
                commander_name: d
                    .commanders
                    .first()
                    .map(|c| c.name.clone())
                    .unwrap_or_default(),
                bracket: est.bracket.as_u8(),
                bracket_label: est.bracket.label().to_owned(),
                card_count,
                land_count,
            }
        })
        .collect();

    let selected = vault_decks
        .iter()
        .find(|d| d.id == selected_deck_id)
        .or_else(|| vault_decks.first());

    let Some(deck) = selected else {
        return DeckVaultView {
            decks: options,
            selected_deck_id: selected_deck_id.to_owned(),
            bracket: 1,
            bracket_label: "Exhibition (Bracket 1)".to_owned(),
            bracket_description: "No deck loaded.".to_owned(),
            bracket_score: 0,
            bracket_reasons: Vec::new(),
            goldfish_seed,
            goldfish_mulligans,
            goldfish_kept,
            goldfish_hand: None,
            goldfish_stats: None,
        };
    };

    let estimate = estimate_bracket(deck);
    let reasons = estimate
        .reasons
        .iter()
        .map(|r| format!("{}: {} ({})", r.factor, r.count, r.impact))
        .collect();

    let (goldfish_hand, goldfish_stats) = if goldfish_drawn {
        let hand = goldfish_opening_hand(deck, goldfish_seed, goldfish_mulligans);
        let stats = simulate_mulligans(
            deck,
            goldfish_seed,
            DEFAULT_GOLDFISH_ITERATIONS,
            &MulliganPolicy::default(),
        );
        let coach_names = if hand.opening_drawn.is_empty() {
            &hand.kept_hand
        } else {
            &hand.opening_drawn
        };
        let coach = evaluate_goldfish_hand_with_coach(deck, coach_names, hand.mulligans_taken);
        (
            Some(GoldfishHandView {
                opening_drawn: hand.opening_drawn,
                kept_hand: hand.kept_hand,
                bottomed: hand.bottomed,
                mulligans_taken: hand.mulligans_taken,
                land_count: hand.land_count,
                color_screw: hand.color_screw,
                playable_turns: hand.playable_turns,
                coach,
            }),
            Some(GoldfishStatsView {
                seed: stats.seed,
                iterations: stats.iterations,
                avg_mulligans_x100: stats.avg_mulligans_x100,
                keep_at_7_bps: stats.keep_at_7_bps,
                avg_lands_x100: stats.avg_lands_x100,
                land_screw_bps: stats.land_screw_bps,
                land_flood_bps: stats.land_flood_bps,
                color_screw_bps: stats.color_screw_bps,
                t1_play_bps: stats.t1_play_bps,
                t2_play_bps: stats.t2_play_bps,
                t3_play_bps: stats.t3_play_bps,
                t4_play_bps: stats.t4_play_bps,
            }),
        )
    } else {
        (None, None)
    };

    DeckVaultView {
        decks: options,
        selected_deck_id: deck.id.clone(),
        bracket: estimate.bracket.as_u8(),
        bracket_label: estimate.bracket.label().to_owned(),
        bracket_description: estimate.bracket.description().to_owned(),
        bracket_score: estimate.score,
        bracket_reasons: reasons,
        goldfish_seed,
        goldfish_mulligans,
        goldfish_kept,
        goldfish_hand,
        goldfish_stats,
    }
}

/// Builds the [`CosmeticsView`] exposing all 12 procedural SVG sleeves and 7 planetary playmats.
#[must_use]
pub fn build_cosmetics_view(
    catalog: &CosmeticsCatalog,
    selected_sleeve_id: &str,
    selected_playmat_id: &str,
) -> CosmeticsView {
    let sleeves: Vec<SleeveOptionView> = catalog
        .sleeves
        .iter()
        .map(|s| SleeveOptionView {
            id: s.id.clone(),
            name: s.name.clone(),
            rarity: format!("{:?}", s.rarity),
            commercial_safe: s.compliance.commercial_safe,
        })
        .collect();

    let playmats: Vec<PlaymatOptionView> = catalog
        .playmats
        .iter()
        .map(|p| PlaymatOptionView {
            id: p.id.clone(),
            name: p.name.clone(),
            world_label: p.world_label.clone(),
            palette: p.palette.clone(),
        })
        .collect();

    let sleeve = catalog
        .sleeve(selected_sleeve_id)
        .or_else(|| catalog.sleeve(DEFAULT_SLEEVE_ID))
        .or_else(|| catalog.sleeves.first())
        .expect("canonical cosmetics catalog always has sleeves");

    let playmat = catalog
        .playmat(selected_playmat_id)
        .or_else(|| catalog.playmat(DEFAULT_PLAYMAT_ID))
        .or_else(|| catalog.playmats.first())
        .expect("canonical cosmetics catalog always has playmats");

    CosmeticsView {
        sleeves,
        playmats,
        selected_sleeve_id: sleeve.id.clone(),
        selected_sleeve_name: sleeve.name.clone(),
        selected_sleeve_svg: render_sleeve_svg(sleeve, 150, 210),
        selected_playmat_id: playmat.id.clone(),
        selected_playmat_name: playmat.name.clone(),
        selected_playmat_world: playmat.world_label.clone(),
        active_palette: playmat.palette.clone(),
    }
}

fn card_type_label(card: &CardView) -> String {
    format!("{:?}", card.kind)
}

fn card_mana_value(card: &CardView) -> u32 {
    card.mana_cost.mana_value()
}

/// Parses a browsable zone slug for the Zone Browser modal.
#[must_use]
pub fn parse_browsable_zone(raw: &str) -> Option<BrowsableZone> {
    match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "graveyard" | "gy" => Some(BrowsableZone::Graveyard),
        "exile" => Some(BrowsableZone::Exile),
        "command" | "command_zone" | "cmd" => Some(BrowsableZone::CommandZone),
        _ => None,
    }
}

/// Parses an exile sub-filter slug (`all`, `face_up_only`, `face_down_only`).
#[must_use]
pub fn parse_exile_sub_filter(raw: &str) -> ExileSubFilter {
    match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "face_up" | "face_up_only" | "up" => ExileSubFilter::FaceUpOnly,
        "face_down" | "face_down_only" | "down" => ExileSubFilter::FaceDownOnly,
        _ => ExileSubFilter::All,
    }
}

/// Projects the seat-redacted Graveyard / Exile / Command Zone modal via `ef-arena-board-presets`.
#[must_use]
pub fn build_zone_browser_modal_view(
    tabletop_snap: Option<&RedactedTableSnapshot>,
    is_open: bool,
    active_zone: BrowsableZone,
    seat_filter: Option<u8>,
    exile_sub_filter: ExileSubFilter,
    search_query: &str,
) -> ZoneBrowserModalView {
    let zone_slug = match active_zone {
        BrowsableZone::Graveyard => "graveyard",
        BrowsableZone::Exile => "exile",
        BrowsableZone::CommandZone => "command_zone",
    };
    let exile_slug = match exile_sub_filter {
        ExileSubFilter::All => "all",
        ExileSubFilter::FaceUpOnly => "face_up_only",
        ExileSubFilter::FaceDownOnly => "face_down_only",
    };

    let Some(snap) = tabletop_snap else {
        return ZoneBrowserModalView {
            is_open,
            active_zone: zone_slug.to_owned(),
            seat_filter,
            exile_sub_filter: exile_slug.to_owned(),
            search_query: search_query.to_owned(),
            counts: ZoneCountsView::default(),
            cards: Vec::new(),
        };
    };

    let mut state = ZoneBrowserState::new();
    let mut seq = 0u64;
    let mut counts = ZoneCountsView::default();

    for seat in &snap.seats {
        let owner = seat.player.0 as u8;
        for card in &seat.graveyard {
            seq += 1;
            counts.graveyard += 1;
            let mut entry = ZoneCardEntry::face_up(
                card.object_id.0.to_string(),
                card.name.clone(),
                owner,
                BrowsableZone::Graveyard,
                card_mana_value(card),
                card_type_label(card),
            );
            entry.entered_seq = seq;
            entry.colors = map_colors_from_mana(&card.mana_production);
            state.add_card(entry);
        }
        for card in &seat.command_zone {
            seq += 1;
            counts.command_zone += 1;
            let tax_key = card.object_id.0.to_string();
            let casts = seat.commander_tax.get(&tax_key).copied().unwrap_or(0) / 2;
            let mut entry = ZoneCardEntry::face_up(
                tax_key,
                card.name.clone(),
                owner,
                BrowsableZone::CommandZone,
                card_mana_value(card),
                card_type_label(card),
            );
            entry.entered_seq = seq;
            entry.command_tax_casts = casts;
            state.add_card(entry);
        }
    }

    for card in &snap.exile_zone {
        seq += 1;
        counts.exile += 1;
        let is_face_down = card.name.trim().is_empty()
            || card.name.eq_ignore_ascii_case("face-down card")
            || card.name.eq_ignore_ascii_case("hidden card");
        let owner = card.owner.0 as u8;
        let mut entry = if is_face_down {
            counts.exile_face_down += 1;
            ZoneCardEntry::exile_face_down(
                card.object_id.0.to_string(),
                card.name.clone(),
                owner,
                card_mana_value(card),
                card_type_label(card),
            )
        } else {
            counts.exile_face_up += 1;
            ZoneCardEntry::face_up(
                card.object_id.0.to_string(),
                card.name.clone(),
                owner,
                BrowsableZone::Exile,
                card_mana_value(card),
                card_type_label(card),
            )
        };
        entry.entered_seq = seq;
        state.add_card(entry);
    }

    let filter = ZoneFilter {
        zone: active_zone,
        seat_filter,
        search_query: search_query.to_owned(),
        card_type_filter: None,
        color_filter: None,
        exile_sub_filter,
        sort: ZoneSortOrder::OrderEnteredDesc,
    };
    state.set_filter(filter);
    let view = state.view_for_seat(snap.viewer.0 as u8, snap.seats.len() as u8);
    let cards = view
        .face_up_items
        .into_iter()
        .chain(view.face_down_items)
        .map(|c| ZoneBrowserCardView {
            card_id: c.display_id,
            name: c.name.unwrap_or_else(|| "Hidden Card".to_owned()),
            owner_seat: c.owner_seat,
            zone: zone_slug.to_owned(),
            is_redacted: c.is_redacted,
            mana_value: c.mana_value.unwrap_or(0),
            card_type: c.card_type.unwrap_or_else(|| "Hidden".to_owned()),
            command_tax_casts: c.command_tax_casts,
        })
        .collect();

    ZoneBrowserModalView {
        is_open,
        active_zone: zone_slug.to_owned(),
        seat_filter,
        exile_sub_filter: exile_slug.to_owned(),
        search_query: search_query.to_owned(),
        counts,
        cards,
    }
}

fn map_colors_from_mana(colors: &[ef_mtg_rules::Color]) -> Vec<CardColor> {
    colors
        .iter()
        .map(|c| match c {
            ef_mtg_rules::Color::White => CardColor::White,
            ef_mtg_rules::Color::Blue => CardColor::Blue,
            ef_mtg_rules::Color::Black => CardColor::Black,
            ef_mtg_rules::Color::Red => CardColor::Red,
            ef_mtg_rules::Color::Green => CardColor::Green,
        })
        .collect()
}

/// Concise Auto-Tapper preview badge projected for the Tabletop hand/action strip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoTapperPreviewView {
    /// Highlighted mana source names selected by the smart planner.
    pub highlighted_source_ids: Vec<String>,
    /// Human-readable mana source labels (`"Plains (W)"`, etc.).
    pub highlighted_labels: Vec<String>,
    /// Colors left open after payment (W/U/B/R/G/C codes).
    pub colors_left_open: Vec<String>,
    /// Life cost warning (pain lands or Phyrexian payment), `0` when free.
    pub total_life_cost: u32,
    /// Optional concise life-cost warning message.
    pub life_warning: Option<String>,
    /// Whether Full Control manual override is active.
    pub full_control: bool,
    /// Concise warning badge labels emitted by `ef-mana-autotapper-ux`.
    pub warning_badges: Vec<String>,
    /// Deterministic FNV-1a hex digest of the preview.
    pub digest_hex: String,
}

/// Individual targeting legality tooltip badge exposed for the Tabletop toolbar overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetingArrowBadgeView {
    /// Target display label.
    pub target_label: String,
    /// Arrow kind display label.
    pub kind_label: String,
    /// Highlight state slug (`legal`, `legal_with_ward`, `illegal`).
    pub state: String,
    /// Stroke color hex.
    pub stroke_hex: String,
    /// Scoped DOM marker ID.
    pub marker_id: String,
    /// Scoped DOM path ID.
    pub path_id: String,
    /// Primary legality tooltip (Ward / Hexproof / Shroud / Protection / Legal).
    pub tooltip: String,
}

/// Scoped SVG targeting arrow overlay projection from `ef-targeting-arrow-ux`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetingOverlayView {
    /// Whether the overlay is currently toggled ON in the Tabletop UI.
    pub enabled: bool,
    /// Scoped DOM ID prefix used for all `<marker>`, `<path>`, and badge IDs.
    pub overlay_id: String,
    /// Number of rendered Bezier arrows when enabled.
    pub arrow_count: usize,
    /// Scoped SVG markup (instant 0 ms clear marker when disabled).
    pub svg_markup: String,
    /// Arrow & target legality tooltip badges.
    pub badges: Vec<TargetingArrowBadgeView>,
    /// Number of duplicate SVG element IDs detected (invariant: `0`).
    pub duplicate_count: usize,
    /// Any unresolved `url(#...)` references detected (invariant: empty).
    pub missing_refs: Vec<String>,
    /// Deterministic FNV-1a digest hex.
    pub digest_hex: String,
}

/// Single mentor track inside the 5-Color Challenge & HSR Onboarding modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingChallengeView {
    /// Challenge identifier (`ch.w`, `ch.u`, `ch.b`, `ch.r`, `ch.g`).
    pub challenge_id: String,
    /// Single-letter WUBRG color code (`W`, `U`, `B`, `R`, `G`).
    pub color_code: String,
    /// Color challenge display title.
    pub title: String,
    /// HSR mentor display name (Gepard, Dan Heng, Kafka, Himeko, March 7th).
    pub mentor_name: String,
    /// Mentor faction/subtitle.
    pub mentor_title: String,
    /// Starter deck reward identifier.
    pub starter_deck_id: String,
    /// Number of completed lessons in this color track.
    pub completed_lessons: usize,
    /// Total lessons in this color track.
    pub total_lessons: usize,
    /// Next uncompleted lesson ID, if any.
    pub next_lesson_id: Option<String>,
    /// Next uncompleted lesson title, if any.
    pub next_lesson_title: Option<String>,
    /// Reward summary string (wildcards / XP / cosmetic sleeve).
    pub reward_preview: String,
}

/// Complete 5-Color Challenge & HSR Onboarding modal projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingView {
    /// Total color challenges (5: W/U/B/R/G).
    pub challenge_count: usize,
    /// Total lessons across all 5 colors.
    pub total_lessons: usize,
    /// Completed lessons so far.
    pub completed_lessons: usize,
    /// Completion ratio in basis points (`0..=10_000`).
    pub completion_bps: u32,
    /// Whether the veteran `0 ms` skip toggle is active.
    pub veteran_skipped: bool,
    /// Skip latency in milliseconds (invariant: `0`).
    pub skip_latency_ms: u32,
    /// Commercial-safe fallback narrator voice ID.
    pub commercial_fallback_voice_id: String,
    /// Ordered 5-color HSR mentor challenge tracks.
    pub challenges: Vec<OnboardingChallengeView>,
    /// Unlocked game mode slugs.
    pub unlocked_modes: Vec<String>,
    /// Deterministic FNV-1a digest hex.
    pub digest_hex: String,
}

/// Builds the concise Auto-Tapper preview badge for the Tabletop hand/action strip.
#[must_use]
pub fn build_auto_tapper_preview_view(full_control: bool) -> AutoTapperPreviewView {
    let showcase = ef_mana_autotapper_ux::showcase_mana_autotapper();
    let preview = &showcase.basic_vs_utility_preview;
    let hybrid = &showcase.hybrid_phyrexian_preview;
    let life_cost = if preview.total_life_cost > 0 {
        preview.total_life_cost
    } else {
        hybrid.total_life_cost
    };
    let highlighted_labels = preview
        .planned_taps
        .iter()
        .map(|t| format!("{} ({})", t.source_name, t.produced.code()))
        .collect();
    let colors_left_open = preview
        .colors_left_open
        .iter()
        .map(|c| c.code().to_owned())
        .collect();
    let warning_badges = preview
        .warning_badges
        .iter()
        .chain(&hybrid.warning_badges)
        .map(|b| format!("{b:?}"))
        .collect();
    let life_warning = (life_cost > 0).then(|| format!("Life cost: -{life_cost} HP"));

    AutoTapperPreviewView {
        highlighted_source_ids: preview.highlighted_source_ids.clone(),
        highlighted_labels,
        colors_left_open,
        total_life_cost: life_cost,
        life_warning,
        full_control,
        warning_badges,
        digest_hex: format!("{:016x}", preview.digest_fnv1a64),
    }
}

/// Builds the scoped SVG targeting arrow overlay with duplicate-ID and missing-ref audits.
#[must_use]
pub fn build_targeting_overlay_view(enabled: bool, overlay_id: &str) -> TargetingOverlayView {
    let base = ef_targeting_arrow_ux::showcase_targeting_arrow_ux();
    let requests: Vec<ef_targeting_arrow_ux::ArrowLinkRequest> = base
        .arrows
        .iter()
        .map(|a| ef_targeting_arrow_ux::ArrowLinkRequest {
            source_id: a.source_id,
            source_label: format!("Spell {}", a.source_id),
            source_anchor: ef_targeting_arrow_ux::Point2i::new(960, 920),
            target_id: a.target_id,
            target_label: format!("Target {}", a.target_id),
            target_anchor: a.curve.arrowhead_tip,
            kind: a.kind,
            order_index: a.order_index,
            highlight: a.highlight,
            tooltip: a.tooltip.clone(),
            ward_warning: a.ward_warning.clone(),
        })
        .collect();
    let opts = ef_targeting_arrow_ux::OverlayBuildOptions::new(overlay_id);
    let built = ef_targeting_arrow_ux::build_targeting_overlay(&requests, &base.evaluations, &opts)
        .unwrap_or(base);
    let overlay = if enabled {
        built
    } else {
        ef_targeting_arrow_ux::clear_overlay(&built)
    };

    let (duplicate_count, missing_refs) = audit_svg_ids(&overlay.svg_markup);
    let badges = overlay
        .arrows
        .iter()
        .map(|a| {
            let state = match a.highlight {
                ef_targeting_arrow_ux::TargetHighlightState::Legal => "legal",
                ef_targeting_arrow_ux::TargetHighlightState::LegalWithWard => "legal_with_ward",
                ef_targeting_arrow_ux::TargetHighlightState::Illegal => "illegal",
            };
            TargetingArrowBadgeView {
                target_label: format!("Obj #{}", a.target_id),
                kind_label: a.kind.label().to_owned(),
                state: state.to_owned(),
                stroke_hex: a.stroke_hex.clone(),
                marker_id: a.marker_id.clone(),
                path_id: a.path_id.clone(),
                tooltip: a.ward_warning.clone().unwrap_or_else(|| a.tooltip.clone()),
            }
        })
        .collect();

    TargetingOverlayView {
        enabled,
        overlay_id: overlay.overlay_id,
        arrow_count: overlay.arrows.len(),
        svg_markup: overlay.svg_markup,
        badges,
        duplicate_count,
        missing_refs,
        digest_hex: overlay.digest_hex,
    }
}

/// Builds a live snapshot-driven SVG targeting arrow overlay following MTG Arena semantics.
///
/// - When `snapshot` is `None` (menu/preview screens without a live match), falls back to the
///   showcase fixture via [`build_targeting_overlay_view`].
/// - When `snapshot` is `Some(snap)`:
///   - If `!enabled` OR `combat.attackers`, `combat.blockers`, and `stack_top_to_bottom` have no
///     live arrows, emits `0` arrows and an empty cleared overlay.
///   - Otherwise emits exact `Attack` (`#f97316`), `Block` (`#f59e0b`), and `SpellTarget` /
///     `ActivatedAbility` (`#38bdf8`) arrows with exact source/target IDs and labels.
#[must_use]
pub fn build_live_targeting_overlay_view(
    enabled: bool,
    overlay_id: &str,
    snapshot: Option<&ef_commander_live_session::RedactedTableSnapshot>,
) -> TargetingOverlayView {
    const ATTACK_HEX: &str = "#f97316";
    const BLOCK_AMBER_HEX: &str = "#f59e0b";
    const SPELL_CYAN_HEX: &str = "#38bdf8";

    let Some(snap) = snapshot else {
        return build_targeting_overlay_view(enabled, overlay_id);
    };

    let build_empty = |is_enabled: bool| -> TargetingOverlayView {
        let opts = ef_targeting_arrow_ux::OverlayBuildOptions::new(overlay_id);
        let cleared = ef_targeting_arrow_ux::build_targeting_overlay(&[], &[], &opts)
            .map(|o| ef_targeting_arrow_ux::clear_overlay(&o));
        let (svg_markup, digest_hex, resolved_id) = match cleared {
            Ok(overlay) => (overlay.svg_markup, overlay.digest_hex, overlay.overlay_id),
            Err(_) => (
                format!("<svg id=\"{overlay_id}\" xmlns=\"http://www.w3.org/2000/svg\"></svg>"),
                "0000000000000000".to_owned(),
                overlay_id.to_owned(),
            ),
        };
        TargetingOverlayView {
            enabled: is_enabled,
            overlay_id: resolved_id,
            arrow_count: 0,
            svg_markup,
            badges: Vec::new(),
            duplicate_count: 0,
            missing_refs: Vec::new(),
            digest_hex,
        }
    };

    if !enabled {
        return build_empty(false);
    }

    let mut requests = Vec::new();
    let mut order_index = 0u32;

    // 1. Live declared attackers -> red-orange Attack arrows.
    for (idx, atk) in snap.combat.attackers.iter().enumerate() {
        let src_x = 320 + ((idx as i32) * 180) % 1280;
        let dst_x = 480 + ((atk.defender.0 as i32) * 320) % 960;
        let source_label = format!("Attacker {}", atk.attacker.0);
        let target_label = format!("Player {}", atk.defender.0);
        requests.push(ef_targeting_arrow_ux::ArrowLinkRequest {
            source_id: atk.attacker.0,
            source_label: source_label.clone(),
            source_anchor: ef_targeting_arrow_ux::Point2i::new(src_x, 700),
            target_id: u64::from(atk.defender.0),
            target_label: target_label.clone(),
            target_anchor: ef_targeting_arrow_ux::Point2i::new(dst_x, 160),
            kind: ef_targeting_arrow_ux::ArrowKind::Attack,
            order_index: Some(order_index),
            highlight: ef_targeting_arrow_ux::TargetHighlightState::Legal,
            tooltip: format!("{source_label} attacks {target_label}"),
            ward_warning: None,
        });
        order_index = order_index.saturating_add(1);
    }

    // 2. Live declared blockers -> orange-amber Block arrows.
    for (idx, blk) in snap.combat.blockers.iter().enumerate() {
        let src_x = 360 + ((idx as i32) * 180) % 1200;
        let dst_x = 320 + ((idx as i32) * 180) % 1280;
        let source_label = format!("Blocker {}", blk.blocker.0);
        let target_label = format!("Attacker {}", blk.attacker.0);
        requests.push(ef_targeting_arrow_ux::ArrowLinkRequest {
            source_id: blk.blocker.0,
            source_label: source_label.clone(),
            source_anchor: ef_targeting_arrow_ux::Point2i::new(src_x, 520),
            target_id: blk.attacker.0,
            target_label: target_label.clone(),
            target_anchor: ef_targeting_arrow_ux::Point2i::new(dst_x, 700),
            kind: ef_targeting_arrow_ux::ArrowKind::Block,
            order_index: Some(order_index),
            highlight: ef_targeting_arrow_ux::TargetHighlightState::Legal,
            tooltip: format!("{source_label} blocks {target_label}"),
            ward_warning: None,
        });
        order_index = order_index.saturating_add(1);
    }

    // 3. Live stack spell/ability targets -> blue-cyan Target/Spell arrows.
    for (stack_idx, item) in snap.stack_top_to_bottom.iter().enumerate() {
        let src_x = 1480;
        let src_y = 260 + ((stack_idx as i32) * 90) % 450;
        for (tgt_idx, target) in item.targets.iter().enumerate() {
            let (target_id, target_label, dst_x, dst_y) = match target {
                ef_mtg_rules::ActionTarget::Player(pid) => (
                    u64::from(pid.0),
                    format!("Player {}", pid.0),
                    480 + ((pid.0 as i32) * 320) % 960,
                    160,
                ),
                ef_mtg_rules::ActionTarget::Permanent(oid) => (
                    oid.0,
                    format!("Obj #{}", oid.0),
                    520 + ((tgt_idx as i32) * 200) % 880,
                    560,
                ),
                ef_mtg_rules::ActionTarget::StackItem(idx) => (
                    *idx as u64,
                    format!("Stack #{idx}"),
                    1480,
                    260 + ((*idx as i32) * 90) % 450,
                ),
            };
            let source_label = if item.name.is_empty() {
                format!("Stack {}", item.source_object_id.0)
            } else {
                item.name.clone()
            };
            let kind = if item.is_spell {
                ef_targeting_arrow_ux::ArrowKind::SpellTarget
            } else {
                ef_targeting_arrow_ux::ArrowKind::ActivatedAbility
            };
            requests.push(ef_targeting_arrow_ux::ArrowLinkRequest {
                source_id: item.source_object_id.0,
                source_label: source_label.clone(),
                source_anchor: ef_targeting_arrow_ux::Point2i::new(src_x, src_y),
                target_id,
                target_label: target_label.clone(),
                target_anchor: ef_targeting_arrow_ux::Point2i::new(dst_x, dst_y),
                kind,
                order_index: Some(order_index),
                highlight: ef_targeting_arrow_ux::TargetHighlightState::Legal,
                tooltip: format!("{source_label} targets {target_label}"),
                ward_warning: None,
            });
            order_index = order_index.saturating_add(1);
        }
    }

    if requests.is_empty() {
        return build_empty(true);
    }

    let opts = ef_targeting_arrow_ux::OverlayBuildOptions::new(overlay_id);
    let Ok(overlay) = ef_targeting_arrow_ux::build_targeting_overlay(&requests, &[], &opts) else {
        return build_empty(true);
    };

    // Align live Block arrow strokes to MTG Arena orange-amber (#f59e0b) and Attack/Spell
    // to #f97316 / #38bdf8 so SVG and badge colors match consistently.
    let mut svg_markup = overlay.svg_markup;
    let block_default = ef_targeting_arrow_ux::ArrowKind::Block.stroke_hex();
    if svg_markup.contains(block_default) {
        svg_markup = svg_markup.replace(block_default, BLOCK_AMBER_HEX);
    }
    let ability_default = ef_targeting_arrow_ux::ArrowKind::ActivatedAbility.stroke_hex();
    if svg_markup.contains(ability_default) {
        svg_markup = svg_markup.replace(ability_default, SPELL_CYAN_HEX);
    }

    let (duplicate_count, missing_refs) = audit_svg_ids(&svg_markup);
    let badges = overlay
        .arrows
        .iter()
        .zip(requests.iter())
        .map(|(a, req)| {
            let stroke_hex = match a.kind {
                ef_targeting_arrow_ux::ArrowKind::Attack => ATTACK_HEX,
                ef_targeting_arrow_ux::ArrowKind::Block => BLOCK_AMBER_HEX,
                _ => SPELL_CYAN_HEX,
            };
            TargetingArrowBadgeView {
                target_label: req.target_label.clone(),
                kind_label: a.kind.label().to_owned(),
                state: "legal".to_owned(),
                stroke_hex: stroke_hex.to_owned(),
                marker_id: a.marker_id.clone(),
                path_id: a.path_id.clone(),
                tooltip: req.tooltip.clone(),
            }
        })
        .collect();

    TargetingOverlayView {
        enabled: true,
        overlay_id: overlay.overlay_id,
        arrow_count: overlay.arrows.len(),
        svg_markup,
        badges,
        duplicate_count,
        missing_refs,
        digest_hex: overlay.digest_hex,
    }
}

fn audit_svg_ids(svg: &str) -> (usize, Vec<String>) {
    use std::collections::HashSet;

    let mut seen = HashSet::new();
    let mut duplicates = 0usize;
    let mut rest = svg;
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
    let mut url_rest = svg;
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

/// Builds the 5-Color Challenge & HSR Onboarding view from catalog + progress state.
#[must_use]
pub fn build_onboarding_view(
    catalog: &ef_arena_onboarding_quests::OnboardingCatalog,
    progress: &ef_arena_onboarding_quests::OnboardingProgress,
    veteran_skipped: bool,
) -> OnboardingView {
    let challenges = catalog
        .challenges
        .iter()
        .map(|c| {
            let completed = c
                .lessons
                .iter()
                .filter(|l| progress.completed_lessons.contains(&l.lesson_id))
                .count();
            let next = c
                .lessons
                .iter()
                .find(|l| !progress.completed_lessons.contains(&l.lesson_id));
            let reward_preview = catalog
                .rewards
                .iter()
                .find(|r| r.reward_id == c.challenge_reward_id)
                .map(|r| {
                    format!(
                        "{}R / {}M / {} XP",
                        r.wildcard_rare, r.wildcard_mythic, r.mastery_xp
                    )
                })
                .unwrap_or_else(|| "Starter deck + Sleeve".to_owned());

            OnboardingChallengeView {
                challenge_id: c.challenge_id.clone(),
                color_code: c.color.code().to_owned(),
                title: c.title.clone(),
                mentor_name: c.mentor.name.clone(),
                mentor_title: c.mentor.path_title.clone(),
                starter_deck_id: c.starter_deck_id.clone(),
                completed_lessons: completed,
                total_lessons: c.lessons.len(),
                next_lesson_id: next.map(|l| l.lesson_id.clone()),
                next_lesson_title: next.map(|l| l.title.clone()),
                reward_preview,
            }
        })
        .collect();

    let completed_lessons = catalog
        .challenges
        .iter()
        .flat_map(|c| c.lessons.iter())
        .filter(|l| progress.completed_lessons.contains(&l.lesson_id))
        .count();

    let unlocked_modes = progress
        .unlocked_modes(catalog)
        .into_iter()
        .map(|m| format!("{m:?}"))
        .collect();

    OnboardingView {
        challenge_count: catalog.challenges.len(),
        total_lessons: catalog.lesson_count(),
        completed_lessons,
        completion_bps: progress.completion_bps(catalog),
        veteran_skipped,
        skip_latency_ms: progress.skip_latency_ms,
        commercial_fallback_voice_id: ef_arena_onboarding_quests::FRAME_NARRATOR_ID.to_owned(),
        challenges,
        unlocked_modes,
        digest_hex: progress.digest_hex(),
    }
}

// ---------------------------------------------------------------------------
// G77 & G78 Browser WASM View Projections (Synergy, Profile, Shortcuts,
// Share/Diff, Redacted Table Chat & 7-Stem Audio Mixer)
// ---------------------------------------------------------------------------

/// Serializable synergy graph, combo & Bracket 1-5 summary for the Deckbuilder panel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SynergyPanelView {
    pub deck_name: String,
    pub commander_name: String,
    pub recommended_bracket: u8,
    pub bracket_reason: String,
    pub synergy_density_bps: u32,
    pub edge_count: usize,
    pub dead_card_count: usize,
    pub present_combo_names: Vec<String>,
    pub near_miss_hints: Vec<String>,
    pub dead_card_names: Vec<String>,
    pub digest_hex: String,
}

/// Serializable player profile, win-rate bps & `.efreplay` launcher projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilePanelView {
    pub display_name: String,
    pub favorite_commander: String,
    pub mode_filter: String,
    pub total_matches: u32,
    pub wins: u32,
    pub win_rate_bps: u32,
    pub expected_fair_bps: u32,
    pub delta_vs_fair_bps: i32,
    pub current_streak: u32,
    pub best_streak: u32,
    pub top_commanders: Vec<String>,
    pub replay_links: Vec<String>,
    pub digest_hex: String,
}

/// Serializable keyboard shortcuts, radial menu & WCAG contrast summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShortcutsA11yPanelView {
    pub binding_count: usize,
    pub conflict_count: usize,
    pub radial_wedge_count: usize,
    pub colorblind_mode: String,
    pub announcement_count: usize,
    pub contrast_badges: Vec<String>,
    pub digest_hex: String,
}

/// Serializable `EFDECK1:` share codes & decklist import diff viewer summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareDiffPanelView {
    pub before_name: String,
    pub after_name: String,
    pub before_share_code: String,
    pub after_share_code: String,
    pub added_rows: u32,
    pub removed_rows: u32,
    pub quantity_changed_rows: u32,
    pub moved_section_rows: u32,
    pub avg_mv_x100_before: u32,
    pub avg_mv_x100_after: u32,
    pub warnings: Vec<String>,
    pub diff_lines: Vec<String>,
    pub crc_verified: bool,
    pub digest_hex: String,
}

/// One projected line in the redacted 4-player table chat modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatEntryView {
    pub display_index: u64,
    pub redacted: bool,
    pub label: String,
    pub text: String,
}

/// Serializable seat-redacted table chat & whisper modal projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableChatPanelView {
    pub viewer: String,
    pub privacy_mode: String,
    pub visible_count: usize,
    pub leak_audit_passed: bool,
    pub entries: Vec<ChatEntryView>,
    pub digest_hex: String,
}

/// One channel row in the 7-stem audio mixer modal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemChannelRowView {
    pub channel_id: String,
    pub fader_label: String,
    pub effective_label: String,
    pub muted: bool,
}

/// Serializable 7-stem audio mixer & Commercial fallback gate projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StemMixerPanelView {
    pub profile: String,
    pub compliant: bool,
    pub fallback_substituted_count: usize,
    pub active_preset: String,
    pub active_phase: String,
    pub instant_skip_a11y: bool,
    pub fallback_voice_id: String,
    pub channels: Vec<StemChannelRowView>,
    pub digest_hex: String,
}

/// Builds the default offline `SynergyPanelView` from `ef-commander-synergy-graph`.
#[must_use]
pub fn build_synergy_panel_view(
    report: &ef_commander_synergy_graph::SynergyDiagnosticReport,
) -> SynergyPanelView {
    SynergyPanelView {
        deck_name: report.deck_name.clone(),
        commander_name: report.commander_name.clone(),
        recommended_bracket: report.bracket.recommended_bracket,
        bracket_reason: report.bracket.reason.clone(),
        synergy_density_bps: report.synergy_density_bps,
        edge_count: report.edges.len(),
        dead_card_count: report.dead_cards.len(),
        present_combo_names: report
            .present_combos
            .iter()
            .map(|c| format!("{} (B{})", c.name, c.bracket_impact))
            .collect(),
        near_miss_hints: report
            .near_miss_combos
            .iter()
            .map(|m| format!("{}: missing {}", m.name, m.missing_piece))
            .collect(),
        dead_card_names: report.dead_cards.iter().map(|d| d.name.clone()).collect(),
        digest_hex: format!("{:016x}", report.digest_fnv1a64),
    }
}

/// Builds the `ProfilePanelView` filtered by `mode_filter`.
#[must_use]
pub fn build_profile_panel_view(
    profile: &ef_match_stats_profile_ux::PlayerProfileV1,
    mode_filter: Option<ef_match_stats_profile_ux::MatchMode>,
) -> ProfilePanelView {
    let summary = profile.summary(mode_filter);
    let top_commanders = profile
        .commander_leaderboard(mode_filter)
        .into_iter()
        .take(5)
        .map(|r| {
            format!(
                "#{} {} ({} bps, delta {:+})",
                r.rank, r.commander_name, r.win_rate_bps, r.delta_vs_fair_bps
            )
        })
        .collect();
    let replay_links = profile
        .replay_launcher_entries(&ef_match_stats_profile_ux::ReplayFilter {
            mode: mode_filter,
            ..Default::default()
        })
        .into_iter()
        .take(6)
        .map(|r| format!("{} - {}", r.match_id, r.replay_ref.launcher_link))
        .collect();
    ProfilePanelView {
        display_name: summary.display_name,
        favorite_commander: summary.favorite_commander,
        mode_filter: mode_filter.map_or_else(|| "all".to_owned(), |m| m.as_tag().to_owned()),
        total_matches: summary.total_matches,
        wins: summary.wins,
        win_rate_bps: summary.win_rate_bps,
        expected_fair_bps: summary.expected_fair_win_rate_bps,
        delta_vs_fair_bps: summary.delta_vs_fair_bps,
        current_streak: summary.current_win_streak,
        best_streak: summary.best_win_streak,
        top_commanders,
        replay_links,
        digest_hex: format!("{:016x}", summary.digest_fnv1a),
    }
}

/// Builds the `ShortcutsA11yPanelView` from the active bundle and colorblind preset.
#[must_use]
pub fn build_shortcuts_a11y_panel_view(
    bundle: &ef_tabletop_shortcuts_a11y::TabletopShortcutsA11yBundle,
    mode: ef_tabletop_shortcuts_a11y::ColorblindMode,
) -> ShortcutsA11yPanelView {
    let contrast_badges = bundle
        .palette
        .contrast_report()
        .unwrap_or_default()
        .into_iter()
        .map(|(m, ratio, lvl)| format!("{m:?} {}.{:02}:1 ({lvl:?})", ratio / 100, ratio % 100))
        .collect();
    ShortcutsA11yPanelView {
        binding_count: bundle.bindings.len(),
        conflict_count: bundle.bindings.detect_conflicts().len(),
        radial_wedge_count: bundle.radial_menu.wedges().len(),
        colorblind_mode: format!("{mode:?}"),
        announcement_count: bundle.announcements.len(),
        contrast_badges,
        digest_hex: format!("{:016x}", bundle.digest_u64()),
    }
}

/// Builds the `ShareDiffPanelView` from the active share-code diff bundle.
#[must_use]
pub fn build_share_diff_panel_view(
    share_diff: &ef_deck_share_diff_ux::ShowcaseDeckShareDiff,
    crc_verified: bool,
) -> ShareDiffPanelView {
    let r = &share_diff.report;
    let s = &r.summary;
    ShareDiffPanelView {
        before_name: r.before_name.clone(),
        after_name: r.after_name.clone(),
        before_share_code: share_diff.before_share_code.clone(),
        after_share_code: share_diff.after_share_code.clone(),
        added_rows: s.added_rows,
        removed_rows: s.removed_rows,
        quantity_changed_rows: s.quantity_changed_rows,
        moved_section_rows: s.moved_section_rows,
        avg_mv_x100_before: s.avg_mv_x100_before,
        avg_mv_x100_after: s.avg_mv_x100_after,
        warnings: r.warnings.iter().map(|w| w.message.clone()).collect(),
        diff_lines: r
            .rows
            .iter()
            .take(12)
            .map(|d| d.display_line.clone())
            .collect(),
        crc_verified,
        digest_hex: format!("{:016x}", r.diff_digest),
    }
}

/// Builds a strictly redacted `TableChatPanelView` for `viewer` (`None` = Spectator).
#[must_use]
pub fn build_table_chat_panel_view(
    log: &ef_table_chat_whispers::TableChatLog,
    viewer: Option<ef_table_chat_whispers::SeatId>,
) -> TableChatPanelView {
    let feed = match viewer {
        Some(seat) => log.project_for_seat(seat),
        None => log.project_for_spectator(),
    };
    let leak_audit_passed = ef_table_chat_whispers::verify_no_leak(&feed).is_ok();
    let entries = feed
        .entries
        .iter()
        .map(|entry| match entry {
            ef_table_chat_whispers::ProjectedEntry::Visible {
                display_index,
                sender,
                channel,
                text,
                ..
            } => ChatEntryView {
                display_index: *display_index,
                redacted: false,
                label: format!("Seat {} [{channel:?}]", sender.index()),
                text: text.clone(),
            },
            ef_table_chat_whispers::ProjectedEntry::Redacted {
                display_index,
                redacted_kind,
                ..
            } => ChatEntryView {
                display_index: *display_index,
                redacted: true,
                label: format!("REDACTED ({redacted_kind:?})"),
                text: String::new(),
            },
        })
        .collect();
    TableChatPanelView {
        viewer: viewer.map_or_else(|| "spectator".to_owned(), |s| format!("seat_{}", s.index())),
        privacy_mode: format!("{:?}", feed.privacy_mode),
        visible_count: feed.entries.len(),
        leak_audit_passed,
        entries,
        digest_hex: format!("{:016x}", feed.digest),
    }
}

/// Builds the `StemMixerPanelView` from the live 7-stem mixer controller.
#[must_use]
pub fn build_stem_mixer_panel_view(mixer: &ef_stem_mixer_hud::StemMixerHud) -> StemMixerPanelView {
    let snap = mixer.snapshot();
    let channels = ef_stem_mixer_hud::StemChannel::ALL
        .into_iter()
        .map(|ch| {
            let state = mixer.channel(ch);
            let eff = snap
                .effective_gains
                .channels
                .get(&ch)
                .and_then(|g| g.output_cdb)
                .map_or_else(|| "SILENT".to_owned(), ef_stem_mixer_hud::format_centi_db);
            StemChannelRowView {
                channel_id: ch.as_str().to_owned(),
                fader_label: ef_stem_mixer_hud::format_centi_db(state.gain.centi_db()),
                effective_label: eff,
                muted: state.muted,
            }
        })
        .collect();
    StemMixerPanelView {
        profile: snap.licensing.profile.as_str().to_owned(),
        compliant: snap.licensing.compliant,
        fallback_substituted_count: snap.licensing.fallback_substituted_count,
        active_preset: mixer
            .active_preset()
            .map_or_else(|| "custom".to_owned(), |p| p.as_str().to_owned()),
        active_phase: snap.active_phase.as_str().to_owned(),
        instant_skip_a11y: snap.instant_skip_a11y,
        fallback_voice_id: ef_stem_mixer_hud::CANONICAL_NARRATOR_FALLBACK_ID.to_owned(),
        channels,
        digest_hex: snap.digest_hex,
    }
}
