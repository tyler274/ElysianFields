//! Integration tests for headless Beyond-Arena tabletop UX, clustering, stack compression,
//! 4p Commander layouts, hand fan geometry, phase strip, arrows, and hover inspector.

use std::collections::{BTreeMap, BTreeSet};

use ef_arena_table_ux::{
    AnimClipState, ArenaTableLayoutFrame, ArrowFilterMode, ArrowKind, Board3dBudget,
    CameraFocusTarget, CastZoneSource, CastabilityGlow, ClusterError, ClusterSplitRequest,
    CombatRole, DEFAULT_ARROW_AUTO_FILTER_THRESHOLD, DEFAULT_LOOP_BANNER_THRESHOLD,
    DEFAULT_MAX_HERO_3D_MODELS, DEFAULT_MAX_TOTAL_3D_ENTITIES, FullControlMode, HandCardInput,
    HoverInspectorInput, LoopAction, ManaPoolSummary, ModelCandidate, ModelLodTier,
    ModelPriorityKind, PeripheralCastDock, PeripheralCastItem, PermanentVisualSnapshot,
    SeatSnapshotInput, SfxCue, StackVisualEntry, StaticAbilityBadge, TACTICAL_GHOST_MAX_OPACITY,
    TableArrow, TableViewportMode, TacticalClarityMode, allocate_3d_model_budgets, build_arrow_set,
    build_battlefield_layout, build_hand_fan, build_hover_inspector, build_phase_strip,
    build_stack_overlay, cluster_permanents, compress_stack_lifo, format_arrow_label,
    format_count_badge, split_cluster, step_short_label,
};
use ef_arena_ux::ControlMode;
use ef_mtg_rules::{
    AbilityId, BeginningStep, CardDefId, Color, CombatStep, ManaPool, ManaUnit, ObjectId, Phase,
    PlayerId, SummoningSickness, TapState,
};

fn base_token(
    id: u64,
    controller: PlayerId,
    card_def: &str,
    name: &str,
) -> PermanentVisualSnapshot {
    PermanentVisualSnapshot {
        object_id: ObjectId(id),
        owner: controller,
        controller,
        card_def_id: CardDefId::new(card_def),
        name: name.to_owned(),
        is_token: true,
        is_commander: false,
        is_mythic: false,
        is_land: false,
        is_creature: true,
        tapped_state: TapState::Untapped,
        summoning_sickness: SummoningSickness::Ready,
        base_power: Some(1),
        base_toughness: Some(1),
        effective_power: Some(1),
        effective_toughness: Some(1),
        marked_damage: 0,
        counters: BTreeMap::new(),
        keywords: BTreeSet::new(),
        attachment_signature: Vec::new(),
        combat_role: CombatRole::Idle,
        path_aura_id: Some("propagation".to_owned()),
    }
}

fn make_seat(
    id: u32,
    name: &str,
    life: i32,
    badges: Vec<StaticAbilityBadge>,
    is_active_turn: bool,
    has_priority: bool,
) -> SeatSnapshotInput {
    let mut pool = ManaPool::default();
    pool.add(ManaUnit::Colored(Color::Blue), 2);
    pool.add(ManaUnit::Colorless, 1);
    SeatSnapshotInput {
        player_id: PlayerId(id),
        display_name: name.to_owned(),
        life,
        commander_damage_received: BTreeMap::from([(ObjectId(900), 7)]),
        hand_count: 5,
        library_count: 72,
        graveyard_count: 6,
        mana_pool: ManaPoolSummary::from_mana_pool(&pool),
        static_badges: badges,
        seat_color_hex: format!("#{:02x}66cc", (id * 60) % 255),
        is_active_turn,
        has_priority,
    }
}

fn make_trigger_entry(stack_id: u64, controller: PlayerId, target: &str) -> StackVisualEntry {
    StackVisualEntry {
        stack_id,
        source_card_def: CardDefId::new("scute_trigger_source"),
        controller,
        ability_id: Some(AbilityId(42)),
        target_signature: target.to_owned(),
        label: "Landfall / Token Trigger".to_owned(),
        estimated_damage: 1,
        estimated_life_gain: 0,
        estimated_cards_drawn: 0,
        seat_color_hex: "#e05555".to_owned(),
    }
}

