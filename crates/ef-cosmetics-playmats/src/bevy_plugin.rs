//! Opt-in Bevy `0.20.1` plugin translating playmat palettes, metallic card sleeves,
//! and interactive board-pet cooldown state machines into `bevy_pbr`
//! `StandardMaterial` handles and ECS marker entities.

use bevy::app::{App, Plugin, Update};
use bevy::asset::{Assets, Handle};
use bevy::color::{Color, LinearRgba};
use bevy::ecs::component::Component;
use bevy::ecs::message::{Message, MessageReader};
use bevy::ecs::resource::Resource;
use bevy::ecs::schedule::{IntoScheduleConfigs, SystemSet};
use bevy::ecs::system::{Commands, Query, Res, ResMut};
use bevy::pbr::StandardMaterial;
use bevy::time::Time;
use bevy::transform::components::Transform;

use crate::DistributionProfile;
use crate::catalog::CosmeticsCatalog;
use crate::loadout::{PlayerLoadoutStore, ResolvedLoadout};
use crate::playmats::{BoardPetPhase, FidgetOutcome, PlaymatDefinition, PlaymatPaletteTokens};
use crate::sleeves::SleeveDefinition;
use crate::styles::{CardStyleTreatment, EffectiveCardStyle};

/// Ordered [`Update`] sets registered by [`CosmeticsPlaymatsBevyPlugin`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CosmeticsSystemSet {
    /// Apply equip, profile, accessibility, and board-pet fidget messages.
    ApplyEvents,
    /// Advance board-pet cooldown state machines monotonically from [`Time`].
    TickPets,
    /// Build/update `bevy_pbr` `StandardMaterial` handles and marker entities.
    SyncMaterials,
}

/// ECS message modifying the active cosmetic loadout or compliance toggles.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum EquipCosmeticEvent {
    /// Equip a playmat by catalog ID.
    Playmat(String),
    /// Equip a card sleeve by catalog ID.
    Sleeve(String),
    /// Equip a board pet by catalog ID.
    BoardPet(String),
    /// Equip a card style treatment.
    CardStyle(CardStyleTreatment),
    /// Switch commercial compliance gating (`Commercial` / `NonCommercial`).
    SetDistributionProfile(DistributionProfile),
    /// Toggle `reduced_motion` accessibility mode.
    SetReducedMotion(bool),
}

/// ECS message triggering an interactive fidget animation on a board pet.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct TriggerBoardPetFidgetEvent {
    /// Board pet catalog ID.
    pub pet_id: String,
    /// Trigger identifier defined on that pet.
    pub trigger_id: String,
}

/// ECS resource owning the canonical [`CosmeticsCatalog`], [`PlayerLoadoutStore`],
/// and current compliance-gated [`ResolvedLoadout`].
#[derive(Resource, Debug, Clone)]
pub struct CosmeticsLoadoutResource {
    /// Canonical offline cosmetics catalog.
    pub catalog: CosmeticsCatalog,
    /// Mutable player loadout and board-pet state store.
    pub store: PlayerLoadoutStore,
    /// Active loadout resolved through compliance fallbacks and `reduced_motion`.
    pub resolved: ResolvedLoadout,
    /// Total successful loadout mutations or resolves applied.
    pub sync_count: u64,
    /// Most recent error string emitted while processing an event, if any.
    pub last_error: Option<String>,
    /// Most recent successful board-pet fidget outcome.
    pub last_fidget: Option<FidgetOutcome>,
}

impl Default for CosmeticsLoadoutResource {
    fn default() -> Self {
        let catalog = CosmeticsCatalog::canonical();
        let store = PlayerLoadoutStore::new_default(&catalog);
        let resolved = store
            .resolve_active_loadout(&catalog)
            .unwrap_or_else(|err| panic!("default cosmetics loadout must resolve: {err}"));
        Self {
            catalog,
            store,
            resolved,
            sync_count: 0,
            last_error: None,
            last_fidget: None,
        }
    }
}

