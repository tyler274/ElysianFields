#![forbid(unsafe_code)]
//! Modeled schedule audits for the 6-stage `EfRenderGraph` (`ef-bevy-renderer`)
//! and the 10-screen client FSM (`ef-live-client-loop`).

use ef_bevy_renderer::EfRenderNodeKind;
use ef_live_client_loop::ClientScreen;

use crate::model::{DeferredEventKind, ScheduleSpec, SyncBarrierSpec, SystemAccessSpec};

/// Build the canonical 6-stage `EfRenderGraph` ECS schedule model sourced directly
/// from [`EfRenderNodeKind::ALL`], complete with explicit `SyncBarrier` flushes
/// between deferred structural updates and downstream readers.
#[must_use]
pub fn build_ef_render_graph_schedule() -> ScheduleSpec {
    let bvh_name = EfRenderNodeKind::EfBvhRefitNode.label();
    let gbuf_name = EfRenderNodeKind::EfGbufferHosieryNode.label();
    let restir_name = EfRenderNodeKind::EfRestirDiGiNode.label();
    let nrc_name = EfRenderNodeKind::EfNrcCacheNode.label();
    let upscale_name = EfRenderNodeKind::EfUpscalerCompositeNode.label();
    let vfx_name = EfRenderNodeKind::EfVfxTabletopNode.label();

    ScheduleSpec::new("ef_render_graph_6_stage")
        .with_system(
            SystemAccessSpec::new(bvh_name)
                .with_reads(["scene_transforms", "cloth_hosiery_state"])
                .with_writes(["dual_tlas_build_slot"])
                .with_deferred(DeferredEventKind::AddComponent, "blas_instance_table"),
        )
        .with_sync_barrier(SyncBarrierSpec::full("sync_after_bvh_refit"))
        .with_system(
            SystemAccessSpec::new(gbuf_name)
                .with_reads(["scene_transforms", "blas_instance_table"])
                .with_writes(["gbuffer_targets", "hosiery_uniform_slab"])
                .after([bvh_name]),
        )
        .with_system(
            SystemAccessSpec::new(restir_name)
                .with_reads([
                    "gbuffer_targets",
                    "hosiery_uniform_slab",
                    "dual_tlas_read_slot",
                ])
                .with_writes(["restir_reservoir_buffer"])
                .with_deferred(DeferredEventKind::Create, "gi_probe_samples")
                .after([gbuf_name]),
        )
        .with_sync_barrier(SyncBarrierSpec::full("sync_after_restir_di_gi"))
        .with_system(
            SystemAccessSpec::new(nrc_name)
                .with_reads(["gi_probe_samples", "gbuffer_targets"])
                .with_writes(["nrc_radiance_ring"])
                .after([restir_name]),
        )
        .with_system(
            SystemAccessSpec::new(upscale_name)
                .with_reads([
                    "restir_reservoir_buffer",
                    "nrc_radiance_ring",
                    "gbuffer_targets",
                ])
                .with_writes(["composite_color_target"])
                .after([restir_name, nrc_name]),
        )
        .with_system(
            SystemAccessSpec::new(vfx_name)
                .with_reads(["composite_color_target", "vfx_timeline_state"])
                .with_writes(["final_present_target"])
                .with_deferred(DeferredEventKind::Destroy, "expired_vfx_emitters")
                .after([upscale_name]),
        )
        .with_sync_barrier(SyncBarrierSpec::full("sync_end_of_render_frame"))
        .with_parallel_group([bvh_name])
        .with_parallel_group([gbuf_name])
        .with_parallel_group([restir_name])
        .with_parallel_group([nrc_name])
        .with_parallel_group([upscale_name])
        .with_parallel_group([vfx_name])
}

