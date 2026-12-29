use std::collections::{BTreeMap, BTreeSet};

use ef_draft_sealed_gui_ux::{
    CardPool, ColorFilterMode, ColorMask, DraftCardInstance, DraftCardTemplate, DraftColor,
    DraftConfig, DraftPhase, LimitedArenaController, LimitedCardFilter, LimitedDeckbuilderState,
    LimitedMode, LimitedUiError, PackSlot, PassDirection, SEALED_MIN_DECK_SIZE, SEALED_PACK_COUNT,
    SEALED_POOL_SIZE, format_pass_code, pass_target_seat, passing_from_seat,
};
use ef_hsr_sets::CardRarity;
use ef_mtg_deckbuilder::{CardCatalogSnapshot, DeckList, parse_decklist};

const QA_SEED: u64 = 0xD0A7_5EA1_ED69_2026;

fn make_card(
    uid: u64,
    name: &str,
    colors: &[(DraftColor, u32)],
    mana_value: u32,
    is_land: bool,
) -> DraftCardInstance {
    let mut color_pips = BTreeMap::new();
    let mut color_vec = Vec::new();
    for &(color, pips) in colors {
        color_pips.insert(color, pips);
        color_vec.push(color);
    }
    DraftCardInstance {
        uid,
        template: DraftCardTemplate {
            card_id: format!("qa-{uid}"),
            name: name.to_owned(),
            set_code: "HSR".to_owned(),
            collector_number: Some(uid.to_string()),
            color_mask: ColorMask::from_colors(&color_vec),
            color_pips,
            mana_value,
            rarity: CardRarity::Common,
            type_line: if is_land {
                "Land".to_owned()
            } else {
                "Creature - Trailblazer".to_owned()
            },
            oracle_text: "QA test card.".to_owned(),
            path_tag: None,
            is_land,
            is_basic_land: false,
            is_legendary: false,
            power_rating: 50,
        },
        slot: PackSlot::Common,
        pack_origin: 0,
        seat_origin: 0,
    }
}

fn deck_multiset(deck: &DeckList, sideboard: bool) -> BTreeMap<String, u32> {
    let entries = if sideboard {
        &deck.sideboard
    } else {
        &deck.deck
    };
    let mut map = BTreeMap::new();
    for entry in entries {
        *map.entry(entry.name.clone()).or_insert(0) += entry.quantity;
    }
    map
}

