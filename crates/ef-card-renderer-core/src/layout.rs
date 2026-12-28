//! Deterministic integer basis-point (`0..=10000`) multi-LOD layout composer.
//!
//! Every LOD produces a platform-neutral [`CardLayoutScene`] consumed identically
//! by Bevy UI nodes, GPU card shaders, and the Browser WASM SVG renderer.

use serde::{Deserialize, Serialize};

use crate::fnv1a_64;
use crate::model::{CardFrameStyle, CardPalette, CardRenderModel, Rgba8, resolve_palette};

/// Maximum basis-point coordinate representing 100.00% of card width or height.
pub const BPS_SCALE: u16 = 10_000;

/// Five display levels of detail supported by the unified card renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardRenderLod {
    FullInspect,
    HandCard,
    BattlefieldPermanent,
    StackItem,
    DecklistStrip,
}

impl CardRenderLod {
    /// All five display LODs in descending visual detail order.
    pub const ALL: [Self; 5] = [
        Self::FullInspect,
        Self::HandCard,
        Self::BattlefieldPermanent,
        Self::StackItem,
        Self::DecklistStrip,
    ];

    /// Stable machine key for this LOD.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::FullInspect => "full_inspect",
            Self::HandCard => "hand_card",
            Self::BattlefieldPermanent => "battlefield_permanent",
            Self::StackItem => "stack_item",
            Self::DecklistStrip => "decklist_strip",
        }
    }

    /// Canonical SVG / virtual viewport dimensions `(width, height)` for this LOD.
    #[must_use]
    pub const fn viewport_size(self) -> (u32, u32) {
        match self {
            Self::FullInspect => (300, 420),
            Self::HandCard => (240, 336),
            Self::BattlefieldPermanent => (220, 260),
            Self::StackItem => (420, 88),
            Self::DecklistStrip => (460, 56),
        }
    }
}

/// Normalized integer basis-point rectangle (`0..=10000` on both axes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RectBps {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

impl RectBps {
    /// Creates a new basis-point rectangle.
    #[must_use]
    pub const fn new(x: u16, y: u16, w: u16, h: u16) -> Self {
        Self { x, y, w, h }
    }

    /// Right edge in basis points.
    #[must_use]
    pub const fn right(self) -> u32 {
        self.x as u32 + self.w as u32
    }

    /// Bottom edge in basis points.
    #[must_use]
    pub const fn bottom(self) -> u32 {
        self.y as u32 + self.h as u32
    }

    /// Returns true if the rectangle has positive area and stays within `0..=10000`.
    #[must_use]
    pub const fn is_valid_within_bounds(self) -> bool {
        self.w > 0
            && self.h > 0
            && self.right() <= BPS_SCALE as u32
            && self.bottom() <= BPS_SCALE as u32
    }

    /// Returns true if two rectangles have strictly positive overlapping area.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        let sep_x = self.right() <= other.x as u32 || other.right() <= self.x as u32;
        let sep_y = self.bottom() <= other.y as u32 || other.bottom() <= self.y as u32;
        !sep_x && !sep_y
    }
}

/// Semantic role of a rectangular draw layer inside a card scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LayerRole {
    PlayableAura,
    TokenShadow,
    OuterFrame,
    InnerBody,
    Pinline,
    TitleBar,
    ArtWindow,
    TypelineBar,
    OracleBox,
    FlavorDivider,
    SagaTrack,
    SagaRow,
    LoyaltyRow,
    PtShield,
    LoyaltyShield,
    FooterBar,
    CopyCountPill,
    KeywordBadge,
    CounterPill,
    TokenMonolithBadge,
    AttachmentBadge,
    SeatStripe,
    SummoningSickMist,
    FoilSheen,
    DfcTag,
}

impl LayerRole {
    /// Returns true if this role represents a primary non-overlapping structural slot.
    #[must_use]
    pub const fn is_primary_slot(self) -> bool {
        matches!(
            self,
            Self::TitleBar
                | Self::ArtWindow
                | Self::TypelineBar
                | Self::OracleBox
                | Self::FooterBar
                | Self::CopyCountPill
        )
    }

    /// Stable machine key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::PlayableAura => "playable_aura",
            Self::TokenShadow => "token_shadow",
            Self::OuterFrame => "outer_frame",
            Self::InnerBody => "inner_body",
            Self::Pinline => "pinline",
            Self::TitleBar => "title_bar",
            Self::ArtWindow => "art_window",
            Self::TypelineBar => "typeline_bar",
            Self::OracleBox => "oracle_box",
            Self::FlavorDivider => "flavor_divider",
            Self::SagaTrack => "saga_track",
            Self::SagaRow => "saga_row",
            Self::LoyaltyRow => "loyalty_row",
            Self::PtShield => "pt_shield",
            Self::LoyaltyShield => "loyalty_shield",
            Self::FooterBar => "footer_bar",
            Self::CopyCountPill => "copy_count_pill",
            Self::KeywordBadge => "keyword_badge",
            Self::CounterPill => "counter_pill",
            Self::TokenMonolithBadge => "token_monolith_badge",
            Self::AttachmentBadge => "attachment_badge",
            Self::SeatStripe => "seat_stripe",
            Self::SummoningSickMist => "summoning_sick_mist",
            Self::FoilSheen => "foil_sheen",
            Self::DfcTag => "dfc_tag",
        }
    }
}

/// Horizontal text alignment inside a draw box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Semantic role of a text draw call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextRole {
    Title,
    Typeline,
    Oracle,
    Flavor,
    PowerToughness,
    LoyaltyValue,
    LoyaltyCost,
    LoyaltyText,
    SagaNumeral,
    SagaText,
    Collector,
    Keyword,
    Counter,
    TokenCount,
    AttachmentCount,
    CopyCount,
    TargetTag,
    DfcIndicator,
}

impl TextRole {
    /// Stable machine key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Typeline => "typeline",
            Self::Oracle => "oracle",
            Self::Flavor => "flavor",
            Self::PowerToughness => "power_toughness",
            Self::LoyaltyValue => "loyalty_value",
            Self::LoyaltyCost => "loyalty_cost",
            Self::LoyaltyText => "loyalty_text",
            Self::SagaNumeral => "saga_numeral",
            Self::SagaText => "saga_text",
            Self::Collector => "collector",
            Self::Keyword => "keyword",
            Self::Counter => "counter",
            Self::TokenCount => "token_count",
            Self::AttachmentCount => "attachment_count",
            Self::CopyCount => "copy_count",
            Self::TargetTag => "target_tag",
            Self::DfcIndicator => "dfc_indicator",
        }
    }
}

/// Icon primitive placed inside a card scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum IconKind {
    ManaPip,
    RaritySet,
    PathCrest,
    KeywordGlyph,
    LegalityDot,
    TappedIndicator,
    DfcFaceBadge,
}

