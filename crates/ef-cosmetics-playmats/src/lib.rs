#![forbid(unsafe_code)]
//! Deterministic procedural SVG card sleeves, planetary playmats, interactive
//! board-pet fidget cooldown state machines, card style treatments with
//! `reduced_motion` fallbacks, avatar/title loadouts, and commercial compliance
//! gating for desktop and `wasm32` clients.

#[cfg(feature = "bevy-plugin")]
pub mod bevy_plugin;
pub mod catalog;
pub mod entitlement_and_foil_budget_bounds;
pub mod loadout;
pub mod playmats;
pub mod sleeves;
pub mod styles;
pub mod weather_and_intaglio_showcase;

use serde::{Deserialize, Serialize};
use thiserror::Error;

#[cfg(feature = "bevy-plugin")]
pub use bevy_plugin::{
    BoardPetAnchorMarker, CosmeticsLoadoutResource, CosmeticsPbrMaterials,
    CosmeticsPlaymatsBevyPlugin, CosmeticsSystemSet, EquipCosmeticEvent, PlaymatSurfaceMarker,
    SleeveMaterialMarker, TriggerBoardPetFidgetEvent, build_playmat_material,
    build_sleeve_material, parse_hex_color,
};

pub use catalog::{
    AvatarDefinition, CosmeticsCatalog, DEFAULT_AVATAR_ID, DEFAULT_BOARD_PET_ID,
    DEFAULT_PLAYMAT_ID, DEFAULT_SLEEVE_ID, DEFAULT_TITLE_ID, TitleDefinition,
};
pub use entitlement_and_foil_budget_bounds::{
    CosmeticEntitlementRecord, CosmeticSlotKind, DESKTOP_FOIL_CAP_BPS, DESKTOP_VRAM_CAP_MB,
    ENTITLEMENT_FOIL_KANI_HARNESS_COUNT, EntitlementBudgetError, EntitlementGateDecision,
    FOIL_BUDGET_FULL_BPS, FoilBudgetRequest, FoilBudgetResolution, FoilShaderTier,
    MOBILE_WEBGPU_FOIL_CAP_BPS, MOBILE_WEBGPU_VRAM_CAP_MB, REDUCED_MOTION_FOIL_CAP_BPS,
    RenderBudgetTarget, evaluate_cosmetic_entitlement, has_zero_gameplay_stats_pure,
    resolve_foil_budget_pure, resolve_match_foil_budget,
};
pub use loadout::{
    DeckCosmeticOverride, LOADOUT_SCHEMA_VERSION, PersistedLoadoutEnvelope, PlayerLoadout,
    PlayerLoadoutStore, ResolvedLoadout,
};
pub use playmats::{
    BoardPetDefinition, BoardPetPhase, BoardPetStateMachine, FidgetOutcome, FidgetTrigger,
    PlaymatDefinition, PlaymatPaletteTokens, default_board_pets, default_playmats,
    render_playmat_svg,
};
pub use sleeves::{
    SLEEVE_COUNT, SleeveDefinition, SleeveMotif, default_sleeves, extract_svg_defs_ids,
    render_sleeve_svg, validate_unique_defs_prefixes,
};
pub use styles::{
    CardStyleSpec, CardStyleTreatment, EffectiveCardStyle, ReducedMotionStyle, default_card_styles,
    render_style_overlay_svg, resolve_effective_style,
};
pub use weather_and_intaglio_showcase::{
    COMMERCIAL_FALLBACK_NARRATOR_UUID, IntaglioSleevePreset, LicenseGateDecision, MAX_WEATHER_BPS,
    PlaymatWeatherInput, PlaymatWeatherKind, REDUCED_MOTION_FLASH_CAP_BPS, SleeveOpticalTier,
    WeatherIntaglioShowcaseReport, WeatherPlaymatSpec, build_weather_intaglio_showcase,
    clamp_weather_bps, compute_weather_playmat_spec, default_intaglio_sleeve_presets,
    evaluate_sleeve_license_gate, is_asset_permitted,
};

/// Maximum SVG viewport dimension (width or height) permitted by procedural renderers.
pub const MAX_SVG_DIM: u32 = 8_192;

/// Distribution profile governing commercial asset compliance gates.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub enum DistributionProfile {
    /// Strict commercial build: non-commercial assets fail closed to safe fallbacks.
    #[default]
    Commercial,
    /// Non-commercial personal/community build allowing preview or fan-sourced items.
    NonCommercial,
}

/// Cosmetic tier used for catalog sorting and UI badge styling.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CosmeticRarity {
    Common,
    Uncommon,
    Rare,
    Mythic,
    Signature,
}

/// Asset compliance tag attached to every sleeve, playmat, style, avatar, and title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComplianceTag {
    /// True when the asset is cleared for commercial distribution.
    pub commercial_safe: bool,
    /// Safe fallback asset ID substituted when `commercial_safe` is false in commercial builds.
    pub fallback_id: String,
    /// Human-readable rationale for the compliance classification.
    pub rationale: String,
}

