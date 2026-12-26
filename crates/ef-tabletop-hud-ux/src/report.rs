//! Deterministic showcase report bridging board grouping, auto-tapper preview,
//! stack/priority HUD hints, `ef-arena-telemetry-hud`, and `ef-interactive-duel`.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{CombatRole, PermanentVisualSnapshot, StackVisualEntry};
use ef_arena_telemetry_hud::{ColorVisionProfile, build_arena_telemetry_hud};
use ef_interactive_duel::{DEFAULT_SESSION_SEED, PlayMode};
use ef_mtg_rules::{
    CardDefId, Color, ManaCost, ManaSymbol, ObjectId, PlayerId, StepOrPhase, SummoningSickness,
    TapState,
};
use serde::{Deserialize, Serialize};

use crate::autotapper::{AutoTapPlanner, ManaSourceState};
use crate::error::TabletopHudError;
use crate::grouping::group_board_permanents;
use crate::hash_digest;
use crate::stack_hints::build_hud_from_interactive_session;

/// Canonical showcase token swarm size (`1,024` tokens).
pub const SHOWCASE_TOKEN_COUNT: usize = 1_024;

/// Consolidated headless verification report returned by [`run_tabletop_hud_ux_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent verification booleans across all subsystems"
)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabletopHudUxReport {
    /// Active accessibility color-vision profile verified via `ef-arena-telemetry-hud`.
    pub color_vision_profile: ColorVisionProfile,
    /// Number of tokens fed into the grouping engine.
    pub token_count_tested: usize,
    /// Top-level grouped stacks emitted.
    pub grouping_stack_count: usize,
    /// Distinguishable sub-buckets (tapped/sick/counter) emitted.
    pub grouping_sub_bucket_count: usize,
    /// Compression ratio scaled by 100 (`input / sub_buckets * 100`).
    pub grouping_compression_ratio_x100: u32,
    /// Whether every single permanent ID survived grouping intact.
    pub all_member_ids_preserved: bool,
    /// Number of mana sources selected by the auto-tapper showcase.
    pub autotap_tapped_count: usize,
    /// Total life cost incurred by the auto-tapper showcase (target: `0`).
    pub autotap_life_cost: u32,
    /// Whether the utility land was preserved untapped during auto-tapping.
    pub autotap_utility_preserved: bool,
    /// Whether explicit manual override + undo restored the original preview identically.
    pub autotap_override_and_undo_verified: bool,
    /// Raw LIFO stack entry count.
    pub stack_raw_entries: usize,
    /// Compressed LIFO stack cluster count.
    pub stack_cluster_count: usize,
    /// Whether stack rank `1` corresponds to the top (last-in, first-out) entry.
    pub stack_top_resolves_first: bool,
    /// Whether the priority-holding seat marker is properly flagged.
    pub priority_holder_marked: bool,
    /// Number of contextual beginner hints emitted.
    pub contextual_hint_count: usize,
    /// Minimum WCAG contrast ratio (`x100`) reported by `ef-arena-telemetry-hud`.
    pub telemetry_hud_min_contrast_x100: u32,
    /// Whether `ef-arena-telemetry-hud` reported budget compliance for the 1,024-token board.
    pub telemetry_hud_budget_ok: bool,
    /// Deterministic digest emitted by `ef-arena-telemetry-hud`.
    pub telemetry_hud_digest: u64,
    /// Interactive play mode bridged via `ef-interactive-duel`.
    pub interactive_mode: PlayMode,
    /// `true` iff every showcase invariant passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit report digest.
    pub digest: u64,
}