impl IconKind {
    /// Stable machine key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::ManaPip => "mana_pip",
            Self::RaritySet => "rarity_set",
            Self::PathCrest => "path_crest",
            Self::KeywordGlyph => "keyword_glyph",
            Self::LegalityDot => "legality_dot",
            Self::TappedIndicator => "tapped_indicator",
            Self::DfcFaceBadge => "dfc_face_badge",
        }
    }
}

/// Rectangular layer emitted in deterministic painter order (`z_order`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneRectLayer {
    pub id: String,
    pub role: LayerRole,
    pub rect: RectBps,
    pub fill: Rgba8,
    pub fill_end: Option<Rgba8>,
    pub border: Option<Rgba8>,
    pub border_bps: u16,
    pub corner_radius_bps: u16,
    pub z_order: u16,
}

/// Text draw instruction aligned inside a basis-point bounding box.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneTextCall {
    pub id: String,
    pub role: TextRole,
    pub text: String,
    pub rect: RectBps,
    pub color: Rgba8,
    pub font_size_bps: u16,
    pub align: TextAlign,
    pub bold: bool,
    pub italic: bool,
    pub z_order: u16,
}

/// Icon placement instruction emitted for pips, crests, dots, and badges.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SceneIconCall {
    pub id: String,
    pub kind: IconKind,
    pub label: String,
    pub rect: RectBps,
    pub fill: Rgba8,
    pub secondary_fill: Option<Rgba8>,
    pub stroke: Option<Rgba8>,
    pub z_order: u16,
}

/// Complete platform-neutral scene graph for a rendered card at a single LOD.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardLayoutScene {
    pub lod: CardRenderLod,
    pub frame_key: String,
    pub aspect_width: u32,
    pub aspect_height: u32,
    pub rotation_deg: i16,
    pub palette: CardPalette,
    pub layers: Vec<SceneRectLayer>,
    pub texts: Vec<SceneTextCall>,
    pub icons: Vec<SceneIconCall>,
    pub digest_fnv1a: u64,
}

impl CardLayoutScene {
    /// Returns pairs of primary structural slots whose basis-point bounding boxes overlap.
    #[must_use]
    pub fn primary_slot_overlaps(&self) -> Vec<(String, String)> {
        let primaries: Vec<&SceneRectLayer> = self
            .layers
            .iter()
            .filter(|layer| layer.role.is_primary_slot())
            .collect();
        let mut overlaps = Vec::new();
        for (i, a) in primaries.iter().enumerate() {
            for b in primaries.iter().skip(i + 1) {
                if a.rect.intersects(b.rect) {
                    overlaps.push((a.id.clone(), b.id.clone()));
                }
            }
        }
        overlaps
    }

    /// Returns true if every layer, text box, and icon lies strictly inside `0..=10000`.
    #[must_use]
    pub fn all_rects_in_bounds(&self) -> bool {
        self.layers.iter().all(|l| l.rect.is_valid_within_bounds())
            && self.texts.iter().all(|t| t.rect.is_valid_within_bounds())
            && self.icons.iter().all(|i| i.rect.is_valid_within_bounds())
    }
}

/// Composes a deterministic [`CardLayoutScene`] for the requested card model and LOD.
#[must_use]
pub fn compose_card_layout(model: &CardRenderModel, lod: CardRenderLod) -> CardLayoutScene {
    let palette = resolve_palette(model);
    let (aspect_width, aspect_height) = lod.viewport_size();
    let rotation_deg = if lod == CardRenderLod::BattlefieldPermanent && model.tapped {
        90
    } else {
        0
    };

    let mut layers = Vec::with_capacity(24);
    let mut texts = Vec::with_capacity(16);
    let mut icons = Vec::with_capacity(12);

    match lod {
        CardRenderLod::FullInspect => {
            compose_full_inspect(model, &palette, &mut layers, &mut texts, &mut icons);
        }
        CardRenderLod::HandCard => {
            compose_hand_card(model, &palette, &mut layers, &mut texts, &mut icons);
        }
        CardRenderLod::BattlefieldPermanent => {
            compose_battlefield_permanent(model, &palette, &mut layers, &mut texts, &mut icons);
        }
        CardRenderLod::StackItem => {
            compose_stack_item(model, &palette, &mut layers, &mut texts, &mut icons);
        }
        CardRenderLod::DecklistStrip => {
            compose_decklist_strip(model, &palette, &mut layers, &mut texts, &mut icons);
        }
    }

    let frame_key = model.frame_style.key();
    let mut scene = CardLayoutScene {
        lod,
        frame_key,
        aspect_width,
        aspect_height,
        rotation_deg,
        palette,
        layers,
        texts,
        icons,
        digest_fnv1a: 0,
    };
    scene.digest_fnv1a = compute_scene_digest(&scene);
    scene
}

/// Computes a deterministic 64-bit FNV-1a digest over the full scene contents.
#[must_use]
pub fn compute_scene_digest(scene: &CardLayoutScene) -> u64 {
    let mut buf = String::with_capacity(1024);
    buf.push_str(scene.lod.key());
    buf.push('|');
    buf.push_str(&scene.frame_key);
    buf.push('|');
    buf.push_str(&format!(
        "{}x{}@{}|",
        scene.aspect_width, scene.aspect_height, scene.rotation_deg
    ));
    for l in &scene.layers {
        buf.push_str(&format!(
            "L:{}:{}:{},{},{},{}:{}:{}:{};",
            l.id,
            l.role.key(),
            l.rect.x,
            l.rect.y,
            l.rect.w,
            l.rect.h,
            l.fill.to_hex_rgba(),
            l.z_order,
            l.corner_radius_bps
        ));
    }
    for t in &scene.texts {
        buf.push_str(&format!(
            "T:{}:{}:{}:{},{},{},{}:{};",
            t.id,
            t.role.key(),
            t.text,
            t.rect.x,
            t.rect.y,
            t.rect.w,
            t.rect.h,
            t.color.to_hex_rgba()
        ));
    }
    for ic in &scene.icons {
        buf.push_str(&format!(
            "I:{}:{}:{}:{},{},{},{}:{};",
            ic.id,
            ic.kind.key(),
            ic.label,
            ic.rect.x,
            ic.rect.y,
            ic.rect.w,
            ic.rect.h,
            ic.fill.to_hex_rgba()
        ));
    }
    fnv1a_64(buf.as_bytes())
}

