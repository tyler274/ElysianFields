//! Unified `OracleTrace` intermediate representation and bridge into `ef-mtg-scenario-dsl`.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_corpus::fnv1a_64;
use ef_mtg_oracle::{CoverageMetrics, compile_oracle_text};
use ef_mtg_rules::{
    CardDefId, CardKind, ColorIdentity, CommanderStatus, FormatRules, ManaCost, ObjectId,
    ObjectMetadata, Phase, PlayerId, SpellTiming, SummoningSickness, TargetRequirement, ZoneKind,
};
use ef_mtg_scenario_dsl::{ScenarioBuilder, ScenarioCategory, ScenarioStep};
use serde::{Deserialize, Serialize};

use crate::error::XmageOracleError;

/// Origin format from which an [`OracleTrace`] was constructed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceSourceKind {
    /// XMage `CardTestPlayerBase` 1v1 Java test snippet.
    XmageSinglePlayer,
    /// XMage `CardTestMultiPlayerBase` multiplayer Java test snippet.
    XmageMultiPlayer,
    /// Card-Forge text game log.
    CardForge,
    /// MTGO / MORT text game log.
    MtgoMort,
    /// Cockatrice text game log.
    Cockatrice,
    /// Native Elysian Fields engine execution trace.
    NativeEngine,
}

impl TraceSourceKind {
    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::XmageSinglePlayer => "xmage_single_player",
            Self::XmageMultiPlayer => "xmage_multi_player",
            Self::CardForge => "card_forge",
            Self::MtgoMort => "mtgo_mort",
            Self::Cockatrice => "cockatrice",
            Self::NativeEngine => "native_engine",
        }
    }
}

/// Maximum input bytes accepted by text log and XMage DSL parsers.
pub const MAX_ORACLE_INPUT_BYTES: usize = 16 * 1024 * 1024;

/// Maximum card copies expanded by `PlaceCard` / `addCard` during transpilation.
pub const MAX_PLACE_CARD_COPIES: u32 = 1024;

/// Normalized turn phase or step aligned with CR 500-514.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TracePhase {
    /// Untap step (CR 502).
    Untap,
    /// Upkeep step (CR 503).
    Upkeep,
    /// Draw step (CR 504).
    Draw,
    /// Precombat main phase (CR 505).
    PrecombatMain,
    /// Beginning of combat step (CR 507).
    BeginCombat,
    /// Declare attackers step (CR 508).
    DeclareAttackers,
    /// Declare blockers step (CR 509).
    DeclareBlockers,
    /// Combat damage step (CR 510).
    CombatDamage,
    /// End of combat step (CR 511).
    EndCombat,
    /// Postcombat main phase (CR 505).
    PostcombatMain,
    /// End step (CR 513).
    End,
    /// Cleanup step (CR 514).
    Cleanup,
}