#[test]
fn budget_allocator_enforces_priority_order_and_caps() {
    let candidates = vec![
        ModelCandidate {
            object_id: ObjectId(1),
            card_def_id: CardDefId::new("land_forest"),
            priority_kind: ModelPriorityKind::Land,
            is_top_of_stack: false,
            is_hovered_or_targeted: false,
            is_swarm_champion: false,
            anim_clip: AnimClipState::Idle,
            path_aura_id: None,
            power_hint: 0,
        },
        ModelCandidate {
            object_id: ObjectId(2),
            card_def_id: CardDefId::new("bear"),
            priority_kind: ModelPriorityKind::StandardCreature,
            is_top_of_stack: false,
            is_hovered_or_targeted: false,
            is_swarm_champion: false,
            anim_clip: AnimClipState::Idle,
            path_aura_id: None,
            power_hint: 2,
        },
        ModelCandidate {
            object_id: ObjectId(3),
            card_def_id: CardDefId::new("swarm_champ"),
            priority_kind: ModelPriorityKind::SwarmChampion,
            is_top_of_stack: false,
            is_hovered_or_targeted: false,
            is_swarm_champion: true,
            anim_clip: AnimClipState::Idle,
            path_aura_id: None,
            power_hint: 1,
        },
        ModelCandidate {
            object_id: ObjectId(4),
            card_def_id: CardDefId::new("targeted_doc"),
            priority_kind: ModelPriorityKind::HoveredOrTargeted,
            is_top_of_stack: false,
            is_hovered_or_targeted: true,
            is_swarm_champion: false,
            anim_clip: AnimClipState::TakeHit,
            path_aura_id: None,
            power_hint: 3,
        },
        ModelCandidate {
            object_id: ObjectId(5),
            card_def_id: CardDefId::new("attacker"),
            priority_kind: ModelPriorityKind::ActiveCombatant,
            is_top_of_stack: false,
            is_hovered_or_targeted: false,
            is_swarm_champion: false,
            anim_clip: AnimClipState::AttackStrike,
            path_aura_id: None,
            power_hint: 5,
        },
        ModelCandidate {
            object_id: ObjectId(6),
            card_def_id: CardDefId::new("mythic_spell"),
            priority_kind: ModelPriorityKind::MythicOrTopStack,
            is_top_of_stack: true,
            is_hovered_or_targeted: false,
            is_swarm_champion: false,
            anim_clip: AnimClipState::UltimateBurst,
            path_aura_id: None,
            power_hint: 6,
        },
        ModelCandidate {
            object_id: ObjectId(7),
            card_def_id: CardDefId::new("commander_prime"),
            priority_kind: ModelPriorityKind::Commander,
            is_top_of_stack: false,
            is_hovered_or_targeted: false,
            is_swarm_champion: false,
            anim_clip: AnimClipState::SummonEntry,
            path_aura_id: Some("harmony".to_owned()),
            power_hint: 4,
        },
    ];

    let budget = Board3dBudget {
        max_hero_3d_models: 2,
        max_total_3d_entities: 4,
    };
    let allocated =
        allocate_3d_model_budgets(&candidates, &budget, TacticalClarityMode::Cinematic3d);

    let ordered_ids: Vec<ObjectId> = allocated.iter().map(|m| m.object_id).collect();
    assert_eq!(
        ordered_ids,
        vec![
            ObjectId(7),
            ObjectId(6),
            ObjectId(5),
            ObjectId(4),
            ObjectId(3),
            ObjectId(2),
            ObjectId(1),
        ]
    );

    assert_eq!(allocated[0].lod_tier, ModelLodTier::Hero3dFull);
    assert!(allocated[0].cloth_hair_lod_active);
    assert_eq!(allocated[1].lod_tier, ModelLodTier::Hero3dFull);
    assert_eq!(allocated[2].lod_tier, ModelLodTier::HologramBust3d);
    assert_eq!(allocated[3].lod_tier, ModelLodTier::HologramBust3d);
    assert_eq!(allocated[4].lod_tier, ModelLodTier::TacticalCardSlab);
    assert_eq!(allocated[6].lod_tier, ModelLodTier::GhostSilhouette);

    let hero_count = allocated.iter().filter(|m| m.lod_tier.is_hero_3d()).count();
    let total_3d = allocated
        .iter()
        .filter(|m| m.lod_tier.is_3d_entity())
        .count();
    assert_eq!(hero_count, 2);
    assert_eq!(total_3d, 4);
}

#[test]
fn budget_allocator_tactical_flat_overlay_ghosts_all_meshes() {
    let candidates = vec![
        ModelCandidate {
            object_id: ObjectId(10),
            card_def_id: CardDefId::new("commander_a"),
            priority_kind: ModelPriorityKind::Commander,
            is_top_of_stack: true,
            is_hovered_or_targeted: true,
            is_swarm_champion: false,
            anim_clip: AnimClipState::UltimateBurst,
            path_aura_id: Some("erudition".to_owned()),
            power_hint: 8,
        },
        ModelCandidate {
            object_id: ObjectId(11),
            card_def_id: CardDefId::new("token_x"),
            priority_kind: ModelPriorityKind::SwarmChampion,
            is_top_of_stack: false,
            is_hovered_or_targeted: false,
            is_swarm_champion: true,
            anim_clip: AnimClipState::Idle,
            path_aura_id: None,
            power_hint: 1,
        },
    ];

    let allocated = allocate_3d_model_budgets(
        &candidates,
        &Board3dBudget::default(),
        TacticalClarityMode::TacticalFlatOverlay,
    );

    for model in allocated {
        assert_eq!(model.lod_tier, ModelLodTier::GhostSilhouette);
        assert!(model.mesh_opacity <= TACTICAL_GHOST_MAX_OPACITY);
        assert_eq!(model.elevation_scale, 0.0);
        assert!(!model.cloth_hair_lod_active);
    }
}

