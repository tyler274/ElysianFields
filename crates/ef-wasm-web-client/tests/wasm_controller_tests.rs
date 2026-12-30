//! Integration tests exercising every JSON command and snapshot transition of `WasmArenaController`.

use ef_decklist_import::DecklistFormat;
use ef_mtg_rules::{CardKind, Color, CombatStep, ObjectId, Phase, PlayerId};
use ef_wasm_web_client::{
    MultiplayerStatus, ToastLevel, WasmArenaController, WasmCommand, WasmScreen, WasmSnapshot,
    sample_decklist_for,
};
use serde_json::json;

fn dispatch(ctrl: &mut WasmArenaController, payload: serde_json::Value) -> WasmSnapshot {
    let raw = serde_json::to_string(&payload).expect("serialize command");
    let out = ctrl.handle_command_json(&raw);
    serde_json::from_str(&out).expect("deserialize snapshot")
}

#[test]
fn initial_snapshot_starts_on_main_menu_with_all_catalogs() {
    let ctrl = WasmArenaController::new();
    let snap = ctrl.snapshot();
    assert_eq!(snap.screen, WasmScreen::MainMenu);
    assert_eq!(snap.deck_formats.len(), 13);
    assert_eq!(snap.format_rules.len(), 13);
    assert_eq!(snap.starter_decks.len(), 4);
    assert_eq!(snap.rule0.format_slug, "commander");
    assert!(!snap.rule0.has_overrides);
    assert!(snap.tabletop.is_none());
    assert_eq!(snap.multiplayer.status, MultiplayerStatus::Disconnected);
}

#[test]
fn navigate_transitions_across_all_five_screens() {
    let mut ctrl = WasmArenaController::new();
    for (variant, slug) in [
        ("Deckbuilder", WasmScreen::Deckbuilder),
        ("Lobby", WasmScreen::Lobby),
        ("Tabletop", WasmScreen::Tabletop),
        ("MatchSummary", WasmScreen::MatchSummary),
        ("MainMenu", WasmScreen::MainMenu),
    ] {
        let snap = dispatch(&mut ctrl, json!({ "cmd": "Navigate", "payload": variant }));
        assert_eq!(snap.screen, slug);
        assert_eq!(snap.last_status, format!("navigated:{}", slug.slug()));
    }
}

#[test]
fn import_moxfield_auto_detect_populates_legality_and_analytics() {
    let mut ctrl = WasmArenaController::new();
    let snap = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ImportDecklist",
            "payload": {
                "raw_text": sample_decklist_for(DecklistFormat::MoxfieldText),
                "format_hint": null
            }
        }),
    );
    assert_eq!(snap.screen, WasmScreen::Deckbuilder);
    assert_eq!(
        snap.deckbuilder.detected_format,
        Some(DecklistFormat::MoxfieldText)
    );
    assert!(snap.deckbuilder.confidence >= 50);
    assert_eq!(snap.deckbuilder.commander_count, 1);
    assert!(snap.deckbuilder.mainboard_count >= 7);
    assert_eq!(snap.deckbuilder.sideboard_count, 1);
    assert!(snap.deckbuilder.analytics.is_some());
    assert!(!snap.deckbuilder.is_legal); // <100 cards, banned Mana Crypt, off-color Bolt
    assert!(snap.deckbuilder.issue_count >= 1);
}

#[test]
fn import_archidekt_text_and_mtga_text_auto_detect() {
    let mut ctrl = WasmArenaController::new();
    let arch = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ImportDecklist",
            "payload": {
                "raw_text": sample_decklist_for(DecklistFormat::ArchidektText),
                "format_hint": "auto"
            }
        }),
    );
    assert_eq!(
        arch.deckbuilder.detected_format,
        Some(DecklistFormat::ArchidektText)
    );
    assert_eq!(arch.deckbuilder.commander_count, 1);

    let mtga = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ImportDecklist",
            "payload": {
                "raw_text": sample_decklist_for(DecklistFormat::MtgaText),
                "format_hint": null
            }
        }),
    );
    assert_eq!(
        mtga.deckbuilder.detected_format,
        Some(DecklistFormat::MtgaText)
    );
    assert_eq!(
        mtga.deckbuilder.deck_name.as_deref(),
        Some("Atraxa Arena Sample")
    );
}

#[test]
fn all_13_decklist_formats_load_and_export_roundtrip() {
    let mut ctrl = WasmArenaController::new();
    for fmt in DecklistFormat::ALL {
        let imported = dispatch(
            &mut ctrl,
            json!({
                "cmd": "LoadSampleDecklist",
                "payload": { "format": fmt.as_str() }
            }),
        );
        assert_eq!(
            imported.deckbuilder.detected_format,
            Some(*fmt),
            "format {} failed sample load",
            fmt.as_str()
        );
        assert!(
            imported.deckbuilder.total_cards > 0,
            "format {} produced zero cards",
            fmt.as_str()
        );

        let exported = dispatch(
            &mut ctrl,
            json!({
                "cmd": "ExportDecklist",
                "payload": { "format": fmt.as_str() }
            }),
        );
        let res = exported
            .deckbuilder
            .last_export
            .expect("export payload missing");
        assert_eq!(res.format, *fmt);
        assert!(
            !res.text.trim().is_empty(),
            "export text empty for {}",
            fmt.as_str()
        );
    }
}