/// Cached `bevy_pbr` [`StandardMaterial`] handles synchronized from the resolved loadout.
#[derive(Resource, Debug, Clone, Default)]
pub struct CosmeticsPbrMaterials {
    /// PBR surface material for the active planetary playmat.
    pub playmat_material: Option<Handle<StandardMaterial>>,
    /// Primary PBR material for the active card sleeve back.
    pub sleeve_material: Option<Handle<StandardMaterial>>,
    /// Metallic accent/filigree PBR material paired with the active sleeve.
    pub sleeve_metallic_accent: Option<Handle<StandardMaterial>>,
    /// Playmat ID currently baked into `playmat_material`.
    pub playmat_id: Option<String>,
    /// Sleeve ID currently baked into `sleeve_material`.
    pub sleeve_id: Option<String>,
    /// Card style treatment currently baked into sleeve metallic/roughness properties.
    pub style_treatment: Option<CardStyleTreatment>,
    /// Total material rebuild operations executed.
    pub material_build_count: u64,
}

/// Marker component attached to the active tabletop playmat surface entity.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct PlaymatSurfaceMarker {
    /// Resolved playmat ID (after commercial fallback).
    pub playmat_id: String,
    /// Eight-token color palette driving this playmat.
    pub palette: PlaymatPaletteTokens,
}

/// Marker component attached to the active card sleeve PBR preview/deck entity.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct SleeveMaterialMarker {
    /// Resolved sleeve ID (after commercial fallback).
    pub sleeve_id: String,
    /// Effective metallic factor derived from card style treatment.
    pub metallic: f32,
    /// Effective perceptual roughness derived from card style treatment.
    pub perceptual_roughness: f32,
}

/// Marker component attached to the interactive board-pet anchor beside the playmat.
#[derive(Component, Debug, Clone, PartialEq, Eq)]
pub struct BoardPetAnchorMarker {
    /// Resolved board pet catalog ID.
    pub pet_id: String,
    /// Current cooldown state-machine phase.
    pub phase: BoardPetPhase,
    /// Cumulative fidget count recorded on this pet.
    pub total_fidgets: u64,
    /// Whether `reduced_motion` suppressed active motion on this anchor.
    pub motion_suppressed: bool,
}

/// Parses a `#RRGGBB` or `#RGB` hex color string into a Bevy sRGB [`Color`],
/// falling back cleanly to neutral slate grey on malformed input.
#[must_use]
pub fn parse_hex_color(hex: &str) -> Color {
    let trimmed = hex.trim().trim_start_matches('#');
    let parsed = if trimmed.is_ascii() && trimmed.len() == 6 {
        let r = u8::from_str_radix(&trimmed[0..2], 16).ok();
        let g = u8::from_str_radix(&trimmed[2..4], 16).ok();
        let b = u8::from_str_radix(&trimmed[4..6], 16).ok();
        match (r, g, b) {
            (Some(r), Some(g), Some(b)) => Some((r, g, b)),
            _ => None,
        }
    } else if trimmed.is_ascii() && trimmed.len() == 3 {
        let r = u8::from_str_radix(&trimmed[0..1], 16).ok().map(|v| v * 17);
        let g = u8::from_str_radix(&trimmed[1..2], 16).ok().map(|v| v * 17);
        let b = u8::from_str_radix(&trimmed[2..3], 16).ok().map(|v| v * 17);
        match (r, g, b) {
            (Some(r), Some(g), Some(b)) => Some((r, g, b)),
            _ => None,
        }
    } else {
        None
    };

    match parsed {
        Some((r, g, b)) => Color::srgb_u8(r, g, b),
        None => Color::srgb(0.45, 0.45, 0.48),
    }
}

/// Builds a `bevy_pbr` [`StandardMaterial`] for a [`PlaymatDefinition`].
#[must_use]
pub fn build_playmat_material(def: &PlaymatDefinition) -> StandardMaterial {
    let base = parse_hex_color(&def.palette.surface_hex);
    let glow = parse_hex_color(&def.palette.ambient_glow_hex).to_linear();
    StandardMaterial {
        base_color: base,
        perceptual_roughness: 0.86,
        metallic: 0.05,
        emissive: LinearRgba::new(glow.red * 0.08, glow.green * 0.08, glow.blue * 0.08, 1.0),
        ..Default::default()
    }
}