#[test]
fn full_8p_3pack_24packs_360picks_zero_hidden_card_leaks_across_all_seats() {
    let pool = CardPool::from_hsr_combined();
    let mut ctrl = LimitedArenaController::new_standard_8p_draft(pool, QA_SEED).unwrap();
    let mut seen_pass_codes = Vec::new();

    // 3 rounds x 15 picks x 8 seats = 24 packs / 360 total picks.
    for step in 0..45usize {
        let round = step / 15;
        let expected_dir = match round {
            0 | 2 => PassDirection::Left,
            _ => PassDirection::Right,
        };
        let expected_code = format_pass_code(round, expected_dir);
        if seen_pass_codes.last().map(String::as_str) != Some(&expected_code) {
            seen_pass_codes.push(expected_code.clone());
        }

        // Capture ground truth packs & pools strictly from the engine to audit redaction.
        let engine = ctrl.draft_engine().unwrap();
        let pack_ids_before: Vec<usize> = (0..8)
            .map(|s| engine.current_pack_for(s).unwrap().pack_id)
            .collect();
        let all_pack_uids: Vec<BTreeSet<u64>> = (0..8)
            .map(|s| {
                engine
                    .current_pack_for(s)
                    .unwrap()
                    .cards
                    .iter()
                    .map(|c| c.uid)
                    .collect()
            })
            .collect();
        let all_pool_uids: Vec<BTreeSet<u64>> = (0..8)
            .map(|s| engine.seat_pool(s).unwrap().iter().map(|c| c.uid).collect())
            .collect();

        // Global conservation: opened-round active pack cards + drafted pool cards == 120 * (round + 1).
        let mut all_uids = BTreeSet::new();
        for set in all_pack_uids.iter().chain(all_pool_uids.iter()) {
            for &uid in set {
                assert!(all_uids.insert(uid), "duplicate uid {uid} at step {step}");
            }
        }
        assert_eq!(all_uids.len(), 120 * (round + 1));

        // Audit redacted view for EVERY seat (0..8) at EVERY pick step (0..45) = 360 audits.
        for viewer in 0..8usize {
            let view = ctrl.view_for_seat(viewer).unwrap();
            assert_eq!(view.phase, DraftPhase::WaitingForPicks);
            assert_eq!(view.pass_direction, expected_dir);
            assert_eq!(view.pass_code, expected_code);
            assert!(
                view.revealed_all_pools.is_none(),
                "pools leaked at step {step} for seat {viewer}"
            );

            let viewer_pack_uids: BTreeSet<u64> = view
                .active_pack
                .as_ref()
                .expect("active pack visible to viewer")
                .iter()
                .map(|c| c.uid)
                .collect();
            assert_eq!(viewer_pack_uids, all_pack_uids[viewer]);

            let viewer_pick_uids: BTreeSet<u64> = view.viewer_picks.iter().map(|c| c.uid).collect();
            assert_eq!(viewer_pick_uids, all_pool_uids[viewer]);

            for node in &view.pod_ring.seats {
                assert_eq!(
                    node.pass_target_seat,
                    pass_target_seat(node.seat_index, 8, expected_dir)
                );
                assert_eq!(
                    node.passing_from_seat,
                    passing_from_seat(node.seat_index, 8, expected_dir)
                );
                if node.seat_index == viewer {
                    assert!(node.is_viewer);
                    assert!(node.primary_colors.is_some());
                } else {
                    assert!(!node.is_viewer);
                    assert!(
                        node.primary_colors.is_none(),
                        "opponent primary_colors leaked at step {step} viewer={viewer} target={}",
                        node.seat_index
                    );
                }
            }

            // Ensure no other seat's active pack card UIDs or private pool UIDs appear in
            // viewer's exposed pack/picks fields.
            for other in 0..8usize {
                if other == viewer {
                    continue;
                }
                assert!(viewer_pack_uids.is_disjoint(&all_pack_uids[other]));
                assert!(viewer_pack_uids.is_disjoint(&all_pool_uids[other]));
                assert!(viewer_pick_uids.is_disjoint(&all_pack_uids[other]));
                assert!(viewer_pick_uids.is_disjoint(&all_pool_uids[other]));
            }
        }

        // Advance one synchronized pick step via seat 0.
        let pick_uid = ctrl.view_for_seat(0).unwrap().active_pack.unwrap()[0].uid;
        let _ = ctrl.lock_pick(0, pick_uid).unwrap();

        // Verify actual pack_id rotation matches pass neighbor wiring within the same round.
        if (step % 15) < 14 {
            let engine_after = ctrl.draft_engine().unwrap();
            for seat in 0..8usize {
                let expected_from = passing_from_seat(seat, 8, expected_dir);
                assert_eq!(
                    engine_after.current_pack_for(seat).unwrap().pack_id,
                    pack_ids_before[expected_from],
                    "pack rotation mismatch at step {step} seat {seat}"
                );
            }
        }
    }

    assert_eq!(seen_pass_codes, vec!["P1L", "P2R", "P3L"]);

    // Verify completion lifts redaction and every single seat exports a legal 40-card deck.
    let done_view = ctrl.view_for_seat(0).unwrap();
    assert_eq!(done_view.phase, DraftPhase::Complete);
    assert_eq!(done_view.pass_code, "DONE");
    assert!(done_view.active_pack.is_none());
    let revealed = done_view.revealed_all_pools.as_ref().unwrap();
    assert_eq!(revealed.len(), 8);
    assert!(
        done_view
            .pod_ring
            .seats
            .iter()
            .all(|n| n.primary_colors.is_some())
    );

    let mut all_final_uids = BTreeSet::new();
    for (seat, pool) in revealed.iter().enumerate() {
        assert_eq!(pool.len(), 45);
        for c in pool {
            assert!(all_final_uids.insert(c.uid));
        }
        let builder = ctrl.open_draft_deckbuilder(seat).unwrap();
        assert_eq!(builder.mode, LimitedMode::BoosterDraft);
        assert_eq!(builder.pool_size(), 45);
        let build = builder.auto_build_recommended().unwrap();
        assert!(build.legality.is_legal);
        assert_eq!(builder.mainboard_count(), 40);
        let exported = ctrl.export_decklist().unwrap();
        assert_eq!(exported.mainboard_count(), 40);
    }
    assert_eq!(all_final_uids.len(), 360);
    assert_eq!(ctrl.draft_engine().unwrap().pick_log().len(), 360);
}

