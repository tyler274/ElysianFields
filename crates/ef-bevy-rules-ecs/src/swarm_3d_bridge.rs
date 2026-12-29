#![forbid(unsafe_code)]
//! Live ECS bridge mapping `ef-bevy-rules-ecs` [`SwarmVisualBadge`] components onto
//! `ef-bevy-table-3d` [`SwarmBadgeAdapter`] components so `TokenFanLayerMesh` (`1..=5` per
//! cluster, `<= 64` globally) and baked `160x224` pure-ASCII
//! `render_card_face_with_count_rgba8` textures stay synchronized every tick.

use bevy::ecs::query::{Changed, Or, Without};
use bevy::ecs::schedule::{ApplyDeferred, IntoScheduleConfigs};
use bevy::prelude::{App, Commands, Entity, Plugin, Query, Update};
use ef_bevy_table_3d::{SwarmBadgeAdapter, Tabletop3dScheduleSet};

use crate::components::{ExternalObjectId, PrintedCharacteristics};
use crate::swarm::{SwarmVisualBadge, TokenSwarmBucketLink};

/// Converts an authoritative [`SwarmVisualBadge`] and optional object metadata into an
/// `ef-bevy-table-3d` [`SwarmBadgeAdapter`].
#[must_use]
pub fn swarm_visual_badge_to_adapter(
    badge: &SwarmVisualBadge,
    bucket_link: Option<&TokenSwarmBucketLink>,
    external_id: Option<&ExternalObjectId>,
    printed: Option<&PrintedCharacteristics>,
) -> SwarmBadgeAdapter {
    let mut adapter = SwarmBadgeAdapter::new(
        badge.count,
        badge.display_instances,
        badge.formatted_badge.as_str(),
        badge.cr_613_stats,
    );
    if let (Some(link), Some(ext)) = (bucket_link, external_id) {
        adapter = adapter.with_ids(link.0, ext.0);
    } else if let Some(link) = bucket_link {
        adapter.cluster_id = Some(link.0);
    } else if let Some(ext) = external_id {
        adapter.object_id = Some(ext.0);
    }
    if let Some(p) = printed {
        let name = if p.name.is_empty() {
            "Token"
        } else {
            p.name.as_str()
        };
        let raw_type = p.formatted_typeline();
        let typeline = if raw_type.is_empty() {
            "Token Creature"
        } else {
            raw_type.as_str()
        };
        adapter = adapter.with_face_metadata(
            name,
            typeline,
            p.color_identity_code(),
            p.supertypes.contains("Legendary"),
        );
    }
    adapter
}

type SwarmBadgeSyncQueryItem<'a> = (
    Entity,
    &'a SwarmVisualBadge,
    Option<&'a TokenSwarmBucketLink>,
    Option<&'a ExternalObjectId>,
    Option<&'a PrintedCharacteristics>,
    Option<&'a mut SwarmBadgeAdapter>,
);

type SwarmBadgeDirtyFilter = Or<(
    Changed<SwarmVisualBadge>,
    Changed<TokenSwarmBucketLink>,
    Changed<ExternalObjectId>,
    Changed<PrintedCharacteristics>,
    Without<SwarmBadgeAdapter>,
)>;

/// Live Bevy system syncing every changed or newly spawned [`SwarmVisualBadge`] onto its
/// [`SwarmBadgeAdapter`].
///
/// Uses Bevy change detection so warm steady-state ticks perform zero string allocations.
pub fn sync_swarm_visual_badges_to_3d(
    mut commands: Commands,
    mut query: Query<SwarmBadgeSyncQueryItem<'_>, SwarmBadgeDirtyFilter>,
) {
    for (entity, badge, link_opt, ext_opt, printed_opt, adapter_opt) in &mut query {
        let next = swarm_visual_badge_to_adapter(badge, link_opt, ext_opt, printed_opt);
        if let Some(mut existing) = adapter_opt {
            if *existing != next {
                *existing = next;
            }
        } else {
            commands.entity(entity).insert(next);
        }
    }
}

/// Bevy plugin wiring [`sync_swarm_visual_badges_to_3d`] into `Update` immediately before
/// `ef-bevy-table-3d`'s `sync_swarm_badge_adapters_to_clusters` so a single `app.update()`
/// propagates `SwarmVisualBadge` -> `SwarmBadgeAdapter` -> `TokenFanLayerMesh` + `160x224`
/// baked badge textures.
#[derive(Debug, Default, Clone, Copy)]
pub struct SwarmBadge3dBridgePlugin;

impl Plugin for SwarmBadge3dBridgePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (sync_swarm_visual_badges_to_3d, ApplyDeferred)
                .chain()
                .before(Tabletop3dScheduleSet::Sync),
        );
    }
}
