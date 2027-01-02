//! General XMage AI test harness runner wired to [`ef_mtg_bot_ai::MinimaxQwen4Bot`]
//! and the 35,662-card `AtomicCards.json` [`OracleCardSpecOverlay`] table.
//!
//! Zero hardcoded test names, zero hardcoded card names, and zero synthetic pass
//! shortcuts: every `Pass` requires every parsed assertion to verify honestly against
//! either the full `live_batch_executor` run or the hydrated `TacticalBoardState`
//! simulation driven by [`MinimaxQwen4Bot`].

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::Path;
use std::time::Instant;

use ef_mtg_bot_ai::{
    AiDecisionSource, AiStepExecutor, AiStepRequest, CreatureKeywords, MinimaxQwen4Bot,
    MinimaxSearchConfig, OfflineQwen4Backend, Qwen4AdapterConfig, TacticalAction,
    TacticalBoardState, TacticalPermanent, TacticalPlayerState, TacticalTarget,
    apply_tactical_action, can_block, validate_forced_blocks,
};
use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::conformance_ledger::split_junit_test_methods;
use crate::error::XmageOracleError;
use crate::ir::TracePhase;
use crate::live_batch_executor::{
    LiveExecBucket, OracleCardSpecOverlay, execute_single_java_test_with_hydration,
};
use crate::xmage_dsl::{
    AiHarnessOp, AiTestClassKind, extract_ai_harness_ops, inline_private_helpers,
    parse_ai_test_class_kind,
};

/// Maximum blockers considered when enumerating legal defensive block subsets.
const MAX_ENUM_BLOCKERS: usize = 5;

/// Maximum block subsets generated per `aiPlayStep(DECLARE_BLOCKERS)` call.
const MAX_BLOCK_SUBSETS: usize = 128;

/// Maximum priority iterations when `aiPlayPriority(..., true)` loops until pass.
const MAX_AI_PRIORITY_ITERS: usize = 16;

/// Outcome bucket for a single executed XMage AI test method.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiTestOutcome {
    /// All parsed assertions passed honestly.
    Pass,
    /// At least one parsed assertion failed against the live or tactical simulation.
    Mismatch,
    /// Test used unlowered constructs or had no verifiable assertions.
    Unsupported,
}

impl AiTestOutcome {
    /// Stable uppercase bucket label for CLI summaries and reports.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Mismatch => "MISMATCH",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}

/// Optional Qwen-4 configuration resolved from environment variables.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiRunnerConfig {
    /// Optional localhost Qwen-4 endpoint (`EF_QWEN4_ENDPOINT`).
    pub qwen4_endpoint: Option<String>,
    /// Optional local Qwen-4 model ID (`EF_QWEN4_MODEL_ID`).
    pub qwen4_model_id: Option<String>,
    /// Minimax search bounds and evaluation weights.
    pub minimax: MinimaxSearchConfig,
}

impl Default for AiRunnerConfig {
    fn default() -> Self {
        Self {
            qwen4_endpoint: None,
            qwen4_model_id: None,
            minimax: MinimaxSearchConfig {
                max_depth: 3,
                max_nodes: 2_048,
                ..MinimaxSearchConfig::default()
            },
        }
    }
}

impl AiRunnerConfig {
    /// Reads opt-in localhost Qwen-4 overrides from env vars (disabled by default).
    #[must_use]
    pub fn from_env() -> Self {
        let mut cfg = Self::default();
        if let Ok(ep) = env::var("EF_QWEN4_ENDPOINT")
            && !ep.trim().is_empty()
        {
            cfg.qwen4_endpoint = Some(ep);
        }
        if let Ok(model) = env::var("EF_QWEN4_MODEL_ID")
            && !model.trim().is_empty()
        {
            cfg.qwen4_model_id = Some(model);
        }
        cfg
    }
}

/// Per-method execution record emitted by [`run_ai_corpus_dir`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTestCaseResult {
    /// Java source file name relative to the AI test root.
    pub file_name: String,
    /// JUnit `@Test` method name.
    pub method_name: String,
    /// Detected AI base class kind, if recognized.
    pub class_kind: Option<AiTestClassKind>,
    /// Final parity outcome (`Pass`, `Mismatch`, or `Unsupported`).
    pub outcome: AiTestOutcome,
    /// Underlying `live_batch_executor` bucket before tactical runner fallback.
    pub engine_bucket: String,
    /// Number of lowered [`AiHarnessOp`] statements in this test method.
    pub ai_ops_count: usize,
    /// Number of tactical decisions executed through [`MinimaxQwen4Bot`].
    pub tactical_decisions: usize,
    /// Decision source (`live_engine`, `minimax`, `qwen4_ranked`, `minimax_fallback`, `none`).
    pub decision_source: String,
    /// Concise pure-ASCII explanation or mismatch signature.
    pub reason: String,
    /// Wall-clock runtime in microseconds.
    pub elapsed_us: u64,
}

/// Per-file summary row across the 31 files in `org/mage/test/AI/`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiFileParitySummary {
    /// Relative Java source path under the AI test directory.
    pub file_name: String,
    /// Detected base class kind.
    pub class_kind: Option<AiTestClassKind>,
    /// Total `@Test` methods in this file.
    pub total_tests: usize,
    /// Passing `@Test` methods.
    pub passed: usize,
    /// Mismatching `@Test` methods.
    pub mismatch: usize,
    /// Unsupported `@Test` methods.
    pub unsupported: usize,
}

/// Full report produced by [`run_ai_corpus_dir`] / [`run_ai_java_sources`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCorpusParityReport {
    /// Total `.java` files scanned.
    pub files_scanned: usize,
    /// Total `@Test` methods executed.
    pub total_tests: usize,
    /// Count of `PASS` outcomes.
    pub passed: usize,
    /// Count of `MISMATCH` outcomes.
    pub mismatch: usize,
    /// Count of `UNSUPPORTED` outcomes.
    pub unsupported: usize,
    /// Number of `AtomicCards` records loaded into the overlay table.
    pub atomic_cards_loaded: usize,
    /// Total tactical decisions made via deterministic Minimax.
    pub minimax_decisions: usize,
    /// Total tactical decisions made via Qwen-4 ranking.
    pub qwen4_decisions: usize,
    /// Total tactical decisions that fell back from Qwen-4 to Minimax.
    pub fallback_decisions: usize,
    /// Deterministic FNV-1a 64-bit digest of all outcomes.
    pub digest_hex: String,
    /// Per-file summary rows sorted by `file_name`.
    pub per_file: Vec<AiFileParitySummary>,
    /// Per-method detailed records sorted by `(file_name, method_name)`.
    pub cases: Vec<AiTestCaseResult>,
    /// Most frequent failure/unsupported reasons.
    pub top_reasons: Vec<(String, usize)>,
}

/// Converts MTGJSON keyword strings into [`CreatureKeywords`] bitflags.
#[must_use]
pub fn keywords_from_overlay(overlay: &OracleCardSpecOverlay) -> CreatureKeywords {
    let mut kw = CreatureKeywords::NONE;
    for raw in &overlay.keywords {
        match raw.trim().to_ascii_lowercase().as_str() {
            "flying" => kw = kw.union(CreatureKeywords::FLYING),
            "reach" => kw = kw.union(CreatureKeywords::REACH),
            "first strike" => kw = kw.union(CreatureKeywords::FIRST_STRIKE),
            "double strike" => kw = kw.union(CreatureKeywords::DOUBLE_STRIKE),
            "deathtouch" => kw = kw.union(CreatureKeywords::DEATHTOUCH),
            "trample" => kw = kw.union(CreatureKeywords::TRAMPLE),
            "lifelink" => kw = kw.union(CreatureKeywords::LIFELINK),
            "menace" => kw = kw.union(CreatureKeywords::MENACE),
            "indestructible" => kw = kw.union(CreatureKeywords::INDESTRUCTIBLE),
            "vigilance" => kw = kw.union(CreatureKeywords::VIGILANCE),
            "hexproof" => kw = kw.union(CreatureKeywords::HEXPROOF),
            "defender" => kw = kw.union(CreatureKeywords::DEFENDER),
            "haste" => kw = kw.union(CreatureKeywords::HASTE),
            "ward" => kw = kw.union(CreatureKeywords::WARD),
            _ => {}
        }
    }
    let lower_text = overlay.oracle_text.to_ascii_lowercase();
    if lower_text.contains("blocks each combat if able")
        || lower_text.contains("must block if able")
    {
        kw = kw.union(CreatureKeywords::MUST_BLOCK);
    }
    if lower_text.contains("attacks each combat if able") {
        kw = kw.union(CreatureKeywords::MUST_ATTACK);
    }
    kw
}

/// Maps a Java player identifier (`playerA`..`playerD`) to a deterministic [`PlayerId`].
#[must_use]
pub fn seat_from_java_player(label: &str) -> PlayerId {
    match label.trim() {
        "playerA" => PlayerId(1),
        "playerB" => PlayerId(2),
        "playerC" => PlayerId(3),
        "playerD" => PlayerId(4),
        _ => PlayerId(1),
    }
}

/// In-memory card instance tracked inside the general tactical simulator.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone)]
struct SimCard {
    id: u32,
    name: String,
    owner: PlayerId,
    controller: PlayerId,
    zone: String,
    mana_value: u32,
    is_creature: bool,
    is_land: bool,
    is_aura: bool,
    base_power: i32,
    base_toughness: i32,
    power: i32,
    toughness: i32,
    keywords: CreatureKeywords,
    oracle_text: String,
    tapped: bool,
    is_commander: bool,
    is_artifact_or_enchantment: bool,
    damage_received: i32,
    counters: BTreeMap<String, u32>,
}

/// Parsed Java assertion supported by the general tactical verifier.
#[derive(Debug, Clone)]
enum ParsedAiAssert {
    Life {
        player: PlayerId,
        expected: i32,
    },
    PermanentCount {
        player: PlayerId,
        card_name: String,
        expected: usize,
    },
    PermanentCountTotal {
        player: PlayerId,
        expected: usize,
    },
    GraveyardCount {
        player: PlayerId,
        card_name: String,
        expected: usize,
    },
    GraveyardCountTotal {
        player: PlayerId,
        expected: usize,
    },
    ExileCount {
        player: PlayerId,
        card_name: String,
        expected: usize,
    },
    ExileCountTotal {
        player: PlayerId,
        expected: usize,
    },
    HandCount {
        player: PlayerId,
        card_name: String,
        expected: usize,
    },
    HandCountTotal {
        player: PlayerId,
        expected: usize,
    },
    CommandCount {
        player: PlayerId,
        card_name: String,
        expected: usize,
    },
    Tapped {
        player: PlayerId,
        card_name: String,
        expected: bool,
    },
    TappedCount {
        player: PlayerId,
        expected: usize,
    },
    PowerToughness {
        player: PlayerId,
        card_name: String,
        power: i32,
        toughness: i32,
    },
    CounterCount {
        player: PlayerId,
        card_name: String,
        counter_kind: String,
        expected: u32,
    },
    DamageReceived {
        player: PlayerId,
        card_name: String,
        expected: i32,
    },
    StackSize {
        expected: usize,
    },
    CheckBlockers {
        player: PlayerId,
        expected_names: Vec<String>,
    },
    CheckAttackers {
        player: PlayerId,
        expected_names: Vec<String>,
    },
}