impl TracePhase {
    /// Parses phase names from XMage `PhaseStep.*`, Forge, MTGO, or Cockatrice logs.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw
            .trim()
            .trim_start_matches("PhaseStep.")
            .to_ascii_uppercase()
            .replace([' ', '-', '.'], "_");
        match trimmed.as_str() {
            "UNTAP" => Some(Self::Untap),
            "UPKEEP" => Some(Self::Upkeep),
            "DRAW" => Some(Self::Draw),
            "PRECOMBAT_MAIN" | "MAIN1" | "MAIN_1" | "FIRST_MAIN" | "PRECOMBAT" => {
                Some(Self::PrecombatMain)
            }
            "BEGIN_COMBAT" | "BEGINNING_OF_COMBAT" | "COMBAT_BEGIN" | "COMBAT" => {
                Some(Self::BeginCombat)
            }
            "DECLARE_ATTACKERS" | "ATTACKERS" | "COMBAT_DECLARE_ATTACKERS" => {
                Some(Self::DeclareAttackers)
            }
            "DECLARE_BLOCKERS" | "BLOCKERS" | "COMBAT_DECLARE_BLOCKERS" => {
                Some(Self::DeclareBlockers)
            }
            "COMBAT_DAMAGE" | "FIRST_COMBAT_DAMAGE" | "DAMAGE" => Some(Self::CombatDamage),
            "END_COMBAT" | "END_OF_COMBAT" => Some(Self::EndCombat),
            "POSTCOMBAT_MAIN" | "MAIN2" | "MAIN_2" | "SECOND_MAIN" | "POSTCOMBAT" => {
                Some(Self::PostcombatMain)
            }
            "END_TURN" | "END_STEP" | "END" | "ENDING" => Some(Self::End),
            "CLEANUP" => Some(Self::Cleanup),
            _ => None,
        }
    }

    /// Maps into the canonical `ef-mtg-rules` [`Phase`].
    #[must_use]
    pub const fn to_rules_phase(self) -> Phase {
        use ef_mtg_rules::{BeginningStep, CombatStep, EndingStep};
        match self {
            Self::Untap => Phase::Beginning(BeginningStep::Untap),
            Self::Upkeep => Phase::Beginning(BeginningStep::Upkeep),
            Self::Draw => Phase::Beginning(BeginningStep::Draw),
            Self::PrecombatMain => Phase::PrecombatMain,
            Self::BeginCombat => Phase::Combat(CombatStep::BeginningOfCombat),
            Self::DeclareAttackers => Phase::Combat(CombatStep::DeclareAttackers),
            Self::DeclareBlockers => Phase::Combat(CombatStep::DeclareBlockers),
            Self::CombatDamage => Phase::Combat(CombatStep::CombatDamage),
            Self::EndCombat => Phase::Combat(CombatStep::EndOfCombat),
            Self::PostcombatMain => Phase::PostcombatMain,
            Self::End => Phase::Ending(EndingStep::End),
            Self::Cleanup => Phase::Ending(EndingStep::Cleanup),
        }
    }

    /// Ordinal step index within a single turn (`0..12`).
    #[must_use]
    pub const fn step_index(self) -> usize {
        match self {
            Self::Untap => 0,
            Self::Upkeep => 1,
            Self::Draw => 2,
            Self::PrecombatMain => 3,
            Self::BeginCombat => 4,
            Self::DeclareAttackers => 5,
            Self::DeclareBlockers => 6,
            Self::CombatDamage => 7,
            Self::EndCombat => 8,
            Self::PostcombatMain => 9,
            Self::End => 10,
            Self::Cleanup => 11,
        }
    }
}

/// Normalized zone identifier aligned with CR 400.1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceZone {
    /// Library zone.
    Library,
    /// Hand zone.
    Hand,
    /// Battlefield zone.
    Battlefield,
    /// Graveyard zone.
    Graveyard,
    /// LIFO stack zone.
    Stack,
    /// Exile zone.
    Exile,
    /// Command zone.
    Command,
}

impl TraceZone {
    /// Parses zone names from XMage `Zone.*`, Forge, MTGO, or Cockatrice logs.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let normalized = raw
            .trim()
            .trim_start_matches("Zone.")
            .to_ascii_uppercase()
            .replace([' ', '-'], "_");
        match normalized.as_str() {
            "LIBRARY" | "DECK" => Some(Self::Library),
            "HAND" => Some(Self::Hand),
            "BATTLEFIELD" | "TABLE" | "PLAY" | "IN_PLAY" => Some(Self::Battlefield),
            "GRAVEYARD" | "GRAVE" | "GY" => Some(Self::Graveyard),
            "STACK" => Some(Self::Stack),
            "EXILE" | "EXILED" | "RFG" => Some(Self::Exile),
            "COMMAND" | "COMMAND_ZONE" => Some(Self::Command),
            _ => None,
        }
    }

    /// Maps into the canonical `ef-mtg-rules` [`ZoneKind`].
    #[must_use]
    pub const fn to_zone_kind(self) -> ZoneKind {
        match self {
            Self::Library => ZoneKind::Library,
            Self::Hand => ZoneKind::Hand,
            Self::Battlefield => ZoneKind::Battlefield,
            Self::Graveyard => ZoneKind::Graveyard,
            Self::Stack => ZoneKind::Stack,
            Self::Exile => ZoneKind::Exile,
            Self::Command => ZoneKind::Command,
        }
    }
}

