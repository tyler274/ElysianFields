//! Data model, palette math, and deterministic card-to-art-spec resolver.

use serde::{Deserialize, Serialize};

use crate::fnv1a_64;

/// Core procedural subject motifs covering staple lands, spells, artifacts,
/// and all nine canonical HSR Paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArtSubjectKind {
    // Basic & staple lands
    Plains,
    Island,
    Swamp,
    Mountain,
    Forest,
    CommandTower,
    DualOrSanctuaryLand,
    // Iconic artifacts & spells
    SolRing,
    InstantBurst,
    SorceryRitual,
    EquipmentSword,
    EnchantmentAura,
    // Nine HSR Path motifs
    Preservation,
    Destruction,
    Hunt,
    Erudition,
    Harmony,
    Nihility,
    Abundance,
    Remembrance,
    Elation,
}

impl ArtSubjectKind {
    /// Complete ordered list of all 21 procedural subject motifs.
    pub const ALL: [Self; 21] = [
        Self::Plains,
        Self::Island,
        Self::Swamp,
        Self::Mountain,
        Self::Forest,
        Self::CommandTower,
        Self::DualOrSanctuaryLand,
        Self::SolRing,
        Self::InstantBurst,
        Self::SorceryRitual,
        Self::EquipmentSword,
        Self::EnchantmentAura,
        Self::Preservation,
        Self::Destruction,
        Self::Hunt,
        Self::Erudition,
        Self::Harmony,
        Self::Nihility,
        Self::Abundance,
        Self::Remembrance,
        Self::Elation,
    ];

    /// Ordered list of the nine HSR Path motifs.
    pub const HSR_PATHS: [Self; 9] = [
        Self::Preservation,
        Self::Destruction,
        Self::Hunt,
        Self::Erudition,
        Self::Harmony,
        Self::Nihility,
        Self::Abundance,
        Self::Remembrance,
        Self::Elation,
    ];

    /// Stable machine key emitted in SVG `data-subject` attributes.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Plains => "plains",
            Self::Island => "island",
            Self::Swamp => "swamp",
            Self::Mountain => "mountain",
            Self::Forest => "forest",
            Self::CommandTower => "command-tower",
            Self::DualOrSanctuaryLand => "dual-sanctuary-land",
            Self::SolRing => "sol-ring",
            Self::InstantBurst => "instant-burst",
            Self::SorceryRitual => "sorcery-ritual",
            Self::EquipmentSword => "equipment-sword",
            Self::EnchantmentAura => "enchantment-aura",
            Self::Preservation => "preservation",
            Self::Destruction => "destruction",
            Self::Hunt => "hunt",
            Self::Erudition => "erudition",
            Self::Harmony => "harmony",
            Self::Nihility => "nihility",
            Self::Abundance => "abundance",
            Self::Remembrance => "remembrance",
            Self::Elation => "elation",
        }
    }

    /// Human-readable label for showcase and diagnostic output.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Plains => "Plains",
            Self::Island => "Island",
            Self::Swamp => "Swamp",
            Self::Mountain => "Mountain",
            Self::Forest => "Forest",
            Self::CommandTower => "Command Tower",
            Self::DualOrSanctuaryLand => "Dual / Sanctuary Land",
            Self::SolRing => "Sol Ring / Mana Rock",
            Self::InstantBurst => "Instant Burst",
            Self::SorceryRitual => "Sorcery Ritual",
            Self::EquipmentSword => "Equipment Blade",
            Self::EnchantmentAura => "Enchantment Aura",
            Self::Preservation => "Preservation",
            Self::Destruction => "Destruction",
            Self::Hunt => "The Hunt",
            Self::Erudition => "Erudition",
            Self::Harmony => "Harmony",
            Self::Nihility => "Nihility",
            Self::Abundance => "Abundance",
            Self::Remembrance => "Remembrance",
            Self::Elation => "Elation",
        }
    }
}