/// Build the canonical 10-screen `ef-live-client-loop` FSM schedule model sourced
/// directly from [`ClientScreen::ALL`], with explicit `ApplyDeferred` sync barriers
/// between screen session mutations and read-only HUD/broadcast observers.
#[must_use]
pub fn build_live_client_loop_schedule() -> ScheduleSpec {
    let mut spec = ScheduleSpec::new("ef_live_client_loop_10_screen_fsm");

    // Helper for deterministic snake_case system names tied 1:1 to ClientScreen::ALL.
    let screen_names: Vec<String> = ClientScreen::ALL
        .iter()
        .map(|s| format!("screen_{}_system", s.as_str()))
        .collect();

    for (idx, screen) in ClientScreen::ALL.iter().enumerate() {
        let sys_name = &screen_names[idx];
        let mut sys = match screen {
            ClientScreen::Title => SystemAccessSpec::new(sys_name)
                .with_reads(["client_profile", "audio_settings"])
                .with_writes(["title_ui_state"])
                .with_deferred(DeferredEventKind::Create, "session_transition_queue"),
            ClientScreen::Deckbuilder => SystemAccessSpec::new(sys_name)
                .with_reads(["card_catalog", "session_transition_queue"])
                .with_writes(["deckbuilder_workspace"])
                .with_deferred(DeferredEventKind::AddComponent, "deck_validation_events"),
            ClientScreen::StoryCampaign => SystemAccessSpec::new(sys_name)
                .with_reads(["deck_validation_events", "world_progress_log"])
                .with_writes(["story_encounter_state"])
                .with_deferred(DeferredEventKind::Create, "match_entities"),
            ClientScreen::RoguelikeRun => SystemAccessSpec::new(sys_name)
                .with_reads(["world_progress_log", "match_entities"])
                .with_writes(["roguelike_map_state"])
                .with_deferred(DeferredEventKind::AddComponent, "curio_modifiers"),
            ClientScreen::PvPvERaid => SystemAccessSpec::new(sys_name)
                .with_reads(["curio_modifiers", "raid_roster"])
                .with_writes(["pvpve_session_state"])
                .with_deferred(DeferredEventKind::Create, "raid_boss_entities"),
            ClientScreen::CommanderLobby => SystemAccessSpec::new(sys_name)
                .with_reads(["raid_boss_entities", "seat_presence"])
                .with_writes(["lobby_room_state"])
                .with_deferred(DeferredEventKind::AddComponent, "rule_zero_agreements"),
            ClientScreen::MatchTable => SystemAccessSpec::new(sys_name)
                .with_reads(["rule_zero_agreements", "match_entities"])
                .with_writes(["match_table_state"])
                .with_deferred(DeferredEventKind::RemoveComponent, "resolved_stack_items"),
            ClientScreen::Stage3dTheater => SystemAccessSpec::new(sys_name)
                .with_reads(["resolved_stack_items", "replay_frames"])
                .with_writes(["theater_playback_state"]),
            ClientScreen::SpectatorBroadcast => SystemAccessSpec::new(sys_name)
                .with_reads(["replay_frames", "match_table_state"])
                .with_writes(["spectator_overlay_state"]),
            ClientScreen::MetaProgress => SystemAccessSpec::new(sys_name)
                .with_reads(["spectator_overlay_state", "client_profile"])
                .with_writes(["meta_ladder_state"])
                .with_deferred(DeferredEventKind::Destroy, "transient_ui_toasts"),
        };

        if idx > 0 {
            sys = sys.after([screen_names[idx - 1].as_str()]);
        }

        spec = spec.with_system(sys);

        // Flush deferred structural commands before the next screen inspects dirtied archetypes.
        if screen_names[idx] == "screen_title_system"
            || screen_names[idx] == "screen_deckbuilder_system"
            || screen_names[idx] == "screen_story_campaign_system"
            || screen_names[idx] == "screen_roguelike_run_system"
            || screen_names[idx] == "screen_pvpve_raid_system"
            || screen_names[idx] == "screen_commander_lobby_system"
            || screen_names[idx] == "screen_match_table_system"
            || screen_names[idx] == "screen_meta_progress_system"
        {
            spec = spec.with_sync_barrier(SyncBarrierSpec::full(format!(
                "sync_after_{}",
                screen.as_str()
            )));
        }
    }

    // Declare one safe parallel observer pair on disjoint read/write archetypes.
    spec = spec.with_parallel_group([
        screen_names[7].as_str(), // Stage3dTheater writes theater_playback_state
        screen_names[8].as_str(), // SpectatorBroadcast writes spectator_overlay_state
    ]);

    spec
}