fn push_frame_shell(
    model: &CardRenderModel,
    palette: &CardPalette,
    layers: &mut Vec<SceneRectLayer>,
    radius_bps: u16,
) {
    if let Some(aura) = palette.aura_glow {
        layers.push(SceneRectLayer {
            id: "playable_aura".to_string(),
            role: LayerRole::PlayableAura,
            rect: RectBps::new(0, 0, 10_000, 10_000),
            fill: aura.with_alpha(96),
            fill_end: Some(aura.with_alpha(32)),
            border: Some(aura),
            border_bps: 120,
            corner_radius_bps: radius_bps + 80,
            z_order: 1,
        });
    }

    if model.token_cluster_count > 1 {
        layers.push(SceneRectLayer {
            id: "token_shadow_1".to_string(),
            role: LayerRole::TokenShadow,
            rect: RectBps::new(300, 120, 9_580, 9_620),
            fill: palette.outer_border.lerp_bps(Rgba8::rgb(64, 64, 78), 3_500),
            fill_end: None,
            border: Some(palette.pinline.with_alpha(180)),
            border_bps: 40,
            corner_radius_bps: radius_bps,
            z_order: 2,
        });
    }

    layers.push(SceneRectLayer {
        id: "outer_frame".to_string(),
        role: LayerRole::OuterFrame,
        rect: RectBps::new(140, 100, 9_720, 9_800),
        fill: palette.outer_border,
        fill_end: None,
        border: None,
        border_bps: 0,
        corner_radius_bps: radius_bps,
        z_order: 5,
    });

    layers.push(SceneRectLayer {
        id: "inner_body".to_string(),
        role: LayerRole::InnerBody,
        rect: RectBps::new(420, 320, 9_160, 9_360),
        fill: palette.frame_start,
        fill_end: Some(palette.frame_end),
        border: Some(palette.pinline),
        border_bps: 60,
        corner_radius_bps: radius_bps.saturating_sub(80),
        z_order: 10,
    });
}

struct PipLayout {
    min_x: u16,
    right_x: u16,
    top_y: u16,
    pip_w: u16,
    pip_h: u16,
    gap: u16,
    z_order: u16,
}

fn push_mana_pips(model: &CardRenderModel, spec: PipLayout, icons: &mut Vec<SceneIconCall>) {
    let pips = model.mana_pips();
    let mut cursor_x = spec.right_x;
    for (idx, pip) in pips.iter().rev().enumerate() {
        if cursor_x < spec.pip_w.saturating_add(spec.min_x) {
            break;
        }
        let x = cursor_x.saturating_sub(spec.pip_w);
        icons.push(SceneIconCall {
            id: format!("mana_pip_{idx}"),
            kind: IconKind::ManaPip,
            label: pip.symbol(),
            rect: RectBps::new(x, spec.top_y, spec.pip_w, spec.pip_h),
            fill: pip.primary_fill(),
            secondary_fill: pip.secondary_fill(),
            stroke: Some(Rgba8::rgb(26, 22, 26)),
            z_order: spec.z_order,
        });
        cursor_x = x.saturating_sub(spec.gap);
    }
}

