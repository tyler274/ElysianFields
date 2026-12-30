#![forbid(unsafe_code)]
//! Wave G161.1: Browser WASM strict-GUI 4-player multi-seed simulation
//! driven exclusively through `WasmArenaController::handle_command_json`.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ef_commander_live_session::fnv1a_64;
use ef_wasm_web_client::WasmArenaController;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct VictorySimReportRow {
    surface: String,
    label: String,
    seed: u64,
    turns_reached: u32,
    total_actions: usize,
    lands_played: usize,
    spells_attempted: usize,
    commanders_attempted: usize,
    attacks_declared: usize,
    blocks_declared: usize,
    targets_selected: usize,
    eliminations: usize,
    total_life_lost: i32,
    dead_clicks: usize,
    softlocks: usize,
    natural_victory: bool,
    winner_name: String,
    return_to_menu_ok: bool,
    digest_hex: String,
}

fn send_json(ctrl: &mut WasmArenaController, payload: Value) -> Value {
    let raw = ctrl.handle_command_json(&payload.to_string());
    serde_json::from_str(&raw).expect("valid WasmArenaController JSON response")
}

fn write_report_rows_if_requested(rows: &[VictorySimReportRow]) {
    let Some(dir_os) = std::env::var_os("EF_G161_REPORT_DIR") else {
        return;
    };
    let dir = PathBuf::from(dir_os);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let json_path = dir.join("g161_strict_gui_victory_report.json");
    let md_path = dir.join("g161_strict_gui_victory_report.md");

    let mut all_rows: Vec<VictorySimReportRow> = std::fs::read_to_string(&json_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    all_rows.retain(|r| r.surface != "wasm_json_gui");
    all_rows.extend_from_slice(rows);

    if let Ok(json) = serde_json::to_string_pretty(&all_rows) {
        let _ = std::fs::write(&json_path, json);
    }

    let mut md = String::from("# Wave G161.1 Strict GUI-Only Full-Game Victory Report\n\n");
    md.push_str(
        "| Surface | Run | Turns | Actions | Lands | Spells | Cmdrs | Atk | Blk | Tgt | Elim | Life Lost | Dead | Softlocks | Victory | Winner | Menu Return | Digest |\n",
    );
    md.push_str(
        "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- | --- | --- | --- |\n",
    );
    for r in &all_rows {
        md.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | `{}` |\n",
            r.surface,
            r.label,
            r.turns_reached,
            r.total_actions,
            r.lands_played,
            r.spells_attempted,
            r.commanders_attempted,
            r.attacks_declared,
            r.blocks_declared,
            r.targets_selected,
            r.eliminations,
            r.total_life_lost,
            r.dead_clicks,
            r.softlocks,
            r.natural_victory,
            if r.winner_name.is_empty() {
                "-"
            } else {
                &r.winner_name
            },
            r.return_to_menu_ok,
            r.digest_hex
        ));
    }
    let _ = std::fs::write(&md_path, md);
}