/// Runs the end-to-end showcase across grouping, auto-tapping, stack/priority hints,
/// `ef-arena-telemetry-hud`, and `ef-interactive-duel`.
#[must_use]
pub fn run_tabletop_hud_ux_showcase() -> TabletopHudUxReport {
    let profile = ColorVisionProfile::Standard;

    // 1. 1,024-token lossless grouping with tapped, summoning-sick, and +1/+1 counter sub-buckets.
    let snapshots = build_showcase_tokens(SHOWCASE_TOKEN_COUNT);
    let grouping = group_board_permanents(&snapshots);
    let (
        grouping_stack_count,
        grouping_sub_bucket_count,
        grouping_compression_ratio_x100,
        all_member_ids_preserved,
    ) = match grouping {
        Ok(res) => (
            res.grouped_stack_count,
            res.sub_bucket_count,
            res.compression_ratio_x100,
            res.all_member_ids_preserved,
        ),
        Err(_) => (0, 0, 0, false),
    };

    // 2. Deterministic auto-tapper avoiding pain-land life cost and preserving utility land.
    let plains = ManaSourceState::basic_land(ObjectId(10), "Plains", Color::White);
    let island = ManaSourceState::basic_land(ObjectId(11), "Island", Color::Blue);
    let pain =
        ManaSourceState::pain_land(ObjectId(12), "Adarkar Wastes", Color::White, Color::Blue);
    let utility = ManaSourceState::utility_land(ObjectId(13), "Reliquary Tower", vec![None]);
    let dual =
        ManaSourceState::dual_land(ObjectId(14), "Hallowed Fountain", Color::White, Color::Blue);

    let mut planner = AutoTapPlanner::new(vec![plains, island, pain, utility, dual]);
    let cost = ManaCost::new(vec![
        ManaSymbol::Generic(1),
        ManaSymbol::Colored(Color::White),
        ManaSymbol::Colored(Color::Blue),
    ]);

    let (
        autotap_tapped_count,
        autotap_life_cost,
        autotap_utility_preserved,
        autotap_override_and_undo_verified,
    ) = match planner.preview_cost(&cost) {
        Ok(base_preview) => {
            let utility_preserved = !base_preview.tapped_ids.contains(&ObjectId(13));
            let override_res = planner.override_tap(ObjectId(13), None, &cost);
            let undo_ok = match (override_res, planner.undo()) {
                (Ok(ovr), Ok(Some(restored))) => {
                    ovr.is_override
                        && ovr.tapped_ids.contains(&ObjectId(13))
                        && restored == base_preview
                }
                _ => false,
            };
            (
                base_preview.tapped_ids.len(),
                base_preview.total_life_cost,
                utility_preserved,
                undo_ok,
            )
        }
        Err(_) => (0, u32::MAX, false, false),
    };

    // 3. Stack/priority visualizer & contextual beginner hints bridged with ef-interactive-duel.
    let stack_entries = vec![
        StackVisualEntry {
            stack_id: 905,
            source_card_def: CardDefId("negate".to_owned()),
            controller: PlayerId(2),
            ability_id: None,
            target_signature: "stack:904".to_owned(),
            label: "Negate".to_owned(),
            estimated_damage: 0,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#4C8BF5".to_owned(),
        },
        StackVisualEntry {
            stack_id: 904,
            source_card_def: CardDefId("shock_trigger".to_owned()),
            controller: PlayerId(1),
            ability_id: None,
            target_signature: "player:2".to_owned(),
            label: "Astral Trigger".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#E5534B".to_owned(),
        },
        StackVisualEntry {
            stack_id: 903,
            source_card_def: CardDefId("shock_trigger".to_owned()),
            controller: PlayerId(1),
            ability_id: None,
            target_signature: "player:2".to_owned(),
            label: "Astral Trigger".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#E5534B".to_owned(),
        },
        StackVisualEntry {
            stack_id: 902,
            source_card_def: CardDefId("shock_trigger".to_owned()),
            controller: PlayerId(1),
            ability_id: None,
            target_signature: "player:2".to_owned(),
            label: "Astral Trigger".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#E5534B".to_owned(),
        },
        StackVisualEntry {
            stack_id: 901,
            source_card_def: CardDefId("shock_trigger".to_owned()),
            controller: PlayerId(1),
            ability_id: None,
            target_signature: "player:2".to_owned(),
            label: "Astral Trigger".to_owned(),
            estimated_damage: 1,
            estimated_life_gain: 0,
            estimated_cards_drawn: 0,
            seat_color_hex: "#E5534B".to_owned(),
        },
    ];

    let interactive_mode = PlayMode::Tutorial;
    let hud_res = build_hud_from_interactive_session(
        interactive_mode,
        DEFAULT_SESSION_SEED,
        StepOrPhase::PrecombatMain,
        &stack_entries,
    );
    let (
        stack_raw_entries,
        stack_cluster_count,
        stack_top_resolves_first,
        priority_holder_marked,
        contextual_hint_count,
    ) = match hud_res {
        Ok(hud) => {
            let top_ok = hud
                .visualizer_entries
                .first()
                .is_some_and(|e| e.rank == 1 && e.stack_id == 905 && e.resolves_next);
            let prio_ok = hud
                .priority_markers
                .iter()
                .any(|m| m.has_priority && m.is_active_player);
            (
                hud.stack_overlay.total_raw_entries,
                hud.visualizer_entries.len(),
                top_ok,
                prio_ok,
                hud.contextual_hints.len(),
            )
        }
        Err(_) => (0, 0, false, false, 0),
    };

    // 4. Bridge ef-arena-telemetry-hud for accessibility contrast and 1,024-token LOD budget.
    let telemetry = build_arena_telemetry_hud(
        profile,
        u32::try_from(SHOWCASE_TOKEN_COUNT).unwrap_or(1_000),
        12,
    );
    let (telemetry_hud_min_contrast_x100, telemetry_hud_budget_ok, telemetry_hud_digest) =
        match telemetry {
            Ok(t) => (
                t.min_contrast_ratio_x100,
                t.hud_lod_telemetry.budget_ok,
                t.digest,
            ),
            Err(_) => (0, false, 0),
        };

    let all_passed = all_member_ids_preserved
        && grouping_stack_count == 1
        && grouping_sub_bucket_count == 4
        && autotap_life_cost == 0
        && autotap_utility_preserved
        && autotap_override_and_undo_verified
        && stack_top_resolves_first
        && priority_holder_marked
        && contextual_hint_count > 0
        && telemetry_hud_budget_ok;

    let digest = hash_digest(&[
        format!("tok={SHOWCASE_TOKEN_COUNT}"),
        format!("gs={grouping_stack_count}"),
        format!("gb={grouping_sub_bucket_count}"),
        format!("life={autotap_life_cost}"),
        format!("stk={stack_raw_entries}:{stack_cluster_count}"),
        format!("hints={contextual_hint_count}"),
        format!("hud={telemetry_hud_digest}"),
        format!("ok={}", u8::from(all_passed)),
    ]);

    TabletopHudUxReport {
        color_vision_profile: profile,
        token_count_tested: SHOWCASE_TOKEN_COUNT,
        grouping_stack_count,
        grouping_sub_bucket_count,
        grouping_compression_ratio_x100,
        all_member_ids_preserved,
        autotap_tapped_count,
        autotap_life_cost,
        autotap_utility_preserved,
        autotap_override_and_undo_verified,
        stack_raw_entries,
        stack_cluster_count,
        stack_top_resolves_first,
        priority_holder_marked,
        contextual_hint_count,
        telemetry_hud_min_contrast_x100,
        telemetry_hud_budget_ok,
        telemetry_hud_digest,
        interactive_mode,
        all_passed,
        digest,
    }
}