/// Single normalized event recorded inside an [`OracleTrace`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceEvent {
    /// Explicitly initializes or overwrites a player's life total.
    SetLife {
        /// Canonical player name.
        player: String,
        /// Exact life total.
        life: i32,
    },
    /// Applies a relative life delta (damage, life loss, or life gain).
    LifeChange {
        /// Canonical player name.
        player: String,
        /// Signed life change (negative for damage/loss, positive for gain).
        delta: i32,
        /// Optional authoritative resulting life total emitted by the log.
        new_life: Option<i32>,
        /// Optional source description.
        source: Option<String>,
    },
    /// Places `count` copies of `card_name` into `zone` for `player` during setup.
    PlaceCard {
        /// Target zone.
        zone: TraceZone,
        /// Owning/controlling player.
        player: String,
        /// Card name.
        card_name: String,
        /// Number of copies placed.
        count: u32,
    },
    /// Marks the beginning of a turn.
    TurnMarker {
        /// One-based turn number.
        turn: u32,
        /// Active player identifier.
        active_player: String,
    },
    /// Marks a transition into a turn phase/step.
    PhaseMarker {
        /// One-based turn number.
        turn: u32,
        /// Entered phase or step.
        phase: TracePhase,
    },
    /// Player casts a spell.
    CastSpell {
        /// Casting player.
        player: String,
        /// Spell card name.
        card_name: String,
        /// Optional phase where the spell was cast.
        phase: Option<TracePhase>,
        /// Optional explicit target labels.
        targets: Vec<String>,
    },
    /// Player activates an ability of a permanent or card.
    ActivateAbility {
        /// Activating player.
        player: String,
        /// Source card name or ability text.
        card_name: String,
        /// Optional phase.
        phase: Option<TracePhase>,
        /// Optional ability description.
        description: Option<String>,
    },
    /// Scripted choice response (`setChoice`).
    SetChoice {
        /// Optional choosing player.
        player: Option<String>,
        /// Selected choice label.
        choice: String,
    },
    /// Scripted target selection (`addTarget`).
    AddTarget {
        /// Targeting player.
        player: String,
        /// Target label.
        target: String,
    },
    /// Declares an attacking creature.
    DeclareAttacker {
        /// Attacking player.
        player: String,
        /// Attacking creature name.
        card_name: String,
        /// Optional defending player or planeswalker.
        defender: Option<String>,
    },
    /// Declares a blocking creature.
    DeclareBlocker {
        /// Blocking player.
        player: String,
        /// Blocking creature name.
        card_name: String,
        /// Blocked attacker name.
        attacker: String,
    },
    /// Moves a card between zones.
    ZoneMove {
        /// Owning/controlling player.
        player: String,
        /// Card name.
        card_name: String,
        /// Optional origin zone.
        from: Option<TraceZone>,
        /// Destination zone.
        to: TraceZone,
    },
    /// Adds or removes counters on a permanent.
    CounterChange {
        /// Controller player.
        player: String,
        /// Card name.
        card_name: String,
        /// Counter type token (for example, `"+1/+1"` or `"loyalty"`).
        counter_kind: String,
        /// Signed delta.
        delta: i32,
    },
    /// Player draws `count` cards.
    DrawCards {
        /// Drawing player.
        player: String,
        /// Number of cards drawn.
        count: u32,
    },
    /// Player won the game.
    PlayerWon {
        /// Winning player.
        player: String,
    },
    /// Player lost the game.
    PlayerLost {
        /// Eliminated player.
        player: String,
        /// Optional loss reason.
        reason: Option<String>,
    },
    /// XMage `setStopAt(turn, phase)` execution boundary.
    StopAt {
        /// Target turn number.
        turn: u32,
        /// Target stop phase.
        phase: TracePhase,
        /// Active player context if known.
        player: String,
    },
}

/// Declarative post-execution assertion extracted from a test snippet or trace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraceAssertion {
    /// Expected exact player life total.
    Life {
        /// Checked player.
        player: String,
        /// Expected life total.
        expected: i32,
    },
    /// Expected count of permanents with `card_name` controlled by `player`.
    PermanentCount {
        /// Controlling player.
        player: String,
        /// Card name.
        card_name: String,
        /// Expected permanent count.
        expected: u32,
    },
    /// Expected total cards in `player`'s graveyard.
    GraveyardCount {
        /// Checked player.
        player: String,
        /// Expected card count.
        expected: u32,
    },
    /// Expected total cards in `player`'s hand.
    HandCount {
        /// Checked player.
        player: String,
        /// Expected card count.
        expected: u32,
    },
    /// Expected card count in an arbitrary zone (optionally filtered by card name).
    ZoneCardCount {
        /// Checked player.
        player: String,
        /// Checked zone.
        zone: TraceZone,
        /// Optional card name filter.
        card_name: Option<String>,
        /// Expected count.
        expected: u32,
    },
    /// Expected creature power/toughness on the battlefield.
    PowerToughness {
        /// Controlling player.
        player: String,
        /// Creature card name.
        card_name: String,
        /// Expected power.
        power: i32,
        /// Expected toughness.
        toughness: i32,
    },
    /// Expected counter count on a permanent.
    CounterCount {
        /// Controlling player.
        player: String,
        /// Permanent name.
        card_name: String,
        /// Counter type token.
        counter_kind: String,
        /// Expected counter count.
        expected: u32,
    },
    /// Expected game winner.
    Winner {
        /// Winning player.
        player: String,
    },
}

