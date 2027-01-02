use super::*;

pub(super) fn handle_parse_decklist_and_mulligan(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let format_raw = opt_str(map, "format")?.unwrap_or("standard");
    let format = parse_deck_format_arg(format_raw)?;
    let raw_text = match opt_str(map, "decklist_text")? {
        Some(text) => text,
        None => match format {
            DeckFormat::Commander100 => SAMPLE_COMMANDER_DECKLIST,
            _ => SAMPLE_STANDARD_DECKLIST,
        },
    };
    let seed = opt_u64(map, "seed", DEFAULT_DECK_MULLIGAN_SEED)?;
    let mulligans = usize::try_from(opt_u64(map, "mulligans", 1)?).unwrap_or(1);
    let default_free_first = format == DeckFormat::Commander100;
    let free_first = opt_bool(map, "free_first_mulligan", default_free_first)?;
    let perform_swap = opt_bool(map, "perform_sideboard_swap", true)?;

    let deck = parse_decklist(raw_text)?;
    let exported = export_decklist(&deck);
    let reparsed = parse_decklist(&exported)?;
    let round_trip_lossless = reparsed == deck;

    let catalog = build_deckbuilder_sample_catalog();
    let legality = validate_deck_legality(&deck, format, &catalog);
    let analytics = compute_deck_analytics(&deck, &catalog);

    let library_cards = expand_mainboard_names(&deck);
    let mut mulligan = LondonMulliganState::new(library_cards, seed, free_first);
    let _ = mulligan.draw_opening_hand()?;
    for _ in 0..mulligans {
        let _ = mulligan.mulligan()?;
    }
    let required_bottom = mulligan.required_bottom_count();
    let bottom_indices: Vec<usize> = (0..required_bottom).collect();
    let kept = mulligan.keep(&bottom_indices)?;

    let (swap_performed, swap_passed, swap_detail) =
        if perform_swap && format != DeckFormat::Commander100 && !deck.sideboard.is_empty() {
            let out_card = match opt_str(map, "sideboard_out")? {
                Some(name) => name.to_owned(),
                None => deck
                    .deck
                    .first()
                    .map(|e| e.name.clone())
                    .unwrap_or_default(),
            };
            let in_card = match opt_str(map, "sideboard_in")? {
                Some(name) => name.to_owned(),
                None => deck
                    .sideboard
                    .first()
                    .map(|e| e.name.clone())
                    .unwrap_or_default(),
            };
            let swap = SideboardSwap {
                out_main: vec![out_card.clone()],
                in_sideboard: vec![in_card.clone()],
            };
            let min_main = if format == DeckFormat::Limited40 {
                40
            } else {
                60
            };
            let max_side = 15;
            let swapped = apply_sideboard_swap(&deck, &swap, min_main, max_side)?;
            let conserved = swapped.mainboard_count() + swapped.sideboard_count()
                == deck.mainboard_count() + deck.sideboard_count();
            (
                true,
                conserved,
                json!({
                    "out_main": swap.out_main,
                    "in_sideboard": swap.in_sideboard,
                    "pre_mainboard": deck.mainboard_count(),
                    "post_mainboard": swapped.mainboard_count(),
                    "pre_sideboard": deck.sideboard_count(),
                    "post_sideboard": swapped.sideboard_count(),
                    "pool_conserved": conserved,
                }),
            )
        } else {
            (false, true, json!({ "skipped": true }))
        };

    let passed = round_trip_lossless && legality.is_legal && swap_passed;

    Ok(json!({
        "passed": passed,
        "format": format,
        "round_trip_lossless": round_trip_lossless,
        "commander_count": deck.commander_count(),
        "mainboard_count": deck.mainboard_count(),
        "sideboard_count": deck.sideboard_count(),
        "legality": legality,
        "analytics": analytics,
        "mulligan": {
            "seed": seed,
            "free_first_mulligan": free_first,
            "mulligans_taken": kept.mulligans_taken,
            "required_bottom_count": required_bottom,
            "opening_hand": kept.hand,
            "bottomed_cards": kept.bottomed_cards,
            "kept_hand_size": kept.hand.len(),
            "library_remaining": kept.library.len(),
        },
        "sideboard_swap_performed": swap_performed,
        "sideboard_swap": swap_detail,
    }))
}

pub(super) fn build_arena_table_layout_frame(
    is_commander_4p: bool,
    clarity_mode: TacticalClarityMode,
    token_swarm_stress: bool,
    token_count: usize,
    stacked_triggers: usize,
    budget: Board3dBudget,
) -> (ArenaTableLayoutFrame, u64) {
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    let mut snapshots = Vec::new();
    let mut next_oid = 1u64;

    // Commanders and key permanents for priority ordering.
    let commander_count = if is_commander_4p { 4 } else { 1 };
    for seat_idx in 0..commander_count {
        let owner = PlayerId(u32::try_from(seat_idx).unwrap_or(0) + 1);
        snapshots.push(PermanentVisualSnapshot {
            object_id: ObjectId(next_oid),
            owner,
            controller: owner,
            card_def_id: CardDefId::new(format!("cmd-seat-{}", owner.0)),
            name: format!("Commander Seat {}", owner.0),
            is_token: false,
            is_commander: true,
            is_mythic: true,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(4),
            base_toughness: Some(4),
            effective_power: Some(5),
            effective_toughness: Some(5),
            marked_damage: 0,
            counters: BTreeMap::from([("+1/+1".to_owned(), 1)]),
            keywords: BTreeSet::from(["Flying".to_owned(), "Vigilance".to_owned()]),
            attachment_signature: Vec::new(),
            combat_role: if seat_idx == 0 {
                CombatRole::AttackingPlayer(p2)
            } else {
                CombatRole::Idle
            },
            path_aura_id: Some("harmony".to_owned()),
        });
        next_oid += 1;
    }

    // Optional extreme token swarm stress (1,000+ identical tokens + counter outlier).
    if token_swarm_stress && token_count > 0 {
        for idx in 0..token_count {
            let mut counters = BTreeMap::new();
            let role = if idx < 12 {
                CombatRole::AttackingPlayer(p2)
            } else {
                CombatRole::Idle
            };
            if idx == token_count - 1 {
                let _ = counters.insert("+1/+1".to_owned(), 1);
            }
            snapshots.push(PermanentVisualSnapshot {
                object_id: ObjectId(next_oid),
                owner: p1,
                controller: p1,
                card_def_id: CardDefId::new("scute-swarm-token"),
                name: "Insect Token".to_owned(),
                is_token: true,
                is_commander: false,
                is_mythic: false,
                is_land: false,
                is_creature: true,
                tapped_state: if idx < 12 {
                    TapState::Tapped
                } else {
                    TapState::Untapped
                },
                summoning_sickness: SummoningSickness::Ready,
                base_power: Some(1),
                base_toughness: Some(1),
                effective_power: Some(if counters.is_empty() { 1 } else { 2 }),
                effective_toughness: Some(if counters.is_empty() { 1 } else { 2 }),
                marked_damage: 0,
                counters,
                keywords: BTreeSet::new(),
                attachment_signature: Vec::new(),
                combat_role: role,
                path_aura_id: Some("abundance".to_owned()),
            });
            next_oid += 1;
        }
    }

    let clusters = cluster_permanents(&snapshots, &budget, clarity_mode);

    let stack_entries: Vec<StackVisualEntry> = if token_swarm_stress && stacked_triggers > 0 {
        (0..stacked_triggers)
            .map(|idx| StackVisualEntry {
                stack_id: (idx as u64) + 1,
                source_card_def: CardDefId::new("impact-tremors"),
                controller: p1,
                ability_id: Some(AbilityId(1)),
                target_signature: "all_opponents".to_owned(),
                label: "Impact Trigger".to_owned(),
                estimated_damage: 1,
                estimated_life_gain: 0,
                estimated_cards_drawn: 0,
                seat_color_hex: "#3B82F6".to_owned(),
            })
            .collect()
    } else {
        Vec::new()
    };
    let stack_overlay = build_stack_overlay(&stack_entries);

    let seat_ids = if is_commander_4p {
        vec![p1, p2, p3, p4]
    } else {
        vec![p1, p2]
    };
    let seat_colors = ["#3B82F6", "#EF4444", "#10B981", "#F59E0B"];
    let seats: Vec<SeatSnapshotInput> = seat_ids
        .iter()
        .enumerate()
        .map(|(idx, &pid)| SeatSnapshotInput {
            player_id: pid,
            display_name: format!("Seat {}", pid.0),
            life: if is_commander_4p { 40 } else { 20 },
            commander_damage_received: BTreeMap::new(),
            hand_count: 5,
            library_count: 50,
            graveyard_count: 2,
            mana_pool: ManaPoolSummary::default(),
            static_badges: if idx == 1 {
                vec![StaticAbilityBadge::Tax, StaticAbilityBadge::RuleOfLaw]
            } else {
                Vec::new()
            },
            seat_color_hex: seat_colors[idx].to_owned(),
            is_active_turn: pid == p1,
            has_priority: pid == p1,
        })
        .collect();
    let battlefield = build_battlefield_layout(p1, &seats, &clusters, CameraFocusTarget::Overview);

    let hand_fan = build_hand_fan(&[
        HandCardInput {
            object_id: ObjectId(9001),
            card_def_id: CardDefId::new("bolt"),
            title: "Lightning Bolt".to_owned(),
            mana_cost_label: "{R}".to_owned(),
            glow: CastabilityGlow::CastableNowBlue,
            is_hovered: true,
        },
        HandCardInput {
            object_id: ObjectId(9002),
            card_def_id: CardDefId::new("guide"),
            title: "Astral Guide".to_owned(),
            mana_cost_label: "{2}{W}".to_owned(),
            glow: CastabilityGlow::CastableWithAutoTapCyan,
            is_hovered: false,
        },
    ]);
    let phase_strip = build_phase_strip(
        StepOrPhase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
        p1,
        &[(
            p1,
            StepOrPhase::Combat(ef_mtg_rules::CombatStep::DeclareAttackers),
        )],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );

    // Emit 8 arrows when stress is enabled so auto-filter (> 6) activates deterministically.
    let arrow_count = if token_swarm_stress { 8 } else { 2 };
    let raw_arrows: Vec<TableArrow> = (0..arrow_count)
        .map(|idx| {
            let is_lethal = idx == 0;
            TableArrow {
                arrow_id: (idx as u64) + 1,
                kind: if idx % 2 == 0 {
                    ArrowKind::AttackRed
                } else {
                    ArrowKind::TriggerLinkPurple
                },
                source_cluster_id: clusters
                    .get(idx % clusters.len().max(1))
                    .map(|c| c.cluster_id),
                source_object_id: ObjectId((idx as u64) + 1),
                target_player_id: Some(p2),
                target_object_id: None,
                count: if idx == 0 { 12 } else { 1 },
                total_damage: if idx == 0 { 36 } else { 1 },
                is_lethal,
                label: format_arrow_label(
                    if idx == 0 { 12 } else { 1 },
                    "Seat 2",
                    if idx == 0 { 36 } else { 1 },
                    is_lethal,
                ),
                is_highlighted: idx == 0,
            }
        })
        .collect();
    let arrows = build_arrow_set(
        &raw_arrows,
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        Some(1),
    );

    let hover_inspector = clusters.first().map(|c| {
        build_hover_inspector(HoverInspectorInput {
            object_id: c.representative_id,
            card_def_id: c.signature.card_def_id.clone(),
            name: c.display_name.clone(),
            base_power: Some(4),
            base_toughness: Some(4),
            effective_power: c.signature.effective_power,
            effective_toughness: c.signature.effective_toughness,
            base_keywords: BTreeSet::from(["Flying".to_owned()]),
            effective_keywords: c.signature.keywords.clone(),
            counters: c.signature.counters.clone(),
            commander_tax: 2,
            active_sfx_cue: Some(SfxCue::CommanderVoiceLine),
            active_model_state: c.champion_3d_model.clone(),
        })
    });

    let frame = ArenaTableLayoutFrame {
        clarity_mode,
        budget,
        clusters,
        stack_overlay,
        battlefield,
        hand_fan,
        peripheral_dock: ef_arena_table_ux::PeripheralCastDock::default(),
        phase_strip,
        arrows,
        hover_inspector,
        active_sfx_cues: vec![SfxCue::TriggerChime],
    };
    let encoded = serde_json::to_vec(&frame).unwrap_or_default();
    let digest = fnv1a_64(&encoded);
    (frame, digest)
}