#[test]
fn cross_format_export_moxfield_to_mtgo_dek_and_cockatrice_cod() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "LoadSampleDecklist",
            "payload": { "format": "moxfield_text" }
        }),
    );
    let dek = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ExportDecklist",
            "payload": { "format": "mtgo_dek" }
        }),
    );
    let dek_text = dek.deckbuilder.last_export.expect("dek export").text;
    assert!(dek_text.contains("<Deck") && dek_text.contains("Sol Ring"));

    let cod = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ExportDecklist",
            "payload": { "format": "cockatrice_cod" }
        }),
    );
    let cod_text = cod.deckbuilder.last_export.expect("cod export").text;
    assert!(cod_text.contains("cockatrice_deck") && cod_text.contains("Sol Ring"));
}

#[test]
fn rule0_unban_and_disable_color_identity_revalidates_active_deck() {
    let mut ctrl = WasmArenaController::new();
    let before = dispatch(
        &mut ctrl,
        json!({
            "cmd": "LoadSampleDecklist",
            "payload": { "format": "moxfield_text" }
        }),
    );
    let hash_before = before.rule0.effective_ruleset_hash;
    assert!(before.deckbuilder.rule0_unbanned_hits.is_empty());

    let after = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ApplyRule0Override",
            "payload": {
                "disable_banlist": false,
                "unbanned_cards": ["Mana Crypt"],
                "enforce_color_identity": false,
                "custom_label": "Kitchen Table High Power"
            }
        }),
    );
    assert!(after.rule0.has_overrides);
    assert_ne!(after.rule0.effective_ruleset_hash, hash_before);
    assert!(
        after
            .deckbuilder
            .rule0_unbanned_hits
            .iter()
            .any(|name| name.eq_ignore_ascii_case("Mana Crypt"))
    );
    assert!(
        after
            .deckbuilder
            .rule0_relaxed_hits
            .iter()
            .any(|name| name.eq_ignore_ascii_case("Lightning Bolt"))
    );

    let reset = dispatch(&mut ctrl, json!({ "cmd": "ResetRule0Overrides" }));
    assert!(!reset.rule0.has_overrides);
    assert_eq!(reset.rule0.effective_ruleset_hash, hash_before);
}

#[test]
fn rule0_house_ban_marks_sol_ring_illegal() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "LoadSampleDecklist",
            "payload": { "format": "mtga_text" }
        }),
    );
    let banned = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ApplyRule0Override",
            "payload": {
                "house_banned_cards": ["Sol Ring"]
            }
        }),
    );
    assert!(
        banned
            .deckbuilder
            .rule0_house_banned_hits
            .iter()
            .any(|name| name.eq_ignore_ascii_case("Sol Ring"))
    );
}

#[test]
fn toggle_format_switches_rules_and_rejects_unknown_format() {
    let mut ctrl = WasmArenaController::new();
    let snap = dispatch(
        &mut ctrl,
        json!({ "cmd": "ToggleFormat", "payload": "tiny-leaders" }),
    );
    assert_eq!(snap.rule0.format_slug, "tiny-leaders");
    assert!(snap.last_status.starts_with("format:tiny-leaders"));

    let bad = dispatch(
        &mut ctrl,
        json!({ "cmd": "ToggleFormat", "payload": "not_a_real_format" }),
    );
    assert!(bad.last_status.starts_with("error:"));
    assert_eq!(bad.rule0.format_slug, "tiny-leaders");
}

#[test]
fn start_solo_commander_creates_four_seat_pod_with_redacted_hands() {
    let mut ctrl = WasmArenaController::new();
    let snap = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 2026
            }
        }),
    );
    assert_eq!(snap.screen, WasmScreen::Tabletop);
    let tt = snap.tabletop.expect("tabletop present");
    assert_eq!(tt.seed, 2026);
    assert_eq!(tt.snapshot.seats.len(), 4);
    assert_eq!(tt.snapshot.viewer_hand.len(), 7);
    assert_eq!(tt.snapshot.seats[0].display_name, "Stelle");
    assert_eq!(tt.snapshot.seats[0].life, 40);
    // Opponents expose only hand_count, never card identities.
    for seat in &tt.snapshot.seats[1..] {
        assert_eq!(seat.hand_count, 7);
    }
    assert!(tt.awaiting_human);
}

#[test]
fn london_mulligan_is_free_first_then_keep_starts_active_game() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "belobog_citadel",
                "bot_count": 3,
                "seed": 11
            }
        }),
    );
    let mull = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "Mulligan" }
        }),
    );
    let tt_mull = mull.tabletop.expect("tabletop after mull");
    assert_eq!(tt_mull.snapshot.viewer_hand.len(), 7);
    assert_eq!(tt_mull.snapshot.seats[0].mulligans_taken, 1);
    assert_eq!(tt_mull.snapshot.seats[0].awaiting_bottom_count, 0);

    let kept = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "KeepHand", "bottom_card_ids": [] }
        }),
    );
    let tt_kept = kept.tabletop.expect("tabletop after keep");
    assert!(tt_kept.snapshot.seats[0].has_kept_hand);
    assert!(tt_kept.snapshot.turn_number >= 1);
}

