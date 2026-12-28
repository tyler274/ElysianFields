//! Run lifecycle state, typed errors, save-file extraction, and JSON snapshots.

use std::collections::BTreeMap;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::divergent::{
    Blessing, Curio, DayNightPhase, DivergentEquation, EquationStatus, GoldenBloodBoon,
    MAX_THRESHOLD_PROTOCOL, ThresholdProtocol, evaluate_equations_from_counts,
};
use crate::map::{
    DomainNode, NodeId, PLANE_COUNT, PlaneIndex, PlaneMap, VisitState, select_next_node,
};
use crate::party::{ExpeditionMode, SquadHp, pooled_path_counts};
use crate::rng::RunRng;

/// Typed errors emitted by the headless roguelike engine.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum RoguelikeError {
    /// Plane index outside the valid `1..=3` range.
    #[error("invalid plane index {0}; expected 1..=3")]
    InvalidPlaneIndex(u8),
    /// Threshold Protocol level outside the valid `0..=8` range.
    #[error("invalid threshold protocol {0}; expected 0..=8")]
    InvalidThresholdProtocol(u8),
    /// Referenced node does not exist in the map.
    #[error("unknown domain node {0}")]
    UnknownNode(NodeId),
    /// Attempted transition violates the plane DAG outgoing edge list.
    #[error("illegal node transition from {from} to {to}")]
    IllegalNodeTransition {
        /// Current node identifier.
        from: NodeId,
        /// Requested destination node identifier.
        to: NodeId,
    },
    /// Co-op seat count outside `2..=4`.
    #[error("invalid co-op seat count {0}; expected 2..=4")]
    InvalidCoOpSeats(usize),
    /// Duplicate player ID supplied when constructing co-op seats.
    #[error("duplicate co-op seat for player {0}")]
    DuplicateSeat(PlayerId),
    /// Designated co-op leader was not included in the seat list.
    #[error("co-op leader {0} is not seated in expedition")]
    LeaderNotSeated(PlayerId),
    /// Operation referenced a player not seated in the expedition.
    #[error("player {0} is not part of this expedition")]
    PlayerNotInExpedition(PlayerId),
    /// Squad max HP must be strictly positive.
    #[error("invalid squad max HP {0}; expected > 0")]
    InvalidSquadHp(u32),
    /// Snapshot serialization or deserialization failure.
    #[error("snapshot serialization error: {0}")]
    Serialization(String),
}

/// Portable summary extracted from a completed or in-progress run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunSaveFile {
    /// Original deterministic run seed.
    pub seed: u64,
    /// Threshold Protocol difficulty tier.
    pub protocol: ThresholdProtocol,
    /// Solo or co-op seating metadata.
    pub mode: ExpeditionMode,
    /// Blessings held by each seated player.
    pub blessings: BTreeMap<PlayerId, Vec<Blessing>>,
    /// All curios acquired during the run.
    pub curios: Vec<Curio>,
    /// Computed activation state of every catalog equation.
    pub equations_status: Vec<(String, EquationStatus)>,
    /// Golden Blood Boons held by the expedition.
    pub boons: Vec<GoldenBloodBoon>,
    /// Remaining shared squad HP.
    pub squad_hp_remaining: u32,
}

/// Complete serializable state of a headless Divergent Universe expedition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoguelikeRunState {
    /// Deterministic RNG persisted across snapshots.
    pub rng: RunRng,
    /// Generated 3-plane domain map.
    pub map: PlaneMap,
    /// Solo or 2-4 player co-op configuration.
    pub mode: ExpeditionMode,
    /// Active Threshold Protocol difficulty tier (`0..=8`).
    pub protocol: ThresholdProtocol,
    /// Shared squad health pool.
    pub squad_hp: SquadHp,
    /// Blessings organized deterministically by seated [`PlayerId`].
    pub blessings_by_player: BTreeMap<PlayerId, Vec<Blessing>>,
    /// Curios carried by the expedition.
    pub curios: Vec<Curio>,
    /// Golden Blood Boons carried by the expedition.
    pub boons: Vec<GoldenBloodBoon>,
    /// Catalog of dual-path equations evaluated against pooled blessings.
    pub equation_catalog: Vec<DivergentEquation>,
    /// Node currently occupied by the expedition.
    pub current_node: NodeId,
    /// Current ambient day/night cycle phase.
    pub day_night_phase: DayNightPhase,
}