#[test]
fn clarity_mode_cycle_and_frame_toggle_restores_3d_lods() {
    assert_eq!(
        TacticalClarityMode::Cinematic3d.toggle_next(),
        TacticalClarityMode::CombatFocus3d
    );
    assert_eq!(
        TacticalClarityMode::CombatFocus3d.toggle_next(),
        TacticalClarityMode::TacticalFlatOverlay
    );
    assert_eq!(
        TacticalClarityMode::TacticalFlatOverlay.toggle_next(),
        TacticalClarityMode::Cinematic3d
    );

    let mut commander = base_token(1, PlayerId(1), "cmdr", "Commander");
    commander.is_commander = true;
    commander.is_token = false;
    let budget = Board3dBudget::default();
    let clusters = cluster_permanents(&[commander], &budget, TacticalClarityMode::Cinematic3d);
    let battlefield = build_battlefield_layout(
        PlayerId(1),
        &[make_seat(1, "Seat 1", 40, vec![], true, true)],
        &clusters,
        CameraFocusTarget::Overview,
    );

    let mut frame = ArenaTableLayoutFrame {
        clarity_mode: TacticalClarityMode::Cinematic3d,
        budget,
        clusters,
        stack_overlay: build_stack_overlay(&[]),
        battlefield,
        hand_fan: build_hand_fan(&[]),
        peripheral_dock: PeripheralCastDock::default(),
        phase_strip: build_phase_strip(
            Phase::PrecombatMain,
            PlayerId(1),
            &[],
            FullControlMode::Off,
            vec![],
            vec![],
        ),
        arrows: build_arrow_set(&[], ArrowFilterMode::AllActive, 6, None),
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    };

    assert_eq!(
        frame.clusters[0].champion_3d_model.lod_tier,
        ModelLodTier::Hero3dFull
    );
    frame.toggle_clarity_mode(); // CombatFocus3d
    assert_eq!(frame.clarity_mode, TacticalClarityMode::CombatFocus3d);
    frame.toggle_clarity_mode(); // TacticalFlatOverlay
    assert_eq!(
        frame.clusters[0].champion_3d_model.lod_tier,
        ModelLodTier::GhostSilhouette
    );
    assert!(frame.clusters[0].champion_3d_model.mesh_opacity <= TACTICAL_GHOST_MAX_OPACITY);
    assert_eq!(frame.clusters[0].champion_3d_model.elevation_scale, 0.0);

    frame.toggle_clarity_mode(); // Back to Cinematic3d
    assert_eq!(
        frame.clusters[0].champion_3d_model.lod_tier,
        ModelLodTier::Hero3dFull
    );
    assert_eq!(frame.active_sfx_cues.len(), 3);
    assert!(
        frame
            .active_sfx_cues
            .iter()
            .all(|cue| *cue == SfxCue::ClarityToggleWhoosh)
    );
}

#[test]
fn format_count_badge_handles_exact_scales() {
    assert_eq!(format_count_badge(1), "x1");
    assert_eq!(format_count_badge(12), "x12");
    assert_eq!(format_count_badge(999), "x999");
    assert_eq!(format_count_badge(1_000), "x1k");
    assert_eq!(format_count_badge(1_500), "x1.5k");
    assert_eq!(format_count_badge(12_000), "x12k");
    assert_eq!(format_count_badge(1_000_000), "x1M");
    assert_eq!(format_count_badge(2_500_000), "x2.5M");
    assert_eq!(format_count_badge(1_200_000_000), "x1.2B");
}

#[test]
fn clustering_merges_identical_tokens_and_splits_on_counters_damage_attachments_and_tap() {
    let p1 = PlayerId(1);
    let mut snaps = vec![
        base_token(1, p1, "insect_tok", "Scute Insect"),
        base_token(2, p1, "insect_tok", "Scute Insect"),
        base_token(3, p1, "insect_tok", "Scute Insect"),
    ];

    let mut with_counter = base_token(4, p1, "insect_tok", "Scute Insect");
    with_counter.counters.insert("+1/+1".to_owned(), 1);
    snaps.push(with_counter);

    let mut with_damage = base_token(5, p1, "insect_tok", "Scute Insect");
    with_damage.marked_damage = 1;
    snaps.push(with_damage);

    let mut with_equipment = base_token(6, p1, "insect_tok", "Scute Insect");
    with_equipment.attachment_signature = vec!["sword_of_feast".to_owned()];
    snaps.push(with_equipment);

    let mut tapped = base_token(7, p1, "insect_tok", "Scute Insect");
    tapped.tapped_state = TapState::Tapped;
    snaps.push(tapped);

    let mut sick = base_token(8, p1, "insect_tok", "Scute Insect");
    sick.summoning_sickness = SummoningSickness::Sick;
    snaps.push(sick);

    let mut buffed = base_token(9, p1, "insect_tok", "Scute Insect");
    buffed.effective_power = Some(3);
    buffed.effective_toughness = Some(3);
    snaps.push(buffed);

    let mut flying = base_token(10, p1, "insect_tok", "Scute Insect");
    flying.keywords.insert("flying".to_owned());
    snaps.push(flying);

    let mut attacking = base_token(11, p1, "insect_tok", "Scute Insect");
    attacking.combat_role = CombatRole::AttackingPlayer(PlayerId(2));
    snaps.push(attacking);

    let clusters = cluster_permanents(
        &snaps,
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    );

    assert_eq!(clusters.len(), 9);
    let total_count: u64 = clusters.iter().map(|c| c.count).sum();
    assert_eq!(total_count, 11);
    let main_cluster = clusters.iter().find(|c| c.count == 3).expect("group of 3");
    assert_eq!(main_cluster.badge_label, "x3");
}

