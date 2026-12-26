//! Deterministic showcase report bridging `ef-tabletop-hud-ux`, `ef-gpu-ecs-swarms`,
//! `ef-arena-table-ux`, and `ef-arena-telemetry-hud` for G47 readability verification.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    ArrowFilterMode, ArrowKind, Board3dBudget, CameraFocusTarget, CombatRole, ManaPoolSummary,
    NormalizedRect, PermanentVisualSnapshot, SeatSnapshotInput, StackVisualEntry, TableArrow,
    TacticalClarityMode, build_battlefield_layout, cluster_permanents,
};
use ef_arena_telemetry_hud::{ColorVisionProfile, build_arena_telemetry_hud};
use ef_gpu_ecs_swarms::{MAX_CPU_OVERHEAD_BPS, run_gpu_ecs_swarm_showcase};
use ef_mtg_rules::{CardDefId, ObjectId, PlayerId, SummoningSickness, TapState};
use ef_tabletop_hud_ux::run_tabletop_hud_ux_showcase;
use serde::{Deserialize, Serialize};

use crate::arrows::{DEFAULT_FOUR_PLAYER_ARROW_BUDGET, declutter_four_player_arrows};
use crate::contrast::audit_all_color_vision_profiles;
use crate::error::BoardClarityError;
use crate::hash_digest;
use crate::hitbox::{ViewportDimensions, govern_board_hitboxes};
use crate::occlusion::{
    DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION, SummonSilhouetteInput, clamp_summon_silhouettes,
};
use crate::storm::verify_storm_skip_parity;

/// Canonical showcase swarm size (`1,024` tokens).
pub const SHOWCASE_SWARM_TOKEN_COUNT: usize = 1_024;

/// Consolidated headless verification report emitted by [`run_board_clarity_governor_showcase`].
#[expect(
    clippy::struct_excessive_bools,
    reason = "showcase report exposes independent verification booleans across all clarity pillars"
)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BoardClarityGovernorReport {
    /// Total token swarm count exercised across hitbox, clustering, and GPU swarm checks.
    pub swarm_token_count: usize,
    /// Number of interactive hitbox clusters emitted after 1,024-token compression.
    pub hitbox_cluster_count: usize,
    /// Minimum observed interactive hitbox width in logical pixels.
    pub min_hitbox_width_px: f32,
    /// Minimum observed interactive hitbox height in logical pixels.
    pub min_hitbox_height_px: f32,
    /// `true` iff every hitbox meets its accessibility floor inside the viewport.
    pub hitboxes_ok: bool,
    /// Number of color-vision profiles audited (`5`).
    pub color_vision_profiles_audited: usize,
    /// Total WCAG contrast halo specs verified across dark HUD and bright summon backdrops.
    pub contrast_halos_verified: usize,
    /// Lowest effective WCAG contrast ratio (`x100`) observed across all 5 profiles.
    pub worst_contrast_ratio_x100: u32,
    /// `true` iff all 5 color-vision profiles satisfy WCAG AA (and `HighContrast` satisfies AAA).
    pub contrast_halos_ok: bool,
    /// Raw 4-player Commander arrow count before decluttering.
    pub arrows_raw_count: usize,
    /// Final visible arrow count after bundling and budget clamping (`<= 6`).
    pub arrows_visible_count: usize,
    /// Hard visibility ceiling enforced for 4-player stack/target arrows.
    pub arrows_budget_cap: usize,
    /// `true` iff visible arrows stay within budget and preserve lethal threats.
    pub arrows_ok: bool,
    /// Number of summon silhouettes clamped for safe-zone readability.
    pub silhouettes_clamped_count: usize,
    /// Peak area-weighted occlusion fraction across protected safe zones.
    pub peak_zone_occlusion_fraction: f32,
    /// `true` iff safe-zone occlusion and `TacticalFlatOverlay` ghost limits hold.
    pub occlusion_ok: bool,
    /// Animated combo-storm duration in milliseconds (`<= 600 ms`).
    pub storm_animated_duration_ms: u32,
    /// Instant-skip combo-storm duration in milliseconds (`== 0 ms`).
    pub storm_skip_duration_ms: u32,
    /// `true` iff animated and instant-skip resolutions match bit-for-bit.
    pub storm_parity_ok: bool,
    /// Upstream `ef-tabletop-hud-ux` showcase passed flag.
    pub upstream_tabletop_hud_passed: bool,
    /// Upstream `ef-arena-telemetry-hud` budget compliance flag at 1,024 tokens.
    pub upstream_telemetry_budget_ok: bool,
    /// Peak token count verified inside upstream `ef-gpu-ecs-swarms` soak.
    pub upstream_gpu_swarm_peak_tokens: u32,
    /// Maximum host CPU overhead bps from `ef-gpu-ecs-swarms` (`< 500` bps).
    pub upstream_gpu_swarm_max_cpu_bps: u32,
    /// Leaked GPU arena bytes reported by `ef-gpu-ecs-swarms` (`0`).
    pub upstream_gpu_swarm_leaked_bytes: u64,
    /// `true` iff every single governor invariant and upstream bridge succeeded.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest: u64,
}

