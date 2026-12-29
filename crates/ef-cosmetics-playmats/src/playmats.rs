//! Planetary playmats, palette tokens, procedural SVG generator, and interactive
//! board-pet fidget triggers with a deterministic cooldown state machine.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{ComplianceTag, CosmeticRarity, CosmeticsError, escape_xml};

/// Eight-token color palette driving a planetary playmat's procedural surface and UI tint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaymatPaletteTokens {
    pub surface_hex: String,
    pub border_hex: String,
    pub grid_hex: String,
    pub accent_primary_hex: String,
    pub accent_secondary_hex: String,
    pub text_hex: String,
    pub ambient_glow_hex: String,
    pub zone_highlight_hex: String,
}

/// Complete definition of a planetary tabletop playmat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaymatDefinition {
    pub id: String,
    pub name: String,
    pub world_label: String,
    pub description: String,
    pub defs_prefix: String,
    pub palette: PlaymatPaletteTokens,
    pub linked_board_pet_id: String,
    pub rarity: CosmeticRarity,
    pub compliance: ComplianceTag,
    pub unlocked_by_default: bool,
}

/// Interactive fidget trigger available on a board pet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FidgetTrigger {
    pub id: String,
    pub label: String,
    pub animation_tag: String,
    pub reduced_motion_tag: String,
    pub active_duration_ms: u64,
    pub cooldown_ms: u64,
    pub sound_cue_id: String,
}

/// Companion board pet perched beside a playmat with interactive fidget triggers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardPetDefinition {
    pub id: String,
    pub name: String,
    pub species: String,
    pub home_playmat_id: String,
    pub fidget_triggers: Vec<FidgetTrigger>,
    pub compliance: ComplianceTag,
    pub unlocked_by_default: bool,
}

/// Current lifecycle phase of a board pet's cooldown state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BoardPetPhase {
    Idle,
    Fidgeting,
    CoolingDown,
}

/// Result emitted when a board-pet fidget trigger succeeds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FidgetOutcome {
    pub pet_id: String,
    pub trigger_id: String,
    pub effective_animation_tag: String,
    pub sound_cue_id: String,
    pub motion_suppressed: bool,
    pub active_until_ms: u64,
    pub cooldown_until_ms: u64,
    pub total_fidgets: u64,
}

/// Deterministic cooldown state machine tracking a board pet's active animation and per-trigger cooldowns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardPetStateMachine {
    pub pet_id: String,
    pub phase: BoardPetPhase,
    pub active_trigger_id: Option<String>,
    pub active_until_ms: u64,
    pub cooldowns_until_ms: BTreeMap<String, u64>,
    pub total_fidgets: u64,
    pub last_event_ms: Option<u64>,
}

impl BoardPetStateMachine {
    /// Creates an idle state machine bound to `pet_id`.
    #[must_use]
    pub fn new(pet_id: impl Into<String>) -> Self {
        Self {
            pet_id: pet_id.into(),
            phase: BoardPetPhase::Idle,
            active_trigger_id: None,
            active_until_ms: 0,
            cooldowns_until_ms: BTreeMap::new(),
            total_fidgets: 0,
            last_event_ms: None,
        }
    }

    /// Advances the state machine to `now_ms`, clearing expired active state and cooldowns.
    pub fn tick(&mut self, now_ms: u64) -> Result<BoardPetPhase, CosmeticsError> {
        if let Some(last) = self.last_event_ms
            && now_ms < last
        {
            return Err(CosmeticsError::TimestampRegression {
                now_ms,
                last_ms: last,
            });
        }
        self.last_event_ms = Some(now_ms);
        self.cooldowns_until_ms.retain(|_, until| *until > now_ms);
        if self.active_trigger_id.is_some() && now_ms >= self.active_until_ms {
            self.active_trigger_id = None;
            self.active_until_ms = 0;
        }
        self.phase = if self.active_trigger_id.is_some() {
            BoardPetPhase::Fidgeting
        } else if !self.cooldowns_until_ms.is_empty() {
            BoardPetPhase::CoolingDown
        } else {
            BoardPetPhase::Idle
        };
        Ok(self.phase)
    }

