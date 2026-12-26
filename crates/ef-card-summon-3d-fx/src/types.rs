//! Core domain types, fixed-point 3D vectors, HSR Path/Element palettes, and FNV-1a hashing.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// FNV-1a 64-bit offset basis.
pub const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
/// FNV-1a 64-bit prime.
pub const FNV1A_PRIME: u64 = 0x0100_0000_01b3;

/// Deterministic streaming FNV-1a 64-bit hasher for digest verification.
#[derive(Debug, Clone, Copy)]
pub struct Fnv1aHasher {
    state: u64,
}

impl Default for Fnv1aHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Fnv1aHasher {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: FNV1A_OFFSET_BASIS,
        }
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(FNV1A_PRIME);
        }
    }

    pub fn write_u8(&mut self, v: u8) {
        self.write_bytes(&[v]);
    }

    pub fn write_u16(&mut self, v: u16) {
        self.write_bytes(&v.to_le_bytes());
    }

    pub fn write_u32(&mut self, v: u32) {
        self.write_bytes(&v.to_le_bytes());
    }

    pub fn write_u64(&mut self, v: u64) {
        self.write_bytes(&v.to_le_bytes());
    }

    pub fn write_i32(&mut self, v: i32) {
        self.write_bytes(&v.to_le_bytes());
    }

    pub fn write_str(&mut self, s: &str) {
        self.write_u32(s.len() as u32);
        self.write_bytes(s.as_bytes());
    }

    #[must_use]
    pub const fn finish(&self) -> u64 {
        self.state
    }
}

/// Errors returned by the summon choreography and clarity governor APIs.
#[derive(Debug, Error, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum SummonFxError {
    #[error("card name must not be empty")]
    EmptyCardName,
    #[error("token batch count must be at least 1")]
    ZeroTokenCount,
    #[error("storm count must be at least 1")]
    ZeroStormCount,
    #[error("invalid max_frame_cost_us ({0}): must be greater than 0")]
    InvalidFrameBudget(u32),
    #[error("invalid max_active_particle_emitters ({0}): must be greater than 0")]
    InvalidEmitterBudget(u16),
    #[error("invalid max_concurrent_timelines ({0}): must be greater than 0")]
    InvalidConcurrentTimelineBudget(u16),
    #[error("invalid blocker count ({0}): must be at least 1 for MultiBlockerIntercept")]
    ZeroBlockerCount(u16),
    #[error("serialization error: {0}")]
    Serialization(String),
}

/// Fixed-point 3D position or offset in millimeters (1000 mm = 1.0 world unit).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Vec3Mm {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Vec3Mm {
    #[must_use]
    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn lerp(self, other: Self, t_permille: u16) -> Self {
        Self {
            x: lerp_i32(self.x, other.x, t_permille),
            y: lerp_i32(self.y, other.y, t_permille),
            z: lerp_i32(self.z, other.z, t_permille),
        }
    }

    pub fn hash_into(self, h: &mut Fnv1aHasher) {
        h.write_i32(self.x);
        h.write_i32(self.y);
        h.write_i32(self.z);
    }
}

/// Deterministic linear interpolation for `i32` using `t` in `[0, 1000]`.
#[must_use]
pub fn lerp_i32(a: i32, b: i32, t_permille: u16) -> i32 {
    let t = i64::from(t_permille.min(1000));
    let delta = i64::from(b) - i64::from(a);
    (i64::from(a) + (delta * t) / 1000) as i32
}

/// Deterministic linear interpolation for `u16` using `t` in `[0, 1000]`.
#[must_use]
pub fn lerp_u16(a: u16, b: u16, t_permille: u16) -> u16 {
    let t = i64::from(t_permille.min(1000));
    let delta = i64::from(b) - i64::from(a);
    let val = i64::from(a) + (delta * t) / 1000;
    val.clamp(0, i64::from(u16::MAX)) as u16
}

/// sRGB 8-bit color with alpha.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn hash_into(self, h: &mut Fnv1aHasher) {
        h.write_u8(self.r);
        h.write_u8(self.g);
        h.write_u8(self.b);
        h.write_u8(self.a);
    }
}