fn compose_full_inspect(
    model: &CardRenderModel,
    palette: &CardPalette,
    layers: &mut Vec<SceneRectLayer>,
    texts: &mut Vec<SceneTextCall>,
    icons: &mut Vec<SceneIconCall>,
) {
    push_frame_shell(model, palette, layers, 320);

    let is_planeswalker = matches!(model.frame_style, CardFrameStyle::PlaneswalkerTall)
        || model.planeswalker.is_some();
    let is_saga = matches!(model.frame_style, CardFrameStyle::SagaVertical);

    // 1. Title Bar: y 480..1120
    let title_rect = RectBps::new(620, 480, 8_760, 640);
    layers.push(SceneRectLayer {
        id: "title_bar".to_string(),
        role: LayerRole::TitleBar,
        rect: title_rect,
        fill: palette.banner_bg,
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 45,
        corner_radius_bps: 140,
        z_order: 20,
    });

    let pip_count = model.mana_pips().len().min(6) as u16;
    let pip_space = pip_count.saturating_mul(620);
    let title_text_w = 8_240u16.saturating_sub(pip_space).max(2_400);
    texts.push(SceneTextCall {
        id: "title_text".to_string(),
        role: TextRole::Title,
        text: model.title.clone(),
        rect: RectBps::new(820, 560, title_text_w, 480),
        color: palette.text_primary,
        font_size_bps: 380,
        align: TextAlign::Left,
        bold: true,
        italic: false,
        z_order: 30,
    });
    push_mana_pips(
        model,
        PipLayout {
            min_x: 600,
            right_x: 9_220,
            top_y: 580,
            pip_w: 520,
            pip_h: 440,
            gap: 80,
            z_order: 32,
        },
        icons,
    );

    // 2. Art / Saga Vertical Frame: y 1220..5260 (or taller for Planeswalker/Saga)
    let (art_rect, type_y, oracle_y, oracle_h) = if is_saga {
        (
            RectBps::new(5_060, 1_220, 4_320, 4_740),
            6_060,
            6_740,
            2_240,
        )
    } else if is_planeswalker {
        (RectBps::new(620, 1_220, 8_760, 3_620), 4_940, 5_620, 3_360)
    } else {
        (RectBps::new(620, 1_220, 8_760, 4_040), 5_360, 6_040, 2_940)
    };

    layers.push(SceneRectLayer {
        id: "art_window".to_string(),
        role: LayerRole::ArtWindow,
        rect: art_rect,
        fill: palette.art_start,
        fill_end: Some(palette.art_end),
        border: Some(palette.pinline),
        border_bps: 55,
        corner_radius_bps: 80,
        z_order: 20,
    });

    if let Some(path) = model.hsr_path_accent {
        icons.push(SceneIconCall {
            id: "path_crest".to_string(),
            kind: IconKind::PathCrest,
            label: path.sigil().to_string(),
            rect: RectBps::new(art_rect.x + art_rect.w - 920, art_rect.y + 180, 740, 620),
            fill: path.accent_color(),
            secondary_fill: Some(Rgba8::rgb(20, 22, 34)),
            stroke: Some(Rgba8::rgb(248, 240, 210)),
            z_order: 35,
        });
    }

    if let CardFrameStyle::DoubleFaced {
        front_face,
        is_back,
    } = &model.frame_style
    {
        let (tag, trim, glyph_fill) = if *is_back {
            ("[B]", Rgba8::rgb(148, 186, 236), Rgba8::rgb(196, 224, 255))
        } else {
            ("[F]", Rgba8::rgb(242, 198, 78), Rgba8::rgb(255, 220, 98))
        };
        let pill_w = if *is_back { 4_400u16 } else { 2_200u16 };
        layers.push(SceneRectLayer {
            id: "dfc_tag".to_string(),
            role: LayerRole::DfcTag,
            rect: RectBps::new(art_rect.x + 120, art_rect.y + 120, pill_w, 500),
            fill: Rgba8::rgba(16, 18, 28, 236),
            fill_end: None,
            border: Some(trim),
            border_bps: 45,
            corner_radius_bps: 140,
            z_order: 34,
        });
        icons.push(SceneIconCall {
            id: "dfc_face_badge".to_string(),
            kind: IconKind::DfcFaceBadge,
            label: tag.to_string(),
            rect: RectBps::new(art_rect.x + 180, art_rect.y + 170, 1_180, 400),
            fill: glyph_fill,
            secondary_fill: Some(Rgba8::rgb(16, 18, 28)),
            stroke: Some(trim),
            z_order: 36,
        });
        let badge_label = if *is_back {
            format!("BACK / {front_face}")
        } else {
            "DFC".to_string()
        };
        texts.push(SceneTextCall {
            id: "dfc_indicator".to_string(),
            role: TextRole::DfcIndicator,
            text: badge_label,
            rect: RectBps::new(
                art_rect.x + 1_440,
                art_rect.y + 180,
                pill_w.saturating_sub(1_420),
                380,
            ),
            color: Rgba8::rgb(244, 238, 220),
            font_size_bps: 200,
            align: TextAlign::Left,
            bold: true,
            italic: false,
            z_order: 36,
        });
    }

    if is_saga {
        layers.push(SceneRectLayer {
            id: "saga_track".to_string(),
            role: LayerRole::SagaTrack,
            rect: RectBps::new(620, 1_220, 4_280, 4_740),
            fill: palette.oracle_bg,
            fill_end: None,
            border: Some(palette.pinline),
            border_bps: 45,
            corner_radius_bps: 80,
            z_order: 22,
        });
        let count = model.saga_chapters.len().clamp(1, 4);
        let row_h = (4_460u16 / count as u16).saturating_sub(80);
        for (idx, chapter) in model.saga_chapters.iter().take(4).enumerate() {
            let y = 1_360 + idx as u16 * (row_h + 80);
            layers.push(SceneRectLayer {
                id: format!("saga_row_{idx}"),
                role: LayerRole::SagaRow,
                rect: RectBps::new(760, y, 4_000, row_h),
                fill: if chapter.active {
                    palette.pinline.with_alpha(140)
                } else {
                    palette.banner_bg
                },
                fill_end: None,
                border: Some(palette.pinline),
                border_bps: 30,
                corner_radius_bps: 80,
                z_order: 24,
            });
            texts.push(SceneTextCall {
                id: format!("saga_num_{idx}"),
                role: TextRole::SagaNumeral,
                text: chapter.numeral.clone(),
                rect: RectBps::new(860, y + 100, 620, 420),
                color: palette.text_primary,
                font_size_bps: 280,
                align: TextAlign::Center,
                bold: true,
                italic: false,
                z_order: 32,
            });
            texts.push(SceneTextCall {
                id: format!("saga_text_{idx}"),
                role: TextRole::SagaText,
                text: chapter.text.clone(),
                rect: RectBps::new(1_540, y + 80, 3_120, row_h.saturating_sub(140)),
                color: palette.text_primary,
                font_size_bps: 210,
                align: TextAlign::Left,
                bold: false,
                italic: false,
                z_order: 32,
            });
        }
    }

    // 3. Typeline Bar + Rarity Set Icon
    layers.push(SceneRectLayer {
        id: "typeline_bar".to_string(),
        role: LayerRole::TypelineBar,
        rect: RectBps::new(620, type_y, 8_760, 580),
        fill: palette.banner_bg,
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 45,
        corner_radius_bps: 120,
        z_order: 20,
    });
    texts.push(SceneTextCall {
        id: "typeline_text".to_string(),
        role: TextRole::Typeline,
        text: model.typeline.clone(),
        rect: RectBps::new(820, type_y + 90, 7_420, 400),
        color: palette.text_primary,
        font_size_bps: 290,
        align: TextAlign::Left,
        bold: true,
        italic: false,
        z_order: 30,
    });
    icons.push(SceneIconCall {
        id: "rarity_set_icon".to_string(),
        kind: IconKind::RaritySet,
        label: model.rarity.code().to_string(),
        rect: RectBps::new(8_620, type_y + 100, 560, 380),
        fill: model.rarity.color(),
        secondary_fill: None,
        stroke: Some(Rgba8::rgb(245, 240, 224)),
        z_order: 32,
    });

    // 4. Oracle Box
    layers.push(SceneRectLayer {
        id: "oracle_box".to_string(),
        role: LayerRole::OracleBox,
        rect: RectBps::new(620, oracle_y, 8_760, oracle_h),
        fill: palette.oracle_bg,
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 45,
        corner_radius_bps: 60,
        z_order: 20,
    });

    if let Some(pw) = &model.planeswalker {
        let count = pw.abilities.len().clamp(1, 4);
        let row_h = (oracle_h.saturating_sub(240) / count as u16).saturating_sub(60);
        for (idx, row) in pw.abilities.iter().take(4).enumerate() {
            let y = oracle_y + 120 + idx as u16 * (row_h + 60);
            layers.push(SceneRectLayer {
                id: format!("loyalty_row_{idx}"),
                role: LayerRole::LoyaltyRow,
                rect: RectBps::new(780, y, 8_440, row_h),
                fill: if idx % 2 == 0 {
                    palette.banner_bg
                } else {
                    palette.oracle_bg
                },
                fill_end: None,
                border: Some(palette.pinline.with_alpha(150)),
                border_bps: 25,
                corner_radius_bps: 80,
                z_order: 24,
            });
            texts.push(SceneTextCall {
                id: format!("loyalty_cost_{idx}"),
                role: TextRole::LoyaltyCost,
                text: row.cost_label(),
                rect: RectBps::new(880, y + 120, 1_120, 420),
                color: Rgba8::rgb(248, 244, 232),
                font_size_bps: 260,
                align: TextAlign::Center,
                bold: true,
                italic: false,
                z_order: 33,
            });
            texts.push(SceneTextCall {
                id: format!("loyalty_text_{idx}"),
                role: TextRole::LoyaltyText,
                text: row.text.clone(),
                rect: RectBps::new(2_160, y + 80, 6_880, row_h.saturating_sub(140)),
                color: palette.text_primary,
                font_size_bps: 220,
                align: TextAlign::Left,
                bold: false,
                italic: false,
                z_order: 32,
            });
        }
    } else if let Some(flavor) = &model.flavor_text {
        let oracle_text_h = ((u32::from(oracle_h) * 62) / 100) as u16;
        texts.push(SceneTextCall {
            id: "oracle_text".to_string(),
            role: TextRole::Oracle,
            text: model.oracle_text.clone(),
            rect: RectBps::new(840, oracle_y + 140, 8_320, oracle_text_h),
            color: palette.text_primary,
            font_size_bps: 250,
            align: TextAlign::Left,
            bold: false,
            italic: false,
            z_order: 30,
        });
        let divider_y = oracle_y + oracle_text_h + 180;
        layers.push(SceneRectLayer {
            id: "flavor_divider".to_string(),
            role: LayerRole::FlavorDivider,
            rect: RectBps::new(1_240, divider_y, 7_520, 32),
            fill: palette.pinline,
            fill_end: None,
            border: None,
            border_bps: 0,
            corner_radius_bps: 16,
            z_order: 26,
        });
        let flavor_y = divider_y + 90;
        let flavor_h = (oracle_y + oracle_h)
            .saturating_sub(flavor_y + 120)
            .max(260);
        texts.push(SceneTextCall {
            id: "flavor_text".to_string(),
            role: TextRole::Flavor,
            text: flavor.clone(),
            rect: RectBps::new(840, flavor_y, 8_320, flavor_h),
            color: palette.text_muted,
            font_size_bps: 225,
            align: TextAlign::Left,
            bold: false,
            italic: true,
            z_order: 30,
        });
    } else {
        texts.push(SceneTextCall {
            id: "oracle_text".to_string(),
            role: TextRole::Oracle,
            text: model.oracle_text.clone(),
            rect: RectBps::new(840, oracle_y + 160, 8_320, oracle_h.saturating_sub(320)),
            color: palette.text_primary,
            font_size_bps: 260,
            align: TextAlign::Left,
            bold: false,
            italic: false,
            z_order: 30,
        });
    }

    // 5. Collector Footer Bar
    layers.push(SceneRectLayer {
        id: "footer_bar".to_string(),
        role: LayerRole::FooterBar,
        rect: RectBps::new(620, 9_080, 8_760, 460),
        fill: palette.outer_border.with_alpha(230),
        fill_end: None,
        border: None,
        border_bps: 0,
        corner_radius_bps: 80,
        z_order: 20,
    });
    let collector_str = format!(
        "{} #{} \u{00b7} {} \u{00b7} {}",
        model.set_code,
        model.collector_number,
        model.rarity.code(),
        model.color_identity_code()
    );
    texts.push(SceneTextCall {
        id: "collector_text".to_string(),
        role: TextRole::Collector,
        text: collector_str,
        rect: RectBps::new(780, 9_160, 6_200, 300),
        color: Rgba8::rgb(220, 214, 200),
        font_size_bps: 200,
        align: TextAlign::Left,
        bold: false,
        italic: false,
        z_order: 30,
    });

    // P/T or Loyalty Shield overlapping bottom-right corner cleanly above footer
    if let Some(pt) = model.power_toughness {
        layers.push(SceneRectLayer {
            id: "pt_shield".to_string(),
            role: LayerRole::PtShield,
            rect: RectBps::new(7_420, 8_680, 2_120, 840),
            fill: palette.outer_border,
            fill_end: Some(palette.frame_end),
            border: Some(palette.pinline),
            border_bps: 65,
            corner_radius_bps: 200,
            z_order: 40,
        });
        texts.push(SceneTextCall {
            id: "pt_text".to_string(),
            role: TextRole::PowerToughness,
            text: pt.label(),
            rect: RectBps::new(7_520, 8_820, 1_920, 560),
            color: pt.toughness_tint().color(),
            font_size_bps: 420,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 42,
        });
    } else if let Some(pw) = &model.planeswalker {
        layers.push(SceneRectLayer {
            id: "loyalty_shield".to_string(),
            role: LayerRole::LoyaltyShield,
            rect: RectBps::new(7_640, 8_640, 1_820, 880),
            fill: Rgba8::rgb(34, 26, 48),
            fill_end: None,
            border: Some(palette.pinline),
            border_bps: 70,
            corner_radius_bps: 280,
            z_order: 40,
        });
        texts.push(SceneTextCall {
            id: "loyalty_value".to_string(),
            role: TextRole::LoyaltyValue,
            text: pw.loyalty.to_string(),
            rect: RectBps::new(7_740, 8_800, 1_620, 560),
            color: Rgba8::rgb(248, 242, 224),
            font_size_bps: 440,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 42,
        });
    }

    if model.foil_sheen {
        layers.push(SceneRectLayer {
            id: "foil_sheen".to_string(),
            role: LayerRole::FoilSheen,
            rect: RectBps::new(420, 320, 9_160, 9_360),
            fill: Rgba8::rgba(255, 255, 255, 0),
            fill_end: Some(Rgba8::rgba(232, 220, 255, 72)),
            border: None,
            border_bps: 0,
            corner_radius_bps: 240,
            z_order: 60,
        });
    }
}