    /// Returns remaining cooldown in milliseconds for `trigger_id` at `now_ms`.
    #[must_use]
    pub fn remaining_cooldown_ms(&self, trigger_id: &str, now_ms: u64) -> u64 {
        self.cooldowns_until_ms
            .get(trigger_id)
            .map(|until| until.saturating_sub(now_ms))
            .unwrap_or(0)
    }

    /// Attempts to fire `trigger_id` on `pet` at `now_ms`, honoring cooldowns and `reduced_motion`.
    pub fn trigger_fidget(
        &mut self,
        pet: &BoardPetDefinition,
        trigger_id: &str,
        now_ms: u64,
        reduced_motion: bool,
    ) -> Result<FidgetOutcome, CosmeticsError> {
        let _ = self.tick(now_ms)?;
        let Some(trigger) = pet.fidget_triggers.iter().find(|t| t.id == trigger_id) else {
            return Err(CosmeticsError::UnknownFidgetTrigger {
                pet_id: pet.id.clone(),
                trigger_id: trigger_id.to_string(),
            });
        };
        let remaining_ms = self.remaining_cooldown_ms(trigger_id, now_ms);
        if remaining_ms > 0 {
            return Err(CosmeticsError::FidgetOnCooldown {
                trigger_id: trigger_id.to_string(),
                remaining_ms,
            });
        }
        let active_until_ms = now_ms.saturating_add(trigger.active_duration_ms);
        let cooldown_until_ms = now_ms.saturating_add(trigger.cooldown_ms);
        self.active_trigger_id = Some(trigger.id.clone());
        self.active_until_ms = active_until_ms;
        self.cooldowns_until_ms
            .insert(trigger.id.clone(), cooldown_until_ms);
        self.phase = BoardPetPhase::Fidgeting;
        self.total_fidgets = self.total_fidgets.saturating_add(1);

        let effective_animation_tag = if reduced_motion {
            trigger.reduced_motion_tag.clone()
        } else {
            trigger.animation_tag.clone()
        };

        Ok(FidgetOutcome {
            pet_id: pet.id.clone(),
            trigger_id: trigger.id.clone(),
            effective_animation_tag,
            sound_cue_id: trigger.sound_cue_id.clone(),
            motion_suppressed: reduced_motion,
            active_until_ms,
            cooldown_until_ms,
            total_fidgets: self.total_fidgets,
        })
    }
}