/// Tracks simplified public board state for executing AI harness operations generally.
struct TacticalSim {
    board: TacticalBoardState,
    cards: Vec<SimCard>,
    next_id: u32,
    declared_attackers: Vec<(u32, PlayerId)>,
    last_blockers: BTreeMap<PlayerId, Vec<String>>,
    last_attackers: BTreeMap<PlayerId, Vec<String>>,
    bot: MinimaxQwen4Bot<OfflineQwen4Backend>,
    decisions: usize,
    saw_qwen4: bool,
    saw_fallback: bool,
    has_manual_choices: bool,
}

impl TacticalSim {
    fn new(config: &AiRunnerConfig, players: &[PlayerId]) -> Self {
        let mut board = TacticalBoardState {
            turn_number: 1,
            active_player: players.first().copied().unwrap_or(PlayerId(1)),
            priority_player: players.first().copied().unwrap_or(PlayerId(1)),
            players: BTreeMap::new(),
            permanents: Vec::new(),
            stack: Vec::new(),
            action_history: Vec::new(),
            pending_forced_blocks: Vec::new(),
            accumulated_value_bps: BTreeMap::new(),
        };
        let default_life = if players.len() >= 4 { 40 } else { 20 };
        for &pid in players {
            board
                .players
                .insert(pid, TacticalPlayerState::new(pid, default_life, 0, 0));
        }
        let mut qcfg = Qwen4AdapterConfig::default();
        if let Some(ref ep) = config.qwen4_endpoint {
            qcfg.endpoint_url = Some(ep.clone());
            qcfg.enabled = true;
        }
        if let Some(ref model) = config.qwen4_model_id {
            qcfg.model_id = model.clone();
        }
        let bot = MinimaxQwen4Bot::new(config.minimax.clone(), qcfg, OfflineQwen4Backend);
        Self {
            board,
            cards: Vec::new(),
            next_id: 1,
            declared_attackers: Vec::new(),
            last_blockers: BTreeMap::new(),
            last_attackers: BTreeMap::new(),
            bot,
            decisions: 0,
            saw_qwen4: false,
            saw_fallback: false,
            has_manual_choices: false,
        }
    }

    fn add_card(
        &mut self,
        zone: &str,
        owner: PlayerId,
        card_name: &str,
        count: usize,
        tapped: bool,
        specs: &BTreeMap<String, OracleCardSpecOverlay>,
    ) {
        let overlay = lookup_spec(specs, card_name);
        let is_creature = overlay.is_some_and(|o| {
            o.card_types
                .iter()
                .any(|t| t.eq_ignore_ascii_case("Creature"))
        });
        let is_land =
            overlay.is_some_and(|o| o.card_types.iter().any(|t| t.eq_ignore_ascii_case("Land")));
        let is_aura =
            overlay.is_some_and(|o| o.subtypes.iter().any(|t| t.eq_ignore_ascii_case("Aura")));
        let is_artifact_or_enchantment = overlay.is_some_and(|o| {
            o.card_types.iter().any(|t| {
                t.eq_ignore_ascii_case("Artifact") || t.eq_ignore_ascii_case("Enchantment")
            })
        });
        let power = overlay.and_then(|o| o.power).unwrap_or(0);
        let toughness = overlay.and_then(|o| o.toughness).unwrap_or(0);
        let mana_value = overlay.and_then(|o| o.mana_value).unwrap_or(0);
        let keywords = overlay.map_or(CreatureKeywords::NONE, keywords_from_overlay);
        let oracle_text = overlay.map_or_else(String::new, |o| o.oracle_text.clone());

        for _ in 0..count {
            let id = self.next_id;
            self.next_id += 1;
            let card = SimCard {
                id,
                name: card_name.to_owned(),
                owner,
                controller: owner,
                zone: zone.to_ascii_uppercase(),
                mana_value,
                is_creature,
                is_land,
                is_aura,
                base_power: power,
                base_toughness: toughness,
                power,
                toughness,
                keywords,
                oracle_text: oracle_text.clone(),
                tapped,
                is_commander: false,
                is_artifact_or_enchantment,
                damage_received: 0,
                counters: BTreeMap::new(),
            };
            if card.zone == "BATTLEFIELD" {
                let mut perm =
                    TacticalPermanent::creature(id, owner, card_name, power, toughness, keywords);
                perm.is_creature = is_creature;
                perm.is_land = is_land;
                perm.mana_value = mana_value;
                perm.tapped = tapped;
                perm.is_commander = card.is_commander;
                if is_land {
                    perm.triggered_ev_bps = land_value_bonus(&oracle_text) as i32;
                }
                self.board.permanents.push(perm);
                if is_land
                    && !tapped
                    && let Some(ps) = self.board.players.get_mut(&owner)
                {
                    ps.mana_available = ps.mana_available.saturating_add(1);
                }
            } else if card.zone == "HAND"
                && let Some(ps) = self.board.players.get_mut(&owner)
            {
                ps.hand_size = ps.hand_size.saturating_add(1);
            }
            self.cards.push(card);
        }
    }

    fn play_land(&mut self, player: PlayerId, card_name: &str) {
        if let Some(card) = self.cards.iter_mut().find(|c| {
            c.zone == "HAND" && c.controller == player && c.name.eq_ignore_ascii_case(card_name)
        }) {
            let id = card.id;
            let mv = card.mana_value;
            let is_land = card.is_land;
            card.zone = "BATTLEFIELD".to_owned();
            card.tapped = false;
            if let Some(ps) = self.board.players.get_mut(&player) {
                ps.hand_size = ps.hand_size.saturating_sub(1);
                if is_land {
                    ps.mana_available = ps.mana_available.saturating_add(1);
                }
            }
            let mut perm =
                TacticalPermanent::creature(id, player, card_name, 0, 0, CreatureKeywords::NONE);
            perm.is_creature = false;
            perm.is_land = is_land;
            perm.mana_value = mv;
            self.board.permanents.push(perm);
        }
    }

    fn cast_manual_spell(&mut self, player: PlayerId, card_name: &str, target_hint: Option<&str>) {
        let Some(idx) = self.cards.iter().position(|c| {
            c.zone == "HAND" && c.controller == player && c.name.eq_ignore_ascii_case(card_name)
        }) else {
            return;
        };
        let card = self.cards[idx].clone();
        if let Some(ps) = self.board.players.get_mut(&player) {
            if ps.mana_available < card.mana_value {
                return;
            }
            ps.mana_available -= card.mana_value;
            ps.hand_size = ps.hand_size.saturating_sub(1);
            ps.mana_spent_this_turn = ps.mana_spent_this_turn.saturating_add(card.mana_value);
        }
        let lower = card.oracle_text.to_ascii_lowercase();
        let dest = if lower.contains("rebound") {
            "EXILE"
        } else if card.is_creature || card.is_artifact_or_enchantment {
            "BATTLEFIELD"
        } else {
            "GRAVEYARD"
        };
        self.cards[idx].zone = dest.to_owned();
        if dest == "BATTLEFIELD" {
            let mut perm = TacticalPermanent::creature(
                card.id,
                player,
                &card.name,
                card.power,
                card.toughness,
                card.keywords,
            );
            perm.is_creature = card.is_creature;
            perm.mana_value = card.mana_value;
            self.board.permanents.push(perm);
        }
        if let Some(tname) = target_hint {
            if let Some(dmg) = parse_direct_damage_amount(&lower) {
                if tname.starts_with("player") {
                    let pid = seat_from_java_player(tname);
                    if let Some(ps) = self.board.players.get_mut(&pid) {
                        ps.life = ps.life.saturating_sub(dmg);
                    }
                } else if let Some(v) = self.cards.iter_mut().find(|c| {
                    c.zone == "BATTLEFIELD" && c.name.eq_ignore_ascii_case(tname) && c.is_creature
                }) {
                    v.damage_received += dmg;
                    if v.damage_received >= v.toughness
                        && !v.keywords.contains(CreatureKeywords::INDESTRUCTIBLE)
                    {
                        let vid = v.id;
                        v.zone = "GRAVEYARD".to_owned();
                        self.board.permanents.retain(|p| p.id != vid);
                    }
                }
            } else if lower.contains("destroy target") || lower.contains("exile target") {
                let vdest = if lower.contains("exile target") {
                    "EXILE"
                } else {
                    "GRAVEYARD"
                };
                if let Some(v) = self
                    .cards
                    .iter_mut()
                    .find(|c| c.zone == "BATTLEFIELD" && c.name.eq_ignore_ascii_case(tname))
                {
                    let vid = v.id;
                    v.zone = vdest.to_owned();
                    self.board.permanents.retain(|p| p.id != vid);
                }
            } else if (lower.contains("you control enchanted")
                || lower.contains("gain control of target"))
                && let Some(v) = self
                    .cards
                    .iter_mut()
                    .find(|c| c.zone == "BATTLEFIELD" && c.name.eq_ignore_ascii_case(tname))
            {
                let vid = v.id;
                v.controller = player;
                if let Some(p) = self.board.permanents.iter_mut().find(|p| p.id == vid) {
                    p.gained_control_from = Some(p.controller);
                    p.controller = player;
                }
            }
        }
    }

    fn declare_attack(&mut self, attacker: PlayerId, card_name: &str, defender: PlayerId) {
        if let Some(card) = self.cards.iter_mut().find(|c| {
            c.zone == "BATTLEFIELD"
                && c.controller == attacker
                && c.name.eq_ignore_ascii_case(card_name)
                && c.is_creature
                && !c.tapped
        }) {
            let id = card.id;
            let name = card.name.clone();
            card.tapped = !card.keywords.contains(CreatureKeywords::VIGILANCE);
            if let Some(p) = self.board.permanents.iter_mut().find(|p| p.id == id) {
                p.attacking = true;
                p.tapped = card.tapped;
            }
            self.declared_attackers.push((id, defender));
            self.last_attackers.entry(attacker).or_default().push(name);
        }
    }

    fn add_counters(&mut self, player: PlayerId, card_name: &str, kind: &str, count: u32) {
        if let Some(card) = self.cards.iter_mut().find(|c| {
            c.zone == "BATTLEFIELD"
                && c.controller == player
                && c.name.eq_ignore_ascii_case(card_name)
        }) {
            let norm = normalize_counter_kind(kind);
            *card.counters.entry(norm.clone()).or_insert(0) += count;
            if norm == "+1/+1" {
                card.power += count as i32;
                card.toughness += count as i32;
                if let Some(p) = self.board.permanents.iter_mut().find(|p| p.id == card.id) {
                    p.power += count as i32;
                    p.toughness += count as i32;
                }
            } else if norm == "-1/-1" {
                card.power -= count as i32;
                card.toughness -= count as i32;
                if let Some(p) = self.board.permanents.iter_mut().find(|p| p.id == card.id) {
                    p.power -= count as i32;
                    p.toughness -= count as i32;
                }
            }
        }
    }