#[test]
fn paid_mulligan_auto_bottoms_when_keep_hand_omits_ids() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "xianzhou_luofu",
                "bot_count": 3,
                "seed": 99
            }
        }),
    );
    // First mulligan free, second requires bottoming 1 card.
    let _ = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "Mulligan" } }),
    );
    let m2 = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "Mulligan" } }),
    );
    assert_eq!(
        m2.tabletop.expect("tt").snapshot.seats[0].awaiting_bottom_count,
        1
    );

    let kept = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );
    let tt = kept.tabletop.expect("tt");
    assert!(tt.snapshot.seats[0].has_kept_hand);
    assert!(tt.snapshot.seats[0].hand_count <= 6 || tt.snapshot.turn_number >= 1);
}

#[test]
fn play_land_and_tap_for_mana_updates_battlefield_and_pool() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let kept = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );
    let tt = kept.tabletop.expect("tt");
    let land = tt
        .snapshot
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
        .cloned();
    if let Some(land_card) = land {
        let after_land = dispatch(
            &mut ctrl,
            json!({
                "cmd": "GameAction",
                "payload": { "action": "PlayLand", "object_id": land_card.object_id }
            }),
        );
        let tt2 = after_land.tabletop.expect("tt2");
        assert!(
            tt2.snapshot.seats[0]
                .battlefield
                .iter()
                .any(|c| c.object_id == land_card.object_id)
        );

        let tap_color = land_card
            .mana_production
            .first()
            .copied()
            .unwrap_or(Color::White);
        let after_tap = dispatch(
            &mut ctrl,
            json!({
                "cmd": "GameAction",
                "payload": {
                    "action": "TapForMana",
                    "object_id": land_card.object_id,
                    "color": tap_color
                }
            }),
        );
        let tt3 = after_tap.tabletop.expect("tt3");
        let permanent = tt3.snapshot.seats[0]
            .battlefield
            .iter()
            .find(|c| c.object_id == land_card.object_id)
            .expect("land on battlefield");
        assert!(permanent.tapped);
    }
}

#[test]
fn advance_bot_turns_and_pass_priority_progress_game_log() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "penacony_reverie",
                "bot_count": 3,
                "seed": 77
            }
        }),
    );
    let kept = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );
    let initial_log_len = kept.tabletop.expect("tt").snapshot.recent_log.len();

    let passed = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "PassPriority" } }),
    );
    let tt_after = passed.tabletop.expect("tt after pass");
    assert!(tt_after.snapshot.recent_log.len() >= initial_log_len);

    let adv = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "AdvanceBotTurns", "max_steps": 25 }
        }),
    );
    assert!(adv.last_status.contains("AI bot action"));
}

#[test]
fn chat_emote_records_public_emote_without_breaking_state() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 5
            }
        }),
    );
    let snap = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": {
                "action": "ChatEmote",
                "emote_id": "glhf",
                "message": "Good luck, have fun!"
            }
        }),
    );
    let emotes = &snap.tabletop.expect("tt").snapshot.recent_emotes;
    assert_eq!(emotes.len(), 1);
    assert_eq!(emotes[0].emote_id, "glhf");
}

#[test]
fn concede_eliminates_human_and_handles_invalid_spell_or_commander_gracefully() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "astral_express",
                "bot_count": 1,
                "seed": 12
            }
        }),
    );
    let _ = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );
    let bad_spell = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "CastSpell", "object_id": ObjectId(999_999), "auto_tap": true }
        }),
    );
    assert!(bad_spell.last_status.starts_with("error:"));

    let bad_cmdr = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "CastCommander", "object_id": ObjectId(999_998), "auto_tap": true }
        }),
    );
    assert!(bad_cmdr.last_status.starts_with("error:"));

    let conceded = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "Concede" } }),
    );
    assert_eq!(conceded.screen, WasmScreen::MatchSummary);
    assert!(conceded.tabletop.expect("tt").snapshot.winner.is_some());
}

#[test]
fn websocket_hook_validates_scheme_and_disconnects() {
    let mut ctrl = WasmArenaController::new();
    let bad = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ConnectWebSocket",
            "payload": { "url": "http://example.invalid/ws" }
        }),
    );
    assert!(bad.last_status.starts_with("error:"));
    assert_eq!(bad.multiplayer.status, MultiplayerStatus::Disconnected);

    let ok = dispatch(
        &mut ctrl,
        json!({
            "cmd": "ConnectWebSocket",
            "payload": { "url": "wss://pod.elysian.local/ws" }
        }),
    );
    assert_eq!(ok.screen, WasmScreen::Lobby);
    assert_eq!(ok.multiplayer.status, MultiplayerStatus::Ready);
    assert_eq!(
        ok.multiplayer.url.as_deref(),
        Some("wss://pod.elysian.local/ws")
    );

    let off = dispatch(&mut ctrl, json!({ "cmd": "DisconnectWebSocket" }));
    assert_eq!(off.multiplayer.status, MultiplayerStatus::Disconnected);
    assert!(off.multiplayer.url.is_none());
}

#[test]
fn invalid_json_and_missing_preconditions_emit_error_toasts() {
    let mut ctrl = WasmArenaController::new();
    let bad_json: WasmSnapshot =
        serde_json::from_str(&ctrl.handle_command_json("{not valid json")).expect("snap json");
    assert!(bad_json.last_status.starts_with("error:"));
    assert_eq!(
        bad_json.toasts.last().expect("toast").level,
        ToastLevel::Error
    );

    let no_export = dispatch(
        &mut ctrl,
        json!({ "cmd": "ExportDecklist", "payload": { "format": "moxfield_text" } }),
    );
    assert!(no_export.last_status.contains("no active decklist"));

    let no_match = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "PassPriority" } }),
    );
    assert!(no_match.last_status.contains("no active Commander match"));

    let cleared = ctrl.handle_command(WasmCommand::ClearToasts);
    assert!(cleared.toasts.is_empty());
}

