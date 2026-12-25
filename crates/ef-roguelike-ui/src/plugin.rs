//! Headless Bevy `0.20.1` plugin, authoritative wrapper resources, and AccessKit sync systems.

use accesskit::{Node as AccessKitNode, Role};
use bevy::MinimalPlugins;
use bevy::a11y::AccessibilityNode;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use ef_currency_wars::{CoOpRaidLedger, EquipmentComponent};
use ef_mtg_tutorial::GuidanceLevel;
use ef_roguelike_core::{MapVoteTally, RoguelikeRunState};
use ef_roguelike_pvpve::PvPvERaidState;
use serde::{Deserialize, Serialize};

use crate::models::{
    CurrencyShopViewModel, DivergentHudModel, PlaneMapViewModel, RoguelikeOnboardingHints,
    TrashyRaccoonHudModel,
};

/// Scope used when computing Currency Wars bond breakpoints for the shop view model.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BondDisplayScope {
    /// Count only the viewer's personal board (`OnField` + `OffField`).
    #[default]
    PersonalBoard,
    /// Pool deployed units across every seat in the co-op raid ledger.
    CoOpPooled,
}

/// Authoritative Divergent Universe expedition resource (read-only source for view models).
#[derive(Debug, Default, Clone, Resource)]
pub struct RoguelikeRunResource(pub Option<RoguelikeRunState>);

/// Authoritative co-op map vote tally resource.
#[derive(Debug, Default, Clone, Resource)]
pub struct MapVoteTallyResource(pub MapVoteTally);

/// Authoritative Currency Wars co-op raid ledger resource.
#[derive(Debug, Default, Clone, Resource)]
pub struct CurrencyRaidResource(pub Option<CoOpRaidLedger>);

/// Authoritative PvPvE Trashy Raccoon raid state resource.
#[derive(Debug, Default, Clone, Resource)]
pub struct PvPvERaidResource(pub Option<PvPvERaidState>);

/// Local viewer configuration steering projection, redaction, anvil preview, and onboarding tier.
#[derive(Debug, Clone, PartialEq, Eq, Resource, Serialize, Deserialize)]
pub struct RoguelikeUiConfig {
    /// Local seat ID used for currency shop projection and strict PvPvE fog-of-war redaction.
    pub viewer_seat: u32,
    /// Adaptive onboarding guidance tier.
    pub guidance_level: GuidanceLevel,
    /// Optional component pair currently loaded into the equipment synthesis anvil.
    pub synthesis_selection: Option<[EquipmentComponent; 2]>,
    /// Whether the Currency Wars bond tracker shows personal or co-op pooled counts.
    pub bond_scope: BondDisplayScope,
}

impl Default for RoguelikeUiConfig {
    fn default() -> Self {
        Self {
            viewer_seat: 0,
            guidance_level: GuidanceLevel::HandHeld,
            synthesis_selection: None,
            bond_scope: BondDisplayScope::PersonalBoard,
        }
    }
}

/// Derived headless UI view-model snapshot synchronized from authoritative domain resources.
///
/// This resource never duplicates or mutates authoritative gameplay state.
#[derive(Debug, Default, Clone, PartialEq, Eq, Resource, Serialize, Deserialize)]
pub struct RoguelikeUiState {
    /// Derived 3-plane DAG map view model, if an expedition is active.
    pub plane_map: Option<PlaneMapViewModel>,
    /// Derived Divergent Universe HUD model, if an expedition is active.
    pub divergent_hud: Option<DivergentHudModel>,
    /// Derived Currency Wars shop & economy model for `viewer_seat`, if a raid ledger is active.
    pub currency_shop: Option<CurrencyShopViewModel>,
    /// Derived seat-redacted Trashy Raccoon PvPvE HUD model, if a raid is active and viewer is seated.
    pub trashy_raccoon_hud: Option<TrashyRaccoonHudModel>,
    /// Derived `GuidanceLevel`-aware plain-language onboarding hints.
    pub onboarding_hints: RoguelikeOnboardingHints,
}

#[derive(Debug, Clone, Copy, Component)]
enum PanelSlot {
    PlaneMap,
    DivergentHud,
    CurrencyShop,
    TrashyRaccoon,
    OnboardingHints,
}

/// Marker component for the accessible plane-map UI node.
#[derive(Debug, Component)]
pub struct PlaneMapPanelNode;

/// Marker component for the accessible Divergent Universe HUD node.
#[derive(Debug, Component)]
pub struct DivergentHudPanelNode;

/// Marker component for the accessible Currency Wars shop UI node.
#[derive(Debug, Component)]
pub struct CurrencyShopPanelNode;

/// Marker component for the accessible Trashy Raccoon PvPvE HUD node.
#[derive(Debug, Component)]
pub struct TrashyRaccoonPanelNode;

/// Marker component for the accessible onboarding hints status node.
#[derive(Debug, Component)]
pub struct OnboardingHintsPanelNode;

/// Bevy `0.20.1` headless plugin registering roguelike UI view-model sync and AccessKit nodes.
#[derive(Debug, Default, Clone, Copy)]
pub struct RoguelikeUiPlugin;

impl Plugin for RoguelikeUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RoguelikeRunResource>()
            .init_resource::<MapVoteTallyResource>()
            .init_resource::<CurrencyRaidResource>()
            .init_resource::<PvPvERaidResource>()
            .init_resource::<RoguelikeUiConfig>()
            .init_resource::<RoguelikeUiState>()
            .add_systems(Startup, spawn_panel_nodes)
            .add_systems(
                Update,
                (sync_roguelike_view_models, sync_panel_accessibility).chain(),
            );
    }
}

/// Builds a ready-to-update headless Bevy `0.20.1` application with [`RoguelikeUiPlugin`].
pub fn build_headless_roguelike_ui_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, RoguelikeUiPlugin));
    app
}

