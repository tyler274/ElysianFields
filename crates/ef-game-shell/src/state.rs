//! Typed ECS states, shell commands, resources, and AccessKit summaries for the game shell.

use accesskit::{Node as AccessKitNode, Role};
use bevy::prelude::{Message, Resource, States};
use ef_currency_wars::CoOpRaidLedger;
use ef_hsr_sets::{HsrCardSpec, full_catalog};
use ef_mtg_rules::{GameEngine, PlayerId};
use ef_mtg_tutorial::{GuidanceDirector, GuidanceLevel};
use ef_roguelike_core::RoguelikeRunState;
use ef_stage3d_core::Stage3dAct;
use ef_story_duel::StoryEncounterSpec;
use serde::{Deserialize, Serialize};

/// Encounter identifier for the Act 0 Herta Space Station guided tutorial duel.
pub const ACT0_ENCOUNTER_ID: &str = "hss-act-00-doomsday-beast";

/// Encounter identifier for the Astral Express Parlor Table 4-player Commander pod.
pub const PARLOR_POD_ENCOUNTER_ID: &str = "parlor-pod-01-astral-express";

/// Status note displayed when inspecting the decoupled dormant clinic cartridge gate.
pub const DORMANT_CLINIC_STATUS_NOTE: &str =
    "Dormant minigame cartridge: inactive (clinical domain crates intentionally decoupled).";

/// Default shared squad HP pool when starting a Divergent Universe expedition.
pub const DEFAULT_ROGUELIKE_MAX_SQUAD_HP: u32 = 100;

/// Default starting gold per seat when initializing a Currency Wars raid ledger.
pub const DEFAULT_CURRENCY_WARS_INITIAL_GOLD: u32 = 10;

/// Maximum number of non-fatal error entries retained in [`ShellErrorLog`].
pub const MAX_SHELL_ERROR_LOG_ENTRIES: usize = 256;

/// Maximum ASCII byte length retained per [`ShellErrorLog`] entry.
pub const MAX_SHELL_ERROR_MESSAGE_BYTES: usize = 1_024;

/// Top-level playable modes managed by the headless Bevy ECS game shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, States, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameModeState {
    /// Default Astral Express Parlor Car hub welcoming players to all modes.
    #[default]
    ParlorCarHub,
    /// Progressive Act 0 tutorial duel driven by [`GuidanceDirector`].
    GuidedTutorial,
    /// Single-player narrative story encounter duel.
    StoryDuel,
    /// Four-player Commander pod match with 40 starting life per seat.
    MultiplayerCommander,
    /// Headless Stage3D v1.0 act theater mode for validated audio-play scripts.
    StagePlayTheater,
    /// Divergent Universe 3-plane expedition coupled with Currency Wars ledger.
    EndgameRoguelike,
    /// Intentionally decoupled inactive clinical minigame cartridge inspection gate.
    DormantClinicCartridge,
}

fn push_sanitized_char(out: &mut String, ch: char) {
    if ch.is_ascii() {
        if ch.is_ascii_control() {
            out.push(' ');
        } else {
            out.push(ch);
        }
        return;
    }
    // Strip C1 controls, zero-width formatters, and BiDi overrides without emitting tofu or '?'.
    if matches!(
        ch,
        '\u{0080}'..='\u{009F}'
            | '\u{00AD}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    ) {
        return;
    }
    match ch {
        '\u{2014}' | '\u{2013}' | '\u{2212}' => out.push('-'),
        '\u{00B7}' | '\u{2502}' => out.push('|'),
        '\u{2022}' | '\u{2605}' | '\u{2606}' => out.push('*'),
        '\u{2192}' | '\u{2794}' | '\u{279C}' => out.push_str("->"),
        '\u{2190}' => out.push_str("<-"),
        '\u{00D7}' => out.push('x'),
        '\u{2018}' | '\u{2019}' => out.push('\''),
        '\u{201C}' | '\u{201D}' => out.push('"'),
        '\u{2026}' => out.push_str("..."),
        '\u{00A0}' => out.push(' '),
        _ => out.push('?'),
    }
}