impl RoguelikeRunState {
    /// Creates a new expedition seeded deterministically at plane 1 row 0.
    pub fn new(
        seed: u64,
        mode: ExpeditionMode,
        protocol: ThresholdProtocol,
        max_squad_hp: u32,
        equation_catalog: Vec<DivergentEquation>,
    ) -> Result<Self, RoguelikeError> {
        let squad_hp = SquadHp::new(max_squad_hp)?;
        let mut rng = RunRng::new(seed);
        let mut map = PlaneMap::generate(seed, &mut rng);
        let current_node = map.planes[0][0].id;
        map.planes[0][0].visited = VisitState::Current;

        let mut blessings_by_player = BTreeMap::new();
        for &seat in mode.seats() {
            blessings_by_player.insert(seat, Vec::new());
        }

        Ok(Self {
            rng,
            map,
            mode,
            protocol,
            squad_hp,
            blessings_by_player,
            curios: Vec::new(),
            boons: Vec::new(),
            equation_catalog,
            current_node,
            day_night_phase: DayNightPhase::Day,
        })
    }

    /// Grants `blessing` to a seated `player`.
    pub fn add_blessing(
        &mut self,
        player: PlayerId,
        blessing: Blessing,
    ) -> Result<(), RoguelikeError> {
        if !self.mode.contains(player) {
            return Err(RoguelikeError::PlayerNotInExpedition(player));
        }
        self.blessings_by_player
            .entry(player)
            .or_default()
            .push(blessing);
        Ok(())
    }

    /// Adds a curio to the expedition inventory.
    pub fn add_curio(&mut self, curio: Curio) {
        self.curios.push(curio);
    }

    /// Adds a Golden Blood Boon to the expedition.
    pub fn add_boon(&mut self, boon: GoldenBloodBoon) {
        self.boons.push(boon);
    }

    /// Advances the ambient day/night cycle and toggles every held boon.
    pub fn advance_day_night_cycle(&mut self) -> DayNightPhase {
        self.day_night_phase = self.day_night_phase.toggle();
        for boon in &mut self.boons {
            let _ = boon.advance_cycle();
        }
        self.day_night_phase
    }

    /// Validates and moves the expedition along an outgoing edge to `target`.
    pub fn move_to_node(&mut self, target: NodeId) -> Result<DomainNode, RoguelikeError> {
        let node = select_next_node(&mut self.map, self.current_node, target)?;
        self.current_node = target;
        Ok(node)
    }

    /// Evaluates every catalog equation across the pooled blessings of all seats.
    #[must_use]
    pub fn evaluate_equations(&self) -> Vec<(String, EquationStatus)> {
        let counts = pooled_path_counts(&self.blessings_by_player);
        evaluate_equations_from_counts(&counts, &self.equation_catalog)
    }

    /// Extracts a portable [`RunSaveFile`] snapshot of run progression.
    #[must_use]
    pub fn extract_save_file(&self) -> RunSaveFile {
        RunSaveFile {
            seed: self.map.seed,
            protocol: self.protocol,
            mode: self.mode.clone(),
            blessings: self.blessings_by_player.clone(),
            curios: self.curios.clone(),
            equations_status: self.evaluate_equations(),
            boons: self.boons.clone(),
            squad_hp_remaining: self.squad_hp.current,
        }
    }

    /// Serializes the full run state into deterministic JSON.
    pub fn to_snapshot_json(&self) -> Result<String, RoguelikeError> {
        serde_json::to_string(self).map_err(|err| RoguelikeError::Serialization(err.to_string()))
    }

    /// Restores a full run state from a JSON snapshot.
    pub fn from_snapshot_json(json: &str) -> Result<Self, RoguelikeError> {
        let state: Self = serde_json::from_str(json)
            .map_err(|err| RoguelikeError::Serialization(err.to_string()))?;
        if state.squad_hp.max == 0 {
            return Err(RoguelikeError::InvalidSquadHp(state.squad_hp.max));
        }
        if state.squad_hp.current > state.squad_hp.max {
            return Err(RoguelikeError::Serialization(format!(
                "squad_hp.current ({}) exceeds max ({})",
                state.squad_hp.current, state.squad_hp.max
            )));
        }
        if state.protocol.level() > MAX_THRESHOLD_PROTOCOL {
            return Err(RoguelikeError::InvalidThresholdProtocol(
                state.protocol.level(),
            ));
        }
        if let ExpeditionMode::CoOp { seats, leader } = &state.mode {
            let _ = ExpeditionMode::co_op(seats.clone(), *leader)?;
        }
        if state.map.planes.len() != usize::from(PLANE_COUNT) {
            return Err(RoguelikeError::Serialization(format!(
                "expected {PLANE_COUNT} planes, found {}",
                state.map.planes.len()
            )));
        }
        for plane in &state.map.planes {
            if plane.is_empty() {
                return Err(RoguelikeError::Serialization(
                    "plane must contain at least one node".to_string(),
                ));
            }
            for node in plane {
                let _ = PlaneIndex::new(node.plane.get())?;
            }
        }
        if state.map.node(state.current_node).is_none() {
            return Err(RoguelikeError::UnknownNode(state.current_node));
        }
        Ok(state)
    }
}
