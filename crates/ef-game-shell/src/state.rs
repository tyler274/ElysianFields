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

impl GameModeState {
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

    /// Builds an AccessKit region node exposing this summary's label, description, and status.
    #[must_use]
    pub fn to_accesskit_node(&self) -> AccessKitNode {
        let mut node = AccessKitNode::new(Role::Region);
        node.set_label(self.title.clone());
        node.set_description(self.accessible_description.clone());
        node.set_value(self.status_note.clone());
        node
    }
}

/// Ordered log of non-fatal command errors recorded without panicking.
#[derive(Debug, Default, Clone, PartialEq, Eq, Resource)]
pub struct ShellErrorLog(pub Vec<String>);

impl ShellErrorLog {
    /// Appends a diagnostic error message to the shell log.
    pub fn push(&mut self, message: impl Into<String>) {
        self.0.push(message.into());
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