/// Complete normalized trace emitted by the XMage transpiler or text game log parsers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OracleTrace {
    /// Stable identifier for this trace.
    pub id: String,
    /// Human-readable scenario or log label.
    pub name: String,
    /// Source parser/transpiler format.
    pub source_kind: TraceSourceKind,
    /// Rules format (`Standard` for 1v1, `Commander` for 4p multiplayer).
    pub format: FormatRules,
    /// Ordered seated player identifiers.
    pub players: Vec<String>,
    /// Chronological sequence of normalized events.
    pub events: Vec<TraceEvent>,
    /// Post-trace assertions to verify.
    pub assertions: Vec<TraceAssertion>,
    /// Optional non-fatal parser notes.
    pub notes: Vec<String>,
}

/// Materialized game state projection used by the differential oracle comparator.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct TraceSnapshot {
    /// Final life totals keyed by canonical player name.
    pub life: BTreeMap<String, i32>,
    /// Total object counts per `(player, zone)`.
    pub zone_counts: BTreeMap<(String, TraceZone), u32>,
    /// Permanent counts per `(player, card_name)`.
    pub permanent_counts: BTreeMap<(String, String), u32>,
    /// Counter totals per `(player, card_name, counter_kind)`.
    pub counters: BTreeMap<(String, String, String), u32>,
    /// Known creature power/toughness pairs per `(player, card_name)`.
    pub power_toughness: BTreeMap<(String, String), (i32, i32)>,
    /// Eliminated players.
    pub eliminated: BTreeSet<String>,
    /// Winning player if decided.
    pub winner: Option<String>,
    /// Last turn marker observed.
    pub last_turn: u32,
    /// Last phase marker observed.
    pub last_phase: Option<TracePhase>,
}

impl OracleTrace {
    /// Creates an empty trace initialized with the provided metadata.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        source_kind: TraceSourceKind,
        format: FormatRules,
        players: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            source_kind,
            format,
            players,
            events: Vec::new(),
            assertions: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Number of normalized events recorded.
    #[must_use]
    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    /// Number of assertions attached to this trace.
    #[must_use]
    pub fn assertion_count(&self) -> usize {
        self.assertions.len()
    }

    /// Maps canonical player names in seat order to [`PlayerId`] (`1..=N`).
    #[must_use]
    pub fn player_id_map(&self) -> BTreeMap<String, PlayerId> {
        self.players
            .iter()
            .enumerate()
            .map(|(idx, name)| {
                let id = u32::try_from(idx.saturating_add(1)).unwrap_or(u32::MAX);
                (name.clone(), PlayerId(id))
            })
            .collect()
    }

    /// Computes a deterministic 64-bit FNV-1a digest over the canonical JSON serialization.
    ///
    /// # Errors
    /// Returns [`XmageOracleError::Serialization`] if serialization unexpectedly fails.
    pub fn canonical_digest(&self) -> Result<u64, XmageOracleError> {
        let encoded = serde_json::to_vec(self)?;
        Ok(fnv1a_64(&encoded))
    }