pub(super) fn handle_render_arena_table_layout(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let mode_raw = opt_str(map, "mode")?.unwrap_or("4p-commander");
    let is_commander_4p = match mode_raw.trim().to_ascii_lowercase().as_str() {
        "4p-commander" | "commander" | "4p" => true,
        "1v1" | "duel" | "2p" => false,
        other => {
            return Err(EngineMcpError::InvalidParams(format!(
                "invalid mode '{other}' (expected '1v1' or '4p-commander')"
            )));
        }
    };
    let clarity_mode =
        parse_clarity_mode_arg(opt_str(map, "clarity_mode")?.unwrap_or("cinematic_3d"))?;
    let token_swarm_stress = opt_bool(map, "token_swarm_stress", true)?;
    let token_count = usize::try_from(opt_u64(
        map,
        "token_count",
        DEFAULT_STRESS_TOKEN_COUNT as u64,
    )?)
    .unwrap_or(DEFAULT_STRESS_TOKEN_COUNT);
    let stacked_triggers = usize::try_from(opt_u64(
        map,
        "stacked_triggers",
        DEFAULT_STRESS_TRIGGER_COUNT as u64,
    )?)
    .unwrap_or(DEFAULT_STRESS_TRIGGER_COUNT);
    let max_hero_3d_models = usize::try_from(opt_u64(
        map,
        "max_hero_3d_models",
        DEFAULT_MAX_HERO_3D_MODELS as u64,
    )?)
    .unwrap_or(DEFAULT_MAX_HERO_3D_MODELS);
    let max_total_3d_entities = usize::try_from(opt_u64(
        map,
        "max_total_3d_entities",
        DEFAULT_MAX_TOTAL_3D_ENTITIES as u64,
    )?)
    .unwrap_or(DEFAULT_MAX_TOTAL_3D_ENTITIES);

    let budget = Board3dBudget {
        max_hero_3d_models,
        max_total_3d_entities,
    };
    let (frame, frame_digest) = build_arena_table_layout_frame(
        is_commander_4p,
        clarity_mode,
        token_swarm_stress,
        token_count,
        stacked_triggers,
        budget,
    );

    let hero_3d_count = frame
        .clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_hero_3d())
        .count();
    let total_3d_entities = frame
        .clusters
        .iter()
        .filter(|c| c.champion_3d_model.lod_tier.is_3d_entity())
        .count();
    let budget_respected = hero_3d_count <= budget.max_hero_3d_models
        && total_3d_entities <= budget.max_total_3d_entities;
    let total_permanent_count: u64 = frame.clusters.iter().map(|c| c.count).sum();
    let expected_commanders = if is_commander_4p { 4u64 } else { 1u64 };
    let expected_total = expected_commanders
        + if token_swarm_stress {
            token_count as u64
        } else {
            0
        };
    let token_count_conserved = total_permanent_count == expected_total;

    let ghost_all_flat_ok = if clarity_mode == TacticalClarityMode::TacticalFlatOverlay {
        frame.clusters.iter().all(|c| {
            c.champion_3d_model.lod_tier == ModelLodTier::GhostSilhouette
                && c.champion_3d_model.mesh_opacity <= 0.25
                && c.champion_3d_model.elevation_scale == 0.0
        })
    } else {
        true
    };

    let arrow_auto_filtered = if token_swarm_stress {
        frame.arrows.effective_filter_mode == ArrowFilterMode::HoveredOrActiveOnly
            && frame.arrows.hidden_count > 0
    } else {
        true
    };

    let passed =
        budget_respected && token_count_conserved && ghost_all_flat_ok && arrow_auto_filtered;

    Ok(json!({
        "passed": passed,
        "viewport_mode": frame.battlefield.viewport_mode,
        "clarity_mode": frame.clarity_mode,
        "budget": budget,
        "hero_3d_count": hero_3d_count,
        "total_3d_entities": total_3d_entities,
        "budget_respected": budget_respected,
        "total_permanent_count": total_permanent_count,
        "cluster_count": frame.clusters.len(),
        "token_count_conserved": token_count_conserved,
        "stack_raw_entries": frame.stack_overlay.total_raw_entries,
        "stack_cluster_count": frame.stack_overlay.clusters.len(),
        "loop_banner_count": frame.stack_overlay.loop_banners.len(),
        "loop_banners": frame.stack_overlay.loop_banners,
        "arrow_total_raw": frame.arrows.total_unfiltered_count,
        "arrow_visible_count": frame.arrows.visible_arrows.len(),
        "arrow_hidden_count": frame.arrows.hidden_count,
        "arrow_filter_mode": frame.arrows.effective_filter_mode,
        "arrow_auto_filtered": arrow_auto_filtered,
        "ghost_all_flat_ok": ghost_all_flat_ok,
        "opponent_ribbon_count": frame.battlefield.opponent_ribbons.len(),
        "phase_step_count": frame.phase_strip.steps.len(),
        "frame_digest": frame_digest,
        "frame_digest_hex": format!("{frame_digest:016x}"),
    }))
}

pub(super) fn build_interactive_deck_and_catalog(
    is_commander_4p: bool,
) -> (
    DeckFormat,
    u8,
    bool,
    Vec<PlayerId>,
    BTreeMap<PlayerId, DeckList>,
    CardCatalogSnapshot,
) {
    let catalog = build_deckbuilder_sample_catalog();
    let p1 = PlayerId(1);
    let p2 = PlayerId(2);
    let p3 = PlayerId(3);
    let p4 = PlayerId(4);

    if is_commander_4p {
        let mut deck = DeckList::new();
        deck.commander.push(DeckEntry::new(1, "Astral Guide"));
        deck.deck.push(DeckEntry::new(99, "Plains"));
        let seats = vec![p1, p2, p3, p4];
        let decks = seats.iter().map(|&pid| (pid, deck.clone())).collect();
        (DeckFormat::Commander100, 1, true, seats, decks, catalog)
    } else {
        let mut deck = DeckList::new();
        deck.deck.push(DeckEntry::new(60, "Mountain"));
        deck.sideboard.push(DeckEntry::new(15, "Plains"));
        let seats = vec![p1, p2];
        let decks = seats.iter().map(|&pid| (pid, deck.clone())).collect();
        (DeckFormat::Standard60, 3, false, seats, decks, catalog)
    }
}

pub(super) fn make_token_creature_meta(object_id: ObjectId, owner: PlayerId) -> ObjectMetadata {
    ObjectMetadata {
        object_id,
        card_def_id: CardDefId::new("soldier-token"),
        name: "Soldier".to_owned(),
        owner,
        controller: owner,
        kind: CardKind::Creature,
        timing: SpellTiming::Sorcery,
        mana_cost: ManaCost::default(),
        mana_production: Vec::new(),
        power_toughness: Some((1, 1)),
        keywords: BTreeSet::new(),
        commander_status: CommanderStatus::Standard,
        target_requirement: TargetRequirement::None,
        spell_effect: None,
        abilities: Vec::new(),
        summoning_sickness: SummoningSickness::Ready,
        types: vec!["Creature".to_owned()],
        color_identity: ColorIdentity::EMPTY,
    }
}