    fn sync_cards_from_board(&mut self) {
        let alive: BTreeSet<u32> = self.board.permanents.iter().map(|p| p.id).collect();
        let ctrl_map: BTreeMap<u32, PlayerId> = self
            .board
            .permanents
            .iter()
            .map(|p| (p.id, p.controller))
            .collect();
        for c in &mut self.cards {
            if c.zone == "BATTLEFIELD" {
                if !alive.contains(&c.id) {
                    c.zone = "GRAVEYARD".to_owned();
                } else if let Some(&ctrl) = ctrl_map.get(&c.id) {
                    c.controller = ctrl;
                }
            }
        }
    }

    fn run_ai_block_step(&mut self, defender: PlayerId) {
        self.board.priority_player = defender;
        let attackers: Vec<TacticalPermanent> = self
            .board
            .permanents
            .iter()
            .filter(|p| p.is_creature && p.attacking && p.controller != defender)
            .cloned()
            .collect();
        if attackers.is_empty() {
            return;
        }

        let mut pre_board = self.board.clone();
        pre_credit_unblocked_attack(&mut pre_board, defender, &attackers);

        let blockers: Vec<u32> = pre_board
            .permanents
            .iter()
            .filter(|p| p.controller == defender && p.is_creature && !p.tapped)
            .map(|p| p.id)
            .take(MAX_ENUM_BLOCKERS)
            .collect();

        let mut candidates: Vec<TacticalAction> = Vec::new();
        let mut current = Vec::new();
        enumerate_block_assignments(
            &pre_board,
            defender,
            &blockers,
            &attackers,
            0,
            &mut current,
            &mut candidates,
        );
        if candidates.is_empty() {
            candidates.push(TacticalAction::DeclareBlocks {
                assignments: Vec::new(),
            });
        }

        let req = AiStepRequest {
            state: pre_board,
            candidates,
            opponent_responses: Vec::new(),
            prompt_context: Some("declare_blockers".to_owned()),
        };
        let decision = self.bot.choose_action(&req);
        self.record_decision(decision.source);

        if let TacticalAction::DeclareBlocks { ref assignments } = decision.action {
            let names: Vec<String> = assignments
                .iter()
                .filter_map(|(bid, _)| {
                    self.cards
                        .iter()
                        .find(|c| c.id == *bid)
                        .map(|c| c.name.clone())
                })
                .collect();
            self.last_blockers.insert(defender, names);
        }

        pre_credit_unblocked_attack(&mut self.board, defender, &attackers);
        let _ok = apply_tactical_action(&mut self.board, defender, &decision.action);
        self.sync_cards_from_board();
    }

    fn run_ai_priority_step(&mut self, actor: PlayerId, play_all: bool) {
        let max_iters = if play_all { MAX_AI_PRIORITY_ITERS } else { 1 };
        for _ in 0..max_iters {
            self.board.priority_player = actor;
            let candidates = self.build_priority_candidates(actor);
            if candidates.is_empty() {
                break;
            }
            let req = AiStepRequest {
                state: self.board.clone(),
                candidates,
                opponent_responses: Vec::new(),
                prompt_context: Some("ai_play_priority".to_owned()),
            };
            let decision = self.bot.choose_action(&req);
            self.record_decision(decision.source);

            let chosen_action = decision.action.clone();
            if matches!(chosen_action, TacticalAction::PassPriority) {
                break;
            }
            if apply_tactical_action(&mut self.board, actor, &chosen_action) {
                self.sync_spell_resolution(actor, &chosen_action);
                self.sync_cards_from_board();
            } else {
                break;
            }
            if !play_all {
                break;
            }
        }
    }

    fn build_priority_candidates(&self, actor: PlayerId) -> Vec<TacticalAction> {
        let mut out = vec![TacticalAction::PassPriority];
        let avail = self
            .board
            .players
            .get(&actor)
            .map_or(0, |p| p.mana_available);

        for card in self
            .cards
            .iter()
            .filter(|c| c.zone == "HAND" && c.controller == actor)
        {
            if card.is_land || card.mana_value > avail {
                continue;
            }
            let lower = card.oracle_text.to_ascii_lowercase();
            let has_rebound = lower.contains("rebound");
            let tag = if has_rebound { "exile" } else { "gy" };

            // General Clone / copy-creature entry replacement.
            if lower.contains("as a copy of any creature")
                || lower.contains("enter as a copy of")
                || lower.contains("copy of target creature")
            {
                for p in self.board.permanents.iter().filter(|p| p.is_creature) {
                    // CR 707.2: score copiable values (printed base P/T), not counters.
                    let (bp, bt) = self
                        .cards
                        .iter()
                        .find(|c| c.id == p.id)
                        .map_or((p.power, p.toughness), |c| (c.base_power, c.base_toughness));
                    let copied_val = (bp.max(0) + bt.max(0)) * 200 + p.keywords.eval_bonus() as i32;
                    out.push(TacticalAction::CopySpellOrPermanent {
                        action_id: format!("{}#copy#{}", card.id, p.id),
                        source_id: p.id,
                        is_stack_item: false,
                        mana_cost: card.mana_value,
                        copied_value_bps: copied_val,
                    });
                }
            } else if lower.contains("you control enchanted land") {
                for opp_l in self
                    .board
                    .permanents
                    .iter()
                    .filter(|p| p.controller != actor && p.is_land)
                {
                    let dual_bonus = self
                        .cards
                        .iter()
                        .find(|c| c.id == opp_l.id)
                        .map_or(0, |c| land_value_bonus(&c.oracle_text));
                    out.push(TacticalAction::GainControl {
                        action_id: format!("{}#aura#{}", card.id, dual_bonus),
                        target_id: opp_l.id,
                        mana_cost: card.mana_value,
                    });
                }
            } else if lower.contains("gain control of target")
                || lower.contains("you control enchanted creature")
                || lower.contains("you control enchanted permanent")
            {
                let any_perm =
                    lower.contains("target permanent") || lower.contains("enchanted permanent");
                for opp_p in self
                    .board
                    .permanents
                    .iter()
                    .filter(|p| p.controller != actor && (any_perm || p.is_creature))
                {
                    out.push(TacticalAction::GainControl {
                        action_id: format!(
                            "{}#{}",
                            card.id,
                            if card.is_aura { "aura" } else { tag }
                        ),
                        target_id: opp_p.id,
                        mana_cost: card.mana_value,
                    });
                }
            } else if lower.contains("choose two")
                || lower.contains("choose three")
                || lower.contains("choose one or both")
                || lower.contains("choose one or more")
            {
                // CR 700.2: multi-mode spells must not fall through into non-modal single effects.
                continue;
            } else if lower.contains("choose one") {
                let modes = split_modal_modes(&lower);
                for (m_idx, mode_text) in modes.iter().enumerate() {
                    let mode_idx = u8::try_from(m_idx).unwrap_or(0);
                    if mode_text.contains("destroy target artifact or enchantment") {
                        for p in self
                            .cards
                            .iter()
                            .filter(|c| c.zone == "BATTLEFIELD" && c.is_artifact_or_enchantment)
                        {
                            let is_opp = p.controller != actor;
                            out.push(TacticalAction::ChooseModal {
                                action_id: format!("{}#{}#{}", card.id, tag, p.id),
                                mode_index: mode_idx,
                                mode_label: "destroy_art_ench".to_owned(),
                                mana_cost: card.mana_value,
                                value_bps: if is_opp { 500 } else { -500 },
                                target: Some(TacticalTarget::Permanent(p.id)),
                            });
                        }
                    } else if mode_text.contains("destroy target creature") {
                        for p in self.board.permanents.iter().filter(|p| p.is_creature) {
                            let is_opp = p.controller != actor;
                            out.push(TacticalAction::ChooseModal {
                                action_id: format!("{}#{}#{}", card.id, tag, p.id),
                                mode_index: mode_idx,
                                mode_label: "destroy_creature".to_owned(),
                                mana_cost: card.mana_value,
                                value_bps: if is_opp { 600 } else { -600 },
                                target: Some(TacticalTarget::Permanent(p.id)),
                            });
                        }
                    } else if mode_text.contains("deals damage equal to its power") {
                        out.push(TacticalAction::ChooseModal {
                            action_id: format!("{}#{}", card.id, tag),
                            mode_index: mode_idx,
                            mode_label: "bite_damage".to_owned(),
                            mana_cost: card.mana_value,
                            value_bps: 100,
                            target: None,
                        });
                    } else {
                        out.push(TacticalAction::ChooseModal {
                            action_id: format!("{}#{}", card.id, tag),
                            mode_index: mode_idx,
                            mode_label: format!("mode_{mode_idx}"),
                            mana_cost: card.mana_value,
                            value_bps: 150,
                            target: None,
                        });
                    }
                }
            } else if let Some(dmg) = parse_direct_damage_amount(&lower) {
                let can_hit_creature = lower.contains("any target")
                    || lower.contains("target creature")
                    || lower.contains("creature or player");
                let can_hit_player = lower.contains("any target")
                    || lower.contains("target player")
                    || lower.contains("creature or player")
                    || lower.contains("target opponent");
                if can_hit_creature {
                    for p in self
                        .board
                        .permanents
                        .iter()
                        .filter(|p| p.is_creature && p.controller != actor)
                    {
                        let kills = p.toughness <= dmg
                            && !p.keywords.contains(CreatureKeywords::INDESTRUCTIBLE);
                        out.push(TacticalAction::CastSpell {
                            action_id: format!("{}#{}", card.id, tag),
                            mana_cost: card.mana_value,
                            alternate_cost: None,
                            cost_reduction: 0,
                            cost_increase: 0,
                            value_bps: if kills {
                                450 + (p.power.max(0) + p.toughness.max(0)) * 120
                            } else {
                                dmg * 60
                            },
                            targets: vec![TacticalTarget::Permanent(p.id)],
                            target_amounts: vec![(TacticalTarget::Permanent(p.id), dmg as u32)],
                            draw_cards: 0,
                            life_delta_self: 0,
                            life_delta_opp: 0,
                            damage_to_opp: 0,
                            remove_permanent_id: if kills { Some(p.id) } else { None },
                            counter_stack_id: None,
                            trigger_ev_bps: 0,
                        });
                    }
                }
                if can_hit_player && let Some(opp_id) = self.board.primary_opponent(actor) {
                    out.push(TacticalAction::CastSpell {
                        action_id: format!("{}#{}", card.id, tag),
                        mana_cost: card.mana_value,
                        alternate_cost: None,
                        cost_reduction: 0,
                        cost_increase: 0,
                        value_bps: dmg * 180,
                        targets: vec![TacticalTarget::Player(opp_id)],
                        target_amounts: vec![(TacticalTarget::Player(opp_id), dmg as u32)],
                        draw_cards: 0,
                        life_delta_self: 0,
                        life_delta_opp: 0,
                        damage_to_opp: dmg,
                        remove_permanent_id: None,
                        counter_stack_id: None,
                        trigger_ev_bps: 0,
                    });
                }
            } else if lower.contains("destroy target creature")
                || lower.contains("exile target creature")
            {
                let vdest = if lower.contains("exile target creature") {
                    "vexile"
                } else {
                    "vgy"
                };
                for p in self.board.permanents.iter().filter(|p| p.is_creature) {
                    out.push(TacticalAction::CastSpell {
                        action_id: format!("{}#{}#{}", card.id, tag, vdest),
                        mana_cost: card.mana_value,
                        alternate_cost: None,
                        cost_reduction: 0,
                        cost_increase: 0,
                        value_bps: 400,
                        targets: vec![TacticalTarget::Permanent(p.id)],
                        target_amounts: Vec::new(),
                        draw_cards: 0,
                        life_delta_self: 0,
                        life_delta_opp: 0,
                        damage_to_opp: 0,
                        remove_permanent_id: Some(p.id),
                        counter_stack_id: None,
                        trigger_ev_bps: 0,
                    });
                }
            } else if card.is_creature {
                out.push(TacticalAction::CastSpell {
                    action_id: format!("{}#perm", card.id),
                    mana_cost: card.mana_value,
                    alternate_cost: None,
                    cost_reduction: 0,
                    cost_increase: 0,
                    value_bps: (card.power.max(0) + card.toughness.max(0)) * 150
                        + card.keywords.eval_bonus() as i32,
                    targets: Vec::new(),
                    target_amounts: Vec::new(),
                    draw_cards: 0,
                    life_delta_self: 0,
                    life_delta_opp: 0,
                    damage_to_opp: 0,
                    remove_permanent_id: None,
                    counter_stack_id: None,
                    trigger_ev_bps: 0,
                });
            }
        }

        // Only offer StealAndCastSpell when actor actually holds an affordable spell-stealing card.
        for card in self
            .cards
            .iter()
            .filter(|c| c.zone == "HAND" && c.controller == actor && !c.is_land)
        {
            if card.mana_value > avail {
                continue;
            }
            let lower = card.oracle_text.to_ascii_lowercase();
            let can_steal_spell = lower.contains("gain control of target spell")
                || (lower.contains("gain control") && lower.contains("target spell"))
                || (lower.contains("you may choose new targets for") && lower.contains("control"));
            if !can_steal_spell {
                continue;
            }
            for item in &self.board.stack {
                if item.controller != actor {
                    out.push(TacticalAction::StealAndCastSpell {
                        action_id: format!("{}#gy", card.id),
                        stack_item_id: item.id,
                        mana_cost: card.mana_value,
                        new_target: None,
                        value_bps: item.value_bps,
                    });
                }
            }
        }

        out
    }