    /// Projects setup placements and trace events into a comparable [`TraceSnapshot`].
    #[must_use]
    pub fn simulate_snapshot(&self) -> TraceSnapshot {
        let mut snap = TraceSnapshot::default();
        let starting_life = self.format.starting_life();
        for player in &self.players {
            snap.life.insert(player.clone(), starting_life);
        }

        for event in &self.events {
            match event {
                TraceEvent::SetLife { player, life } => {
                    snap.life.insert(player.clone(), *life);
                }
                TraceEvent::LifeChange {
                    player,
                    delta,
                    new_life,
                    ..
                } => {
                    let current = snap.life.get(player).copied().unwrap_or(starting_life);
                    let updated = new_life.unwrap_or_else(|| current.saturating_add(*delta));
                    snap.life.insert(player.clone(), updated);
                }
                TraceEvent::PlaceCard {
                    zone,
                    player,
                    card_name,
                    count,
                } => {
                    let entry = snap.zone_counts.entry((player.clone(), *zone)).or_insert(0);
                    *entry = entry.saturating_add(*count);
                    if *zone == TraceZone::Battlefield {
                        let perm = snap
                            .permanent_counts
                            .entry((player.clone(), card_name.clone()))
                            .or_insert(0);
                        *perm = perm.saturating_add(*count);
                    }
                }
                TraceEvent::TurnMarker { turn, .. } => {
                    snap.last_turn = (*turn).max(snap.last_turn);
                }
                TraceEvent::PhaseMarker { turn, phase } => {
                    snap.last_turn = (*turn).max(snap.last_turn);
                    snap.last_phase = Some(*phase);
                }
                TraceEvent::CastSpell { .. }
                | TraceEvent::ActivateAbility { .. }
                | TraceEvent::SetChoice { .. }
                | TraceEvent::AddTarget { .. }
                | TraceEvent::DeclareAttacker { .. }
                | TraceEvent::DeclareBlocker { .. } => {}
                TraceEvent::ZoneMove {
                    player,
                    card_name,
                    from,
                    to,
                } => {
                    if let Some(origin) = from {
                        let entry = snap
                            .zone_counts
                            .entry((player.clone(), *origin))
                            .or_insert(0);
                        *entry = entry.saturating_sub(1);
                        if *origin == TraceZone::Battlefield {
                            let perm = snap
                                .permanent_counts
                                .entry((player.clone(), card_name.clone()))
                                .or_insert(0);
                            *perm = perm.saturating_sub(1);
                        }
                    }
                    let dst = snap.zone_counts.entry((player.clone(), *to)).or_insert(0);
                    *dst = dst.saturating_add(1);
                    if *to == TraceZone::Battlefield {
                        let perm = snap
                            .permanent_counts
                            .entry((player.clone(), card_name.clone()))
                            .or_insert(0);
                        *perm = perm.saturating_add(1);
                    }
                }
                TraceEvent::CounterChange {
                    player,
                    card_name,
                    counter_kind,
                    delta,
                } => {
                    let key = (player.clone(), card_name.clone(), counter_kind.clone());
                    let cur = i64::from(snap.counters.get(&key).copied().unwrap_or(0));
                    let next = u32::try_from(cur.saturating_add(i64::from(*delta)).max(0))
                        .unwrap_or(u32::MAX);
                    snap.counters.insert(key, next);
                }
                TraceEvent::DrawCards { player, count } => {
                    let lib = snap
                        .zone_counts
                        .entry((player.clone(), TraceZone::Library))
                        .or_insert(0);
                    *lib = lib.saturating_sub(*count);
                    let hand = snap
                        .zone_counts
                        .entry((player.clone(), TraceZone::Hand))
                        .or_insert(0);
                    *hand = hand.saturating_add(*count);
                }
                TraceEvent::PlayerWon { player } => {
                    snap.winner = Some(player.clone());
                }
                TraceEvent::PlayerLost { player, .. } => {
                    snap.eliminated.insert(player.clone());
                }
                TraceEvent::StopAt { turn, phase, .. } => {
                    snap.last_turn = (*turn).max(snap.last_turn);
                    snap.last_phase = Some(*phase);
                }
            }
        }

        // Seed expected P/T hints from assertions when present so comparisons stay informative.
        for assertion in &self.assertions {
            if let TraceAssertion::PowerToughness {
                player,
                card_name,
                power,
                toughness,
            } = assertion
            {
                snap.power_toughness
                    .entry((player.clone(), card_name.clone()))
                    .or_insert((*power, *toughness));
            }
        }

        snap
    }

    /// Compiles representative oracle rules text via `ef-mtg-oracle` to verify bridge wiring.
    #[must_use]
    pub fn compile_oracle_coverage(oracle_text: &str) -> CoverageMetrics {
        let (_ir, metrics) = compile_oracle_text(oracle_text);
        metrics
    }