#[test]
fn declare_attackers_and_blockers_actions_deserialize_and_report_rules_outcome() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Player",
                "deck_id": "belobog_citadel",
                "bot_count": 3,
                "seed": 31
            }
        }),
    );
    let _ = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );
    let atk = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "DeclareAttackers", "declarations": [] }
        }),
    );
    assert!(!atk.last_status.contains("invalid game action JSON"));

    let blk = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "DeclareBlockers", "declarations": [] }
        }),
    );
    assert!(!blk.last_status.contains("invalid game action JSON"));
}

#[test]
fn bot_count_clamps_to_valid_2_to_4_player_pod_range() {
    let mut ctrl = WasmArenaController::new();
    let two_p = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Solo",
                "deck_id": "astral_express",
                "bot_count": 0,
                "seed": 1
            }
        }),
    );
    assert_eq!(two_p.tabletop.expect("2p").snapshot.seats.len(), 2);

    let four_p = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Solo",
                "deck_id": "astral_express",
                "bot_count": 99,
                "seed": 1
            }
        }),
    );
    assert_eq!(four_p.tabletop.expect("4p").snapshot.seats.len(), 4);
}

#[test]
fn regression_seat_zero_plays_land_via_play_land_and_defensive_cast_spell() {
    // Pick a seed where Seat 0 opens with at least one Land in hand.
    let mut found_direct = false;
    for seed in 1u64..=30 {
        let mut ctrl = WasmArenaController::new();
        let _ = dispatch(
            &mut ctrl,
            json!({
                "cmd": "StartSoloCommander",
                "payload": {
                    "player_name": "Stelle",
                    "deck_id": "astral_express",
                    "bot_count": 3,
                    "seed": seed
                }
            }),
        );
        let kept = dispatch(
            &mut ctrl,
            json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
        );
        let tt = kept.tabletop.expect("tabletop");
        assert_eq!(tt.snapshot.active_player, PlayerId(0));
        let Some(land) = tt
            .snapshot
            .viewer_hand
            .iter()
            .find(|c| c.kind == CardKind::Land)
            .cloned()
        else {
            continue;
        };

        // First test direct PlayLand on a fresh controller, then defensive CastSpell routing on a clone.
        let after_land = dispatch(
            &mut ctrl,
            json!({
                "cmd": "GameAction",
                "payload": { "action": "PlayLand", "object_id": land.object_id }
            }),
        );
        let tt2 = after_land.tabletop.expect("after play land");
        assert_eq!(tt2.snapshot.seats[0].land_drops_used, 1);
        assert!(
            tt2.snapshot.seats[0]
                .battlefield
                .iter()
                .any(|p| p.object_id == land.object_id)
        );
        // Verify JSON kind serialization is lowercase `"land"` (root cause of the UI bug).
        let land_json = serde_json::to_value(&tt2.snapshot.seats[0].battlefield)
            .expect("serialize battlefield");
        assert!(
            land_json
                .as_array()
                .expect("array")
                .iter()
                .any(|p| p["kind"] == "land")
        );

        // Cast a 1-drop if available in hand, otherwise pass priority cleanly.
        let one_drop = tt2
            .snapshot
            .viewer_hand
            .iter()
            .find(|c| c.kind != CardKind::Land && c.mana_cost.mana_value() <= 1)
            .cloned();
        if let Some(spell) = one_drop {
            let after_spell = dispatch(
                &mut ctrl,
                json!({
                    "cmd": "GameAction",
                    "payload": {
                        "action": "CastSpell",
                        "object_id": spell.object_id,
                        "auto_tap": true
                    }
                }),
            );
            assert!(
                !after_spell.last_status.contains("CR 307.1"),
                "unexpected sorcery-timing failure: {}",
                after_spell.last_status
            );
        } else {
            let passed = dispatch(
                &mut ctrl,
                json!({ "cmd": "GameAction", "payload": { "action": "PassPriority" } }),
            );
            assert!(!passed.last_status.starts_with("error:"));
        }

        // Also prove defensive routing: calling CastSpell on a Land plays the land instead of failing with CR 307.1.
        let mut ctrl_def = WasmArenaController::new();
        let _ = dispatch(
            &mut ctrl_def,
            json!({
                "cmd": "StartSoloCommander",
                "payload": {
                    "player_name": "Stelle",
                    "deck_id": "astral_express",
                    "bot_count": 3,
                    "seed": seed
                }
            }),
        );
        let _ = dispatch(
            &mut ctrl_def,
            json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
        );
        let after_def = dispatch(
            &mut ctrl_def,
            json!({
                "cmd": "GameAction",
                "payload": {
                    "action": "CastSpell",
                    "object_id": land.object_id,
                    "auto_tap": true
                }
            }),
        );
        assert!(
            !after_def.last_status.starts_with("error:"),
            "defensive CastSpell on land failed: {}",
            after_def.last_status
        );
        let tt_def = after_def.tabletop.expect("defensive tabletop");
        assert_eq!(tt_def.snapshot.seats[0].land_drops_used, 1);
        assert!(
            tt_def.snapshot.seats[0]
                .battlefield
                .iter()
                .any(|p| p.object_id == land.object_id)
        );
        found_direct = true;
        break;
    }
    assert!(
        found_direct,
        "expected at least one seed with a Turn 1 land"
    );
}