/// Returns 7 canonical planetary playmats covering iconic orbital worlds.
#[must_use]
pub fn default_playmats() -> Vec<PlaymatDefinition> {
    vec![
        PlaymatDefinition {
            id: "playmat.astral_express".to_string(),
            name: "Astral Express Parlor".to_string(),
            world_label: "Astral Express".to_string(),
            description:
                "Polished mahogany deck bordered by brass rail trim and starlight windows."
                    .to_string(),
            defs_prefix: "mat-express".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#161a2e".to_string(),
                border_hex: "#c99f4f".to_string(),
                grid_hex: "#2d3556".to_string(),
                accent_primary_hex: "#e9c46a".to_string(),
                accent_secondary_hex: "#5897d4".to_string(),
                text_hex: "#f4ede0".to_string(),
                ambient_glow_hex: "#3a5c9e".to_string(),
                zone_highlight_hex: "#232a48".to_string(),
            },
            linked_board_pet_id: "pet.pom_conductor".to_string(),
            rarity: CosmeticRarity::Common,
            compliance: ComplianceTag::commercial("playmat.astral_express"),
            unlocked_by_default: true,
        },
        PlaymatDefinition {
            id: "playmat.herta_station".to_string(),
            name: "Orbital Research Bay".to_string(),
            world_label: "Herta Space Station".to_string(),
            description:
                "Brushed titanium telemetry surface etched with clean cyan star-chart grids."
                    .to_string(),
            defs_prefix: "mat-herta".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#101c28".to_string(),
                border_hex: "#4fb4d8".to_string(),
                grid_hex: "#1e3a52".to_string(),
                accent_primary_hex: "#7ee8fa".to_string(),
                accent_secondary_hex: "#a084e8".to_string(),
                text_hex: "#e8f6ff".to_string(),
                ambient_glow_hex: "#256d9c".to_string(),
                zone_highlight_hex: "#16293b".to_string(),
            },
            linked_board_pet_id: "pet.wubbaboo".to_string(),
            rarity: CosmeticRarity::Common,
            compliance: ComplianceTag::commercial("playmat.astral_express"),
            unlocked_by_default: true,
        },
        PlaymatDefinition {
            id: "playmat.jarilo_belobog".to_string(),
            name: "Everwinter Bastion".to_string(),
            world_label: "Jarilo-VI".to_string(),
            description: "Frosted slate plaza lit by amber geomarrow braziers and iron ramparts."
                .to_string(),
            defs_prefix: "mat-belobog".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#1c232b".to_string(),
                border_hex: "#8ea6b8".to_string(),
                grid_hex: "#314152".to_string(),
                accent_primary_hex: "#f0a254".to_string(),
                accent_secondary_hex: "#a4d8f0".to_string(),
                text_hex: "#edf4f8".to_string(),
                ambient_glow_hex: "#587d96".to_string(),
                zone_highlight_hex: "#24303d".to_string(),
            },
            linked_board_pet_id: "pet.findie_bot".to_string(),
            rarity: CosmeticRarity::Uncommon,
            compliance: ComplianceTag::commercial("playmat.astral_express"),
            unlocked_by_default: false,
        },
        PlaymatDefinition {
            id: "playmat.xianzhou_luofu".to_string(),
            name: "Celadon Star-Skiff Dock".to_string(),
            world_label: "Xianzhou Luofu".to_string(),
            description:
                "Jade-lacquered courtyard mat inlaid with gilded cloud-scroll lane guides."
                    .to_string(),
            defs_prefix: "mat-luofu".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#102421".to_string(),
                border_hex: "#d4b46a".to_string(),
                grid_hex: "#1f4540".to_string(),
                accent_primary_hex: "#5be0c2".to_string(),
                accent_secondary_hex: "#f2d27a".to_string(),
                text_hex: "#ebf9f4".to_string(),
                ambient_glow_hex: "#236b61".to_string(),
                zone_highlight_hex: "#16332f".to_string(),
            },
            linked_board_pet_id: "pet.diting_pup".to_string(),
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("playmat.astral_express"),
            unlocked_by_default: false,
        },
        PlaymatDefinition {
            id: "playmat.penacony_dreamscape".to_string(),
            name: "Golden Hour Promenade".to_string(),
            world_label: "Penacony".to_string(),
            description:
                "Art-deco velvet table framed by neon-magenta theater arcs and champagne brass."
                    .to_string(),
            defs_prefix: "mat-penacony".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#1e122c".to_string(),
                border_hex: "#f0b95f".to_string(),
                grid_hex: "#3a2254".to_string(),
                accent_primary_hex: "#ff72c6".to_string(),
                accent_secondary_hex: "#5ee7ff".to_string(),
                text_hex: "#fff4fc".to_string(),
                ambient_glow_hex: "#6e2e82".to_string(),
                zone_highlight_hex: "#2a193f".to_string(),
            },
            linked_board_pet_id: "pet.clockie_sprite".to_string(),
            rarity: CosmeticRarity::Rare,
            compliance: ComplianceTag::commercial("playmat.astral_express"),
            unlocked_by_default: false,
        },
        PlaymatDefinition {
            id: "playmat.amphoreus_sanctum".to_string(),
            name: "Sunlit Marble Colonnade".to_string(),
            world_label: "Amphoreus".to_string(),
            description:
                "Warm travertine tabletop inlaid with bronze astrolabe arcs and laurel borders."
                    .to_string(),
            defs_prefix: "mat-amphoreus".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#241f1a".to_string(),
                border_hex: "#d8b27c".to_string(),
                grid_hex: "#473b30".to_string(),
                accent_primary_hex: "#f5d79b".to_string(),
                accent_secondary_hex: "#b87a52".to_string(),
                text_hex: "#fbf3e6".to_string(),
                ambient_glow_hex: "#7a5e3c".to_string(),
                zone_highlight_hex: "#312922".to_string(),
            },
            linked_board_pet_id: "pet.chimera_kit".to_string(),
            rarity: CosmeticRarity::Mythic,
            compliance: ComplianceTag::commercial("playmat.astral_express"),
            unlocked_by_default: false,
        },
        PlaymatDefinition {
            id: "playmat.stellar_preview_nc".to_string(),
            name: "Stellar Foundry Preview".to_string(),
            world_label: "Community Showcase".to_string(),
            description: "Non-commercial fan playmat prototype with high-contrast nebula rings."
                .to_string(),
            defs_prefix: "mat-foundry-nc".to_string(),
            palette: PlaymatPaletteTokens {
                surface_hex: "#140e24".to_string(),
                border_hex: "#7ef0ff".to_string(),
                grid_hex: "#2e2054".to_string(),
                accent_primary_hex: "#ff9b54".to_string(),
                accent_secondary_hex: "#7ef0ff".to_string(),
                text_hex: "#f2f6ff".to_string(),
                ambient_glow_hex: "#4a2e82".to_string(),
                zone_highlight_hex: "#1d1436".to_string(),
            },
            linked_board_pet_id: "pet.star_trotter".to_string(),
            rarity: CosmeticRarity::Signature,
            compliance: ComplianceTag::non_commercial(
                "playmat.astral_express",
                "Community showcase playmat limited to non-commercial builds.",
            ),
            unlocked_by_default: false,
        },
    ]
}