pub(super) fn run_interactive_match_script(
    is_commander_4p: bool,
    seed: u64,
    clarity_mode: TacticalClarityMode,
    split_token_count: u64,
) -> Result<Value, EngineMcpError> {
    let (format, best_of, free_first_mulligan, seat_order, decks, catalog) =
        build_interactive_deck_and_catalog(is_commander_4p);
    let p1 = seat_order[0];
    let p2 = seat_order[1];

    let config = MatchFormatConfig {
        format,
        best_of,
        free_first_mulligan,
        seat_order: seat_order.clone(),
        human_seats: vec![p1],
        budget_3d: Board3dBudget::default(),
    };

    // Dedicated probe verifying `SplitTokenClusterForAttack` count conservation (`k + (8 - k) == 8`).
    // Kept separate from the replayable match transcript because `register_battlefield_permanent`
    // is a direct setup mutation outside the recorded `MatchCommand` stream.
    let mut split_probe =
        MatchController::new(seed, config.clone(), decks.clone(), catalog.clone())?;
    let _ = split_probe.submit_player_command(MatchCommand::ValidateDecks)?;
    let probe_flip = split_probe.coin_flip_winner().unwrap_or(p1);
    let _ = split_probe.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: probe_flip,
        go_first: true,
    })?;
    for &pid in &seat_order {
        let _ = split_probe.submit_player_command(MatchCommand::MulliganDraw { player: pid })?;
        let _ = split_probe.submit_player_command(MatchCommand::KeepHand {
            player: pid,
            bottom_indices: Vec::new(),
        })?;
    }
    for idx in 0..8u64 {
        let meta = make_token_creature_meta(ObjectId(5_000 + idx), p1);
        let _ = split_probe.register_battlefield_permanent(meta, true, false);
    }
    let before_split = split_probe.snapshot_frame(p1);
    let cluster_id = before_split
        .table_layout
        .clusters
        .iter()
        .find(|c| c.count == 8)
        .map(|c| c.cluster_id)
        .ok_or_else(|| {
            EngineMcpError::CheckFailed("expected 8 identical Soldier tokens to cluster".to_owned())
        })?;
    let _ = split_probe.submit_player_command(MatchCommand::SplitTokenClusterForAttack {
        player: p1,
        request: ClusterSplitRequest {
            cluster_id,
            split_count: split_token_count,
            new_role: CombatRole::AttackingPlayer(p2),
        },
    })?;
    let after_split = split_probe.snapshot_frame(p1);
    let token_total: u64 = after_split
        .table_layout
        .clusters
        .iter()
        .filter(|c| c.display_name == "Soldier")
        .map(|c| c.count)
        .sum();
    let token_split_conserved = token_total == 8;

    // Pure `MatchCommand` session for bit-for-bit `replay_transcript` digest verification.
    let mut ctrl = MatchController::new(seed, config, decks, catalog)?;

    let _ = ctrl.submit_player_command(MatchCommand::ValidateDecks)?;
    let flip_winner = ctrl.coin_flip_winner().unwrap_or(p1);
    let _ = ctrl.submit_player_command(MatchCommand::ChoosePlayOrDraw {
        player: flip_winner,
        go_first: true,
    })?;
    for &pid in &seat_order {
        let _ = ctrl.submit_player_command(MatchCommand::MulliganDraw { player: pid })?;
        let _ = ctrl.submit_player_command(MatchCommand::KeepHand {
            player: pid,
            bottom_indices: Vec::new(),
        })?;
    }

    let clarity_outcome = ctrl.submit_player_command(MatchCommand::SetTacticalClarityMode {
        player: p1,
        mode: clarity_mode,
    })?;
    let clarity_whoosh_emitted = clarity_outcome
        .emitted_sfx_cues
        .contains(&SfxCue::ClarityToggleWhoosh);

    let mut sideboard_swapped = false;
    if !is_commander_4p {
        // Complete Game 1 via CR 800.4a concession, swap sideboard, start Game 2.
        let _ = ctrl.submit_player_command(MatchCommand::SubmitGameAction {
            player: p2,
            action: GameAction::Concede,
        })?;
        let _ = ctrl.submit_player_command(MatchCommand::SubmitSideboardSwap {
            player: p1,
            swap: SideboardSwap {
                out_main: vec!["Mountain".to_owned()],
                in_sideboard: vec!["Plains".to_owned()],
            },
        })?;
        sideboard_swapped = ctrl.deck_for(p1).map_or(0, DeckList::mainboard_count) == 60;
        let _ = ctrl.submit_player_command(MatchCommand::StartNextGame)?;
        for &pid in &seat_order {
            let _ = ctrl.submit_player_command(MatchCommand::MulliganDraw { player: pid })?;
            let _ = ctrl.submit_player_command(MatchCommand::KeepHand {
                player: pid,
                bottom_indices: Vec::new(),
            })?;
        }
    }

    // Exercise bot step on the probe session (note: `state_digest()` also excludes internal
    // `bot_step_counter` so bot-stepped transcripts stay replay-aligned).
    let bot_steps_taken = split_probe.step_bots(2)?;
    let _ = ctrl.submit_player_command(MatchCommand::ConcedeMatch { player: p2 })?;
    let concede_cleanup_verified = ctrl
        .engine_mut()
        .and_then(|e| e.state.game.players.get(&p2))
        .is_some_and(|p| p.status != PlayerStatus::Active);

    let live_state_digest = ctrl.state_digest()?;
    let live_frame_digest = ctrl.frame_digest(p1)?;
    let transcript = ctrl.transcript();
    let replay = replay_transcript(&transcript)?;
    let replay_digest_match =
        live_state_digest == replay.state_digest && live_frame_digest == replay.frame_digest;
    let passed = token_split_conserved
        && clarity_whoosh_emitted
        && (is_commander_4p || sideboard_swapped)
        && concede_cleanup_verified
        && replay_digest_match
        && ctrl.phase() == MatchPhase::MatchComplete;

    Ok(json!({
        "passed": passed,
        "format": if is_commander_4p { "commander-4p" } else { "bo3-1v1" },
        "seed": seed,
        "clarity_mode": clarity_mode,
        "bot_steps_taken": bot_steps_taken,
        "commands_executed": transcript.commands.len(),
        "commands_replayed": replay.commands_replayed,
        "live_state_digest": live_state_digest,
        "live_state_digest_hex": format!("{live_state_digest:016x}"),
        "replay_state_digest": replay.state_digest,
        "replay_state_digest_hex": format!("{:016x}", replay.state_digest),
        "live_frame_digest": live_frame_digest,
        "live_frame_digest_hex": format!("{live_frame_digest:016x}"),
        "replay_frame_digest": replay.frame_digest,
        "replay_frame_digest_hex": format!("{:016x}", replay.frame_digest),
        "replay_digest_match": replay_digest_match,
        "clarity_whoosh_emitted": clarity_whoosh_emitted,
        "token_split_conserved": token_split_conserved,
        "sideboard_swapped": sideboard_swapped,
        "concede_cleanup_verified": concede_cleanup_verified,
        "match_winner": ctrl.match_winner(),
        "final_phase": ctrl.phase(),
    }))
}

pub(super) fn handle_step_interactive_match(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let format_raw = opt_str(map, "format")?.unwrap_or("bo3-1v1");
    let is_commander_4p = match format_raw.trim().to_ascii_lowercase().as_str() {
        "bo3-1v1" | "1v1" | "bo3" | "standard" => false,
        "commander-4p" | "commander" | "4p" => true,
        other => {
            return Err(EngineMcpError::InvalidParams(format!(
                "invalid format '{other}' (expected 'bo3-1v1' or 'commander-4p')"
            )));
        }
    };
    let seed = opt_u64(map, "seed", DEFAULT_INTERACTIVE_MATCH_SEED)?;
    let clarity_mode =
        parse_clarity_mode_arg(opt_str(map, "clarity_mode")?.unwrap_or("tactical_flat_overlay"))?;
    let split_token_count = opt_u64(map, "split_token_count", 3)?.clamp(1, 7);

    run_interactive_match_script(is_commander_4p, seed, clarity_mode, split_token_count)
}

pub(super) fn handle_check_arena_parity_matrix(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let matrix = evaluate_arena_parity_matrix();
    let axes_passed = matrix.axes.iter().filter(|a| a.passed).count();
    Ok(json!({
        "passed": matrix.passed,
        "overall_score_pct": matrix.overall_score_pct,
        "axes_count": matrix.axes.len(),
        "axes_passed": axes_passed,
        "axes": matrix.axes,
    }))
}

pub(super) fn build_bevy_3d_frame(
    seats: &[SeatSnapshotInput],
    snaps: &[PermanentVisualSnapshot],
    budget: Board3dBudget,
    clarity_mode: TacticalClarityMode,
    camera_focus: CameraFocusTarget,
) -> ArenaTableLayoutFrame {
    let clusters = cluster_permanents(snaps, &budget, clarity_mode);
    let battlefield = build_battlefield_layout(PlayerId(0), seats, &clusters, camera_focus);
    let phase_strip = build_phase_strip(
        StepOrPhase::PrecombatMain,
        PlayerId(0),
        &[],
        FullControlMode::Off,
        Vec::new(),
        Vec::new(),
    );
    let arrows = build_arrow_set(
        &[],
        ArrowFilterMode::AllActive,
        DEFAULT_ARROW_AUTO_FILTER_THRESHOLD,
        None,
    );
    ArenaTableLayoutFrame {
        clarity_mode,
        budget,
        clusters,
        stack_overlay: ef_arena_table_ux::StackOverlayLayout::default(),
        battlefield,
        hand_fan: ef_arena_table_ux::HandFanLayout::default(),
        peripheral_dock: ef_arena_table_ux::PeripheralCastDock::default(),
        phase_strip,
        arrows,
        hover_inspector: None,
        active_sfx_cues: Vec::new(),
    }
}