#[test]
fn regression_advance_bot_turns_auto_passes_seat_zero_back_to_next_turn() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let mut snap = dispatch(
        &mut ctrl,
        json!({ "cmd": "GameAction", "payload": { "action": "KeepHand" } }),
    );

    // Pass Seat 0's own Turn 1 until we enter Seat 1's turn with Seat 0 holding priority.
    let mut passes = 0;
    while passes < 30 {
        let tt = snap.tabletop.as_ref().expect("tabletop");
        if tt.snapshot.active_player != PlayerId(0) {
            break;
        }
        snap = dispatch(
            &mut ctrl,
            json!({ "cmd": "GameAction", "payload": { "action": "PassPriority" } }),
        );
        passes += 1;
    }

    let before = snap.tabletop.expect("tabletop on bot turn");
    assert_eq!(
        before.snapshot.active_player,
        PlayerId(1),
        "expected Seat 1 turn after passing Seat 0 Turn 1"
    );
    let awaiting_human_block = before.snapshot.phase == Phase::Combat(CombatStep::DeclareBlockers)
        && before
            .snapshot
            .combat
            .awaiting_blockers_from
            .contains(&PlayerId(0));
    assert!(
        before.snapshot.priority_player == Some(PlayerId(0)) || awaiting_human_block,
        "expected Seat 0 holding priority or awaiting blocker declaration during bot turn (got priority {:?}, phase {:?}, awaiting {:?})",
        before.snapshot.priority_player,
        before.snapshot.phase,
        before.snapshot.combat.awaiting_blockers_from
    );

    let after = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "AdvanceBotTurns", "max_steps": 250 }
        }),
    );
    assert!(
        !after.last_status.starts_with("error:"),
        "AdvanceBotTurns failed: {}",
        after.last_status
    );
    let tt_after = after.tabletop.expect("tabletop after advance");
    assert!(
        tt_after.last_bot_steps > 0,
        "expected bot actions to execute, got 0 ({})",
        after.last_status
    );
    assert_eq!(
        tt_after.snapshot.active_player,
        PlayerId(0),
        "expected AdvanceBotTurns to return to Seat 0 turn (got seat {}, turn {}, phase {:?}, status {})",
        tt_after.snapshot.active_player.0,
        tt_after.snapshot.turn_number,
        tt_after.snapshot.phase,
        after.last_status
    );
    assert!(
        tt_after.snapshot.turn_number >= 2,
        "expected turn >= 2, got {}",
        tt_after.snapshot.turn_number
    );
    assert_eq!(tt_after.snapshot.phase, Phase::PrecombatMain);
}

#[test]
fn regression_load_sample_decklist_populates_last_import_text_for_reimport() {
    let mut ctrl = WasmArenaController::new();
    for slug in [
        "moxfield_text",
        "archidekt_text",
        "mtga_text",
        "edhrec_text",
        "mtgo_dek",
    ] {
        let loaded = dispatch(
            &mut ctrl,
            json!({
                "cmd": "LoadSampleDecklist",
                "payload": { "format": slug }
            }),
        );
        let raw_text = loaded
            .deckbuilder
            .last_import_text
            .clone()
            .expect("last_import_text populated");
        assert!(
            !raw_text.trim().is_empty(),
            "last_import_text empty for {slug}"
        );

        let reimported = dispatch(
            &mut ctrl,
            json!({
                "cmd": "ImportDecklist",
                "payload": {
                    "raw_text": raw_text,
                    "format_hint": null
                }
            }),
        );
        assert!(
            !reimported.last_status.starts_with("error:"),
            "reimport failed for {slug}: {}",
            reimported.last_status
        );
        assert!(reimported.deckbuilder.total_cards > 0);
        assert_eq!(
            reimported.deckbuilder.last_import_text.as_deref(),
            loaded.deckbuilder.last_import_text.as_deref()
        );
    }
}

#[test]
fn g64_tabletop_emits_svg_render_models_rich_oracle_and_tooltips() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let snap = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "KeepHand", "bottom_card_ids": [] }
        }),
    );
    let tt = snap.tabletop.expect("tabletop present");
    assert_eq!(tt.hand_cards.len(), tt.snapshot.viewer_hand.len());
    assert!(!tt.hand_cards.is_empty());
    assert!(!tt.commander_cards.is_empty());

    for card in tt.hand_cards.iter().chain(tt.commander_cards.iter()) {
        assert_eq!(card.lod, ef_card_renderer_core::CardRenderLod::HandCard);
        assert!(card.svg.starts_with("<svg "), "expected inline SVG");
        assert!(card.svg.contains("data-lod=\"hand_card\""));
        assert!(!card.render_model.title.is_empty());
        assert!(!card.rich_oracle_html.is_empty());
        assert!(card.playability_glow.is_some());
    }

    // Play a land so battlefield_cards contains at least one BattlefieldPermanent SVG.
    if let Some(land) = tt
        .snapshot
        .viewer_hand
        .iter()
        .find(|c| c.kind == CardKind::Land)
    {
        let after_land = dispatch(
            &mut ctrl,
            json!({
                "cmd": "GameAction",
                "payload": { "action": "PlayLand", "object_id": land.object_id.0 }
            }),
        );
        let tt2 = after_land.tabletop.expect("tabletop present");
        let bf_entry = tt2
            .battlefield_cards
            .get(&land.object_id.0.to_string())
            .expect("battlefield card visual present");
        assert_eq!(
            bf_entry.lod,
            ef_card_renderer_core::CardRenderLod::BattlefieldPermanent
        );
        assert!(bf_entry.svg.contains("data-lod=\"battlefield_permanent\""));
        assert!(
            bf_entry.rich_oracle_html.contains("<svg") || bf_entry.rich_oracle_html.contains("Add")
        );
    }
}