/// Runs the end-to-end board clarity governor showcase across all 5 readability subsystems
/// and bridges `ef-tabletop-hud-ux`, `ef-gpu-ecs-swarms`, `ef-arena-table-ux`, and
/// `ef-arena-telemetry-hud`.
#[must_use]
pub fn run_board_clarity_governor_showcase() -> BoardClarityGovernorReport {
    let budget = Board3dBudget::default();
    let tokens = build_showcase_swarm_snapshots(SHOWCASE_SWARM_TOKEN_COUNT);

    // 1. Guaranteed minimum hitboxes under 1,024+ token swarm.
    let (hitbox_cluster_count, min_hitbox_width_px, min_hitbox_height_px, hitboxes_ok, hb_digest) =
        match govern_board_hitboxes(ViewportDimensions::DESKTOP_1080P, &tokens, &budget) {
            Ok(rep) => (
                rep.hitbox_count,
                rep.min_observed_width_px,
                rep.min_observed_height_px,
                rep.all_meet_minimum_floor
                    && rep.all_within_viewport
                    && rep.all_member_ids_preserved,
                rep.digest,
            ),
            Err(_) => (0, 0.0, 0.0, false, 0),
        };

    // 2. WCAG AA/AAA contrast halos across all 5 color-vision profiles.
    let (
        color_vision_profiles_audited,
        contrast_halos_verified,
        worst_contrast_ratio_x100,
        contrast_halos_ok,
        contrast_digest,
    ) = match audit_all_color_vision_profiles() {
        Ok(rep) => (
            rep.profiles.len(),
            rep.total_halos_verified,
            rep.worst_contrast_x100,
            rep.all_profiles_passed && rep.profiles.len() == 5,
            rep.digest,
        ),
        Err(_) => (0, 0, 0, false, 0),
    };

    // 3. 4-player Commander arrow decluttering within strict <= 6 visible budget.
    let raw_arrows = build_showcase_four_player_arrows();
    let (arrows_raw_count, arrows_visible_count, arrows_ok, arrow_digest) =
        match declutter_four_player_arrows(
            &raw_arrows,
            ArrowFilterMode::AllActive,
            DEFAULT_FOUR_PLAYER_ARROW_BUDGET,
            None,
        ) {
            Ok(rep) => (
                rep.raw_arrow_count,
                rep.visible_arrows.len(),
                rep.all_within_budget && rep.lethal_arrows_preserved >= 1,
                rep.digest,
            ),
            Err(_) => (raw_arrows.len(), 0, false, 0),
        };

    // 4. Summon-silhouette occlusion clamping against 4p BattlefieldLayout safe zones.
    let seats = build_showcase_four_player_seats();
    let clusters = cluster_permanents(&tokens, &budget, TacticalClarityMode::TacticalFlatOverlay);
    let layout =
        build_battlefield_layout(PlayerId(1), &seats, &clusters, CameraFocusTarget::Overview);
    let silhouettes = build_showcase_silhouettes();
    let (silhouettes_clamped_count, peak_zone_occlusion_fraction, occlusion_ok, occ_digest) =
        match clamp_summon_silhouettes(
            &layout,
            TacticalClarityMode::CombatFocus3d,
            false,
            &silhouettes,
            DEFAULT_MAX_SAFE_ZONE_OCCLUSION_FRACTION,
        ) {
            Ok(rep) => (
                rep.clamped_count,
                rep.peak_zone_occlusion_fraction,
                rep.all_within_occlusion_budget && rep.tactical_ghost_invariant_ok,
                rep.digest,
            ),
            Err(_) => (0, 1.0, false, 0),
        };

    // 5. <= 600 ms combo-storm compression with 0 ms instant-skip parity.
    let storm_entries = build_showcase_combo_storm(28);
    let (storm_animated_duration_ms, storm_skip_duration_ms, storm_parity_ok, storm_digest) =
        match verify_storm_skip_parity(&storm_entries) {
            Ok(rep) => (
                rep.animated_duration_ms,
                rep.instant_skip_duration_ms,
                rep.exact_state_parity
                    && rep.exact_order_parity
                    && rep.within_600ms_budget
                    && rep.skip_is_zero_ms,
                rep.animated_digest,
            ),
            Err(_) => (u32::MAX, u32::MAX, false, 0),
        };

    // 6. Upstream crate showcases confirming live integration.
    let tabletop_rep = run_tabletop_hud_ux_showcase();
    let upstream_tabletop_hud_passed = tabletop_rep.all_passed;

    let telemetry_rep = build_arena_telemetry_hud(
        ColorVisionProfile::Standard,
        u32::try_from(SHOWCASE_SWARM_TOKEN_COUNT).unwrap_or(1_024),
        12,
    );
    let (upstream_telemetry_budget_ok, tel_digest) = match telemetry_rep {
        Ok(t) => (t.hud_lod_telemetry.budget_ok, t.digest),
        Err(_) => (false, 0),
    };

    let (
        upstream_gpu_swarm_peak_tokens,
        upstream_gpu_swarm_max_cpu_bps,
        upstream_gpu_swarm_leaked_bytes,
        gpu_ok,
        gpu_digest,
    ) = match run_gpu_ecs_swarm_showcase() {
        Ok(g) => (
            g.peak_tokens,
            g.max_cpu_overhead_bps,
            g.arena_audit.leaked_bytes,
            g.peak_tokens >= 1_024
                && g.max_cpu_overhead_bps < MAX_CPU_OVERHEAD_BPS
                && g.arena_audit.conservation_verified
                && g.arena_audit.leaked_bytes == 0,
            g.report_digest,
        ),
        Err(_) => (0, u32::MAX, u64::MAX, false, 0),
    };

    let all_passed = hitboxes_ok
        && contrast_halos_ok
        && arrows_ok
        && occlusion_ok
        && storm_parity_ok
        && upstream_tabletop_hud_passed
        && upstream_telemetry_budget_ok
        && gpu_ok;

    let digest = hash_digest(&[
        format!("tok={SHOWCASE_SWARM_TOKEN_COUNT}"),
        format!("hb={hb_digest:016x}"),
        format!("ct={contrast_digest:016x}"),
        format!("ar={arrow_digest:016x}"),
        format!("oc={occ_digest:016x}"),
        format!("st={storm_digest:016x}"),
        format!("tt={:016x}", tabletop_rep.digest),
        format!("tl={tel_digest:016x}"),
        format!("gp={gpu_digest:016x}"),
        format!("ok={}", u8::from(all_passed)),
    ]);

    BoardClarityGovernorReport {
        swarm_token_count: SHOWCASE_SWARM_TOKEN_COUNT,
        hitbox_cluster_count,
        min_hitbox_width_px,
        min_hitbox_height_px,
        hitboxes_ok,
        color_vision_profiles_audited,
        contrast_halos_verified,
        worst_contrast_ratio_x100,
        contrast_halos_ok,
        arrows_raw_count,
        arrows_visible_count,
        arrows_budget_cap: DEFAULT_FOUR_PLAYER_ARROW_BUDGET,
        arrows_ok,
        silhouettes_clamped_count,
        peak_zone_occlusion_fraction,
        occlusion_ok,
        storm_animated_duration_ms,
        storm_skip_duration_ms,
        storm_parity_ok,
        upstream_tabletop_hud_passed,
        upstream_telemetry_budget_ok,
        upstream_gpu_swarm_peak_tokens,
        upstream_gpu_swarm_max_cpu_bps,
        upstream_gpu_swarm_leaked_bytes,
        all_passed,
        digest,
    }
}