pub(super) fn run_bevy_3d_tabletop_runtime_step(
    token_count: usize,
    max_hero_3d_models: usize,
    max_total_3d_entities: usize,
) -> Value {
    let mut app = build_headless_tabletop_3d_app();
    let budget = Board3dBudget {
        max_hero_3d_models,
        max_total_3d_entities,
    };
    let seats: Vec<SeatSnapshotInput> = (0..4_u32)
        .map(|seat_id| SeatSnapshotInput {
            player_id: PlayerId(seat_id),
            display_name: format!("Seat {seat_id}"),
            life: 40,
            commander_damage_received: BTreeMap::new(),
            hand_count: 7,
            library_count: 92,
            graveyard_count: 0,
            mana_pool: ManaPoolSummary::default(),
            static_badges: Vec::new(),
            seat_color_hex: "#4488ff".to_owned(),
            is_active_turn: seat_id == 0,
            has_priority: seat_id == 0,
        })
        .collect();

    let distinct_creatures = 20_usize;
    let commander_count = 4_usize;
    let expected_total_tokens = (token_count + commander_count + distinct_creatures) as u64;
    let mut snaps = Vec::with_capacity(token_count + commander_count + distinct_creatures);
    for idx in 0..commander_count {
        snaps.push(PermanentVisualSnapshot {
            object_id: ObjectId(1 + idx as u64),
            owner: PlayerId(idx as u32),
            controller: PlayerId(idx as u32),
            card_def_id: CardDefId::new(format!("cmd_{idx}")),
            name: format!("Commander {idx}"),
            is_token: false,
            is_commander: true,
            is_mythic: true,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(4),
            base_toughness: Some(4),
            effective_power: Some(4),
            effective_toughness: Some(4),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: Some("harmony".to_owned()),
        });
    }
    for idx in 0..distinct_creatures {
        snaps.push(PermanentVisualSnapshot {
            object_id: ObjectId(100 + idx as u64),
            owner: PlayerId((idx % 4) as u32),
            controller: PlayerId((idx % 4) as u32),
            card_def_id: CardDefId::new(format!("hero_{idx}")),
            name: format!("Hero {idx}"),
            is_token: false,
            is_commander: false,
            is_mythic: false,
            is_land: false,
            is_creature: true,
            tapped_state: TapState::Untapped,
            summoning_sickness: SummoningSickness::Ready,
            base_power: Some(2),
            base_toughness: Some(2),
            effective_power: Some(2),
            effective_toughness: Some(2),
            marked_damage: 0,
            counters: BTreeMap::new(),
            keywords: BTreeSet::new(),
            attachment_signature: Vec::new(),
            combat_role: CombatRole::Idle,
            path_aura_id: Some("hunt".to_owned()),
        });
    }
    for idx in 0..token_count {
        snaps.push(PermanentVisualSnapshot {
            object_id: ObjectId(1_000 + idx as u64),
            owner: PlayerId(0),
            controller: PlayerId(0),
            card_def_id: CardDefId::new("tok_goblin"),
            name: "Goblin".to_owned(),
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
            path_aura_id: Some("destruction".to_owned()),
        });
    }

    let mut frame = build_bevy_3d_frame(
        &seats,
        &snaps,
        budget,
        TacticalClarityMode::Cinematic3d,
        CameraFocusTarget::Overview,
    );
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame.clone());
    app.update();

    let telemetry = app.world().resource::<BudgetTelemetryResource>().clone();
    let swarm_budget_ok = telemetry.budget_ok
        && telemetry.hero_3d_count <= budget.max_hero_3d_models
        && telemetry.total_3d_count <= budget.max_total_3d_entities
        && telemetry.total_tokens_represented == expected_total_tokens;

    // 150 ms TacticalFlatOverlay convergence (3 x 50 ms ticks).
    frame.toggle_clarity_mode();
    frame.toggle_clarity_mode();
    app.world_mut().resource_mut::<RuntimeTimeStep>().dt_secs = 0.05;
    app.world_mut()
        .resource_mut::<PendingTableFrame>()
        .set(frame.clone());
    app.update(); // 50 ms
    let mid_progress = app.world().resource::<ClarityTransitionState>().progress;
    app.update(); // 100 ms
    app.update(); // 150 ms
    let clarity_done = app.world().resource::<ClarityTransitionState>().clone();
    let mut tf_query = app.world_mut().query::<&SwarmClusterTransform>();
    let all_flat_tactical = tf_query
        .iter(app.world())
        .all(|tf| tf.current_elevation == 0.0 && tf.is_flat_tactical(TACTICAL_GHOST_MAX_OPACITY));
    let clarity_converged_150ms = clarity_done.active_mode
        == TacticalClarityMode::TacticalFlatOverlay
        && (clarity_done.transition_duration_secs - DEFAULT_CLARITY_TRANSITION_SECS).abs()
            <= 1.0e-6
        && mid_progress < 1.0
        && (clarity_done.progress - 1.0).abs() <= 1.0e-6
        && all_flat_tactical;

    // 4-player Commander camera pan across primary focus targets.
    let targets = [
        CameraFocusTarget::Overview,
        CameraFocusTarget::ActiveSeat(PlayerId(2)),
        CameraFocusTarget::CombatLane,
        CameraFocusTarget::StackCenter,
    ];
    let mut camera_targets_settled = 0_usize;
    for target in targets {
        let cam_frame = build_bevy_3d_frame(
            &seats,
            &snaps,
            budget,
            TacticalClarityMode::TacticalFlatOverlay,
            target,
        );
        app.world_mut()
            .resource_mut::<PendingTableFrame>()
            .set(cam_frame);
        for _ in 0..30 {
            app.update();
        }
        let rig = app.world().resource::<CommanderCameraRig>();
        if rig.focus_target == target
            && rig.eye_distance_to_target() < 0.01
            && rig.look_at_distance_to_target() < 0.01
        {
            camera_targets_settled += 1;
        }
    }
    let camera_pan_ok = camera_targets_settled == targets.len();
    let vfx_events = &app.world().resource::<VfxTriggerQueue>().events;
    let clarity_event_emitted = vfx_events.iter().any(|ev| {
        matches!(
            ev,
            TabletopSyncEvent::ClarityModeChanged {
                previous: TacticalClarityMode::Cinematic3d,
                next: TacticalClarityMode::TacticalFlatOverlay,
                ..
            }
        )
    });
    let passed =
        swarm_budget_ok && clarity_converged_150ms && camera_pan_ok && clarity_event_emitted;

    json!({
        "passed": passed,
        "swarm_budget_ok": swarm_budget_ok,
        "expected_total_tokens": expected_total_tokens,
        "clarity_converged_150ms": clarity_converged_150ms,
        "clarity_mid_progress": mid_progress,
        "clarity_final_progress": clarity_done.progress,
        "clarity_event_emitted": clarity_event_emitted,
        "camera_pan_ok": camera_pan_ok,
        "camera_targets_settled": camera_targets_settled,
        "camera_targets_total": targets.len(),
        "vfx_event_count": vfx_events.len(),
        "telemetry": telemetry,
    })
}

pub(super) fn handle_step_bevy_table_3d_scene(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let token_count = opt_u64(map, "token_count", DEFAULT_STRESS_TOKEN_COUNT as u64)? as usize;
    let max_hero_3d_models = opt_u64(map, "max_hero_3d_models", 8)? as usize;
    let max_total_3d_entities = opt_u64(map, "max_total_3d_entities", 20)? as usize;
    if max_hero_3d_models == 0 || max_total_3d_entities == 0 {
        return Err(EngineMcpError::InvalidParams(
            "3D budget limits must be >= 1".to_owned(),
        ));
    }
    Ok(run_bevy_3d_tabletop_runtime_step(
        token_count,
        max_hero_3d_models,
        max_total_3d_entities,
    ))
}

pub(super) fn handle_verify_rules_mechanics_suite(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = run_mechanics_parity_suite();
    Ok(json!({
        "passed": report.all_passed,
        "total": report.total,
        "passed_count": report.passed,
        "all_passed": report.all_passed,
        "checks": report.checks,
    }))
}

pub(super) fn handle_simulate_commander_lobby_session(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let summary = simulate_commander_lobby_session();
    let passed = summary.player_count == 4
        && summary.final_phase == RoomPhase::InMatch
        && summary.rule0_consensus
        && summary.redaction_verified
        && summary.timer_events.len() == 2
        && summary.emote_deliveries == 2
        && summary.reconnect_missed_events >= 1
        && summary.spectator_delay.hidden_before_delay
        && summary.spectator_delay.visible_at_delay;
    Ok(json!({
        "passed": passed,
        "room_id": summary.room_id,
        "player_count": summary.player_count,
        "final_phase": summary.final_phase,
        "rule0_consensus": summary.rule0_consensus,
        "redaction_verified": summary.redaction_verified,
        "timer_events": summary.timer_events,
        "emote_deliveries": summary.emote_deliveries,
        "reconnect_missed_events": summary.reconnect_missed_events,
        "spectator_delay": summary.spectator_delay,
    }))
}

pub(super) fn handle_run_story_tutorial_encounter(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let exp_stats = planar_expansion_stats();
    let report = run_story_campaign_showcase();
    let passed = report.encounters_completed == 5
        && report.worlds_covered.len() == 5
        && report.boss_phase2_triggers == 5
        && report.total_xp_awarded > 0
        && report.total_cards_unlocked > 0
        && exp_stats.total_cards == ALL_HSR_RECORDS_SIZE
        && exp_stats.total_cards == 356;
    Ok(json!({
        "passed": passed,
        "hsr_catalog_cards": exp_stats.total_cards,
        "hsr_total_faces": exp_stats.total_faces,
        "encounters_completed": report.encounters_completed,
        "worlds_covered": report.worlds_covered,
        "total_xp_awarded": report.total_xp_awarded,
        "total_cards_unlocked": report.total_cards_unlocked,
        "total_tips_shown": report.total_tips_shown,
        "total_undo_offers_made": report.total_undo_offers_made,
        "boss_phase2_triggers": report.boss_phase2_triggers,
        "outcomes": report.outcomes,
    }))
}

pub(super) fn run_bevy_3d_tabletop_runtime_ci_check() -> (bool, String) {
    let val = run_bevy_3d_tabletop_runtime_step(DEFAULT_STRESS_TOKEN_COUNT, 8, 20);
    let ok = val["passed"].as_bool() == Some(true);
    let hero = val["telemetry"]["hero_3d_count"].as_u64().unwrap_or(0);
    let total_3d = val["telemetry"]["total_3d_count"].as_u64().unwrap_or(0);
    let tokens = val["telemetry"]["total_tokens_represented"]
        .as_u64()
        .unwrap_or(0);
    let clarity_ok = val["clarity_converged_150ms"].as_bool() == Some(true);
    let cam_ok = val["camera_pan_ok"].as_bool() == Some(true);
    let detail = format!(
        "hero_3d={hero}/8, total_3d={total_3d}/20, tokens={tokens}, clarity_150ms={clarity_ok}, cam_pan={cam_ok}"
    );
    (ok, detail)
}

pub(super) fn run_extended_mtg_mechanics_ci_check() -> (bool, String) {
    let report = run_mechanics_parity_suite();
    let ok = report.all_passed && report.total == 7;
    let detail = format!("passed={}/{}", report.passed, report.total);
    (ok, detail)
}

pub(super) fn run_commander_lobby_ci_check() -> (bool, String) {
    let val = handle_simulate_commander_lobby_session(&serde_json::Map::new());
    match val {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "players={}, rule0={}, redacted={}, emotes={}, reconnect_events={}",
                v["player_count"].as_u64().unwrap_or(0),
                v["rule0_consensus"].as_bool().unwrap_or(false),
                v["redaction_verified"].as_bool().unwrap_or(false),
                v["emote_deliveries"].as_u64().unwrap_or(0),
                v["reconnect_missed_events"].as_u64().unwrap_or(0),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("lobby simulation error: {err}")),
    }
}

pub(super) fn run_story_campaign_ci_check() -> (bool, String) {
    let val = handle_run_story_tutorial_encounter(&serde_json::Map::new());
    match val {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "worlds={}/5, phase2={}/5, cards={}, xp={}",
                v["encounters_completed"].as_u64().unwrap_or(0),
                v["boss_phase2_triggers"].as_u64().unwrap_or(0),
                v["hsr_catalog_cards"].as_u64().unwrap_or(0),
                v["total_xp_awarded"].as_u64().unwrap_or(0),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("story campaign error: {err}")),
    }
}

pub(super) fn handle_step_audio_director(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = step_audio_director_showcase();
    let stinger_emitted = report
        .emitted_cue_events
        .iter()
        .any(|ev| matches!(ev, MusicCueEvent::FireStinger { .. }));
    let duck_ok = (report.ducked_music_gain_db - DEFAULT_DUCK_ATTENUATION_DB).abs() < 1e-4;
    let recovered_ok = report.recovered_music_gain_db.abs() < 1e-4;
    let commercial_blocked_ok = !report.commercial_blocked_report.passed
        && report.commercial_blocked_report.blocked_assets.len() == 1;
    let commercial_resolved_ok = report.commercial_resolved_report.passed
        && report.commercial_resolved_report.substituted_count == 1;
    let non_commercial_ok = report.non_commercial_report.passed
        && report.non_commercial_report.attribution_required_count >= 1;
    let passed = stinger_emitted
        && duck_ok
        && recovered_ok
        && commercial_blocked_ok
        && commercial_resolved_ok
        && non_commercial_ok;
    Ok(json!({
        "passed": passed,
        "world_key": report.world_key,
        "final_music_state": report.final_music_state,
        "emitted_cue_count": report.emitted_cue_events.len(),
        "boss_phase_stinger_emitted": stinger_emitted,
        "ducked_music_gain_db": report.ducked_music_gain_db,
        "recovered_music_gain_db": report.recovered_music_gain_db,
        "commercial_blocked_fail_closed": commercial_blocked_ok,
        "commercial_resolved_passed": commercial_resolved_ok,
        "non_commercial_attribution_ok": non_commercial_ok,
        "report": report,
    }))
}