/// Card archetype determining default 3D hologram entrance choreography.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardArchetype {
    Commander,
    Creature,
    Planeswalker,
    ArtifactCurio,
    Instant,
    Sorcery,
    TokenCreature,
}

impl CardArchetype {
    pub const ALL: [Self; 7] = [
        Self::Commander,
        Self::Creature,
        Self::Planeswalker,
        Self::ArtifactCurio,
        Self::Instant,
        Self::Sorcery,
        Self::TokenCreature,
    ];

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Commander => 0,
            Self::Creature => 1,
            Self::Planeswalker => 2,
            Self::ArtifactCurio => 3,
            Self::Instant => 4,
            Self::Sorcery => 5,
            Self::TokenCreature => 6,
        }
    }

    #[must_use]
    pub const fn is_token(self) -> bool {
        matches!(self, Self::TokenCreature)
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Commander => "commander",
            Self::Creature => "creature",
            Self::Planeswalker => "planeswalker",
            Self::ArtifactCurio => "artifact_curio",
            Self::Instant => "instant",
            Self::Sorcery => "sorcery",
            Self::TokenCreature => "token_creature",
        }
    }
}

/// The nine Honkai: Star Rail Paths mapped to distinct hologram geometry and shader signatures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HsrPath {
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

impl HsrPath {
    pub const ALL: [Self; 9] = [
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

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Preservation => 0,
            Self::Destruction => 1,
            Self::Hunt => 2,
            Self::Erudition => 3,
            Self::Harmony => 4,
            Self::Nihility => 5,
            Self::Abundance => 6,
            Self::Remembrance => 7,
            Self::Elation => 8,
        }
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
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
}

/// The seven Honkai: Star Rail combat Elements mapped to elemental burst palettes and SFX.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HsrElement {
    Physical,
    Fire,
    Ice,
    Lightning,
    Wind,
    Quantum,
    Imaginary,
}

impl HsrElement {
    pub const ALL: [Self; 7] = [
        Self::Physical,
        Self::Fire,
        Self::Ice,
        Self::Lightning,
        Self::Wind,
        Self::Quantum,
        Self::Imaginary,
    ];

    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Physical => 0,
            Self::Fire => 1,
            Self::Ice => 2,
            Self::Lightning => 3,
            Self::Wind => 4,
            Self::Quantum => 5,
            Self::Imaginary => 6,
        }
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Fire => "fire",
            Self::Ice => "ice",
            Self::Lightning => "lightning",
            Self::Wind => "wind",
            Self::Quantum => "quantum",
            Self::Imaginary => "imaginary",
        }
    }
}

/// Rendering fidelity mode assigned by the board-clarity governor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum FxMode {
    /// Aggregated badge/banner with minimal GPU and emitter footprint.
    BatchedBanner,
    /// Brief high-readability flash and compact audio chime.
    MicroFlash,
    /// Streamlined 3D hologram without full camera rail hijack.
    StandardHologram,
    /// Full anime-style multi-ring cinematic entrance with camera impulse and OST stinger.
    FullCinematic,
}

impl FxMode {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::BatchedBanner => 0,
            Self::MicroFlash => 1,
            Self::StandardHologram => 2,
            Self::FullCinematic => 3,
        }
    }

    /// Worst-case per-frame CPU/GPU choreography evaluation cost in microseconds.
    #[must_use]
    pub const fn frame_cost_us(self) -> u32 {
        match self {
            Self::BatchedBanner => 40,
            Self::MicroFlash => 85,
            Self::StandardHologram => 260,
            Self::FullCinematic => 620,
        }
    }

    /// Peak particle emitters allocated by one timeline in this mode.
    #[must_use]
    pub const fn emitter_cap(self) -> u16 {
        match self {
            Self::BatchedBanner => 4,
            Self::MicroFlash => 12,
            Self::StandardHologram => 40,
            Self::FullCinematic => 96,
        }
    }

    /// Step down one fidelity tier for dynamic governor throttling.
    #[must_use]
    pub const fn demote(self) -> Self {
        match self {
            Self::FullCinematic => Self::StandardHologram,
            Self::StandardHologram => Self::MicroFlash,
            Self::MicroFlash | Self::BatchedBanner => Self::BatchedBanner,
        }
    }
}