impl ComplianceTag {
    /// Creates a commercial-safe compliance tag.
    #[must_use]
    pub fn commercial(fallback_id: impl Into<String>) -> Self {
        Self {
            commercial_safe: true,
            fallback_id: fallback_id.into(),
            rationale: "Original procedural asset cleared for commercial builds.".to_string(),
        }
    }

    /// Creates a non-commercial compliance tag pointing to a safe fallback asset.
    #[must_use]
    pub fn non_commercial(fallback_id: impl Into<String>, rationale: impl Into<String>) -> Self {
        Self {
            commercial_safe: false,
            fallback_id: fallback_id.into(),
            rationale: rationale.into(),
        }
    }
}

/// Typed errors emitted by catalog validation, fidget triggers, loadout edits, and persistence.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CosmeticsError {
    #[error("unknown cosmetic item id `{0}`")]
    UnknownItem(String),
    #[error("cosmetic item `{0}` is locked and must be unlocked before equipping")]
    ItemLocked(String),
    #[error("unknown board pet id `{0}`")]
    UnknownBoardPet(String),
    #[error("unknown fidget trigger id `{trigger_id}` on board pet `{pet_id}`")]
    UnknownFidgetTrigger { pet_id: String, trigger_id: String },
    #[error("fidget trigger `{trigger_id}` is on cooldown for {remaining_ms}ms")]
    FidgetOnCooldown {
        trigger_id: String,
        remaining_ms: u64,
    },
    #[error("board pet timestamp regression: now={now_ms}ms < last={last_ms}ms")]
    TimestampRegression { now_ms: u64, last_ms: u64 },
    #[error(
        "non-commercial item `{item_id}` has invalid or non-commercial fallback `{fallback_id}`"
    )]
    InvalidCommercialFallback {
        item_id: String,
        fallback_id: String,
    },
    #[error("duplicate `<defs>` id prefix `{0}`")]
    DuplicateDefsPrefix(String),
    #[error("SVG contains disallowed external URL reference in `{0}`")]
    ExternalUrlDisallowed(String),
    #[error("JSON serialization error: {0}")]
    Serialization(String),
    #[error("JSON deserialization error: {0}")]
    Deserialization(String),
    #[error("unsupported loadout schema version {found} (expected {expected})")]
    UnsupportedSchemaVersion { found: u32, expected: u32 },
    #[error("loadout digest mismatch: expected {expected:016x}, computed {computed:016x}")]
    DigestMismatch { expected: u64, computed: u64 },
}

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Escapes all five XML special characters (`&`, `<`, `>`, `"`, `'`) while
/// stripping XML-invalid control chars and invisible/bidi format characters.
#[must_use]
pub fn escape_xml(input: &str) -> String {
    ef_core::spoiler_norm::escape_xml_safe(input)
}

/// Returns true if an SVG string references an external network URL or foreign href.
///
/// The XML namespace declaration `xmlns="http://www.w3.org/2000/svg"` is permitted;
/// all other `http://`, `https://`, `ftp://`, `//`, `@import`, or `url(http...)` patterns
/// are rejected.
#[must_use]
pub fn contains_external_url(svg: &str) -> bool {
    let sanitized = svg
        .replace("xmlns=\"http://www.w3.org/2000/svg\"", "")
        .replace("xmlns='http://www.w3.org/2000/svg'", "");
    let lower = sanitized.to_ascii_lowercase();
    lower.contains("http://")
        || lower.contains("https://")
        || lower.contains("ftp://")
        || lower.contains("ws://")
        || lower.contains("wss://")
        || lower.contains("data:")
        || lower.contains("javascript:")
        || lower.contains("@import")
        || lower.contains("url(//")
        || lower.contains("xlink:href=\"//")
        || lower.contains("xlink:href='//")
        || lower.contains("href=\"//")
        || lower.contains("href='//")
}

/// Static SVG integrity checks reported by [`showcase_cosmetics_playmats`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseSvgChecks {
    pub unique_defs_prefixes_ok: bool,
    pub zero_external_urls_ok: bool,
}

/// Runtime behavior checks reported by [`showcase_cosmetics_playmats`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcaseRuntimeChecks {
    pub commercial_fallback_active: bool,
    pub reduced_motion_suppresses_animation: bool,
    pub json_roundtrip_digest_match: bool,
}

/// Summary snapshot returned by [`showcase_cosmetics_playmats`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CosmeticsPlaymatsShowcase {
    pub crate_name: String,
    pub sleeve_count: usize,
    pub playmat_count: usize,
    pub card_style_count: usize,
    pub avatar_count: usize,
    pub title_count: usize,
    pub board_pet_count: usize,
    pub svg_checks: ShowcaseSvgChecks,
    pub runtime_checks: ShowcaseRuntimeChecks,
    pub total_sleeve_svg_bytes: usize,
    pub total_playmat_svg_bytes: usize,
    pub total_style_overlay_svg_bytes: usize,
    pub sample_fidget_count: u64,
    pub catalog_digest_fnv1a: u64,
    pub loadout_digest_fnv1a: u64,
    pub combined_digest_fnv1a: u64,
}