fn compose_hand_card(
    model: &CardRenderModel,
    palette: &CardPalette,
    layers: &mut Vec<SceneRectLayer>,
    texts: &mut Vec<SceneTextCall>,
    icons: &mut Vec<SceneIconCall>,
) {
    push_frame_shell(model, palette, layers, 340);

    // Title Bar: y 500..1360
    layers.push(SceneRectLayer {
        id: "title_bar".to_string(),
        role: LayerRole::TitleBar,
        rect: RectBps::new(620, 500, 8_760, 860),
        fill: palette.banner_bg,
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 50,
        corner_radius_bps: 160,
        z_order: 20,
    });
    let pip_count = model.mana_pips().len().min(5) as u16;
    let title_w = 8_240u16.saturating_sub(pip_count * 720).max(2_400);
    texts.push(SceneTextCall {
        id: "title_text".to_string(),
        role: TextRole::Title,
        text: model.title.clone(),
        rect: RectBps::new(820, 620, title_w, 600),
        color: palette.text_primary,
        font_size_bps: 450,
        align: TextAlign::Left,
        bold: true,
        italic: false,
        z_order: 30,
    });
    push_mana_pips(
        model,
        PipLayout {
            min_x: 600,
            right_x: 9_220,
            top_y: 650,
            pip_w: 620,
            pip_h: 540,
            gap: 80,
            z_order: 32,
        },
        icons,
    );

    // Art Window: y 1480..6820
    layers.push(SceneRectLayer {
        id: "art_window".to_string(),
        role: LayerRole::ArtWindow,
        rect: RectBps::new(620, 1_480, 8_760, 5_340),
        fill: palette.art_start,
        fill_end: Some(palette.art_end),
        border: Some(palette.pinline),
        border_bps: 60,
        corner_radius_bps: 120,
        z_order: 20,
    });

    if let Some(path) = model.hsr_path_accent {
        icons.push(SceneIconCall {
            id: "path_crest".to_string(),
            kind: IconKind::PathCrest,
            label: path.sigil().to_string(),
            rect: RectBps::new(8_240, 1_680, 920, 760),
            fill: path.accent_color(),
            secondary_fill: Some(Rgba8::rgb(20, 22, 34)),
            stroke: Some(Rgba8::rgb(248, 240, 210)),
            z_order: 34,
        });
    }

    if let CardFrameStyle::DoubleFaced { is_back, .. } = &model.frame_style {
        let (tag, trim, glyph_fill) = if *is_back {
            ("[B]", Rgba8::rgb(148, 186, 236), Rgba8::rgb(196, 224, 255))
        } else {
            ("[F]", Rgba8::rgb(242, 198, 78), Rgba8::rgb(255, 220, 98))
        };
        layers.push(SceneRectLayer {
            id: "dfc_tag".to_string(),
            role: LayerRole::DfcTag,
            rect: RectBps::new(780, 1_680, 1_560, 620),
            fill: Rgba8::rgba(16, 18, 28, 236),
            fill_end: None,
            border: Some(trim),
            border_bps: 50,
            corner_radius_bps: 160,
            z_order: 33,
        });
        icons.push(SceneIconCall {
            id: "dfc_face_badge".to_string(),
            kind: IconKind::DfcFaceBadge,
            label: tag.to_string(),
            rect: RectBps::new(860, 1_750, 1_400, 480),
            fill: glyph_fill,
            secondary_fill: Some(Rgba8::rgb(16, 18, 28)),
            stroke: Some(trim),
            z_order: 35,
        });
    }

    // Compact Keyword Badges Strip: y 6980..9220
    layers.push(SceneRectLayer {
        id: "oracle_box".to_string(),
        role: LayerRole::OracleBox,
        rect: RectBps::new(620, 6_980, 8_760, 2_240),
        fill: palette.oracle_bg,
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 45,
        corner_radius_bps: 120,
        z_order: 20,
    });

    if model.keywords.is_empty() {
        texts.push(SceneTextCall {
            id: "oracle_summary".to_string(),
            role: TextRole::Oracle,
            text: model.oracle_text.clone(),
            rect: RectBps::new(840, 7_220, 8_320, 1_760),
            color: palette.text_primary,
            font_size_bps: 310,
            align: TextAlign::Left,
            bold: false,
            italic: false,
            z_order: 30,
        });
    } else {
        let mut cursor_y = 7_160u16;
        for (idx, kw) in model.keywords.iter().take(3).enumerate() {
            layers.push(SceneRectLayer {
                id: format!("keyword_badge_{idx}"),
                role: LayerRole::KeywordBadge,
                rect: RectBps::new(860, cursor_y, 5_800, 560),
                fill: palette.outer_border.with_alpha(210),
                fill_end: None,
                border: Some(palette.pinline),
                border_bps: 35,
                corner_radius_bps: 140,
                z_order: 28,
            });
            texts.push(SceneTextCall {
                id: format!("keyword_text_{idx}"),
                role: TextRole::Keyword,
                text: kw.clone(),
                rect: RectBps::new(1_040, cursor_y + 90, 5_440, 380),
                color: Rgba8::rgb(245, 240, 224),
                font_size_bps: 290,
                align: TextAlign::Left,
                bold: true,
                italic: false,
                z_order: 32,
            });
            cursor_y = cursor_y.saturating_add(640);
        }
    }

    if let Some(pt) = model.power_toughness {
        layers.push(SceneRectLayer {
            id: "pt_shield".to_string(),
            role: LayerRole::PtShield,
            rect: RectBps::new(7_020, 8_360, 2_540, 1_120),
            fill: palette.outer_border,
            fill_end: Some(palette.frame_end),
            border: Some(palette.pinline),
            border_bps: 70,
            corner_radius_bps: 220,
            z_order: 40,
        });
        texts.push(SceneTextCall {
            id: "pt_text".to_string(),
            role: TextRole::PowerToughness,
            text: pt.label(),
            rect: RectBps::new(7_120, 8_560, 2_340, 720),
            color: pt.toughness_tint().color(),
            font_size_bps: 520,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 42,
        });
    } else if let Some(pw) = &model.planeswalker {
        layers.push(SceneRectLayer {
            id: "loyalty_shield".to_string(),
            role: LayerRole::LoyaltyShield,
            rect: RectBps::new(7_240, 8_320, 2_240, 1_160),
            fill: Rgba8::rgb(34, 26, 48),
            fill_end: None,
            border: Some(palette.pinline),
            border_bps: 70,
            corner_radius_bps: 300,
            z_order: 40,
        });
        texts.push(SceneTextCall {
            id: "loyalty_value".to_string(),
            role: TextRole::LoyaltyValue,
            text: pw.loyalty.to_string(),
            rect: RectBps::new(7_360, 8_540, 2_000, 720),
            color: Rgba8::rgb(248, 242, 224),
            font_size_bps: 520,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 42,
        });
    }

    if model.foil_sheen {
        layers.push(SceneRectLayer {
            id: "foil_sheen".to_string(),
            role: LayerRole::FoilSheen,
            rect: RectBps::new(420, 320, 9_160, 9_360),
            fill: Rgba8::rgba(255, 255, 255, 0),
            fill_end: Some(Rgba8::rgba(232, 220, 255, 76)),
            border: None,
            border_bps: 0,
            corner_radius_bps: 260,
            z_order: 60,
        });
    }
}