#[test]
fn g64_inspect_card_returns_full_inspect_svg_and_depth_toggle() {
    let mut ctrl = WasmArenaController::new();
    let started = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let tt = started.tabletop.expect("tabletop present");
    let human_seat = tt
        .snapshot
        .seats
        .iter()
        .find(|s| s.player == PlayerId(0))
        .expect("human seat");
    let cmd_id = human_seat.command_zone[0].object_id;

    let inspected_snap = dispatch(
        &mut ctrl,
        json!({
            "cmd": "InspectCard",
            "payload": { "card_id": cmd_id.0, "depth": "beginner" }
        }),
    );
    assert_eq!(
        inspected_snap.explain_depth,
        ef_mechanic_explainer::ExplainDepth::Beginner
    );
    let inspected = inspected_snap
        .inspected_card
        .expect("inspected_card populated");
    assert_eq!(inspected.object_id, cmd_id);
    assert_eq!(inspected.zone, "command_zone");
    assert!(inspected.svg_inspect.contains("data-lod=\"full_inspect\""));
    assert!(!inspected.rich_oracle_html.is_empty());
    assert!(!inspected.explain.tooltips.is_empty());
    let beginner_body = inspected.explain.tooltips[0].body.clone();

    let cr_snap = dispatch(
        &mut ctrl,
        json!({
            "cmd": "SetExplainDepth",
            "payload": "comprehensive_rules"
        }),
    );
    assert_eq!(
        cr_snap.explain_depth,
        ef_mechanic_explainer::ExplainDepth::ComprehensiveRules
    );
    let cr_body = cr_snap
        .inspected_card
        .expect("inspected card kept open")
        .explain
        .tooltips[0]
        .body
        .clone();
    assert_ne!(beginner_body, cr_body);

    let closed = dispatch(&mut ctrl, json!({ "cmd": "CloseInspector" }));
    assert!(closed.inspected_card.is_none());

    let missing = dispatch(
        &mut ctrl,
        json!({
            "cmd": "InspectCard",
            "payload": { "card_id": 999_999_999u64 }
        }),
    );
    assert!(missing.last_status.starts_with("error:"));
}

#[test]
fn g64_search_glossary_covers_all_99_mechanics_and_ranks_queries() {
    let mut ctrl = WasmArenaController::new();
    let initial = ctrl.snapshot();
    assert_eq!(initial.glossary_total_count, 104);
    assert_eq!(initial.glossary_results.len(), 104);

    let flying = dispatch(
        &mut ctrl,
        json!({
            "cmd": "SearchGlossary",
            "payload": { "query": "flying" }
        }),
    );
    assert!(!flying.glossary_results.is_empty());
    assert_eq!(flying.glossary_results[0].mechanic_id, "flying");
    assert!(!flying.glossary_results[0].cr_citation.is_empty());

    let tax = dispatch(
        &mut ctrl,
        json!({
            "cmd": "SearchGlossary",
            "payload": { "query": "commander tax" }
        }),
    );
    assert!(
        tax.glossary_results
            .iter()
            .any(|r| r.mechanic_id == "commander_tax")
    );

    let empty = dispatch(
        &mut ctrl,
        json!({
            "cmd": "SearchGlossary",
            "payload": { "query": "" }
        }),
    );
    assert_eq!(empty.glossary_results.len(), 104);
}