/// Returns the 7 default interactive board pets paired with the planetary playmats.
#[must_use]
pub fn default_board_pets() -> Vec<BoardPetDefinition> {
    let mk_triggers = |prefix: &str| {
        vec![
            FidgetTrigger {
                id: format!("{prefix}.tap"),
                label: "Tap".to_string(),
                animation_tag: format!("{prefix}_hop"),
                reduced_motion_tag: format!("{prefix}_static_glow"),
                active_duration_ms: 900,
                cooldown_ms: 2_000,
                sound_cue_id: format!("sfx.{prefix}.chirp"),
            },
            FidgetTrigger {
                id: format!("{prefix}.cheer"),
                label: "Cheer".to_string(),
                animation_tag: format!("{prefix}_twirl"),
                reduced_motion_tag: format!("{prefix}_static_badge"),
                active_duration_ms: 1_500,
                cooldown_ms: 5_000,
                sound_cue_id: format!("sfx.{prefix}.cheer"),
            },
        ]
    };
    vec![
        BoardPetDefinition {
            id: "pet.pom_conductor".to_string(),
            name: "Pocket Conductor".to_string(),
            species: "Express Mascot".to_string(),
            home_playmat_id: "playmat.astral_express".to_string(),
            fidget_triggers: mk_triggers("conductor"),
            compliance: ComplianceTag::commercial("pet.pom_conductor"),
            unlocked_by_default: true,
        },
        BoardPetDefinition {
            id: "pet.wubbaboo".to_string(),
            name: "Station Sprite".to_string(),
            species: "Floating Curio".to_string(),
            home_playmat_id: "playmat.herta_station".to_string(),
            fidget_triggers: mk_triggers("sprite"),
            compliance: ComplianceTag::commercial("pet.pom_conductor"),
            unlocked_by_default: true,
        },
        BoardPetDefinition {
            id: "pet.findie_bot".to_string(),
            name: "Survey Automaton".to_string(),
            species: "Clockwork Drone".to_string(),
            home_playmat_id: "playmat.jarilo_belobog".to_string(),
            fidget_triggers: mk_triggers("drone"),
            compliance: ComplianceTag::commercial("pet.pom_conductor"),
            unlocked_by_default: false,
        },
        BoardPetDefinition {
            id: "pet.diting_pup".to_string(),
            name: "Jade Scout".to_string(),
            species: "Mechanized Hound".to_string(),
            home_playmat_id: "playmat.xianzhou_luofu".to_string(),
            fidget_triggers: mk_triggers("scout"),
            compliance: ComplianceTag::commercial("pet.pom_conductor"),
            unlocked_by_default: false,
        },
        BoardPetDefinition {
            id: "pet.clockie_sprite".to_string(),
            name: "Chime Imp".to_string(),
            species: "Dream Figurine".to_string(),
            home_playmat_id: "playmat.penacony_dreamscape".to_string(),
            fidget_triggers: mk_triggers("chime"),
            compliance: ComplianceTag::commercial("pet.pom_conductor"),
            unlocked_by_default: false,
        },
        BoardPetDefinition {
            id: "pet.chimera_kit".to_string(),
            name: "Marble Kit".to_string(),
            species: "Mythic Companion".to_string(),
            home_playmat_id: "playmat.amphoreus_sanctum".to_string(),
            fidget_triggers: mk_triggers("kit"),
            compliance: ComplianceTag::commercial("pet.pom_conductor"),
            unlocked_by_default: false,
        },
        BoardPetDefinition {
            id: "pet.star_trotter".to_string(),
            name: "Warp Trotter".to_string(),
            species: "Rift Creature".to_string(),
            home_playmat_id: "playmat.stellar_preview_nc".to_string(),
            fidget_triggers: mk_triggers("trotter"),
            compliance: ComplianceTag::non_commercial(
                "pet.pom_conductor",
                "Community showcase pet restricted to non-commercial profiles.",
            ),
            unlocked_by_default: false,
        },
    ]
}