#[test]
fn timer_auto_picks_full_8p_draft_deterministically_with_partial_and_oversized_ticks() {
    let pool_a = CardPool::from_hsr_combined();
    let pool_b = CardPool::from_hsr_combined();
    let mut ctrl_a = LimitedArenaController::new_standard_8p_draft(pool_a, QA_SEED + 1).unwrap();
    let mut ctrl_b = LimitedArenaController::new_standard_8p_draft(pool_b, QA_SEED + 1).unwrap();

    for step in 0..45usize {
        let before_a = ctrl_a.view_for_seat(0).unwrap();
        let pack_a = before_a.active_pack.as_ref().unwrap();
        let expected_best = pack_a
            .iter()
            .max_by(|a, b| {
                a.template
                    .power_rating
                    .cmp(&b.template.power_rating)
                    .then_with(|| b.uid.cmp(&a.uid))
            })
            .unwrap()
            .uid;

        // Drive A with partial ticks (15 + 15 + 15 = 45), B with oversized single tick (999).
        if step % 3 == 0 {
            assert!(ctrl_a.tick_timer(15).unwrap().is_none());
            assert!(ctrl_a.tick_timer(15).unwrap().is_none());
            let pick_a = ctrl_a.tick_timer(15).unwrap().unwrap();
            assert_eq!(pick_a.card_uid, expected_best);
        } else {
            let pick_a = ctrl_a.tick_timer(999).unwrap().unwrap();
            assert_eq!(pick_a.card_uid, expected_best);
        }
        let pick_b = ctrl_b.tick_timer(45).unwrap().unwrap();
        assert_eq!(pick_b.card_uid, expected_best);

        let after_a = ctrl_a.view_for_seat(0).unwrap();
        assert_eq!(after_a.last_auto_picked_card_uid, Some(expected_best));
        if step < 44 {
            assert_eq!(after_a.pick_timer_secs, after_a.pick_timer_limit_secs);
            assert!(!after_a.pick_timer_timed_out);
        }
    }

    // Post-completion timer ticks are safe no-ops.
    assert!(ctrl_a.tick_timer(100).unwrap().is_none());
    assert!(ctrl_b.tick_timer(100).unwrap().is_none());
    assert_eq!(ctrl_a.digest().unwrap(), ctrl_b.digest().unwrap());
    assert_eq!(
        ctrl_a.view_for_seat(0).unwrap().revealed_all_pools,
        ctrl_b.view_for_seat(0).unwrap().revealed_all_pools
    );
}