pub(super) fn handle_resolve_voice_cast_cue(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = resolve_voice_cast_cue_showcase();
    let all_tagged_have_lexicon = report
        .tagged_lines
        .iter()
        .all(|line| !line.lexicon_substitutions.is_empty());
    let has_non_verbal_tags = report.tagged_lines.iter().any(|line| !line.tags.is_empty());
    let passed = report.canonical_profile_count == 9
        && !report.non_commercial_resolutions.is_empty()
        && !report.commercial_resolutions.is_empty()
        && report.commercial_fallback_count >= 1
        && report.lexicon_term_count >= 7
        && all_tagged_have_lexicon
        && has_non_verbal_tags
        && report.timeline_monotonic
        && report.timeline_end_ms > 0
        && DEFAULT_FALLBACK_NARRATOR_ID == CANONICAL_NARRATOR_FALLBACK_ID;
    Ok(json!({
        "passed": passed,
        "canonical_profile_count": report.canonical_profile_count,
        "non_commercial_count": report.non_commercial_resolutions.len(),
        "commercial_count": report.commercial_resolutions.len(),
        "commercial_fallback_count": report.commercial_fallback_count,
        "lexicon_term_count": report.lexicon_term_count,
        "tagged_line_count": report.tagged_lines.len(),
        "subtitle_span_count": report.subtitle_timeline.len(),
        "timeline_end_ms": report.timeline_end_ms,
        "timeline_monotonic": report.timeline_monotonic,
        "report": report,
    }))
}

pub(super) fn handle_compile_vfx_choreography(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = compile_vfx_choreography_showcase();
    let mut turbo_faster_all = true;
    let mut skip_zero_all = true;
    for &kind in &ChoreographyKind::ALL {
        let cin = compile_choreography(kind, 1_001, AnimationPaceMode::Cinematic);
        let turbo = compile_choreography(kind, 1_001, AnimationPaceMode::FastTurbo);
        let skip = compile_choreography(kind, 1_001, AnimationPaceMode::InstantTacticalSkip);
        if validate_choreography(&cin).is_err()
            || validate_choreography(&turbo).is_err()
            || validate_choreography(&skip).is_err()
        {
            turbo_faster_all = false;
        }
        if turbo.total_duration_ms >= cin.total_duration_ms {
            turbo_faster_all = false;
        }
        if skip.blocking_duration_ms != 0 || skip.total_duration_ms != 0 {
            skip_zero_all = false;
        }
    }
    let passed = report.total_entries == 15
        && report.all_sorted_chronologically
        && report.all_skip_modes_non_blocking
        && report.total_keyframes >= 60
        && turbo_faster_all
        && skip_zero_all;
    Ok(json!({
        "passed": passed,
        "total_entries": report.total_entries,
        "total_keyframes": report.total_keyframes,
        "all_sorted_chronologically": report.all_sorted_chronologically,
        "all_skip_modes_non_blocking": report.all_skip_modes_non_blocking,
        "turbo_faster_than_cinematic": turbo_faster_all,
        "skip_zero_blocking_ms": skip_zero_all,
        "suite_digest": report.suite_digest,
        "report": report,
    }))
}

pub(super) fn handle_audit_commercial_audio_gate(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let profile_raw = opt_str(map, "distribution_profile")?
        .or(opt_str(map, "profile")?)
        .unwrap_or("commercial");
    let profile = parse_distribution_profile(profile_raw)?;

    if let Some(assets_val) = map.get("assets") {
        let assets: Vec<AudioAssetLicense> =
            serde_json::from_value(assets_val.clone()).map_err(|err| {
                EngineMcpError::InvalidParams(format!("invalid 'assets' array: {err}"))
            })?;
        let report = audit_commercial_audio_gate(&assets, profile);
        return Ok(json!({
            "passed": report.passed,
            "mode": "custom",
            "profile": report.profile,
            "total_assets": report.total_assets,
            "allowed_count": report.allowed_count,
            "substituted_count": report.substituted_count,
            "attribution_required_count": report.attribution_required_count,
            "blocked_assets": report.blocked_assets,
            "report": report,
        }));
    }

    let blocked_fixture = vec![AudioAssetLicense {
        asset_id: "vo.wiki.unbacked_clone".to_owned(),
        source_kind: VoiceSourceKind::WikiClonedVoice,
        non_commercial_only: true,
        fallback_design_prompt: None,
        narrator_fallback_id: None,
    }];
    let backed_fixture = vec![
        AudioAssetLicense {
            asset_id: "vo.wiki.backed_clone".to_owned(),
            source_kind: VoiceSourceKind::WikiClonedVoice,
            non_commercial_only: true,
            fallback_design_prompt: Some(
                "calm poised alto storyteller, measured cadence".to_owned(),
            ),
            narrator_fallback_id: Some(CANONICAL_NARRATOR_FALLBACK_ID.to_owned()),
        },
        AudioAssetLicense {
            asset_id: "vo.design.commander".to_owned(),
            source_kind: VoiceSourceKind::OmniVoiceDesignPrompt,
            non_commercial_only: false,
            fallback_design_prompt: Some("warm resonant baritone strategist".to_owned()),
            narrator_fallback_id: None,
        },
    ];
    let commercial_blocked_report =
        audit_commercial_audio_gate(&blocked_fixture, DistributionProfile::Commercial);
    let commercial_resolved_report =
        audit_commercial_audio_gate(&backed_fixture, DistributionProfile::Commercial);
    let non_commercial_report =
        audit_commercial_audio_gate(&backed_fixture, DistributionProfile::NonCommercial);

    let active_report = match profile {
        DistributionProfile::Commercial => &commercial_resolved_report,
        DistributionProfile::NonCommercial => &non_commercial_report,
    };
    let commercial_blocked_fail_closed =
        !commercial_blocked_report.passed && commercial_blocked_report.blocked_assets.len() == 1;
    let commercial_resolved_passed =
        commercial_resolved_report.passed && commercial_resolved_report.substituted_count == 1;
    let non_commercial_attribution_ok =
        non_commercial_report.passed && non_commercial_report.attribution_required_count >= 1;
    let passed = active_report.passed
        && commercial_blocked_fail_closed
        && commercial_resolved_passed
        && non_commercial_attribution_ok;

    Ok(json!({
        "passed": passed,
        "mode": "showcase",
        "profile": active_report.profile,
        "total_assets": active_report.total_assets,
        "allowed_count": active_report.allowed_count,
        "substituted_count": active_report.substituted_count,
        "attribution_required_count": active_report.attribution_required_count,
        "blocked_assets": active_report.blocked_assets,
        "commercial_blocked_fail_closed": commercial_blocked_fail_closed,
        "commercial_resolved_passed": commercial_resolved_passed,
        "non_commercial_attribution_ok": non_commercial_attribution_ok,
        "commercial_blocked_report": commercial_blocked_report,
        "commercial_resolved_report": commercial_resolved_report,
        "non_commercial_report": non_commercial_report,
    }))
}

pub(super) fn run_audio_director_ci_check() -> (bool, String) {
    let val = handle_step_audio_director(&serde_json::Map::new());
    match val {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "world={}, duck_db={}, recovered_db={}, stinger={}, commercial_blocked={}, commercial_resolved={}, non_commercial={}",
                v["world_key"].as_str().unwrap_or(""),
                v["ducked_music_gain_db"].as_f64().unwrap_or(0.0),
                v["recovered_music_gain_db"].as_f64().unwrap_or(0.0),
                v["boss_phase_stinger_emitted"].as_bool().unwrap_or(false),
                v["commercial_blocked_fail_closed"]
                    .as_bool()
                    .unwrap_or(false),
                v["commercial_resolved_passed"].as_bool().unwrap_or(false),
                v["non_commercial_attribution_ok"]
                    .as_bool()
                    .unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("audio director error: {err}")),
    }
}