/// Runs [`run_board_clarity_governor_showcase`] and serializes the report to pretty JSON.
pub fn run_board_clarity_governor_showcase_json() -> Result<String, BoardClarityError> {
    let report = run_board_clarity_governor_showcase();
    serde_json::to_string_pretty(&report)
        .map_err(|err| BoardClarityError::Serialization(err.to_string()))
}

fn build_showcase_swarm_snapshots(count: usize) -> Vec<PermanentVisualSnapshot> {
    let mut out = Vec::with_capacity(count);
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
                let mut m = BTreeMap::new();
                let _ = m.insert("+1/+1".to_owned(), 2);
                (TapState::Untapped, SummoningSickness::Ready, m)
            }
        };
        let bonus = i32::from(idx % 4 == 3) * 2;
        out.push(PermanentVisualSnapshot {
            object_id: ObjectId(id),
            owner: PlayerId(1),
            controller: PlayerId(1),
            card_def_id: CardDefId("thopter_token".to_owned()),
            name: "Thopter Token".to_owned(),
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
            keywords: BTreeSet::from(["Flying".to_owned()]),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: None,
        });
    }
    out
}

fn build_showcase_four_player_seats() -> Vec<SeatSnapshotInput> {
    [
        (1u32, "Stelle", "#F4F1DE", true, true),
        (2u32, "Dan Heng", "#56B4E9", false, false),
        (3u32, "March 7th", "#FF7B6B", false, false),
        (4u32, "Welt", "#B8A2D4", false, false),
    ]
    .into_iter()
    .map(|(id, name, color, active, prio)| SeatSnapshotInput {
        player_id: PlayerId(id),
        display_name: name.to_owned(),
        life: 40,
        commander_damage_received: BTreeMap::new(),
        hand_count: 6,
        library_count: 82,
        graveyard_count: 4,
        mana_pool: ManaPoolSummary::default(),
        static_badges: Vec::new(),
        seat_color_hex: color.to_owned(),
        is_active_turn: active,
        has_priority: prio,
    })
    .collect()
}