#[test]
fn clustering_separates_commander_from_non_commander_copy() {
    let p1 = PlayerId(1);
    let mut commander = base_token(1, p1, "helm_cmdr", "Krenko");
    commander.is_token = false;
    commander.is_commander = true;

    let mut copy = base_token(2, p1, "helm_cmdr", "Krenko");
    copy.is_token = false;
    copy.is_commander = false;

    let clusters = cluster_permanents(
        &[commander, copy],
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    );
    assert_eq!(clusters.len(), 2);
    assert!(clusters.iter().any(|c| c.is_commander));
    assert!(clusters.iter().any(|c| !c.is_commander));
}

#[test]
fn split_cluster_exact_count_conservation_partial_and_full() {
    let p1 = PlayerId(1);
    let snaps: Vec<_> = (1..=20)
        .map(|id| base_token(id, p1, "insect_tok", "Insect"))
        .collect();
    let clusters = cluster_permanents(
        &snaps,
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    );
    assert_eq!(clusters.len(), 1);
    let orig_id = clusters[0].cluster_id;

    let split_once = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: orig_id,
            split_count: 12,
            new_role: CombatRole::AttackingPlayer(PlayerId(2)),
        },
    )
    .expect("valid partial split");

    assert_eq!(split_once.len(), 2);
    let remaining = &split_once[0];
    let attackers = &split_once[1];
    assert_eq!(remaining.count, 8);
    assert_eq!(remaining.badge_label, "x8");
    assert_eq!(attackers.count, 12);
    assert_eq!(attackers.badge_label, "x12");
    assert_eq!(
        remaining.count + attackers.count,
        20,
        "exact conservation k + (N - k) == N"
    );
    assert_eq!(
        attackers.signature.combat_role,
        CombatRole::AttackingPlayer(PlayerId(2))
    );
    assert_eq!(
        attackers.champion_3d_model.anim_clip,
        AnimClipState::AttackStrike
    );

    let full_reassign = split_cluster(
        &split_once,
        &ClusterSplitRequest {
            cluster_id: attackers.cluster_id,
            split_count: 12,
            new_role: CombatRole::AttackingPlayer(PlayerId(3)),
        },
    )
    .expect("valid full reassignment");

    assert_eq!(full_reassign.len(), 2);
    assert_eq!(
        full_reassign[1].signature.combat_role,
        CombatRole::AttackingPlayer(PlayerId(3))
    );
    assert_eq!(full_reassign.iter().map(|c| c.count).sum::<u64>(), 20);
}

#[test]
fn split_cluster_rejects_invalid_requests() {
    let snaps = vec![base_token(1, PlayerId(1), "goblin", "Goblin")];
    let clusters = cluster_permanents(
        &snaps,
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    );

    let missing = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: 999,
            split_count: 1,
            new_role: CombatRole::AttackingPlayer(PlayerId(2)),
        },
    );
    assert_eq!(
        missing,
        Err(ClusterError::ClusterNotFound { cluster_id: 999 })
    );

    let zero = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: clusters[0].cluster_id,
            split_count: 0,
            new_role: CombatRole::AttackingPlayer(PlayerId(2)),
        },
    );
    assert_eq!(
        zero,
        Err(ClusterError::InvalidSplitCount {
            cluster_id: clusters[0].cluster_id,
            requested: 0,
            available: 1,
        })
    );

    let overflow = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: clusters[0].cluster_id,
            split_count: 5,
            new_role: CombatRole::AttackingPlayer(PlayerId(2)),
        },
    );
    assert_eq!(
        overflow,
        Err(ClusterError::InvalidSplitCount {
            cluster_id: clusters[0].cluster_id,
            requested: 5,
            available: 1,
        })
    );
}

#[test]
fn stack_overlay_compresses_consecutive_identical_preserving_lifo_order() {
    let p1 = PlayerId(1);
    let entries = vec![
        make_trigger_entry(105, p1, "seat_2"),
        make_trigger_entry(104, p1, "seat_2"),
        make_trigger_entry(103, p1, "seat_3"),
        make_trigger_entry(102, p1, "seat_2"),
        make_trigger_entry(101, p1, "seat_2"),
    ];

    let overlay = build_stack_overlay(&entries);
    assert_eq!(overlay.total_raw_entries, 5);
    assert_eq!(overlay.clusters.len(), 3);
    assert_eq!(overlay.clusters[0].count, 2);
    assert_eq!(overlay.clusters[0].resolves_rank, 1);
    assert_eq!(overlay.clusters[0].cumulative_summary, "x2 -> 2 dmg");
    assert_eq!(overlay.clusters[1].count, 1);
    assert_eq!(overlay.clusters[1].resolves_rank, 2);
    assert_eq!(overlay.clusters[2].count, 2);
    assert_eq!(overlay.clusters[2].resolves_rank, 3);
    assert!(overlay.placements[0].z_order > overlay.placements[1].z_order);
    assert!(overlay.placements[1].z_order > overlay.placements[2].z_order);
}