/// Builds a `bevy_pbr` [`StandardMaterial`] for a [`SleeveDefinition`] modulated by
/// its resolved [`EffectiveCardStyle`].
#[must_use]
pub fn build_sleeve_material(
    def: &SleeveDefinition,
    style: &EffectiveCardStyle,
) -> StandardMaterial {
    let base = parse_hex_color(&def.primary_hex);
    let accent = parse_hex_color(&def.accent_hex).to_linear();
    let (metallic, roughness, emissive_scale) = match style.treatment {
        CardStyleTreatment::Standard => (0.18, 0.62, 0.0),
        CardStyleTreatment::ParallaxFoil => (0.72, 0.28, 0.10),
        CardStyleTreatment::Borderless => (0.28, 0.45, 0.04),
        CardStyleTreatment::ShowcasePlanetary => (0.58, 0.34, 0.08),
        CardStyleTreatment::EtchedBrass => (0.92, 0.22, 0.06),
        CardStyleTreatment::HologramStellaron => (0.85, 0.16, 0.24),
    };
    let effective_emissive = if style.animation_enabled {
        emissive_scale
    } else {
        emissive_scale * 0.35
    };
    StandardMaterial {
        base_color: base,
        metallic,
        perceptual_roughness: roughness,
        emissive: LinearRgba::new(
            accent.red * effective_emissive,
            accent.green * effective_emissive,
            accent.blue * effective_emissive,
            1.0,
        ),
        ..Default::default()
    }
}

/// Opt-in Bevy `0.20.1` plugin driving playmat/sleeve PBR materials and board-pet anchors.
#[derive(Debug, Default, Clone, Copy)]
pub struct CosmeticsPlaymatsBevyPlugin;

impl Plugin for CosmeticsPlaymatsBevyPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<CosmeticsLoadoutResource>() {
            app.init_resource::<CosmeticsLoadoutResource>();
        }
        if !app.world().contains_resource::<CosmeticsPbrMaterials>() {
            app.init_resource::<CosmeticsPbrMaterials>();
        }

        app.add_message::<EquipCosmeticEvent>()
            .add_message::<TriggerBoardPetFidgetEvent>()
            .configure_sets(
                Update,
                (
                    CosmeticsSystemSet::ApplyEvents.before(CosmeticsSystemSet::TickPets),
                    CosmeticsSystemSet::TickPets.before(CosmeticsSystemSet::SyncMaterials),
                ),
            )
            .add_systems(
                Update,
                apply_cosmetic_events.in_set(CosmeticsSystemSet::ApplyEvents),
            )
            .add_systems(
                Update,
                tick_board_pet_states.in_set(CosmeticsSystemSet::TickPets),
            )
            .add_systems(
                Update,
                sync_cosmetics_pbr_and_markers.in_set(CosmeticsSystemSet::SyncMaterials),
            );
    }
}

