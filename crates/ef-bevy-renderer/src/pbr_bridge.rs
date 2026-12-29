//! Opt-in live 3D PBR bridge plugin (`--features 3d-pbr`) pairing [`EfRendererPlugin`]
//! with [`ef_bevy_table_3d::EfTabletop3dScenePlugin`].

use bevy::prelude::{App, Plugin};
use ef_render_viewport_plan::PlatformRenderTarget;

pub use ef_bevy_table_3d::{
    ARENA_TABLE_DEPTH, ARENA_TABLE_WIDTH, ArenaSeatLane, ArenaTableSurface,
    BattlefieldTargetingArc, Card3dHoloPrism, Card3dLandHalo, Card3dMesh, Card3dRimGlow,
    Card3dRole, CardPointerState, EfTabletop3dScenePlugin, MIN_UNOBSTRUCTED_TABLE_RATIO,
    SeatZoneCounts, Table3dInteractionEvent, Table3dSceneAssets, Table3dSceneConfig,
    Table3dTargetingArcQueue, Table3dZoneTowers, Tabletop3dCamera, TargetingArcKind, ZoneTower3d,
    ZoneTowerKind, build_procedural_arena_table_texture, cubic_bezier_3d,
    default_commander_demo_arcs, targeting_arc_controls, tower_height_for_count,
};

use crate::plugin::EfRendererPlugin;
use crate::profiler::HardwareExecutionLabel;

/// Unified Bevy `0.20.1` plugin wiring [`EfRendererPlugin`] together with the real
/// PBR [`EfTabletop3dScenePlugin`] Commander battlefield.
#[derive(Debug, Clone, PartialEq)]
pub struct EfRenderer3dPbrPlugin {
    /// Renderer pipeline & profiler configuration.
    pub renderer: EfRendererPlugin,
    /// Tabletop 3D PBR scene configuration.
    pub scene: Table3dSceneConfig,
}

impl Default for EfRenderer3dPbrPlugin {
    fn default() -> Self {
        Self {
            renderer: EfRendererPlugin::for_target(
                PlatformRenderTarget::DesktopHardwareRt,
                HardwareExecutionLabel::HeadlessCi,
            ),
            scene: Table3dSceneConfig::default(),
        }
    }
}

impl Plugin for EfRenderer3dPbrPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<EfRendererPlugin>() {
            app.add_plugins(self.renderer.clone());
        }
        if !app.is_plugin_added::<EfTabletop3dScenePlugin>() {
            app.add_plugins(EfTabletop3dScenePlugin {
                config: self.scene.clone(),
            });
        }
    }
}
