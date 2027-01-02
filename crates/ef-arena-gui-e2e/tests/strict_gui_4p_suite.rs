#![forbid(unsafe_code)]
//! Consolidated parallel integration test harness for the 16 strict GUI-only
//! 4-player loopback TCP E2E suites.
//!
//! Every submodule binds ephemeral `127.0.0.1:0` ports with zero shared global
//! state, so all suites compile and link once against Bevy and execute safely
//! while capping simultaneous heavy multi-App pods via `acquire_suite_permit`
//! to prevent 4-vCPU runner thread/TCP starvation.

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use bevy::app::App;
use ef_arena_bevy_gui::ArenaGuiSessionResource;
use ef_arena_gui_state::ArenaScreen;

const MAX_CONCURRENT_SUITES: usize = 2;

struct SuiteSemaphore {
    active: Mutex<usize>,
    cv: Condvar,
}

impl SuiteSemaphore {
    const fn new() -> Self {
        Self {
            active: Mutex::new(0),
            cv: Condvar::new(),
        }
    }
}

fn suite_semaphore() -> &'static SuiteSemaphore {
    static SEM: OnceLock<SuiteSemaphore> = OnceLock::new();
    SEM.get_or_init(SuiteSemaphore::new)
}

pub(crate) struct SuitePermit;

impl Drop for SuitePermit {
    fn drop(&mut self) {
        let sem = suite_semaphore();
        let mut active = sem.active.lock().unwrap_or_else(|e| e.into_inner());
        *active = active.saturating_sub(1);
        sem.cv.notify_one();
    }
}

pub(crate) fn acquire_suite_permit() -> SuitePermit {
    let sem = suite_semaphore();
    let mut active = sem.active.lock().unwrap_or_else(|e| e.into_inner());
    while *active >= MAX_CONCURRENT_SUITES {
        active = sem.cv.wait(active).unwrap_or_else(|e| e.into_inner());
    }
    *active += 1;
    SuitePermit
}

fn cross_seat_hud_life_mismatch(apps: &[App], labels: &[&str]) -> Option<String> {
    let mut auth_lives: BTreeMap<u8, i32> = BTreeMap::new();
    let mut seen_opp_lives: BTreeMap<u8, (i32, &str)> = BTreeMap::new();
    let mut live_count = 0usize;
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        let Some(t) = s.gui.table.as_ref() else {
            continue;
        };
        if t.local_player.seat != i as u8 {
            return Some(format!(
                "{}: mismatched local seat index (got {}, expected {i})",
                labels[i], t.local_player.seat
            ));
        }
        auth_lives.insert(t.local_player.seat, t.local_player.life);
        live_count += 1;
    }
    let expected_sum: i32 = auth_lives.values().sum();
    for (i, app) in apps.iter().enumerate() {
        let s = app.world().resource::<ArenaGuiSessionResource>();
        if s.gui.screen != ArenaScreen::LiveTabletop {
            continue;
        }
        let Some(t) = s.gui.table.as_ref() else {
            continue;
        };
        let mut seen_sum = t.local_player.life;
        for opp in &t.opponents {
            if let Some(&auth) = auth_lives.get(&opp.seat) {
                if opp.life != auth {
                    return Some(format!(
                        "{}: opp seat {} life mismatch (hud={} vs local={auth})",
                        labels[i], opp.seat, opp.life
                    ));
                }
            } else if let Some(&(prev_life, prev_label)) = seen_opp_lives.get(&opp.seat) {
                if opp.life != prev_life {
                    return Some(format!(
                        "seats disagree on opp seat {} life ({prev_label}={prev_life} vs {}={})",
                        opp.seat, labels[i], opp.life
                    ));
                }
            } else {
                seen_opp_lives.insert(opp.seat, (opp.life, labels[i]));
            }
            seen_sum += opp.life;
        }
        if live_count == apps.len() && seen_opp_lives.is_empty() && seen_sum != expected_sum {
            return Some(format!(
                "{}: total table life sum mismatch ({seen_sum} vs {expected_sum})",
                labels[i]
            ));
        }
    }
    None
}

pub(crate) fn assert_cross_seat_hud_life_consistency(
    apps: &mut [App],
    labels: &[&str],
    start: Instant,
    max_wall: Duration,
) {
    let Some(mut last_mismatch) = cross_seat_hud_life_mismatch(apps, labels) else {
        return;
    };
    // Bounded TCP snapshot convergence window to absorb 1-frame delivery skew.
    for tick in 0..200_usize {
        if start.elapsed() >= max_wall {
            break;
        }
        for app in apps.iter_mut() {
            app.update();
        }
        match cross_seat_hud_life_mismatch(apps, labels) {
            None => return,
            Some(msg) => last_mismatch = msg,
        }
        if tick % 8 == 7 {
            std::thread::sleep(Duration::from_millis(1));
        } else {
            std::thread::yield_now();
        }
    }
    panic!("{last_mismatch}");
}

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
#[path = "strict_gui_4p_suite/g200_four_agent_strict_gui_london_mulligan_and_stack_counterplay_e2e.rs"]
mod g200_four_agent_strict_gui_london_mulligan_and_stack_counterplay_e2e;
#[path = "strict_gui_4p_suite/g201_four_agent_strict_gui_instant_stack_clash_e2e.rs"]
mod g201_four_agent_strict_gui_instant_stack_clash_e2e;
#[path = "strict_gui_4p_suite/g202_four_agent_strict_gui_multi_combat_trade_e2e.rs"]
mod g202_four_agent_strict_gui_multi_combat_trade_e2e;
#[path = "strict_gui_4p_suite/g203_four_agent_strict_gui_politics_deal_betrayal_and_life_sync_e2e.rs"]
mod g203_four_agent_strict_gui_politics_deal_betrayal_and_life_sync_e2e;