/// Timeline category distinguishing entrances from combat clashes and spell-stack effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimelineKind {
    CommanderSummon,
    CreatureSummon,
    PlaneswalkerSummon,
    ArtifactCurioSummon,
    SpellCast,
    TokenMonolithUpdate,
    AttackerLunge,
    MultiBlockerIntercept,
    LethalTrampleShockwave,
    CounterspellShatter,
    BoardWipeSweep,
    DeathDissolve,
}

impl TimelineKind {
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::CommanderSummon => 0,
            Self::CreatureSummon => 1,
            Self::PlaneswalkerSummon => 2,
            Self::ArtifactCurioSummon => 3,
            Self::SpellCast => 4,
            Self::TokenMonolithUpdate => 5,
            Self::AttackerLunge => 6,
            Self::MultiBlockerIntercept => 7,
            Self::LethalTrampleShockwave => 8,
            Self::CounterspellShatter => 9,
            Self::BoardWipeSweep => 10,
            Self::DeathDissolve => 11,
        }
    }

    #[must_use]
    pub const fn is_combat_or_stack_fx(self) -> bool {
        matches!(
            self,
            Self::AttackerLunge
                | Self::MultiBlockerIntercept
                | Self::LethalTrampleShockwave
                | Self::CounterspellShatter
                | Self::BoardWipeSweep
                | Self::DeathDissolve
        )
    }
}

/// Combined HSR Path + Element visual routing descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HsrVfxProfile {
    pub path: HsrPath,
    pub element: HsrElement,
    pub portal_shader_id: String,
    pub hologram_shader_id: String,
    pub burst_shader_id: String,
    pub primary_color: Rgba8,
    pub accent_color: Rgba8,
    pub ring_count: u8,
    pub stinger_cue_prefix: String,
    pub wireframe_glitch_permille: u16,
}

impl HsrVfxProfile {
    pub fn hash_into(&self, h: &mut Fnv1aHasher) {
        h.write_u8(self.path.as_u8());
        h.write_u8(self.element.as_u8());
        h.write_str(&self.portal_shader_id);
        h.write_str(&self.hologram_shader_id);
        h.write_str(&self.burst_shader_id);
        self.primary_color.hash_into(h);
        self.accent_color.hash_into(h);
        h.write_u8(self.ring_count);
        h.write_str(&self.stinger_cue_prefix);
        h.write_u16(self.wireframe_glitch_permille);
    }
}

/// Map an HSR Path to its signature portal ring shader, geometry count, and hologram glitch feel.
#[must_use]
pub const fn path_signature(path: HsrPath) -> (&'static str, Rgba8, u8, u16) {
    match path {
        HsrPath::Preservation => (
            "shader/path/preservation_aegis_ring",
            Rgba8::rgb(230, 198, 112),
            3,
            40,
        ),
        HsrPath::Destruction => (
            "shader/path/destruction_fracture_ring",
            Rgba8::rgb(228, 76, 54),
            2,
            280,
        ),
        HsrPath::Hunt => (
            "shader/path/hunt_crosshair_ring",
            Rgba8::rgb(78, 224, 212),
            2,
            110,
        ),
        HsrPath::Erudition => (
            "shader/path/erudition_astrolabe_ring",
            Rgba8::rgb(112, 168, 255),
            4,
            90,
        ),
        HsrPath::Harmony => (
            "shader/path/harmony_resonance_ring",
            Rgba8::rgb(252, 226, 150),
            3,
            30,
        ),
        HsrPath::Nihility => (
            "shader/path/nihility_void_ring",
            Rgba8::rgb(148, 86, 218),
            2,
            380,
        ),
        HsrPath::Abundance => (
            "shader/path/abundance_lotus_ring",
            Rgba8::rgb(96, 218, 148),
            3,
            25,
        ),
        HsrPath::Remembrance => (
            "shader/path/remembrance_prism_ring",
            Rgba8::rgb(176, 224, 255),
            4,
            140,
        ),
        HsrPath::Elation => (
            "shader/path/elation_jester_ring",
            Rgba8::rgb(255, 118, 214),
            3,
            320,
        ),
    }
}