#[test]
fn wasm_strict_gui_json_four_player_three_seed_simulation() {
    let seeds = [0x1610_0001_u64, 0x1610_0002_u64, 0x1610_0003_u64];
    let mut rows = Vec::with_capacity(seeds.len());

    for (idx, &seed) in seeds.iter().enumerate() {
        let mut ctrl = WasmArenaController::new();
        let mut row = VictorySimReportRow {
            surface: "wasm_json_gui".to_owned(),
            label: format!("wasm_solo_4p_seed_{}", idx + 1),
            seed,
            ..VictorySimReportRow::default()
        };

        let mut resp = send_json(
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
        assert_eq!(resp["screen"], "Tabletop");

        resp = send_json(
            &mut ctrl,
            json!({
                "cmd": "GameAction",
                "payload": { "action": "KeepHand" }
            }),
        );
        row.total_actions += 1;

        let mut attempted: BTreeSet<(u32, String, u64)> = BTreeSet::new();
        let mut atk_attempted: BTreeSet<u32> = BTreeSet::new();
        let mut blk_attempted: BTreeSet<u32> = BTreeSet::new();
        let mut idle_steps = 0_usize;
        let seed_start = Instant::now();
        let max_seed_wall = Duration::from_secs(15);

        for _ in 0..500 {
            if seed_start.elapsed() >= max_seed_wall {
                break;
            }
            if resp["tabletop"]["snapshot"].is_null() {
                row.softlocks += 1;
                break;
            }
            let snap = resp["tabletop"]["snapshot"].clone();
            let viewer_id = snap["viewer"].as_u64().unwrap_or(1);
            let turn = snap["turn_number"].as_u64().unwrap_or(0) as u32;
            row.turns_reached = row.turns_reached.max(turn);

            if let Some(seats) = snap["seats"].as_array() {
                let mut elim = 0_usize;
                let mut lost = 0_i32;
                for s in seats {
                    let life = s["life"].as_i64().unwrap_or(40) as i32;
                    let status = s["status"].as_str();
                    if life <= 0 || status != Some("active") {
                        elim += 1;
                    }
                    lost += (40 - life).max(0);
                }
                row.eliminations = row.eliminations.max(elim);
                row.total_life_lost = row.total_life_lost.max(lost);
            }

            let session_phase = snap["session_phase"].to_string();
            if session_phase.contains("game_over") {
                row.natural_victory = true;
                if let Some(w) = snap["winner"].as_u64() {
                    row.winner_name = format!("Seat {w}");
                }
                break;
            }
            if turn >= 120 {
                break;
            }

            let awaiting_human = resp["tabletop"]["awaiting_human"]
                .as_bool()
                .unwrap_or(false);
            let phase_str = snap["phase"].to_string();

            if !awaiting_human {
                resp = send_json(
                    &mut ctrl,
                    json!({
                        "cmd": "GameAction",
                        "payload": { "action": "AdvanceBotTurns", "max_steps": 40 }
                    }),
                );
                row.total_actions += 1;
                idle_steps = 0;
                continue;
            }

            let legal_actions = snap["legal_actions"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let mut did_action = false;

            // 1. Declare attackers at lowest-life living opponent (at most once per turn).
            let can_attack = legal_actions
                .iter()
                .any(|a| a["action_kind"].as_str() == Some("declare_attackers"));
            if can_attack && !atk_attempted.contains(&turn) {
                atk_attempted.insert(turn);
                let lowest_opp_id = snap["seats"]
                    .as_array()
                    .and_then(|seats| {
                        seats
                            .iter()
                            .filter(|s| {
                                s["player"].as_u64() != Some(viewer_id)
                                    && s["status"].as_str() == Some("active")
                                    && s["life"].as_i64().unwrap_or(0) > 0
                            })
                            .min_by_key(|s| s["life"].as_i64().unwrap_or(40))
                            .and_then(|s| s["player"].as_u64())
                    })
                    .unwrap_or(2);
                let decls: Vec<Value> = snap["seats"][0]["battlefield"]
                    .as_array()
                    .map(|bf| {
                        bf.iter()
                            .filter(|c| {
                                c["kind"].as_str() == Some("creature")
                                    && !c["tapped"].as_bool().unwrap_or(false)
                                    && c["summoning_sickness"].as_str() == Some("ready")
                            })
                            .filter_map(|c| {
                                let oid = c["object_id"].as_u64()?;
                                Some(json!({ "attacker": oid, "defender": lowest_opp_id }))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                let atk_count = decls.len();
                let try_resp = send_json(
                    &mut ctrl,
                    json!({
                        "cmd": "GameAction",
                        "payload": {
                            "action": "DeclareAttackers",
                            "declarations": decls
                        }
                    }),
                );
                row.total_actions += 1;
                if try_resp["last_status"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("error:"))
                {
                    // Rejections (e.g., defender/pacifism/illegal target): declare no attackers cleanly.
                    resp = send_json(
                        &mut ctrl,
                        json!({
                            "cmd": "GameAction",
                            "payload": {
                                "action": "DeclareAttackers",
                                "declarations": []
                            }
                        }),
                    );
                    row.total_actions += 1;
                } else {
                    row.attacks_declared += atk_count;
                    resp = try_resp;
                }
                did_action = true;
            }

            // 2. Declare blockers (at most once per turn; fall back to empty on rejection).
            if !did_action
                && legal_actions
                    .iter()
                    .any(|a| a["action_kind"].as_str() == Some("declare_blockers"))
                && !blk_attempted.contains(&turn)
            {
                blk_attempted.insert(turn);
                let my_life = snap["seats"][0]["life"].as_i64().unwrap_or(40);
                let mut decls = Vec::new();
                if my_life <= 18
                    && let (Some(attackers), Some(bf)) = (
                        snap["combat"]["attackers"].as_array(),
                        snap["seats"][0]["battlefield"].as_array(),
                    )
                    && let (Some(inc), Some(blk)) = (
                        attackers
                            .iter()
                            .find(|a| a["defender"].as_u64() == Some(viewer_id))
                            .and_then(|a| a["attacker"].as_u64()),
                        bf.iter()
                            .find(|c| {
                                c["kind"].as_str() == Some("creature")
                                    && !c["tapped"].as_bool().unwrap_or(false)
                            })
                            .and_then(|c| c["object_id"].as_u64()),
                    )
                {
                    decls.push(json!({ "blocker": blk, "attacker": inc }));
                }
                let blk_count = decls.len();
                let try_resp = send_json(
                    &mut ctrl,
                    json!({
                        "cmd": "GameAction",
                        "payload": {
                            "action": "DeclareBlockers",
                            "declarations": decls
                        }
                    }),
                );
                row.total_actions += 1;
                if try_resp["last_status"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("error:"))
                {
                    resp = send_json(
                        &mut ctrl,
                        json!({
                            "cmd": "GameAction",
                            "payload": {
                                "action": "DeclareBlockers",
                                "declarations": []
                            }
                        }),
                    );
                    row.total_actions += 1;
                } else {
                    row.blocks_declared += blk_count;
                    resp = try_resp;
                }
                did_action = true;
            }

            // 3. Play land from legal_actions.
            if !did_action
                && let Some(act) = legal_actions.iter().find(|a| {
                    a["action_kind"].as_str() == Some("play_land")
                        && a["object_id"]
                            .as_u64()
                            .is_some_and(|oid| !attempted.contains(&(turn, phase_str.clone(), oid)))
                })
            {
                let oid = act["object_id"].as_u64().unwrap_or(0);
                attempted.insert((turn, phase_str.clone(), oid));
                resp = send_json(
                    &mut ctrl,
                    json!({
                        "cmd": "GameAction",
                        "payload": {
                            "action": "PlayLand",
                            "object_id": oid
                        }
                    }),
                );
                row.total_actions += 1;
                if !resp["last_status"]
                    .as_str()
                    .is_some_and(|s| s.starts_with("error:"))
                {
                    row.lands_played += 1;
                }
                did_action = true;
            }

            // 3b. Cast commander or spell via auto_tap (matches player clicking hand/command zone).
            let is_my_main = snap["active_player"].as_u64() == Some(viewer_id)
                && phase_str.contains("main")
                && snap["stack_top_to_bottom"]
                    .as_array()
                    .is_none_or(|s| s.is_empty());
            if !did_action && is_my_main {
                let cmdr_oid = snap["seats"][0]["command_zone"].as_array().and_then(|cz| {
                    cz.iter().find_map(|c| {
                        let oid = c["object_id"].as_u64()?;
                        let req = c["target_requirement"].to_string();
                        if req == "\"none\"" && !attempted.contains(&(turn, phase_str.clone(), oid))
                        {
                            Some(oid)
                        } else {
                            None
                        }
                    })
                });
                if let Some(oid) = cmdr_oid {
                    attempted.insert((turn, phase_str.clone(), oid));
                    let try_resp = send_json(
                        &mut ctrl,
                        json!({
                            "cmd": "GameAction",
                            "payload": {
                                "action": "CastCommander",
                                "object_id": oid,
                                "targets": [],
                                "auto_tap": true
                            }
                        }),
                    );
                    row.total_actions += 1;
                    if !try_resp["last_status"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("error:"))
                    {
                        row.commanders_attempted += 1;
                        resp = try_resp;
                        did_action = true;
                    }
                }
            }
            if !did_action && is_my_main {
                let hand_oid = snap["viewer_hand"].as_array().and_then(|hand| {
                    hand.iter().find_map(|c| {
                        let oid = c["object_id"].as_u64()?;
                        let kind = c["kind"].as_str()?;
                        let req = c["target_requirement"].to_string();
                        if kind != "land"
                            && req == "\"none\""
                            && !attempted.contains(&(turn, phase_str.clone(), oid))
                        {
                            Some(oid)
                        } else {
                            None
                        }
                    })
                });
                if let Some(oid) = hand_oid {
                    attempted.insert((turn, phase_str.clone(), oid));
                    let try_resp = send_json(
                        &mut ctrl,
                        json!({
                            "cmd": "GameAction",
                            "payload": {
                                "action": "CastSpell",
                                "object_id": oid,
                                "targets": [],
                                "auto_tap": true
                            }
                        }),
                    );
                    row.total_actions += 1;
                    if !try_resp["last_status"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("error:"))
                    {
                        row.spells_attempted += 1;
                        resp = try_resp;
                        did_action = true;
                    }
                }
            }

            // 3c. Fallback: cast any spell/commander already surfaced in legal_actions.
            if !did_action {
                for kind in ["cast_commander", "cast_spell"] {
                    if let Some(act) = legal_actions.iter().find(|a| {
                        a["action_kind"].as_str() == Some(kind)
                            && a["object_id"].as_u64().is_some_and(|oid| {
                                !attempted.contains(&(turn, phase_str.clone(), oid))
                            })
                    }) {
                        let oid = act["object_id"].as_u64().unwrap_or(0);
                        attempted.insert((turn, phase_str.clone(), oid));
                        let (action_payload, target_count) = match kind {
                            "cast_commander" => {
                                let targets = act["command"]["cast_commander"]["targets"]
                                    .as_array()
                                    .cloned()
                                    .unwrap_or_default();
                                let tlen = targets.len();
                                (
                                    json!({
                                        "action": "CastCommander",
                                        "object_id": oid,
                                        "targets": targets,
                                        "auto_tap": true
                                    }),
                                    tlen,
                                )
                            }
                            _ => {
                                let targets = act["command"]["cast_spell"]["targets"]
                                    .as_array()
                                    .cloned()
                                    .unwrap_or_default();
                                let tlen = targets.len();
                                (
                                    json!({
                                        "action": "CastSpell",
                                        "object_id": oid,
                                        "targets": targets,
                                        "auto_tap": true
                                    }),
                                    tlen,
                                )
                            }
                        };
                        resp = send_json(
                            &mut ctrl,
                            json!({
                                "cmd": "GameAction",
                                "payload": action_payload
                            }),
                        );
                        row.total_actions += 1;
                        row.targets_selected += target_count;
                        match kind {
                            "cast_commander" => row.commanders_attempted += 1,
                            _ => row.spells_attempted += 1,
                        }
                        did_action = true;
                        break;
                    }
                }
            }

            // 4. Otherwise PassPriority cleanly.
            if !did_action {
                resp = send_json(
                    &mut ctrl,
                    json!({
                        "cmd": "GameAction",
                        "payload": { "action": "PassPriority" }
                    }),
                );
                row.total_actions += 1;
                idle_steps += 1;
                if idle_steps > 200 {
                    row.softlocks += 1;
                    break;
                }
            } else {
                idle_steps = 0;
            }
        }

        let menu_resp = send_json(
            &mut ctrl,
            json!({
                "cmd": "Navigate",
                "payload": "MainMenu"
            }),
        );
        row.return_to_menu_ok = menu_resp["screen"] == "MainMenu";

        let digest_payload = format!(
            "{}|T{}|L{}|V:{}|W:{}|E:{}",
            row.label,
            row.turns_reached,
            row.total_life_lost,
            row.natural_victory,
            row.winner_name,
            row.eliminations
        );
        row.digest_hex = format!("0x{:016x}", fnv1a_64(digest_payload.as_bytes()));

        println!(
            "G161_WASM_4P[{}]: seed=0x{:08x} turns={} actions={} lands={} spells={} cmdrs={} atk={} blk={} elim={} life_lost={} softlocks={} victory={} winner={} menu={} digest={}",
            idx + 1,
            row.seed,
            row.turns_reached,
            row.total_actions,
            row.lands_played,
            row.spells_attempted,
            row.commanders_attempted,
            row.attacks_declared,
            row.blocks_declared,
            row.eliminations,
            row.total_life_lost,
            row.softlocks,
            row.natural_victory,
            row.winner_name,
            row.return_to_menu_ok,
            row.digest_hex
        );

        assert_eq!(row.softlocks, 0, "WASM seed 0x{seed:08x} softlocked!");
        assert!(
            row.turns_reached >= 10,
            "WASM seed 0x{seed:08x} stopped early"
        );
        assert!(
            row.attacks_declared <= row.turns_reached as usize * 10,
            "WASM seed 0x{seed:08x} retried DeclareAttackers excessively: atk={} turns={}",
            row.attacks_declared,
            row.turns_reached
        );
        assert!(row.return_to_menu_ok, "WASM MainMenu navigation failed");
        rows.push(row);
    }

    write_report_rows_if_requested(&rows);
}
