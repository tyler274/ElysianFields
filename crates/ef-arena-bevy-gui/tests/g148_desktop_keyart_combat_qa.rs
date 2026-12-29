#![forbid(unsafe_code)]

use std::path::PathBuf;

use ef_arena_bevy_gui::g76_ux::{G76UxResource, TargetingArrowMode};
use ef_arena_bevy_gui::plugin::{
    ArenaGuiLaunchConfig, ArenaGuiSessionResource, resolve_assets_root_from_candidates,
};
use ef_arena_bevy_gui::ui::{
    COMMANDER_MODE_BANNER_ASSET_PATH, HUD_FRAME_EMBLEMS_ASSET_PATH, KEYART_ASSET_PATHS,
    LAPIDARY_SHOWCASE_ASSET_PATH, MENU_HERO_KEYART_ASSET_PATH, format_tabletop_stack_combat_counts,
};
use ef_arena_gui_state::ArenaScreen;
use ef_targeting_arrow_ux::ArrowKind;

fn workspace_assets_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
}

#[test]
fn desktop_keyart_png_assets_exist_and_have_valid_png_headers() {
    let assets_dir = workspace_assets_dir();
    const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

    assert_eq!(KEYART_ASSET_PATHS.len(), 4);
    assert_eq!(
        MENU_HERO_KEYART_ASSET_PATH,
        "ui/art/p5_main_menu_hero_keyart.png"
    );
    assert_eq!(
        COMMANDER_MODE_BANNER_ASSET_PATH,
        "ui/art/p5_commander_mode_banner.png"
    );
    assert_eq!(
        LAPIDARY_SHOWCASE_ASSET_PATH,
        "ui/art/lapidary_intaglio_gem_showcase.png"
    );
    assert_eq!(
        HUD_FRAME_EMBLEMS_ASSET_PATH,
        "ui/art/hud_tabletop_frame_and_emblems.png"
    );

    for rel in KEYART_ASSET_PATHS {
        let full = assets_dir.join(rel);
        let bytes =
            std::fs::read(&full).unwrap_or_else(|err| panic!("missing keyart PNG {}: {err}", rel));
        assert!(bytes.len() > 100_000, "unexpectedly small PNG {rel}");
        assert_eq!(&bytes[..8], &PNG_MAGIC, "invalid PNG header in {rel}");
    }
}

#[test]
fn combat_stack_showcase_loads_live_counts_and_exact_arena_arrows() {
    let mut session = ArenaGuiSessionResource::new(ArenaGuiLaunchConfig::default());
    session
        .start_combat_stack_showcase(42)
        .expect("combat stack showcase must initialize");
    assert_eq!(session.gui.screen, ArenaScreen::LiveTabletop);

    let table = session.gui.table.as_ref().expect("live table view present");
    assert_eq!(
        format_tabletop_stack_combat_counts(table),
        "Stack: 4 | Atk: 2 | Blk: 2"
    );

    let snap = session.last_snapshot.as_ref().expect("snapshot present");
    assert_eq!(snap.stack_top_to_bottom.len(), 4);
    assert_eq!(snap.combat.attackers.len(), 2);
    assert_eq!(snap.combat.blockers.len(), 2);

    let mut g76 = G76UxResource {
        arrow_mode: TargetingArrowMode::LiveTabletop,
        arrows_enabled: true,
        ..G76UxResource::default()
    };
    g76.sync_live_targeting_overlay(
        snap,
        &session.gui.target_mode,
        session.gui.inspector.hovered_card_id,
    );

    let atk = g76
        .targeting_overlay
        .arrows
        .iter()
        .filter(|a| a.kind == ArrowKind::Attack)
        .count();
    let blk = g76
        .targeting_overlay
        .arrows
        .iter()
        .filter(|a| a.kind == ArrowKind::Block)
        .count();
    let spell = g76
        .targeting_overlay
        .arrows
        .iter()
        .filter(|a| a.kind == ArrowKind::SpellTarget)
        .count();
    assert_eq!(atk, 2);
    assert_eq!(blk, 2);
    assert_eq!(spell, 4);
    assert_eq!(g76.targeting_overlay.arrows.len(), 8);
}

#[test]
fn resolve_assets_root_walks_exe_ancestors_and_respects_env_override() {
    let assets_dir = workspace_assets_dir();
    let fake_exe = assets_dir
        .parent()
        .expect("workspace root")
        .join("target")
        .join("debug")
        .join("ef-game-app");

    // 1. Explicit env override takes precedence over cwd and exe ancestors.
    let via_env = resolve_assets_root_from_candidates(
        Some(&assets_dir),
        Some(fake_exe.parent().expect("parent")),
        Some(&fake_exe),
    );
    assert_eq!(via_env, assets_dir);

    // 2. When env and cwd lack assets/ui/art, walks exe ancestors cleanly.
    let via_exe = resolve_assets_root_from_candidates(
        None,
        Some(fake_exe.parent().expect("parent")),
        Some(&fake_exe),
    );
    assert!(via_exe.join("ui").join("art").is_dir());
    assert!(via_exe.join(MENU_HERO_KEYART_ASSET_PATH).is_file());

    // 3. When nothing matches, falls back cleanly to relative "assets".
    let fallback = resolve_assets_root_from_candidates(None, None, None);
    assert_eq!(fallback, PathBuf::from("assets"));
}