/// Map an HSR Element to its burst overlay shader, accent color, and SFX suffix.
#[must_use]
pub const fn element_signature(element: HsrElement) -> (&'static str, Rgba8, &'static str) {
    match element {
        HsrElement::Physical => (
            "shader/elem/physical_kinetic_burst",
            Rgba8::rgb(220, 224, 232),
            "kinetic",
        ),
        HsrElement::Fire => (
            "shader/elem/fire_ember_nova",
            Rgba8::rgb(255, 112, 56),
            "ember",
        ),
        HsrElement::Ice => (
            "shader/elem/ice_crystal_shatter",
            Rgba8::rgb(122, 214, 255),
            "frost",
        ),
        HsrElement::Lightning => (
            "shader/elem/lightning_arc_surge",
            Rgba8::rgb(196, 122, 255),
            "volt",
        ),
        HsrElement::Wind => (
            "shader/elem/wind_gale_spiral",
            Rgba8::rgb(98, 236, 178),
            "gale",
        ),
        HsrElement::Quantum => (
            "shader/elem/quantum_entangle_collapse",
            Rgba8::rgb(108, 116, 255),
            "quantum",
        ),
        HsrElement::Imaginary => (
            "shader/elem/imaginary_celestial_beam",
            Rgba8::rgb(255, 216, 98),
            "imaginary",
        ),
    }
}

/// Resolve a full HSR Path/Element VFX profile for routing shaders, palettes, and cues.
#[must_use]
pub fn route_hsr_vfx(path: HsrPath, element: HsrElement) -> HsrVfxProfile {
    let (portal_shader, primary_color, ring_count, glitch) = path_signature(path);
    let (burst_shader, accent_color, elem_sfx) = element_signature(element);
    HsrVfxProfile {
        path,
        element,
        portal_shader_id: portal_shader.to_string(),
        hologram_shader_id: format!("shader/hologram/{}_{}", path.slug(), element.slug()),
        burst_shader_id: burst_shader.to_string(),
        primary_color,
        accent_color,
        ring_count,
        stinger_cue_prefix: format!("hoyomix.{}.{}", path.slug(), elem_sfx),
        wireframe_glitch_permille: glitch,
    }
}

/// Power/Toughness display stat pair supporting signed modifiers and loyalty/counter badges.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct PowerToughness {
    pub power: i32,
    pub toughness: i32,
}

impl PowerToughness {
    #[must_use]
    pub const fn new(power: i32, toughness: i32) -> Self {
        Self { power, toughness }
    }

    #[must_use]
    pub fn format_label(self) -> String {
        format!("{}/{}", self.power, self.toughness)
    }
}

/// Request payload for queueing a card summon or spell cast timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummonRequest {
    pub card_id: u64,
    pub card_name: String,
    pub owner_seat: u8,
    pub archetype: CardArchetype,
    pub path: HsrPath,
    pub element: HsrElement,
    pub origin_mm: Vec3Mm,
    pub target_mm: Vec3Mm,
    pub stats: Option<PowerToughness>,
    pub loyalty_or_counters: Option<i32>,
    pub keywords: Vec<String>,
    pub voice_cue_id: Option<String>,
    pub ost_stinger_id: Option<String>,
}

/// Combat clash or spell-stack FX event variants.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatFxKind {
    AttackerLunge {
        attacker_id: u64,
        defender_seat: u8,
    },
    MultiBlockerIntercept {
        attacker_id: u64,
        blocker_count: u16,
    },
    LethalTrampleShockwave {
        attacker_id: u64,
        excess_damage: u32,
    },
    CounterspellShatter {
        countered_card_id: u64,
    },
    BoardWipeSweep {
        affected_permanents: u16,
    },
    DeathDissolve {
        card_id: u64,
    },
}

/// Request payload for combat clash and spell-stack choreography.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatFxRequest {
    pub kind: CombatFxKind,
    pub label: String,
    pub owner_seat: u8,
    pub path: HsrPath,
    pub element: HsrElement,
    pub origin_mm: Vec3Mm,
    pub target_mm: Vec3Mm,
}
