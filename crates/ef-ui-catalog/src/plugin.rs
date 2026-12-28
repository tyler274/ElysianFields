use bevy::a11y::AccessibilityNode;
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::prelude::{
    App, Entity, IntoScheduleConfigs, Plugin, PostUpdate, Query, Res, ResMut, Resource, Update,
};

use crate::a11y::{
    A11yNodeId, A11yNodeMarker, A11yProjection, A11yProjectionError, AriaBridgeEmitter,
    PoliteLiveQueue, ProjectedA11yNode,
};
use crate::composer::ComposerSurface;
use crate::i18n::UiLocale;
use crate::motion::{IdleRedrawGate, ReducedMotion};
use crate::shortcuts::ShortcutRouter;
use crate::theme::UiTheme;

/// Captures any accessibility projection or bridge sync error so failures never read as success.
#[derive(Debug, Default, Resource)]
pub struct CatalogA11ySyncStatus {
    pub errors: Vec<A11yProjectionError>,
}

/// Production shared Bevy `0.20.1` UI catalog plugin serving both Curie Clinic
/// and Curie Mobile.
pub struct EfUiCatalogPlugin;

impl Plugin for EfUiCatalogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiTheme>()
            .init_resource::<ReducedMotion>()
            .init_resource::<IdleRedrawGate>()
            .init_resource::<UiLocale>()
            .init_resource::<ComposerSurface>()
            .init_resource::<ShortcutRouter>()
            .init_resource::<PoliteLiveQueue>()
            .init_resource::<A11yProjection>()
            .init_resource::<AriaBridgeEmitter>()
            .init_resource::<CatalogA11ySyncStatus>()
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .add_systems(Update, sync_composer_direction_with_locale)
            .add_systems(
                PostUpdate,
                (
                    sync_input_focus_from_router,
                    project_a11y_and_emit_bridge_patches,
                )
                    .chain(),
            );
    }
}

fn sync_composer_direction_with_locale(
    locale: Res<UiLocale>,
    mut composer: ResMut<ComposerSurface>,
) {
    let expected_direction = locale.current.direction();
    if composer.direction() != expected_direction {
        composer.set_direction(expected_direction);
    }
}

fn sync_input_focus_from_router(
    router: Res<ShortcutRouter>,
    query: Query<(Entity, &A11yNodeMarker, &AccessibilityNode)>,
    mut input_focus: ResMut<InputFocus>,
    mut input_focus_visible: ResMut<InputFocusVisible>,
) {
    let target_key = &router.current_focus().0;
    let found = query
        .iter()
        .find(|(_, marker, a11y_node)| &marker.key == target_key && !a11y_node.is_hidden())
        .map(|(entity, _, _)| entity);

    match found {
        Some(entity) => {
            input_focus.set(entity, FocusCause::Navigated);
            input_focus_visible.0 = true;
        }
        None => {
            input_focus.clear();
        }
    }
}

