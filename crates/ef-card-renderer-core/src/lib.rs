#![forbid(unsafe_code)]
//! Reusable multi-LOD MTG/HSR card renderer and frame composer shared across
//! desktop Bevy UI, 3D card quads, and browser WASM targets.

pub mod ascii_fallback;
pub mod card_frame_layout_and_text_fit_bounds;
pub mod hover_fit;
pub mod layout;
pub mod model;
pub mod svg;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub use ascii_fallback::{
    TooltipCardSnapshot, build_tooltip_card_snapshot, format_loyalty_cost_ascii,
    format_mana_cost_ascii, format_mana_pip_ascii, format_oracle_text_ascii, format_saga_row_ascii,
    is_pure_ascii, sanitize_card_text_ascii, sanitize_scene_for_ascii,
};
pub use card_frame_layout_and_text_fit_bounds::{
    CardFrameBoundsError, CardFrameBoxSet, CardFrameLayoutReport, ORACLE_FONT_MAX_TENTHS_PT,
    ORACLE_FONT_MIN_TENTHS_PT, ORACLE_FONT_STEP_TENTHS_PT, canonical_card_frame_boxes,
    compute_frame_layout_report, estimate_oracle_capacity_chars_pure, rects_overlap_pure,
    select_oracle_font_tenths_pt_pure, validate_frame_boxes_non_overlapping,
};
pub use hover_fit::{
    HoverCardFitSummary, HoverPipBadgeAscii, HoverReminderFoldAscii, build_hover_card_fit_summary,
    fold_hover_reminders_ascii, hover_pip_badge_ascii,
};
pub use layout::{
    BPS_SCALE, CardLayoutScene, CardRenderLod, IconKind, LayerRole, RectBps, SceneIconCall,
    SceneRectLayer, SceneTextCall, TextAlign, TextRole, compose_card_layout, compute_scene_digest,
};
pub use model::{
    CardFrameStyle, CardPalette, CardRarity, CardRenderModel, CounterBadge, CounterKind,
    DecklistLegality, HsrPathAccent, LoyaltyAbilityRow, ManaColor, ManaPip, PlaneswalkerState,
    PlayableAura, PowerToughnessState, Rgba8, SagaChapterRow, StatTint, parse_mana_cost,
    resolve_palette,
};
pub use svg::{escape_xml, render_card_svg, render_card_svg_from_scene};

/// Typed errors emitted by card renderer helpers.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum CardRenderError {
    #[error("JSON serialization error: {0}")]
    Serialization(String),
}

/// Canonical 64-bit FNV-1a digest re-exported from `ef-core`.
pub use ef_core::digest::fnv1a_64;

/// Per-LOD snapshot included in [`CardRendererShowcase`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LodShowcaseEntry {
    pub lod: CardRenderLod,
    pub frame_key: String,
    pub layer_count: usize,
    pub text_count: usize,
    pub icon_count: usize,
    pub svg_bytes: usize,
    pub digest_fnv1a: u64,
    pub zero_primary_overlaps: bool,
    pub all_in_bounds: bool,
}

/// Summary snapshot returned by [`showcase_card_renderer_core`] for CLI and MCP inspection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardRendererShowcase {
    pub crate_name: String,
    pub lod_count: usize,
    pub entries: Vec<LodShowcaseEntry>,
    pub total_svg_bytes: usize,
    pub combined_digest_fnv1a: u64,
}

/// Builds a deterministic showcase summary rendering canonical sample cards across all 5 LODs.
#[must_use]
pub fn showcase_card_renderer_core() -> CardRendererShowcase {
    let sample = CardRenderModel {
        title: "Astral Trailblazer".to_string(),
        mana_cost: "{1}{W}{U}".to_string(),
        color_identity: vec![ManaColor::White, ManaColor::Blue],
        frame_style: CardFrameStyle::HybridSplit(ManaColor::White, ManaColor::Blue),
        hsr_path_accent: Some(HsrPathAccent::Preservation),
        typeline: "Legendary Creature \u{2014} Explorer".to_string(),
        rarity: CardRarity::Mythic,
        set_code: "EFX".to_string(),
        collector_number: "001/250".to_string(),
        oracle_text: "Vigilance, Ward {2}. Whenever another creature enters under your control, put a shield counter on it.".to_string(),
        flavor_text: Some("Rules are meant to be broken, politely.".to_string()),
        power_toughness: Some(PowerToughnessState {
            base_power: 3,
            base_toughness: 4,
            current_power: 4,
            current_toughness: 5,
            damage_marked: 1,
        }),
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords: vec!["Vigilance".to_string(), "Ward".to_string()],
        counters: vec![
            CounterBadge {
                kind: CounterKind::Shield,
                count: 1,
            },
            CounterBadge {
                kind: CounterKind::PlusOnePlusOne,
                count: 2,
            },
        ],
        tapped: true,
        summoning_sick: false,
        playable_aura: PlayableAura::CastInstant,
        foil_sheen: true,
        token_cluster_count: 2,
        attachment_stack_count: 1,
        art_seed: 42,
        target_tag: Some("Hero".to_string()),
        seat_color: Some(Rgba8::rgb(96, 186, 252)),
        copy_count: 4,
        legality: DecklistLegality::Legal,
    };

    let mut entries = Vec::with_capacity(CardRenderLod::ALL.len());
    let mut total_svg_bytes = 0usize;
    let mut combined_bytes = Vec::new();
    for lod in CardRenderLod::ALL {
        let scene = compose_card_layout(&sample, lod);
        let svg = render_card_svg_from_scene(&sample, &scene);
        total_svg_bytes = total_svg_bytes.saturating_add(svg.len());
        combined_bytes.extend_from_slice(&scene.digest_fnv1a.to_le_bytes());
        entries.push(LodShowcaseEntry {
            lod,
            frame_key: scene.frame_key.clone(),
            layer_count: scene.layers.len(),
            text_count: scene.texts.len(),
            icon_count: scene.icons.len(),
            svg_bytes: svg.len(),
            digest_fnv1a: scene.digest_fnv1a,
            zero_primary_overlaps: scene.primary_slot_overlaps().is_empty(),
            all_in_bounds: scene.all_rects_in_bounds(),
        });
    }

    CardRendererShowcase {
        crate_name: "ef-card-renderer-core".to_string(),
        lod_count: entries.len(),
        entries,
        total_svg_bytes,
        combined_digest_fnv1a: fnv1a_64(&combined_bytes),
    }
}