fn compose_battlefield_permanent(
    model: &CardRenderModel,
    palette: &CardPalette,
    layers: &mut Vec<SceneRectLayer>,
    texts: &mut Vec<SceneTextCall>,
    icons: &mut Vec<SceneIconCall>,
) {
    push_frame_shell(model, palette, layers, 420);

    // Cropped Arena-style art tile: y 520..7300
    layers.push(SceneRectLayer {
        id: "art_window".to_string(),
        role: LayerRole::ArtWindow,
        rect: RectBps::new(620, 520, 8_760, 6_780),
        fill: palette.art_start,
        fill_end: Some(palette.art_end),
        border: Some(palette.pinline),
        border_bps: 70,
        corner_radius_bps: 260,
        z_order: 20,
    });

    if model.summoning_sick {
        layers.push(SceneRectLayer {
            id: "summoning_sick_mist".to_string(),
            role: LayerRole::SummoningSickMist,
            rect: RectBps::new(620, 520, 8_760, 6_780),
            fill: Rgba8::rgba(196, 224, 248, 128),
            fill_end: Some(Rgba8::rgba(116, 152, 212, 86)),
            border: None,
            border_bps: 0,
            corner_radius_bps: 260,
            z_order: 26,
        });
    }

    if model.tapped {
        icons.push(SceneIconCall {
            id: "tapped_indicator".to_string(),
            kind: IconKind::TappedIndicator,
            label: "T".to_string(),
            rect: RectBps::new(780, 680, 1_120, 960),
            fill: Rgba8::rgba(20, 22, 30, 220),
            secondary_fill: None,
            stroke: Some(Rgba8::rgb(248, 214, 112)),
            z_order: 38,
        });
    }

    if let CardFrameStyle::DoubleFaced { is_back, .. } = &model.frame_style {
        let (tag, trim, glyph_fill) = if *is_back {
            ("[B]", Rgba8::rgb(148, 186, 236), Rgba8::rgb(196, 224, 255))
        } else {
            ("[F]", Rgba8::rgb(242, 198, 78), Rgba8::rgb(255, 220, 98))
        };
        let badge_x = if model.attachment_stack_count > 0 {
            2_900u16
        } else {
            780u16
        };
        layers.push(SceneRectLayer {
            id: "dfc_tag".to_string(),
            role: LayerRole::DfcTag,
            rect: RectBps::new(badge_x, 5_980, 1_860, 960),
            fill: Rgba8::rgba(16, 18, 28, 238),
            fill_end: None,
            border: Some(trim),
            border_bps: 55,
            corner_radius_bps: 220,
            z_order: 41,
        });
        icons.push(SceneIconCall {
            id: "dfc_face_badge".to_string(),
            kind: IconKind::DfcFaceBadge,
            label: tag.to_string(),
            rect: RectBps::new(badge_x + 100, 6_100, 1_660, 720),
            fill: glyph_fill,
            secondary_fill: Some(Rgba8::rgb(16, 18, 28)),
            stroke: Some(trim),
            z_order: 43,
        });
    }

    if model.token_cluster_count > 1 {
        layers.push(SceneRectLayer {
            id: "token_monolith_badge".to_string(),
            role: LayerRole::TokenMonolithBadge,
            rect: RectBps::new(7_180, 680, 2_040, 1_040),
            fill: Rgba8::rgb(28, 24, 38),
            fill_end: None,
            border: Some(Rgba8::rgb(246, 206, 86)),
            border_bps: 65,
            corner_radius_bps: 260,
            z_order: 42,
        });
        texts.push(SceneTextCall {
            id: "token_count_text".to_string(),
            role: TextRole::TokenCount,
            text: format!("x{}", model.token_cluster_count),
            rect: RectBps::new(7_280, 840, 1_840, 720),
            color: Rgba8::rgb(252, 224, 128),
            font_size_bps: 520,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 44,
        });
    }

    if model.attachment_stack_count > 0 {
        layers.push(SceneRectLayer {
            id: "attachment_badge".to_string(),
            role: LayerRole::AttachmentBadge,
            rect: RectBps::new(780, 5_980, 1_960, 1_040),
            fill: Rgba8::rgb(42, 48, 68),
            fill_end: None,
            border: Some(Rgba8::rgb(172, 208, 248)),
            border_bps: 60,
            corner_radius_bps: 240,
            z_order: 42,
        });
        texts.push(SceneTextCall {
            id: "attachment_text".to_string(),
            role: TextRole::AttachmentCount,
            text: format!("+{}", model.attachment_stack_count),
            rect: RectBps::new(880, 6_140, 1_760, 720),
            color: Rgba8::rgb(228, 240, 255),
            font_size_bps: 460,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 44,
        });
    }

    // Counter pills along right flank inside art window
    let mut counter_y = 2_000u16;
    for (idx, counter) in model.counters.iter().take(4).enumerate() {
        layers.push(SceneRectLayer {
            id: format!("counter_pill_{idx}"),
            role: LayerRole::CounterPill,
            rect: RectBps::new(5_480, counter_y, 3_680, 960),
            fill: counter.kind.badge_color(),
            fill_end: None,
            border: Some(Rgba8::rgb(248, 248, 252)),
            border_bps: 45,
            corner_radius_bps: 360,
            z_order: 39,
        });
        texts.push(SceneTextCall {
            id: format!("counter_text_{idx}"),
            role: TextRole::Counter,
            text: counter.display_text(),
            rect: RectBps::new(5_660, counter_y + 180, 3_320, 600),
            color: Rgba8::rgb(252, 252, 255),
            font_size_bps: 360,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 41,
        });
        counter_y = counter_y.saturating_add(1_120);
    }

    // Bottom title + keyword icon strip: y 7440..9440
    layers.push(SceneRectLayer {
        id: "title_bar".to_string(),
        role: LayerRole::TitleBar,
        rect: RectBps::new(620, 7_440, 8_760, 2_000),
        fill: palette.outer_border.with_alpha(232),
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 55,
        corner_radius_bps: 180,
        z_order: 22,
    });
    texts.push(SceneTextCall {
        id: "title_text".to_string(),
        role: TextRole::Title,
        text: model.title.clone(),
        rect: RectBps::new(820, 7_660, 5_600, 680),
        color: Rgba8::rgb(246, 242, 230),
        font_size_bps: 440,
        align: TextAlign::Left,
        bold: true,
        italic: false,
        z_order: 30,
    });

    // Keyword glyph strip
    let mut kw_x = 840u16;
    for (idx, kw) in model.keywords.iter().take(4).enumerate() {
        let initial = kw
            .chars()
            .next()
            .unwrap_or('*')
            .to_ascii_uppercase()
            .to_string();
        icons.push(SceneIconCall {
            id: format!("keyword_glyph_{idx}"),
            kind: IconKind::KeywordGlyph,
            label: initial,
            rect: RectBps::new(kw_x, 8_460, 1_040, 800),
            fill: Rgba8::rgb(46, 54, 72),
            secondary_fill: None,
            stroke: Some(palette.pinline),
            z_order: 32,
        });
        kw_x = kw_x.saturating_add(1_160);
    }

    if let Some(pt) = model.power_toughness {
        layers.push(SceneRectLayer {
            id: "pt_shield".to_string(),
            role: LayerRole::PtShield,
            rect: RectBps::new(6_520, 7_720, 2_720, 1_520),
            fill: Rgba8::rgb(18, 20, 28),
            fill_end: Some(palette.frame_end),
            border: Some(pt.toughness_tint().color()),
            border_bps: 80,
            corner_radius_bps: 260,
            z_order: 40,
        });
        texts.push(SceneTextCall {
            id: "pt_text".to_string(),
            role: TextRole::PowerToughness,
            text: pt.label(),
            rect: RectBps::new(6_640, 8_020, 2_480, 920),
            color: pt.toughness_tint().color(),
            font_size_bps: 640,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 44,
        });
    } else if let Some(pw) = &model.planeswalker {
        layers.push(SceneRectLayer {
            id: "loyalty_shield".to_string(),
            role: LayerRole::LoyaltyShield,
            rect: RectBps::new(6_720, 7_720, 2_480, 1_520),
            fill: Rgba8::rgb(34, 26, 48),
            fill_end: None,
            border: Some(palette.pinline),
            border_bps: 80,
            corner_radius_bps: 340,
            z_order: 40,
        });
        texts.push(SceneTextCall {
            id: "loyalty_value".to_string(),
            role: TextRole::LoyaltyValue,
            text: pw.loyalty.to_string(),
            rect: RectBps::new(6_840, 8_020, 2_240, 920),
            color: Rgba8::rgb(248, 242, 224),
            font_size_bps: 640,
            align: TextAlign::Center,
            bold: true,
            italic: false,
            z_order: 44,
        });
    }

    if model.foil_sheen {
        layers.push(SceneRectLayer {
            id: "foil_sheen".to_string(),
            role: LayerRole::FoilSheen,
            rect: RectBps::new(420, 320, 9_160, 9_360),
            fill: Rgba8::rgba(255, 255, 255, 0),
            fill_end: Some(Rgba8::rgba(232, 220, 255, 68)),
            border: None,
            border_bps: 0,
            corner_radius_bps: 340,
            z_order: 60,
        });
    }
}