#[test]
fn stack_overlay_emits_combo_loop_banner_and_expands_on_request() {
    let entries: Vec<_> = (1..=6)
        .rev()
        .map(|id| make_trigger_entry(id, PlayerId(1), "seat_2"))
        .collect();

    let collapsed = build_stack_overlay(&entries);
    assert_eq!(collapsed.clusters.len(), 1);
    assert_eq!(collapsed.placements.len(), 1);
    assert_eq!(collapsed.loop_banners.len(), 1);
    assert_eq!(collapsed.loop_banners[0].repetition_count, 6);
    assert_eq!(collapsed.loop_banners[0].cumulative_summary, "x6 -> 6 dmg");
    assert!(
        collapsed.loop_banners[0]
            .available_actions
            .contains(&LoopAction::ResolveAllIdentical)
    );
    assert!(
        collapsed.loop_banners[0]
            .available_actions
            .contains(&LoopAction::ShortcutIterations(6))
    );

    let expanded_ids = BTreeSet::from([collapsed.clusters[0].cluster_id]);
    let expanded = compress_stack_lifo(&entries, DEFAULT_LOOP_BANNER_THRESHOLD, &expanded_ids);
    assert!(expanded.is_expanded);
    assert_eq!(expanded.placements.len(), 6);
    assert_eq!(expanded.placements[0].stack_id, 6);
    assert_eq!(expanded.placements[5].stack_id, 1);
}

#[test]
fn layout_switches_between_duel_and_commander_adaptive_seats() {
    let duel = build_battlefield_layout(
        PlayerId(1),
        &[
            make_seat(1, "Alice", 20, vec![], true, true),
            make_seat(2, "Bob", 20, vec![], false, false),
        ],
        &[],
        CameraFocusTarget::CombatLane,
    );
    assert_eq!(duel.viewport_mode, TableViewportMode::Duel1v1Vertical);
    assert_eq!(duel.opponent_ribbons.len(), 1);

    let commander_6p = build_battlefield_layout(
        PlayerId(1),
        &[
            make_seat(1, "S1", 40, vec![], true, true),
            make_seat(2, "S2", 40, vec![], false, false),
            make_seat(3, "S3", 38, vec![], false, false),
            make_seat(4, "S4", 35, vec![], false, false),
            make_seat(5, "S5", 40, vec![], false, false),
            make_seat(6, "S6", 31, vec![], false, false),
        ],
        &[],
        CameraFocusTarget::Overview,
    );
    assert_eq!(
        commander_6p.viewport_mode,
        TableViewportMode::CommanderAdaptiveSeats
    );
    assert_eq!(commander_6p.opponent_ribbons.len(), 5);
    for pair in commander_6p.opponent_ribbons.windows(2) {
        assert!(pair[0].bounds.x + pair[0].bounds.width <= pair[1].bounds.x + 0.001);
    }
}

#[test]
fn layout_opponent_ribbons_carry_commander_damage_and_static_badges() {
    let badges = vec![
        StaticAbilityBadge::Tax,
        StaticAbilityBadge::RuleOfLaw,
        StaticAbilityBadge::NonbasicLandsAreMountains,
        StaticAbilityBadge::GraveyardHate,
        StaticAbilityBadge::Hexproof,
        StaticAbilityBadge::Goaded,
    ];
    let labels: Vec<String> = badges.iter().map(StaticAbilityBadge::short_label).collect();
    assert_eq!(labels, vec!["TAX", "ROL", "BM", "GY-HATE", "HX", "GOAD"]);

    let layout = build_battlefield_layout(
        PlayerId(1),
        &[
            make_seat(1, "Local", 40, vec![], true, true),
            make_seat(2, "TaxSeat", 33, badges, false, false),
        ],
        &[],
        CameraFocusTarget::ActiveSeat(PlayerId(2)),
    );
    let ribbon = &layout.opponent_ribbons[0];
    assert_eq!(ribbon.commander_damage_pips.get(&ObjectId(900)), Some(&7));
    assert_eq!(ribbon.static_badges.len(), 6);
    assert_eq!(ribbon.mana_pool.blue, 2);
    assert_eq!(ribbon.mana_pool.colorless, 1);
    assert_eq!(ribbon.mana_pool.total(), 3);
}

#[test]
fn layout_groups_lands_by_color_and_splits_creature_vs_back_row() {
    let p1 = PlayerId(1);
    let mut forest = base_token(1, p1, "basic_forest", "Forest");
    forest.is_token = false;
    forest.is_land = true;
    forest.is_creature = false;
    forest.effective_power = None;
    forest.effective_toughness = None;

    let mut island = base_token(2, p1, "basic_island", "Island");
    island.is_token = false;
    island.is_land = true;
    island.is_creature = false;
    island.effective_power = None;
    island.effective_toughness = None;

    let mut sol_ring = base_token(3, p1, "sol_ring", "Sol Ring");
    sol_ring.is_token = false;
    sol_ring.is_creature = false;
    sol_ring.effective_power = None;
    sol_ring.effective_toughness = None;

    let creature = base_token(4, p1, "llanowar_elf", "Llanowar Elves");

    let clusters = cluster_permanents(
        &[forest, island, sol_ring, creature],
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    );
    let layout = build_battlefield_layout(
        p1,
        &[make_seat(1, "Local", 40, vec![], true, true)],
        &clusters,
        CameraFocusTarget::Overview,
    );

    assert_eq!(layout.land_groups.len(), 2);
    assert_eq!(layout.creature_front_row_ids.len(), 1);
    assert_eq!(layout.noncreature_back_row_ids.len(), 1);
}