/// Six iconic planetary backdrops layered behind every procedural subject motif.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PlanetaryBackdrop {
    HertaSpaceStation,
    BelobogJarilo,
    XianzhouLuofu,
    PenaconyReverie,
    AmphoreusFlame,
    AstralCosmos,
}

impl PlanetaryBackdrop {
    /// Complete ordered list of all 6 planetary backdrops.
    pub const ALL: [Self; 6] = [
        Self::HertaSpaceStation,
        Self::BelobogJarilo,
        Self::XianzhouLuofu,
        Self::PenaconyReverie,
        Self::AmphoreusFlame,
        Self::AstralCosmos,
    ];

    /// Stable machine key emitted in SVG `data-backdrop` attributes.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "herta-space-station",
            Self::BelobogJarilo => "belobog-jarilo",
            Self::XianzhouLuofu => "xianzhou-luofu",
            Self::PenaconyReverie => "penacony-reverie",
            Self::AmphoreusFlame => "amphoreus-flame",
            Self::AstralCosmos => "astral-cosmos",
        }
    }

    /// Human-readable display label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HertaSpaceStation => "Herta Space Station",
            Self::BelobogJarilo => "Belobog / Jarilo-VI",
            Self::XianzhouLuofu => "Xianzhou Luofu",
            Self::PenaconyReverie => "Penacony Reverie",
            Self::AmphoreusFlame => "Amphoreus Flame",
            Self::AstralCosmos => "Astral Cosmos",
        }
    }
}

/// Compact RGB color helper producing lowercase `#rrggbb` SVG hex strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    /// Constructs an RGB8 color.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Formats the color as lowercase `#rrggbb`.
    #[must_use]
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    /// Applies a deterministic signed per-channel shift clamped to `0..=255`.
    #[must_use]
    pub const fn shift(self, dr: i16, dg: i16, db: i16) -> Self {
        const fn clamp_add(base: u8, delta: i16) -> u8 {
            let v = (base as i16).saturating_add(delta);
            if v < 0 {
                0
            } else if v > 255 {
                255
            } else {
                v as u8
            }
        }
        Self {
            r: clamp_add(self.r, dr),
            g: clamp_add(self.g, dg),
            b: clamp_add(self.b, db),
        }
    }

    /// Linearly blends `self` toward `other` by `num / den`.
    #[must_use]
    pub const fn mix(self, other: Self, num: u16, den: u16) -> Self {
        const fn lerp(a: u8, b: u8, n: u32, d: u32) -> u8 {
            ((a as u32 * (d - n) + b as u32 * n + d / 2) / d) as u8
        }
        let d = if den == 0 { 1 } else { den as u32 };
        let n = if num as u32 > d { d } else { num as u32 };
        Self {
            r: lerp(self.r, other.r, n, d),
            g: lerp(self.g, other.g, n, d),
            b: lerp(self.b, other.b, n, d),
        }
    }
}

/// Complete layered color palette resolved for a single card art illustration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtPalette {
    pub sky_top: Rgb8,
    pub sky_bottom: Rgb8,
    pub nebula: Rgb8,
    pub horizon: Rgb8,
    pub accent: Rgb8,
    pub secondary: Rgb8,
    pub silhouette: Rgb8,
    pub highlight: Rgb8,
}

/// Deterministic art generation specification derived from a card's metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardArtSpec {
    pub name: String,
    pub typeline: String,
    pub color_identity: String,
    pub hsr_path: Option<String>,
    pub subject: ArtSubjectKind,
    pub backdrop: PlanetaryBackdrop,
    pub palette: ArtPalette,
    pub seed: u64,
    pub digest_fnv1a: u64,
    pub nebula_shift: i16,
    pub star_count: u8,
    pub ridge_seed: u32,
    pub accent_angle_deg: i16,
}