/// Runs [`run_tabletop_hud_ux_showcase`] and serializes the report to pretty JSON.
pub fn run_tabletop_hud_ux_showcase_json() -> Result<String, TabletopHudError> {
    let report = run_tabletop_hud_ux_showcase();
    serde_json::to_string_pretty(&report)
        .map_err(|err| TabletopHudError::Serialization(err.to_string()))
}

fn build_showcase_tokens(count: usize) -> Vec<PermanentVisualSnapshot> {
    let mut snapshots = Vec::with_capacity(count);
    for idx in 0..count {
        let id = u64::try_from(idx + 1).unwrap_or(1);
        let (tapped_state, summoning_sickness, counters) = match idx % 4 {
            0 => (
                TapState::Untapped,
                SummoningSickness::Ready,
                BTreeMap::new(),
            ),
            1 => (TapState::Tapped, SummoningSickness::Ready, BTreeMap::new()),
            2 => (TapState::Untapped, SummoningSickness::Sick, BTreeMap::new()),
            _ => {
                let mut map = BTreeMap::new();
                let _ = map.insert("+1/+1".to_owned(), 2);
                (TapState::Untapped, SummoningSickness::Ready, map)
            }
        };
        let bonus = i32::from(idx % 4 == 3) * 2;
        snapshots.push(PermanentVisualSnapshot {
            object_id: ObjectId(id),
            owner: PlayerId(1),
            controller: PlayerId(1),
            card_def_id: CardDefId("soldier_token".to_owned()),
            name: "Soldier Token".to_owned(),
            is_token: true,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state,
            summoning_sickness,
            base_power: Some(1),
            base_toughness: Some(1),
            effective_power: Some(1 + bonus),
            effective_toughness: Some(1 + bonus),
            marked_damage: 0,
            counters,
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: None,
        });
    }
    snapshots
}