fn sanitize_and_bound_ascii(input: &str, max_bytes: usize) -> String {
    let mut out = String::with_capacity(input.len().min(max_bytes));
    for ch in input.chars() {
        let needed = match ch {
            '\u{2192}' | '\u{2794}' | '\u{279C}' | '\u{2190}' => 2,
            '\u{2026}' => 3,
            _ => 1,
        };
        if out.len().saturating_add(needed) > max_bytes {
            break;
        }
        push_sanitized_char(&mut out, ch);
    }
    out
}

/// Converts user-facing UI/HUD/AccessKit strings to clean printable ASCII so
/// Bevy's default embedded font never renders missing-glyph tofu boxes.
#[must_use]
pub fn sanitize_ascii_ui_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        push_sanitized_char(&mut out, ch);
    }
    out
}

impl GameModeState {
    /// All top-level modes in deterministic focus-cycling order.
    pub const ALL: [Self; 7] = [
        Self::ParlorCarHub,
        Self::GuidedTutorial,
        Self::StoryDuel,
        Self::MultiplayerCommander,
        Self::StagePlayTheater,
        Self::EndgameRoguelike,
        Self::DormantClinicCartridge,
    ];

    /// Zero-based index inside [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::ParlorCarHub => 0,
            Self::GuidedTutorial => 1,
            Self::StoryDuel => 2,
            Self::MultiplayerCommander => 3,
            Self::StagePlayTheater => 4,
            Self::EndgameRoguelike => 5,
            Self::DormantClinicCartridge => 6,
        }
    }

    /// Advances focus to the next mode, wrapping `DormantClinicCartridge` -> `ParlorCarHub`.
    #[must_use]
    pub const fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    /// Moves focus to the previous mode, wrapping `ParlorCarHub` -> `DormantClinicCartridge`.
    #[must_use]
    pub const fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Stable human-readable display title for this mode.
    #[must_use]
    pub const fn display_title(self) -> &'static str {
        match self {
            Self::ParlorCarHub => "Astral Express Parlor Car Hub",
            Self::GuidedTutorial => "Act 0 Guided Tutorial Duel",
            Self::StoryDuel => "Story Encounter Duel",
            Self::MultiplayerCommander => "Multiplayer Commander Pod",
            Self::StagePlayTheater => "Stage3D Audio-Play Theater",
            Self::EndgameRoguelike => "Divergent Universe & Currency Wars",
            Self::DormantClinicCartridge => "Dormant Clinic Cartridge",
        }
    }
}

/// Deterministic command messages dispatched into the headless game shell.
#[derive(Debug, Clone, Message)]
pub enum ShellCommand {
    /// Return to the default Parlor Car hub state.
    ReturnToParlor,
    /// Launch the Act 0 Herta Space Station tutorial with `HandHeld` guidance.
    LaunchAct0Tutorial,
    /// Launch a built-in story encounter by its stable identifier.
    LaunchStoryEncounter {
        /// Identifier looked up via `ef_story_duel::find_encounter`.
        encounter_id: String,
    },
    /// Launch the 4-player Astral Express Parlor Table Commander pod.
    LaunchCommanderPod,
    /// Validate and load a Stage3D v1.0 act into theater mode.
    LoadStage3dAct(Box<Stage3dAct>),
    /// Start a seeded Divergent Universe expedition with Currency Wars raid ledger.
    StartRoguelikeRun {
        /// Deterministic SplitMix64 seed shared by map and raid ledger setup.
        seed: u64,
        /// Threshold Protocol escalation level (`0..=8`).
        protocol: u8,
        /// Seated player identifiers (empty defaults to solo `PlayerId(0)`).
        coop_seats: Vec<PlayerId>,
    },
    /// Inspect the intentionally decoupled dormant clinic cartridge gate.
    InspectDormantClinicCartridge,
}