    /// Transpiles this [`OracleTrace`] into an executable `ef-mtg-scenario-dsl` [`ScenarioBuilder`].
    ///
    /// # Errors
    /// Returns [`XmageOracleError::ScenarioConversion`] if an event or assertion references an
    /// unknown player not present in `self.players`.
    pub fn to_scenario_builder(&self) -> Result<ScenarioBuilder, XmageOracleError> {
        let player_ids = self.player_id_map();
        if player_ids.is_empty() {
            return Err(XmageOracleError::ScenarioConversion {
                detail: "trace contains zero players".to_owned(),
            });
        }
        let ordered_players: Vec<PlayerId> = self
            .players
            .iter()
            .filter_map(|p| player_ids.get(p).copied())
            .collect();

        let category = if self.format == FormatRules::Commander {
            ScenarioCategory::CommanderRules
        } else {
            ScenarioCategory::StackPriority
        };

        let mut builder = ScenarioBuilder::new(&self.id, &self.name, category)
            .with_format(self.format)
            .with_players(ordered_players)
            .cr_ref("CR 400.1")
            .cr_ref("CR 500");

        let mut next_obj_id: u64 = 1;
        let resolve_player = |name: &str| -> Result<PlayerId, XmageOracleError> {
            player_ids
                .get(name)
                .copied()
                .ok_or_else(|| XmageOracleError::ScenarioConversion {
                    detail: format!("unknown player `{name}`"),
                })
        };

        let snapshot = self.simulate_snapshot();
        for event in &self.events {
            match event {
                TraceEvent::SetLife { player, life } => {
                    let pid = resolve_player(player)?;
                    builder = builder.set_life(pid, *life);
                }
                TraceEvent::LifeChange { player, .. } => {
                    let pid = resolve_player(player)?;
                    if let Some(&updated) = snapshot.life.get(player) {
                        builder = builder.set_life(pid, updated);
                    }
                }
                TraceEvent::PlaceCard {
                    zone,
                    player,
                    card_name,
                    count,
                } => {
                    if *count > MAX_PLACE_CARD_COPIES {
                        return Err(XmageOracleError::ScenarioConversion {
                            detail: format!(
                                "card `{card_name}` count {count} exceeds max {MAX_PLACE_CARD_COPIES}"
                            ),
                        });
                    }
                    let pid = resolve_player(player)?;
                    for _ in 0..*count {
                        let oid = ObjectId(next_obj_id);
                        next_obj_id = next_obj_id.saturating_add(1);
                        let meta = ObjectMetadata {
                            object_id: oid,
                            card_def_id: CardDefId::new(slugify_card_name(card_name)),
                            name: card_name.clone(),
                            owner: pid,
                            controller: pid,
                            kind: infer_card_kind(card_name),
                            timing: SpellTiming::Sorcery,
                            mana_cost: ManaCost::default(),
                            mana_production: Vec::new(),
                            power_toughness: None,
                            keywords: BTreeSet::new(),
                            commander_status: if *zone == TraceZone::Command {
                                CommanderStatus::Commander
                            } else {
                                CommanderStatus::Standard
                            },
                            target_requirement: TargetRequirement::None,
                            spell_effect: None,
                            abilities: Vec::new(),
                            summoning_sickness: SummoningSickness::Sick,
                            types: Vec::new(),
                            color_identity: ColorIdentity::default(),
                        };
                        let owner = match zone {
                            TraceZone::Battlefield | TraceZone::Exile | TraceZone::Stack => None,
                            _ => Some(pid),
                        };
                        builder = builder.register_card(meta, zone.to_zone_kind(), owner);
                    }
                }
                TraceEvent::StopAt { phase, .. } => {
                    builder = builder.step(ScenarioStep::AdvancePhase {
                        steps: phase.step_index().max(1),
                    });
                }
                TraceEvent::PlayerLost { player, .. } => {
                    let pid = resolve_player(player)?;
                    builder = builder.step(ScenarioStep::EliminatePlayer { player: pid });
                }
                _ => {}
            }
        }

        for assertion in &self.assertions {
            match assertion {
                TraceAssertion::Life { player, expected } => {
                    let pid = resolve_player(player)?;
                    builder = builder.assert_life(pid, *expected);
                }
                TraceAssertion::Winner { player } => {
                    let pid = resolve_player(player)?;
                    builder = builder.assert_winner(Some(pid));
                }
                _ => {}
            }
        }

        Ok(builder)
    }
}

fn slugify_card_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches('_')
        .to_owned()
}

fn infer_card_kind(name: &str) -> CardKind {
    let lower = name.to_ascii_lowercase();
    if lower.contains("mountain")
        || lower.contains("island")
        || lower.contains("plains")
        || lower.contains("swamp")
        || lower.contains("forest")
        || lower.contains("command tower")
    {
        CardKind::Land
    } else if lower.contains("bolt") || lower.contains("counterspell") || lower.contains("path") {
        CardKind::Instant
    } else if lower.contains("ring") || lower.contains("signet") || lower.contains("crypt") {
        CardKind::Artifact
    } else {
        CardKind::Creature
    }
}
