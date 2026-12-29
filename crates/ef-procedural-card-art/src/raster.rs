//! Deterministic pure-Rust RGBA8 card face and foil metallic/roughness rasterizer.
//!
//! Renders crisp `160x224` card textures with zero external image dependencies,
//! reusing [`crate::model::art_spec_for_card`] for all 21 HSR/MTG subject motifs,
//! 6 planetary backdrops, palettes, and FNV-1a seeding.

use serde::{Deserialize, Serialize};

use crate::fnv1a_64;
use crate::model::{ArtSubjectKind, CardArtSpec, PlanetaryBackdrop, Rgb8, art_spec_for_card};

/// Card layout motif controlling procedural artwork overlays and corner badges.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardLayoutMotif {
    /// Standard creature, spell, enchantment, or land frame layout.
    Standard,
    /// Artifact card featuring brass clockwork and astrolabe rings.
    Artifact,
    /// Planeswalker card featuring a loyalty crest prism and astral halo.
    Planeswalker,
    /// Saga card featuring tiered vertical chapter scroll bands.
    Saga,
    /// Front face of a double-faced transforming card (`[F]` + sun glyph).
    DoubleFacedFront,
    /// Back face of a double-faced transforming card (`[B]` + crescent moon glyph).
    DoubleFacedBack,
}

impl CardLayoutMotif {
    /// Complete ordered list of all 6 supported layout motifs.
    pub const ALL: [Self; 6] = [
        Self::Standard,
        Self::Artifact,
        Self::Planeswalker,
        Self::Saga,
        Self::DoubleFacedFront,
        Self::DoubleFacedBack,
    ];

    /// Stable machine key for diagnostics and serialization.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Artifact => "artifact",
            Self::Planeswalker => "planeswalker",
            Self::Saga => "saga",
            Self::DoubleFacedFront => "dfc_front",
            Self::DoubleFacedBack => "dfc_back",
        }
    }

    /// Pure-ASCII corner badge tag emitted for DFC faces (`[F]` / `[B]`), or `None`.
    #[must_use]
    pub const fn badge_tag(self) -> Option<&'static str> {
        match self {
            Self::DoubleFacedFront => Some("[F]"),
            Self::DoubleFacedBack => Some("[B]"),
            _ => None,
        }
    }

    /// Returns `true` when this motif represents either face of a DFC.
    #[must_use]
    pub const fn is_dfc(self) -> bool {
        matches!(self, Self::DoubleFacedFront | Self::DoubleFacedBack)
    }

    /// Returns `true` when this motif represents a DFC back face.
    #[must_use]
    pub const fn is_back_face(self) -> bool {
        matches!(self, Self::DoubleFacedBack)
    }
}

/// Ordered list of the 8 core Honkai: Star Rail Paths with signature geometric emblems.
pub const EIGHT_HSR_PATHS: [ArtSubjectKind; 8] = [
    ArtSubjectKind::Preservation,
    ArtSubjectKind::Hunt,
    ArtSubjectKind::Erudition,
    ArtSubjectKind::Harmony,
    ArtSubjectKind::Nihility,
    ArtSubjectKind::Abundance,
    ArtSubjectKind::Destruction,
    ArtSubjectKind::Remembrance,
];

/// Signature 4-tone palette for an HSR Path geometric emblem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HsrPathEmblemPalette {
    /// Primary Path hue matching `ef-card-renderer-core`'s `HsrPathAccent::accent_color`.
    pub primary: Rgb8,
    /// Secondary rim or accent hue.
    pub secondary: Rgb8,
    /// High-luminance core highlight hue.
    pub core: Rgb8,
    /// Deep backing shadow hue for crisp silhouette contrast.
    pub dark: Rgb8,
}

/// Returns the canonical signature palette for each of the 8 core HSR Paths.
#[must_use]
pub const fn hsr_path_emblem_palette(path: ArtSubjectKind) -> Option<HsrPathEmblemPalette> {
    match path {
        ArtSubjectKind::Preservation => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(228, 178, 92),
            secondary: Rgb8::new(255, 224, 134),
            core: Rgb8::new(255, 248, 220),
            dark: Rgb8::new(42, 28, 12),
        }),
        ArtSubjectKind::Hunt => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(64, 210, 224),
            secondary: Rgb8::new(152, 246, 255),
            core: Rgb8::new(236, 255, 255),
            dark: Rgb8::new(10, 34, 48),
        }),
        ArtSubjectKind::Erudition => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(96, 168, 252),
            secondary: Rgb8::new(250, 212, 108),
            core: Rgb8::new(244, 250, 255),
            dark: Rgb8::new(18, 26, 52),
        }),
        ArtSubjectKind::Harmony => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(244, 198, 86),
            secondary: Rgb8::new(232, 152, 246),
            core: Rgb8::new(255, 248, 224),
            dark: Rgb8::new(38, 18, 56),
        }),
        ArtSubjectKind::Nihility => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(172, 108, 240),
            secondary: Rgb8::new(236, 138, 206),
            core: Rgb8::new(240, 224, 255),
            dark: Rgb8::new(12, 8, 22),
        }),
        ArtSubjectKind::Abundance => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(88, 214, 146),
            secondary: Rgb8::new(242, 224, 136),
            core: Rgb8::new(232, 255, 240),
            dark: Rgb8::new(12, 38, 30),
        }),
        ArtSubjectKind::Destruction => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(232, 92, 68),
            secondary: Rgb8::new(255, 198, 96),
            core: Rgb8::new(255, 236, 198),
            dark: Rgb8::new(34, 10, 12),
        }),
        ArtSubjectKind::Remembrance => Some(HsrPathEmblemPalette {
            primary: Rgb8::new(164, 224, 255),
            secondary: Rgb8::new(186, 166, 255),
            core: Rgb8::new(246, 252, 255),
            dark: Rgb8::new(18, 30, 56),
        }),
        _ => None,
    }
}

/// Infers the best-matching [`CardLayoutMotif`] purely from existing [`CardFaceRasterInput`] fields.
#[must_use]
pub fn infer_layout_motif(input: &CardFaceRasterInput) -> CardLayoutMotif {
    let type_l = input.typeline.to_ascii_lowercase();
    let name_l = input.name.to_ascii_lowercase();

    if type_l.contains("planeswalker") {
        CardLayoutMotif::Planeswalker
    } else if type_l.contains("saga") {
        CardLayoutMotif::Saga
    } else if type_l.contains("dfc back")
        || type_l.contains("transform back")
        || name_l.contains("[b]")
        || name_l.contains("(back)")
    {
        CardLayoutMotif::DoubleFacedBack
    } else if type_l.contains("dfc")
        || type_l.contains("double-faced")
        || type_l.contains("transform")
        || name_l.contains("[f]")
        || name_l.contains("(front)")
        || name_l.contains("//")
    {
        CardLayoutMotif::DoubleFacedFront
    } else if type_l.contains("artifact") {
        CardLayoutMotif::Artifact
    } else {
        CardLayoutMotif::Standard
    }
}

fn parse_hsr_path_subject(path_name: &str) -> Option<ArtSubjectKind> {
    let lower = path_name.to_ascii_lowercase();
    if lower.contains("preservation") {
        Some(ArtSubjectKind::Preservation)
    } else if lower.contains("hunt") {
        Some(ArtSubjectKind::Hunt)
    } else if lower.contains("erudition") {
        Some(ArtSubjectKind::Erudition)
    } else if lower.contains("harmony") {
        Some(ArtSubjectKind::Harmony)
    } else if lower.contains("nihility") {
        Some(ArtSubjectKind::Nihility)
    } else if lower.contains("abundance") {
        Some(ArtSubjectKind::Abundance)
    } else if lower.contains("destruction") {
        Some(ArtSubjectKind::Destruction)
    } else if lower.contains("remembrance") {
        Some(ArtSubjectKind::Remembrance)
    } else if lower.contains("elation") {
        Some(ArtSubjectKind::Elation)
    } else {
        None
    }
}

/// Default rasterized card face width in pixels (matches MTG 63:88 aspect ratio).
pub const CARD_FACE_WIDTH: u32 = 160;
/// Default rasterized card face height in pixels (matches MTG 63:88 aspect ratio).
pub const CARD_FACE_HEIGHT: u32 = 224;

/// Metadata controlling procedural RGBA8 card face and foil map rasterization.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CardFaceRasterInput {
    /// Card display name (rendered in the title bar and hashed for art/seed).
    pub name: String,
    /// Typeline string (e.g. `"Legendary Creature - Guard"` or `"Basic Land - Island"`).
    pub typeline: String,
    /// MTG color identity letters (e.g. `"W"`, `"WU"`, `"WUBRG"`, `"C"`).
    pub color_identity: String,
    /// Mana cost string using brace or compact tokens (e.g. `"{2}{W}{U}"`, `"1G"`).
    pub mana_cost: String,
    /// Optional Honkai: Star Rail Path name driving emblem motif selection.
    pub hsr_path: Option<String>,
    /// Optional creature `(power, toughness)` rendered inside the bottom-right shield badge.
    pub power_toughness: Option<(i32, i32)>,
    /// Explicit foil finish flag.
    pub is_foil: bool,
    /// Whether this card is a Commander (forces gold bezel + foil metallic map).
    pub is_commander: bool,
    /// Whether this card is Legendary (adds crown bevel + foil metallic map).
    pub is_legendary: bool,
}

impl CardFaceRasterInput {
    /// Creates a minimal non-foil card face input with empty mana cost and no P/T badge.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        typeline: impl Into<String>,
        color_identity: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            typeline: typeline.into(),
            color_identity: color_identity.into(),
            mana_cost: String::new(),
            hsr_path: None,
            power_toughness: None,
            is_foil: false,
            is_commander: false,
            is_legendary: false,
        }
    }

    /// Returns `true` when this card should receive a glossy/metallic foil surface map.
    #[must_use]
    pub const fn is_foil_surface(&self) -> bool {
        self.is_foil || self.is_commander || self.is_legendary
    }

    /// Returns `true` when the typeline identifies a Land card.
    #[must_use]
    pub fn is_land(&self) -> bool {
        self.typeline.to_ascii_lowercase().contains("land")
    }

    /// Returns a deterministic 64-bit FNV-1a key covering all visual raster inputs.
    #[must_use]
    pub fn cache_digest(&self) -> u64 {
        let mut buf = Vec::with_capacity(128);
        buf.extend_from_slice(self.name.as_bytes());
        buf.push(b'|');
        buf.extend_from_slice(self.typeline.as_bytes());
        buf.push(b'|');
        buf.extend_from_slice(self.color_identity.as_bytes());
        buf.push(b'|');
        buf.extend_from_slice(self.mana_cost.as_bytes());
        buf.push(b'|');
        if let Some(p) = &self.hsr_path {
            buf.extend_from_slice(p.as_bytes());
        }
        buf.push(b'|');
        if let Some((pw, tg)) = self.power_toughness {
            buf.extend_from_slice(&pw.to_le_bytes());
            buf.extend_from_slice(&tg.to_le_bytes());
        } else {
            buf.push(0xff);
        }
        let flags = u8::from(self.is_foil)
            | (u8::from(self.is_commander) << 1)
            | (u8::from(self.is_legendary) << 2);
        buf.push(flags);
        fnv1a_64(&buf)
    }
}