fn empty_region_node(label: &str) -> AccessKitNode {
    let mut node = AccessKitNode::new(Role::Region);
    node.set_label(label.to_owned());
    node.set_description("Inactive".to_owned());
    node
}

fn spawn_panel_nodes(mut commands: Commands, ui_state: Res<RoguelikeUiState>) {
    commands.spawn((
        PlaneMapPanelNode,
        PanelSlot::PlaneMap,
        Node::default(),
        Text::new("Plane Map"),
        AccessibilityNode(ui_state.plane_map.as_ref().map_or_else(
            || empty_region_node("Divergent Universe Plane Map"),
            PlaneMapViewModel::to_accesskit_node,
        )),
    ));
    commands.spawn((
        DivergentHudPanelNode,
        PanelSlot::DivergentHud,
        Node::default(),
        Text::new("Divergent HUD"),
        AccessibilityNode(ui_state.divergent_hud.as_ref().map_or_else(
            || empty_region_node("Divergent Universe HUD"),
            DivergentHudModel::to_accesskit_node,
        )),
    ));
    commands.spawn((
        CurrencyShopPanelNode,
        PanelSlot::CurrencyShop,
        Node::default(),
        Text::new("Currency Wars Shop"),
        AccessibilityNode(ui_state.currency_shop.as_ref().map_or_else(
            || empty_region_node("Currency Wars Shop"),
            CurrencyShopViewModel::to_accesskit_node,
        )),
    ));
    commands.spawn((
        TrashyRaccoonPanelNode,
        PanelSlot::TrashyRaccoon,
        Node::default(),
        Text::new("Trashy Raccoon HUD"),
        AccessibilityNode(ui_state.trashy_raccoon_hud.as_ref().map_or_else(
            || empty_region_node("Trashy Raccoon Raid HUD"),
            TrashyRaccoonHudModel::to_accesskit_node,
        )),
    ));
    commands.spawn((
        OnboardingHintsPanelNode,
        PanelSlot::OnboardingHints,
        Node::default(),
        Text::new("Onboarding Hints"),
        AccessibilityNode(ui_state.onboarding_hints.to_accesskit_node()),
    ));
}

#[derive(bevy::ecs::system::SystemParam)]
struct SyncInputs<'w> {
    run: Res<'w, RoguelikeRunResource>,
    votes: Res<'w, MapVoteTallyResource>,
    ledger: Res<'w, CurrencyRaidResource>,
    pvpve: Res<'w, PvPvERaidResource>,
    config: Res<'w, RoguelikeUiConfig>,
}

fn sync_roguelike_view_models(inputs: SyncInputs<'_>, mut ui_state: ResMut<'_, RoguelikeUiState>) {
    let any_changed = inputs.run.is_changed()
        || inputs.votes.is_changed()
        || inputs.ledger.is_changed()
        || inputs.pvpve.is_changed()
        || inputs.config.is_changed();
    if !any_changed {
        return;
    }

    let vote_ref = if inputs.votes.0.votes().is_empty() {
        None
    } else {
        Some(&inputs.votes.0)
    };

    ui_state.plane_map = inputs
        .run
        .0
        .as_ref()
        .map(|run| PlaneMapViewModel::from_run(run, vote_ref));
    ui_state.divergent_hud = inputs.run.0.as_ref().map(DivergentHudModel::from_run);

    ui_state.currency_shop =
        inputs
            .ledger
            .0
            .as_ref()
            .and_then(|ledger| match inputs.config.bond_scope {
                BondDisplayScope::PersonalBoard => ledger
                    .seats()
                    .iter()
                    .find(|seat| seat.player.0 == inputs.config.viewer_seat)
                    .map(|seat| {
                        CurrencyShopViewModel::from_coop_seat(
                            seat,
                            inputs.config.synthesis_selection,
                        )
                    }),
                BondDisplayScope::CoOpPooled => CurrencyShopViewModel::from_coop_ledger_pooled(
                    ledger,
                    inputs.config.viewer_seat,
                    inputs.config.synthesis_selection,
                ),
            });

    ui_state.trashy_raccoon_hud =
        inputs.pvpve.0.as_ref().and_then(|raid| {
            TrashyRaccoonHudModel::from_raid_state(raid, inputs.config.viewer_seat)
        });

    ui_state.onboarding_hints = RoguelikeOnboardingHints::for_level(inputs.config.guidance_level);
}

fn sync_panel_accessibility(
    ui_state: Res<RoguelikeUiState>,
    mut panels: Query<(&mut AccessibilityNode, &PanelSlot)>,
) {
    if !ui_state.is_changed() {
        return;
    }

    for (mut a11y, slot) in &mut panels {
        a11y.0 = match slot {
            PanelSlot::PlaneMap => ui_state.plane_map.as_ref().map_or_else(
                || empty_region_node("Divergent Universe Plane Map"),
                PlaneMapViewModel::to_accesskit_node,
            ),
            PanelSlot::DivergentHud => ui_state.divergent_hud.as_ref().map_or_else(
                || empty_region_node("Divergent Universe HUD"),
                DivergentHudModel::to_accesskit_node,
            ),
            PanelSlot::CurrencyShop => ui_state.currency_shop.as_ref().map_or_else(
                || empty_region_node("Currency Wars Shop"),
                CurrencyShopViewModel::to_accesskit_node,
            ),
            PanelSlot::TrashyRaccoon => ui_state.trashy_raccoon_hud.as_ref().map_or_else(
                || empty_region_node("Trashy Raccoon Raid HUD"),
                TrashyRaccoonHudModel::to_accesskit_node,
            ),
            PanelSlot::OnboardingHints => ui_state.onboarding_hints.to_accesskit_node(),
        };
    }
}