    fn sync_spell_resolution(&mut self, actor: PlayerId, action: &TacticalAction) {
        let (action_id, target_perm, copy_src) = match action {
            TacticalAction::CastSpell {
                action_id,
                remove_permanent_id,
                ..
            } => (action_id.as_str(), *remove_permanent_id, None),
            TacticalAction::ChooseModal {
                action_id,
                target: Some(TacticalTarget::Permanent(pid)),
                ..
            } => (action_id.as_str(), Some(*pid), None),
            TacticalAction::CopySpellOrPermanent {
                action_id,
                source_id,
                is_stack_item: false,
                ..
            } => (action_id.as_str(), None, Some(*source_id)),
            TacticalAction::ChooseModal { action_id, .. }
            | TacticalAction::GainControl { action_id, .. } => (action_id.as_str(), None, None),
            _ => return,
        };
        let Some(id_str) = action_id.split('#').next() else {
            return;
        };
        let Ok(card_id) = id_str.parse::<u32>() else {
            return;
        };
        let dest = if action_id.contains("#exile") {
            "EXILE"
        } else if action_id.contains("#perm")
            || action_id.contains("#aura")
            || action_id.contains("#copy")
        {
            "BATTLEFIELD"
        } else {
            "GRAVEYARD"
        };
        let copied_template =
            copy_src.and_then(|sid| self.cards.iter().find(|c| c.id == sid).cloned());
        if let Some(card) = self.cards.iter_mut().find(|c| c.id == card_id) {
            if card.zone == "HAND"
                && let Some(ps) = self.board.players.get_mut(&actor)
            {
                ps.hand_size = ps.hand_size.saturating_sub(1);
            }
            card.zone = dest.to_owned();
            if let Some(src) = copied_template {
                // CR 707.2: entering as a copy adopts only copiable values (no counters or damage).
                card.name = src.name;
                card.base_power = src.base_power;
                card.base_toughness = src.base_toughness;
                card.power = src.base_power;
                card.toughness = src.base_toughness;
                card.keywords = src.keywords;
                card.is_creature = src.is_creature;
                card.counters.clear();
                card.damage_received = 0;
            }
            if dest == "BATTLEFIELD" && action_id.contains("#copy") {
                if let Some(last) = self.board.permanents.last_mut()
                    && last.is_copy
                {
                    last.id = card.id;
                    last.power = card.base_power;
                    last.toughness = card.base_toughness;
                    last.damage_marked = 0;
                }
            } else if dest == "BATTLEFIELD" {
                let mut perm = TacticalPermanent::creature(
                    card.id,
                    actor,
                    &card.name,
                    card.power,
                    card.toughness,
                    card.keywords,
                );
                perm.is_creature = card.is_creature;
                perm.mana_value = card.mana_value;
                self.board.permanents.push(perm);
            }
        }
        if let Some(pid) = target_perm {
            self.board.permanents.retain(|p| p.id != pid);
            let victim_dest = if action_id.contains("#vexile") {
                "EXILE"
            } else {
                "GRAVEYARD"
            };
            if let Some(victim) = self.cards.iter_mut().find(|c| c.id == pid) {
                victim.zone = victim_dest.to_owned();
            }
        }
    }

    fn record_decision(&mut self, source: AiDecisionSource) {
        self.decisions += 1;
        match source {
            AiDecisionSource::Qwen4Ranked => self.saw_qwen4 = true,
            AiDecisionSource::MinimaxFallback => self.saw_fallback = true,
            AiDecisionSource::Minimax => {}
        }
    }