impl CardArtSpec {
    /// Builds a spec explicitly for a chosen subject, backdrop, and deterministic seed.
    /// Useful for gallery sweeps, previews, and tests.
    #[must_use]
    pub fn from_parts(
        name: &str,
        typeline: &str,
        color_identity: &str,
        hsr_path: Option<&str>,
        subject: ArtSubjectKind,
        backdrop: PlanetaryBackdrop,
        seed: u64,
    ) -> Self {
        let mut palette = base_palette(subject);
        let backdrop_tint = backdrop_sky_tint(backdrop);
        let dr = ((seed & 0x1f) as i16) - 16;
        let dg = (((seed >> 5) & 0x1f) as i16) - 16;
        let db = (((seed >> 10) & 0x1f) as i16) - 16;
        let nebula_shift = (((seed >> 15) & 0x3f) as i16) - 32;

        palette.sky_top = palette
            .sky_top
            .mix(backdrop_tint, 1, 3)
            .shift(dr / 2, dg / 2, db / 2);
        palette.nebula = palette
            .nebula
            .shift(nebula_shift, -nebula_shift / 2, db + dr / 2);
        palette.accent = palette.accent.shift(dr / 2, dg / 2, db / 2);

        let star_count = 8 + ((seed >> 21) % 7) as u8; // 8..=14 crisp stars
        let ridge_seed = (seed >> 24) as u32;
        let accent_angle_deg = (((seed >> 40) % 25) as i16) - 12;

        let canonical = format!(
            "{name}|{typeline}|{color_identity}|{}|{}|{}|{seed:016x}|{nebula_shift}|{star_count}|{ridge_seed}|{accent_angle_deg}",
            hsr_path.unwrap_or(""),
            subject.key(),
            backdrop.key()
        );
        let digest_fnv1a = fnv1a_64(canonical.as_bytes());

        Self {
            name: name.to_string(),
            typeline: typeline.to_string(),
            color_identity: color_identity.to_string(),
            hsr_path: hsr_path.map(str::to_string),
            subject,
            backdrop,
            palette,
            seed,
            digest_fnv1a,
            nebula_shift,
            star_count,
            ridge_seed,
            accent_angle_deg,
        }
    }
}

/// Deterministically resolves a rich [`CardArtSpec`] from card metadata.
///
/// Every unique card name produces a distinct seed, subtle nebula hue shift,
/// starfield layout, mountain ridge profile, and accent orientation.
#[must_use]
pub fn art_spec_for_card(
    name: &str,
    typeline: &str,
    color_identity: &str,
    hsr_path: Option<&str>,
) -> CardArtSpec {
    let seed_input = format!(
        "{name}|{typeline}|{color_identity}|{}",
        hsr_path.unwrap_or("")
    );
    let seed = fnv1a_64(seed_input.as_bytes());
    let subject = resolve_subject(name, typeline, color_identity, hsr_path, seed);
    let backdrop = resolve_backdrop(name, typeline, hsr_path, subject, seed);
    CardArtSpec::from_parts(
        name,
        typeline,
        color_identity,
        hsr_path,
        subject,
        backdrop,
        seed,
    )
}