fn apply_cosmetic_events(
    mut res: ResMut<CosmeticsLoadoutResource>,
    time: Option<Res<Time>>,
    mut equip_events: MessageReader<EquipCosmeticEvent>,
    mut fidget_events: MessageReader<TriggerBoardPetFidgetEvent>,
) {
    let res = &mut *res;
    let mut dirty = false;
    let now_ms = time
        .as_ref()
        .map(|t| (t.elapsed_secs_f64() * 1000.0).max(0.0) as u64)
        .unwrap_or(0);

    for event in equip_events.read() {
        let outcome = match event {
            EquipCosmeticEvent::Playmat(id) => res.store.equip_playmat(&res.catalog, id),
            EquipCosmeticEvent::Sleeve(id) => res.store.equip_sleeve(&res.catalog, id),
            EquipCosmeticEvent::BoardPet(id) => res.store.equip_board_pet(&res.catalog, id),
            EquipCosmeticEvent::CardStyle(style) => {
                res.store.equip_card_style(&res.catalog, *style)
            }
            EquipCosmeticEvent::SetDistributionProfile(profile) => {
                res.store.set_distribution_profile(*profile);
                Ok(())
            }
            EquipCosmeticEvent::SetReducedMotion(reduced) => {
                res.store.set_reduced_motion(*reduced);
                Ok(())
            }
        };
        match outcome {
            Ok(()) => {
                dirty = true;
                res.last_error = None;
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
    }

    for event in fidget_events.read() {
        let reduced_motion = res.store.loadout.reduced_motion;
        let outcome = res.store.trigger_board_pet_fidget(
            &res.catalog,
            &event.pet_id,
            &event.trigger_id,
            now_ms,
            reduced_motion,
        );
        match outcome {
            Ok(fidget) => {
                res.last_fidget = Some(fidget);
                res.last_error = None;
                res.sync_count = res.sync_count.saturating_add(1);
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
    }

    if dirty {
        match res.store.resolve_active_loadout(&res.catalog) {
            Ok(resolved) => {
                res.resolved = resolved;
                res.sync_count = res.sync_count.saturating_add(1);
            }
            Err(err) => {
                res.last_error = Some(err.to_string());
            }
        }
    }
}

fn tick_board_pet_states(mut res: ResMut<CosmeticsLoadoutResource>, time: Option<Res<Time>>) {
    let Some(time) = time else {
        return;
    };
    let now_ms = (time.elapsed_secs_f64() * 1000.0).max(0.0) as u64;
    let mut last_err = None;
    for state in res.store.pet_states.values_mut() {
        if let Some(prev) = state.last_event_ms
            && now_ms < prev
        {
            continue;
        }
        if let Err(err) = state.tick(now_ms) {
            last_err = Some(err.to_string());
        }
    }
    if let Some(err) = last_err {
        res.last_error = Some(err);
    }
}

fn sync_cosmetics_pbr_and_markers(
    res: Res<CosmeticsLoadoutResource>,
    mut mats: ResMut<CosmeticsPbrMaterials>,
    materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut commands: Commands,
    mut playmat_query: Query<&mut PlaymatSurfaceMarker>,
    mut sleeve_query: Query<&mut SleeveMaterialMarker>,
    mut pet_query: Query<&mut BoardPetAnchorMarker>,
) {
    let playmat_def = res.catalog.playmat(&res.resolved.playmat_id);
    let sleeve_def = res.catalog.sleeve(&res.resolved.sleeve_id);
    let style = &res.resolved.card_style;

    if let Some(def) = playmat_def {
        let desired_playmat = PlaymatSurfaceMarker {
            playmat_id: def.id.clone(),
            palette: def.palette.clone(),
        };
        if let Some(mut existing) = playmat_query.iter_mut().next() {
            if *existing != desired_playmat {
                *existing = desired_playmat;
            }
        } else {
            commands.spawn((desired_playmat, Transform::IDENTITY));
        }
    }

    if let Some(def) = sleeve_def {
        let preview_mat = build_sleeve_material(def, style);
        let desired_sleeve = SleeveMaterialMarker {
            sleeve_id: def.id.clone(),
            metallic: preview_mat.metallic,
            perceptual_roughness: preview_mat.perceptual_roughness,
        };
        if let Some(mut existing) = sleeve_query.iter_mut().next() {
            if *existing != desired_sleeve {
                *existing = desired_sleeve;
            }
        } else {
            commands.spawn((desired_sleeve, Transform::from_xyz(-5.5, 0.1, 2.2)));
        }
    }

    let pet_state = res.store.pet_state(&res.resolved.board_pet_id);
    let desired_pet = BoardPetAnchorMarker {
        pet_id: res.resolved.board_pet_id.clone(),
        phase: pet_state.map(|s| s.phase).unwrap_or(BoardPetPhase::Idle),
        total_fidgets: pet_state.map(|s| s.total_fidgets).unwrap_or(0),
        motion_suppressed: res.resolved.reduced_motion,
    };
    if let Some(mut existing) = pet_query.iter_mut().next() {
        if *existing != desired_pet {
            *existing = desired_pet;
        }
    } else {
        commands.spawn((desired_pet, Transform::from_xyz(6.0, 0.25, 2.0)));
    }

    let needs_rebuild = mats.playmat_material.is_none()
        || mats.playmat_id.as_deref() != Some(res.resolved.playmat_id.as_str())
        || mats.sleeve_id.as_deref() != Some(res.resolved.sleeve_id.as_str())
        || mats.style_treatment != Some(style.treatment);

    if needs_rebuild && let Some(mut asset_store) = materials {
        if let Some(def) = playmat_def {
            mats.playmat_material = Some(asset_store.add(build_playmat_material(def)));
            mats.playmat_id = Some(def.id.clone());
        }
        if let Some(def) = sleeve_def {
            mats.sleeve_material = Some(asset_store.add(build_sleeve_material(def, style)));
            mats.sleeve_metallic_accent = Some(asset_store.add(StandardMaterial {
                base_color: parse_hex_color(&def.accent_hex),
                metallic: 0.94,
                perceptual_roughness: 0.2,
                ..Default::default()
            }));
            mats.sleeve_id = Some(def.id.clone());
            mats.style_treatment = Some(style.treatment);
        }
        mats.material_build_count = mats.material_build_count.saturating_add(1);
    }
}