/// Pure-Rust contiguous RGBA8 pixel buffer ready for GPU/Bevy `Image` upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rgba8Buffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Rgba8Buffer {
    /// Allocates a `width x height` RGBA8 buffer filled with `fill`.
    #[must_use]
    pub fn new(width: u32, height: u32, fill: [u8; 4]) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        let mut pixels = Vec::with_capacity(count.saturating_mul(4));
        for _ in 0..count {
            pixels.extend_from_slice(&fill);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    /// Reads the RGBA pixel at `(x, y)`, returning transparent black if out of bounds.
    #[must_use]
    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let Some(idx) = (y as usize)
            .checked_mul(self.width as usize)
            .and_then(|row| row.checked_add(x as usize))
            .and_then(|px| px.checked_mul(4))
        else {
            return [0, 0, 0, 0];
        };
        let Some(end) = idx.checked_add(4) else {
            return [0, 0, 0, 0];
        };
        let Some(chunk) = self.pixels.get(idx..end) else {
            return [0, 0, 0, 0];
        };
        [chunk[0], chunk[1], chunk[2], chunk[3]]
    }

    /// Writes an opaque or translucent RGBA pixel at `(x, y)` if in bounds.
    pub fn set_pixel(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let Some(idx) = (y as usize)
            .checked_mul(self.width as usize)
            .and_then(|row| row.checked_add(x as usize))
            .and_then(|px| px.checked_mul(4))
        else {
            return;
        };
        let Some(end) = idx.checked_add(4) else {
            return;
        };
        if let Some(chunk) = self.pixels.get_mut(idx..end) {
            chunk.copy_from_slice(&rgba);
        }
    }

    /// Alpha-blends `rgb` onto `(x, y)` using `alpha` in `0..=255`.
    pub fn blend_pixel(&mut self, x: i32, y: i32, rgb: Rgb8, alpha: u8) {
        if x < 0 || y < 0 || alpha == 0 {
            return;
        }
        let (ux, uy) = (x as u32, y as u32);
        if ux >= self.width || uy >= self.height {
            return;
        }
        let idx = ((uy as usize) * (self.width as usize) + (ux as usize)) * 4;
        if alpha == 255 {
            self.pixels[idx] = rgb.r;
            self.pixels[idx + 1] = rgb.g;
            self.pixels[idx + 2] = rgb.b;
            self.pixels[idx + 3] = 255;
            return;
        }
        let a = u32::from(alpha);
        let inv = 255 - a;
        self.pixels[idx] = ((u32::from(rgb.r) * a + u32::from(self.pixels[idx]) * inv) / 255) as u8;
        self.pixels[idx + 1] =
            ((u32::from(rgb.g) * a + u32::from(self.pixels[idx + 1]) * inv) / 255) as u8;
        self.pixels[idx + 2] =
            ((u32::from(rgb.b) * a + u32::from(self.pixels[idx + 2]) * inv) / 255) as u8;
        self.pixels[idx + 3] = 255;
    }

    /// Computes a deterministic 64-bit FNV-1a digest over all RGBA bytes.
    #[must_use]
    pub fn digest_fnv1a(&self) -> u64 {
        fnv1a_64(&self.pixels)
    }

    /// Computes mean `(R, G, B)` color over the given inclusive-exclusive rectangle.
    #[must_use]
    pub fn mean_rgb_region(&self, x0: u32, y0: u32, x1: u32, y1: u32) -> (f32, f32, f32) {
        let ex = x1.min(self.width);
        let ey = y1.min(self.height);
        let mut sr = 0u64;
        let mut sg = 0u64;
        let mut sb = 0u64;
        let mut count = 0u64;
        for y in y0.min(ey)..ey {
            for x in x0.min(ex)..ex {
                let px = self.get_pixel(x, y);
                sr += u64::from(px[0]);
                sg += u64::from(px[1]);
                sb += u64::from(px[2]);
                count += 1;
            }
        }
        if count == 0 {
            return (0.0, 0.0, 0.0);
        }
        (
            sr as f32 / count as f32,
            sg as f32 / count as f32,
            sb as f32 / count as f32,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_rounded_rect(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        radius: i32,
        rgb: Rgb8,
        alpha: u8,
    ) {
        let r = radius.max(0);
        let r2 = (r * r) as f32;
        for y in y0..y1 {
            for x in x0..x1 {
                let cx = if x < x0 + r {
                    x0 + r
                } else if x >= x1 - r {
                    x1 - r - 1
                } else {
                    x
                };
                let cy = if y < y0 + r {
                    y0 + r
                } else if y >= y1 - r {
                    y1 - r - 1
                } else {
                    y
                };
                let dx = (x - cx) as f32;
                let dy = (y - cy) as f32;
                if dx * dx + dy * dy <= r2 + 0.5 {
                    self.blend_pixel(x, y, rgb, alpha);
                }
            }
        }
    }

    fn fill_rect_gradient_v(
        &mut self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        top: Rgb8,
        bottom: Rgb8,
    ) {
        let h = (y1 - y0).max(1) as u16;
        for y in y0..y1 {
            let t = (y - y0).max(0) as u16;
            let c = top.mix(bottom, t, h);
            for x in x0..x1 {
                self.blend_pixel(x, y, c, 255);
            }
        }
    }

    fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, rgb: Rgb8, alpha: u8) {
        let x0 = (cx - radius - 1.0).floor() as i32;
        let x1 = (cx + radius + 1.0).ceil() as i32;
        let y0 = (cy - radius - 1.0).floor() as i32;
        let y1 = (cy + radius + 1.0).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist <= radius {
                    let edge = ((radius - dist) * 1.4).clamp(0.0, 1.0);
                    let a = ((f32::from(alpha)) * edge).round() as u8;
                    self.blend_pixel(x, y, rgb, a);
                }
            }
        }
    }

    fn stroke_ring(&mut self, cx: f32, cy: f32, radius: f32, thickness: f32, rgb: Rgb8, alpha: u8) {
        let half = thickness * 0.5;
        let outer = radius + half + 1.0;
        let x0 = (cx - outer).floor() as i32;
        let x1 = (cx + outer).ceil() as i32;
        let y0 = (cy - outer).floor() as i32;
        let y1 = (cy + outer).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d = ((dx * dx + dy * dy).sqrt() - radius).abs();
                if d <= half + 0.5 {
                    let cov = ((half + 0.5 - d) * 1.25).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, rgb, (f32::from(alpha) * cov).round() as u8);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, rgb: Rgb8, alpha: u8) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len_sq = dx * dx + dy * dy;
        let pad = width * 0.5 + 1.5;
        let bx0 = x0.min(x1) - pad;
        let bx1 = x0.max(x1) + pad;
        let by0 = y0.min(y1) - pad;
        let by1 = y0.max(y1) + pad;
        for y in (by0.floor() as i32)..=(by1.ceil() as i32) {
            for x in (bx0.floor() as i32)..=(bx1.ceil() as i32) {
                let t = if len_sq <= f32::EPSILON {
                    0.0
                } else {
                    (((x as f32 - x0) * dx + (y as f32 - y0) * dy) / len_sq).clamp(0.0, 1.0)
                };
                let px = x0 + dx * t;
                let py = y0 + dy * t;
                let d = ((x as f32 - px).powi(2) + (y as f32 - py).powi(2)).sqrt();
                let half = width * 0.5;
                if d <= half + 0.5 {
                    let cov = ((half + 0.5 - d) * 1.4).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, rgb, (f32::from(alpha) * cov).round() as u8);
                }
            }
        }
    }

    fn fill_diamond(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, rgb: Rgb8, alpha: u8) {
        let x0 = (cx - rx - 1.0).floor() as i32;
        let x1 = (cx + rx + 1.0).ceil() as i32;
        let y0 = (cy - ry - 1.0).floor() as i32;
        let y1 = (cy + ry + 1.0).ceil() as i32;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d =
                    ((x as f32 - cx).abs() / rx.max(0.5)) + ((y as f32 - cy).abs() / ry.max(0.5));
                if d <= 1.0 {
                    let cov = ((1.0 - d) * 10.0).clamp(0.0, 1.0);
                    self.blend_pixel(x, y, rgb, (f32::from(alpha) * cov).round() as u8);
                }
            }
        }
    }

    fn fill_polygon_fan(&mut self, cx: f32, cy: f32, pts: &[(f32, f32)], rgb: Rgb8, alpha: u8) {
        if pts.len() < 3 {
            return;
        }
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            self.fill_triangle((cx, cy), a, b, rgb, alpha);
        }
    }

    fn fill_triangle(&mut self, a: (f32, f32), b: (f32, f32), c: (f32, f32), rgb: Rgb8, alpha: u8) {
        let min_x = a.0.min(b.0).min(c.0).floor() as i32;
        let max_x = a.0.max(b.0).max(c.0).ceil() as i32;
        let min_y = a.1.min(b.1).min(c.1).floor() as i32;
        let max_y = a.1.max(b.1).max(c.1).ceil() as i32;
        let denom = (b.1 - c.1) * (a.0 - c.0) + (c.0 - b.0) * (a.1 - c.1);
        if denom.abs() < 1e-4 {
            return;
        }
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let px = x as f32;
                let py = y as f32;
                let w1 = ((b.1 - c.1) * (px - c.0) + (c.0 - b.0) * (py - c.1)) / denom;
                let w2 = ((c.1 - a.1) * (px - c.0) + (a.0 - c.0) * (py - c.1)) / denom;
                let w3 = 1.0 - w1 - w2;
                if w1 >= -0.02 && w2 >= -0.02 && w3 >= -0.02 {
                    self.blend_pixel(x, y, rgb, alpha);
                }
            }
        }
    }

    fn draw_text_3x5(&mut self, text: &str, x: i32, y: i32, max_x: i32, rgb: Rgb8, alpha: u8) {
        let mut cursor = x;
        for ch in text.chars() {
            if cursor + 3 > max_x {
                break;
            }
            let glyph = glyph_3x5(ch.to_ascii_uppercase());
            for (row_idx, row_bits) in glyph.iter().enumerate() {
                for col_idx in 0..3 {
                    if (row_bits >> (2 - col_idx)) & 1 == 1 {
                        self.blend_pixel(cursor + col_idx, y + row_idx as i32, rgb, alpha);
                    }
                }
            }
            cursor += 4;
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct FrameColors {
    outer_border: Rgb8,
    frame_primary: Rgb8,
    frame_secondary: Rgb8,
    frame_accent: Rgb8,
    banner_fill: Rgb8,
    banner_ink: Rgb8,
    rules_fill: Rgb8,
    rules_ink: Rgb8,
    is_multicolor: bool,
    is_land: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManaPipKind {
    White,
    Blue,
    Black,
    Red,
    Green,
    Colorless,
    Generic(u8),
    Variable,
}

impl ManaPipKind {
    fn colors(self) -> (Rgb8, Rgb8, Rgb8) {
        match self {
            Self::White => (
                Rgb8::new(250, 244, 214),
                Rgb8::new(212, 188, 130),
                Rgb8::new(82, 66, 36),
            ),
            Self::Blue => (
                Rgb8::new(82, 178, 246),
                Rgb8::new(24, 92, 178),
                Rgb8::new(230, 248, 255),
            ),
            Self::Black => (
                Rgb8::new(118, 92, 138),
                Rgb8::new(38, 28, 48),
                Rgb8::new(236, 224, 248),
            ),
            Self::Red => (
                Rgb8::new(244, 108, 72),
                Rgb8::new(168, 42, 28),
                Rgb8::new(255, 236, 218),
            ),
            Self::Green => (
                Rgb8::new(76, 198, 114),
                Rgb8::new(24, 108, 56),
                Rgb8::new(228, 255, 232),
            ),
            Self::Colorless | Self::Generic(_) | Self::Variable => (
                Rgb8::new(196, 200, 208),
                Rgb8::new(116, 122, 134),
                Rgb8::new(28, 32, 40),
            ),
        }
    }
}

fn color_letters(color_identity: &str) -> Vec<char> {
    let mut out = Vec::new();
    for ch in color_identity.chars() {
        let up = ch.to_ascii_uppercase();
        if matches!(up, 'W' | 'U' | 'B' | 'R' | 'G') && !out.contains(&up) {
            out.push(up);
        }
    }
    out
}

fn single_mtg_frame_pair(ch: char) -> (Rgb8, Rgb8) {
    match ch {
        'W' => (Rgb8::new(238, 226, 190), Rgb8::new(192, 172, 122)),
        'U' => (Rgb8::new(42, 124, 202), Rgb8::new(20, 68, 136)),
        'B' => (Rgb8::new(72, 56, 86), Rgb8::new(34, 26, 44)),
        'R' => (Rgb8::new(206, 78, 48), Rgb8::new(138, 38, 24)),
        'G' => (Rgb8::new(46, 142, 84), Rgb8::new(22, 86, 48)),
        _ => (Rgb8::new(152, 160, 172), Rgb8::new(98, 106, 118)),
    }
}

fn resolve_frame_colors(input: &CardFaceRasterInput) -> FrameColors {
    let colors = color_letters(&input.color_identity);
    let is_land = input.is_land();
    let is_gold_edge = input.is_commander || input.is_legendary;
    let outer_border = if is_gold_edge {
        Rgb8::new(48, 38, 20)
    } else {
        Rgb8::new(14, 16, 22)
    };

    if is_land {
        let accent = match colors.as_slice() {
            [c] => single_mtg_frame_pair(*c).0,
            [_, ..] => Rgb8::new(228, 188, 92),
            [] => Rgb8::new(164, 152, 128),
        };
        return FrameColors {
            outer_border,
            frame_primary: Rgb8::new(142, 126, 102).mix(accent, 1, 3),
            frame_secondary: Rgb8::new(82, 74, 62).mix(accent, 1, 5),
            frame_accent: accent,
            banner_fill: Rgb8::new(226, 218, 198),
            banner_ink: Rgb8::new(26, 22, 18),
            rules_fill: Rgb8::new(232, 224, 206),
            rules_ink: Rgb8::new(56, 48, 38),
            is_multicolor: colors.len() >= 2,
            is_land: true,
        };
    }

    match colors.as_slice() {
        [] => FrameColors {
            outer_border,
            frame_primary: Rgb8::new(166, 174, 186),
            frame_secondary: Rgb8::new(102, 112, 126),
            frame_accent: Rgb8::new(214, 222, 232),
            banner_fill: Rgb8::new(224, 228, 234),
            banner_ink: Rgb8::new(22, 26, 34),
            rules_fill: Rgb8::new(228, 232, 238),
            rules_ink: Rgb8::new(52, 58, 68),
            is_multicolor: false,
            is_land: false,
        },
        [single] => {
            let (primary, secondary) = single_mtg_frame_pair(*single);
            let light_tint = Rgb8::new(242, 238, 228).mix(primary, 1, 5);
            let accent = if is_gold_edge {
                Rgb8::new(242, 198, 92)
            } else {
                primary.mix(Rgb8::new(255, 250, 236), 1, 3)
            };
            FrameColors {
                outer_border,
                frame_primary: primary,
                frame_secondary: secondary,
                frame_accent: accent,
                banner_fill: light_tint,
                banner_ink: Rgb8::new(20, 20, 24),
                rules_fill: Rgb8::new(244, 240, 232).mix(primary, 1, 10),
                rules_ink: Rgb8::new(48, 44, 42),
                is_multicolor: false,
                is_land: false,
            }
        }
        [first, second, ..] => {
            let (p1, _) = single_mtg_frame_pair(*first);
            let (p2, _) = single_mtg_frame_pair(*second);
            FrameColors {
                outer_border,
                frame_primary: Rgb8::new(224, 184, 88).mix(p1, 1, 4),
                frame_secondary: Rgb8::new(158, 122, 48).mix(p2, 1, 4),
                frame_accent: Rgb8::new(252, 222, 126),
                banner_fill: Rgb8::new(248, 234, 192),
                banner_ink: Rgb8::new(34, 24, 12),
                rules_fill: Rgb8::new(244, 236, 212),
                rules_ink: Rgb8::new(58, 44, 24),
                is_multicolor: true,
                is_land: false,
            }
        }
    }
}

fn parse_mana_pips(input: &CardFaceRasterInput) -> Vec<ManaPipKind> {
    let mut pips = Vec::new();
    let src = input.mana_cost.trim();
    if !src.is_empty() {
        let mut chars = src.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '{' {
                let mut tok = String::new();
                let mut closed = false;
                for inner in chars.by_ref() {
                    if inner == '{' {
                        tok.clear();
                        continue;
                    }
                    if inner == '}' {
                        closed = true;
                        break;
                    }
                    if tok.len() < 16 {
                        tok.push(inner.to_ascii_uppercase());
                    }
                }
                if closed && let Some(p) = mana_token_to_pip(&tok) {
                    pips.push(p);
                }
            } else if ch.is_ascii_digit() {
                pips.push(ManaPipKind::Generic((ch as u8) - b'0'));
            } else if let Some(p) = mana_token_to_pip(&ch.to_ascii_uppercase().to_string()) {
                pips.push(p);
            }
        }
    }

    if pips.is_empty() && !input.is_land() {
        for ch in color_letters(&input.color_identity) {
            if let Some(p) = mana_token_to_pip(&ch.to_string()) {
                pips.push(p);
            }
        }
        if pips.is_empty() {
            pips.push(ManaPipKind::Colorless);
        }
    }
    pips.truncate(5);
    pips
}

fn single_mana_symbol_to_pip(tok: &str) -> Option<ManaPipKind> {
    match tok {
        "W" => Some(ManaPipKind::White),
        "U" => Some(ManaPipKind::Blue),
        "B" => Some(ManaPipKind::Black),
        "R" => Some(ManaPipKind::Red),
        "G" => Some(ManaPipKind::Green),
        "C" => Some(ManaPipKind::Colorless),
        "X" => Some(ManaPipKind::Variable),
        _ => None,
    }
}

fn mana_token_to_pip(tok: &str) -> Option<ManaPipKind> {
    let trimmed = tok.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(pip) = single_mana_symbol_to_pip(trimmed) {
        return Some(pip);
    }
    if let Ok(n) = trimmed.parse::<u8>() {
        return Some(ManaPipKind::Generic(n));
    }
    // Support hybrid, Phyrexian, and twobrid slash symbols without recursion.
    if let Some((lhs, rhs)) = trimmed.split_once('/') {
        let lhs = lhs.trim();
        let rhs = rhs.trim();
        if let Some(pip) = single_mana_symbol_to_pip(lhs) {
            return Some(pip);
        }
        if let Some(pip) = single_mana_symbol_to_pip(rhs) {
            return Some(pip);
        }
        if let Ok(n) = lhs.parse::<u8>() {
            return Some(ManaPipKind::Generic(n));
        }
    }
    None
}

/// Renders a deterministic `160x224` RGBA8 card face image inferring its [`CardLayoutMotif`]
/// from `input.name` and `input.typeline`, containing:
/// - WUBRG / multicolor / land / colorless frame border and gradient
/// - High-contrast title bar banner and mana cost pip bar
/// - Layered planetary backdrop + geometric HSR/MTG art emblem and layout motif
/// - Typeline bar with rarity/path gem and optional DFC `[F]`/`[B]` sun/moon badge
/// - Optional HSR Path emblem medallion in the bottom-left of the art window
/// - Subtle faux rules text lines and optional creature P/T or Planeswalker loyalty shield badge
#[must_use]
pub fn render_card_face_rgba8(input: &CardFaceRasterInput) -> Rgba8Buffer {
    render_card_face_with_layout_rgba8(input, infer_layout_motif(input))
}

/// Renders a deterministic `160x224` RGBA8 card face image with an explicit [`CardLayoutMotif`].
#[must_use]
pub fn render_card_face_with_layout_rgba8(
    input: &CardFaceRasterInput,
    layout: CardLayoutMotif,
) -> Rgba8Buffer {
    let spec = art_spec_for_card(
        &input.name,
        &input.typeline,
        &input.color_identity,
        input.hsr_path.as_deref(),
    );
    let mut frame = resolve_frame_colors(input);
    if layout == CardLayoutMotif::DoubleFacedBack {
        frame.outer_border = Rgb8::new(14, 18, 30);
        frame.frame_primary = frame.frame_primary.mix(Rgb8::new(42, 54, 86), 1, 2);
        frame.frame_secondary = frame.frame_secondary.mix(Rgb8::new(20, 26, 44), 1, 2);
        frame.frame_accent = Rgb8::new(164, 198, 240);
    } else if layout == CardLayoutMotif::Artifact && !frame.is_land {
        frame.frame_primary = frame.frame_primary.mix(Rgb8::new(196, 168, 112), 1, 3);
        frame.frame_accent = Rgb8::new(236, 196, 108);
    }
    let w = CARD_FACE_WIDTH;
    let h = CARD_FACE_HEIGHT;
    let mut buf = Rgba8Buffer::new(
        w,
        h,
        [
            frame.outer_border.r,
            frame.outer_border.g,
            frame.outer_border.b,
            255,
        ],
    );

    // 1. Subtle outer metallic rim bevel for commanders/legendaries.
    if input.is_commander || input.is_legendary {
        buf.fill_rounded_rect(
            2,
            2,
            (w - 2) as i32,
            (h - 2) as i32,
            7,
            Rgb8::new(218, 178, 86),
            255,
        );
        buf.fill_rounded_rect(
            4,
            4,
            (w - 4) as i32,
            (h - 4) as i32,
            6,
            frame.outer_border,
            255,
        );
    }

    // 2. Main card frame gradient (multicolor uses subtle horizontal dual-color sweep).
    let colors = color_letters(&input.color_identity);
    for y in 6..(h - 6) {
        let vy = (y - 6) as u16;
        let vh = (h - 12) as u16;
        for x in 6..(w - 6) {
            let mut c = frame.frame_primary.mix(frame.frame_secondary, vy, vh);
            if frame.is_multicolor && colors.len() >= 2 {
                let (c1, _) = single_mtg_frame_pair(colors[0]);
                let (c2, _) = single_mtg_frame_pair(colors[1]);
                let blend = c1.mix(c2, (x - 6) as u16, (w - 12) as u16);
                c = c.mix(blend, 2, 5);
            }
            // Fine procedural bevel/grain texture so frame never feels flat.
            let grain = ((((x as i32) * 13 + (y as i32) * 7) ^ (spec.seed as i32)) & 7) - 3;
            buf.set_pixel(
                x,
                y,
                [
                    c.shift(grain as i16, grain as i16, grain as i16).r,
                    c.shift(grain as i16, grain as i16, grain as i16).g,
                    c.shift(grain as i16, grain as i16, grain as i16).b,
                    255,
                ],
            );
        }
    }

    // Corner accent highlights.
    buf.fill_rounded_rect(
        7,
        7,
        (w - 7) as i32,
        (h - 7) as i32,
        4,
        frame.frame_accent,
        28,
    );

    // 3. Title bar banner + mana cost pip bar.
    let pips = parse_mana_pips(input);
    buf.fill_rounded_rect(9, 9, (w - 9) as i32, 28, 4, frame.outer_border, 220);
    buf.fill_rounded_rect(10, 10, (w - 10) as i32, 26, 3, frame.banner_fill, 255);
    buf.fill_rounded_rect(10, 23, (w - 10) as i32, 26, 1, frame.frame_secondary, 55);

    let pip_radius = 5.2_f32;
    let pip_spacing = 12.0_f32;
    let mut pip_right = (w - 16) as f32;
    for pip in pips.iter().rev() {
        let (hi, lo, ink) = pip.colors();
        let py = 18.0_f32;
        buf.fill_circle(
            pip_right,
            py + 0.8,
            pip_radius + 0.9,
            Rgb8::new(16, 16, 20),
            210,
        );
        buf.fill_circle(pip_right, py, pip_radius, lo, 255);
        buf.fill_circle(pip_right - 1.0, py - 1.1, pip_radius * 0.72, hi, 240);
        buf.fill_circle(
            pip_right - 1.8,
            py - 2.0,
            1.3,
            Rgb8::new(255, 255, 255),
            185,
        );
        match *pip {
            ManaPipKind::Generic(n) => {
                let s = n.to_string();
                let tx = (pip_right - (s.len() as f32 * 2.0)).round() as i32;
                buf.draw_text_3x5(&s, tx, 16, tx + 8, ink, 255);
            }
            ManaPipKind::Variable => {
                buf.draw_text_3x5(
                    "X",
                    (pip_right - 1.5).round() as i32,
                    16,
                    (w - 10) as i32,
                    ink,
                    255,
                );
            }
            _ => {
                buf.fill_circle(pip_right + 0.4, py + 0.6, 1.5, ink, 175);
            }
        }
        pip_right -= pip_spacing;
    }
    let title_max_x = (pip_right + 3.0).floor().max(32.0) as i32;
    buf.draw_text_3x5(&input.name, 14, 15, title_max_x, frame.banner_ink, 245);

    // 4. Art box frame + layered sky/backdrop/emblem illustration.
    let (ax0, ay0, ax1, ay1) = (11_i32, 30_i32, (w - 11) as i32, 124_i32);
    buf.fill_rounded_rect(
        ax0 - 1,
        ay0 - 1,
        ax1 + 1,
        ay1 + 1,
        2,
        frame.outer_border,
        255,
    );
    buf.fill_rect_gradient_v(
        ax0,
        ay0,
        ax1,
        ay1,
        spec.palette.sky_top,
        spec.palette.sky_bottom,
    );
    paint_art_backdrop_and_emblem(&mut buf, &spec, layout, ax0, ay0, ax1, ay1);

    // Optional HSR Path emblem medallion in bottom-left corner of the art window.
    if let Some(path_name) = input.hsr_path.as_deref()
        && let Some(path_kind) = parse_hsr_path_subject(path_name)
    {
        bake_path_emblem_badge_rgba8(&mut buf, path_kind);
    }

    // DFC transform indicator badge ([F]+sun or [B]+crescent moon) in top-right corner of art window.
    if layout.is_dfc() {
        bake_dfc_badge_rgba8(&mut buf, layout.is_back_face());
    }

    // Inner art box top bevel highlight.
    for x in ax0..ax1 {
        buf.blend_pixel(x, ay0, frame.frame_accent, 110);
    }

    // 5. Type bar banner + rarity/path gem dot.
    buf.fill_rounded_rect(9, 126, (w - 9) as i32, 144, 4, frame.outer_border, 220);
    buf.fill_rounded_rect(10, 127, (w - 10) as i32, 142, 3, frame.banner_fill, 255);
    let gem_color = if input.is_commander {
        Rgb8::new(248, 198, 62)
    } else if input.is_legendary {
        Rgb8::new(238, 142, 54)
    } else if input.is_land() {
        Rgb8::new(72, 192, 134)
    } else {
        spec.palette.accent
    };
    buf.fill_circle((w - 18) as f32, 134.5, 4.2, frame.outer_border, 230);
    buf.fill_circle((w - 18) as f32, 134.5, 3.1, gem_color, 255);
    buf.fill_circle((w - 19) as f32, 133.5, 1.1, Rgb8::new(255, 255, 255), 190);
    buf.draw_text_3x5(
        &input.typeline,
        14,
        132,
        (w - 25) as i32,
        frame.banner_ink,
        235,
    );

    // 6. Rules text box + watermark + crisp faux rules lines.
    let (rx0, ry0, rx1, ry1) = (11_i32, 146_i32, (w - 11) as i32, 207_i32);
    buf.fill_rounded_rect(
        rx0 - 1,
        ry0 - 1,
        rx1 + 1,
        ry1 + 1,
        3,
        frame.outer_border,
        230,
    );
    buf.fill_rounded_rect(rx0, ry0, rx1, ry1, 2, frame.rules_fill, 255);

    // Subtle geometric watermark emblem inside rules box.
    buf.fill_diamond(
        (w as f32) * 0.5,
        ((ry0 + ry1) as f32) * 0.5,
        22.0,
        18.0,
        frame.frame_primary,
        36,
    );
    buf.stroke_ring(
        (w as f32) * 0.5,
        ((ry0 + ry1) as f32) * 0.5,
        14.0,
        1.5,
        frame.frame_secondary,
        32,
    );

    // Deterministic rules text lines with word-gap cadence.
    let mut line_seed = spec.seed ^ 0x517c_c1b7_2722_0a95;
    let line_count = if frame.is_land { 3 } else { 5 };
    for line_idx in 0..line_count {
        let ly = ry0 + 10 + line_idx * 9;
        if ly > ry1 - 12 {
            break;
        }
        let mut lx = rx0 + 7;
        let max_lx = if line_idx == line_count - 1 {
            rx0 + 82
        } else {
            rx1 - 10
        };
        if line_idx == 0 && !frame.is_land {
            buf.fill_circle(
                (lx + 1) as f32,
                (ly + 1) as f32,
                1.8,
                frame.frame_secondary,
                175,
            );
            lx += 6;
        }
        while lx < max_lx {
            line_seed = line_seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            let seg = 6 + ((line_seed >> 32) % 13) as i32;
            let end_x = (lx + seg).min(max_lx);
            for x in lx..end_x {
                buf.blend_pixel(x, ly, frame.rules_ink, 130);
                buf.blend_pixel(x, ly + 1, frame.rules_ink, 62);
            }
            lx = end_x + 3 + ((line_seed >> 40) % 2) as i32;
        }
    }

    // 7. Creature P/T shield badge or Planeswalker loyalty crest shield in bottom-right.
    if let Some((power, toughness)) = input.power_toughness {
        let (bx0, by0, bx1, by1) = (114_i32, 196_i32, 152_i32, 215_i32);
        buf.fill_rounded_rect(
            bx0 - 1,
            by0 - 1,
            bx1 + 1,
            by1 + 2,
            5,
            Rgb8::new(10, 10, 14),
            220,
        );
        buf.fill_rounded_rect(bx0, by0, bx1, by1, 4, frame.frame_accent, 255);
        buf.fill_rounded_rect(
            bx0 + 2,
            by0 + 2,
            bx1 - 2,
            by1 - 2,
            3,
            frame.banner_fill,
            255,
        );
        let pt_text = format!("{power}/{toughness}");
        let tw = (pt_text.len() as i32) * 4 - 1;
        let tx = bx0 + ((bx1 - bx0) - tw) / 2;
        buf.draw_text_3x5(&pt_text, tx, by0 + 7, bx1 - 2, frame.banner_ink, 255);
    } else if layout == CardLayoutMotif::Planeswalker {
        draw_planeswalker_loyalty_shield_rgba8(&mut buf, &frame, spec.palette.accent);
    }

    // 8. Subtle holographic iridescent shimmer hint for foils/commanders/legendaries.
    if input.is_foil_surface() {
        for y in 6..(h - 6) {
            for x in 6..(w - 6) {
                let diag = ((x as f32) * 0.85 + (y as f32) * 0.55) / 24.0;
                let band = (diag * std::f32::consts::PI).sin().abs().powi(6);
                if band > 0.35 {
                    let hue_idx = ((x as f32 + y as f32) * 0.045).sin();
                    let sheen = if hue_idx > 0.33 {
                        Rgb8::new(255, 224, 148)
                    } else if hue_idx < -0.33 {
                        Rgb8::new(148, 232, 255)
                    } else {
                        Rgb8::new(236, 178, 255)
                    };
                    let alpha = ((band - 0.35) * 42.0).round() as u8;
                    buf.blend_pixel(x as i32, y as i32, sheen, alpha);
                }
            }
        }
    }

    // 9. Collector gem/pinstripe at bottom center.
    buf.fill_diamond(
        (w as f32) * 0.5,
        (h - 9) as f32,
        8.0,
        2.5,
        frame.frame_accent,
        210,
    );
    buf.fill_diamond(
        (w as f32) * 0.5,
        (h - 9) as f32,
        3.5,
        1.5,
        Rgb8::new(255, 252, 240),
        230,
    );

    buf
}

/// Formats a token/permanent stack count as a pure-ASCII compact badge (`x100`, `x10K`, `x1.0M`).
///
/// Uses integer arithmetic only so output is identical on native and `wasm32-unknown-unknown`
/// targets, with zero non-ASCII symbols (never emits multiplication sign).
#[must_use]
pub fn format_ascii_count_badge(count: u64) -> String {
    if count >= 1_000_000_000 {
        let tenths = count / 100_000_000;
        format!("x{}.{}B", tenths / 10, tenths % 10)
    } else if count >= 1_000_000 {
        let tenths = count / 100_000;
        format!("x{}.{}M", tenths / 10, tenths % 10)
    } else if count >= 10_000 {
        format!("x{}K", count / 1_000)
    } else if count >= 1_000 {
        let tenths = count / 100;
        if tenths.is_multiple_of(10) {
            format!("x{}K", tenths / 10)
        } else {
            format!("x{}.{}K", tenths / 10, tenths % 10)
        }
    } else {
        format!("x{count}")
    }
}

/// Normalizes a badge label to pure printable ASCII, mapping multiplication glyphs to `'x'`.
#[must_use]
pub fn sanitize_ascii_badge_label(label: &str) -> String {
    let mut out = String::with_capacity(label.len());
    for ch in label.chars() {
        match ch {
            '\u{00d7}' | '\u{2715}' | '\u{2716}' => out.push('x'),
            '\u{2013}' | '\u{2014}' => out.push('-'),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            _ => {}
        }
    }
    out
}

/// Bakes a crisp DFC transform badge onto the top-right corner of the art window,
/// combining a pixel-drawn geometric sun (front) or crescent moon (back) glyph with
/// the pure-ASCII tag `[F]` or `[B]`.
pub fn bake_dfc_badge_rgba8(buf: &mut Rgba8Buffer, is_back: bool) {
    let bx1 = (buf.width as i32).saturating_sub(13);
    let bx0 = bx1.saturating_sub(32);
    let by0 = 33_i32;
    let by1 = 45_i32;
    if bx0 < 12 || bx1 <= bx0 + 18 {
        return;
    }

    let (trim, glyph_color, tag_ink, tag) = if is_back {
        (
            Rgb8::new(148, 186, 236),
            Rgb8::new(196, 224, 255),
            Rgb8::new(220, 238, 255),
            "[B]",
        )
    } else {
        (
            Rgb8::new(242, 198, 78),
            Rgb8::new(255, 218, 96),
            Rgb8::new(255, 244, 196),
            "[F]",
        )
    };
    let pill_bg = Rgb8::new(16, 18, 28);

    // Drop shadow + outer trim + dark obsidian pill interior.
    buf.fill_rounded_rect(
        bx0 + 1,
        by0 + 1,
        bx1 + 1,
        by1 + 1,
        3,
        Rgb8::new(6, 8, 12),
        190,
    );
    buf.fill_rounded_rect(bx0, by0, bx1, by1, 3, trim, 255);
    buf.fill_rounded_rect(bx0 + 1, by0 + 1, bx1 - 1, by1 - 1, 2, pill_bg, 250);

    // Pixel-drawn sun (front) or crescent moon (back) geometric glyph.
    let gx = bx0 as f32 + 7.5;
    let gy = by0 as f32 + 6.0;
    if is_back {
        buf.fill_circle(gx, gy, 3.0, glyph_color, 255);
        buf.fill_circle(gx + 1.5, gy - 0.9, 2.4, pill_bg, 255);
        buf.blend_pixel((gx + 3.0) as i32, (gy - 2.0) as i32, glyph_color, 220);
    } else {
        buf.fill_circle(gx, gy, 2.1, glyph_color, 255);
        for i in 0..8 {
            let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
            let rx = (gx + ang.cos() * 3.7).round() as i32;
            let ry = (gy + ang.sin() * 3.7).round() as i32;
            buf.blend_pixel(rx, ry, glyph_color, 240);
        }
    }

    // Pure-ASCII [F] / [B] label with 1px shadow.
    buf.draw_text_3x5(tag, bx0 + 15, by0 + 5, bx1 - 1, Rgb8::new(4, 4, 8), 230);
    buf.draw_text_3x5(tag, bx0 + 14, by0 + 4, bx1 - 1, tag_ink, 255);
}

/// Bakes a compact circular HSR Path emblem medallion in the bottom-left corner of the art window.
pub fn bake_path_emblem_badge_rgba8(buf: &mut Rgba8Buffer, path: ArtSubjectKind) {
    let cx = 22.0_f32;
    let cy = 113.0_f32;
    let r = 8.5_f32;
    let (primary, dark) = match hsr_path_emblem_palette(path) {
        Some(p) => (p.primary, p.dark),
        None => (Rgb8::new(236, 188, 72), Rgb8::new(24, 18, 36)),
    };
    buf.fill_circle(cx + 0.6, cy + 0.7, r + 1.0, Rgb8::new(6, 8, 12), 195);
    buf.fill_circle(cx, cy, r, dark, 248);
    buf.stroke_ring(cx, cy, r - 0.6, 1.3, primary, 245);
    draw_hsr_path_emblem_rgba8(buf, path, cx, cy, r - 2.3);
}

/// Renders a standalone square `size x size` RGBA8 medallion containing a crisp geometric
/// emblem for the specified HSR Path in its signature palette.
#[must_use]
pub fn render_hsr_path_emblem_rgba8(path: ArtSubjectKind, size: u32) -> Rgba8Buffer {
    let s = size.clamp(16, 1_024);
    let mut buf = Rgba8Buffer::new(s, s, [10, 12, 20, 255]);
    let cx = s as f32 * 0.5;
    let cy = s as f32 * 0.5;
    let r = s as f32 * 0.44;
    let (primary, secondary, dark) = match hsr_path_emblem_palette(path) {
        Some(p) => (p.primary, p.secondary, p.dark),
        None => (
            Rgb8::new(255, 108, 168),
            Rgb8::new(255, 224, 92),
            Rgb8::new(34, 12, 46),
        ),
    };
    buf.fill_circle(cx, cy, r, dark, 255);
    buf.stroke_ring(cx, cy, r - 1.2, (s as f32 * 0.045).max(1.2), primary, 240);
    buf.stroke_ring(cx, cy, r * 0.84, 1.0, secondary, 120);
    draw_hsr_path_emblem_rgba8(&mut buf, path, cx, cy, r * 0.72);
    buf
}

/// Draws a crisp geometric emblem for any of the 8 core HSR Paths (plus Elation fallback)
/// centered at `(cx, cy)` scaled cleanly to `radius`.
pub fn draw_hsr_path_emblem_rgba8(
    buf: &mut Rgba8Buffer,
    path: ArtSubjectKind,
    cx: f32,
    cy: f32,
    radius: f32,
) {
    let r = radius.max(3.0);
    let lw = (r * 0.14).max(1.0);
    let pal = hsr_path_emblem_palette(path).unwrap_or(HsrPathEmblemPalette {
        primary: Rgb8::new(255, 108, 168),
        secondary: Rgb8::new(255, 224, 92),
        core: Rgb8::new(255, 246, 210),
        dark: Rgb8::new(34, 12, 46),
    });

    match path {
        ArtSubjectKind::Preservation => {
            // Hexagonal amber bastion shield with inner crystal core and vertical spine.
            let outer = [
                (cx, cy - r),
                (cx + r * 0.82, cy - r * 0.44),
                (cx + r * 0.68, cy + r * 0.48),
                (cx, cy + r * 0.96),
                (cx - r * 0.68, cy + r * 0.48),
                (cx - r * 0.82, cy - r * 0.44),
            ];
            buf.fill_polygon_fan(cx, cy, &outer, pal.dark, 235);
            let mid = [
                (cx, cy - r * 0.82),
                (cx + r * 0.66, cy - r * 0.34),
                (cx + r * 0.54, cy + r * 0.38),
                (cx, cy + r * 0.78),
                (cx - r * 0.54, cy + r * 0.38),
                (cx - r * 0.66, cy - r * 0.34),
            ];
            buf.fill_polygon_fan(cx, cy, &mid, pal.primary, 248);
            buf.draw_line(
                cx,
                cy - r * 0.72,
                cx,
                cy + r * 0.68,
                lw * 0.85,
                pal.dark,
                160,
            );
            buf.fill_diamond(cx, cy - r * 0.04, r * 0.30, r * 0.42, pal.secondary, 250);
            buf.fill_diamond(cx, cy - r * 0.04, r * 0.14, r * 0.22, pal.core, 255);
        }
        ArtSubjectKind::Hunt => {
            // Recurve cyan bow arc + bowstring + diagonal starlight arrow & chevrons.
            let arc_pts = [
                (cx - r * 0.62, cy - r * 0.70),
                (cx - r * 0.02, cy - r * 0.56),
                (cx + r * 0.40, cy - r * 0.18),
                (cx + r * 0.48, cy + r * 0.26),
                (cx + r * 0.24, cy + r * 0.72),
            ];
            for seg in arc_pts.windows(2) {
                buf.draw_line(
                    seg[0].0,
                    seg[0].1,
                    seg[1].0,
                    seg[1].1,
                    lw * 1.15,
                    pal.primary,
                    248,
                );
            }
            buf.draw_line(
                arc_pts[0].0,
                arc_pts[0].1,
                arc_pts[4].0,
                arc_pts[4].1,
                (lw * 0.65).max(0.8),
                pal.secondary,
                195,
            );
            buf.draw_line(
                cx - r * 0.78,
                cy + r * 0.66,
                cx + r * 0.74,
                cy - r * 0.68,
                lw * 1.1,
                pal.core,
                255,
            );
            buf.fill_triangle(
                (cx + r * 0.92, cy - r * 0.84),
                (cx + r * 0.36, cy - r * 0.64),
                (cx + r * 0.66, cy - r * 0.28),
                pal.primary,
                255,
            );
            buf.draw_line(
                cx - r * 0.78,
                cy + r * 0.66,
                cx - r * 0.76,
                cy + r * 0.34,
                lw * 0.8,
                pal.secondary,
                230,
            );
            buf.draw_line(
                cx - r * 0.78,
                cy + r * 0.66,
                cx - r * 0.46,
                cy + r * 0.68,
                lw * 0.8,
                pal.secondary,
                230,
            );
        }
        ArtSubjectKind::Erudition => {
            // Toothed astrolabe gear ring + crossed orbital ellipses + bright knowledge core.
            let gear_r = r * 0.74;
            for i in 0..8 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                buf.draw_line(
                    cx + ang.cos() * (gear_r - lw),
                    cy + ang.sin() * (gear_r - lw),
                    cx + ang.cos() * (r * 0.96),
                    cy + ang.sin() * (r * 0.96),
                    lw * 1.15,
                    pal.secondary,
                    240,
                );
            }
            buf.stroke_ring(cx, cy, gear_r, lw * 1.05, pal.primary, 248);
            buf.draw_line(
                cx - r * 0.68,
                cy - r * 0.28,
                cx + r * 0.68,
                cy + r * 0.28,
                (lw * 0.8).max(0.8),
                pal.secondary,
                215,
            );
            buf.draw_line(
                cx - r * 0.68,
                cy + r * 0.28,
                cx + r * 0.68,
                cy - r * 0.28,
                (lw * 0.8).max(0.8),
                pal.secondary,
                215,
            );
            buf.fill_diamond(cx, cy, r * 0.56, r * 0.28, pal.primary, 210);
            buf.fill_circle(cx, cy, r * 0.26, pal.dark, 245);
            buf.fill_circle(cx, cy, r * 0.14, pal.core, 255);
        }
        ArtSubjectKind::Harmony => {
            // Triple concentric symphony rings + intersecting chord wave + gold keystone diamond.
            buf.stroke_ring(cx, cy, r * 0.88, lw * 0.85, pal.secondary, 220);
            buf.stroke_ring(cx, cy, r * 0.60, lw * 1.05, pal.primary, 248);
            let wave_steps = 8_usize;
            for i in 0..wave_steps {
                let t0 = (i as f32) / (wave_steps as f32);
                let t1 = ((i + 1) as f32) / (wave_steps as f32);
                let x0 = cx - r * 0.90 + t0 * r * 1.80;
                let x1 = cx - r * 0.90 + t1 * r * 1.80;
                let y0 = cy + (t0 * std::f32::consts::TAU).sin() * r * 0.34;
                let y1 = cy + (t1 * std::f32::consts::TAU).sin() * r * 0.34;
                buf.draw_line(x0, y0, x1, y1, lw * 0.9, pal.core, 235);
            }
            buf.fill_diamond(cx, cy, r * 0.28, r * 0.44, pal.primary, 250);
            buf.fill_diamond(cx, cy, r * 0.13, r * 0.22, pal.core, 255);
        }
        ArtSubjectKind::Nihility => {
            // Tilted violet accretion disk + glowing lensing halo + obsidian event horizon.
            let disk_steps = 12_usize;
            for i in 0..disk_steps {
                let a0 = (i as f32) * std::f32::consts::TAU / (disk_steps as f32);
                let a1 = ((i + 1) as f32) * std::f32::consts::TAU / (disk_steps as f32);
                let rot = -0.32_f32;
                let p = |ang: f32| {
                    let ex = ang.cos() * r * 0.96;
                    let ey = ang.sin() * r * 0.28;
                    (
                        cx + ex * rot.cos() - ey * rot.sin(),
                        cy + ex * rot.sin() + ey * rot.cos(),
                    )
                };
                let (x0, y0) = p(a0);
                let (x1, y1) = p(a1);
                let col = if i % 2 == 0 {
                    pal.primary
                } else {
                    pal.secondary
                };
                buf.draw_line(x0, y0, x1, y1, lw * 1.1, col, 240);
            }
            buf.stroke_ring(cx, cy, r * 0.56, lw * 1.1, pal.primary, 248);
            buf.stroke_ring(cx, cy, r * 0.48, (lw * 0.65).max(0.8), pal.core, 235);
            buf.fill_circle(cx, cy, r * 0.44, pal.dark, 255);
        }
        ArtSubjectKind::Abundance => {
            // Five-petal blossoming jade lotus + golden stem + luminous dew pearl.
            buf.draw_line(
                cx,
                cy + r * 0.30,
                cx,
                cy + r * 0.92,
                lw * 0.9,
                pal.secondary,
                225,
            );
            buf.fill_diamond(
                cx - r * 0.52,
                cy + r * 0.24,
                r * 0.32,
                r * 0.52,
                pal.primary,
                215,
            );
            buf.fill_diamond(
                cx + r * 0.52,
                cy + r * 0.24,
                r * 0.32,
                r * 0.52,
                pal.primary,
                215,
            );
            buf.fill_diamond(
                cx - r * 0.28,
                cy - r * 0.04,
                r * 0.30,
                r * 0.62,
                pal.secondary,
                225,
            );
            buf.fill_diamond(
                cx + r * 0.28,
                cy - r * 0.04,
                r * 0.30,
                r * 0.62,
                pal.secondary,
                225,
            );
            buf.fill_diamond(cx, cy - r * 0.14, r * 0.34, r * 0.78, pal.primary, 252);
            buf.fill_circle(cx, cy + r * 0.02, r * 0.20, pal.core, 255);
        }
        ArtSubjectKind::Destruction => {
            // Six jagged radial shatter shards around a cracked crimson-obsidian core.
            for i in 0..6 {
                let ang = (i as f32) * std::f32::consts::FRAC_PI_3 - std::f32::consts::FRAC_PI_2;
                let reach = if i % 2 == 0 { r * 0.98 } else { r * 0.78 };
                let tip = (cx + ang.cos() * reach, cy + ang.sin() * reach);
                let l_ang = ang - 0.24;
                let r_ang = ang + 0.24;
                let base_r = r * 0.32;
                buf.fill_triangle(
                    tip,
                    (cx + l_ang.cos() * base_r, cy + l_ang.sin() * base_r),
                    (cx + r_ang.cos() * base_r, cy + r_ang.sin() * base_r),
                    if i % 2 == 0 {
                        pal.primary
                    } else {
                        pal.secondary
                    },
                    248,
                );
            }
            buf.fill_diamond(cx, cy, r * 0.42, r * 0.48, pal.dark, 250);
            buf.fill_diamond(cx, cy, r * 0.26, r * 0.32, pal.primary, 245);
            buf.fill_diamond(cx, cy, r * 0.14, r * 0.18, pal.core, 255);
        }
        ArtSubjectKind::Remembrance => {
            // Faceted frost-glass diamond prism + flanking memory shards + central glint.
            buf.fill_triangle(
                (cx, cy - r * 0.94),
                (cx - r * 0.60, cy),
                (cx, cy + r * 0.94),
                pal.core,
                238,
            );
            buf.fill_triangle(
                (cx, cy - r * 0.94),
                (cx, cy + r * 0.94),
                (cx + r * 0.60, cy),
                pal.primary,
                245,
            );
            buf.fill_diamond(
                cx - r * 0.68,
                cy - r * 0.32,
                r * 0.18,
                r * 0.28,
                pal.secondary,
                235,
            );
            buf.fill_diamond(
                cx + r * 0.68,
                cy + r * 0.32,
                r * 0.18,
                r * 0.28,
                pal.primary,
                235,
            );
            buf.fill_diamond(cx, cy, r * 0.22, r * 0.34, pal.core, 255);
            buf.stroke_ring(cx, cy, r * 0.18, (lw * 0.6).max(0.8), pal.dark, 85);
        }
        _ => {
            // Elation fallback: dual overlapping diamond theatrical masks + core spark.
            buf.fill_diamond(cx - r * 0.32, cy, r * 0.44, r * 0.62, pal.primary, 235);
            buf.fill_diamond(cx + r * 0.32, cy, r * 0.44, r * 0.62, pal.secondary, 235);
            buf.fill_diamond(cx, cy, r * 0.22, r * 0.22, pal.core, 255);
        }
    }
}

fn draw_artifact_clockwork_motif(
    buf: &mut Rgba8Buffer,
    cx: f32,
    cy: f32,
    seed: u64,
    core_hi: Rgb8,
) {
    let brass_hi = Rgb8::new(244, 206, 118);
    let brass_mid = Rgb8::new(196, 148, 68);
    let brass_dark = Rgb8::new(82, 58, 28);
    let phase = ((seed % 12) as f32) * (std::f32::consts::TAU / 48.0);

    // Outer 12-tooth brass clockwork gear ring.
    for i in 0..12 {
        let ang = phase + (i as f32) * (std::f32::consts::TAU / 12.0);
        buf.draw_line(
            cx + ang.cos() * 25.5,
            cy + ang.sin() * 25.5,
            cx + ang.cos() * 32.0,
            cy + ang.sin() * 32.0,
            3.4,
            brass_dark,
            230,
        );
        buf.draw_line(
            cx + ang.cos() * 26.0,
            cy + ang.sin() * 26.0,
            cx + ang.cos() * 31.2,
            cy + ang.sin() * 31.2,
            2.2,
            brass_mid,
            245,
        );
    }

    // Concentric astrolabe rings & tilted orbital arc.
    buf.stroke_ring(cx, cy, 26.0, 3.2, brass_dark, 220);
    buf.stroke_ring(cx, cy, 26.0, 1.9, brass_hi, 245);
    buf.stroke_ring(cx, cy, 17.5, 2.2, brass_mid, 235);
    buf.stroke_ring(cx, cy - 1.5, 11.5, 1.4, brass_hi, 220);

    // Diagonal brass meridian brace spokes + cardinal rivets.
    for i in 0..4 {
        let ang = phase + (i as f32) * std::f32::consts::FRAC_PI_2;
        buf.draw_line(
            cx + ang.cos() * 11.5,
            cy + ang.sin() * 11.5,
            cx + ang.cos() * 26.0,
            cy + ang.sin() * 26.0,
            1.8,
            brass_mid,
            235,
        );
        buf.fill_circle(
            cx + ang.cos() * 26.0,
            cy + ang.sin() * 26.0,
            2.1,
            brass_hi,
            255,
        );
    }

    // Tilted astrolabe ecliptic ring sampled smoothly.
    let tilt = -0.45_f32 + (((seed >> 4) % 9) as f32 - 4.0) * 0.04;
    for i in 0..20 {
        let a0 = (i as f32) * std::f32::consts::TAU / 20.0;
        let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 20.0;
        let pt = |ang: f32| {
            let ex = ang.cos() * 34.0;
            let ey = ang.sin() * 10.5;
            (
                cx + ex * tilt.cos() - ey * tilt.sin(),
                cy + ex * tilt.sin() + ey * tilt.cos(),
            )
        };
        let (x0, y0) = pt(a0);
        let (x1, y1) = pt(a1);
        buf.draw_line(x0, y0, x1, y1, 1.5, brass_hi, 200);
    }

    // Illuminated horology core jewel.
    buf.fill_circle(cx, cy, 5.2, brass_dark, 235);
    buf.fill_circle(cx, cy, 3.8, core_hi, 250);
}

fn draw_planeswalker_astral_motif(
    buf: &mut Rgba8Buffer,
    cx: f32,
    cy: f32,
    accent: Rgb8,
    secondary: Rgb8,
    hi: Rgb8,
    sil: Rgb8,
) {
    // Astral halo rings with 8 radiating starlight ticks.
    buf.stroke_ring(cx, cy - 3.0, 31.0, 1.6, secondary, 195);
    buf.stroke_ring(cx, cy - 3.0, 24.0, 2.2, accent, 230);
    for i in 0..8 {
        let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
        buf.draw_line(
            cx + ang.cos() * 25.0,
            cy - 3.0 + ang.sin() * 25.0,
            cx + ang.cos() * 34.0,
            cy - 3.0 + ang.sin() * 34.0,
            1.6,
            hi,
            210,
        );
    }

    // Faceted loyalty crest prism (lit left half + deep right half + crisp rim).
    buf.fill_diamond(cx, cy - 1.0, 18.0, 29.0, sil, 235);
    buf.fill_triangle(
        (cx, cy - 28.0),
        (cx - 14.5, cy - 1.0),
        (cx, cy + 26.0),
        hi,
        240,
    );
    buf.fill_triangle(
        (cx, cy - 28.0),
        (cx, cy + 26.0),
        (cx + 14.5, cy - 1.0),
        accent,
        245,
    );
    buf.fill_diamond(cx, cy - 1.0, 6.5, 11.5, secondary, 235);
    buf.fill_diamond(cx, cy - 1.0, 3.2, 6.0, hi, 255);

    // Subtle floating crown chevron above prism apex.
    buf.draw_line(cx - 10.0, cy - 30.0, cx, cy - 35.0, 1.8, hi, 235);
    buf.draw_line(cx, cy - 35.0, cx + 10.0, cy - 30.0, 1.8, hi, 235);
}

fn draw_planeswalker_loyalty_shield_rgba8(
    buf: &mut Rgba8Buffer,
    frame: &FrameColors,
    accent: Rgb8,
) {
    let (bx0, by0, bx1, by1) = (118_i32, 194_i32, 150_i32, 217_i32);
    let cx = (bx0 + bx1) as f32 * 0.5;
    let cy = (by0 + by1) as f32 * 0.5;
    let shield_pts = [
        (cx, by0 as f32),
        (bx1 as f32, by0 as f32 + 5.0),
        (bx1 as f32 - 3.0, by1 as f32 - 5.0),
        (cx, by1 as f32),
        (bx0 as f32 + 3.0, by1 as f32 - 5.0),
        (bx0 as f32, by0 as f32 + 5.0),
    ];
    buf.fill_polygon_fan(cx, cy, &shield_pts, Rgb8::new(14, 12, 22), 250);
    let inner_pts = [
        (cx, by0 as f32 + 2.0),
        (bx1 as f32 - 2.0, by0 as f32 + 6.0),
        (bx1 as f32 - 5.0, by1 as f32 - 6.0),
        (cx, by1 as f32 - 2.0),
        (bx0 as f32 + 5.0, by1 as f32 - 6.0),
        (bx0 as f32 + 2.0, by0 as f32 + 6.0),
    ];
    buf.fill_polygon_fan(cx, cy, &inner_pts, frame.frame_accent, 255);
    buf.fill_diamond(cx, cy, 5.0, 6.5, Rgb8::new(28, 22, 42), 245);
    buf.fill_diamond(cx, cy, 3.0, 4.2, accent, 250);
}

#[allow(clippy::too_many_arguments)]
fn draw_saga_chapter_scroll_motif(
    buf: &mut Rgba8Buffer,
    x0: i32,
    y0: i32,
    y1: i32,
    seed: u64,
    accent: Rgb8,
) {
    let sx0 = x0 + 4;
    let sx1 = x0 + 56;
    let sy0 = y0 + 5;
    let sy1 = y1 - 5;
    let active_band = (seed % 3) as usize;
    let parchment = Rgb8::new(236, 224, 194);
    let parchment_active = Rgb8::new(252, 240, 200);
    let ink_dark = Rgb8::new(42, 32, 20);
    let gold = Rgb8::new(212, 168, 72);

    // Ornamental top/bottom scroll roller caps.
    buf.fill_rounded_rect(sx0 - 1, sy0 - 2, sx1 + 1, sy0 + 3, 2, gold, 255);
    buf.fill_rounded_rect(sx0 - 1, sy1 - 3, sx1 + 1, sy1 + 2, 2, gold, 255);

    // Main vertical scroll body backing.
    buf.fill_rounded_rect(sx0, sy0 + 2, sx1, sy1 - 2, 1, ink_dark, 240);
    buf.fill_rounded_rect(sx0 + 1, sy0 + 3, sx1 - 1, sy1 - 3, 1, parchment, 248);

    // Three tiered chapter bands with Roman numeral pips (pure ASCII: I, II, III).
    let inner_top = sy0 + 5;
    let inner_bot = sy1 - 5;
    let band_h = ((inner_bot - inner_top) / 3).max(16);
    let numerals = ["I", "II", "III"];
    for (idx, numeral) in numerals.iter().enumerate() {
        let by0 = inner_top + idx as i32 * band_h;
        let by1 = if idx == 2 {
            inner_bot
        } else {
            by0 + band_h - 2
        };
        let bg = if idx == active_band {
            parchment_active
        } else {
            parchment.mix(Rgb8::new(196, 178, 144), 1, 3)
        };
        buf.fill_rounded_rect(sx0 + 2, by0, sx1 - 2, by1, 1, bg, 255);
        if idx == active_band {
            buf.fill_rounded_rect(sx0 + 2, by0, sx0 + 5, by1, 1, accent, 255);
        }
        // Horizontal chapter divider rule.
        if idx < 2 {
            for x in (sx0 + 2)..(sx1 - 2) {
                buf.blend_pixel(x, by1, gold, 235);
                buf.blend_pixel(x, by1 + 1, ink_dark, 200);
            }
        }
        // Roman numeral diamond badge + crisp pure-ASCII 3x5 numeral.
        let nx = sx0 + 13;
        let ny = (by0 + by1) / 2;
        buf.fill_diamond(
            nx as f32,
            ny as f32,
            7.0,
            6.5,
            if idx == active_band { gold } else { ink_dark },
            245,
        );
        let tw = (numeral.len() as i32) * 4 - 1;
        let tx = nx - tw / 2;
        buf.draw_text_3x5(
            numeral,
            tx,
            ny - 2,
            sx0 + 23,
            if idx == active_band {
                ink_dark
            } else {
                parchment_active
            },
            255,
        );
        // Subtle faux chapter rules text bars to the right of the numeral.
        let line_x0 = sx0 + 23;
        let line_x1 = sx1 - 5;
        for row in 0..2 {
            let ly = by0 + 7 + row * 6;
            if ly < by1 - 3 {
                let end_x = if row == 1 { line_x1 - 8 } else { line_x1 };
                for x in line_x0..end_x {
                    buf.blend_pixel(x, ly, ink_dark, 145);
                }
            }
        }
    }
}

/// Bakes a high-contrast pure-ASCII bitmap count badge (`x100`, `x10K`, `x1.0M`) onto a
/// rasterized card texture in the top-left of the art window.
pub fn bake_count_badge_rgba8(buf: &mut Rgba8Buffer, count: u64) {
    let label = format_ascii_count_badge(count);
    let max_x = (buf.width as i32).saturating_sub(14);
    let text_w = (label.len() as i32) * 4 - 1;
    let bx0 = 13_i32;
    let by0 = 33_i32;
    let bx1 = (bx0 + text_w + 8).min(max_x);
    let by1 = 45_i32;

    if bx1 <= bx0 + 4 {
        return;
    }

    // Drop shadow + dark obsidian pill + crisp gold trim border.
    buf.fill_rounded_rect(
        bx0 + 1,
        by0 + 1,
        bx1 + 1,
        by1 + 1,
        3,
        Rgb8::new(6, 8, 12),
        185,
    );
    buf.fill_rounded_rect(bx0, by0, bx1, by1, 3, Rgb8::new(236, 188, 72), 255);
    buf.fill_rounded_rect(
        bx0 + 1,
        by0 + 1,
        bx1 - 1,
        by1 - 1,
        2,
        Rgb8::new(18, 20, 28),
        245,
    );

    // 1px dark shadow then crisp ivory/gold 3x5 ASCII bitmap text.
    buf.draw_text_3x5(&label, bx0 + 5, by0 + 5, bx1 - 2, Rgb8::new(4, 4, 8), 230);
    buf.draw_text_3x5(
        &label,
        bx0 + 4,
        by0 + 4,
        bx1 - 2,
        Rgb8::new(252, 236, 182),
        255,
    );
}

/// Renders a deterministic `160x224` RGBA8 card face with a baked pure-ASCII token stack
/// count badge when `token_count > 1`.
#[must_use]
pub fn render_card_face_with_count_rgba8(
    input: &CardFaceRasterInput,
    token_count: u64,
) -> Rgba8Buffer {
    let mut buf = render_card_face_rgba8(input);
    if token_count > 1 {
        bake_count_badge_rgba8(&mut buf, token_count);
    }
    buf
}

/// Renders a linear RGBA8 glTF/Bevy metallic-roughness texture (`R=255, G=roughness, B=metallic, A=255`).
///
/// Must be uploaded with `TextureFormat::Rgba8Unorm` (linear, non-sRGB).
/// Foils, Commanders, and Legendaries get shimmering diagonal holographic bands,
/// metallic gold/silver borders, and glossy art highlights; non-foils get crisp
/// matte cardstock roughness with a subtle varnished art window.
#[must_use]
pub fn render_card_foil_mr_rgba8(input: &CardFaceRasterInput) -> Rgba8Buffer {
    let w = CARD_FACE_WIDTH;
    let h = CARD_FACE_HEIGHT;
    let mut buf = Rgba8Buffer::new(w, h, [255, 176, 18, 255]);
    let foil = input.is_foil_surface();

    for y in 0..h {
        for x in 0..w {
            let in_art = x >= 11 && x < w - 11 && (30..124).contains(&y);
            let in_rules = x >= 11 && x < w - 11 && (146..207).contains(&y);
            let in_frame = x >= 5 && x < w - 5 && y >= 5 && y < h - 5 && !in_art && !in_rules;
            let in_pt = input.power_toughness.is_some()
                && (114..152).contains(&x)
                && (196..215).contains(&y);

            let (roughness, metallic) = if foil {
                let diag = ((x as f32) * 0.92 + (y as f32) * 0.62) / 18.0;
                let shimmer = ((diag * std::f32::consts::PI).sin() * 0.5 + 0.5).powi(2);
                if in_pt || in_frame {
                    let r = (48.0 + (1.0 - shimmer) * 34.0).round() as u8;
                    let m = (188.0 + shimmer * 54.0).round() as u8;
                    (r, m)
                } else if in_art {
                    let r = (44.0 + (1.0 - shimmer) * 42.0).round() as u8;
                    let m = (154.0 + shimmer * 78.0).round() as u8;
                    (r, m)
                } else if in_rules {
                    let r = (122.0 + (1.0 - shimmer) * 28.0).round() as u8;
                    let m = (66.0 + shimmer * 42.0).round() as u8;
                    (r, m)
                } else {
                    (86, 138)
                }
            } else if in_art {
                (118, 28)
            } else if in_frame || in_pt {
                (152, 22)
            } else {
                (186, 12)
            };

            buf.set_pixel(x, y, [255, roughness, metallic, 255]);
        }
    }

    buf
}

fn paint_art_backdrop_and_emblem(
    buf: &mut Rgba8Buffer,
    spec: &CardArtSpec,
    layout: CardLayoutMotif,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
) {
    let aw = (x1 - x0) as f32;
    let ah = (y1 - y0) as f32;
    let cx = if layout == CardLayoutMotif::Saga {
        x0 as f32 + aw * 0.70
    } else {
        x0 as f32 + aw * 0.5
    };
    let cy = y0 as f32 + ah * 0.48;

    // Soft nebula glow.
    let neb_x = cx + (spec.nebula_shift as f32) * 0.65;
    let neb_y = y0 as f32 + ah * 0.36;
    for r_step in [34.0_f32, 25.0, 16.0] {
        buf.fill_circle(neb_x, neb_y, r_step, spec.palette.nebula, 34);
    }

    // Crisp deterministic starfield.
    let mut s = spec.seed ^ 0x9e37_79b9_7f4a_7c15;
    for _ in 0..spec.star_count {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let sx = x0 + 6 + ((s >> 32) % (aw as u64 - 12).max(1)) as i32;
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let sy = y0 + 5 + ((s >> 32) % (ah as u64 * 6 / 10).max(1)) as i32;
        buf.blend_pixel(sx, sy, spec.palette.highlight, 220);
        if (s & 3) == 0 {
            buf.blend_pixel(sx - 1, sy, spec.palette.highlight, 110);
            buf.blend_pixel(sx + 1, sy, spec.palette.highlight, 110);
            buf.blend_pixel(sx, sy - 1, spec.palette.highlight, 110);
            buf.blend_pixel(sx, sy + 1, spec.palette.highlight, 110);
        }
    }

    // Planetary backdrop signature geometry.
    match spec.backdrop {
        PlanetaryBackdrop::HertaSpaceStation => {
            buf.stroke_ring(cx, cy - 6.0, 40.0, 1.5, spec.palette.highlight, 70);
            buf.stroke_ring(cx, cy - 6.0, 48.0, 1.0, spec.palette.secondary, 48);
        }
        PlanetaryBackdrop::BelobogJarilo => {
            buf.fill_circle(
                cx - 26.0,
                y0 as f32 + 20.0,
                10.0,
                spec.palette.highlight,
                52,
            );
            buf.draw_line(
                cx - 46.0,
                y1 as f32 - 22.0,
                cx - 22.0,
                cy - 8.0,
                1.4,
                spec.palette.highlight,
                68,
            );
        }
        PlanetaryBackdrop::XianzhouLuofu => {
            for band in 0..3 {
                let by = y0 as f32 + 24.0 + band as f32 * 14.0;
                buf.draw_line(
                    x0 as f32 + 12.0,
                    by,
                    x1 as f32 - 12.0,
                    by - 4.0,
                    2.2,
                    spec.palette.secondary,
                    42,
                );
            }
        }
        PlanetaryBackdrop::PenaconyReverie => {
            buf.stroke_ring(cx, cy - 4.0, 32.0, 2.0, spec.palette.accent, 68);
            buf.fill_circle(cx, y0 as f32 + 22.0, 12.0, spec.palette.secondary, 46);
        }
        PlanetaryBackdrop::AmphoreusFlame => {
            buf.fill_circle(cx, y1 as f32 - 16.0, 30.0, spec.palette.nebula, 70);
            buf.stroke_ring(cx, y1 as f32 - 16.0, 38.0, 1.6, spec.palette.highlight, 62);
        }
        PlanetaryBackdrop::AstralCosmos => {
            buf.draw_line(
                x0 as f32 + 6.0,
                y1 as f32 - 18.0,
                x1 as f32 - 6.0,
                y0 as f32 + 16.0,
                1.6,
                spec.palette.accent,
                58,
            );
            buf.stroke_ring(cx, cy, 42.0, 1.2, spec.palette.highlight, 45);
        }
    }

    // Layered mountain / horizon silhouette grounded to art box bottom.
    let ridge_seed = spec.ridge_seed;
    for x in x0..x1 {
        let nx = (x - x0) as f32 / aw;
        let h1 = ((nx * 9.0 + (ridge_seed % 11) as f32).sin() * 0.5 + 0.5) * 18.0;
        let h2 = ((nx * 21.0 + (ridge_seed % 7) as f32).cos() * 0.5 + 0.5) * 9.0;
        let far_top = (y1 as f32 - 20.0 - h1 * 0.85) as i32;
        for y in far_top.max(y0)..y1 {
            buf.blend_pixel(x, y, spec.palette.horizon, 165);
        }
        let near_top = (y1 as f32 - 10.0 - h2) as i32;
        for y in near_top.max(y0)..y1 {
            buf.blend_pixel(x, y, spec.palette.silhouette, 230);
        }
    }

    // Central high-contrast geometric HSR/MTG subject emblem (or layout motif override).
    let acc = spec.palette.accent;
    let sec = spec.palette.secondary;
    let hi = spec.palette.highlight;
    let sil = spec.palette.silhouette;
    if layout == CardLayoutMotif::Artifact {
        draw_artifact_clockwork_motif(buf, cx, cy - 2.0, spec.seed, hi);
    } else if layout == CardLayoutMotif::Planeswalker {
        draw_planeswalker_astral_motif(buf, cx, cy - 2.0, acc, sec, hi, sil);
    } else {
        match spec.subject {
            ArtSubjectKind::Plains => {
                buf.fill_circle(cx, cy - 8.0, 15.0, acc, 235);
                buf.fill_circle(cx, cy - 8.0, 9.5, hi, 250);
                for i in 0..8 {
                    let ang = (i as f32) * std::f32::consts::FRAC_PI_4;
                    buf.draw_line(
                        cx + ang.cos() * 17.0,
                        cy - 8.0 + ang.sin() * 17.0,
                        cx + ang.cos() * 25.0,
                        cy - 8.0 + ang.sin() * 25.0,
                        2.0,
                        sec,
                        210,
                    );
                }
            }
            ArtSubjectKind::Island => {
                buf.fill_circle(cx, cy - 6.0, 14.0, acc, 195);
                buf.fill_triangle(
                    (cx, cy - 26.0),
                    (cx - 12.0, cy + 4.0),
                    (cx + 12.0, cy + 4.0),
                    hi,
                    235,
                );
                for w in 0..3 {
                    let wy = cy + 8.0 + w as f32 * 6.5;
                    buf.draw_line(cx - 26.0, wy, cx + 26.0, wy - 2.0, 2.2, sec, 195);
                }
            }
            ArtSubjectKind::Swamp => {
                buf.fill_circle(cx, cy - 6.0, 18.0, acc, 185);
                buf.fill_circle(cx + 6.0, cy - 10.0, 14.0, sil, 230);
                buf.fill_diamond(cx - 2.0, cy + 8.0, 12.0, 10.0, sec, 215);
                buf.fill_circle(cx - 6.0, cy + 6.0, 2.4, sil, 240);
                buf.fill_circle(cx + 2.0, cy + 6.0, 2.4, sil, 240);
            }
            ArtSubjectKind::Mountain => {
                buf.fill_triangle(
                    (cx - 2.0, cy - 26.0),
                    (cx - 32.0, cy + 20.0),
                    (cx + 28.0, cy + 20.0),
                    sil,
                    235,
                );
                buf.fill_triangle(
                    (cx - 2.0, cy - 26.0),
                    (cx - 14.0, cy + 2.0),
                    (cx + 12.0, cy + 2.0),
                    acc,
                    225,
                );
                buf.fill_circle(cx, cy - 24.0, 6.0, hi, 240);
            }
            ArtSubjectKind::Forest => {
                buf.fill_circle(cx, cy - 10.0, 18.0, acc, 225);
                buf.fill_circle(cx - 12.0, cy - 2.0, 12.0, sec, 185);
                buf.fill_circle(cx + 12.0, cy - 2.0, 12.0, acc, 200);
                buf.draw_line(cx, cy - 4.0, cx, cy + 22.0, 4.5, sil, 240);
                buf.fill_diamond(cx, cy - 12.0, 6.0, 9.0, hi, 210);
            }
            ArtSubjectKind::CommandTower | ArtSubjectKind::DualOrSanctuaryLand => {
                buf.fill_diamond(cx, cy - 2.0, 22.0, 28.0, sil, 180);
                buf.fill_polygon_fan(
                    cx,
                    cy - 4.0,
                    &[
                        (cx, cy - 28.0),
                        (cx + 10.0, cy + 18.0),
                        (cx - 10.0, cy + 18.0),
                    ],
                    acc,
                    235,
                );
                buf.stroke_ring(cx, cy - 12.0, 14.0, 2.2, sec, 230);
                buf.fill_circle(cx, cy - 12.0, 4.5, hi, 250);
            }
            ArtSubjectKind::SolRing => {
                buf.stroke_ring(cx, cy - 2.0, 22.0, 4.8, acc, 245);
                buf.stroke_ring(cx, cy - 2.0, 14.0, 2.2, sec, 225);
                buf.fill_circle(cx, cy - 2.0, 6.5, hi, 250);
            }
            ArtSubjectKind::InstantBurst => {
                buf.draw_line(cx + 14.0, cy - 26.0, cx - 8.0, cy - 2.0, 5.0, acc, 245);
                buf.draw_line(cx - 8.0, cy - 2.0, cx + 10.0, cy + 2.0, 5.0, hi, 255);
                buf.draw_line(cx + 10.0, cy + 2.0, cx - 14.0, cy + 24.0, 4.2, sec, 235);
                buf.stroke_ring(cx, cy, 24.0, 1.5, hi, 110);
            }
            ArtSubjectKind::SorceryRitual => {
                buf.stroke_ring(cx, cy - 2.0, 24.0, 2.5, acc, 220);
                buf.fill_diamond(cx, cy - 2.0, 18.0, 18.0, sec, 195);
                buf.stroke_ring(cx, cy - 2.0, 10.0, 2.2, hi, 245);
            }
            ArtSubjectKind::EquipmentSword => {
                buf.draw_line(cx - 22.0, cy + 20.0, cx + 22.0, cy - 22.0, 5.2, hi, 245);
                buf.draw_line(cx - 18.0, cy + 2.0, cx + 2.0, cy + 22.0, 3.8, sec, 235);
                buf.fill_circle(cx - 22.0, cy + 20.0, 3.8, acc, 240);
            }
            ArtSubjectKind::EnchantmentAura => {
                buf.stroke_ring(cx, cy - 2.0, 26.0, 2.0, sec, 200);
                buf.stroke_ring(cx, cy - 2.0, 18.0, 2.6, acc, 230);
                buf.fill_diamond(cx, cy - 2.0, 10.0, 14.0, hi, 235);
            }
            ArtSubjectKind::Preservation
            | ArtSubjectKind::Destruction
            | ArtSubjectKind::Hunt
            | ArtSubjectKind::Erudition
            | ArtSubjectKind::Harmony
            | ArtSubjectKind::Nihility
            | ArtSubjectKind::Abundance
            | ArtSubjectKind::Remembrance
            | ArtSubjectKind::Elation => {
                draw_hsr_path_emblem_rgba8(buf, spec.subject, cx, cy - 2.0, 26.0);
            }
        }
    }

    if layout == CardLayoutMotif::Saga {
        draw_saga_chapter_scroll_motif(buf, x0, y0, y1, spec.seed, acc);
    }
}

/// Compact 3x5 bitmap font covering uppercase ASCII letters, digits, and punctuation.
const fn glyph_3x5(ch: char) -> [u8; 5] {
    match ch {
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b110, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b011, 0b100, 0b101, 0b101, 0b011],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b010],
        'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b111, 0b101, 0b101],
        'N' => [0b101, 0b111, 0b111, 0b111, 0b101],
        'O' => [0b010, 0b101, 0b101, 0b101, 0b010],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b010, 0b101, 0b101, 0b111, 0b011],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b011, 0b100, 0b010, 0b001, 0b110],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b111, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b110, 0b001, 0b010, 0b100, 0b111],
        '3' => [0b110, 0b001, 0b010, 0b001, 0b110],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b110, 0b001, 0b110],
        '6' => [0b011, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b110],
        '/' => [0b001, 0b001, 0b010, 0b100, 0b100],
        '[' => [0b110, 0b100, 0b100, 0b100, 0b110],
        ']' => [0b011, 0b001, 0b001, 0b001, 0b011],
        ':' => [0b000, 0b010, 0b000, 0b010, 0b000],
        '|' => [0b010, 0b010, 0b010, 0b010, 0b010],
        '-' | '\u{2014}' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
        '*' => [0b101, 0b010, 0b111, 0b010, 0b101],
        ',' | '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        '\'' => [0b010, 0b010, 0b000, 0b000, 0b000],
        ' ' => [0b000, 0b000, 0b000, 0b000, 0b000],
        _ => [0b000, 0b000, 0b010, 0b000, 0b000],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(rgb: (f32, f32, f32)) -> f32 {
        0.2126 * rgb.0 + 0.7152 * rgb.1 + 0.0722 * rgb.2
    }

    #[test]
    fn card_face_rgba8_is_deterministic_and_exact_dimensions() {
        let mut input = CardFaceRasterInput::new(
            "Gepard, Shield of Belobog",
            "Legendary Creature \u{2014} Guard",
            "W",
        );
        input.mana_cost = "{2}{W}{W}".to_string();
        input.hsr_path = Some("Preservation".to_string());
        input.power_toughness = Some((3, 5));
        input.is_commander = true;

        let a = render_card_face_rgba8(&input);
        let b = render_card_face_rgba8(&input);
        assert_eq!(a.width, CARD_FACE_WIDTH);
        assert_eq!(a.height, CARD_FACE_HEIGHT);
        assert_eq!(
            a.pixels.len(),
            (CARD_FACE_WIDTH * CARD_FACE_HEIGHT * 4) as usize
        );
        assert_eq!(a, b);
        assert_eq!(a.digest_fnv1a(), b.digest_fnv1a());
    }

    #[test]
    fn all_five_colors_lands_and_creatures_have_distinct_non_blank_contrast() {
        let cases = [
            CardFaceRasterInput::new("Plains", "Basic Land \u{2014} Plains", "W"),
            CardFaceRasterInput::new("Island", "Basic Land \u{2014} Island", "U"),
            CardFaceRasterInput::new("Swamp", "Basic Land \u{2014} Swamp", "B"),
            CardFaceRasterInput::new("Mountain", "Basic Land \u{2014} Mountain", "R"),
            CardFaceRasterInput::new("Forest", "Basic Land \u{2014} Forest", "G"),
            CardFaceRasterInput::new("Command Tower", "Land", "WUBRG"),
            {
                let mut c = CardFaceRasterInput::new("Sol Ring", "Artifact", "C");
                c.mana_cost = "{1}".to_string();
                c
            },
            {
                let mut c = CardFaceRasterInput::new(
                    "Jingliu, Lunar Edge",
                    "Legendary Creature \u{2014} Warrior",
                    "BR",
                );
                c.mana_cost = "{2}{B}{R}".to_string();
                c.hsr_path = Some("Destruction".to_string());
                c.power_toughness = Some((5, 3));
                c.is_legendary = true;
                c
            },
        ];

        let mut digests = std::collections::HashSet::new();
        for card in &cases {
            let buf = render_card_face_rgba8(card);
            assert!(
                digests.insert(buf.digest_fnv1a()),
                "duplicate face digest for {}",
                card.name
            );
            let art = buf.mean_rgb_region(12, 32, 148, 122);
            let banner = buf.mean_rgb_region(12, 12, 148, 25);
            let border = buf.mean_rgb_region(0, 0, 5, 224);
            let contrast = (luma(banner) - luma(border)).abs();
            assert!(
                contrast > 45.0,
                "expected crisp banner/border contrast for {}, got {contrast}",
                card.name
            );
            assert!(
                luma(art) > 15.0 && luma(art) < 245.0,
                "art box for {} looks blank/clipped: {:?}",
                card.name,
                art
            );
        }

        // Verify W/U/B/R/G frame strips have distinct dominant RGB hues.
        let white_frame =
            render_card_face_rgba8(&CardFaceRasterInput::new("Sun Aegis", "Enchantment", "W"))
                .mean_rgb_region(6, 40, 10, 110);
        let blue_frame =
            render_card_face_rgba8(&CardFaceRasterInput::new("Tide Study", "Instant", "U"))
                .mean_rgb_region(6, 40, 10, 110);
        let red_frame =
            render_card_face_rgba8(&CardFaceRasterInput::new("Ember Bolt", "Instant", "R"))
                .mean_rgb_region(6, 40, 10, 110);
        let green_frame =
            render_card_face_rgba8(&CardFaceRasterInput::new("Wild Bloom", "Sorcery", "G"))
                .mean_rgb_region(6, 40, 10, 110);
        let black_frame =
            render_card_face_rgba8(&CardFaceRasterInput::new("Void Tithe", "Sorcery", "B"))
                .mean_rgb_region(6, 40, 10, 110);

        assert!(blue_frame.2 > blue_frame.0 + 30.0);
        assert!(red_frame.0 > red_frame.2 + 40.0);
        assert!(green_frame.1 > green_frame.0 + 25.0);
        assert!(luma(white_frame) > luma(black_frame) + 70.0);
    }

    #[test]
    fn creature_pt_badge_changes_bottom_right_pixels() {
        let base = CardFaceRasterInput::new("Trailblazer", "Creature \u{2014} Scout", "W");
        let mut with_pt = base.clone();
        with_pt.power_toughness = Some((4, 4));
        let a = render_card_face_rgba8(&base);
        let b = render_card_face_rgba8(&with_pt);
        assert_ne!(
            a.mean_rgb_region(116, 198, 150, 214),
            b.mean_rgb_region(116, 198, 150, 214)
        );
    }

    #[test]
    fn foil_metallic_roughness_map_has_higher_metallic_and_lower_roughness() {
        let matte = CardFaceRasterInput::new("Plains", "Basic Land \u{2014} Plains", "W");
        let mut foil = matte.clone();
        foil.is_foil = true;

        let m_buf = render_card_foil_mr_rgba8(&matte);
        let f_buf = render_card_foil_mr_rgba8(&foil);
        assert_eq!(m_buf.width, CARD_FACE_WIDTH);
        assert_eq!(f_buf.height, CARD_FACE_HEIGHT);
        assert_ne!(m_buf, f_buf);

        let m_art = m_buf.mean_rgb_region(14, 34, 146, 120);
        let f_art = f_buf.mean_rgb_region(14, 34, 146, 120);
        // glTF/Bevy channel mapping: G = perceptual roughness, B = metallic.
        assert!(
            f_art.2 > m_art.2 + 100.0,
            "foil metallic B should dominate: {f_art:?} vs {m_art:?}"
        );
        assert!(
            f_art.1 < m_art.1 - 30.0,
            "foil roughness G should be glossier: {f_art:?} vs {m_art:?}"
        );
    }

    #[test]
    fn format_ascii_count_badge_matches_expected_pure_ascii_tiers() {
        let cases = [
            (0, "x0"),
            (1, "x1"),
            (12, "x12"),
            (100, "x100"),
            (999, "x999"),
            (1_000, "x1K"),
            (1_500, "x1.5K"),
            (10_000, "x10K"),
            (999_999, "x999K"),
            (1_000_000, "x1.0M"),
            (1_250_000, "x1.2M"),
            (1_000_000_000, "x1.0B"),
        ];
        for (count, expected) in cases {
            let formatted = format_ascii_count_badge(count);
            assert_eq!(formatted, expected, "count={count}");
            assert!(formatted.is_ascii(), "non-ASCII badge: {formatted:?}");
            assert!(!formatted.contains('\u{00d7}'));
        }
    }

    #[test]
    fn sanitize_ascii_badge_label_replaces_non_ascii_tofu() {
        assert_eq!(sanitize_ascii_badge_label("\u{00d7}12"), "x12");
        assert_eq!(sanitize_ascii_badge_label("\u{2715}10K"), "x10K");
        assert_eq!(sanitize_ascii_badge_label("x1.0M\u{2605}"), "x1.0M");
        assert!(sanitize_ascii_badge_label("\u{00d7}1.5M").is_ascii());
    }

    #[test]
    fn count_badge_bakes_deterministically_onto_160x224_with_distinct_checksums() {
        let token = CardFaceRasterInput::new("Goblin Token", "Creature - Goblin", "R");
        let base = render_card_face_rgba8(&token);
        let one = render_card_face_with_count_rgba8(&token, 1);
        let hundred_a = render_card_face_with_count_rgba8(&token, 100);
        let hundred_b = render_card_face_with_count_rgba8(&token, 100);
        let ten_k = render_card_face_with_count_rgba8(&token, 10_000);
        let one_m = render_card_face_with_count_rgba8(&token, 1_000_000);

        assert_eq!(one.width, CARD_FACE_WIDTH);
        assert_eq!(one.height, CARD_FACE_HEIGHT);
        assert_eq!(base.digest_fnv1a(), one.digest_fnv1a());
        assert_eq!(hundred_a, hundred_b);
        assert_eq!(hundred_a.digest_fnv1a(), hundred_b.digest_fnv1a());

        // Badge pill occupies top-left of art window and produces distinct digests per tier.
        let base_region = base.mean_rgb_region(13, 33, 46, 46);
        let hundred_region = hundred_a.mean_rgb_region(13, 33, 46, 46);
        assert_ne!(base_region, hundred_region);

        let digests = [
            one.digest_fnv1a(),
            hundred_a.digest_fnv1a(),
            ten_k.digest_fnv1a(),
            one_m.digest_fnv1a(),
        ];
        let unique: std::collections::HashSet<u64> = digests.into_iter().collect();
        assert_eq!(
            unique.len(),
            4,
            "expected distinct FNV-1a checksums across count tiers"
        );
    }

    #[test]
    fn layout_motif_inference_covers_all_six_variants() {
        assert_eq!(
            infer_layout_motif(&CardFaceRasterInput::new(
                "Plains",
                "Basic Land - Plains",
                "W"
            )),
            CardLayoutMotif::Standard
        );
        assert_eq!(
            infer_layout_motif(&CardFaceRasterInput::new("Sol Ring", "Artifact", "C")),
            CardLayoutMotif::Artifact
        );
        assert_eq!(
            infer_layout_motif(&CardFaceRasterInput::new(
                "Welt, Astral Anchor",
                "Legendary Planeswalker - Welt",
                "UB"
            )),
            CardLayoutMotif::Planeswalker
        );
        assert_eq!(
            infer_layout_motif(&CardFaceRasterInput::new(
                "Astral Chronicle",
                "Enchantment - Saga",
                "WU"
            )),
            CardLayoutMotif::Saga
        );
        assert_eq!(
            infer_layout_motif(&CardFaceRasterInput::new(
                "Firefly [F]",
                "Legendary Creature - Pilot",
                "RW"
            )),
            CardLayoutMotif::DoubleFacedFront
        );
        assert_eq!(
            infer_layout_motif(&CardFaceRasterInput::new(
                "SAM (Back)",
                "Legendary Artifact Creature - Armor",
                "RW"
            )),
            CardLayoutMotif::DoubleFacedBack
        );
    }

    #[test]
    fn all_layout_motifs_render_distinct_non_blank_deterministic_rgba8() {
        let base = CardFaceRasterInput::new("Astral Motif Study", "Creature - Study", "WU");
        let mut digests = std::collections::HashSet::new();

        for motif in CardLayoutMotif::ALL {
            let a = render_card_face_with_layout_rgba8(&base, motif);
            let b = render_card_face_with_layout_rgba8(&base, motif);
            assert_eq!(a.width, CARD_FACE_WIDTH);
            assert_eq!(a.height, CARD_FACE_HEIGHT);
            assert_eq!(a, b, "non-deterministic RGBA8 for motif {:?}", motif);
            assert!(
                digests.insert(a.digest_fnv1a()),
                "duplicate digest for motif {:?}",
                motif
            );
            let art = a.mean_rgb_region(12, 32, 148, 122);
            let art_luma = luma(art);
            assert!(
                art_luma > 15.0 && art_luma < 245.0,
                "art region blank/clipped for {:?}: {:?}",
                motif,
                art
            );
            if let Some(tag) = motif.badge_tag() {
                assert!(tag.is_ascii(), "non-ASCII DFC badge tag: {tag:?}");
                assert!(tag == "[F]" || tag == "[B]");
            }
        }
        assert_eq!(digests.len(), CardLayoutMotif::ALL.len());

        // DFC front vs back corner badge pixels must differ clearly.
        let front = render_card_face_with_layout_rgba8(&base, CardLayoutMotif::DoubleFacedFront);
        let back = render_card_face_with_layout_rgba8(&base, CardLayoutMotif::DoubleFacedBack);
        assert_ne!(
            front.mean_rgb_region(115, 33, 147, 45),
            back.mean_rgb_region(115, 33, 147, 45),
            "expected distinct DFC front/back sun/moon badge pixels"
        );
        // Planeswalker without P/T renders bottom-right loyalty crest shield.
        let pw = render_card_face_with_layout_rgba8(&base, CardLayoutMotif::Planeswalker);
        let std_card = render_card_face_with_layout_rgba8(&base, CardLayoutMotif::Standard);
        assert_ne!(
            pw.mean_rgb_region(118, 194, 150, 217),
            std_card.mean_rgb_region(118, 194, 150, 217),
            "expected Planeswalker loyalty crest shield in bottom-right"
        );
        // Saga left scroll band differs distinctly from Standard left art half.
        let saga = render_card_face_with_layout_rgba8(&base, CardLayoutMotif::Saga);
        assert_ne!(
            saga.mean_rgb_region(15, 38, 66, 118),
            std_card.mean_rgb_region(15, 38, 66, 118),
            "expected Saga vertical scroll bands on left half of art box"
        );
    }

    #[test]
    fn all_eight_hsr_path_emblems_render_distinct_signature_palettes() {
        assert_eq!(EIGHT_HSR_PATHS.len(), 8);
        let mut digests = std::collections::HashSet::new();
        let mut card_digests = std::collections::HashSet::new();

        for path in EIGHT_HSR_PATHS {
            let pal = hsr_path_emblem_palette(path)
                .unwrap_or_else(|| panic!("missing emblem palette for {:?}", path));
            let a = render_hsr_path_emblem_rgba8(path, 48);
            let b = render_hsr_path_emblem_rgba8(path, 48);
            assert_eq!(a.width, 48);
            assert_eq!(a.height, 48);
            assert_eq!(a, b, "non-deterministic emblem for {:?}", path);
            assert!(
                digests.insert(a.digest_fnv1a()),
                "duplicate emblem digest for {:?}",
                path
            );

            // Check emblem center is non-blank and visually distinct from dark background.
            let center = a.mean_rgb_region(10, 10, 38, 38);
            assert!(
                luma(center) > 25.0 && luma(center) < 250.0,
                "emblem {:?} looks blank/clipped: {:?}",
                path,
                center
            );

            // Check full card face with this HSR Path bakes a distinct bottom-left medallion.
            let mut card = CardFaceRasterInput::new("Path Bearer", "Legendary Creature", "C");
            card.hsr_path = Some(path.label().to_string());
            let card_buf = render_card_face_rgba8(&card);
            assert!(
                card_digests.insert(card_buf.digest_fnv1a()),
                "duplicate card face digest for Path {:?}",
                path
            );
            let medallion = card_buf.mean_rgb_region(14, 105, 31, 122);
            let bare_card = render_card_face_rgba8(&CardFaceRasterInput::new(
                "Path Bearer",
                "Legendary Creature",
                "C",
            ));
            assert_ne!(
                medallion,
                bare_card.mean_rgb_region(14, 105, 31, 122),
                "expected bottom-left Path medallion for {:?}",
                path
            );
            assert_ne!(pal.primary, pal.dark);
        }
        assert_eq!(digests.len(), 8);
        assert_eq!(card_digests.len(), 8);
    }

    #[test]
    fn dfc_badge_and_path_labels_are_pure_ascii_with_zero_tofu() {
        for motif in CardLayoutMotif::ALL {
            if let Some(tag) = motif.badge_tag() {
                assert!(tag.is_ascii());
                assert!(tag.chars().all(|c| c.is_ascii_graphic()));
                assert_eq!(sanitize_ascii_badge_label(tag), tag);
            }
        }
        for path in EIGHT_HSR_PATHS {
            assert!(path.label().is_ascii());
            assert!(path.key().is_ascii());
        }
        // Brackets used by [F]/[B] must produce distinct non-dot bitmaps.
        assert_ne!(glyph_3x5('['), glyph_3x5('\u{2605}'));
        assert_ne!(glyph_3x5(']'), glyph_3x5('\u{2605}'));
        assert_ne!(glyph_3x5('['), glyph_3x5(']'));
    }
}