#[test]
fn nonzero_human_seat_draft_json_resume_matches_uninterrupted_run() {
    let pool = CardPool::from_hsr_combined();
    let cfg = DraftConfig::standard_8p(QA_SEED + 2);
    let mut uninterrupted = LimitedArenaController::new_booster_draft(pool, cfg, 5).unwrap();
    let mut checkpointed =
        LimitedArenaController::from_json(&uninterrupted.to_json().unwrap()).unwrap();

    for step in 0..45usize {
        if matches!(step, 5 | 15 | 30) {
            let mid_uid = checkpointed.view_for_seat(5).unwrap().active_pack.unwrap()[0].uid;
            checkpointed.reserve_card(5, Some(mid_uid)).unwrap();
            let raw = checkpointed.to_json().unwrap();
            checkpointed = LimitedArenaController::from_json(&raw).unwrap();
            assert_eq!(
                checkpointed.view_for_seat(5).unwrap().reserved_card_uid,
                Some(mid_uid)
            );
            checkpointed.lock_reserved_pick(5).unwrap();
        } else {
            let uid = checkpointed.view_for_seat(5).unwrap().active_pack.unwrap()[0].uid;
            checkpointed.lock_pick(5, uid).unwrap();
        }
        let u_uid = uninterrupted.view_for_seat(5).unwrap().active_pack.unwrap()[0].uid;
        uninterrupted.lock_pick(5, u_uid).unwrap();
    }

    assert_eq!(checkpointed.human_seat(), 5);
    assert_eq!(
        checkpointed.digest().unwrap(),
        uninterrupted.digest().unwrap()
    );
}

#[test]
fn sealed_6pack_90card_manual_build_basic_suggestion_and_exact_40card_roundtrip() {
    let mut ctrl = LimitedArenaController::new_standard_sealed(QA_SEED + 3).unwrap();
    let builder = ctrl.deckbuilder_mut().unwrap();
    assert_eq!(builder.packs_opened, SEALED_PACK_COUNT);
    assert_eq!(builder.pool_size(), SEALED_POOL_SIZE);

    // Filter down to a subset of non-land cards and manually move 23 into mainboard.
    let picked_uids: Vec<u64> = builder
        .pool_cards
        .iter()
        .filter(|c| !c.template.is_land)
        .take(23)
        .map(|c| c.uid)
        .collect();
    assert_eq!(picked_uids.len(), 23);

    for uid in picked_uids {
        assert_eq!(
            builder.toggle_card(uid).unwrap(),
            ef_draft_sealed_gui_ux::CardZone::Mainboard
        );
    }

    let illegal = builder.legality_status();
    assert!(!illegal.is_legal);
    assert_eq!(illegal.current_mainboard, 23);
    assert_eq!(illegal.missing_cards, 17);
    assert_eq!(illegal.sideboard_count, 67);
    assert!(matches!(
        builder.export_decklist(),
        Err(LimitedUiError::DeckTooSmall {
            min: 40,
            actual: 23
        })
    ));

    // suggest_basic_lands(40) must NOT mutate builder state.
    let suggestion = builder.suggest_basic_lands(SEALED_MIN_DECK_SIZE);
    assert_eq!(suggestion.total(), 17);
    assert_eq!(builder.basic_lands.total(), 0);

    // Apply suggestion -> exact 40-card legal build.
    let applied = builder.apply_suggested_basic_lands(SEALED_MIN_DECK_SIZE);
    assert_eq!(applied, suggestion);
    assert_eq!(builder.mainboard_count(), 40);
    let legal = builder.legality_status();
    assert!(legal.is_legal);
    assert_eq!(legal.current_mainboard, 40);
    assert_eq!(legal.missing_cards, 0);

    // Curve histogram sums exactly to nonland_count.
    let curve_sum: usize = builder.curve_histogram().iter().map(|b| b.count).sum();
    assert_eq!(curve_sum, legal.nonland_count);

    // Validate through ef-draft-sealed-engine.
    let validated = builder.validate_and_build().unwrap();
    assert!(validated.legality.is_legal);
    assert_eq!(validated.legality.mainboard_count, 40);

    // Exact 40-card DeckList <-> MTGA text parse round-trip (both mainboard AND sideboard).
    let exported_deck = builder.export_decklist().unwrap();
    assert_eq!(exported_deck.mainboard_count(), 40);
    assert_eq!(exported_deck.sideboard_count(), 67);
    let exported_text = builder.export_decklist_text().unwrap();
    let reparsed = parse_decklist(&exported_text).unwrap();
    assert_eq!(reparsed.mainboard_count(), 40);
    assert_eq!(reparsed.sideboard_count(), 67);
    assert_eq!(
        deck_multiset(&exported_deck, false),
        deck_multiset(&reparsed, false)
    );
    assert_eq!(
        deck_multiset(&exported_deck, true),
        deck_multiset(&reparsed, true)
    );

    // JSON round-trip preserves exact exported decklist & digest.
    let json = ctrl.to_json().unwrap();
    let restored = LimitedArenaController::from_json(&json).unwrap();
    assert_eq!(ctrl.digest().unwrap(), restored.digest().unwrap());
    assert_eq!(restored.export_decklist().unwrap().mainboard_count(), 40);
}

