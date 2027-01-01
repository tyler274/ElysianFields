#![forbid(unsafe_code)]
//! Consolidated parallel integration test harness for the 14 strict GUI-only
//! 4-player loopback TCP E2E suites.
//!
//! Every submodule binds ephemeral `127.0.0.1:0` ports with zero shared global
//! state, so all suites compile and link once against Bevy and execute safely
//! in parallel under `--test-threads=4`.

#[path = "strict_gui_4p_suite/g158_strict_gui_4p_agent_sim_e2e.rs"]
mod g158_strict_gui_4p_agent_sim_e2e;
#[path = "strict_gui_4p_suite/g161_strict_gui_4p_victory_e2e.rs"]
mod g161_strict_gui_4p_victory_e2e;
#[path = "strict_gui_4p_suite/g166_four_agent_strict_gui_combat_e2e.rs"]
mod g166_four_agent_strict_gui_combat_e2e;
#[path = "strict_gui_4p_suite/g168_four_agent_strict_gui_lethal_victory_e2e.rs"]
mod g168_four_agent_strict_gui_lethal_victory_e2e;
#[path = "strict_gui_4p_suite/g170_four_agent_strict_gui_stack_response_e2e.rs"]
mod g170_four_agent_strict_gui_stack_response_e2e;
#[path = "strict_gui_4p_suite/g172_four_agent_strict_gui_mulligan_tax_rematch_e2e.rs"]
mod g172_four_agent_strict_gui_mulligan_tax_rematch_e2e;
#[path = "strict_gui_4p_suite/g174_four_agent_strict_gui_politics_and_hud_e2e.rs"]
mod g174_four_agent_strict_gui_politics_and_hud_e2e;
#[path = "strict_gui_4p_suite/g179_four_agent_strict_gui_politics_combat_rematch_e2e.rs"]
mod g179_four_agent_strict_gui_politics_combat_rematch_e2e;
#[path = "strict_gui_4p_suite/g184_four_agent_strict_gui_rule0_controls_replay_e2e.rs"]
mod g184_four_agent_strict_gui_rule0_controls_replay_e2e;
#[path = "strict_gui_4p_suite/g185_four_agent_strict_gui_deck_settings_art_e2e.rs"]
mod g185_four_agent_strict_gui_deck_settings_art_e2e;
#[path = "strict_gui_4p_suite/g188_four_agent_strict_gui_reconnect_and_pod_resilience_e2e.rs"]
mod g188_four_agent_strict_gui_reconnect_and_pod_resilience_e2e;
#[path = "strict_gui_4p_suite/g190_four_agent_strict_gui_bots_commander_dmg_e2e.rs"]
mod g190_four_agent_strict_gui_bots_commander_dmg_e2e;
#[path = "strict_gui_4p_suite/g191_four_agent_strict_gui_partner_commander_e2e.rs"]
mod g191_four_agent_strict_gui_partner_commander_e2e;
#[path = "strict_gui_4p_suite/g193_four_agent_strict_gui_monarch_goad_ante_lifecycle_e2e.rs"]
mod g193_four_agent_strict_gui_monarch_goad_ante_lifecycle_e2e;
#[path = "strict_gui_4p_suite/g196_four_agent_strict_gui_spectator_redaction_and_deck_visibility_e2e.rs"]
mod g196_four_agent_strict_gui_spectator_redaction_and_deck_visibility_e2e;
#[path = "strict_gui_4p_suite/g197_four_agent_strict_gui_card_art_cache_replay_and_full_controls_e2e.rs"]
mod g197_four_agent_strict_gui_card_art_cache_replay_and_full_controls_e2e;