#[test]
fn hand_fan_computes_symmetric_arc_and_detaches_hovered_card() {
    let cards = vec![
        HandCardInput {
            object_id: ObjectId(1),
            card_def_id: CardDefId::new("c1"),
            title: "Sol Ring".to_owned(),
            mana_cost_label: "{1}".to_owned(),
            glow: CastabilityGlow::CastableNowBlue,
            is_hovered: false,
        },
        HandCardInput {
            object_id: ObjectId(2),
            card_def_id: CardDefId::new("c2"),
            title: "Counterspell".to_owned(),
            mana_cost_label: "{U}{U}".to_owned(),
            glow: CastabilityGlow::CastableWithAutoTapCyan,
            is_hovered: true,
        },
        HandCardInput {
            object_id: ObjectId(3),
            card_def_id: CardDefId::new("c3"),
            title: "Craterhoof".to_owned(),
            mana_cost_label: "{5}{G}{G}{G}".to_owned(),
            glow: CastabilityGlow::ManaShortAmber,
            is_hovered: false,
        },
    ];

    let fan = build_hand_fan(&cards);
    assert_eq!(fan.slots.len(), 3);
    assert_eq!(fan.hovered_object_id, Some(ObjectId(2)));
    assert!(fan.slots[0].rotation_deg < 0.0);
    assert!(fan.slots[2].rotation_deg > 0.0);
    assert_eq!(fan.slots[1].rotation_deg, 0.0);
    assert!(fan.slots[1].is_hovered_detached);
    assert!(fan.slots[1].y < fan.slots[0].y);
    assert!(fan.slots[1].z_order > fan.slots[2].z_order);

    let dock = PeripheralCastDock {
        items: vec![PeripheralCastItem {
            object_id: ObjectId(99),
            card_def_id: CardDefId::new("cmdr"),
            title: "Commander".to_owned(),
            source: CastZoneSource::CommandZone,
            glow: CastabilityGlow::CastableWithAutoTapCyan,
            commander_tax: 2,
        }],
        ..PeripheralCastDock::default()
    };
    assert_eq!(dock.items[0].source, CastZoneSource::CommandZone);
    assert_eq!(dock.items[0].commander_tax, 2);
}

#[test]
fn phase_strip_contains_all_12_steps_stop_pips_and_full_control_bridge() {
    let mut strip = build_phase_strip(
        Phase::Combat(CombatStep::DeclareAttackers),
        PlayerId(1),
        &[(PlayerId(2), Phase::Ending(ef_mtg_rules::EndingStep::End))],
        FullControlMode::from_hotkeys(true, false),
        vec![ObjectId(50), ObjectId(51)],
        vec![],
    );

    assert_eq!(strip.steps.len(), 12);
    assert_eq!(
        step_short_label(Phase::Beginning(BeginningStep::Untap)),
        "UT"
    );
    assert_eq!(strip.full_control, FullControlMode::SingleTurnCtrl);
    assert_eq!(
        strip.full_control.to_control_mode(),
        ControlMode::FullControl
    );
    assert!(
        strip
            .steps
            .iter()
            .find(|s| s.step == Phase::Combat(CombatStep::DeclareAttackers))
            .expect("DA step")
            .is_active
    );

    strip.toggle_stop(PlayerId(1), Phase::PrecombatMain);
    assert!(strip.is_stop_enabled(PlayerId(1), Phase::PrecombatMain));
    strip.queue_manual_pre_tap(ObjectId(60));
    assert_eq!(strip.manual_pre_tap_queue, vec![ObjectId(60)]);

    let config = strip.to_priority_stop_config(PlayerId(1));
    assert_eq!(config.control_mode, ControlMode::FullControl);
    assert!(config.own_turn_stops.contains(&Phase::PrecombatMain));
    assert!(
        config
            .opponent_turn_stops
            .contains(&Phase::Ending(ef_mtg_rules::EndingStep::End))
    );

    assert_eq!(
        FullControlMode::from_hotkeys(true, true),
        FullControlMode::PermanentCtrlShift
    );
    assert_eq!(
        FullControlMode::from_hotkeys(false, false).to_control_mode(),
        ControlMode::SmartPass
    );
}