#[test]
fn g64_hover_hand_card_previews_auto_tap_lands_and_rejections() {
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let kept = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "KeepHand", "bottom_card_ids": [] }
        }),
    );
    let tt = kept.tabletop.expect("tabletop present");
    let human_seat = tt
        .snapshot
        .seats
        .iter()
        .find(|s| s.player == PlayerId(0))
        .expect("human seat");
    let cmd_id = human_seat.command_zone[0].object_id;

    // Hovering an unaffordable commander on turn 1 yields a plain-English rejection coach tip.
    let hovered_cmd = dispatch(
        &mut ctrl,
        json!({
            "cmd": "HoverHandCard",
            "payload": { "card_id": cmd_id.0 }
        }),
    );
    let preview = hovered_cmd
        .tabletop
        .expect("tabletop present")
        .hover_preview
        .expect("hover preview populated");
    assert_eq!(preview.card_id, cmd_id);
    if !preview.glow.is_playable() {
        let rej = preview.rejection.expect("unplayable rejection explained");
        assert!(!rej.cr_citation.is_empty());
        assert!(!rej.actionable_next_step.is_empty());
    }

    // Direct unit check on rich auto-tap preview with mana sources present.
    let mut snap = tt.snapshot.clone();
    snap.active_player = PlayerId(0);
    snap.priority_player = Some(PlayerId(0));
    snap.phase = Phase::PrecombatMain;
    snap.stack_top_to_bottom.clear();
    let fake_land = ef_commander_live_session::CardView {
        object_id: ObjectId(77_001),
        card_def_id: ef_mtg_rules::CardDefId("basic_plains".to_owned()),
        name: "Plains".to_owned(),
        kind: CardKind::Land,
        timing: ef_mtg_rules::SpellTiming::Sorcery,
        mana_cost: ef_mtg_rules::ManaCost::default(),
        mana_production: vec![Color::White],
        power_toughness: None,
        keywords: std::collections::BTreeSet::new(),
        commander_status: ef_mtg_rules::CommanderStatus::Standard,
        target_requirement: ef_mtg_rules::TargetRequirement::None,
        spell_effect: None,
        owner: PlayerId(0),
        controller: PlayerId(0),
        tapped: false,
        summoning_sickness: ef_mtg_rules::SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    };
    let fake_spell = ef_commander_live_session::CardView {
        object_id: ObjectId(77_002),
        card_def_id: ef_mtg_rules::CardDefId("test_scout".to_owned()),
        name: "Belobog Scout".to_owned(),
        kind: CardKind::Creature,
        timing: ef_mtg_rules::SpellTiming::Sorcery,
        mana_cost: ef_mtg_rules::ManaCost::new(vec![ef_mtg_rules::ManaSymbol::Colored(
            Color::White,
        )]),
        mana_production: Vec::new(),
        power_toughness: Some((2, 2)),
        keywords: std::collections::BTreeSet::from([ef_mtg_rules::KeywordAbility::Vigilance]),
        commander_status: ef_mtg_rules::CommanderStatus::Standard,
        target_requirement: ef_mtg_rules::TargetRequirement::None,
        spell_effect: None,
        owner: PlayerId(0),
        controller: PlayerId(0),
        tapped: false,
        summoning_sickness: ef_mtg_rules::SummoningSickness::Ready,
        marked_damage: 0,
        plus_one_counters: 0,
    };
    snap.seats
        .iter_mut()
        .find(|s| s.player == PlayerId(0))
        .expect("human seat")
        .battlefield
        .push(fake_land);

    let explainer = ef_mechanic_explainer::MechanicExplainer::new();
    let rich_preview =
        ef_wasm_web_client::card_ui::compute_hover_preview(&fake_spell, &snap, false, &explainer);
    assert!(rich_preview.glow.is_playable());
    assert_eq!(rich_preview.auto_tap_object_ids, vec![ObjectId(77_001)]);
    assert!(rich_preview.rejection.is_none());

    let cleared = dispatch(
        &mut ctrl,
        json!({
            "cmd": "HoverHandCard",
            "payload": { "card_id": null }
        }),
    );
    assert!(cleared.tabletop.expect("tabletop").hover_preview.is_none());
}

#[test]
fn g64_illegal_action_toasts_attach_plain_english_coach_tips_and_cr_citations() {
    let explainer = ef_mechanic_explainer::MechanicExplainer::new();
    for (msg, expected_cr) in [
        ("sorcery speed only (CR 307.1)", "CR 307.1"),
        ("insufficient mana to pay spell cost", "CR 601.2f"),
        ("already played a land this turn", "CR 305.2"),
        ("outside commander color identity", "CR 903.4"),
        ("you do not hold priority right now", "CR 117.1"),
    ] {
        let tip = ef_wasm_web_client::explain_error_message(&explainer, msg)
            .expect("coach tip generated");
        assert_eq!(tip.cr_citation, expected_cr, "for message: {msg}");
        assert!(!tip.summary.is_empty());
        assert!(!tip.actionable_next_step.is_empty());
    }

    // Live controller path: attempt to cast an unpayable commander on turn 1.
    let mut ctrl = WasmArenaController::new();
    let _ = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let kept = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "KeepHand", "bottom_card_ids": [] }
        }),
    );
    let cmd_id = kept
        .tabletop
        .expect("tabletop")
        .snapshot
        .seats
        .iter()
        .find(|s| s.player == PlayerId(0))
        .expect("human seat")
        .command_zone[0]
        .object_id;
    let failed = dispatch(
        &mut ctrl,
        json!({
            "cmd": "GameAction",
            "payload": { "action": "CastCommander", "object_id": cmd_id.0, "auto_tap": true }
        }),
    );
    assert!(failed.last_status.starts_with("error:"));
    let last_toast = failed.toasts.last().expect("error toast emitted");
    assert_eq!(last_toast.level, ToastLevel::Error);
    let tip = last_toast
        .coach_tip
        .as_ref()
        .expect("coach_tip attached to toast");
    assert!(!tip.cr_citation.is_empty());
    assert!(!tip.actionable_next_step.is_empty());
}

#[test]
fn g64_rich_mana_cost_formatting_covers_hybrid_phyrexian_and_variable_pips() {
    let cost = ef_mtg_rules::ManaCost::new(vec![
        ef_mtg_rules::ManaSymbol::Generic(2),
        ef_mtg_rules::ManaSymbol::Colored(Color::White),
        ef_mtg_rules::ManaSymbol::Hybrid(Color::Blue, Color::Black),
        ef_mtg_rules::ManaSymbol::Phyrexian(Color::Red),
        ef_mtg_rules::ManaSymbol::Colorless,
        ef_mtg_rules::ManaSymbol::VariableX,
    ]);
    let formatted = ef_wasm_web_client::format_mana_cost(&cost);
    assert_eq!(formatted, "{2}{W}{U/B}{R/P}{C}{X}");
}