/// Builds a deterministic showcase summary exercising sleeves, playmats, styles,
/// board-pet fidgets, compliance fallback, reduced motion, and lossless persistence.
#[must_use]
pub fn showcase_cosmetics_playmats() -> CosmeticsPlaymatsShowcase {
    let catalog = CosmeticsCatalog::canonical();
    let unique_defs_prefixes_ok = catalog.validate_unique_prefixes().is_ok();

    let mut total_sleeve_svg_bytes = 0usize;
    let mut zero_external_urls_ok = true;
    for sleeve in &catalog.sleeves {
        let svg = render_sleeve_svg(sleeve, 250, 350);
        if contains_external_url(&svg) {
            zero_external_urls_ok = false;
        }
        total_sleeve_svg_bytes = total_sleeve_svg_bytes.saturating_add(svg.len());
    }

    let mut total_playmat_svg_bytes = 0usize;
    for playmat in &catalog.playmats {
        let svg = render_playmat_svg(playmat, 1280, 720, false);
        if contains_external_url(&svg) {
            zero_external_urls_ok = false;
        }
        total_playmat_svg_bytes = total_playmat_svg_bytes.saturating_add(svg.len());
    }

    let mut total_style_overlay_svg_bytes = 0usize;
    for style in &catalog.card_styles {
        let svg = render_style_overlay_svg(style.treatment, "showcase", 250, 350, false);
        if contains_external_url(&svg) {
            zero_external_urls_ok = false;
        }
        total_style_overlay_svg_bytes = total_style_overlay_svg_bytes.saturating_add(svg.len());
    }

    let mut store = PlayerLoadoutStore::new_default(&catalog);
    let _ = store.unlock(&catalog, "sleeve.astral_promo_nc");
    let _ = store.equip_sleeve(&catalog, "sleeve.astral_promo_nc");
    store.set_distribution_profile(DistributionProfile::Commercial);
    let commercial_fallback_active = store
        .resolve_active_loadout(&catalog)
        .map(|resolved| resolved.sleeve_id == DEFAULT_SLEEVE_ID && resolved.any_fallback_applied())
        .unwrap_or(false);

    let reduced = resolve_effective_style(CardStyleTreatment::HologramStellaron, true);
    let reduced_motion_suppresses_animation = !reduced.animation_enabled;

    let mut sample_fidget_count = 0u64;
    if let Some(pet) = catalog.board_pet(DEFAULT_BOARD_PET_ID)
        && let Some(first_trigger) = pet.fidget_triggers.first()
        && let Ok(_outcome) =
            store.trigger_board_pet_fidget(&catalog, &pet.id, &first_trigger.id, 1_000, false)
    {
        sample_fidget_count = store
            .pet_state(&pet.id)
            .map(|state| state.total_fidgets)
            .unwrap_or(0);
    }

    let loadout_digest_fnv1a = store.digest_fnv1a();
    let json_roundtrip_digest_match = store
        .to_json_lossless()
        .and_then(|json| PlayerLoadoutStore::from_json_lossless(&json))
        .map(|reloaded| reloaded.digest_fnv1a() == loadout_digest_fnv1a)
        .unwrap_or(false);

    let catalog_digest_fnv1a = catalog.digest_fnv1a();
    let mut combined = Vec::with_capacity(16);
    combined.extend_from_slice(&catalog_digest_fnv1a.to_le_bytes());
    combined.extend_from_slice(&loadout_digest_fnv1a.to_le_bytes());

    CosmeticsPlaymatsShowcase {
        crate_name: "ef-cosmetics-playmats".to_string(),
        sleeve_count: catalog.sleeves.len(),
        playmat_count: catalog.playmats.len(),
        card_style_count: catalog.card_styles.len(),
        avatar_count: catalog.avatars.len(),
        title_count: catalog.titles.len(),
        board_pet_count: catalog.board_pets.len(),
        svg_checks: ShowcaseSvgChecks {
            unique_defs_prefixes_ok,
            zero_external_urls_ok,
        },
        runtime_checks: ShowcaseRuntimeChecks {
            commercial_fallback_active,
            reduced_motion_suppresses_animation,
            json_roundtrip_digest_match,
        },
        total_sleeve_svg_bytes,
        total_playmat_svg_bytes,
        total_style_overlay_svg_bytes,
        sample_fidget_count,
        catalog_digest_fnv1a,
        loadout_digest_fnv1a,
        combined_digest_fnv1a: fnv1a_64(&combined),
    }
}