#[test]
fn arrow_set_bundles_labels_and_auto_filters_above_threshold() {
    let label = format_arrow_label(12, "Seat 2", 36, true);
    assert_eq!(label, "x12 -> Seat 2 | 36 dmg [LETHAL]");

    let arrows: Vec<TableArrow> = (1..=8)
        .map(|i| TableArrow {
            arrow_id: i,
            kind: if i % 2 == 0 {
                ArrowKind::AttackRed
            } else {
                ArrowKind::TriggerLinkPurple
            },
            source_cluster_id: Some(100 + i),
            source_object_id: ObjectId(100 + i),
            target_player_id: Some(PlayerId(2)),
            target_object_id: None,
            count: if i == 2 { 12 } else { 1 },
            total_damage: if i == 2 { 36 } else { 1 },
            is_lethal: i == 2,
            label: if i == 2 {
                label.clone()
            } else {
                format_arrow_label(1, "Seat 2", 1, false)
            },
            is_highlighted: i == 5,
        })
        .collect();

    let filtered = build_arrow_set(
        &arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    assert_eq!(
        filtered.effective_filter_mode,
        ArrowFilterMode::HoveredOrActiveOnly
    );
    assert_eq!(filtered.total_unfiltered_count, 8);
    assert_eq!(filtered.visible_arrows.len(), 2); // highlighted #5 + lethal #2
    assert_eq!(filtered.hidden_count, 6);

    let combat_only = build_arrow_set(&arrows, ArrowFilterMode::CombatOnly, 20, None);
    assert_eq!(
        combat_only.effective_filter_mode,
        ArrowFilterMode::CombatOnly
    );
    assert_eq!(combat_only.visible_arrows.len(), 4);
}

#[test]
fn hover_inspector_diffs_layer_modified_keywords_and_stats() {
    let model = allocate_3d_model_budgets(
        &[ModelCandidate {
            object_id: ObjectId(77),
            card_def_id: CardDefId::new("golem"),
            priority_kind: ModelPriorityKind::HoveredOrTargeted,
            is_top_of_stack: false,
            is_hovered_or_targeted: true,
            is_swarm_champion: false,
            anim_clip: AnimClipState::Idle,
            path_aura_id: Some("preservation".to_owned()),
            power_hint: 5,
        }],
        &Board3dBudget::default(),
        TacticalClarityMode::Cinematic3d,
    )
    .into_iter()
    .next()
    .expect("model");

    let inspector = build_hover_inspector(HoverInspectorInput {
        object_id: ObjectId(77),
        card_def_id: CardDefId::new("golem"),
        name: "Clockwork Golem".to_owned(),
        base_power: Some(3),
        base_toughness: Some(3),
        effective_power: Some(5),
        effective_toughness: Some(6),
        base_keywords: BTreeSet::from(["defender".to_owned(), "vigilance".to_owned()]),
        effective_keywords: BTreeSet::from([
            "vigilance".to_owned(),
            "trample".to_owned(),
            "flying".to_owned(),
        ]),
        counters: BTreeMap::from([("+1/+1".to_owned(), 2)]),
        commander_tax: 4,
        active_sfx_cue: Some(SfxCue::CreatureHeavyThud),
        active_model_state: model,
    });

    assert_eq!(inspector.base_power, Some(3));
    assert_eq!(inspector.effective_power, Some(5));
    assert_eq!(inspector.effective_toughness, Some(6));
    assert_eq!(
        inspector.added_keywords,
        BTreeSet::from(["flying".to_owned(), "trample".to_owned()])
    );
    assert_eq!(
        inspector.removed_keywords,
        BTreeSet::from(["defender".to_owned()])
    );
    assert_eq!(inspector.commander_tax, 4);
    assert_eq!(inspector.active_sfx_cue, Some(SfxCue::CreatureHeavyThud));
}

#[test]
fn stress_test_1000_scute_tokens_40_combo_triggers_4p_commander() {
    let p1 = PlayerId(1);
    let mut snapshots = Vec::with_capacity(1_040);

    // 4 Commanders + 16 lands + 1,000 Scute Swarm tokens (2 with counters, 1 with equipment)
    for seat in 1..=4u32 {
        let mut cmdr = base_token(
            u64::from(seat),
            PlayerId(seat),
            &format!("cmdr_{seat}"),
            "Cmdr",
        );
        cmdr.is_token = false;
        cmdr.is_commander = true;
        cmdr.is_mythic = true;
        snapshots.push(cmdr);
    }

    for i in 0..16u64 {
        let owner = PlayerId(((i % 4) + 1) as u32);
        let mut land = base_token(10 + i, owner, "forest", "Forest");
        land.is_token = false;
        land.is_land = true;
        land.is_creature = false;
        land.effective_power = None;
        land.effective_toughness = None;
        snapshots.push(land);
    }

    for i in 0..1_000u64 {
        let mut tok = base_token(1_000 + i, p1, "scute_swarm_tok", "Scute Swarm");
        if i == 100 || i == 200 {
            tok.counters.insert("+1/+1".to_owned(), 2);
        } else if i == 300 {
            tok.attachment_signature = vec!["skullclamp".to_owned()];
        }
        snapshots.push(tok);
    }

    let budget = Board3dBudget::default();
    let clusters = cluster_permanents(&snapshots, &budget, TacticalClarityMode::Cinematic3d);

    let hero_3d_count = clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_hero_3d())
        .count();
    let total_3d_entities = clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_3d_entity())
        .count();

    assert!(hero_3d_count <= DEFAULT_MAX_HERO_3D_MODELS);
    assert!(total_3d_entities <= DEFAULT_MAX_TOTAL_3D_ENTITIES);

    let total_tokens: u64 = clusters
        .iter()
        .filter(|c| c.signature.card_def_id.as_str() == "scute_swarm_tok")
        .map(|c| c.count)
        .sum();
    assert_eq!(total_tokens, 1_000);

    // Scute Swarm tokens split into 3 clusters: 997 plain, 2 with +1/+1 counters, 1 with skullclamp
    let scute_clusters: Vec<_> = clusters
        .iter()
        .filter(|c| c.signature.card_def_id.as_str() == "scute_swarm_tok")
        .collect();
    assert_eq!(scute_clusters.len(), 3);
    assert!(scute_clusters.iter().any(|c| c.count == 997));
    assert!(scute_clusters.iter().any(|c| c.count == 2));
    assert!(scute_clusters.iter().any(|c| c.count == 1));

    // 40 identical stacked combo triggers collapse into 1 cluster + ComboLoopBanner
    let triggers: Vec<_> = (1..=40u64)
        .rev()
        .map(|id| make_trigger_entry(id, p1, "seat_2"))
        .collect();
    let stack_overlay = build_stack_overlay(&triggers);
    assert_eq!(stack_overlay.total_raw_entries, 40);
    assert_eq!(stack_overlay.clusters.len(), 1);
    assert_eq!(stack_overlay.clusters[0].count, 40);
    assert_eq!(
        stack_overlay.clusters[0].cumulative_summary,
        "x40 -> 40 dmg"
    );
    assert_eq!(stack_overlay.loop_banners.len(), 1);
    assert_eq!(stack_overlay.loop_banners[0].repetition_count, 40);

    // Split 400 tokens to attack Seat 2 while conserving exact total count (400 + 597 = 997)
    let plain_cluster_id = scute_clusters
        .iter()
        .find(|c| c.count == 997)
        .expect("997 plain tokens")
        .cluster_id;
    let after_split = split_cluster(
        &clusters,
        &ClusterSplitRequest {
            cluster_id: plain_cluster_id,
            split_count: 400,
            new_role: CombatRole::AttackingPlayer(PlayerId(2)),
        },
    )
    .expect("split 400 attackers");
    let post_split_scutes: u64 = after_split
        .iter()
        .filter(|c| c.signature.card_def_id.as_str() == "scute_swarm_tok")
        .map(|c| c.count)
        .sum();
    assert_eq!(post_split_scutes, 1_000);

    // 4p Commander adaptive layout + auto-filtered zero-spaghetti arrow set
    let battlefield = build_battlefield_layout(
        p1,
        &[
            make_seat(1, "You", 40, vec![], true, true),
            make_seat(2, "Seat 2", 34, vec![StaticAbilityBadge::Tax], false, false),
            make_seat(
                3,
                "Seat 3",
                40,
                vec![StaticAbilityBadge::RuleOfLaw],
                false,
                false,
            ),
            make_seat(
                4,
                "Seat 4",
                29,
                vec![StaticAbilityBadge::GraveyardHate],
                false,
                false,
            ),
        ],
        &after_split,
        CameraFocusTarget::CombatLane,
    );
    assert_eq!(
        battlefield.viewport_mode,
        TableViewportMode::CommanderAdaptiveSeats
    );
    assert_eq!(battlefield.opponent_ribbons.len(), 3);

    let arrows: Vec<_> = (1..=12u64)
        .map(|i| TableArrow {
            arrow_id: i,
            kind: ArrowKind::AttackRed,
            source_cluster_id: Some(i),
            source_object_id: ObjectId(i),
            target_player_id: Some(PlayerId(2)),
            target_object_id: None,
            count: if i == 1 { 400 } else { 1 },
            total_damage: if i == 1 { 400 } else { 2 },
            is_lethal: i == 1,
            label: if i == 1 {
                format_arrow_label(400, "Seat 2", 400, true)
            } else {
                format_arrow_label(1, "Seat 2", 2, false)
            },
            is_highlighted: false,
        })
        .collect();
    let arrow_set = build_arrow_set(
        &arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    assert_eq!(
        arrow_set.effective_filter_mode,
        ArrowFilterMode::HoveredOrActiveOnly
    );
    assert_eq!(arrow_set.visible_arrows.len(), 1);
    assert_eq!(
        arrow_set.visible_arrows[0].label,
        "x400 -> Seat 2 | 400 dmg [LETHAL]"
    );

    let frame = ArenaTableLayoutFrame {
        clarity_mode: TacticalClarityMode::Cinematic3d,
        budget,
        clusters: after_split,
        stack_overlay,
        battlefield,
        hand_fan: build_hand_fan(&[]),
        peripheral_dock: PeripheralCastDock::default(),
        phase_strip: build_phase_strip(
            Phase::Combat(CombatStep::DeclareAttackers),
            p1,
            &[],
            FullControlMode::Off,
            vec![],
            vec![],
        ),
        arrows: arrow_set,
        hover_inspector: None,
        active_sfx_cues: vec![SfxCue::SwarmSplitClick],
    };

    let json = serde_json::to_string(&frame).expect("serialize frame");
    let decoded: ArenaTableLayoutFrame = serde_json::from_str(&json).expect("deserialize frame");
    assert_eq!(decoded.stack_overlay.total_raw_entries, 40);
    assert_eq!(decoded.arrows.visible_arrows.len(), 1);
}