#[test]
fn sealed_suggest_basic_lands_and_filter_edge_cases() {
    let mut cards = Vec::new();
    for i in 0..42u64 {
        cards.push(make_card(
            i + 1,
            &format!("RedSpell{i}"),
            &[(DraftColor::Red, 1)],
            2,
            false,
        ));
    }
    cards.push(make_card(
        100,
        "OffColorDual",
        &[(DraftColor::Green, 2), (DraftColor::White, 2)],
        0,
        true,
    ));

    let mut builder = LimitedDeckbuilderState::from_draft_pool(
        cards,
        "Edge Pool",
        42,
        1,
        CardCatalogSnapshot::new(vec![]),
    );

    // Empty mainboard -> 40 basics distributed evenly (8 each).
    let empty_sugg = builder.suggest_basic_lands(40);
    assert_eq!(empty_sugg.total(), 40);
    assert_eq!(empty_sugg.plains, 8);
    assert_eq!(empty_sugg.island, 8);
    assert_eq!(empty_sugg.swamp, 8);
    assert_eq!(empty_sugg.mountain, 8);
    assert_eq!(empty_sugg.forest, 8);

    // 10 red spells + 1 non-basic land (total 11) -> 29 Mountains (land pips ignored!).
    for uid in 1..=10u64 {
        builder.move_to_mainboard(uid).unwrap();
    }
    builder.move_to_mainboard(100).unwrap();
    let red_plus_land = builder.suggest_basic_lands(40);
    assert_eq!(red_plus_land.total(), 29);
    assert_eq!(red_plus_land.mountain, 29);
    assert_eq!(red_plus_land.forest, 0);
    assert_eq!(red_plus_land.plains, 0);

    // Exactly 40 cards -> 0 basics suggested.
    for uid in 11..=39u64 {
        builder.move_to_mainboard(uid).unwrap();
    }
    assert_eq!(builder.mainboard_uids.len(), 40);
    assert_eq!(builder.suggest_basic_lands(40).total(), 0);

    // Over 40 cards (43 cards) -> 0 basics suggested.
    for uid in 40..=42u64 {
        builder.move_to_mainboard(uid).unwrap();
    }
    assert_eq!(builder.mainboard_uids.len(), 43);
    assert_eq!(builder.suggest_basic_lands(40).total(), 0);

    // ColorFilterMode::Any with empty mask matches colorless only.
    builder.set_filter(LimitedCardFilter {
        colors: Some(ColorMask::EMPTY),
        color_mode: ColorFilterMode::Any,
        ..Default::default()
    });
    assert!(builder.filtered_mainboard().is_empty());

    // ColorFilterMode::Exact matches green+white land precisely.
    builder.set_filter(LimitedCardFilter {
        colors: Some(ColorMask::from_colors(&[
            DraftColor::Green,
            DraftColor::White,
        ])),
        color_mode: ColorFilterMode::Exact,
        ..Default::default()
    });
    assert_eq!(builder.filtered_mainboard().len(), 1);
    assert_eq!(builder.filtered_mainboard()[0].uid, 100);
}