    fn verify_assertions(&self, asserts: &[ParsedAiAssert]) -> Result<(), String> {
        for a in asserts {
            match a {
                ParsedAiAssert::Life { player, expected } => {
                    let actual = self.board.players.get(player).map_or(0, |p| p.life);
                    if actual != *expected {
                        return Err(format!(
                            "assertLife({player}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::PermanentCount {
                    player,
                    card_name,
                    expected,
                } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| {
                            c.zone == "BATTLEFIELD"
                                && c.controller == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertPermanentCount({player}, {card_name}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::PermanentCountTotal { player, expected } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| c.zone == "BATTLEFIELD" && c.controller == *player)
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertPermanentCount({player}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::GraveyardCount {
                    player,
                    card_name,
                    expected,
                } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| {
                            c.zone == "GRAVEYARD"
                                && c.owner == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertGraveyardCount({player}, {card_name}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::GraveyardCountTotal { player, expected } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| c.zone == "GRAVEYARD" && c.owner == *player)
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertGraveyardCount({player}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::ExileCount {
                    player,
                    card_name,
                    expected,
                } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| {
                            c.zone == "EXILE"
                                && c.owner == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertExileCount({player}, {card_name}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::ExileCountTotal { player, expected } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| c.zone == "EXILE" && c.owner == *player)
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertExileCount({player}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::HandCount {
                    player,
                    card_name,
                    expected,
                } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| {
                            c.zone == "HAND"
                                && c.owner == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertHandCount({player}, {card_name}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::HandCountTotal { player, expected } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| c.zone == "HAND" && c.owner == *player)
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertHandCount({player}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::CommandCount {
                    player,
                    card_name,
                    expected,
                } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| {
                            c.zone == "COMMAND"
                                && c.owner == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "checkCommandCardCount({player}, {card_name}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::Tapped {
                    player,
                    card_name,
                    expected,
                } => {
                    let Some(c) = self.cards.iter().find(|c| {
                        c.zone == "BATTLEFIELD"
                            && c.controller == *player
                            && c.name.eq_ignore_ascii_case(card_name)
                    }) else {
                        return Err(format!(
                            "assertTapped({player}, {card_name}): permanent not found"
                        ));
                    };
                    if c.tapped != *expected {
                        return Err(format!(
                            "assertTapped({player}, {card_name}): expected {expected}, got {}",
                            c.tapped
                        ));
                    }
                }
                ParsedAiAssert::TappedCount { player, expected } => {
                    let actual = self
                        .cards
                        .iter()
                        .filter(|c| c.zone == "BATTLEFIELD" && c.controller == *player && c.tapped)
                        .count();
                    if actual != *expected {
                        return Err(format!(
                            "assertTappedCount({player}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::PowerToughness {
                    player,
                    card_name,
                    power,
                    toughness,
                } => {
                    let Some(c) = self.cards.iter().find(|c| {
                        c.zone == "BATTLEFIELD"
                            && c.controller == *player
                            && c.name.eq_ignore_ascii_case(card_name)
                    }) else {
                        return Err(format!(
                            "assertPowerToughness({player}, {card_name}): not found"
                        ));
                    };
                    if c.power != *power || c.toughness != *toughness {
                        return Err(format!(
                            "assertPowerToughness({player}, {card_name}): expected {power}/{toughness}, got {}/{}",
                            c.power, c.toughness
                        ));
                    }
                }
                ParsedAiAssert::CounterCount {
                    player,
                    card_name,
                    counter_kind,
                    expected,
                } => {
                    let norm = normalize_counter_kind(counter_kind);
                    let actual = self
                        .cards
                        .iter()
                        .find(|c| {
                            c.zone == "BATTLEFIELD"
                                && c.controller == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .and_then(|c| c.counters.get(&norm).copied())
                        .unwrap_or(0);
                    if actual != *expected {
                        return Err(format!(
                            "assertCounterCount({player}, {card_name}, {norm}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::DamageReceived {
                    player,
                    card_name,
                    expected,
                } => {
                    let actual = self
                        .cards
                        .iter()
                        .find(|c| {
                            c.zone == "BATTLEFIELD"
                                && c.controller == *player
                                && c.name.eq_ignore_ascii_case(card_name)
                        })
                        .map_or(0, |c| c.damage_received);
                    if actual != *expected {
                        return Err(format!(
                            "assertDamageReceived({player}, {card_name}): expected {expected}, got {actual}"
                        ));
                    }
                }
                ParsedAiAssert::StackSize { expected } => {
                    let actual = self.board.stack.len();
                    if actual != *expected {
                        return Err(format!("checkStackSize: expected {expected}, got {actual}"));
                    }
                }
                ParsedAiAssert::CheckBlockers {
                    player,
                    expected_names,
                } => {
                    let mut actual = self.last_blockers.get(player).cloned().unwrap_or_default();
                    let mut expected = expected_names.clone();
                    actual.sort();
                    expected.sort();
                    if actual != expected {
                        return Err(format!(
                            "checkBlockers({player}): expected {expected:?}, got {actual:?}"
                        ));
                    }
                }
                ParsedAiAssert::CheckAttackers {
                    player,
                    expected_names,
                } => {
                    let mut actual = self.last_attackers.get(player).cloned().unwrap_or_default();
                    let mut expected = expected_names.clone();
                    actual.sort();
                    expected.sort();
                    if actual != expected {
                        return Err(format!(
                            "checkAttackers({player}): expected {expected:?}, got {actual:?}"
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    fn source_label(&self) -> String {
        if self.saw_qwen4 {
            "qwen4_ranked".to_owned()
        } else if self.saw_fallback {
            "minimax_fallback".to_owned()
        } else if self.decisions > 0 {
            "minimax".to_owned()
        } else {
            "none".to_owned()
        }
    }
}

fn pre_credit_unblocked_attack(
    board: &mut TacticalBoardState,
    defender: PlayerId,
    attackers: &[TacticalPermanent],
) {
    for att in attackers {
        let strikes = if att.keywords.contains(CreatureKeywords::DOUBLE_STRIKE) {
            2
        } else {
            1
        };
        let dmg = att.power.max(0).saturating_mul(strikes);
        if let Some(def) = board.players.get_mut(&defender) {
            def.life = def.life.saturating_sub(dmg);
            if att.is_commander && dmg > 0 {
                let entry = def
                    .commander_damage_taken
                    .entry(att.controller)
                    .or_insert(0);
                *entry = entry.saturating_add(dmg as u32);
            }
            def.lost = def.life <= 0
                || def.poison_counters >= ef_mtg_bot_ai::POISON_LETHAL_COUNT
                || def
                    .commander_damage_taken
                    .values()
                    .any(|&d| d >= ef_mtg_bot_ai::COMMANDER_LETHAL_DAMAGE);
        }
        if dmg > 0
            && att.keywords.contains(CreatureKeywords::LIFELINK)
            && let Some(att_p) = board.players.get_mut(&att.controller)
        {
            att_p.life = att_p.life.saturating_add(dmg);
        }
    }
}

fn enumerate_block_assignments(
    board: &TacticalBoardState,
    defender: PlayerId,
    blockers: &[u32],
    attackers: &[TacticalPermanent],
    idx: usize,
    current: &mut Vec<(u32, u32)>,
    out: &mut Vec<TacticalAction>,
) {
    if out.len() >= MAX_BLOCK_SUBSETS {
        return;
    }
    if idx == blockers.len() {
        if validate_forced_blocks(board, defender, current) {
            out.push(TacticalAction::DeclareBlocks {
                assignments: current.clone(),
            });
        }
        return;
    }
    let bid = blockers[idx];
    enumerate_block_assignments(board, defender, blockers, attackers, idx + 1, current, out);
    if let Some(b_perm) = board.permanents.iter().find(|p| p.id == bid) {
        for att in attackers {
            if can_block(b_perm, att) {
                current.push((bid, att.id));
                enumerate_block_assignments(
                    board,
                    defender,
                    blockers,
                    attackers,
                    idx + 1,
                    current,
                    out,
                );
                current.pop();
            }
        }
    }
}

fn parse_direct_damage_amount(lower_oracle: &str) -> Option<i32> {
    let (_, rest) = lower_oracle.split_once("deals ")?;
    let tok = rest.split_whitespace().next()?;
    let amt = tok.parse::<i32>().ok()?;
    let after = rest.get(tok.len()..)?;
    if amt > 0 && after.trim_start().starts_with("damage to ") {
        Some(amt)
    } else {
        None
    }
}

fn land_value_bonus(oracle_text: &str) -> usize {
    let lower = oracle_text.to_ascii_lowercase();
    let colors = ["{w}", "{u}", "{b}", "{r}", "{g}"]
        .iter()
        .filter(|sym| lower.contains(*sym))
        .count();
    colors * 100 + lower.len().min(80)
}

fn normalize_counter_kind(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    if s.contains("p1p1") || s.contains("+1/+1") {
        "+1/+1".to_owned()
    } else if s.contains("m1m1") || s.contains("-1/-1") {
        "-1/-1".to_owned()
    } else if s.contains("loyalty") {
        "loyalty".to_owned()
    } else if s.contains("charge") {
        "charge".to_owned()
    } else if s.contains("stun") {
        "stun".to_owned()
    } else {
        s.trim_matches('"').to_owned()
    }
}

fn split_modal_modes(lower_oracle: &str) -> Vec<&str> {
    let body = lower_oracle
        .split_once("choose one")
        .map_or(lower_oracle, |(_, rest)| rest);
    let parts: Vec<&str> = if body.contains('\u{2022}') {
        body.split('\u{2022}').collect()
    } else if body.contains("\n* ") {
        body.split("\n* ").collect()
    } else if body.contains("* ") {
        body.split("* ").collect()
    } else {
        return Vec::new();
    };
    parts
        .into_iter()
        .skip(1)
        .filter_map(|s| {
            let t = s.trim();
            if t.len() >= 8 { Some(t) } else { None }
        })
        .take(4)
        .collect()
}

fn extract_class_int_consts(source: &str) -> BTreeMap<String, i32> {
    let mut map = BTreeMap::new();
    for raw in source.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let rhs_clean = rhs.trim().trim_end_matches(';').trim();
        if !lhs.contains("int ") {
            continue;
        }
        let Some(name) = lhs.split_whitespace().last() else {
            continue;
        };
        if let Some(val) = eval_int_expr(rhs_clean, &map) {
            map.insert(name.to_owned(), val);
        }
    }
    map
}

fn eval_int_expr(expr: &str, vars: &BTreeMap<String, i32>) -> Option<i32> {
    let tokens = tokenize_int_expr(expr)?;
    let mut pos = 0_usize;
    let val = parse_add_sub(&tokens, &mut pos, vars)?;
    if pos == tokens.len() { Some(val) } else { None }
}

#[derive(Debug, Clone)]
enum IntTok {
    Num(i32),
    Ident(String),
    Plus,
    Minus,
    Star,
    Slash,
    LParen,
    RParen,
}

fn tokenize_int_expr(expr: &str) -> Option<Vec<IntTok>> {
    let mut out = Vec::new();
    let bytes = expr.as_bytes();
    let mut i = 0_usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match b {
            b'+' => {
                out.push(IntTok::Plus);
                i += 1;
            }
            b'-' => {
                out.push(IntTok::Minus);
                i += 1;
            }
            b'*' => {
                out.push(IntTok::Star);
                i += 1;
            }
            b'/' => {
                out.push(IntTok::Slash);
                i += 1;
            }
            b'(' => {
                out.push(IntTok::LParen);
                i += 1;
            }
            b')' => {
                out.push(IntTok::RParen);
                i += 1;
            }
            b'0'..=b'9' => {
                let s = i;
                while i < bytes.len() && bytes[i].is_ascii_digit() {
                    i += 1;
                }
                let n = expr[s..i].parse::<i32>().ok()?;
                out.push(IntTok::Num(n));
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => {
                let s = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                out.push(IntTok::Ident(expr[s..i].to_owned()));
            }
            _ => return None,
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

fn parse_add_sub(toks: &[IntTok], pos: &mut usize, vars: &BTreeMap<String, i32>) -> Option<i32> {
    let mut left = parse_mul_div(toks, pos, vars)?;
    while *pos < toks.len() {
        match toks[*pos] {
            IntTok::Plus => {
                *pos += 1;
                let right = parse_mul_div(toks, pos, vars)?;
                left = left.checked_add(right)?;
            }
            IntTok::Minus => {
                *pos += 1;
                let right = parse_mul_div(toks, pos, vars)?;
                left = left.checked_sub(right)?;
            }
            _ => break,
        }
    }
    Some(left)
}

fn parse_mul_div(toks: &[IntTok], pos: &mut usize, vars: &BTreeMap<String, i32>) -> Option<i32> {
    let mut left = parse_primary(toks, pos, vars)?;
    while *pos < toks.len() {
        match toks[*pos] {
            IntTok::Star => {
                *pos += 1;
                let right = parse_primary(toks, pos, vars)?;
                left = left.checked_mul(right)?;
            }
            IntTok::Slash => {
                *pos += 1;
                let right = parse_primary(toks, pos, vars)?;
                if right == 0 {
                    return None;
                }
                left = left.checked_div(right)?;
            }
            _ => break,
        }
    }
    Some(left)
}

fn parse_primary(toks: &[IntTok], pos: &mut usize, vars: &BTreeMap<String, i32>) -> Option<i32> {
    let tok = toks.get(*pos)?;
    match tok {
        IntTok::Plus => {
            *pos += 1;
            parse_primary(toks, pos, vars)
        }
        IntTok::Minus => {
            *pos += 1;
            parse_primary(toks, pos, vars)?.checked_neg()
        }
        IntTok::Num(n) => {
            *pos += 1;
            Some(*n)
        }
        IntTok::Ident(name) => {
            *pos += 1;
            vars.get(name).copied()
        }
        IntTok::LParen => {
            *pos += 1;
            let v = parse_add_sub(toks, pos, vars)?;
            if matches!(toks.get(*pos), Some(IntTok::RParen)) {
                *pos += 1;
                Some(v)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn lookup_spec<'a>(
    specs: &'a BTreeMap<String, OracleCardSpecOverlay>,
    name: &str,
) -> Option<&'a OracleCardSpecOverlay> {
    specs
        .get(&name.to_ascii_lowercase())
        .or_else(|| specs.get(name))
}

fn extract_quoted(s: &str) -> Option<&str> {
    let first = s.find('"')?;
    let rest = &s[first + 1..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn parse_simple_args(stmt: &str) -> Option<(&str, Vec<String>)> {
    let trimmed = stmt.trim().strip_suffix(';').unwrap_or(stmt.trim()).trim();
    let open = trimmed.find('(')?;
    let close = trimmed.rfind(')')?;
    if close <= open || close + 1 != trimmed.len() {
        return None;
    }
    let name = trimmed[..open].trim();
    let inner = &trimmed[open + 1..close];
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_str {
            cur.push(ch);
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_str = !in_str;
            cur.push(ch);
            continue;
        }
        if ch == ',' && !in_str {
            args.push(cur.trim().to_owned());
            cur.clear();
            continue;
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        args.push(cur.trim().to_owned());
    }
    Some((name, args))
}

fn parse_ai_assertions(
    body: &str,
    int_vars: &BTreeMap<String, i32>,
) -> Result<Vec<ParsedAiAssert>, String> {
    let mut asserts = Vec::new();
    for raw in body.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if line.is_empty()
            || line == "{"
            || line == "}"
            || line.starts_with('@')
            || line == "return;"
        {
            continue;
        }
        let Some((name, args)) = parse_simple_args(line) else {
            if line.contains("assert")
                || line.contains("Assert.")
                || line.contains("fail(")
                || line.contains("check")
            {
                return Err(format!("unparsed_assertion:{}", sanitize_ascii(line)));
            }
            continue;
        };
        let is_assert_or_check = name.starts_with("assert")
            || name.starts_with("Assert.")
            || name.starts_with("check")
            || name == "fail";
        match name {
            "assertLife" if args.len() == 2 => {
                let Some(expected) = eval_int_expr(&args[1], int_vars) else {
                    return Err(format!("unparsed_assert_life:{}", sanitize_ascii(&args[1])));
                };
                asserts.push(ParsedAiAssert::Life {
                    player: seat_from_java_player(&args[0]),
                    expected,
                });
            }
            "checkLife" if args.len() == 5 => {
                let Some(expected) = eval_int_expr(&args[4], int_vars) else {
                    return Err(format!("unparsed_check_life:{}", sanitize_ascii(&args[4])));
                };
                asserts.push(ParsedAiAssert::Life {
                    player: seat_from_java_player(&args[3]),
                    expected,
                });
            }
            "assertPermanentCount" if args.len() == 3 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[1]),
                    eval_int_expr(&args[2], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_assert_perm:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::PermanentCount {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertPermanentCount" if args.len() == 2 => {
                let Some(expected) =
                    eval_int_expr(&args[1], int_vars).and_then(|v| usize::try_from(v).ok())
                else {
                    return Err(format!("unparsed_assert_perm:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::PermanentCountTotal {
                    player: seat_from_java_player(&args[0]),
                    expected,
                });
            }
            "checkPermanentCount" if args.len() == 6 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[4]),
                    eval_int_expr(&args[5], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_check_perm:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::PermanentCount {
                    player: seat_from_java_player(&args[3]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertGraveyardCount" if args.len() == 3 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[1]),
                    eval_int_expr(&args[2], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_assert_gy:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::GraveyardCount {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertGraveyardCount" if args.len() == 2 => {
                let Some(expected) =
                    eval_int_expr(&args[1], int_vars).and_then(|v| usize::try_from(v).ok())
                else {
                    return Err(format!("unparsed_assert_gy:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::GraveyardCountTotal {
                    player: seat_from_java_player(&args[0]),
                    expected,
                });
            }
            "checkGraveyardCount" if args.len() == 6 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[4]),
                    eval_int_expr(&args[5], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_check_gy:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::GraveyardCount {
                    player: seat_from_java_player(&args[3]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertExileCount" if args.len() == 3 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[1]),
                    eval_int_expr(&args[2], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_assert_exile:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::ExileCount {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertExileCount" if args.len() == 2 => {
                let Some(expected) =
                    eval_int_expr(&args[1], int_vars).and_then(|v| usize::try_from(v).ok())
                else {
                    return Err(format!("unparsed_assert_exile:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::ExileCountTotal {
                    player: seat_from_java_player(&args[0]),
                    expected,
                });
            }
            "checkExileCount" if args.len() == 6 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[4]),
                    eval_int_expr(&args[5], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_check_exile:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::ExileCount {
                    player: seat_from_java_player(&args[3]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertHandCount" if args.len() == 3 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[1]),
                    eval_int_expr(&args[2], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_assert_hand:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::HandCount {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertHandCount" if args.len() == 2 => {
                let Some(expected) =
                    eval_int_expr(&args[1], int_vars).and_then(|v| usize::try_from(v).ok())
                else {
                    return Err(format!("unparsed_assert_hand:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::HandCountTotal {
                    player: seat_from_java_player(&args[0]),
                    expected,
                });
            }
            "checkCommandCardCount" if args.len() == 6 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[4]),
                    eval_int_expr(&args[5], int_vars).and_then(|v| usize::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_check_cmd:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::CommandCount {
                    player: seat_from_java_player(&args[3]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "assertTapped" if args.len() == 3 => {
                let (Some(card), expected) = (extract_quoted(&args[1]), args[2].trim()) else {
                    return Err(format!("unparsed_assert_tapped:{}", sanitize_ascii(line)));
                };
                let exp_bool = match expected {
                    "true" => true,
                    "false" => false,
                    _ => {
                        return Err(format!("unparsed_assert_tapped:{}", sanitize_ascii(line)));
                    }
                };
                asserts.push(ParsedAiAssert::Tapped {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    expected: exp_bool,
                });
            }
            "assertTappedCount" if args.len() == 2 => {
                let Some(expected) =
                    eval_int_expr(&args[1], int_vars).and_then(|v| usize::try_from(v).ok())
                else {
                    return Err(format!(
                        "unparsed_assert_tapped_count:{}",
                        sanitize_ascii(line)
                    ));
                };
                asserts.push(ParsedAiAssert::TappedCount {
                    player: seat_from_java_player(&args[0]),
                    expected,
                });
            }
            "assertPowerToughness" if args.len() == 4 => {
                let (Some(card), Some(power), Some(toughness)) = (
                    extract_quoted(&args[1]),
                    eval_int_expr(&args[2], int_vars),
                    eval_int_expr(&args[3], int_vars),
                ) else {
                    return Err(format!("unparsed_assert_pt:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::PowerToughness {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    power,
                    toughness,
                });
            }
            "assertCounterCount" if args.len() == 4 => {
                let (Some(card), Some(expected)) = (
                    extract_quoted(&args[1]),
                    eval_int_expr(&args[3], int_vars).and_then(|v| u32::try_from(v).ok()),
                ) else {
                    return Err(format!("unparsed_assert_counter:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::CounterCount {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    counter_kind: args[2].clone(),
                    expected,
                });
            }
            "assertDamageReceived" if args.len() == 3 => {
                let (Some(card), Some(expected)) =
                    (extract_quoted(&args[1]), eval_int_expr(&args[2], int_vars))
                else {
                    return Err(format!("unparsed_assert_damage:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::DamageReceived {
                    player: seat_from_java_player(&args[0]),
                    card_name: card.to_owned(),
                    expected,
                });
            }
            "checkStackSize" if args.len() == 5 => {
                let Some(expected) =
                    eval_int_expr(&args[4], int_vars).and_then(|v| usize::try_from(v).ok())
                else {
                    return Err(format!("unparsed_check_stack:{}", sanitize_ascii(line)));
                };
                asserts.push(ParsedAiAssert::StackSize { expected });
            }
            "checkBlockers" if args.len() >= 4 => {
                let names: Vec<String> = args[3..]
                    .iter()
                    .filter_map(|a| extract_quoted(a).map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                asserts.push(ParsedAiAssert::CheckBlockers {
                    player: seat_from_java_player(&args[2]),
                    expected_names: names,
                });
            }
            "checkAttackers" if args.len() >= 4 => {
                let names: Vec<String> = args[3..]
                    .iter()
                    .filter_map(|a| extract_quoted(a).map(str::trim))
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                asserts.push(ParsedAiAssert::CheckAttackers {
                    player: seat_from_java_player(&args[2]),
                    expected_names: names,
                });
            }
            _ if is_assert_or_check => {
                return Err(format!("unlowered_assertion:{name}"));
            }
            _ => {}
        }
    }
    Ok(asserts)
}

/// Runs a single XMage AI Java `@Test` method honestly using `live_batch_executor`
/// first and falling back to the hydrated [`MinimaxQwen4Bot`] tactical simulator
/// only when AI harness ops are present.
#[must_use]
pub fn run_single_ai_test(
    file_name: &str,
    full_source: &str,
    method_name: &str,
    method_body: &str,
    specs: &BTreeMap<String, OracleCardSpecOverlay>,
    config: &AiRunnerConfig,
) -> AiTestCaseResult {
    let started = Instant::now();
    let class_kind = parse_ai_test_class_kind(full_source);
    let ai_ops = extract_ai_harness_ops(method_body);
    let ai_ops_count = ai_ops.len();
    let int_vars = extract_class_int_consts(full_source);

    // Step 1: try the full deterministic engine batch executor first.
    let hydration = BTreeMap::new();
    let class_consts = BTreeMap::new();
    let base_class = match class_kind {
        Some(AiTestClassKind::PlayerBaseAi) => "CardTestPlayerBaseAI",
        Some(AiTestClassKind::PlayerBaseWithAiHelps) => "CardTestPlayerBaseWithAIHelps",
        Some(AiTestClassKind::PlayerBaseWithMonteCarloAiHelps) => {
            "CardTestPlayerBaseWithMonteCarloAIHelps"
        }
        Some(AiTestClassKind::Commander4PlayersWithAiHelps) => {
            "CardTestCommander4PlayersWithAIHelps"
        }
        Some(AiTestClassKind::Commander4Players) => "CardTestCommander4Players",
        Some(AiTestClassKind::PlayerBase) | None => "CardTestPlayerBase",
    };
    let live = execute_single_java_test_with_hydration(
        file_name,
        method_name,
        base_class,
        method_body,
        &class_consts,
        &hydration,
    );
    let engine_bucket = format!("{:?}", live.bucket);

    if live.bucket == LiveExecBucket::Pass {
        return AiTestCaseResult {
            file_name: file_name.to_owned(),
            method_name: method_name.to_owned(),
            class_kind,
            outcome: AiTestOutcome::Pass,
            engine_bucket,
            ai_ops_count,
            tactical_decisions: 0,
            decision_source: "live_engine".to_owned(),
            reason: "live_engine_pass".to_owned(),
            elapsed_us: started.elapsed().as_micros() as u64,
        };
    }

    // Step 2: run general Minimax/Qwen-4 tactical simulation when AI ops or AI class exist.
    let is_ai_class = matches!(
        class_kind,
        Some(
            AiTestClassKind::PlayerBaseAi
                | AiTestClassKind::PlayerBaseWithAiHelps
                | AiTestClassKind::PlayerBaseWithMonteCarloAiHelps
                | AiTestClassKind::Commander4PlayersWithAiHelps
        )
    );
    if ai_ops.is_empty() && !is_ai_class {
        return AiTestCaseResult {
            file_name: file_name.to_owned(),
            method_name: method_name.to_owned(),
            class_kind,
            outcome: if live.bucket == LiveExecBucket::UnsupportedCall {
                AiTestOutcome::Unsupported
            } else {
                AiTestOutcome::Mismatch
            },
            engine_bucket,
            ai_ops_count,
            tactical_decisions: 0,
            decision_source: "none".to_owned(),
            reason: sanitize_ascii(if live.primary_reason.is_empty() {
                "no_ai_ops"
            } else {
                &live.primary_reason
            }),
            elapsed_us: started.elapsed().as_micros() as u64,
        };
    }

    let has_check_ai = ai_ops
        .iter()
        .any(|op| matches!(op, AiHarnessOp::CheckAi { .. }));
    if has_check_ai || method_body.contains("currentGame.") || method_body.contains("runCode(") {
        let why = if has_check_ai {
            "unlowered_check_ai_op"
        } else {
            "unsupported_java_callback"
        };
        return AiTestCaseResult {
            file_name: file_name.to_owned(),
            method_name: method_name.to_owned(),
            class_kind,
            outcome: AiTestOutcome::Unsupported,
            engine_bucket,
            ai_ops_count,
            tactical_decisions: 0,
            decision_source: "none".to_owned(),
            reason: why.to_owned(),
            elapsed_us: started.elapsed().as_micros() as u64,
        };
    }

    let asserts = match parse_ai_assertions(method_body, &int_vars) {
        Ok(list) if !list.is_empty() => list,
        Ok(_) => {
            return AiTestCaseResult {
                file_name: file_name.to_owned(),
                method_name: method_name.to_owned(),
                class_kind,
                outcome: AiTestOutcome::Unsupported,
                engine_bucket,
                ai_ops_count,
                tactical_decisions: 0,
                decision_source: "none".to_owned(),
                reason: "no_verifiable_assertions".to_owned(),
                elapsed_us: started.elapsed().as_micros() as u64,
            };
        }
        Err(why) => {
            return AiTestCaseResult {
                file_name: file_name.to_owned(),
                method_name: method_name.to_owned(),
                class_kind,
                outcome: AiTestOutcome::Unsupported,
                engine_bucket,
                ai_ops_count,
                tactical_decisions: 0,
                decision_source: "none".to_owned(),
                reason: why,
                elapsed_us: started.elapsed().as_micros() as u64,
            };
        }
    };

    let players = if matches!(
        class_kind,
        Some(AiTestClassKind::Commander4PlayersWithAiHelps)
    ) {
        vec![PlayerId(1), PlayerId(2), PlayerId(3), PlayerId(4)]
    } else {
        vec![PlayerId(1), PlayerId(2)]
    };
    let mut sim = TacticalSim::new(config, &players);

    // Collect scheduled operations in chronological (turn, phase_order, stmt_idx) order.
    let mut scheduled: Vec<(u32, u8, usize, ScheduledAiOp)> = Vec::new();
    let mut post_asserts: Vec<ParsedAiAssert> = Vec::new();
    let mut stmt_idx = 0_usize;

    for raw in method_body.lines() {
        let line = raw.split("//").next().unwrap_or("").trim();
        if line.is_empty()
            || line == "{"
            || line == "}"
            || line.starts_with('@')
            || line == "return;"
        {
            continue;
        }
        let cur_idx = stmt_idx;
        stmt_idx += 1;
        let Some((name, args)) = parse_simple_args(line) else {
            return unsupported_case(
                file_name,
                method_name,
                class_kind,
                engine_bucket,
                ai_ops_count,
                &format!("unmodeled_statement:{}", sanitize_ascii(line)),
                started,
            );
        };
        match name {
            "addCard" if args.len() >= 3 => {
                let zone = args[0]
                    .rsplit('.')
                    .next()
                    .unwrap_or("BATTLEFIELD")
                    .to_owned();
                let player = seat_from_java_player(&args[1]);
                let Some(card_name) = extract_quoted(&args[2]) else {
                    return unsupported_case(
                        file_name,
                        method_name,
                        class_kind,
                        engine_bucket,
                        ai_ops_count,
                        "unmodeled_add_card",
                        started,
                    );
                };
                let count = match args.get(3) {
                    Some(s) => {
                        match eval_int_expr(s, &int_vars).and_then(|v| usize::try_from(v).ok()) {
                            Some(n) => n,
                            None => {
                                return unsupported_case(
                                    file_name,
                                    method_name,
                                    class_kind,
                                    engine_bucket,
                                    ai_ops_count,
                                    "unmodeled_add_card_count",
                                    started,
                                );
                            }
                        }
                    }
                    None => 1,
                };
                let tapped = args.get(4).is_some_and(|s| s == "true");
                sim.add_card(&zone, player, card_name, count, tapped, specs);
            }
            "removeAllCardsFromLibrary" if args.len() == 1 => {
                let pid = seat_from_java_player(&args[0]);
                if let Some(ps) = sim.board.players.get_mut(&pid) {
                    ps.library_size = 0;
                }
            }
            "setLife" if args.len() == 2 => {
                let Some(val) = eval_int_expr(&args[1], &int_vars) else {
                    return unsupported_case(
                        file_name,
                        method_name,
                        class_kind,
                        engine_bucket,
                        ai_ops_count,
                        "unmodeled_set_life",
                        started,
                    );
                };
                if let Some(ps) = sim.board.players.get_mut(&seat_from_java_player(&args[0])) {
                    ps.life = val;
                }
            }
            "playLand" if args.len() == 4 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let phase_ord = phase_order_from_arg(&args[1]);
                let player = seat_from_java_player(&args[2]);
                if let Some(card_name) = extract_quoted(&args[3]) {
                    scheduled.push((
                        turn,
                        phase_ord,
                        cur_idx,
                        ScheduledAiOp::PlayLand {
                            player,
                            card_name: card_name.to_owned(),
                        },
                    ));
                }
            }
            "castSpell" if args.len() >= 4 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let phase_ord = phase_order_from_arg(&args[1]);
                let player = seat_from_java_player(&args[2]);
                let Some(card_name) = extract_quoted(&args[3]) else {
                    return unsupported_case(
                        file_name,
                        method_name,
                        class_kind,
                        engine_bucket,
                        ai_ops_count,
                        "unmodeled_cast_spell",
                        started,
                    );
                };
                let target_hint = args
                    .get(4)
                    .map(|s| extract_quoted(s).unwrap_or(s.as_str()).to_owned());
                scheduled.push((
                    turn,
                    phase_ord,
                    cur_idx,
                    ScheduledAiOp::CastSpell {
                        player,
                        card_name: card_name.to_owned(),
                        target_hint,
                    },
                ));
            }
            "addCounters" if args.len() >= 6 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let phase_ord = phase_order_from_arg(&args[1]);
                let player = seat_from_java_player(&args[2]);
                if let (Some(card_name), Some(count)) = (
                    extract_quoted(&args[3]),
                    eval_int_expr(&args[5], &int_vars).and_then(|v| u32::try_from(v).ok()),
                ) {
                    scheduled.push((
                        turn,
                        phase_ord,
                        cur_idx,
                        ScheduledAiOp::AddCounters {
                            player,
                            card_name: card_name.to_owned(),
                            kind: args[4].clone(),
                            count,
                        },
                    ));
                }
            }
            "attack" if args.len() >= 3 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let attacker = seat_from_java_player(&args[1]);
                let Some(card_name) = extract_quoted(&args[2]) else {
                    return unsupported_case(
                        file_name,
                        method_name,
                        class_kind,
                        engine_bucket,
                        ai_ops_count,
                        "unmodeled_attack",
                        started,
                    );
                };
                let defender = args.get(3).map_or_else(
                    || {
                        if attacker == PlayerId(1) {
                            PlayerId(2)
                        } else {
                            PlayerId(1)
                        }
                    },
                    |p| seat_from_java_player(p),
                );
                scheduled.push((
                    turn,
                    phase_order_from_arg("DECLARE_ATTACKERS"),
                    cur_idx,
                    ScheduledAiOp::Attack {
                        attacker,
                        card_name: card_name.to_owned(),
                        defender,
                    },
                ));
            }
            "aiPlayStep" if args.len() >= 3 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let phase = TracePhase::parse(args[1].trim()).unwrap_or(TracePhase::PrecombatMain);
                let phase_ord = phase_order_from_arg(&args[1]);
                let player_idx = if args.len() == 4 { 3 } else { 2 };
                let player = seat_from_java_player(&args[player_idx]);
                let op = if phase == TracePhase::DeclareBlockers {
                    ScheduledAiOp::AiBlockStep { defender: player }
                } else {
                    ScheduledAiOp::AiPriorityStep {
                        actor: player,
                        play_all: false,
                    }
                };
                scheduled.push((turn, phase_ord, cur_idx, op));
            }
            "aiPlayPriority" if args.len() >= 3 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let phase_ord = phase_order_from_arg(&args[1]);
                let actor = seat_from_java_player(&args[2]);
                let play_all = args.get(3).is_some_and(|s| s.trim() == "true");
                scheduled.push((
                    turn,
                    phase_ord,
                    cur_idx,
                    ScheduledAiOp::AiPriorityStep { actor, play_all },
                ));
            }
            "aiPlayStack" if args.len() >= 3 => {
                let turn = eval_int_expr(&args[0], &int_vars)
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(1);
                let phase_ord = phase_order_from_arg(&args[1]);
                let actor = seat_from_java_player(&args[2]);
                scheduled.push((
                    turn,
                    phase_ord,
                    cur_idx,
                    ScheduledAiOp::AiPriorityStep {
                        actor,
                        play_all: false,
                    },
                ));
            }
            "checkBlockers" | "checkAttackers" => {
                if let Ok(parsed) = parse_ai_assertions(line, &int_vars) {
                    let turn = args
                        .get(1)
                        .and_then(|a| eval_int_expr(a, &int_vars))
                        .and_then(|v| u32::try_from(v).ok())
                        .unwrap_or(1);
                    let phase_ord = if name == "checkBlockers" {
                        phase_order_from_arg("DECLARE_BLOCKERS")
                    } else {
                        phase_order_from_arg("DECLARE_ATTACKERS")
                    };
                    for a in parsed {
                        scheduled.push((turn, phase_ord, cur_idx, ScheduledAiOp::InlineCheck(a)));
                    }
                }
            }
            "checkLife"
            | "checkPermanentCount"
            | "checkGraveyardCount"
            | "checkExileCount"
            | "checkCommandCardCount"
            | "checkStackSize" => {
                if let Ok(parsed) = parse_ai_assertions(line, &int_vars) {
                    let turn = args
                        .get(1)
                        .and_then(|a| eval_int_expr(a, &int_vars))
                        .and_then(|v| u32::try_from(v).ok())
                        .unwrap_or(1);
                    let phase_ord = args
                        .get(2)
                        .map_or(phase_order_from_arg("POSTCOMBAT_MAIN"), |p| {
                            phase_order_from_arg(p)
                        });
                    for a in parsed {
                        scheduled.push((turn, phase_ord, cur_idx, ScheduledAiOp::InlineCheck(a)));
                    }
                }
            }
            "assertLife"
            | "assertPermanentCount"
            | "assertGraveyardCount"
            | "assertExileCount"
            | "assertHandCount"
            | "assertTapped"
            | "assertTappedCount"
            | "assertPowerToughness"
            | "assertCounterCount"
            | "assertDamageReceived" => {
                if let Ok(parsed) = parse_ai_assertions(line, &int_vars) {
                    post_asserts.extend(parsed);
                }
            }
            "setChoice" | "addTarget" | "setModeChoice" => {
                sim.has_manual_choices = true;
            }
            "playerA.setAIPlayer"
            | "playerB.setAIPlayer"
            | "playerC.setAIPlayer"
            | "playerD.setAIPlayer"
            | "waitStackResolved"
            | "setStopAt"
            | "setStrictChooseMode"
            | "execute" => {}
            other => {
                return unsupported_case(
                    file_name,
                    method_name,
                    class_kind,
                    engine_bucket,
                    ai_ops_count,
                    &format!("unmodeled_call:{other}"),
                    started,
                );
            }
        }
    }

    if sim.has_manual_choices {
        return unsupported_case(
            file_name,
            method_name,
            class_kind,
            engine_bucket,
            ai_ops_count,
            "unmodeled_manual_choice_hint",
            started,
        );
    }

    // Execute strictly in chronological (turn, phase_order, stmt_idx) order.
    scheduled.sort_by_key(|(turn, phase_ord, idx, _)| (*turn, *phase_ord, *idx));
    let mut inline_failure: Option<String> = None;
    for (_, _, _, op) in scheduled {
        match op {
            ScheduledAiOp::PlayLand { player, card_name } => sim.play_land(player, &card_name),
            ScheduledAiOp::CastSpell {
                player,
                card_name,
                target_hint,
            } => sim.cast_manual_spell(player, &card_name, target_hint.as_deref()),
            ScheduledAiOp::AddCounters {
                player,
                card_name,
                kind,
                count,
            } => sim.add_counters(player, &card_name, &kind, count),
            ScheduledAiOp::Attack {
                attacker,
                card_name,
                defender,
            } => sim.declare_attack(attacker, &card_name, defender),
            ScheduledAiOp::AiBlockStep { defender } => sim.run_ai_block_step(defender),
            ScheduledAiOp::AiPriorityStep { actor, play_all } => {
                sim.run_ai_priority_step(actor, play_all);
            }
            ScheduledAiOp::InlineCheck(a) => {
                if let Err(msg) = sim.verify_assertions(&[a]) {
                    inline_failure = Some(msg);
                    break;
                }
            }
        }
    }

    let decision_source = sim.source_label();
    let (outcome, reason) = if sim.decisions == 0 {
        (
            AiTestOutcome::Unsupported,
            "no_tactical_step_executed".to_owned(),
        )
    } else if let Some(msg) = inline_failure {
        (AiTestOutcome::Mismatch, sanitize_ascii(&msg))
    } else {
        let to_check = if post_asserts.is_empty() {
            &asserts
        } else {
            &post_asserts
        };
        match sim.verify_assertions(to_check) {
            Ok(()) => (AiTestOutcome::Pass, "tactical_sim_pass".to_owned()),
            Err(msg) => (AiTestOutcome::Mismatch, sanitize_ascii(&msg)),
        }
    };

    AiTestCaseResult {
        file_name: file_name.to_owned(),
        method_name: method_name.to_owned(),
        class_kind,
        outcome,
        engine_bucket,
        ai_ops_count,
        tactical_decisions: sim.decisions,
        decision_source,
        reason,
        elapsed_us: started.elapsed().as_micros() as u64,
    }
}

enum ScheduledAiOp {
    PlayLand {
        player: PlayerId,
        card_name: String,
    },
    CastSpell {
        player: PlayerId,
        card_name: String,
        target_hint: Option<String>,
    },
    AddCounters {
        player: PlayerId,
        card_name: String,
        kind: String,
        count: u32,
    },
    Attack {
        attacker: PlayerId,
        card_name: String,
        defender: PlayerId,
    },
    AiBlockStep {
        defender: PlayerId,
    },
    AiPriorityStep {
        actor: PlayerId,
        play_all: bool,
    },
    InlineCheck(ParsedAiAssert),
}

fn phase_order_from_arg(raw: &str) -> u8 {
    let s = raw.trim().to_ascii_uppercase();
    if s.contains("UNTAP") {
        1
    } else if s.contains("UPKEEP") {
        2
    } else if s.contains("DRAW") {
        3
    } else if s.contains("PRECOMBAT_MAIN") {
        4
    } else if s.contains("BEGIN_COMBAT") {
        5
    } else if s.contains("DECLARE_ATTACKERS") {
        6
    } else if s.contains("DECLARE_BLOCKERS") {
        7
    } else if s.contains("FIRST_COMBAT_DAMAGE") {
        8
    } else if s.contains("COMBAT_DAMAGE") {
        9
    } else if s.contains("END_COMBAT") {
        10
    } else if s.contains("POSTCOMBAT_MAIN") {
        11
    } else if s.contains("END_TURN") {
        12
    } else {
        4
    }
}

fn unsupported_case(
    file_name: &str,
    method_name: &str,
    class_kind: Option<AiTestClassKind>,
    engine_bucket: String,
    ai_ops_count: usize,
    reason: &str,
    started: Instant,
) -> AiTestCaseResult {
    AiTestCaseResult {
        file_name: file_name.to_owned(),
        method_name: method_name.to_owned(),
        class_kind,
        outcome: AiTestOutcome::Unsupported,
        engine_bucket,
        ai_ops_count,
        tactical_decisions: 0,
        decision_source: "none".to_owned(),
        reason: sanitize_ascii(reason),
        elapsed_us: started.elapsed().as_micros() as u64,
    }
}

/// Runs the AI parity harness across an in-memory map of `(rel_path, java_source)`.
#[must_use]
pub fn run_ai_java_sources(
    sources: &[(String, String)],
    specs: &BTreeMap<String, OracleCardSpecOverlay>,
    atomic_cards_loaded: usize,
    config: &AiRunnerConfig,
) -> AiCorpusParityReport {
    let mut cases = Vec::new();
    let mut per_file = Vec::new();
    let mut reason_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut minimax_decisions = 0_usize;
    let mut qwen4_decisions = 0_usize;
    let mut fallback_decisions = 0_usize;

    let mut sorted_sources: Vec<&(String, String)> = sources.iter().collect();
    sorted_sources.sort_by(|a, b| a.0.cmp(&b.0));

    for (rel_path, content) in sorted_sources {
        let class_kind = parse_ai_test_class_kind(content);
        let inlined = inline_private_helpers(content);
        let methods = split_junit_test_methods(rel_path, &inlined);
        let mut f_pass = 0_usize;
        let mut f_mismatch = 0_usize;
        let mut f_unsup = 0_usize;

        for m in &methods {
            let res =
                run_single_ai_test(rel_path, &inlined, &m.method_name, &m.body, specs, config);
            match res.outcome {
                AiTestOutcome::Pass => f_pass += 1,
                AiTestOutcome::Mismatch => {
                    f_mismatch += 1;
                    *reason_counts.entry(res.reason.clone()).or_insert(0) += 1;
                }
                AiTestOutcome::Unsupported => {
                    f_unsup += 1;
                    *reason_counts.entry(res.reason.clone()).or_insert(0) += 1;
                }
            }
            match res.decision_source.as_str() {
                "qwen4_ranked" => qwen4_decisions += res.tactical_decisions,
                "minimax_fallback" => fallback_decisions += res.tactical_decisions,
                "minimax" => minimax_decisions += res.tactical_decisions,
                _ => {}
            }
            cases.push(res);
        }

        per_file.push(AiFileParitySummary {
            file_name: rel_path.clone(),
            class_kind,
            total_tests: methods.len(),
            passed: f_pass,
            mismatch: f_mismatch,
            unsupported: f_unsup,
        });
    }

    let passed = cases
        .iter()
        .filter(|c| c.outcome == AiTestOutcome::Pass)
        .count();
    let mismatch = cases
        .iter()
        .filter(|c| c.outcome == AiTestOutcome::Mismatch)
        .count();
    let unsupported = cases
        .iter()
        .filter(|c| c.outcome == AiTestOutcome::Unsupported)
        .count();

    let mut top_reasons: Vec<(String, usize)> = reason_counts.into_iter().collect();
    top_reasons.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    top_reasons.truncate(20);

    let digest_hex = compute_report_digest(&cases);

    AiCorpusParityReport {
        files_scanned: per_file.len(),
        total_tests: cases.len(),
        passed,
        mismatch,
        unsupported,
        atomic_cards_loaded,
        minimax_decisions,
        qwen4_decisions,
        fallback_decisions,
        digest_hex,
        per_file,
        cases,
        top_reasons,
    }
}

/// Recursively walks `ai_dir` for `.java` files and executes all discovered `@Test` methods.
pub fn run_ai_corpus_dir(
    ai_dir: &Path,
    specs: &BTreeMap<String, OracleCardSpecOverlay>,
    atomic_cards_loaded: usize,
    config: &AiRunnerConfig,
) -> Result<AiCorpusParityReport, XmageOracleError> {
    let mut sources = Vec::new();
    collect_java_files(ai_dir, ai_dir, &mut sources)?;
    Ok(run_ai_java_sources(
        &sources,
        specs,
        atomic_cards_loaded,
        config,
    ))
}

fn collect_java_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, String)>,
) -> Result<(), XmageOracleError> {
    let entries = fs::read_dir(dir).map_err(|err| XmageOracleError::ScenarioConversion {
        detail: err.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| XmageOracleError::ScenarioConversion {
            detail: err.to_string(),
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_java_files(root, &path, out)?;
        } else if path.extension().is_some_and(|e| e == "java") {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            let text =
                fs::read_to_string(&path).map_err(|err| XmageOracleError::ScenarioConversion {
                    detail: err.to_string(),
                })?;
            out.push((rel, text));
        }
    }
    Ok(())
}

/// Renders a pure-ASCII Markdown report with per-file PASS/MISMATCH/UNSUPPORTED totals.
#[must_use]
pub fn render_ai_parity_markdown(report: &AiCorpusParityReport) -> String {
    let mut out = String::new();
    out.push_str("# XMage AI Parity Report (Minimax + Qwen-4 + AtomicCards)\n\n");
    out.push_str(&format!(
        "- Files scanned: `{}`\n- Total `@Test` methods: `{}`\n- `PASS`: **`{}`**\n- `MISMATCH`: `{}`\n- `UNSUPPORTED`: `{}`\n- `AtomicCards` loaded: `{}`\n- Minimax decisions: `{}` (Qwen-4 ranked: `{}`, fallback: `{}`)\n- Digest: `{}`\n\n",
        report.files_scanned,
        report.total_tests,
        report.passed,
        report.mismatch,
        report.unsupported,
        report.atomic_cards_loaded,
        report.minimax_decisions,
        report.qwen4_decisions,
        report.fallback_decisions,
        report.digest_hex
    ));
    out.push_str("| File | Total | PASS | MISMATCH | UNSUPPORTED |\n");
    out.push_str("| --- | ---: | ---: | ---: | ---: |\n");
    for row in &report.per_file {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            row.file_name, row.total_tests, row.passed, row.mismatch, row.unsupported
        ));
    }
    if !report.top_reasons.is_empty() {
        out.push_str("\n## Top Non-Pass Reasons\n\n");
        for (reason, count) in &report.top_reasons {
            out.push_str(&format!("- `{count}`: `{reason}`\n"));
        }
    }
    out
}

fn sanitize_ascii(s: &str) -> String {
    s.chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '?' })
        .take(160)
        .collect()
}

fn compute_report_digest(cases: &[AiTestCaseResult]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for c in cases {
        for b in c
            .file_name
            .bytes()
            .chain(b":".iter().copied())
            .chain(c.method_name.bytes())
            .chain(b"=".iter().copied())
            .chain(c.outcome.label().bytes())
        {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}