fn match_hsr_path(text: &str) -> Option<ArtSubjectKind> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("preservation") {
        Some(ArtSubjectKind::Preservation)
    } else if lower.contains("destruction") {
        Some(ArtSubjectKind::Destruction)
    } else if lower.contains("the hunt") || lower.contains("hunt") {
        Some(ArtSubjectKind::Hunt)
    } else if lower.contains("erudition") {
        Some(ArtSubjectKind::Erudition)
    } else if lower.contains("harmony") {
        Some(ArtSubjectKind::Harmony)
    } else if lower.contains("nihility") {
        Some(ArtSubjectKind::Nihility)
    } else if lower.contains("abundance") {
        Some(ArtSubjectKind::Abundance)
    } else if lower.contains("remembrance") {
        Some(ArtSubjectKind::Remembrance)
    } else if lower.contains("elation") {
        Some(ArtSubjectKind::Elation)
    } else {
        None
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

fn basic_land_for_color(ch: char) -> ArtSubjectKind {
    match ch {
        'W' => ArtSubjectKind::Plains,
        'U' => ArtSubjectKind::Island,
        'B' => ArtSubjectKind::Swamp,
        'R' => ArtSubjectKind::Mountain,
        'G' => ArtSubjectKind::Forest,
        _ => ArtSubjectKind::CommandTower,
    }
}

fn resolve_subject(
    name: &str,
    typeline: &str,
    color_identity: &str,
    hsr_path: Option<&str>,
    seed: u64,
) -> ArtSubjectKind {
    let name_l = name.to_ascii_lowercase();
    let type_l = typeline.to_ascii_lowercase();
    let colors = color_letters(color_identity);

    // 1. Canonical basic & staple lands.
    if name_l == "plains" || name_l.starts_with("snow-covered plains") {
        return ArtSubjectKind::Plains;
    }
    if name_l == "island" || name_l.starts_with("snow-covered island") {
        return ArtSubjectKind::Island;
    }
    if name_l == "swamp" || name_l.starts_with("snow-covered swamp") {
        return ArtSubjectKind::Swamp;
    }
    if name_l == "mountain" || name_l.starts_with("snow-covered mountain") {
        return ArtSubjectKind::Mountain;
    }
    if name_l == "forest" || name_l.starts_with("snow-covered forest") {
        return ArtSubjectKind::Forest;
    }
    if name_l.contains("command tower") || name_l.contains("astral beacon") {
        return ArtSubjectKind::CommandTower;
    }

    // 2. Iconic mana rocks & artifacts.
    if name_l.contains("sol ring")
        || name_l.contains("arcane signet")
        || name_l.contains("mana crypt")
        || name_l.contains("mana vault")
        || name_l.contains("talisman")
        || name_l.contains("signet")
        || name_l.contains("lantern")
        || name_l.contains("mox")
    {
        return ArtSubjectKind::SolRing;
    }

    // 3. Explicit HSR Path override for commanders, characters, and path cards.
    if let Some(path_str) = hsr_path
        && let Some(path_subject) = match_hsr_path(path_str)
    {
        return path_subject;
    }

    // 4. Lands by typeline and name cues.
    if type_l.contains("land") {
        if colors.len() >= 2
            || name_l.contains("sanctuary")
            || name_l.contains("shrine")
            || name_l.contains("temple")
            || name_l.contains("fountain")
            || name_l.contains("pool")
            || name_l.contains("garden")
            || name_l.contains("foundry")
            || name_l.contains("vents")
            || name_l.contains("crypt")
            || name_l.contains("tomb")
            || name_l.contains("grave")
            || name_l.contains("grounds")
            || name_l.contains("gate")
            || name_l.contains("triome")
            || name_l.contains("dual")
        {
            return ArtSubjectKind::DualOrSanctuaryLand;
        }
        if name_l.contains("tower") || name_l.contains("citadel") || name_l.contains("spire") {
            return ArtSubjectKind::CommandTower;
        }
        if colors.len() == 1 {
            return basic_land_for_color(colors[0]);
        }
        return ArtSubjectKind::CommandTower;
    }

    // 5. Iconic spell and permanent classes.
    if type_l.contains("equipment")
        || (type_l.contains("artifact")
            && (name_l.contains("sword")
                || name_l.contains("blade")
                || name_l.contains("lance")
                || name_l.contains("spear")
                || name_l.contains("hammer")
                || name_l.contains("scythe")))
    {
        return ArtSubjectKind::EquipmentSword;
    }
    if type_l.contains("enchantment") || type_l.contains("aura") {
        return ArtSubjectKind::EnchantmentAura;
    }
    if type_l.contains("instant") {
        return ArtSubjectKind::InstantBurst;
    }
    if type_l.contains("sorcery") {
        return ArtSubjectKind::SorceryRitual;
    }
    if type_l.contains("artifact") {
        return ArtSubjectKind::SolRing;
    }

    // 6. Infer HSR Path from name/typeline when omitted.
    if let Some(p) = match_hsr_path(&name_l).or_else(|| match_hsr_path(&type_l)) {
        return p;
    }

    // 7. Deterministic fallback into the 9 HSR Paths biased by color identity.
    match colors.first().copied() {
        Some('W') => {
            if seed.is_multiple_of(2) {
                ArtSubjectKind::Preservation
            } else {
                ArtSubjectKind::Harmony
            }
        }
        Some('U') => {
            if seed.is_multiple_of(2) {
                ArtSubjectKind::Erudition
            } else {
                ArtSubjectKind::Remembrance
            }
        }
        Some('B') => ArtSubjectKind::Nihility,
        Some('R') => {
            if seed.is_multiple_of(2) {
                ArtSubjectKind::Destruction
            } else {
                ArtSubjectKind::Elation
            }
        }
        Some('G') => {
            if seed.is_multiple_of(2) {
                ArtSubjectKind::Abundance
            } else {
                ArtSubjectKind::Hunt
            }
        }
        _ => ArtSubjectKind::HSR_PATHS[(seed as usize) % ArtSubjectKind::HSR_PATHS.len()],
    }
}

fn resolve_backdrop(
    name: &str,
    typeline: &str,
    hsr_path: Option<&str>,
    subject: ArtSubjectKind,
    seed: u64,
) -> PlanetaryBackdrop {
    let combined = format!("{name} {typeline} {}", hsr_path.unwrap_or("")).to_ascii_lowercase();
    if combined.contains("herta")
        || combined.contains("station")
        || combined.contains("curio")
        || combined.contains("simulated")
        || combined.contains("astrolabe")
    {
        return PlanetaryBackdrop::HertaSpaceStation;
    }
    if combined.contains("belobog")
        || combined.contains("jarilo")
        || combined.contains("silvermane")
        || combined.contains("underworld")
        || combined.contains("frost")
        || combined.contains("snow")
        || combined.contains("plains")
    {
        return PlanetaryBackdrop::BelobogJarilo;
    }
    if combined.contains("xianzhou")
        || combined.contains("luofu")
        || combined.contains("arbor")
        || combined.contains("ambrosial")
        || combined.contains("cloud")
        || combined.contains("divination")
    {
        return PlanetaryBackdrop::XianzhouLuofu;
    }
    if combined.contains("penacony")
        || combined.contains("reverie")
        || combined.contains("dream")
        || combined.contains("clock")
        || combined.contains("theater")
        || combined.contains("festival")
    {
        return PlanetaryBackdrop::PenaconyReverie;
    }
    if combined.contains("amphoreus")
        || combined.contains("flame")
        || combined.contains("chrysos")
        || combined.contains("titan")
        || combined.contains("dawn")
        || combined.contains("mountain")
    {
        return PlanetaryBackdrop::AmphoreusFlame;
    }
    if combined.contains("astral")
        || combined.contains("express")
        || combined.contains("cosmos")
        || combined.contains("command tower")
        || combined.contains("sol ring")
    {
        return PlanetaryBackdrop::AstralCosmos;
    }

    match subject {
        ArtSubjectKind::Plains | ArtSubjectKind::Preservation => PlanetaryBackdrop::BelobogJarilo,
        ArtSubjectKind::Forest | ArtSubjectKind::Abundance | ArtSubjectKind::Hunt => {
            PlanetaryBackdrop::XianzhouLuofu
        }
        ArtSubjectKind::Harmony | ArtSubjectKind::Elation => PlanetaryBackdrop::PenaconyReverie,
        ArtSubjectKind::Erudition | ArtSubjectKind::Remembrance => {
            PlanetaryBackdrop::HertaSpaceStation
        }
        ArtSubjectKind::Mountain | ArtSubjectKind::Destruction => PlanetaryBackdrop::AmphoreusFlame,
        ArtSubjectKind::CommandTower | ArtSubjectKind::SolRing | ArtSubjectKind::Nihility => {
            PlanetaryBackdrop::AstralCosmos
        }
        _ => PlanetaryBackdrop::ALL[((seed >> 8) as usize) % PlanetaryBackdrop::ALL.len()],
    }
}

const fn backdrop_sky_tint(backdrop: PlanetaryBackdrop) -> Rgb8 {
    match backdrop {
        PlanetaryBackdrop::HertaSpaceStation => Rgb8::new(26, 42, 78),
        PlanetaryBackdrop::BelobogJarilo => Rgb8::new(66, 56, 44),
        PlanetaryBackdrop::XianzhouLuofu => Rgb8::new(24, 58, 56),
        PlanetaryBackdrop::PenaconyReverie => Rgb8::new(56, 26, 78),
        PlanetaryBackdrop::AmphoreusFlame => Rgb8::new(78, 30, 26),
        PlanetaryBackdrop::AstralCosmos => Rgb8::new(14, 18, 44),
    }
}

/// Curated jewel-tone high-contrast palettes for each of the 21 motifs.
const fn base_palette(subject: ArtSubjectKind) -> ArtPalette {
    match subject {
        ArtSubjectKind::Plains => ArtPalette {
            sky_top: Rgb8::new(42, 56, 86),
            sky_bottom: Rgb8::new(236, 198, 128),
            nebula: Rgb8::new(255, 226, 158),
            horizon: Rgb8::new(194, 150, 82),
            accent: Rgb8::new(250, 214, 118),
            secondary: Rgb8::new(255, 245, 208),
            silhouette: Rgb8::new(58, 44, 30),
            highlight: Rgb8::new(255, 250, 228),
        },
        ArtSubjectKind::Island => ArtPalette {
            sky_top: Rgb8::new(12, 34, 74),
            sky_bottom: Rgb8::new(48, 126, 196),
            nebula: Rgb8::new(82, 194, 248),
            horizon: Rgb8::new(28, 92, 152),
            accent: Rgb8::new(112, 220, 255),
            secondary: Rgb8::new(208, 246, 255),
            silhouette: Rgb8::new(14, 36, 62),
            highlight: Rgb8::new(224, 250, 255),
        },
        ArtSubjectKind::Swamp => ArtPalette {
            sky_top: Rgb8::new(20, 12, 34),
            sky_bottom: Rgb8::new(84, 52, 112),
            nebula: Rgb8::new(142, 86, 190),
            horizon: Rgb8::new(46, 30, 62),
            accent: Rgb8::new(186, 128, 232),
            secondary: Rgb8::new(128, 214, 184),
            silhouette: Rgb8::new(16, 12, 24),
            highlight: Rgb8::new(228, 204, 250),
        },
        ArtSubjectKind::Mountain => ArtPalette {
            sky_top: Rgb8::new(48, 14, 24),
            sky_bottom: Rgb8::new(206, 78, 48),
            nebula: Rgb8::new(252, 134, 72),
            horizon: Rgb8::new(136, 38, 30),
            accent: Rgb8::new(255, 168, 86),
            secondary: Rgb8::new(255, 96, 68),
            silhouette: Rgb8::new(34, 14, 18),
            highlight: Rgb8::new(255, 224, 168),
        },
        ArtSubjectKind::Forest => ArtPalette {
            sky_top: Rgb8::new(12, 42, 38),
            sky_bottom: Rgb8::new(56, 148, 98),
            nebula: Rgb8::new(122, 224, 152),
            horizon: Rgb8::new(32, 92, 62),
            accent: Rgb8::new(142, 238, 134),
            secondary: Rgb8::new(238, 228, 146),
            silhouette: Rgb8::new(14, 34, 26),
            highlight: Rgb8::new(222, 255, 210),
        },
        ArtSubjectKind::CommandTower => ArtPalette {
            sky_top: Rgb8::new(14, 18, 46),
            sky_bottom: Rgb8::new(72, 62, 136),
            nebula: Rgb8::new(138, 188, 255),
            horizon: Rgb8::new(44, 46, 98),
            accent: Rgb8::new(250, 214, 118),
            secondary: Rgb8::new(148, 222, 255),
            silhouette: Rgb8::new(18, 22, 44),
            highlight: Rgb8::new(255, 248, 220),
        },
        ArtSubjectKind::DualOrSanctuaryLand => ArtPalette {
            sky_top: Rgb8::new(20, 44, 78),
            sky_bottom: Rgb8::new(184, 128, 96),
            nebula: Rgb8::new(126, 212, 242),
            horizon: Rgb8::new(108, 86, 118),
            accent: Rgb8::new(248, 206, 122),
            secondary: Rgb8::new(118, 226, 232),
            silhouette: Rgb8::new(22, 28, 44),
            highlight: Rgb8::new(252, 246, 232),
        },
        ArtSubjectKind::SolRing => ArtPalette {
            sky_top: Rgb8::new(16, 18, 38),
            sky_bottom: Rgb8::new(72, 54, 34),
            nebula: Rgb8::new(248, 184, 72),
            horizon: Rgb8::new(48, 38, 32),
            accent: Rgb8::new(255, 210, 88),
            secondary: Rgb8::new(255, 136, 52),
            silhouette: Rgb8::new(22, 20, 28),
            highlight: Rgb8::new(255, 248, 202),
        },
        ArtSubjectKind::InstantBurst => ArtPalette {
            sky_top: Rgb8::new(14, 24, 62),
            sky_bottom: Rgb8::new(56, 108, 198),
            nebula: Rgb8::new(112, 224, 255),
            horizon: Rgb8::new(34, 64, 128),
            accent: Rgb8::new(148, 244, 255),
            secondary: Rgb8::new(255, 228, 122),
            silhouette: Rgb8::new(16, 24, 52),
            highlight: Rgb8::new(242, 252, 255),
        },
        ArtSubjectKind::SorceryRitual => ArtPalette {
            sky_top: Rgb8::new(30, 14, 58),
            sky_bottom: Rgb8::new(124, 48, 144),
            nebula: Rgb8::new(212, 102, 232),
            horizon: Rgb8::new(68, 28, 86),
            accent: Rgb8::new(248, 164, 255),
            secondary: Rgb8::new(255, 206, 114),
            silhouette: Rgb8::new(24, 12, 42),
            highlight: Rgb8::new(255, 232, 255),
        },
        ArtSubjectKind::EquipmentSword => ArtPalette {
            sky_top: Rgb8::new(22, 28, 42),
            sky_bottom: Rgb8::new(98, 112, 134),
            nebula: Rgb8::new(188, 212, 242),
            horizon: Rgb8::new(54, 62, 78),
            accent: Rgb8::new(236, 244, 252),
            secondary: Rgb8::new(244, 188, 92),
            silhouette: Rgb8::new(24, 28, 38),
            highlight: Rgb8::new(255, 255, 255),
        },
        ArtSubjectKind::EnchantmentAura => ArtPalette {
            sky_top: Rgb8::new(18, 34, 62),
            sky_bottom: Rgb8::new(82, 148, 168),
            nebula: Rgb8::new(166, 134, 248),
            horizon: Rgb8::new(48, 92, 116),
            accent: Rgb8::new(152, 242, 232),
            secondary: Rgb8::new(236, 178, 255),
            silhouette: Rgb8::new(18, 30, 52),
            highlight: Rgb8::new(238, 255, 250),
        },
        ArtSubjectKind::Preservation => ArtPalette {
            sky_top: Rgb8::new(44, 30, 14),
            sky_bottom: Rgb8::new(186, 132, 48),
            nebula: Rgb8::new(255, 204, 96),
            horizon: Rgb8::new(118, 78, 28),
            accent: Rgb8::new(255, 218, 108),
            secondary: Rgb8::new(255, 246, 202),
            silhouette: Rgb8::new(38, 26, 12),
            highlight: Rgb8::new(255, 250, 224),
        },
        ArtSubjectKind::Destruction => ArtPalette {
            sky_top: Rgb8::new(46, 10, 16),
            sky_bottom: Rgb8::new(178, 42, 34),
            nebula: Rgb8::new(255, 104, 64),
            horizon: Rgb8::new(108, 24, 22),
            accent: Rgb8::new(255, 92, 72),
            secondary: Rgb8::new(255, 198, 96),
            silhouette: Rgb8::new(28, 10, 12),
            highlight: Rgb8::new(255, 230, 186),
        },
        ArtSubjectKind::Hunt => ArtPalette {
            sky_top: Rgb8::new(8, 34, 52),
            sky_bottom: Rgb8::new(32, 138, 158),
            nebula: Rgb8::new(72, 224, 242),
            horizon: Rgb8::new(18, 86, 106),
            accent: Rgb8::new(98, 246, 255),
            secondary: Rgb8::new(210, 250, 255),
            silhouette: Rgb8::new(10, 28, 40),
            highlight: Rgb8::new(236, 255, 255),
        },
        ArtSubjectKind::Erudition => ArtPalette {
            sky_top: Rgb8::new(18, 26, 56),
            sky_bottom: Rgb8::new(88, 96, 148),
            nebula: Rgb8::new(242, 196, 102),
            horizon: Rgb8::new(48, 52, 92),
            accent: Rgb8::new(250, 212, 108),
            secondary: Rgb8::new(138, 206, 255),
            silhouette: Rgb8::new(18, 22, 42),
            highlight: Rgb8::new(255, 246, 212),
        },
        ArtSubjectKind::Harmony => ArtPalette {
            sky_top: Rgb8::new(42, 16, 68),
            sky_bottom: Rgb8::new(146, 78, 184),
            nebula: Rgb8::new(226, 132, 244),
            horizon: Rgb8::new(86, 42, 122),
            accent: Rgb8::new(244, 178, 255),
            secondary: Rgb8::new(255, 218, 136),
            silhouette: Rgb8::new(32, 14, 52),
            highlight: Rgb8::new(255, 238, 255),
        },
        ArtSubjectKind::Nihility => ArtPalette {
            sky_top: Rgb8::new(10, 8, 20),
            sky_bottom: Rgb8::new(48, 24, 72),
            nebula: Rgb8::new(124, 58, 184),
            horizon: Rgb8::new(24, 14, 38),
            accent: Rgb8::new(178, 106, 255),
            secondary: Rgb8::new(255, 118, 178),
            silhouette: Rgb8::new(6, 4, 12),
            highlight: Rgb8::new(236, 204, 255),
        },
        ArtSubjectKind::Abundance => ArtPalette {
            sky_top: Rgb8::new(10, 46, 40),
            sky_bottom: Rgb8::new(54, 158, 122),
            nebula: Rgb8::new(128, 240, 188),
            horizon: Rgb8::new(28, 98, 76),
            accent: Rgb8::new(142, 248, 198),
            secondary: Rgb8::new(248, 230, 152),
            silhouette: Rgb8::new(12, 36, 30),
            highlight: Rgb8::new(232, 255, 240),
        },
        ArtSubjectKind::Remembrance => ArtPalette {
            sky_top: Rgb8::new(18, 30, 62),
            sky_bottom: Rgb8::new(98, 152, 216),
            nebula: Rgb8::new(178, 218, 255),
            horizon: Rgb8::new(54, 96, 152),
            accent: Rgb8::new(204, 236, 255),
            secondary: Rgb8::new(186, 166, 255),
            silhouette: Rgb8::new(18, 30, 56),
            highlight: Rgb8::new(246, 252, 255),
        },
        ArtSubjectKind::Elation => ArtPalette {
            sky_top: Rgb8::new(42, 14, 58),
            sky_bottom: Rgb8::new(196, 56, 124),
            nebula: Rgb8::new(255, 198, 78),
            horizon: Rgb8::new(112, 34, 88),
            accent: Rgb8::new(255, 108, 168),
            secondary: Rgb8::new(255, 224, 92),
            silhouette: Rgb8::new(34, 12, 46),
            highlight: Rgb8::new(255, 246, 210),
        },
    }
}