/// Accessible summary describing the currently active shell mode.
#[derive(Debug, Clone, PartialEq, Eq, Resource, Serialize, Deserialize)]
pub struct ActiveModeSummary {
    /// Active top-level shell mode.
    pub mode: GameModeState,
    /// Short reader-facing title.
    pub title: String,
    /// Screen-reader description explaining the current mode.
    pub accessible_description: String,
    /// Concise status note reflecting loaded content or gate state.
    pub status_note: String,
}

impl ActiveModeSummary {
    /// Builds the default Parlor Car hub summary with the preloaded catalog size.
    #[must_use]
    pub fn parlor_hub(catalog_card_count: usize) -> Self {
        Self {
            mode: GameModeState::ParlorCarHub,
            title: GameModeState::ParlorCarHub.display_title().to_owned(),
            accessible_description:
                "Astral Express Parlor Car hub ready to launch tutorial, story duel, Commander pod, Stage3D theater, or roguelike expedition."
                    .to_owned(),
            status_note: format!("Ready ({catalog_card_count} HSR catalog cards loaded)."),
        }
    }

    /// Builds an AccessKit region node exposing this summary's ASCII-safe label, description, and status.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Region);
        node.set_label(sanitize_ascii_ui_text(&self.title));
        node.set_description(sanitize_ascii_ui_text(&self.accessible_description));
        node.set_value(sanitize_ascii_ui_text(&self.status_note));
        node
    }
}

/// Ordered log of non-fatal command errors recorded without panicking.
#[derive(Debug, Default, Clone, PartialEq, Eq, Resource)]
pub struct ShellErrorLog(pub Vec<String>);

impl ShellErrorLog {
    /// Appends a bounded, printable-ASCII-sanitized diagnostic error message,
    /// evicting the oldest entry once [`MAX_SHELL_ERROR_LOG_ENTRIES`] is reached.
    pub fn push(&mut self, message: impl Into<String>) {
        if self.0.len() >= MAX_SHELL_ERROR_LOG_ENTRIES {
            let overflow = self.0.len() + 1 - MAX_SHELL_ERROR_LOG_ENTRIES;
            let _ = self.0.drain(..overflow);
        }
        let raw = message.into();
        self.0.push(sanitize_and_bound_ascii(
            &raw,
            MAX_SHELL_ERROR_MESSAGE_BYTES,
        ));
    }
}

/// Currently loaded headless MTG/Commander rules engine instance.
#[derive(Debug, Default, Clone, Resource)]
pub struct RulesEngineResource(pub Option<GameEngine>);

/// Adaptive tutorial guidance director resource persisted across mode transitions.
#[derive(Debug, Clone, Resource)]
pub struct TutorialDirectorResource(pub GuidanceDirector);

impl Default for TutorialDirectorResource {
    fn default() -> Self {
        Self(GuidanceDirector::new(GuidanceLevel::HandHeld))
    }
}

/// Currently active story encounter or Commander pod specification.
#[derive(Debug, Default, Clone, Resource)]
pub struct StoryEncounterResource(pub Option<StoryEncounterSpec>);

/// Currently loaded and validated Stage3D v1.0 act.
#[derive(Debug, Default, Clone, Resource)]
pub struct Stage3dActResource(pub Option<Stage3dAct>);

/// Currently active Divergent Universe roguelike expedition state.
#[derive(Debug, Default, Clone, Resource)]
pub struct RoguelikeResource(pub Option<RoguelikeRunState>);

/// Currently active Currency Wars co-op raid ledger.
#[derive(Debug, Default, Clone, Resource)]
pub struct CurrencyWarsResource(pub Option<CoOpRaidLedger>);

/// Preloaded catalog of playable HSR planetary MTG card specifications.
#[derive(Debug, Clone, Resource)]
pub struct HsrCatalogResource {
    /// Complete immutable catalog loaded from `ef_hsr_sets::full_catalog`.
    pub cards: Vec<HsrCardSpec>,
}

impl Default for HsrCatalogResource {
    fn default() -> Self {
        Self {
            cards: full_catalog(),
        }
    }
}