/// Renders a self-contained procedural SVG tabletop playmat honoring `reduced_motion`.
#[must_use]
pub fn render_playmat_svg(
    playmat: &PlaymatDefinition,
    width: u32,
    height: u32,
    reduced_motion: bool,
) -> String {
    let w = width.clamp(320, crate::MAX_SVG_DIM);
    let h = height.clamp(180, crate::MAX_SVG_DIM);
    let p = escape_xml(&playmat.defs_prefix);
    let id_esc = escape_xml(&playmat.id);
    let title_esc = escape_xml(&playmat.name);
    let world_esc = escape_xml(&playmat.world_label);
    let pal = &playmat.palette;
    let surface = escape_xml(&pal.surface_hex);
    let border = escape_xml(&pal.border_hex);
    let grid = escape_xml(&pal.grid_hex);
    let accent1 = escape_xml(&pal.accent_primary_hex);
    let accent2 = escape_xml(&pal.accent_secondary_hex);
    let glow = escape_xml(&pal.ambient_glow_hex);
    let zone = escape_xml(&pal.zone_highlight_hex);
    let text = escape_xml(&pal.text_hex);

    let cx = w / 2;
    let cy = h / 2;
    let margin = (h / 24).max(10);
    let zone_h = (h * 26) / 100;
    let zone_w = (w * 64) / 100;
    let zone_x = (w - zone_w) / 2;
    let opp_y = margin * 2;
    let self_y = h - opp_y - zone_h;
    let horizon_r = (w.min(h) * 32) / 100;
    let motion_attr = if reduced_motion { "reduced" } else { "full" };

    let mut svg = String::with_capacity(2560);
    let _ = writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {w} {h}\" width=\"{w}\" height=\"{h}\" data-playmat=\"{id_esc}\" data-defs-prefix=\"{p}\" data-motion=\"{motion_attr}\">"
    );
    let _ = writeln!(svg, "  <title>{title_esc}</title>");
    let _ = writeln!(svg, "  <defs>");
    let _ = writeln!(
        svg,
        "    <radialGradient id=\"{p}-ambient\" cx=\"50%\" cy=\"50%\" r=\"65%\">"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"0%\" stop-color=\"{glow}\" stop-opacity=\"0.55\"/>"
    );
    let _ = writeln!(
        svg,
        "      <stop offset=\"100%\" stop-color=\"{surface}\" stop-opacity=\"1\"/>"
    );
    let _ = writeln!(svg, "    </radialGradient>");
    let _ = writeln!(
        svg,
        "    <pattern id=\"{p}-grid\" width=\"48\" height=\"48\" patternUnits=\"userSpaceOnUse\">"
    );
    let _ = writeln!(
        svg,
        "      <path d=\"M 48 0 L 0 0 0 48\" fill=\"none\" stroke=\"{grid}\" stroke-width=\"1\"/>"
    );
    let _ = writeln!(svg, "    </pattern>");
    let _ = writeln!(svg, "  </defs>");

    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"url(#{p}-ambient)\"/>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"0\" y=\"0\" width=\"{w}\" height=\"{h}\" fill=\"url(#{p}-grid)\"/>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"{margin}\" y=\"{margin}\" width=\"{}\" height=\"{}\" rx=\"18\" fill=\"none\" stroke=\"{border}\" stroke-width=\"3\"/>",
        w - margin * 2,
        h - margin * 2
    );
    let _ = writeln!(
        svg,
        "  <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{horizon_r}\" fill=\"none\" stroke=\"{accent1}\" stroke-opacity=\"0.35\" stroke-width=\"2\"/>"
    );
    if !reduced_motion {
        let _ = writeln!(
            svg,
            "  <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{}\" fill=\"none\" stroke=\"{accent2}\" stroke-opacity=\"0.4\" stroke-width=\"1.5\" stroke-dasharray=\"14 10\"><animateTransform attributeName=\"transform\" type=\"rotate\" from=\"0 {cx} {cy}\" to=\"360 {cx} {cy}\" dur=\"48s\" repeatCount=\"indefinite\"/></circle>",
            horizon_r * 7 / 10
        );
    } else {
        let _ = writeln!(
            svg,
            "  <circle cx=\"{cx}\" cy=\"{cy}\" r=\"{}\" fill=\"none\" stroke=\"{accent2}\" stroke-opacity=\"0.4\" stroke-width=\"1.5\" stroke-dasharray=\"14 10\"/>",
            horizon_r * 7 / 10
        );
    }
    let _ = writeln!(
        svg,
        "  <line x1=\"{}\" y1=\"{cy}\" x2=\"{}\" y2=\"{cy}\" stroke=\"{accent1}\" stroke-opacity=\"0.55\" stroke-width=\"1.5\"/>",
        margin * 2,
        w - margin * 2
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"{zone_x}\" y=\"{opp_y}\" width=\"{zone_w}\" height=\"{zone_h}\" rx=\"12\" fill=\"{zone}\" fill-opacity=\"0.45\" stroke=\"{grid}\" stroke-width=\"1.5\"/>"
    );
    let _ = writeln!(
        svg,
        "  <rect x=\"{zone_x}\" y=\"{self_y}\" width=\"{zone_w}\" height=\"{zone_h}\" rx=\"12\" fill=\"{zone}\" fill-opacity=\"0.45\" stroke=\"{border}\" stroke-opacity=\"0.5\" stroke-width=\"1.5\"/>"
    );
    let _ = writeln!(
        svg,
        "  <text x=\"{}\" y=\"{}\" fill=\"{text}\" fill-opacity=\"0.55\" font-family=\"sans-serif\" font-size=\"16\" letter-spacing=\"2\">{world_esc}</text>",
        margin * 2 + 8,
        h - margin * 2
    );
    let _ = writeln!(svg, "</svg>");
    svg
}