fn build_showcase_four_player_arrows() -> Vec<TableArrow> {
    let mut arrows = Vec::new();
    let mut next_id = 1u64;
    for seat in 1u32..=4 {
        let target_seat = if seat == 4 { 1 } else { seat + 1 };
        for copy in 0..6u64 {
            let is_lethal = seat == 1 && copy == 0;
            arrows.push(TableArrow {
                arrow_id: next_id,
                kind: match copy % 4 {
                    0 => ArrowKind::AttackRed,
                    1 => ArrowKind::SpellTargetGold,
                    2 => ArrowKind::BlockCyan,
                    _ => ArrowKind::TriggerLinkPurple,
                },
                source_cluster_id: Some(u64::from(seat) * 100 + (copy % 2)),
                source_object_id: ObjectId(u64::from(seat) * 1_000 + copy),
                target_player_id: Some(PlayerId(target_seat)),
                target_object_id: None,
                count: 1,
                total_damage: if is_lethal { 42 } else { 3 },
                is_lethal,
                label: String::new(),
                is_highlighted: copy == 1,
            });
            next_id += 1;
        }
    }
    arrows
}

fn build_showcase_silhouettes() -> Vec<SummonSilhouetteInput> {
    vec![
        SummonSilhouetteInput {
            silhouette_id: 1,
            label: "Aeon Avatar".to_owned(),
            bounds: NormalizedRect::new(0.28, 0.20, 0.44, 0.56),
            requested_opacity: 0.95,
            requested_elevation: 1.2,
            is_priority_target: true,
        },
        SummonSilhouetteInput {
            silhouette_id: 2,
            label: "Hologram Guard".to_owned(),
            bounds: NormalizedRect::new(0.10, 0.42, 0.30, 0.34),
            requested_opacity: 0.85,
            requested_elevation: 0.9,
            is_priority_target: false,
        },
        SummonSilhouetteInput {
            silhouette_id: 3,
            label: "Outer Spire".to_owned(),
            bounds: NormalizedRect::new(0.82, 0.22, 0.14, 0.20),
            requested_opacity: 0.80,
            requested_elevation: 0.7,
            is_priority_target: false,
        },
    ]
}

fn build_showcase_combo_storm(count: usize) -> Vec<StackVisualEntry> {
    let mut entries = Vec::with_capacity(count);
    for idx in 0..count {
        let stack_id = u64::try_from(1_000 + count - idx).unwrap_or(1_000);
        let (card, label, target, dmg, life, draw) = if idx == 0 {
            ("counter_spell", "Counterspell", "stack:1027", 0, 0, 0)
        } else if idx <= 12 {
            ("storm_ping", "Astral Storm Ping", "player:2", 1, 0, 0)
        } else if idx <= 20 {
            ("soul_trigger", "Harmony Pulse", "player:1", 0, 2, 0)
        } else {
            ("archive_draw", "Express Insight", "player:1", 0, 0, 1)
        };
        entries.push(StackVisualEntry {
            stack_id,
            source_card_def: CardDefId(card.to_owned()),
            controller: PlayerId(1),
            ability_id: None,
            target_signature: target.to_owned(),
            label: label.to_owned(),
            estimated_damage: dmg,
            estimated_life_gain: life,
            estimated_cards_drawn: draw,
            seat_color_hex: "#56B4E9".to_owned(),
        });
    }
    entries
}