fn compose_stack_item(
    model: &CardRenderModel,
    palette: &CardPalette,
    layers: &mut Vec<SceneRectLayer>,
    texts: &mut Vec<SceneTextCall>,
    icons: &mut Vec<SceneIconCall>,
) {
    let seat_color = model
        .seat_color
        .unwrap_or(palette.aura_glow.unwrap_or(palette.pinline));

    layers.push(SceneRectLayer {
        id: "outer_frame".to_string(),
        role: LayerRole::OuterFrame,
        rect: RectBps::new(80, 300, 9_840, 9_400),
        fill: palette.outer_border,
        fill_end: Some(palette.frame_end),
        border: Some(seat_color),
        border_bps: 140,
        corner_radius_bps: 680,
        z_order: 5,
    });

    layers.push(SceneRectLayer {
        id: "seat_stripe".to_string(),
        role: LayerRole::SeatStripe,
        rect: RectBps::new(140, 620, 260, 8_760),
        fill: seat_color,
        fill_end: None,
        border: None,
        border_bps: 0,
        corner_radius_bps: 160,
        z_order: 15,
    });

    // Art Thumbnail: x 520..2200
    layers.push(SceneRectLayer {
        id: "art_window".to_string(),
        role: LayerRole::ArtWindow,
        rect: RectBps::new(520, 1_100, 1_680, 7_800),
        fill: palette.art_start,
        fill_end: Some(palette.art_end),
        border: Some(palette.pinline),
        border_bps: 60,
        corner_radius_bps: 360,
        z_order: 20,
    });

    // Title Banner: x 2360..7620
    layers.push(SceneRectLayer {
        id: "title_bar".to_string(),
        role: LayerRole::TitleBar,
        rect: RectBps::new(2_360, 1_100, 5_260, 7_800),
        fill: palette.banner_bg,
        fill_end: None,
        border: Some(palette.pinline),
        border_bps: 40,
        corner_radius_bps: 320,
        z_order: 20,
    });
    texts.push(SceneTextCall {
        id: "title_text".to_string(),
        role: TextRole::Title,
        text: model.title.clone(),
        rect: RectBps::new(2_560, 1_800, 4_860, 3_600),
        color: palette.text_primary,
        font_size_bps: 1_900,
        align: TextAlign::Left,
        bold: true,
        italic: false,
        z_order: 30,
    });
    texts.push(SceneTextCall {
        id: "typeline_text".to_string(),
        role: TextRole::Typeline,
        text: model.typeline.clone(),
        rect: RectBps::new(2_560, 5_560, 4_860, 2_600),
        color: palette.text_muted,
        font_size_bps: 1_250,
        align: TextAlign::Left,
        bold: false,
        italic: false,
        z_order: 30,
    });

    // Target Tag Box: x 7780..9720
    layers.push(SceneRectLayer {
        id: "footer_bar".to_string(),
        role: LayerRole::FooterBar,
        rect: RectBps::new(7_780, 1_100, 1_940, 7_800),
        fill: Rgba8::rgb(28, 32, 48),
        fill_end: None,
        border: Some(seat_color),
        border_bps: 50,
        corner_radius_bps: 360,
        z_order: 20,
    });
    let target_label = model.target_tag.as_deref().unwrap_or("No Target");
    texts.push(SceneTextCall {
        id: "target_tag".to_string(),
        role: TextRole::TargetTag,
        text: target_label.to_string(),
        rect: RectBps::new(7_880, 3_200, 1_740, 3_400),
        color: Rgba8::rgb(244, 240, 228),
        font_size_bps: 1_250,
        align: TextAlign::Center,
        bold: true,
        italic: false,
        z_order: 32,
    });

    push_mana_pips(
        model,
        PipLayout {
            min_x: 600,
            right_x: 7_460,
            top_y: 5_400,
            pip_w: 380,
            pip_h: 2_400,
            gap: 50,
            z_order: 34,
        },
        icons,
    );
}