fn project_a11y_and_emit_bridge_patches(
    locale: Res<UiLocale>,
    input_focus: Res<InputFocus>,
    live: Res<PoliteLiveQueue>,
    query: Query<(Entity, &A11yNodeMarker, &AccessibilityNode)>,
    mut projection: ResMut<A11yProjection>,
    mut emitter: ResMut<AriaBridgeEmitter>,
    mut status: ResMut<CatalogA11ySyncStatus>,
) {
    let mut nodes = Vec::new();
    let mut errors = Vec::new();

    for (entity, marker, a11y_node) in &query {
        match ProjectedA11yNode::from_bevy_node(entity, marker, a11y_node) {
            Ok(projected) => nodes.push(projected),
            Err(err) => errors.push(err),
        }
    }

    if !errors.is_empty() {
        status.errors = errors;
        return;
    }

    let focused_node = input_focus.get().map(A11yNodeId::from_entity);
    *projection = A11yProjection::from_nodes(nodes, focused_node, locale.current);

    match emitter.sync(&projection, &live) {
        Ok(_) => status.errors.clear(),
        Err(sync_errors) => status.errors = sync_errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::a11y::{A11ySemanticKey, NodeInteractivity};
    use crate::shortcuts::FocusId;
    use bevy::MinimalPlugins;
    use bevy::prelude::{Commands, With};

    #[derive(Resource, Default)]
    struct ReplaceFocusNode(bool);

    fn replace_focus_entity_in_update(
        mut commands: Commands,
        mut flag: ResMut<ReplaceFocusNode>,
        existing: Query<Entity, With<A11yNodeMarker>>,
    ) {
        if !flag.0 {
            return;
        }
        flag.0 = false;
        for entity in &existing {
            commands.entity(entity).despawn();
        }
        let mut node = accesskit::Node::new(accesskit::Role::Button);
        node.set_label("Replacement");
        commands.spawn((
            A11yNodeMarker {
                key: A11ySemanticKey::SendButton,
                reading_order: 0,
                interactivity: NodeInteractivity::Interactive,
            },
            AccessibilityNode(node),
        ));
    }

    #[test]
    fn focus_sync_ignores_unmounted_or_hidden_nodes_and_tracks_update_respawns() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, EfUiCatalogPlugin))
            .init_resource::<ReplaceFocusNode>()
            .add_systems(Update, replace_focus_entity_in_update);
        app.world_mut()
            .resource_mut::<ShortcutRouter>()
            .set_focus(FocusId(A11ySemanticKey::SendButton));

        // 1. Marker without AccessibilityNode is never focused.
        let bare = app
            .world_mut()
            .spawn(A11yNodeMarker {
                key: A11ySemanticKey::SendButton,
                reading_order: 0,
                interactivity: NodeInteractivity::Interactive,
            })
            .id();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
        assert!(
            app.world()
                .resource::<CatalogA11ySyncStatus>()
                .errors
                .is_empty()
        );
        app.world_mut().despawn(bare);

        // 2. Hidden AccessibilityNode is never focused.
        let mut hidden_node = accesskit::Node::new(accesskit::Role::Button);
        hidden_node.set_label("Hidden Send");
        hidden_node.set_hidden();
        let hidden = app
            .world_mut()
            .spawn((
                A11yNodeMarker {
                    key: A11ySemanticKey::SendButton,
                    reading_order: 0,
                    interactivity: NodeInteractivity::Interactive,
                },
                AccessibilityNode(hidden_node),
            ))
            .id();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
        assert!(
            app.world()
                .resource::<CatalogA11ySyncStatus>()
                .errors
                .is_empty()
        );
        app.world_mut()
            .resource::<A11yProjection>()
            .verify_zero_duplicate_nodes()
            .expect("hidden node must not trigger FocusNodeMissing");
        app.world_mut().despawn(hidden);

        // 3. Visible node mounted, then despawned & respawned via Update Commands on the next tick:
        //    PostUpdate runs after Update's ApplyDeferred, so focus tracks the new entity cleanly.
        let mut visible_node = accesskit::Node::new(accesskit::Role::Button);
        visible_node.set_label("Send");
        let original = app
            .world_mut()
            .spawn((
                A11yNodeMarker {
                    key: A11ySemanticKey::SendButton,
                    reading_order: 0,
                    interactivity: NodeInteractivity::Interactive,
                },
                AccessibilityNode(visible_node),
            ))
            .id();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(original));

        app.world_mut().resource_mut::<ReplaceFocusNode>().0 = true;
        app.update();
        let focused = app
            .world()
            .resource::<InputFocus>()
            .get()
            .expect("replacement entity must be focused");
        assert_ne!(focused, original);
        assert!(
            app.world()
                .resource::<CatalogA11ySyncStatus>()
                .errors
                .is_empty()
        );
        app.world()
            .resource::<A11yProjection>()
            .verify_zero_duplicate_nodes()
            .expect("respawned node in Update must stay synchronized in PostUpdate");
    }
}