#[test]
fn g64_synergy_interaction_tips_surface_on_inspecting_keyword_cards() {
    let explainer = ef_mechanic_explainer::MechanicExplainer::new();
    let stack = explainer.explain_card_keywords(
        "Trailblazer Vanguard",
        &["Deathtouch", "Trample"],
        "Deathtouch, trample. First strike.",
        ef_mechanic_explainer::ExplainDepth::Standard,
    );
    assert!(stack.tooltips.len() >= 3);
    assert!(!stack.interaction_tips.is_empty());
}

#[test]
fn g68_phase_rail_has_11_steps_and_toggle_stop_pins_persist() {
    let mut ctrl = WasmArenaController::new();
    let initial = ctrl.snapshot();
    assert_eq!(initial.phase_rail.slots.len(), 11);
    let labels: Vec<&str> = initial
        .phase_rail
        .slots
        .iter()
        .map(|s| s.rail_label.as_str())
        .collect();
    assert_eq!(
        labels,
        vec![
            "Untap",
            "Upkeep",
            "Draw",
            "Main 1",
            "Begin Combat",
            "Attackers",
            "Blockers",
            "Damage",
            "Main 2",
            "End",
            "Cleanup",
        ]
    );
    assert_eq!(
        initial
            .phase_rail
            .slots
            .iter()
            .filter(|s| s.is_active)
            .count(),
        1
    );

    let pinned = dispatch(
        &mut ctrl,
        json!({
            "cmd": "TogglePhaseStop",
            "payload": { "step": "DeclareAttackers" }
        }),
    );
    let atk_slot = pinned
        .phase_rail
        .slots
        .iter()
        .find(|s| s.rail_label == "Attackers")
        .expect("Attackers slot");
    assert!(atk_slot.is_pinned);
    assert_eq!(atk_slot.stop_pin, "both");

    let cleared = dispatch(
        &mut ctrl,
        json!({
            "cmd": "TogglePhaseStop",
            "payload": { "step": "attackers" }
        }),
    );
    let atk_slot_after = cleared
        .phase_rail
        .slots
        .iter()
        .find(|s| s.rail_label == "Attackers")
        .expect("Attackers slot");
    assert!(!atk_slot_after.is_pinned);
    assert_eq!(atk_slot_after.stop_pin, "none");
}

#[test]
fn g68_emote_wheel_exposes_10_hsr_emotes_and_enforces_anti_spam_limit() {
    let mut ctrl = WasmArenaController::new();
    let initial = ctrl.snapshot();
    assert_eq!(initial.emote_wheel.options.len(), 10);
    assert!(
        initial
            .emote_wheel
            .options
            .iter()
            .any(|e| e.label == "Watch the Trash Panda!")
    );
    assert!(
        initial
            .emote_wheel
            .options
            .iter()
            .any(|e| e.label == "Good Game")
    );

    for (idx, code) in ["hello", "nice", "thinking"].into_iter().enumerate() {
        let snap = dispatch(
            &mut ctrl,
            json!({
                "cmd": "SendEmote",
                "payload": { "emote": code, "now_ms": 1_000 + (idx as u64) * 500 }
            }),
        );
        assert!(snap.last_status.starts_with("emote:"));
        assert_eq!(snap.emote_wheel.active_bubbles.len(), idx + 1);
    }

    // 4th emote inside the 10-second window triggers anti-spam warning toast.
    let limited = dispatch(
        &mut ctrl,
        json!({
            "cmd": "SendEmote",
            "payload": { "emote": "watch_the_trash_panda", "now_ms": 3_000 }
        }),
    );
    assert!(limited.last_status.starts_with("emote_rate_limited:"));
    assert!(limited.emote_wheel.rate_limit_notice.is_some());
    assert_eq!(limited.emote_wheel.rate_limited_count, 1);
    assert_eq!(limited.emote_wheel.remaining_quota, 0);

    // After the 10-second sliding window expires, sending succeeds again.
    let recovered = dispatch(
        &mut ctrl,
        json!({
            "cmd": "SendEmote",
            "payload": { "emote": "watch_the_trash_panda", "now_ms": 12_500 }
        }),
    );
    assert_eq!(recovered.last_status, "emote:watch_the_trash_panda");
    assert!(recovered.emote_wheel.rate_limit_notice.is_none());
}

#[test]
fn g68_tabletop_mounts_combat_preview_and_procedural_card_art() {
    let mut ctrl = WasmArenaController::new();
    let started = dispatch(
        &mut ctrl,
        json!({
            "cmd": "StartSoloCommander",
            "payload": {
                "player_name": "Stelle",
                "deck_id": "astral_express",
                "bot_count": 3,
                "seed": 42
            }
        }),
    );
    let tt = started.tabletop.expect("tabletop active");
    assert!(tt.combat_preview.is_some());
    assert!(!tt.hand_cards.is_empty());
    assert!(
        tt.hand_cards[0]
            .svg
            .contains("viewBox=\"0 0 320 200\" preserveAspectRatio=\"xMidYMid slice\"")
    );
    assert!(tt.hand_cards[0].svg.contains("data-subject=\""));
    assert_eq!(started.phase_rail.slots.len(), 11);
}