fn compose_decklist_strip(
    model: &CardRenderModel,
    palette: &CardPalette,
    layers: &mut Vec<SceneRectLayer>,
    texts: &mut Vec<SceneTextCall>,
    icons: &mut Vec<SceneIconCall>,
) {
    layers.push(SceneRectLayer {
        id: "outer_frame".to_string(),
        role: LayerRole::OuterFrame,
        rect: RectBps::new(60, 400, 9_880, 9_200),
        fill: palette.outer_border,
        fill_end: Some(palette.frame_end),
        border: Some(palette.pinline),
        border_bps: 90,
        corner_radius_bps: 900,
        z_order: 5,
    });

    // Copy count pill: x 240..1080
    layers.push(SceneRectLayer {
        id: "copy_count_pill".to_string(),
        role: LayerRole::CopyCountPill,
        rect: RectBps::new(240, 1_200, 840, 7_600),
        fill: palette.pinline,
        fill_end: None,
        border: None,
        border_bps: 0,
        corner_radius_bps: 700,
        z_order: 20,
    });
    texts.push(SceneTextCall {
        id: "copy_count_text".to_string(),
        role: TextRole::CopyCount,
        text: model.copy_count.to_string(),
        rect: RectBps::new(280, 2_100, 760, 5_800),
        color: Rgba8::rgb(20, 20, 26),
        font_size_bps: 3_400,
        align: TextAlign::Center,
        bold: true,
        italic: false,
        z_order: 30,
    });

    // Cropped art banner: x 1220..3040
    layers.push(SceneRectLayer {
        id: "art_window".to_string(),
        role: LayerRole::ArtWindow,
        rect: RectBps::new(1_220, 1_200, 1_820, 7_600),
        fill: palette.art_start,
        fill_end: Some(palette.art_end),
        border: Some(palette.pinline.with_alpha(180)),
        border_bps: 40,
        corner_radius_bps: 420,
        z_order: 20,
    });

    // Name bar: x 3180..7260
    layers.push(SceneRectLayer {
        id: "title_bar".to_string(),
        role: LayerRole::TitleBar,
        rect: RectBps::new(3_180, 1_200, 4_080, 7_600),
        fill: palette.banner_bg.with_alpha(236),
        fill_end: None,
        border: None,
        border_bps: 0,
        corner_radius_bps: 420,
        z_order: 20,
    });
    texts.push(SceneTextCall {
        id: "title_text".to_string(),
        role: TextRole::Title,
        text: model.title.clone(),
        rect: RectBps::new(3_340, 2_300, 3_760, 5_400),
        color: palette.text_primary,
        font_size_bps: 2_650,
        align: TextAlign::Left,
        bold: true,
        italic: false,
        z_order: 30,
    });

    // Right-aligned mana pips bar: x 7400..9260
    push_mana_pips(
        model,
        PipLayout {
            min_x: 7_400,
            right_x: 9_220,
            top_y: 2_600,
            pip_w: 360,
            pip_h: 4_800,
            gap: 45,
            z_order: 32,
        },
        icons,
    );

    // Legality dot: x 9360..9720
    icons.push(SceneIconCall {
        id: "legality_dot".to_string(),
        kind: IconKind::LegalityDot,
        label: model.legality.label().to_string(),
        rect: RectBps::new(9_360, 3_100, 340, 3_800),
        fill: model.legality.dot_color(),
        secondary_fill: None,
        stroke: Some(Rgba8::rgb(248, 248, 250)),
        z_order: 35,
    });
}