pub(super) fn run_voice_cast_bridge_ci_check() -> (bool, String) {
    let val = handle_resolve_voice_cast_cue(&serde_json::Map::new());
    match val {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "speakers={}, commercial_fallbacks={}, lexicon_terms={}, spans={}, monotonic={}",
                v["canonical_profile_count"].as_u64().unwrap_or(0),
                v["commercial_fallback_count"].as_u64().unwrap_or(0),
                v["lexicon_term_count"].as_u64().unwrap_or(0),
                v["subtitle_span_count"].as_u64().unwrap_or(0),
                v["timeline_monotonic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("voice cast bridge error: {err}")),
    }
}

pub(super) fn run_vfx_choreography_ci_check() -> (bool, String) {
    let val = handle_compile_vfx_choreography(&serde_json::Map::new());
    match val {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "entries={}, keyframes={}, sorted={}, skip_0ms={}, turbo_faster={}",
                v["total_entries"].as_u64().unwrap_or(0),
                v["total_keyframes"].as_u64().unwrap_or(0),
                v["all_sorted_chronologically"].as_bool().unwrap_or(false),
                v["all_skip_modes_non_blocking"].as_bool().unwrap_or(false),
                v["turbo_faster_than_cinematic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("vfx choreography error: {err}")),
    }
}

pub(super) fn default_daily_challenge_actions() -> Vec<ChallengeAction> {
    vec![
        ChallengeAction::EnterNode { node_id: 0 },
        ChallengeAction::ClearNode {
            node_id: 0,
            turns_taken: 5,
            life_remaining: 36,
        },
        ChallengeAction::PickDraft {
            offer_id: 1,
            choice_index: Some(0),
        },
        ChallengeAction::UpgradeCard {
            card_def_id: "hss-001".to_owned(),
        },
    ]
}

pub(super) fn handle_simulate_roguelike_run(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seed = opt_u64(map, "seed", DEFAULT_ROGUELIKE_SIM_SEED)?;
    let ascension_u64 = opt_u64(map, "ascension", 0)?;
    if ascension_u64 > u64::from(MAX_ASCENSION) {
        return Err(EngineMcpError::InvalidParams(format!(
            "parameter 'ascension' must be in 0..={MAX_ASCENSION} (got {ascension_u64})"
        )));
    }
    let ascension = u8::try_from(ascension_u64).unwrap_or(0);
    let report = if ascension == 0 {
        simulate_roguelike_run(seed)
    } else {
        simulate_roguelike_run_with_ascension(seed, ascension)
    };
    let check_report = if ascension == 0 {
        simulate_roguelike_run(seed)
    } else {
        simulate_roguelike_run_with_ascension(seed, ascension)
    };
    let deterministic = report == check_report;
    let passed = deterministic
        && report.boss_defeated
        && report.total_layers == DEFAULT_SIMULATION_LAYERS
        && report.nodes_visited == DEFAULT_SIMULATION_LAYERS
        && report.nodes_cleared == DEFAULT_SIMULATION_LAYERS
        && report.score > 0
        && report.final_deck_size >= 6;
    Ok(json!({
        "passed": passed,
        "seed": report.seed,
        "ascension": report.ascension,
        "total_layers": report.total_layers,
        "nodes_visited": report.nodes_visited,
        "nodes_cleared": report.nodes_cleared,
        "boss_defeated": report.boss_defeated,
        "final_deck_size": report.final_deck_size,
        "upgraded_cards": report.upgraded_cards,
        "removed_cards": report.removed_cards,
        "curios_collected": report.curios_collected,
        "active_equations": report.active_equations,
        "score": report.score,
        "replay_digest": report.replay_digest,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_simulate_pvpve_raccoon_betrayal(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seed = opt_u64(map, "seed", DEFAULT_PVPVE_SIM_SEED)?;
    let report = simulate_pvpve_raccoon_betrayal(seed);
    let check_report = simulate_pvpve_raccoon_betrayal(seed);
    let deterministic = report == check_report;
    let terminal_phase_ok = matches!(
        report.final_phase,
        RaidPhase::SurvivorsWin | RaidPhase::ArchRaccoonWins | RaidPhase::BossWins
    );
    let passed = deterministic
        && report.player_count == 4
        && report.economy_conserved
        && terminal_phase_ok
        && !report.emitted_cues.is_empty();
    Ok(json!({
        "passed": passed,
        "seed": report.seed,
        "session_id": report.session_id,
        "player_count": report.player_count,
        "final_phase": report.final_phase,
        "economy_conserved": report.economy_conserved,
        "emitted_cue_count": report.emitted_cues.len(),
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_evaluate_meta_progression(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = evaluate_meta_progression_showcase();
    let check_report = evaluate_meta_progression_showcase();
    let deterministic = report == check_report;
    let passed = deterministic
        && report.final_ladder.tier == RankTier::Mythic
        && report.mythic_percent.is_some()
        && report.max_ascension_unlocked == 3
        && report.unlocked_cosmetics_count == 1
        && report.wildcard_total > 0
        && report.save_schema_version == SAVE_SCHEMA_VERSION_V2
        && report.save_roundtrip_verified;
    Ok(json!({
        "passed": passed,
        "final_tier": report.final_ladder.tier,
        "matches_played": report.matches_played,
        "mythic_percent": report.mythic_percent,
        "max_ascension_unlocked": report.max_ascension_unlocked,
        "remaining_shards": report.remaining_shards,
        "unlocked_cosmetics_count": report.unlocked_cosmetics_count,
        "wildcard_total": report.wildcard_total,
        "save_schema_version": report.save_schema_version,
        "save_digest": report.save_digest,
        "save_roundtrip_verified": report.save_roundtrip_verified,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_verify_daily_challenge_seed(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seed_key = opt_str(map, "seed_key")?.unwrap_or(DEFAULT_DAILY_CHALLENGE_KEY);
    let actions: Vec<ChallengeAction> = match map.get("actions") {
        None | Some(Value::Null) => default_daily_challenge_actions(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|err| {
            EngineMcpError::InvalidParams(format!("invalid 'actions' array: {err}"))
        })?,
    };
    let report = verify_daily_challenge_seed(seed_key, &actions);
    let check_report = verify_daily_challenge_seed(seed_key, &actions);
    let deterministic = report == check_report;
    let passed = deterministic && report.verified;
    Ok(json!({
        "passed": passed,
        "verified": report.verified,
        "seed_key": seed_key,
        "seed": report.derived_seed,
        "ascension": report.ascension,
        "actions_replayed": report.actions_replayed,
        "score": report.score,
        "replay_digest": report.replay_digest,
        "failure_reason": report.failure_reason,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn run_roguelike_run_engine_ci_check() -> (bool, String) {
    let sim = handle_simulate_roguelike_run(&serde_json::Map::new());
    let daily_ok = handle_verify_daily_challenge_seed(&serde_json::Map::new());
    let empty_key = verify_daily_challenge_seed("   ", &[]);
    let causal_bad = verify_daily_challenge_seed(
        DEFAULT_DAILY_CHALLENGE_KEY,
        &[ChallengeAction::ClearNode {
            node_id: 9,
            turns_taken: 2,
            life_remaining: 30,
        }],
    );
    match (sim, daily_ok) {
        (Ok(s), Ok(d)) => {
            let ok = s["passed"].as_bool() == Some(true)
                && d["passed"].as_bool() == Some(true)
                && !empty_key.verified
                && !causal_bad.verified;
            let detail = format!(
                "layers={}, cleared={}, boss={}, score={}, daily_verified={}, rejects_bad_logs={}",
                s["total_layers"].as_u64().unwrap_or(0),
                s["nodes_cleared"].as_u64().unwrap_or(0),
                s["boss_defeated"].as_bool().unwrap_or(false),
                s["score"].as_u64().unwrap_or(0),
                d["verified"].as_bool().unwrap_or(false),
                !empty_key.verified && !causal_bad.verified,
            );
            (ok, detail)
        }
        (sim_err, daily_err) => (
            false,
            format!("roguelike check error: sim={sim_err:?}, daily={daily_err:?}"),
        ),
    }
}

pub(super) fn run_pvpve_betrayal_ci_check() -> (bool, String) {
    let r0 = simulate_pvpve_raccoon_betrayal(0);
    let r1 = simulate_pvpve_raccoon_betrayal(256);
    let r2 = simulate_pvpve_raccoon_betrayal(512);
    let r0_dup = simulate_pvpve_raccoon_betrayal(0);
    let det_ok = r0 == r0_dup;
    let branches_ok = r0.final_phase == RaidPhase::SurvivorsWin
        && r1.final_phase == RaidPhase::ArchRaccoonWins
        && r2.final_phase == RaidPhase::BossWins;
    let econ_ok = r0.economy_conserved && r1.economy_conserved && r2.economy_conserved;
    let ok = det_ok && branches_ok && econ_ok;
    let detail = format!(
        "deterministic={det_ok}, branches_3_of_3={branches_ok}, economy_conserved={econ_ok}"
    );
    (ok, detail)
}

pub(super) fn run_meta_progression_ci_check() -> (bool, String) {
    match handle_evaluate_meta_progression(&serde_json::Map::new()) {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "tier={}, mythic_pct={}, asc={}, cosmetics={}, wildcards={}, save_v={}, roundtrip={}",
                v["final_tier"].as_str().unwrap_or(""),
                v["mythic_percent"].as_u64().unwrap_or(0),
                v["max_ascension_unlocked"].as_u64().unwrap_or(0),
                v["unlocked_cosmetics_count"].as_u64().unwrap_or(0),
                v["wildcard_total"].as_u64().unwrap_or(0),
                v["save_schema_version"].as_u64().unwrap_or(0),
                v["save_roundtrip_verified"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("meta progression error: {err}")),
    }
}

pub(super) fn handle_compile_universal_card_batch(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let custom_cards = match map.get("cards") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let parsed: Vec<CardBlueprintInput> =
                serde_json::from_value(v.clone()).map_err(|err| {
                    EngineMcpError::InvalidParams(format!("invalid 'cards' array: {err}"))
                })?;
            Some(parsed)
        }
    };
    let is_showcase = custom_cards.is_none();
    let batch = custom_cards.unwrap_or_else(canonical_showcase_batch);
    let report = compile_universal_card_batch(&batch);
    let check_report = compile_universal_card_batch(&batch);
    let deterministic = report == check_report && report.report_hash == check_report.report_hash;
    let outlier_tasks = prioritize_outliers(&report);
    let engine_health = check_engine_binding_health();
    let expected_family_count = MechanicBindingKind::ALL.len();
    let families_ok = if is_showcase {
        report.covered_mechanic_families.len() == expected_family_count
    } else {
        true
    };
    let passed = deterministic
        && report.total_cards == batch.len()
        && families_ok
        && engine_health.mechanics_all_passed
        && engine_health.subgame_bridge_ready;

    Ok(json!({
        "passed": passed,
        "total_cards": report.total_cards,
        "full_coverage_count": report.full_coverage_count,
        "partial_coverage_count": report.partial_coverage_count,
        "outlier_count": report.outlier_count,
        "full_coverage_pct": report.full_coverage_pct,
        "compiled_or_partial_pct": report.compiled_or_partial_pct,
        "covered_family_count": report.covered_mechanic_families.len(),
        "expected_family_count": expected_family_count,
        "covered_mechanic_families": report.covered_mechanic_families,
        "outlier_task_count": outlier_tasks.len(),
        "engine_health": engine_health,
        "report_hash": report.report_hash,
        "deterministic": deterministic,
        "outlier_tasks": outlier_tasks,
        "report": report,
    }))
}

pub(super) fn handle_plan_viewport_render_graph(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let target_raw = opt_str(map, "target")?.unwrap_or("all");
    let target_norm = target_raw.trim().to_ascii_lowercase();

    if target_norm == "all" {
        let report = plan_all_platform_viewports_showcase();
        let check_report = plan_all_platform_viewports_showcase();
        let deterministic =
            report == check_report && report.plans_digest == check_report.plans_digest;
        let dags_ok = validate_pass_dag(&report.desktop.passes).is_ok()
            && validate_pass_dag(&report.mobile.passes).is_ok()
            && validate_pass_dag(&report.webgpu.passes).is_ok();
        let hosiery_specs_ok = HosieryWeaveKind::ALL.iter().all(|weave| {
            let spec = weave.default_spec();
            PlatformRenderTarget::ALL.iter().all(|tgt| {
                let adapted = adapt_hosiery_spec_for_target(&spec, *tgt, 2);
                validate_hosiery_spec(&adapted.effective_spec, *tgt).is_ok()
                    && adapted.fallback_mode == tgt.hosiery_fallback_mode()
            })
        });
        let passed = deterministic
            && report.all_budgets_ok
            && report.hosiery_shader_valid
            && dags_ok
            && hosiery_specs_ok
            && report.desktop.hosiery_anisotropic_pass_active
            && !report.mobile.hosiery_anisotropic_pass_active
            && !report.webgpu.hosiery_anisotropic_pass_active;

        return Ok(json!({
            "passed": passed,
            "target": "all",
            "all_budgets_ok": report.all_budgets_ok,
            "hosiery_shader_valid": report.hosiery_shader_valid,
            "hosiery_specs_valid": hosiery_specs_ok,
            "dags_valid": dags_ok,
            "desktop_pass_count": report.desktop.passes.len(),
            "mobile_pass_count": report.mobile.passes.len(),
            "webgpu_pass_count": report.webgpu.passes.len(),
            "desktop_hosiery_anisotropic_active": report.desktop.hosiery_anisotropic_pass_active,
            "mobile_hosiery_anisotropic_active": report.mobile.hosiery_anisotropic_pass_active,
            "webgpu_hosiery_anisotropic_active": report.webgpu.hosiery_anisotropic_pass_active,
            "canonical_diff_scenes": report.canonical_diff_scenes,
            "rig_capsule_count": report.rig_capsule_count,
            "clarity_transition_secs": report.clarity_transition_secs,
            "plans_digest": report.plans_digest,
            "deterministic": deterministic,
            "report": report,
        }));
    }

    let (platform, default_w, default_h, default_heroes) = match target_norm.as_str() {
        "desktop" | "desktop_hardware_rt" => (
            PlatformRenderTarget::DesktopHardwareRt,
            1920_u64,
            1080_u64,
            2_u64,
        ),
        "mobile" | "mobile_hybrid_rt" => (
            PlatformRenderTarget::MobileHybridRt,
            1280_u64,
            720_u64,
            2_u64,
        ),
        "webgpu" | "browser_webgpu_pbr" => (
            PlatformRenderTarget::BrowserWebGpuPbr,
            1280_u64,
            720_u64,
            1_u64,
        ),
        other => {
            return Err(EngineMcpError::InvalidParams(format!(
                "invalid 'target' value '{other}' (expected 'all', 'desktop', 'mobile', or 'webgpu')"
            )));
        }
    };

    let width_u64 = opt_u64(map, "width", default_w)?;
    let height_u64 = opt_u64(map, "height", default_h)?;
    let heroes_u64 = opt_u64(map, "hero_3d_count", default_heroes)?;
    if width_u64 < 64 || height_u64 < 64 {
        return Err(EngineMcpError::InvalidParams(
            "viewport 'width' and 'height' must each be >= 64".to_owned(),
        ));
    }
    let width = u32::try_from(width_u64).map_err(|err| {
        EngineMcpError::InvalidParams(format!("width out of range ({width_u64}): {err}"))
    })?;
    let height = u32::try_from(height_u64).map_err(|err| {
        EngineMcpError::InvalidParams(format!("height out of range ({height_u64}): {err}"))
    })?;
    let hero_3d_count = usize::try_from(heroes_u64).map_err(|err| {
        EngineMcpError::InvalidParams(format!("hero_3d_count out of range ({heroes_u64}): {err}"))
    })?;

    let plan = plan_viewport_render_graph(platform, width, height, hero_3d_count);
    let check_plan = plan_viewport_render_graph(platform, width, height, hero_3d_count);
    let deterministic = plan == check_plan;
    let dag_ok = validate_pass_dag(&plan.passes).is_ok();
    let passed = deterministic && dag_ok && plan.frame_budget_ok && plan.vram_budget_ok;

    Ok(json!({
        "passed": passed,
        "target": platform.label(),
        "width": plan.width,
        "height": plan.height,
        "target_fps": plan.target_fps,
        "pass_count": plan.passes.len(),
        "total_estimated_ms": plan.total_estimated_ms,
        "total_vram_mb": plan.total_vram_mb,
        "frame_budget_ok": plan.frame_budget_ok,
        "vram_budget_ok": plan.vram_budget_ok,
        "dags_valid": dag_ok,
        "hosiery_anisotropic_pass_active": plan.hosiery_anisotropic_pass_active,
        "hosiery_mip_bias_ev": plan.hosiery_mip_bias_ev,
        "selected_tier": plan.selected_tier,
        "recommended_upscaler": plan.recommended_upscaler,
        "deterministic": deterministic,
        "plan": plan,
    }))
}

pub(super) fn handle_run_extended_qa_soak(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seed = opt_u64(map, "seed", DEFAULT_EXTENDED_SOAK_SEED)?;
    let report = run_extended_qa_soak(seed);
    let check_report = run_extended_qa_soak(seed);
    let deterministic = report == check_report && report.soak_digest == check_report.soak_digest;
    let passed = deterministic
        && report.all_passed
        && report.total_axes == SoakAxisKind::ALL.len()
        && report.passed_axes == report.total_axes
        && report.total_violations == 0;

    Ok(json!({
        "passed": passed,
        "seed": seed,
        "total_axes": report.total_axes,
        "passed_axes": report.passed_axes,
        "total_violations": report.total_violations,
        "all_passed": report.all_passed,
        "soak_digest": report.soak_digest,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_check_release_readiness_scorecard(
    map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let seed = opt_u64(map, "seed", DEFAULT_EXTENDED_SOAK_SEED)?;
    let soak_report: ExtendedQaSoakReport = match map.get("report") {
        None | Some(Value::Null) => run_extended_qa_soak(seed),
        Some(v) => serde_json::from_value(v.clone()).map_err(|err| {
            EngineMcpError::InvalidParams(format!("invalid 'report' object: {err}"))
        })?,
    };
    let scorecard = compute_release_readiness_scorecard(&soak_report);
    let passed = scorecard.ready_for_playtest && scorecard.blocking_issues.is_empty();

    Ok(json!({
        "passed": passed,
        "seed": seed,
        "game_crates_count": scorecard.game_crates_count,
        "soak_axes_passed": scorecard.soak_axes_passed,
        "soak_axes_total": scorecard.soak_axes_total,
        "overall_score_pct": scorecard.overall_score_pct,
        "ready_for_playtest": scorecard.ready_for_playtest,
        "blocking_issues": scorecard.blocking_issues,
        "soak_digest": soak_report.soak_digest,
        "scorecard": scorecard,
    }))
}

pub(super) fn run_card_factory_ci_check() -> (bool, String) {
    match handle_compile_universal_card_batch(&serde_json::Map::new()) {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "cards={}, families={}/{}, full={}, partial={}, outliers={}, det={}",
                v["total_cards"].as_u64().unwrap_or(0),
                v["covered_family_count"].as_u64().unwrap_or(0),
                v["expected_family_count"].as_u64().unwrap_or(0),
                v["full_coverage_count"].as_u64().unwrap_or(0),
                v["partial_coverage_count"].as_u64().unwrap_or(0),
                v["outlier_count"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("card factory error: {err}")),
    }
}

pub(super) fn run_viewport_render_plan_ci_check() -> (bool, String) {
    match handle_plan_viewport_render_graph(&serde_json::Map::new()) {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "budgets_ok={}, hosiery_shader={}, hosiery_specs={}, desktop_passes={}, mobile_passes={}, webgpu_passes={}, desktop_aniso={}",
                v["all_budgets_ok"].as_bool().unwrap_or(false),
                v["hosiery_shader_valid"].as_bool().unwrap_or(false),
                v["hosiery_specs_valid"].as_bool().unwrap_or(false),
                v["desktop_pass_count"].as_u64().unwrap_or(0),
                v["mobile_pass_count"].as_u64().unwrap_or(0),
                v["webgpu_pass_count"].as_u64().unwrap_or(0),
                v["desktop_hosiery_anisotropic_active"]
                    .as_bool()
                    .unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("viewport render plan error: {err}")),
    }
}

pub(super) fn run_extended_qa_and_scorecard_ci_check() -> (bool, String) {
    let soak = run_extended_qa_soak(DEFAULT_EXTENDED_SOAK_SEED);
    let soak_dup = run_extended_qa_soak(DEFAULT_EXTENDED_SOAK_SEED);
    let det_ok = soak == soak_dup && soak.soak_digest == soak_dup.soak_digest;
    let scorecard = compute_release_readiness_scorecard(&soak);

    let mut tampered = soak.clone();
    tampered.all_passed = false;
    tampered.total_violations = 1;
    let tampered_card = compute_release_readiness_scorecard(&tampered);
    let fail_closed_ok =
        !tampered_card.ready_for_playtest && !tampered_card.blocking_issues.is_empty();

    let ok = det_ok
        && soak.all_passed
        && soak.total_axes == SoakAxisKind::ALL.len()
        && soak.passed_axes == soak.total_axes
        && soak.total_violations == 0
        && scorecard.ready_for_playtest
        && scorecard.blocking_issues.is_empty()
        && fail_closed_ok;
    let detail = format!(
        "axes={}/{}, violations={}, score_pct={:.1}, ready={}, fail_closed={}, det={det_ok}",
        soak.passed_axes,
        soak.total_axes,
        soak.total_violations,
        scorecard.overall_score_pct,
        scorecard.ready_for_playtest,
        fail_closed_ok,
    );
    (ok, detail)
}

pub(super) fn handle_build_wgpu_pass_descriptors(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = build_wgpu_pass_descriptors_showcase();
    let check_report = build_wgpu_pass_descriptors_showcase();
    let deterministic =
        report == check_report && report.report_digest == check_report.report_digest;
    let webgpu_zero_accel = report.webgpu.passes.iter().all(|pass| {
        pass.bind_group_layouts.iter().all(|layout| {
            layout
                .entries
                .iter()
                .all(|entry| entry.resource_kind != BindResourceKind::AccelerationStructure)
        })
    });
    let uniform_struct_size = std::mem::size_of::<HosieryUniformBlock>();
    let uniform_aligned = uniform_struct_size == HOSIERY_UNIFORM_BLOCK_SIZE
        && uniform_struct_size == 48
        && uniform_struct_size.is_multiple_of(16)
        && report.hosiery_uniform_bytes == HOSIERY_UNIFORM_BLOCK_SIZE
        && report.hosiery_uniforms.len() == HosieryWeaveKind::ALL.len()
        && report.hosiery_uniforms.iter().all(|block| {
            block.as_bytes().len() == HOSIERY_UNIFORM_BLOCK_SIZE
                && block.pad == 0
                && block.pad_align == [0, 0]
        });
    let passed = deterministic
        && report.all_webgpu_checks_passed
        && report.webgpu.webgpu_compatible
        && webgpu_zero_accel
        && uniform_aligned
        && report.desktop.passes.len() == 10
        && report.mobile.passes.len() == 8
        && report.webgpu.passes.len() == 7;

    Ok(json!({
        "passed": passed,
        "desktop_pass_count": report.desktop.passes.len(),
        "mobile_pass_count": report.mobile.passes.len(),
        "webgpu_pass_count": report.webgpu.passes.len(),
        "all_webgpu_checks_passed": report.all_webgpu_checks_passed,
        "webgpu_compatible": report.webgpu.webgpu_compatible,
        "webgpu_zero_acceleration_structures": webgpu_zero_accel,
        "hosiery_uniform_bytes": report.hosiery_uniform_bytes,
        "hosiery_uniform_aligned_16b": uniform_aligned,
        "hosiery_uniform_count": report.hosiery_uniforms.len(),
        "report_digest": report.report_digest,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_run_multi_set_ingest_plan(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = run_multi_set_ingest_showcase();
    let check_report = run_multi_set_ingest_showcase();
    let deterministic = report == check_report && report.report_hash == check_report.report_hash;
    let passed = deterministic
        && report.completed_total == report.total_sets
        && report.total_sets == 3
        && report.resume_from_index == report.total_sets
        && report.total_cards_processed == 38
        && report.aggregate_coverage_pct >= report.effective_ratchet_min_coverage_pct
        && report.lfs_delta_verified
        && report.lfs_total_bytes_to_upload > 0
        && report.lfs_total_unchanged_oids == 2;

    Ok(json!({
        "passed": passed,
        "plan_id": report.plan_id,
        "completed_total": report.completed_total,
        "total_sets": report.total_sets,
        "resume_from_index": report.resume_from_index,
        "total_cards_processed": report.total_cards_processed,
        "aggregate_coverage_pct": report.aggregate_coverage_pct,
        "effective_ratchet_min_coverage_pct": report.effective_ratchet_min_coverage_pct,
        "lfs_delta_verified": report.lfs_delta_verified,
        "lfs_total_bytes_to_upload": report.lfs_total_bytes_to_upload,
        "lfs_total_unchanged_oids": report.lfs_total_unchanged_oids,
        "report_hash": report.report_hash,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_simulate_spectator_broadcast(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = simulate_spectator_broadcast_showcase();
    let check_report = simulate_spectator_broadcast_showcase();
    let deterministic = report == check_report;
    let win_prob_balanced = report.win_prob_history.is_balanced()
        && !report.win_prob_history.is_empty()
        && report
            .win_prob_history
            .samples()
            .iter()
            .all(|sample| sample.total_bps() == u32::from(TOTAL_WIN_PROB_BPS));
    let clip_reel_non_empty =
        !report.clip_reel.is_empty() && !report.exported_reel_json.trim().is_empty();
    let broadcast_digest = fnv1a_64(report.exported_reel_json.as_bytes());
    let passed = deterministic
        && report.redaction_gate_verified
        && report.caster_reveal_verified
        && report.zero_live_leak_verified
        && report.frames_rendered > 0
        && win_prob_balanced
        && report.largest_swing.is_some()
        && clip_reel_non_empty;

    Ok(json!({
        "passed": passed,
        "delay_ticks": report.delay_ticks,
        "redaction_gate_verified": report.redaction_gate_verified,
        "caster_reveal_verified": report.caster_reveal_verified,
        "zero_live_leak_verified": report.zero_live_leak_verified,
        "frames_rendered": report.frames_rendered,
        "win_prob_sample_count": report.win_prob_history.len(),
        "win_prob_total_bps": TOTAL_WIN_PROB_BPS,
        "win_prob_balanced": win_prob_balanced,
        "largest_swing": report.largest_swing,
        "clip_bookmark_count": report.clip_reel.len(),
        "clip_reel_json_bytes": report.exported_reel_json.len(),
        "broadcast_digest": broadcast_digest,
        "deterministic": deterministic,
        "report": report,
    }))
}

pub(super) fn handle_check_g25_platform_readiness(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let empty = serde_json::Map::new();
    let pass_descriptors = handle_build_wgpu_pass_descriptors(&empty)?;
    let multi_set_ingest = handle_run_multi_set_ingest_plan(&empty)?;
    let spectator_broadcast = handle_simulate_spectator_broadcast(&empty)?;

    let gpu_bridge_ready = pass_descriptors["passed"].as_bool() == Some(true);
    let multi_set_ingest_ready = multi_set_ingest["passed"].as_bool() == Some(true);
    let spectator_broadcast_ready = spectator_broadcast["passed"].as_bool() == Some(true);

    let mut blocking_issues = Vec::new();
    if !gpu_bridge_ready {
        blocking_issues.push("gpu_pass_descriptor_bridge_failed".to_owned());
    }
    if !multi_set_ingest_ready {
        blocking_issues.push("multi_set_ingest_plan_failed".to_owned());
    }
    if !spectator_broadcast_ready {
        blocking_issues.push("spectator_broadcast_verification_failed".to_owned());
    }

    let passed = gpu_bridge_ready
        && multi_set_ingest_ready
        && spectator_broadcast_ready
        && blocking_issues.is_empty();
    let readiness_digest = fnv1a_64(
        format!(
            "{}|{}|{}|{passed}",
            pass_descriptors["report_digest"].as_u64().unwrap_or(0),
            multi_set_ingest["report_hash"].as_u64().unwrap_or(0),
            spectator_broadcast["broadcast_digest"]
                .as_u64()
                .unwrap_or(0),
        )
        .as_bytes(),
    );

    Ok(json!({
        "passed": passed,
        "gpu_bridge_ready": gpu_bridge_ready,
        "multi_set_ingest_ready": multi_set_ingest_ready,
        "spectator_broadcast_ready": spectator_broadcast_ready,
        "blocking_issues": blocking_issues,
        "readiness_digest": readiness_digest,
        "pass_descriptor_bridge": {
            "desktop_pass_count": pass_descriptors["desktop_pass_count"],
            "mobile_pass_count": pass_descriptors["mobile_pass_count"],
            "webgpu_pass_count": pass_descriptors["webgpu_pass_count"],
            "hosiery_uniform_bytes": pass_descriptors["hosiery_uniform_bytes"],
            "hosiery_uniform_aligned_16b": pass_descriptors["hosiery_uniform_aligned_16b"],
            "report_digest": pass_descriptors["report_digest"],
        },
        "multi_set_ingest": {
            "completed_total": multi_set_ingest["completed_total"],
            "total_sets": multi_set_ingest["total_sets"],
            "total_cards_processed": multi_set_ingest["total_cards_processed"],
            "lfs_total_unchanged_oids": multi_set_ingest["lfs_total_unchanged_oids"],
            "report_hash": multi_set_ingest["report_hash"],
        },
        "spectator_broadcast": {
            "delay_ticks": spectator_broadcast["delay_ticks"],
            "frames_rendered": spectator_broadcast["frames_rendered"],
            "win_prob_sample_count": spectator_broadcast["win_prob_sample_count"],
            "win_prob_balanced": spectator_broadcast["win_prob_balanced"],
            "clip_bookmark_count": spectator_broadcast["clip_bookmark_count"],
            "broadcast_digest": spectator_broadcast["broadcast_digest"],
        },
    }))
}

pub(super) fn run_wgpu_pass_descriptors_ci_check() -> (bool, String) {
    match handle_build_wgpu_pass_descriptors(&serde_json::Map::new()) {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "desktop={}, mobile={}, webgpu={}, webgpu_ok={}, zero_rt_accel={}, hosiery_bytes={}, aligned_16b={}, uniforms={}, det={}",
                v["desktop_pass_count"].as_u64().unwrap_or(0),
                v["mobile_pass_count"].as_u64().unwrap_or(0),
                v["webgpu_pass_count"].as_u64().unwrap_or(0),
                v["webgpu_compatible"].as_bool().unwrap_or(false),
                v["webgpu_zero_acceleration_structures"]
                    .as_bool()
                    .unwrap_or(false),
                v["hosiery_uniform_bytes"].as_u64().unwrap_or(0),
                v["hosiery_uniform_aligned_16b"].as_bool().unwrap_or(false),
                v["hosiery_uniform_count"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("pass descriptor bridge error: {err}")),
    }
}

pub(super) fn run_multi_set_ingest_ci_check() -> (bool, String) {
    match handle_run_multi_set_ingest_plan(&serde_json::Map::new()) {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "sets={}/{}, cards={}, coverage_pct={:.1}, lfs_verified={}, dedup_oids={}, det={}",
                v["completed_total"].as_u64().unwrap_or(0),
                v["total_sets"].as_u64().unwrap_or(0),
                v["total_cards_processed"].as_u64().unwrap_or(0),
                v["aggregate_coverage_pct"].as_f64().unwrap_or(0.0),
                v["lfs_delta_verified"].as_bool().unwrap_or(false),
                v["lfs_total_unchanged_oids"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("multi-set ingest error: {err}")),
    }
}

pub(super) fn run_spectator_broadcast_ci_check() -> (bool, String) {
    match handle_simulate_spectator_broadcast(&serde_json::Map::new()) {
        Ok(v) => {
            let ok = v["passed"].as_bool() == Some(true);
            let detail = format!(
                "delay={}, frames={}, redacted={}, caster_reveal={}, zero_leak={}, winprob_balanced={}, clips={}, det={}",
                v["delay_ticks"].as_u64().unwrap_or(0),
                v["frames_rendered"].as_u64().unwrap_or(0),
                v["redaction_gate_verified"].as_bool().unwrap_or(false),
                v["caster_reveal_verified"].as_bool().unwrap_or(false),
                v["zero_live_leak_verified"].as_bool().unwrap_or(false),
                v["win_prob_balanced"].as_bool().unwrap_or(false),
                v["clip_bookmark_count"].as_u64().unwrap_or(0),
                v["deterministic"].as_bool().unwrap_or(false),
            );
            (ok, detail)
        }
        Err(err) => (false, format!("spectator broadcast error: {err}")),
    }
}

pub(super) fn handle_run_live_client_loop(
    _map: &serde_json::Map<String, Value>,
) -> Result<Value, EngineMcpError> {
    let report = run_live_client_loop_showcase();
    let check_report = run_live_client_loop_showcase();
    let deterministic = report == check_report && report.final_digest == check_report.final_digest;
    let all_screens_visited = ClientScreen::ALL
        .iter()
        .all(|screen| report.screens_visited.contains(screen));
    let starts_and_ends_on_title = report.screens_visited.first().copied()
        == Some(ClientScreen::Title)
        && report.screens_visited.last().copied() == Some(ClientScreen::Title);
    let distinct_screen_count = ClientScreen::ALL
        .iter()
        .filter(|screen| report.screens_visited.contains(screen))
        .count();
    let passed = deterministic
        && all_screens_visited
        && starts_and_ends_on_title
        && report.lifecycle.pause_resume_verified
        && report.lifecycle.disconnect_reconnect_verified
        && report.lifecycle.all_modes_verified
        && report.smoke.all_verified()
        && report.total_frames >= 10
        && report.final_digest != 0;

    Ok(json!({
        "passed": passed,
        "screen_count": distinct_screen_count,
        "expected_screen_count": ClientScreen::ALL.len(),
        "all_screens_visited": all_screens_visited,
        "starts_and_ends_on_title": starts_and_ends_on_title,
        "total_frames": report.total_frames,
        "total_ticks": report.total_ticks,
        "transition_count": report.transition_count,
        "pause_resume_verified": report.lifecycle.pause_resume_verified,
        "disconnect_reconnect_verified": report.lifecycle.disconnect_reconnect_verified,
        "all_modes_verified": report.lifecycle.all_modes_verified,
        "smoke_all_verified": report.smoke.all_verified(),
        "final_digest": report.final_digest,
        "deterministic": deterministic,
        "report": report,
    }))
}
