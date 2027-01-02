//! Clean-room Java-Test-to-IR Live Batch Executor.
//!
//! Parses standard `CardTestPlayerBase` / `CardTestMultiPlayerBase` Java test
//! methods into a clean-room IR and **actually executes them** against
//! `ef_mtg_rules::GameState`, `ef_mtg_rules::combat`, and
//! `ef_mtg_oracle::execute_oracle_text_ir`.
//!
//! Every test is classified honestly (zero greenwashing):
//! - [`LiveExecBucket::Pass`] -- every call was supported, executed against real
//!   state, at least one assertion ran, and all assertions passed.
//! - [`LiveExecBucket::EngineMismatch`] -- every call was parsed and executed,
//!   and at least one assertion failed against the live `GameState`.
//! - [`LiveExecBucket::UnsupportedCall`] -- one or more calls, card effects, or
//!   arguments are outside the modeled subset, or the test had zero executable
//!   assertions.

#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use ef_mtg_corpus::fnv1a_64;
use ef_mtg_oracle::{
    CardBlueprint, CardType, CompiledOracleCard, EffectNode, IrExecutionContext, IrExecutionEvent,
    IrTargetRef, TapRequirement, execute_oracle_text_ir, full_builtin_card_registry,
};
use ef_mtg_rules::combat::{
    CombatDefenderTarget, CommanderStatus, ExtendedCombatKeywords, ExtendedCombatProfile,
    OrderedMultiBlockAssignment, SummoningSickness, resolve_multi_blocker_combat_cr509_510,
};
use ef_mtg_rules::g150_battle_blitz_plane::{
    BatchedRollbackScope, BattleRegistry, BlitzTracker, OrderedLibraryHarness, PlanarDeckState,
    PlaneCardSpec, SpeedTracker,
};
use ef_mtg_rules::g150_blink_emblem_coin::{
    CoinFace, CoinFlipQueue, EmblemEffectKind, EmblemEffectRegistry, ExiledCardCounterKind,
    ExiledCardCounterLedger,
};
use ef_mtg_rules::g155_attachments_daynight_xspells::{
    AttachHostSpec, DayNightController, EquipTimingContext, HostBlockReason,
    attach_equipment_checked, is_attached_to,
};
use ef_mtg_rules::zones::AttachmentRegistry;
use ef_mtg_rules::{
    CardDefId, Color, ColorIdentity, CounterKind, FormatRules, GameState, KeywordAbility,
    LossReason, ManaPool, ManaUnit, ObjectId, PermanentState, PlayerId, PlayerStatus, TapState,
    ZoneContents, ZoneId, ZoneKind,
};
use serde::{Deserialize, Serialize};

use crate::conformance_ledger::{default_known_card_names, split_junit_test_methods};
use crate::error::XmageOracleError;
use crate::ir::{TraceAssertion, TraceZone};
use crate::staple_card_specs::staple_card_specs_ext::HYDRATED_EXT_CARDS;
use crate::staple_card_specs::{HYDRATED_CORPUS_CARDS, HydratedCardSpec};
use crate::xmage_dsl::{
    MAX_FOR_LOOP_ITERS, expand_bounded_for_loops as dsl_expand_bounded_for_loops,
    inline_private_helpers, lower_assert_equals_expr, lower_assert_false_expr,
    lower_assert_true_expr, lower_safe_run_code_lambda, parse_int_const_decl,
    parse_permanent_lookup_decl, parse_string_const_decl,
};

/// Honest three-way classification outcome for live batch execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LiveExecBucket {
    /// All calls executed against `GameState`, `>= 1` assertion ran, all passed.
    Pass,
    /// All calls executed against `GameState`, `>= 1` assertion failed.
    EngineMismatch,
    /// Contains unmodeled Java calls, unmodeled cast/activated cards, dynamic
    /// arguments, or zero executable assertions.
    UnsupportedCall,
}

impl LiveExecBucket {
    /// Stable uppercase ASCII label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::EngineMismatch => "ENGINE_MISMATCH",
            Self::UnsupportedCall => "UNSUPPORTED_CALL",
        }
    }
}

/// Normalized player seat inside a parsed live-execution test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ExecSeat(pub u32);

impl ExecSeat {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "playerA" => Some(Self(0)),
            "playerB" => Some(Self(1)),
            "playerC" => Some(Self(2)),
            "playerD" => Some(Self(3)),
            _ => None,
        }
    }

    fn to_player_id(self) -> PlayerId {
        PlayerId(self.0)
    }
}

/// Parsed IR statement from a Java test method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiveExecIrOp {
    /// `addCard(zone, player, name[, count[, tapped]])`
    AddCard {
        zone: ZoneKind,
        player: ExecSeat,
        card_name: String,
        count: u32,
        tapped: bool,
    },
    /// `setLife(player, value)`
    SetLife { player: ExecSeat, life: i32 },
    /// `castSpell(turn, phase, player, cardName[, target])`
    CastSpell {
        turn: u32,
        phase: String,
        player: ExecSeat,
        card_name: String,
        target_player: Option<ExecSeat>,
        target_card: Option<String>,
    },
    /// `activateAbility(turn, phase, player, abilityText[, target])`
    ActivateAbility {
        turn: u32,
        phase: String,
        player: ExecSeat,
        ability_text: String,
        target_player: Option<ExecSeat>,
        target_card: Option<String>,
    },
    /// `attack(turn, player, attackerName[, defender | defenderCardName])`
    Attack {
        turn: u32,
        attacker_controller: ExecSeat,
        attacker_name: String,
        defender: Option<ExecSeat>,
        defender_name: Option<String>,
    },
    /// `block(turn, player, blockerName, attackerName)`
    Block {
        turn: u32,
        blocker_controller: ExecSeat,
        blocker_name: String,
        attacker_name: String,
    },
    /// `setStopAt(turn, phase)`
    SetStopAt { turn: u32, phase: String },
    /// `assertLife(player, expected)`
    AssertLife { player: ExecSeat, expected: i32 },
    /// `assertPermanentCount(player, [name,] expected)`
    AssertPermanentCount {
        player: ExecSeat,
        card_name: Option<String>,
        expected: usize,
    },
    /// `assertGraveyardCount(player, [name,] expected)`
    AssertGraveyardCount {
        player: ExecSeat,
        card_name: Option<String>,
        expected: usize,
    },
    /// `assertHandCount(player, [name,] expected)`
    AssertHandCount {
        player: ExecSeat,
        card_name: Option<String>,
        expected: usize,
    },
    /// `assertPowerToughness(player, name, power, toughness)`
    AssertPowerToughness {
        player: ExecSeat,
        card_name: String,
        expected_power: i32,
        expected_toughness: i32,
    },
    /// `assertTapped([player,] name, expected)`
    AssertTapped {
        player: Option<ExecSeat>,
        card_name: String,
        expected: bool,
    },
    /// `assertExileCount([player,] [name,] expected)`
    AssertExileCount {
        player: Option<ExecSeat>,
        card_name: Option<String>,
        expected: usize,
    },
    /// `skipInitShuffling()`
    SkipInitShuffling,
    /// `removeAllCardsFromLibrary(player)`
    RemoveAllCardsFromLibrary { player: ExecSeat },
    /// `removeAllCardsFromHand(player)`
    RemoveAllCardsFromHand { player: ExecSeat },
    /// `setChoice(player, choice)`
    SetChoice { player: ExecSeat, choice: String },
    /// `addTarget(player, target)`
    AddTarget { player: ExecSeat, target: String },
    /// `setModeChoice(player, mode)`
    SetModeChoice { player: ExecSeat, mode: String },
    /// `playLand(turn, [phase,] player, cardName)`
    PlayLand {
        turn: u32,
        player: ExecSeat,
        card_name: String,
    },
    /// `activateManaAbility(turn, phase, player, abilityText)`
    ActivateManaAbility {
        turn: u32,
        phase: String,
        player: ExecSeat,
        ability_text: String,
    },
    /// `checkPlayableAbility(turn, phase, player, abilityText, expected)`
    CheckPlayableAbility {
        turn: u32,
        phase: String,
        player: ExecSeat,
        ability_text: String,
        expected: bool,
    },
    /// `assertCounterCount([player,] name, counterType, expected)`
    AssertCounterCount {
        player: Option<ExecSeat>,
        card_name: String,
        counter_type: String,
        expected: u32,
    },
    /// `assertCounterCount(player, CounterType.X, expected)`
    AssertPlayerCounterCount {
        player: ExecSeat,
        counter_type: String,
        expected: u32,
    },
    /// `assertTappedCount([player,] cardName, expectedTapped, expectedCount)`
    AssertTappedCount {
        player: Option<ExecSeat>,
        card_name: String,
        expected_tapped: bool,
        expected_count: usize,
    },
    /// `assertAbility(player, cardName, abilityExpr, expected)`
    AssertAbility {
        player: ExecSeat,
        card_name: String,
        ability_expr: String,
        expected: bool,
    },
    /// `assertType([player,] cardName, cardType, expected)`
    AssertType {
        player: Option<ExecSeat>,
        card_name: String,
        card_type: String,
        expected: bool,
    },
    /// `assertLibraryCount(player, [name,] expected)`
    AssertLibraryCount {
        player: ExecSeat,
        card_name: Option<String>,
        expected: usize,
    },
    /// `assertDamageReceived(player, cardName, expected)`
    AssertDamageReceived {
        player: ExecSeat,
        card_name: String,
        expected: u32,
    },
    /// `assertSubtype([player,] cardName, subtype[, expected])`
    AssertSubtype {
        player: Option<ExecSeat>,
        card_name: String,
        subtype: String,
        expected: bool,
    },
    /// `addCustomEffect_TargetDestroy(player)`
    AddCustomEffectTargetDestroy { player: ExecSeat },
    /// `addCustomEffect_TargetBlink(player)` (CR 400.7 exile and return under owner's control).
    AddCustomEffectTargetBlink { player: ExecSeat },
    /// `addCustomEffect_TargetDamage(player, amount)`
    AddCustomEffectTargetDamage { player: ExecSeat, amount: u32 },
    /// `assertAbilityCount(player, cardName, abilityClass, expected)`
    AssertAbilityCount {
        player: ExecSeat,
        card_name: String,
        ability_expr: String,
        expected: usize,
    },
    /// `assertEmblemCount(player[, emblemName], expected)`
    AssertEmblemCount {
        player: ExecSeat,
        emblem_name: Option<String>,
        expected: usize,
    },
    /// `assertAttachedTo(player, attachmentName, hostName, expected)`
    AssertAttachedTo {
        player: ExecSeat,
        attachment_name: String,
        host_name: String,
        expected: bool,
    },
    /// `checkStackSize(desc, turn, phase, player, expected)`
    CheckStackSize { player: ExecSeat, expected: usize },
    /// `waitStackResolved(turn, phase[, onlyOne])`
    WaitStackResolved { only_one: bool },
    /// `checkMonarch(desc, turn, phase, player, expectedOrNull)`
    CheckMonarch { expected: Option<ExecSeat> },
    /// `addCounters(turn, phase, player, cardName, counterType, count)`
    AddCounters {
        player: ExecSeat,
        card_name: String,
        counter_type: String,
        count: u32,
    },
    /// `checkManaPool(desc, turn, phase, player, colors, expected)`
    CheckManaPool {
        player: ExecSeat,
        colors: String,
        expected: u32,
    },
    /// `concede(turn, phase, player)`
    Concede { player: ExecSeat },
    /// `aiPlayStep(turn, phase, player)`
    AiPlayStep {
        turn: u32,
        phase: String,
        player: ExecSeat,
    },
    /// `aiPlayPriority(turn, phase, player)`
    AiPlayPriority {
        turn: u32,
        phase: String,
        player: ExecSeat,
    },
    /// `currentGame.setDaytime(isDay)`
    SetDaytime { is_day: bool },
    /// `checkStackObject(desc, turn, phase, player, text, expected)`
    CheckStackObject {
        player: ExecSeat,
        text: String,
        expected: usize,
    },
    /// `assertColor(player, cardName, colorExpr, expected)`
    AssertColor {
        player: ExecSeat,
        card_name: String,
        color_expr: String,
        expected: bool,
    },
    /// `Assert.fail([msg])`
    AssertFail { message: String },
    /// `addEmblem(player, emblemName)`
    AddEmblem {
        player: ExecSeat,
        emblem_name: String,
    },
    /// `setFlipCoinResult(player, heads)`
    SetFlipCoinResult { player: ExecSeat, heads: bool },
    /// `assertBattle(owner, protector, cardName)`
    AssertBattle {
        owner: ExecSeat,
        protector: ExecSeat,
        card_name: String,
    },
    /// `assertBlitzed(cardName, expected)`
    AssertBlitzed { card_name: String, expected: bool },
    /// `assertSpeed(player, expected)`
    AssertSpeed { player: ExecSeat, expected: u8 },
    /// `assertCounterOnExiledCardCount(cardName, counterType, expected)`
    AssertCounterOnExiledCardCount {
        card_name: String,
        counter_type: String,
        expected: u32,
    },
    /// `initLibrary()`
    InitLibrary,
    /// `assertLibrary(player, cards...)`
    AssertLibrary {
        player: ExecSeat,
        cards: Vec<String>,
    },
    /// `addPlane(player, planeEnum)`
    AddPlane {
        player: ExecSeat,
        plane_name: String,
    },
    /// `rollbackAfterActionsStart()`
    RollbackStart,
    /// `rollbackAfterActionsEnd()`
    RollbackEnd,
    /// `setDieRollResult(player, value)`
    SetDieRollResult { player: ExecSeat, value: i32 },
    /// `assertCommandZoneCount(player[, cardName], expected)`
    AssertCommandZoneCount {
        player: ExecSeat,
        card_name: Option<String>,
        expected: usize,
    },
    /// `checkAttackers(desc, turn, player, attackerNames...)`
    CheckAttackers {
        turn: u32,
        player: ExecSeat,
        attackers: Vec<String>,
    },
    /// `checkBlockers(desc, turn, player, blockerNames...)`
    CheckBlockers {
        turn: u32,
        player: ExecSeat,
        blockers: Vec<String>,
    },
    /// `assertTokenCount(player[, tokenName], expected)`
    AssertTokenCount {
        player: ExecSeat,
        token_name: Option<String>,
        expected: usize,
    },
    /// `addTargetAmount(player, target[, amount])`
    AddTargetAmount {
        player: ExecSeat,
        target: String,
        amount: u32,
    },
    /// `setChoiceAmount(player, amounts...)`
    SetChoiceAmount { player: ExecSeat, amounts: Vec<i32> },
    /// `checkHandCount(desc, turn, phase, player, expected)`
    CheckHandCount { player: ExecSeat, expected: usize },
    /// `checkPermanentTapped(desc, turn, phase, player, cardName, expectedTapped[, count])`
    CheckPermanentTapped {
        player: ExecSeat,
        card_name: String,
        expected_tapped: bool,
        expected_count: Option<usize>,
    },
    /// Marker emitted by `try { execute(); ... } catch (AssertionError|Throwable e) { ... }`.
    ExpectExecuteError,
    /// `ManaOptions <var> = <player>.getAvailableManaTest(currentGame);`
    SnapshotManaOptions { var_name: String, player: ExecSeat },
    /// `Assert.assertEquals(expected, <manaVar>.size())`
    AssertManaOptionsSize { var_name: String, expected: usize },
    /// `Assert.assertTrue/False(<manaVar>.isEmpty())`
    AssertManaOptionsEmpty {
        var_name: String,
        expected_empty: bool,
    },
    /// Deterministic live player-stat check (`"life"`, `"hand"`, `"graveyard"`, `"library"`, `"exile"`, `"battlefield"`).
    AssertPlayerStat {
        player: ExecSeat,
        stat: &'static str,
        expected: i32,
    },
    /// Deterministic live player-stat comparison (`<`, `<=`, `>`, `>=`, `==`, `!=`).
    AssertPlayerStatCmp {
        player: ExecSeat,
        stat: &'static str,
        op: &'static str,
        rhs: i32,
    },
    /// Deterministic live player boolean query (`"hasLost"`, `"isInGame"`, `"hasWon"`).
    AssertPlayerStateBool {
        player: ExecSeat,
        query: &'static str,
        expected: bool,
    },
    /// Deterministic live permanent presence assertion (`Assert.assertNotNull`/`assertNull`).
    AssertPermExists {
        player: Option<ExecSeat>,
        card_name: String,
        expected: bool,
    },
    /// Deterministic live permanent numeric stat check (`"power"`, `"toughness"`, `"mana_value"`).
    AssertPermStat {
        player: Option<ExecSeat>,
        card_name: String,
        stat: &'static str,
        expected: i32,
    },
    /// Deterministic live permanent boolean query (`"isLegendary"`, `"isArtifact"`, `"isCreature"`,
    /// `"isEnchantment"`, `"isLand"`, `"isPlaneswalker"`, `"isTapped"`, `"attachmentsEmpty"`,
    /// `"attachedToNull"`).
    AssertPermBool {
        player: Option<ExecSeat>,
        card_name: String,
        query: &'static str,
        expected: bool,
    },
    /// Deterministic live permanent attachment count comparison (`perm.getAttachments().size()`).
    AssertPermAttachmentsSize {
        player: Option<ExecSeat>,
        card_name: String,
        op: &'static str,
        expected: usize,
    },
    /// Deterministic live permanent name check (`perm.getName()`).
    AssertPermName {
        player: Option<ExecSeat>,
        card_name: String,
        expected: String,
    },
    /// Deterministic live permanent controller check (`perm.getControllerId()`).
    AssertPermController {
        player: Option<ExecSeat>,
        card_name: String,
        expected: ExecSeat,
    },
    /// Deterministic live permanent attached-to host check (`eq.getAttachedTo() == host.getId()`).
    AssertPermAttachedTo {
        player: Option<ExecSeat>,
        card_name: String,
        expected_host: String,
    },
    /// Deterministic live game integer query (`"turnNum"`).
    AssertGameStat { stat: &'static str, expected: i32 },
    /// Deterministic live game player-id query (`"monarchId"`, `"activePlayerId"`).
    AssertGameIdQuery {
        query: &'static str,
        expected_player: ExecSeat,
    },
    /// Deterministic live permanent keyword check (`perm.getAbilities().contains(<Kw>Ability.getInstance())`).
    AssertPermHasKeyword {
        player: Option<ExecSeat>,
        card_name: String,
        keyword: String,
        expected: bool,
    },
    /// Deterministic live permanent color check (`perm.getColor(currentGame).is<Color>()`).
    AssertPermColor {
        player: Option<ExecSeat>,
        card_name: String,
        color: Color,
        expected: bool,
    },
    /// Deterministic live player zone top/bottom card name check.
    AssertPlayerZoneEdgeName {
        player: ExecSeat,
        zone: ZoneKind,
        from_top: bool,
        expected: String,
    },
    /// Deterministic live game battlefield count (`getBattlefield().getAllActivePermanents(CardType.X).size()`).
    AssertGameBattlefieldCount {
        card_type: Option<CardType>,
        expected: usize,
    },
    /// Deterministic live player mana pool color count (`playerX.getManaPool().get(ManaType.X)`).
    AssertPlayerManaPoolUnit {
        player: ExecSeat,
        color: Option<Color>,
        expected: u32,
    },
    /// Deterministic live player mana string (`getManaAvailable(currentGame).toString()`,
    /// `getManaPool().getMana().toString()`).
    AssertPlayerManaStr {
        player: ExecSeat,
        query: &'static str,
        expected: String,
    },
    /// Deterministic live game boolean query (`"hasEnded"`, `"isADraw"`).
    AssertGameStateBool { query: &'static str, expected: bool },
    /// `playerX.getLibrary().clear()`
    ClearLibrary { player: ExecSeat },
    /// `addCustomCardWithAbility(name, player, ability[, ..., CardType, manaCost, Zone, ...])`
    AddCustomCard {
        name: String,
        player: ExecSeat,
        zone: ZoneKind,
        is_creature: bool,
    },
    /// `assertManaOptions(expectedMana, manaOptionsVar[, ...])`
    AssertManaOptions {
        expected_mana: String,
        var_name: String,
    },
    /// `rollbackTurns(turn, phase, player, count)`
    RollbackTurns { count: usize },
}

/// Failure detail recorded when an executed assertion disagrees with `GameState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveExecMismatch {
    pub test_id: String,
    pub kind: String,
    pub expected: String,
    pub actual: String,
}

/// Execution outcome for a single Java test method.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveExecTestResult {
    pub file_label: String,
    pub test_id: String,
    pub bucket: LiveExecBucket,
    pub ops_executed: usize,
    pub assertions_checked: usize,
    pub primary_reason: String,
    pub mismatch: Option<LiveExecMismatch>,
    pub receipt_digest: u64,
}

/// Ranked frequency entry for mismatch signatures or unsupported calls.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveExecRankEntry {
    pub key: String,
    pub count: usize,
}

/// Aggregate report emitted by [`execute_corpus_dir`] / [`execute_java_sources`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveBatchExecReport {
    pub schema_version: u32,
    pub files_scanned: usize,
    pub tests_executed: usize,
    pub bucket_counts: BTreeMap<String, usize>,
    pub top_mismatch_signatures: Vec<LiveExecRankEntry>,
    pub top_unsupported_calls: Vec<LiveExecRankEntry>,
    pub mismatch_samples: Vec<LiveExecTestResult>,
    pub digest_hex: String,
}

/// Minimal clean-room card definition used strictly when executing known staples.
struct StapleCardSpec {
    name: &'static str,
    is_creature: bool,
    power: i32,
    toughness: i32,
    oracle_text: &'static str,
    keywords: &'static [KeywordAbility],
    is_instant_or_sorcery: bool,
}

const STAPLE_CARDS: &[StapleCardSpec] = &[
    StapleCardSpec {
        name: "plains",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {W}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "island",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {U}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "swamp",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {B}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "mountain",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {R}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "forest",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {G}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "wastes",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {C}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "lightning bolt",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Deals 3 damage to any target.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "shock",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Deals 2 damage to any target.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "flame slash",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Deals 4 damage to target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "giant growth",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Target creature gets +3/+3 until end of turn.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "murder",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Destroy target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "doom blade",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Destroy target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "wrath of god",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Destroy all creatures.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "day of judgment",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Destroy all creatures.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "damnation",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Destroy all creatures.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "divination",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Draw 2 cards.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "ancestral recall",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Draw 3 cards.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "healing salve",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "You gain 3 life.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "grizzly bears",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "runeclaw bear",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "balduvian bears",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "silvercoat lion",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "savannah lions",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "goblin piker",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "raging goblin",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[KeywordAbility::Haste],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "eager cadet",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "squire",
        is_creature: true,
        power: 1,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "memnite",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "ornithopter",
        is_creature: true,
        power: 0,
        toughness: 2,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "fugitive wizard",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "kraken hatchling",
        is_creature: true,
        power: 0,
        toughness: 4,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "hill giant",
        is_creature: true,
        power: 3,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "centaur courser",
        is_creature: true,
        power: 3,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "craw wurm",
        is_creature: true,
        power: 6,
        toughness: 4,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "air elemental",
        is_creature: true,
        power: 4,
        toughness: 4,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "serra angel",
        is_creature: true,
        power: 4,
        toughness: 4,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying, KeywordAbility::Vigilance],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "storm crow",
        is_creature: true,
        power: 1,
        toughness: 2,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "vampire nighthawk",
        is_creature: true,
        power: 2,
        toughness: 3,
        oracle_text: "",
        keywords: &[
            KeywordAbility::Flying,
            KeywordAbility::Deathtouch,
            KeywordAbility::Lifelink,
        ],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "elvish mystic",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "llanowar elves",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "birds of paradise",
        is_creature: true,
        power: 0,
        toughness: 1,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "giant spider",
        is_creature: true,
        power: 2,
        toughness: 4,
        oracle_text: "",
        keywords: &[KeywordAbility::Reach],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "swords to plowshares",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Exile target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "path to exile",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Exile target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "unsummon",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Return target creature to its owner's hand.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "barony vampire",
        is_creature: true,
        power: 3,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "barktooth warbeard",
        is_creature: true,
        power: 6,
        toughness: 5,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "canopy spider",
        is_creature: true,
        power: 1,
        toughness: 3,
        oracle_text: "",
        keywords: &[KeywordAbility::Reach],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "devilthorn fox",
        is_creature: true,
        power: 3,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "igneous cur",
        is_creature: true,
        power: 1,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "maritime guard",
        is_creature: true,
        power: 1,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "nessian asp",
        is_creature: true,
        power: 4,
        toughness: 5,
        oracle_text: "",
        keywords: &[KeywordAbility::Reach],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "anvilwrought raptor",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying, KeywordAbility::FirstStrike],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "darksteel myr",
        is_creature: true,
        power: 0,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "alpine grizzly",
        is_creature: true,
        power: 4,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "raptor companion",
        is_creature: true,
        power: 3,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "pillarfield ox",
        is_creature: true,
        power: 2,
        toughness: 4,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "bear",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "goblin",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "soldier",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "elf",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "zombie",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "cat",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "spirit",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "wall of omens",
        is_creature: true,
        power: 0,
        toughness: 4,
        oracle_text: "",
        keywords: &[KeywordAbility::Defender],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "baneslayer angel",
        is_creature: true,
        power: 5,
        toughness: 5,
        oracle_text: "",
        keywords: &[
            KeywordAbility::Flying,
            KeywordAbility::FirstStrike,
            KeywordAbility::Lifelink,
        ],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "goblin guide",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[KeywordAbility::Haste],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "isamaru, hound of konda",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "rune-tail, kitsune ascendant",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "elite vanguard",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "sol ring",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {C}{C}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "arcane signet",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add one mana of any color.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "command tower",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add one mana of any color.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "dark ritual",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Add {B}{B}{B}.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    // Top-frequency compact catalog cards hydrated with clean-room rules text & keywords (G156.1).
    StapleCardSpec {
        name: "disfigure",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Target creature gets -2/-2 until end of turn.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "terror",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Destroy target nonartifact, nonblack creature. It can't be regenerated.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "boomerang",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Return target permanent to its owner's hand.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "ephemerate",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Exile target creature you control, then return it to the battlefield under its owner's control.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "consider",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Look at the top card of your library. You may put that card into your graveyard. Draw a card.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "battlegrowth",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Put a +1/+1 counter on target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "chaplain's blessing",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "You gain 5 life.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "stoke the flames",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Convoke. Stoke the Flames deals 4 damage to any target.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "heartflame slash",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Heartflame Slash deals 3 damage to target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "redcap melee",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Redcap Melee deals 4 damage to target creature or planeswalker.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "stomp",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Damage can't be prevented this turn. Stomp deals 2 damage to any target.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "psionic blast",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Psionic Blast deals 4 damage to any target and 2 damage to you.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "scar",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Put a -1/-1 counter on target creature.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "raven's crime",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Target player discards a card.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "tome scour",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Target player mills five cards.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "glimpse the unthinkable",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Target player mills ten cards.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "zombify",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Return target creature card from your graveyard to the battlefield.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "ice",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Tap target permanent. Draw a card.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "fire",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Fire deals 2 damage divided as you choose among one or two targets.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "blur",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Exile target creature you control, then return it to the battlefield under its owner's control. Draw a card.",
        keywords: &[],
        is_instant_or_sorcery: true,
    },
    StapleCardSpec {
        name: "mind stone",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {C}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "hanweir battlements",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "{T}: Add {C}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "skyline cascade",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Skyline Cascade enters tapped. {T}: Add {U}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "snapcaster mage",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "Flash. When Snapcaster Mage enters, target instant or sorcery card in your graveyard gains flashback until end of turn.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "gonti, lord of luxury",
        is_creature: true,
        power: 2,
        toughness: 3,
        oracle_text: "Deathtouch",
        keywords: &[KeywordAbility::Deathtouch],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "ambush viper",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "Flash. Deathtouch",
        keywords: &[KeywordAbility::Deathtouch],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "colossal dreadmaw",
        is_creature: true,
        power: 6,
        toughness: 6,
        oracle_text: "Trample",
        keywords: &[KeywordAbility::Trample],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "thalia, guardian of thraben",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "First strike",
        keywords: &[KeywordAbility::FirstStrike],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "ancient bronze dragon",
        is_creature: true,
        power: 7,
        toughness: 7,
        oracle_text: "Flying",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "mulldrifter",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "Flying",
        keywords: &[KeywordAbility::Flying],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "kitesail corsair",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "thraben inspector",
        is_creature: true,
        power: 1,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "soul warden",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "myr enforcer",
        is_creature: true,
        power: 4,
        toughness: 4,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "alpha myr",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "bear cub",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "bonecrusher giant",
        is_creature: true,
        power: 4,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "delver of secrets",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "hanweir garrison",
        is_creature: true,
        power: 2,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "krovikan vampire",
        is_creature: true,
        power: 3,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "sejiri merfolk",
        is_creature: true,
        power: 2,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "putrid imp",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "stitcher's supplier",
        is_creature: true,
        power: 1,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "rotcrown ghoul",
        is_creature: true,
        power: 3,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "juggernaut",
        is_creature: true,
        power: 5,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "painter's servant",
        is_creature: true,
        power: 1,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "rowan, scion of war",
        is_creature: true,
        power: 4,
        toughness: 2,
        oracle_text: "Menace",
        keywords: &[KeywordAbility::Menace],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "sea-dasher octopus",
        is_creature: true,
        power: 2,
        toughness: 2,
        oracle_text: "Flash",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "asylum visitor",
        is_creature: true,
        power: 3,
        toughness: 1,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "jhoira, weatherlight captain",
        is_creature: true,
        power: 3,
        toughness: 3,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "karador, ghost chieftain",
        is_creature: true,
        power: 3,
        toughness: 4,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "phantasmal image",
        is_creature: true,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "spark double",
        is_creature: true,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "indominus rex, alpha",
        is_creature: true,
        power: 6,
        toughness: 6,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "isochron scepter",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "maskwood nexus",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "animate dead",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Enchant creature card in a graveyard",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "control magic",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Enchant creature",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "holy strength",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Enchant creature",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "rest in peace",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "bitterblossom",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "fervor",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "omniscience",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "upwelling",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "skullclamp",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Equipped creature gets +1/-1. Equip {1}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
    StapleCardSpec {
        name: "lightning greaves",
        is_creature: false,
        power: 0,
        toughness: 0,
        oracle_text: "Equipped creature has haste and shroud. Equip {0}.",
        keywords: &[],
        is_instant_or_sorcery: false,
    },
];

/// Unified resolved card definition merging the full built-in `ef-mtg-cards` catalog
/// with the local minimal staple fallback table.
#[derive(Clone)]
struct ResolvedCardSpec {
    card_types: BTreeSet<CardType>,
    power: i32,
    toughness: i32,
    oracle_text: String,
    keywords: Vec<KeywordAbility>,
    keyword_names: BTreeSet<String>,
    ext_keywords: ExtendedCombatKeywords,
    subtypes: BTreeSet<String>,
    mana_value: u32,
    mana_produced: u32,
    produced_colors: Vec<Color>,
    color_identity: ColorIdentity,
    enters_tapped: bool,
    is_legendary: bool,
    starting_loyalty: u32,
}

impl ResolvedCardSpec {
    fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }

    fn is_instant_or_sorcery(&self) -> bool {
        self.card_types.contains(&CardType::Instant) || self.card_types.contains(&CardType::Sorcery)
    }

    fn is_land(&self) -> bool {
        self.card_types.contains(&CardType::Land)
    }
}

fn keyword_from_name(raw: &str) -> Option<KeywordAbility> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "flying" => Some(KeywordAbility::Flying),
        "reach" => Some(KeywordAbility::Reach),
        "first strike" | "firststrike" => Some(KeywordAbility::FirstStrike),
        "trample" => Some(KeywordAbility::Trample),
        "deathtouch" => Some(KeywordAbility::Deathtouch),
        "lifelink" => Some(KeywordAbility::Lifelink),
        "vigilance" => Some(KeywordAbility::Vigilance),
        "haste" => Some(KeywordAbility::Haste),
        "defender" => Some(KeywordAbility::Defender),
        "menace" => Some(KeywordAbility::Menace),
        _ => None,
    }
}

fn normalize_keyword_key(raw: &str) -> String {
    raw.trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn has_self_etb_tapped_clause(norm: &str) -> bool {
    for needle in ["enters tapped", "enters the battlefield tapped"] {
        for (idx, _) in norm.match_indices(needle) {
            let before = norm[..idx]
                .rsplit('.')
                .next()
                .unwrap_or(&norm[..idx])
                .trim();
            if !before.contains("other ")
                && !before.contains("opponents control")
                && !before.contains("opponent controls")
                && !before.contains("creatures enter")
                && !before.contains("lands enter")
                && !before.contains("permanents enter")
                && !before.contains("artifacts enter")
            {
                return true;
            }
        }
    }
    false
}

fn is_unconditional_etb_tapped(_is_land: bool, oracle_text: &str) -> bool {
    let norm = oracle_text.to_ascii_lowercase();
    has_self_etb_tapped_clause(&norm)
        && !norm.contains("unless")
        && !norm.contains("you may pay")
        && !norm.contains(" enters tapped if ")
        && !norm.contains(" enters the battlefield tapped if ")
}

fn is_basic_land_name(name: &str) -> bool {
    matches!(
        strip_card_tag(name).trim().to_ascii_lowercase().as_str(),
        "plains"
            | "island"
            | "swamp"
            | "mountain"
            | "forest"
            | "wastes"
            | "snow-covered plains"
            | "snow-covered island"
            | "snow-covered swamp"
            | "snow-covered mountain"
            | "snow-covered forest"
    )
}

fn eval_etb_tapped(
    spec: &ResolvedCardSpec,
    controller: PlayerId,
    state: &mut GameState,
    choice_queue: &mut BTreeMap<PlayerId, VecDeque<String>>,
    hydration: &BTreeMap<String, OracleHydration>,
) -> bool {
    if spec.enters_tapped {
        return true;
    }
    let norm = spec.oracle_text.to_ascii_lowercase();
    if !has_self_etb_tapped_clause(&norm) {
        return false;
    }
    let other_lands: Vec<_> = state
        .permanents
        .values()
        .filter(|p| {
            p.controller == controller
                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                    .is_some_and(|s| s.is_land())
        })
        .collect();
    if norm.contains("unless you control two or more other lands") {
        return other_lands.len() < 2;
    }
    if norm.contains("unless you control two or fewer other lands") {
        return other_lands.len() > 2;
    }
    if norm.contains("unless you control two or more basic lands") {
        let basic_count = other_lands
            .iter()
            .filter(|p| is_basic_land_name(p.card_def_id.as_str()))
            .count();
        return basic_count < 2;
    }
    for (phrase, sub) in [
        ("unless you control a plains", "PLAINS"),
        ("unless you control an island", "ISLAND"),
        ("unless you control a swamp", "SWAMP"),
        ("unless you control a mountain", "MOUNTAIN"),
        ("unless you control a forest", "FOREST"),
    ] {
        if norm.contains(phrase) {
            let has_match = other_lands.iter().any(|p| {
                lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                    .is_some_and(|s| s.subtypes.contains(sub))
            });
            return !has_match;
        }
    }
    if norm.contains("unless you pay 2 life")
        || (norm.contains("you may pay 2 life")
            && (norm.contains("enters tapped") || norm.contains("enters the battlefield tapped")))
    {
        let wants_pay = choice_queue
            .get(&controller)
            .and_then(VecDeque::front)
            .is_some_and(|s| {
                let l = s.to_ascii_lowercase();
                l == "true" || l == "yes"
            });
        if wants_pay {
            let _ = choice_queue
                .get_mut(&controller)
                .and_then(VecDeque::pop_front);
            if let Some(ps) = state.players.get_mut(&controller) {
                ps.life = ps.life.saturating_sub(2);
            }
            return false;
        }
        return true;
    }
    false
}

fn parse_scry_count(norm_oracle: &str) -> Option<usize> {
    let idx = norm_oracle.find("scry ")?;
    let rest = &norm_oracle[idx + 5..];
    let tok = rest.split([' ', ',', '.', ';']).next()?;
    parse_word_count(tok)
}

fn apply_soulbond_bonus(
    a: ObjectId,
    b: ObjectId,
    a_or: &str,
    b_or: &str,
    state: &mut GameState,
    obj_keywords: &mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &mut BTreeMap<ObjectId, BTreeSet<String>>,
) {
    let combined = [a_or, b_or];
    let gives_p1p1 = combined.iter().any(|o| {
        o.contains("each of those creatures gets +1/+1") || o.contains("both creatures get +1/+1")
    });
    if gives_p1p1 {
        for oid in [a, b] {
            if let Some(p) = state.permanents.get_mut(&oid) {
                p.power = p.power.saturating_add(1);
                p.toughness = p.toughness.saturating_add(1);
            }
        }
    }
    for (phrase, kw, key) in [
        ("have lifelink", KeywordAbility::Lifelink, "lifelink"),
        ("have reach", KeywordAbility::Reach, "reach"),
        ("have flying", KeywordAbility::Flying, "flying"),
        ("have haste", KeywordAbility::Haste, "haste"),
    ] {
        if combined.iter().any(|o| o.contains(phrase)) {
            for oid in [a, b] {
                let _ = obj_keywords.entry(oid).or_default().insert(kw);
                let _ = obj_keyword_names
                    .entry(oid)
                    .or_default()
                    .insert(key.to_owned());
            }
        }
    }
}

fn mana_production_from_blueprint(bp: &CardBlueprint) -> (u32, Vec<Color>) {
    let mut best_amount = 0u32;
    let mut colors = Vec::new();
    for ab in &bp.activated {
        if ab.tap_requirement != TapRequirement::Tap {
            continue;
        }
        match &ab.effect {
            EffectNode::AddMana { colors: cs } => {
                best_amount = best_amount.max(1);
                for &c in cs {
                    if !colors.contains(&c) {
                        colors.push(c);
                    }
                }
            }
            EffectNode::AddColorlessMana { amount } => {
                best_amount = best_amount.max(*amount);
            }
            _ => {}
        }
    }
    if best_amount == 0 && bp.type_line.is_land() {
        let lower_subs: Vec<String> = bp
            .type_line
            .subtypes
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect();
        for (sub, col) in [
            ("plains", Color::White),
            ("island", Color::Blue),
            ("swamp", Color::Black),
            ("mountain", Color::Red),
            ("forest", Color::Green),
        ] {
            if lower_subs.iter().any(|s| s == sub) {
                best_amount = 1;
                if !colors.contains(&col) {
                    colors.push(col);
                }
            }
        }
        if best_amount == 0 {
            let norm = bp.oracle_text.to_ascii_lowercase();
            if norm.contains("{t}: add") {
                best_amount = 1;
                for (tok, col) in [
                    ("{w}", Color::White),
                    ("{u}", Color::Blue),
                    ("{b}", Color::Black),
                    ("{r}", Color::Red),
                    ("{g}", Color::Green),
                ] {
                    if norm.contains(tok) && !colors.contains(&col) {
                        colors.push(col);
                    }
                }
            }
        }
    }
    (best_amount, colors)
}

fn spec_from_blueprint(bp: &CardBlueprint) -> ResolvedCardSpec {
    let card_types: BTreeSet<CardType> = bp.type_line.types.iter().copied().collect();
    let is_land = card_types.contains(&CardType::Land);
    let (power, toughness) = bp.power_toughness.unwrap_or((0, 0));

    let mut keywords = Vec::new();
    let mut keyword_names = BTreeSet::new();
    let mut ext_keywords = ExtendedCombatKeywords::NONE;
    for kw_str in &bp.keywords {
        let key = normalize_keyword_key(kw_str);
        if !key.is_empty() {
            let _ = keyword_names.insert(key.clone());
        }
        if let Some(kw) = keyword_from_name(kw_str)
            && !keywords.contains(&kw)
        {
            keywords.push(kw);
        }
        if key == "doublestrike" {
            ext_keywords = ext_keywords.union(ExtendedCombatKeywords::DOUBLE_STRIKE);
        } else if key == "indestructible" {
            ext_keywords = ext_keywords.union(ExtendedCombatKeywords::INDESTRUCTIBLE);
        }
    }

    let subtypes: BTreeSet<String> = bp
        .type_line
        .subtypes
        .iter()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    let (mana_produced, produced_colors) = mana_production_from_blueprint(bp);
    let enters_tapped = is_unconditional_etb_tapped(is_land, &bp.oracle_text);

    ResolvedCardSpec {
        card_types,
        power,
        toughness,
        oracle_text: bp.oracle_text.clone(),
        keywords,
        keyword_names,
        ext_keywords,
        subtypes,
        mana_value: bp.mana_cost.mana_value(),
        mana_produced,
        produced_colors,
        color_identity: bp.color_identity,
        enters_tapped,
        is_legendary: bp
            .type_line
            .supertypes
            .iter()
            .any(|s| format!("{s:?}") == "Legendary"),
        starting_loyalty: parse_starting_loyalty(&bp.oracle_text),
    }
}

fn spec_from_staple(s: &StapleCardSpec) -> ResolvedCardSpec {
    let mut keywords = s.keywords.to_vec();
    let mut keyword_names = BTreeSet::new();
    for &kw in s.keywords {
        let key = match kw {
            KeywordAbility::Flying => "flying",
            KeywordAbility::Reach => "reach",
            KeywordAbility::FirstStrike => "firststrike",
            KeywordAbility::Trample => "trample",
            KeywordAbility::Deathtouch => "deathtouch",
            KeywordAbility::Lifelink => "lifelink",
            KeywordAbility::Vigilance => "vigilance",
            KeywordAbility::Haste => "haste",
            KeywordAbility::Defender => "defender",
            KeywordAbility::Menace => "menace",
        };
        let _ = keyword_names.insert(key.to_owned());
    }
    let norm = s.name;
    let mut card_types = BTreeSet::new();
    if s.is_creature {
        let _ = card_types.insert(CardType::Creature);
    }
    if is_basic_or_mana_land(norm) {
        let _ = card_types.insert(CardType::Land);
    }
    if matches!(
        norm,
        "memnite"
            | "ornithopter"
            | "sol ring"
            | "arcane signet"
            | "anvilwrought raptor"
            | "darksteel myr"
    ) {
        let _ = card_types.insert(CardType::Artifact);
    }
    if matches!(
        norm,
        "lightning bolt"
            | "shock"
            | "giant growth"
            | "healing salve"
            | "murder"
            | "doom blade"
            | "ancestral recall"
            | "swords to plowshares"
            | "path to exile"
            | "unsummon"
            | "dark ritual"
    ) {
        let _ = card_types.insert(CardType::Instant);
    }
    if matches!(
        norm,
        "flame slash" | "wrath of god" | "day of judgment" | "damnation" | "divination"
    ) || (s.is_instant_or_sorcery && !card_types.contains(&CardType::Instant))
    {
        let _ = card_types.insert(CardType::Sorcery);
    }
    let mut produced_colors = Vec::new();
    match norm {
        "plains" => produced_colors.push(Color::White),
        "island" => produced_colors.push(Color::Blue),
        "swamp" => produced_colors.push(Color::Black),
        "mountain" => produced_colors.push(Color::Red),
        "forest" => produced_colors.push(Color::Green),
        _ => {}
    }
    let subtypes = staple_subtypes_for(norm)
        .iter()
        .map(|&st| st.to_owned())
        .collect();
    let mut ext_keywords = if norm == "darksteel myr" {
        let _ = keyword_names.insert("indestructible".to_owned());
        ExtendedCombatKeywords::INDESTRUCTIBLE
    } else {
        ExtendedCombatKeywords::NONE
    };
    merge_leading_oracle_keywords(
        s.oracle_text,
        &mut keywords,
        &mut keyword_names,
        &mut ext_keywords,
    );
    let mut color_identity = ColorIdentity::EMPTY;
    for &c in &produced_colors {
        color_identity = color_identity.union(ColorIdentity::from_color(c));
    }
    ResolvedCardSpec {
        card_types,
        power: s.power,
        toughness: s.toughness,
        oracle_text: s.oracle_text.to_owned(),
        keywords,
        keyword_names,
        ext_keywords,
        subtypes,
        mana_value: staple_mana_value(norm).unwrap_or(0),
        mana_produced: staple_mana_produced(norm),
        produced_colors,
        color_identity,
        enters_tapped: false,
        is_legendary: false,
        starting_loyalty: parse_starting_loyalty(s.oracle_text),
    }
}

fn merge_leading_oracle_keywords(
    oracle_text: &str,
    keywords: &mut Vec<KeywordAbility>,
    keyword_names: &mut BTreeSet<String>,
    ext_keywords: &mut ExtendedCombatKeywords,
) {
    for raw_tok in oracle_text.split(['.', ',', '\n']) {
        let trimmed = raw_tok.trim();
        if trimmed.is_empty() {
            continue;
        }
        let tok = trimmed
            .split('(')
            .next()
            .unwrap_or(trimmed)
            .trim()
            .to_ascii_lowercase();
        if tok.is_empty() {
            continue;
        }
        let (kw_opt, key_opt, ext_opt) = match tok.as_str() {
            "flying" => (Some(KeywordAbility::Flying), Some("flying"), None),
            "reach" => (Some(KeywordAbility::Reach), Some("reach"), None),
            "first strike" => (Some(KeywordAbility::FirstStrike), Some("firststrike"), None),
            "double strike" => (
                None,
                Some("doublestrike"),
                Some(ExtendedCombatKeywords::DOUBLE_STRIKE),
            ),
            "trample" => (Some(KeywordAbility::Trample), Some("trample"), None),
            "deathtouch" => (Some(KeywordAbility::Deathtouch), Some("deathtouch"), None),
            "lifelink" => (Some(KeywordAbility::Lifelink), Some("lifelink"), None),
            "vigilance" => (Some(KeywordAbility::Vigilance), Some("vigilance"), None),
            "haste" => (Some(KeywordAbility::Haste), Some("haste"), None),
            "defender" => (Some(KeywordAbility::Defender), Some("defender"), None),
            "menace" => (Some(KeywordAbility::Menace), Some("menace"), None),
            "indestructible" => (
                None,
                Some("indestructible"),
                Some(ExtendedCombatKeywords::INDESTRUCTIBLE),
            ),
            "hexproof" => (None, Some("hexproof"), None),
            "shroud" => (None, Some("shroud"), None),
            "flash" => (None, Some("flash"), None),
            _ => break,
        };
        if let Some(kw) = kw_opt
            && !keywords.contains(&kw)
        {
            keywords.push(kw);
        }
        if let Some(key) = key_opt {
            let _ = keyword_names.insert(key.to_owned());
        }
        if let Some(ext) = ext_opt {
            *ext_keywords = ext_keywords.union(ext);
        }
    }
    let _ = crate::synth_ir_bridge::merge_synthesized_keywords(
        oracle_text,
        keywords,
        keyword_names,
        ext_keywords,
    );
}

fn spec_from_hydrated(h: &HydratedCardSpec) -> ResolvedCardSpec {
    let card_types: BTreeSet<CardType> = h.types.iter().copied().collect();
    let subtypes: BTreeSet<String> = h.subtypes.iter().map(|&s| s.to_owned()).collect();
    let mut keywords = h.keywords.to_vec();
    let mut keyword_names = BTreeSet::new();
    let mut ext_keywords = ExtendedCombatKeywords::NONE;
    for &kw in h.keywords {
        let key = match kw {
            KeywordAbility::Flying => "flying",
            KeywordAbility::Reach => "reach",
            KeywordAbility::FirstStrike => "firststrike",
            KeywordAbility::Trample => "trample",
            KeywordAbility::Deathtouch => "deathtouch",
            KeywordAbility::Lifelink => "lifelink",
            KeywordAbility::Vigilance => "vigilance",
            KeywordAbility::Haste => "haste",
            KeywordAbility::Defender => "defender",
            KeywordAbility::Menace => "menace",
        };
        let _ = keyword_names.insert(key.to_owned());
    }
    for &ek in h.extra_keywords {
        let key = normalize_keyword_key(ek);
        if key == "doublestrike" {
            ext_keywords = ext_keywords.union(ExtendedCombatKeywords::DOUBLE_STRIKE);
        } else if key == "indestructible" {
            ext_keywords = ext_keywords.union(ExtendedCombatKeywords::INDESTRUCTIBLE);
        }
        if !key.is_empty() {
            let _ = keyword_names.insert(key);
        }
    }
    merge_leading_oracle_keywords(
        h.oracle_text,
        &mut keywords,
        &mut keyword_names,
        &mut ext_keywords,
    );
    let mut color_identity = ColorIdentity::EMPTY;
    for &c in h.colors {
        color_identity = color_identity.union(ColorIdentity::from_color(c));
    }
    let is_land = card_types.contains(&CardType::Land);
    ResolvedCardSpec {
        card_types,
        power: h.power,
        toughness: h.toughness,
        oracle_text: h.oracle_text.to_owned(),
        keywords,
        keyword_names,
        ext_keywords,
        subtypes,
        mana_value: h.mana_value,
        mana_produced: h.mana_produced,
        produced_colors: h.colors.to_vec(),
        color_identity,
        enters_tapped: is_unconditional_etb_tapped(is_land, h.oracle_text),
        is_legendary: false,
        starting_loyalty: parse_starting_loyalty(h.oracle_text),
    }
}

fn is_placeholder_catalog_entry(existing: &ResolvedCardSpec) -> bool {
    if !(existing.oracle_text.is_empty()
        && existing.keywords.is_empty()
        && existing.keyword_names.is_empty()
        && existing.subtypes.is_empty()
        && existing.card_types.len() == 1)
    {
        return false;
    }
    let only_color = |target: Color| {
        existing.color_identity.contains(target)
            && [
                Color::White,
                Color::Blue,
                Color::Black,
                Color::Red,
                Color::Green,
            ]
            .into_iter()
            .filter(|&c| c != target)
            .all(|c| !existing.color_identity.contains(c))
    };
    let is_colorless = existing.color_identity == ColorIdentity::EMPTY;
    (existing.mana_value == 2
        && existing.power == 2
        && existing.toughness == 2
        && existing.card_types.contains(&CardType::Creature)
        && only_color(Color::Green))
        || (existing.mana_value == 2
            && existing.card_types.contains(&CardType::Artifact)
            && is_colorless)
        || (existing.mana_value == 2
            && existing.card_types.contains(&CardType::Instant)
            && only_color(Color::Blue))
        || (existing.mana_value == 3
            && existing.card_types.contains(&CardType::Enchantment)
            && only_color(Color::White))
        || (existing.mana_value == 3
            && existing.card_types.contains(&CardType::Sorcery)
            && only_color(Color::Black))
        || (existing.mana_value == 0
            && existing.card_types.contains(&CardType::Land)
            && is_colorless)
}

fn merge_resolved_backfill(existing: &mut ResolvedCardSpec, fallback: ResolvedCardSpec) {
    if is_placeholder_catalog_entry(existing) {
        *existing = fallback;
        return;
    }
    if existing.oracle_text.is_empty() && !fallback.oracle_text.is_empty() {
        existing.oracle_text = fallback.oracle_text;
    }
    for kw in fallback.keywords {
        if !existing.keywords.contains(&kw) {
            existing.keywords.push(kw);
        }
    }
    existing.keyword_names.extend(fallback.keyword_names);
    existing.ext_keywords = existing.ext_keywords.union(fallback.ext_keywords);
    existing.subtypes.extend(fallback.subtypes);
    existing.card_types.extend(fallback.card_types);
    if existing.power == 0
        && existing.toughness == 0
        && (fallback.power != 0 || fallback.toughness != 0)
    {
        existing.power = fallback.power;
        existing.toughness = fallback.toughness;
    }
    if existing.mana_produced == 0 && fallback.mana_produced > 0 {
        existing.mana_produced = fallback.mana_produced;
    }
    for c in fallback.produced_colors {
        if !existing.produced_colors.contains(&c) {
            existing.produced_colors.push(c);
        }
    }
    if existing.color_identity == ColorIdentity::EMPTY
        && fallback.color_identity != ColorIdentity::EMPTY
    {
        existing.color_identity = fallback.color_identity;
    }
    if existing.mana_value == 0 && fallback.mana_value > 0 {
        existing.mana_value = fallback.mana_value;
    }
    if existing.starting_loyalty == 0 && fallback.starting_loyalty > 0 {
        existing.starting_loyalty = fallback.starting_loyalty;
    }
}

fn parse_ping_damage(norm_ab: &str) -> Option<u32> {
    for (idx, _) in norm_ab.match_indices("deals ") {
        let rest = &norm_ab[idx + 6..];
        let seg = rest.split(['.', '\n']).next().unwrap_or(rest);
        let Some(num_str) = seg.split_whitespace().next() else {
            continue;
        };
        if let Some(amt) = parse_word_count(num_str).and_then(|v| u32::try_from(v).ok())
            && amt > 0
            && seg.contains("damage")
        {
            return Some(amt);
        }
    }
    None
}

struct TokenSpec {
    count: usize,
    power: i32,
    toughness: i32,
    name: &'static str,
    is_creature: bool,
    tapped: bool,
    keywords: Vec<KeywordAbility>,
    keyword_names: Vec<&'static str>,
    ext_keywords: ExtendedCombatKeywords,
}

fn parse_single_token_clause(clause: &str) -> Option<TokenSpec> {
    let mut parts = clause.split_whitespace();
    let count_tok = parts.next()?;
    let count = parse_word_count(count_tok)?.min(16);
    let mut tapped = false;
    let mut next_tok = parts.next()?;
    if next_tok == "tapped" {
        tapped = true;
        next_tok = parts.next()?;
    }
    let rest_raw = parts.collect::<Vec<_>>().join(" ");
    let full = format!("{next_tok} {rest_raw}");
    let full = full.trim();
    // Split off trailing keyword grant clause (`with flying and vigilance`).
    let (body_part, with_part) = full.split_once(" with ").unwrap_or((full, ""));
    let body_lo = body_part.trim_end_matches([',', ';', '.']);
    let body_words: Vec<&str> = body_lo
        .split_whitespace()
        .map(|w| {
            w.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '/' && c != '+' && c != '-')
        })
        .collect();
    if body_words.contains(&"tapped") {
        tapped = true;
    }
    if with_part.contains("tapped") {
        tapped = true;
    }
    // Predefined non-creature artifact tokens (CR 111.10a-f).
    let (power, toughness, name, is_creature) = if let Some((p_s, t_s)) = next_tok.split_once('/') {
        let p = p_s.parse::<i32>().ok()?;
        let t = t_s.parse::<i32>().ok()?;
        let tok_name = if body_words.contains(&"eldrazi") && body_words.contains(&"spawn") {
            "Eldrazi Spawn Token"
        } else if body_words.contains(&"eldrazi") {
            "Eldrazi Scion Token"
        } else if body_words.contains(&"angel") {
            "Angel Token"
        } else if body_words.contains(&"spirit") {
            "Spirit Token"
        } else if body_words.contains(&"goblin") {
            "Goblin Token"
        } else if body_words.contains(&"soldier") {
            "Soldier Token"
        } else if body_words.contains(&"zombie") {
            "Zombie Token"
        } else if body_words.contains(&"wurm") {
            "Wurm Token"
        } else if body_words.contains(&"bird") {
            "Bird Token"
        } else if body_words.contains(&"squirrel") {
            "Squirrel Token"
        } else if body_words.contains(&"thopter") {
            "Thopter Token"
        } else if body_words.contains(&"servo") {
            "Servo Token"
        } else if body_words.contains(&"golem") {
            "Golem Token"
        } else if body_words.contains(&"saproling") {
            "Saproling Token"
        } else if body_words.contains(&"beast") {
            "Beast Token"
        } else if body_words.contains(&"elephant") {
            "Elephant Token"
        } else if body_words.contains(&"human") {
            "Human Token"
        } else if body_words.contains(&"knight") {
            "Knight Token"
        } else if body_words.contains(&"wolf") {
            "Wolf Token"
        } else if body_words.contains(&"cat") {
            "Cat Token"
        } else if body_words.contains(&"elf") {
            "Elf Token"
        } else if body_words.contains(&"vampire") {
            "Vampire Token"
        } else if body_words.contains(&"merfolk") {
            "Merfolk Token"
        } else if body_words.contains(&"faerie") {
            "Faerie Token"
        } else if body_words.contains(&"dragon") {
            "Dragon Token"
        } else if body_words.contains(&"insect") {
            "Insect Token"
        } else if body_words.contains(&"rat") {
            "Rat Token"
        } else if body_words.contains(&"skeleton") {
            "Skeleton Token"
        } else if body_words.contains(&"construct") {
            "Construct Token"
        } else if body_words.contains(&"myr") {
            "Myr Token"
        } else if body_words.contains(&"elemental") {
            "Elemental Token"
        } else if body_words.contains(&"plant") {
            "Plant Token"
        } else if body_words.contains(&"snake") {
            "Snake Token"
        } else if body_words.contains(&"spider") {
            "Spider Token"
        } else if body_words.contains(&"token") || body_words.contains(&"tokens") {
            "Creature Token"
        } else {
            return None;
        };
        (p, t, tok_name, true)
    } else if body_words.contains(&"token") || body_words.contains(&"tokens") {
        let tok_name = if body_words.contains(&"treasure") {
            "Treasure Token"
        } else if body_words.contains(&"clue") {
            "Clue Token"
        } else if body_words.contains(&"food") {
            "Food Token"
        } else if body_words.contains(&"blood") {
            "Blood Token"
        } else if body_words.contains(&"map") {
            "Map Token"
        } else if body_words.contains(&"powerstone") {
            "Powerstone Token"
        } else {
            return None;
        };
        (0, 0, tok_name, false)
    } else {
        return None;
    };
    let mut keywords = Vec::new();
    let mut keyword_names = Vec::new();
    let mut ext_keywords = ExtendedCombatKeywords::NONE;
    let kw_src = with_part;
    for (needle, kw_opt, key_opt, ext_opt) in [
        ("flying", Some(KeywordAbility::Flying), Some("flying"), None),
        ("reach", Some(KeywordAbility::Reach), Some("reach"), None),
        (
            "first strike",
            Some(KeywordAbility::FirstStrike),
            Some("firststrike"),
            None,
        ),
        (
            "double strike",
            None,
            Some("doublestrike"),
            Some(ExtendedCombatKeywords::DOUBLE_STRIKE),
        ),
        (
            "trample",
            Some(KeywordAbility::Trample),
            Some("trample"),
            None,
        ),
        (
            "deathtouch",
            Some(KeywordAbility::Deathtouch),
            Some("deathtouch"),
            None,
        ),
        (
            "lifelink",
            Some(KeywordAbility::Lifelink),
            Some("lifelink"),
            None,
        ),
        (
            "vigilance",
            Some(KeywordAbility::Vigilance),
            Some("vigilance"),
            None,
        ),
        ("haste", Some(KeywordAbility::Haste), Some("haste"), None),
        (
            "defender",
            Some(KeywordAbility::Defender),
            Some("defender"),
            None,
        ),
        ("menace", Some(KeywordAbility::Menace), Some("menace"), None),
        ("hexproof", None, Some("hexproof"), None),
        (
            "indestructible",
            None,
            Some("indestructible"),
            Some(ExtendedCombatKeywords::INDESTRUCTIBLE),
        ),
    ] {
        if kw_src.contains(needle) {
            if let Some(kw) = kw_opt
                && !keywords.contains(&kw)
            {
                keywords.push(kw);
            }
            if let Some(k) = key_opt
                && !keyword_names.contains(&k)
            {
                keyword_names.push(k);
            }
            if let Some(ext) = ext_opt {
                ext_keywords = ext_keywords.union(ext);
            }
        }
    }
    Some(TokenSpec {
        count,
        power,
        toughness,
        name,
        is_creature,
        tapped,
        keywords,
        keyword_names,
        ext_keywords,
    })
}

fn split_token_clauses(sentence: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let marker = " and ";
    for (idx, _) in sentence.match_indices(marker) {
        let rhs = &sentence[idx + marker.len()..];
        let first_word = rhs.split_whitespace().next().unwrap_or("");
        if parse_word_count(first_word).is_some() {
            parts.push(sentence[start..idx].trim());
            start = idx + marker.len();
        }
    }
    parts.push(sentence[start..].trim());
    parts
}

fn parse_token_creations(norm_oracle: &str) -> Vec<TokenSpec> {
    let mut out = Vec::new();
    for (idx, _) in norm_oracle.match_indices("create ") {
        // Ignore activated ability clauses (`{cost}: ... create ...`) when called on full card text
        // unless the caller passed the ability text itself (handled via `parse_activated_token_creations`).
        let before = norm_oracle[..idx]
            .rsplit('.')
            .next()
            .unwrap_or(&norm_oracle[..idx]);
        if before.contains(':') {
            continue;
        }
        let rest = &norm_oracle[idx + 7..];
        let sentence = rest.split('.').next().unwrap_or(rest);
        // Split multi-token sentences only when " and " introduces a new count + token clause,
        // preserving keyword lists like "with vigilance and lifelink".
        for sub in split_token_clauses(sentence) {
            if let Some(spec) = parse_single_token_clause(sub) {
                out.push(spec);
            }
        }
    }
    if norm_oracle.contains("investigate") && !out.iter().any(|t| t.name == "Clue Token") {
        out.push(TokenSpec {
            count: 1,
            power: 0,
            toughness: 0,
            name: "Clue Token",
            is_creature: false,
            tapped: false,
            keywords: Vec::new(),
            keyword_names: Vec::new(),
            ext_keywords: ExtendedCombatKeywords::NONE,
        });
    }
    out
}

fn parse_activated_token_creations(norm_ab: &str) -> Vec<TokenSpec> {
    let rhs = norm_ab.split_once(':').map_or(norm_ab, |(_, tail)| tail);
    parse_token_creations(rhs)
}

struct TokenSpawnCtx<'a> {
    next_oid: &'a mut u64,
    state: &'a mut GameState,
    obj_names: &'a mut BTreeMap<ObjectId, String>,
    obj_owners: &'a mut BTreeMap<ObjectId, PlayerId>,
    obj_is_token: &'a mut BTreeSet<ObjectId>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
}

fn spawn_tokens(specs: &[TokenSpec], controller: PlayerId, ctx: &mut TokenSpawnCtx<'_>) {
    for spec in specs {
        for _ in 0..spec.count {
            let tid = ObjectId(*ctx.next_oid);
            *ctx.next_oid = ctx.next_oid.saturating_add(1);
            let _ = ctx.obj_names.insert(tid, spec.name.to_owned());
            let _ = ctx.obj_owners.insert(tid, controller);
            let _ = ctx.obj_is_token.insert(tid);
            if !spec.keywords.is_empty() {
                let _ = ctx
                    .obj_keywords
                    .insert(tid, spec.keywords.iter().copied().collect());
            }
            if !spec.keyword_names.is_empty() {
                let _ = ctx.obj_keyword_names.insert(
                    tid,
                    spec.keyword_names.iter().map(|&k| k.to_owned()).collect(),
                );
            }
            if spec.ext_keywords != ExtendedCombatKeywords::NONE {
                let _ = ctx.obj_ext_keywords.insert(tid, spec.ext_keywords);
            }
            ensure_zone(ctx.state, ZoneKind::Battlefield, Some(controller)).push_top(tid);
            let _ = ctx.state.permanents.insert(
                tid,
                PermanentState {
                    object_id: tid,
                    card_def_id: CardDefId::new(spec.name),
                    controller,
                    owner: controller,
                    tapped_state: if spec.tapped {
                        TapState::Tapped
                    } else {
                        TapState::Untapped
                    },
                    counters: BTreeMap::new(),
                    power: spec.power,
                    toughness: spec.toughness,
                    marked_damage: 0,
                    is_creature: spec.is_creature,
                },
            );
        }
    }
}

fn parse_word_count(tok: &str) -> Option<usize> {
    match tok {
        "a" | "an" | "one" => Some(1),
        "two" => Some(2),
        "three" => Some(3),
        "four" => Some(4),
        "five" => Some(5),
        "six" => Some(6),
        "seven" => Some(7),
        "eight" => Some(8),
        "ten" => Some(10),
        n => n.parse::<usize>().ok().map(|v| v.min(32)),
    }
}

fn parse_gain_life(norm_oracle: &str) -> Option<i32> {
    for (idx, _) in norm_oracle.match_indices("gain ") {
        let rest = &norm_oracle[idx + 5..];
        let seg = rest.split(['.', '\n']).next().unwrap_or(rest);
        let Some(num) = seg.split_whitespace().next() else {
            continue;
        };
        if let Some(amt) = parse_word_count(num).and_then(|v| i32::try_from(v).ok())
            && amt > 0
            && seg.contains("life")
        {
            return Some(amt);
        }
    }
    None
}

fn parse_lose_life(norm_oracle: &str) -> Option<i32> {
    for marker in ["loses ", "lose "] {
        for (idx, _) in norm_oracle.match_indices(marker) {
            let rest = &norm_oracle[idx + marker.len()..];
            let seg = rest.split(['.', '\n']).next().unwrap_or(rest);
            let Some(num) = seg.split_whitespace().next() else {
                continue;
            };
            if let Some(amt) = parse_word_count(num).and_then(|v| i32::try_from(v).ok())
                && amt > 0
                && seg.contains("life")
            {
                return Some(amt);
            }
        }
    }
    None
}

fn parse_draw_count(norm_oracle: &str) -> Option<usize> {
    for (idx, _) in norm_oracle.match_indices("draw ") {
        let rest = &norm_oracle[idx + 5..];
        let seg = rest.split(['.', '\n']).next().unwrap_or(rest);
        let Some(tok) = seg.split_whitespace().next() else {
            continue;
        };
        if let Some(n) = parse_word_count(tok)
            && seg.contains("card")
        {
            return Some(n);
        }
    }
    None
}

fn parse_mill_count(norm_oracle: &str) -> Option<usize> {
    for marker in ["mills ", "mill "] {
        for (idx, _) in norm_oracle.match_indices(marker) {
            let rest = &norm_oracle[idx + marker.len()..];
            let seg = rest.split(['.', '\n']).next().unwrap_or(rest);
            let Some(tok) = seg.split_whitespace().next() else {
                continue;
            };
            if let Some(n) = parse_word_count(tok)
                && seg.contains("card")
            {
                return Some(n);
            }
        }
    }
    None
}

/// Enforces CR 704.5m: any Aura attached to a permanent that left the battlefield
/// is put into its owner's graveyard.
fn cleanup_detached_auras(state: &mut GameState, aura_hosts: &mut BTreeMap<ObjectId, ObjectId>) {
    let detached: Vec<ObjectId> = aura_hosts
        .iter()
        .filter(|(aura_id, host_id)| {
            state.permanents.contains_key(aura_id) && !state.permanents.contains_key(host_id)
        })
        .map(|(aura_id, _)| *aura_id)
        .collect();
    for aid in detached {
        let _ = aura_hosts.remove(&aid);
        move_perm_to_zone(state, aid, ZoneKind::Graveyard, None);
    }
    aura_hosts.retain(|aura_id, _| state.permanents.contains_key(aura_id));
}

#[allow(clippy::too_many_arguments)]
struct AiMainCtx<'a> {
    hydration: &'a BTreeMap<String, OracleHydration>,
    lands_played_turn: &'a mut BTreeSet<(PlayerId, u32)>,
    mana_pool: &'a BTreeMap<PlayerId, u32>,
    obj_names: &'a BTreeMap<ObjectId, String>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
    obj_named_counters: &'a mut BTreeMap<ObjectId, BTreeMap<String, u32>>,
    state: &'a mut GameState,
}

fn run_ai_main_phase(pid: PlayerId, turn: u32, ctx: &mut AiMainCtx<'_>) {
    let hydration = ctx.hydration;
    let lands_played_turn = &mut *ctx.lands_played_turn;
    let mana_pool = ctx.mana_pool;
    let obj_names = ctx.obj_names;
    let obj_keywords = &mut *ctx.obj_keywords;
    let obj_keyword_names = &mut *ctx.obj_keyword_names;
    let obj_ext_keywords = &mut *ctx.obj_ext_keywords;
    let obj_named_counters = &mut *ctx.obj_named_counters;
    let state = &mut *ctx.state;
    if !lands_played_turn.contains(&(pid, turn)) {
        let hand_id = zone_key(ZoneKind::Hand, Some(pid));
        let found_land = state.zones.get(&hand_id).and_then(|z| {
            z.objects().iter().copied().find(|oid| {
                obj_names.get(oid).is_some_and(|nm| {
                    is_basic_or_mana_land(nm)
                        || lookup_card_hydrated(nm, hydration).is_some_and(|s| s.is_land())
                })
            })
        });
        if let Some(lid) = found_land {
            let cname = obj_names.get(&lid).cloned().unwrap_or_default();
            if let Some(h) = state.zones.get_mut(&hand_id) {
                let _ = h.remove(lid);
            }
            let _ = lands_played_turn.insert((pid, turn));
            let spec = lookup_card_hydrated(&cname, hydration);
            ensure_zone(state, ZoneKind::Battlefield, Some(pid)).push_top(lid);
            let _ = state.permanents.insert(
                lid,
                PermanentState {
                    object_id: lid,
                    card_def_id: CardDefId::new(cname),
                    controller: pid,
                    owner: pid,
                    tapped_state: if spec.as_deref().is_some_and(|s| s.enters_tapped) {
                        TapState::Tapped
                    } else {
                        TapState::Untapped
                    },
                    counters: BTreeMap::new(),
                    power: 0,
                    toughness: 0,
                    marked_damage: 0,
                    is_creature: false,
                },
            );
        }
    }
    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
    let mut casts = 0usize;
    while casts < 8 {
        let avail_mana: u32 = mana_pool.get(&pid).copied().unwrap_or(0).saturating_add(
            state
                .permanents
                .values()
                .filter(|p| p.controller == pid && p.tapped_state == TapState::Untapped)
                .map(|p| hydrated_mana_produced(p.card_def_id.as_str(), hydration))
                .sum(),
        );
        let found_creature = state.zones.get(&hand_id).and_then(|z| {
            z.objects()
                .iter()
                .copied()
                .filter_map(|oid| {
                    let nm = obj_names.get(&oid)?;
                    let s = lookup_card_hydrated(nm, hydration)?;
                    if !s.is_creature() {
                        return None;
                    }
                    let red = static_spell_cost_reduction(pid, &s, state, hydration);
                    let eff_mv = s.mana_value.saturating_sub(red);
                    (eff_mv <= avail_mana).then_some((eff_mv, oid))
                })
                .max_by_key(|(mv, oid)| (*mv, std::cmp::Reverse(oid.0)))
                .map(|(eff_mv, oid)| (oid, eff_mv))
        });
        let Some((cid, eff_mv)) = found_creature else {
            break;
        };
        let cname = obj_names.get(&cid).cloned().unwrap_or_default();
        let Some(spec) = lookup_card_hydrated(&cname, hydration) else {
            break;
        };
        let mut paid = 0u32;
        let mut tap_ids: Vec<(u8, ObjectId)> = state
            .permanents
            .values()
            .filter(|p| {
                p.controller == pid
                    && p.tapped_state == TapState::Untapped
                    && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
            })
            .map(|p| {
                let matches_color = [
                    Color::White,
                    Color::Blue,
                    Color::Black,
                    Color::Red,
                    Color::Green,
                ]
                .into_iter()
                .any(|c| {
                    spec.color_identity.contains(c) && source_can_produce_color(p, c, hydration)
                });
                (u8::from(!matches_color), p.object_id)
            })
            .collect();
        tap_ids.sort_by_key(|(rank, oid)| (*rank, oid.0));
        for (_, tid) in tap_ids {
            if paid >= eff_mv {
                break;
            }
            let prod = state.permanents.get(&tid).map_or(0, |p| {
                hydrated_mana_produced(p.card_def_id.as_str(), hydration)
            });
            if let Some(p) = state.permanents.get_mut(&tid) {
                paid = paid.saturating_add(prod);
                p.tapped_state = TapState::Tapped;
            }
        }
        if let Some(h) = state.zones.get_mut(&hand_id) {
            let _ = h.remove(cid);
        }
        ensure_zone(state, ZoneKind::Battlefield, Some(pid)).push_top(cid);
        let _ = obj_keywords.insert(cid, spec.keywords.iter().copied().collect());
        let _ = obj_keyword_names.insert(cid, spec.keyword_names.clone());
        let _ = obj_ext_keywords.insert(cid, spec.ext_keywords);
        let _ = state.permanents.insert(
            cid,
            PermanentState {
                object_id: cid,
                card_def_id: CardDefId::new(cname),
                controller: pid,
                owner: pid,
                tapped_state: TapState::Untapped,
                counters: BTreeMap::new(),
                power: spec.power,
                toughness: spec.toughness,
                marked_damage: 0,
                is_creature: true,
            },
        );
        // CR 122.6 / CR 701.10: Apply unconditional ETB counters and counter
        // doublers for AI-cast creatures.
        let norm_or = spec.oracle_text.to_ascii_lowercase();
        apply_enters_with_counters(
            cid,
            &norm_or,
            false,
            state,
            obj_named_counters,
            obj_keywords,
            obj_keyword_names,
        );
        exec_double_counters(&norm_or, pid, None, state, obj_named_counters);
        casts += 1;
    }
}

fn is_token_card_name(name: &str) -> bool {
    let norm = strip_card_tag(name).trim().to_ascii_lowercase();
    norm.ends_with(" token")
        || matches!(
            norm.as_str(),
            "treasure" | "food" | "clue" | "blood" | "map" | "powerstone"
        )
}

/// Deterministic AI combat declaration (Wave G160.1).
///
/// Chooses attackers for `attacker_pid` against `defender_pid` using a clean
/// MTG combat evaluation heuristic: forced attackers always attack; otherwise
/// attack with untapped non-Defender creatures when unblocked, evasive, lethal
/// even after optimal single blocking, or strictly beating every single blocker.
fn run_ai_combat_attackers(
    attacker_pid: PlayerId,
    defender_pid: PlayerId,
    turn: u32,
    hydration: &BTreeMap<String, OracleHydration>,
    obj_keywords: &BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_ext_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
    state: &GameState,
) -> Vec<(u32, PlayerId, String, PlayerId)> {
    let mut candidates: Vec<(ObjectId, String, i32, i32, bool, bool)> = Vec::new();
    for p in state.permanents.values() {
        if p.controller != attacker_pid || !p.is_creature || p.tapped_state != TapState::Untapped {
            continue;
        }
        let kws = obj_keywords.get(&p.object_id);
        if kws.is_some_and(|s| s.contains(&KeywordAbility::Defender)) {
            continue;
        }
        let cname = p.card_def_id.as_str().to_owned();
        let forced = lookup_card_hydrated(&cname, hydration).is_some_and(|sp| {
            let lo = sp.oracle_text.to_ascii_lowercase();
            lo.contains("attacks each combat if able") || lo.contains("attacks each turn if able")
        });
        let flying = kws.is_some_and(|s| s.contains(&KeywordAbility::Flying));
        candidates.push((
            p.object_id,
            cname,
            p.effective_power(),
            p.effective_toughness(),
            flying,
            forced,
        ));
    }
    candidates.sort_by_key(|c| c.0.0);

    let blockers: Vec<(ObjectId, i32, i32, bool)> = state
        .permanents
        .values()
        .filter(|p| {
            p.controller == defender_pid && p.is_creature && p.tapped_state == TapState::Untapped
        })
        .map(|p| {
            let kws = obj_keywords.get(&p.object_id);
            let can_block_air = kws.is_some_and(|s| {
                s.contains(&KeywordAbility::Flying) || s.contains(&KeywordAbility::Reach)
            });
            (
                p.object_id,
                p.effective_power(),
                p.effective_toughness(),
                can_block_air,
            )
        })
        .collect();

    let def_life = state.players.get(&defender_pid).map_or(20, |p| p.life);
    let mut powers_desc: Vec<i32> = candidates
        .iter()
        .filter(|c| c.2 > 0)
        .map(|c| {
            let ds = obj_ext_keywords
                .get(&c.0)
                .is_some_and(|e| e.contains(ExtendedCombatKeywords::DOUBLE_STRIKE));
            if ds { c.2.saturating_mul(2) } else { c.2 }
        })
        .collect();
    powers_desc.sort_unstable_by(|a, b| b.cmp(a));
    let unblocked_after_single_blocks: i32 = powers_desc.iter().skip(blockers.len()).copied().sum();
    let lethal_alpha = unblocked_after_single_blocks >= def_life && def_life > 0;

    let mut chosen = Vec::new();
    let forced_first_name = candidates.first().map(|c| c.1.clone());
    for (oid, cname, pow, tough, flying, forced) in candidates {
        if forced {
            chosen.push((turn, attacker_pid, cname, defender_pid));
            continue;
        }
        if pow <= 0 {
            continue;
        }
        if lethal_alpha {
            chosen.push((turn, attacker_pid, cname, defender_pid));
            continue;
        }
        let a_kws = obj_keywords.get(&oid);
        let a_ext = obj_ext_keywords
            .get(&oid)
            .copied()
            .unwrap_or(ExtendedCombatKeywords::NONE);
        let a_ind = a_ext.contains(ExtendedCombatKeywords::INDESTRUCTIBLE);
        let a_ds = a_ext.contains(ExtendedCombatKeywords::DOUBLE_STRIKE);
        let a_fs = a_kws.is_some_and(|s| s.contains(&KeywordAbility::FirstStrike)) || a_ds;
        let a_dt = a_kws.is_some_and(|s| s.contains(&KeywordAbility::Deathtouch));
        let a_menace = a_kws.is_some_and(|s| s.contains(&KeywordAbility::Menace));
        let legal_blockers: Vec<(ObjectId, i32, i32)> = blockers
            .iter()
            .filter(|(_, _, _, air)| !flying || *air)
            .map(|(bid, bp, bt, _)| (*bid, *bp, *bt))
            .collect();
        if legal_blockers.is_empty() || (a_menace && legal_blockers.len() < 2) || a_ind || a_dt {
            chosen.push((turn, attacker_pid, cname, defender_pid));
            continue;
        }
        // Safe or favorable if no single legal blocker kills this creature for free.
        let loses_badly = legal_blockers.iter().any(|&(bid, bp, bt)| {
            let b_kws = obj_keywords.get(&bid);
            let b_ext = obj_ext_keywords
                .get(&bid)
                .copied()
                .unwrap_or(ExtendedCombatKeywords::NONE);
            let b_dt = b_kws.is_some_and(|s| s.contains(&KeywordAbility::Deathtouch));
            let b_fs = b_kws.is_some_and(|s| s.contains(&KeywordAbility::FirstStrike))
                || b_ext.contains(ExtendedCombatKeywords::DOUBLE_STRIKE);
            let b_ind = b_ext.contains(ExtendedCombatKeywords::INDESTRUCTIBLE);
            let b_kills = bp >= tough || (b_dt && bp > 0);
            let a_kills = !b_ind && (if a_ds { pow.saturating_mul(2) } else { pow } >= bt);
            let a_first_kill = a_fs && !b_fs && !b_ind && pow >= bt;
            b_kills && (!a_kills || (b_fs && !a_fs)) && !a_first_kill
        });
        if !loses_badly {
            chosen.push((turn, attacker_pid, cname, defender_pid));
        }
    }
    // CR 508.1d: Honor opponent's global forced-attack requirement
    // ("each opponent must attack you ... with at least one creature each combat if able").
    if chosen.is_empty()
        && let Some(first_name) = forced_first_name
    {
        let opp_forces_attack = state.permanents.values().any(|p| {
            p.controller == defender_pid
                && lookup_card_hydrated(p.card_def_id.as_str(), hydration).is_some_and(|sp| {
                    let lo = sp.oracle_text.to_ascii_lowercase();
                    lo.contains("must attack you") && lo.contains("each combat if able")
                })
        });
        if opp_forces_attack {
            chosen.push((turn, attacker_pid, first_name, defender_pid));
        }
    }
    chosen
}

/// Deterministic AI blocker declaration (Wave G160.1 / G198.1).
fn run_ai_combat_blockers(
    defender_pid: PlayerId,
    attacks: &[(u32, PlayerId, String, PlayerId)],
    obj_keywords: &BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_ext_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
    state: &GameState,
) -> Vec<(PlayerId, String, String)> {
    let mut avail_blockers: Vec<(ObjectId, String, i32, i32, bool)> = state
        .permanents
        .values()
        .filter(|p| {
            p.controller == defender_pid && p.is_creature && p.tapped_state == TapState::Untapped
        })
        .map(|p| {
            let kws = obj_keywords.get(&p.object_id);
            let air = kws.is_some_and(|s| {
                s.contains(&KeywordAbility::Flying) || s.contains(&KeywordAbility::Reach)
            });
            (
                p.object_id,
                p.card_def_id.as_str().to_owned(),
                p.effective_power(),
                p.effective_toughness(),
                air,
            )
        })
        .collect();
    avail_blockers.sort_by_key(|b| b.0.0);

    let mut assigned = Vec::new();
    let mut used = BTreeSet::new();
    for (_t, ac, aname, def) in attacks {
        if *def != defender_pid {
            continue;
        }
        let Some(aid) = find_perm_by_name(state, *ac, aname) else {
            continue;
        };
        let Some(aperm) = state.permanents.get(&aid) else {
            continue;
        };
        let a_kws = obj_keywords.get(&aid);
        let a_ext = obj_ext_keywords
            .get(&aid)
            .copied()
            .unwrap_or(ExtendedCombatKeywords::NONE);
        let a_fly = a_kws.is_some_and(|s| s.contains(&KeywordAbility::Flying));
        let a_menace = a_kws.is_some_and(|s| s.contains(&KeywordAbility::Menace));
        let a_ds = a_ext.contains(ExtendedCombatKeywords::DOUBLE_STRIKE);
        let a_ind = a_ext.contains(ExtendedCombatKeywords::INDESTRUCTIBLE);
        let a_fs = a_kws.is_some_and(|s| s.contains(&KeywordAbility::FirstStrike)) || a_ds;
        let a_dt = a_kws.is_some_and(|s| s.contains(&KeywordAbility::Deathtouch));
        let ap = if a_ds {
            aperm.effective_power().saturating_mul(2)
        } else {
            aperm.effective_power()
        };
        let at = aperm.effective_toughness();
        // CR 702.111: Menace cannot be blocked by a single creature.
        if a_menace {
            let eligible_count = avail_blockers
                .iter()
                .filter(|(bid, _, _, _, air)| !used.contains(bid) && (!a_fly || *air))
                .count();
            if eligible_count < 2 {
                continue;
            }
            continue;
        }
        // Prefer a blocker that survives while killing the attacker (honoring
        // Deathtouch, First Strike, Double Strike, and Indestructible), else a
        // favorable/even trade.
        let pick = avail_blockers
            .iter()
            .find(|(bid, _, bp, bt, air)| {
                if used.contains(bid) || (a_fly && !*air) {
                    return false;
                }
                let b_kws = obj_keywords.get(bid);
                let b_ext = obj_ext_keywords
                    .get(bid)
                    .copied()
                    .unwrap_or(ExtendedCombatKeywords::NONE);
                let b_ind = b_ext.contains(ExtendedCombatKeywords::INDESTRUCTIBLE);
                let b_fs = b_kws.is_some_and(|s| s.contains(&KeywordAbility::FirstStrike))
                    || b_ext.contains(ExtendedCombatKeywords::DOUBLE_STRIKE);
                let b_dt = b_kws.is_some_and(|s| s.contains(&KeywordAbility::Deathtouch));
                let b_kills = !a_ind && (*bp >= at || (b_dt && *bp > 0));
                let a_kills = !b_ind && (ap >= *bt || (a_dt && ap > 0));
                b_kills && (!a_kills || (b_fs && !a_fs))
            })
            .or_else(|| {
                let ap_first = aperm.effective_power();
                avail_blockers.iter().find(|(bid, _, bp, bt, air)| {
                    if used.contains(bid) || (a_fly && !*air) {
                        return false;
                    }
                    let b_kws = obj_keywords.get(bid);
                    let b_ext = obj_ext_keywords
                        .get(bid)
                        .copied()
                        .unwrap_or(ExtendedCombatKeywords::NONE);
                    let b_ind = b_ext.contains(ExtendedCombatKeywords::INDESTRUCTIBLE);
                    let b_fs = b_kws.is_some_and(|s| s.contains(&KeywordAbility::FirstStrike))
                        || b_ext.contains(ExtendedCombatKeywords::DOUBLE_STRIKE);
                    let b_dt = b_kws.is_some_and(|s| s.contains(&KeywordAbility::Deathtouch));
                    // Do not chump-trade into First/Double Strike that kills the
                    // blocker before it can deal damage (CR 702.7b / 702.2b).
                    let a_first_kill =
                        a_fs && !b_fs && !b_ind && (ap_first >= *bt || (a_dt && ap_first > 0));
                    let b_kills = !a_ind && (*bp >= at || (b_dt && *bp > 0));
                    b_kills && !a_first_kill
                })
            });
        if let Some((bid, bname, _, _, _)) = pick {
            let _ = used.insert(*bid);
            assigned.push((defender_pid, bname.clone(), aname.clone()));
        }
    }
    assigned
}

fn builtin_card_index() -> &'static BTreeMap<String, ResolvedCardSpec> {
    static INDEX: OnceLock<BTreeMap<String, ResolvedCardSpec>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut map = BTreeMap::new();
        let registry = full_builtin_card_registry();
        for bp in registry.all() {
            let key = bp.name.trim().to_ascii_lowercase();
            let spec = spec_from_blueprint(bp);
            let _ = map.insert(key.clone(), spec);
            if let Some((front, _)) = key.split_once(" // ") {
                let front_key = front.trim().to_owned();
                let _ = map
                    .entry(front_key)
                    .or_insert_with(|| spec_from_blueprint(bp));
            }
        }
        // Merge STAPLE_CARDS additively: insert absent cards and replace synthetic
        // conformance-registry placeholders via `merge_resolved_backfill`.
        for s in STAPLE_CARDS {
            let key = s.name.trim().to_ascii_lowercase();
            let fallback = spec_from_staple(s);
            if let Some(existing) = map.get_mut(&key) {
                merge_resolved_backfill(existing, fallback);
            } else {
                let _ = map.insert(key, fallback);
            }
        }
        // Merge Wave G159.1 / G207.1 hydrated corpus staples and extension specs.
        for h in HYDRATED_CORPUS_CARDS
            .iter()
            .chain(HYDRATED_EXT_CARDS.iter())
        {
            let key = h.name.trim().to_ascii_lowercase();
            let hydrated = spec_from_hydrated(h);
            if let Some(existing) = map.get_mut(&key) {
                merge_resolved_backfill(existing, hydrated);
            } else {
                let _ = map.insert(key, hydrated);
            }
        }
        // Recompute unconditional ETB-tapped and mana production after additive backfill.
        for spec in map.values_mut() {
            spec.enters_tapped = is_unconditional_etb_tapped(spec.is_land(), &spec.oracle_text);
            if spec.mana_produced == 0 && !spec.oracle_text.is_empty() {
                let norm = spec.oracle_text.to_ascii_lowercase();
                let (amt, cols) = infer_oracle_mana_production(&norm);
                if amt > 0 {
                    spec.mana_produced = amt;
                    for col in cols {
                        if !spec.produced_colors.contains(&col) {
                            spec.produced_colors.push(col);
                        }
                    }
                }
            }
        }
        map
    })
}

/// Returns the number of normalized card keys indexed from the built-in catalog and staple fallback.
#[must_use]
pub fn builtin_catalog_card_count() -> usize {
    builtin_card_index().len()
}

/// Optional runtime card metadata overlay hydrated from offline MTGJSON `AtomicCards` JSON.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OracleHydration {
    pub oracle_text: String,
    pub keywords: Vec<String>,
    pub subtypes: Vec<String>,
}

/// Alternate face metadata preserved separately per CR 712.8a.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OracleAltFace {
    pub name: String,
    pub mana_cost: Option<String>,
    pub mana_value: Option<u32>,
    pub card_types: Vec<String>,
    pub subtypes: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub loyalty: Option<i32>,
    pub colors: Vec<String>,
    pub keywords: Vec<String>,
    pub oracle_text: String,
}

/// Full runtime `CardSpec` overlay streamed from offline MTGJSON v5 `AtomicCards.json`.
///
/// Front-face Oracle text is kept strictly isolated from `alt_faces` (CR 712.8a).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct OracleCardSpecOverlay {
    pub name: String,
    pub mana_cost: Option<String>,
    pub mana_value: Option<u32>,
    pub supertypes: Vec<String>,
    pub card_types: Vec<String>,
    pub subtypes: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub loyalty: Option<i32>,
    pub colors: Vec<String>,
    pub color_identity: Vec<String>,
    pub keywords: Vec<String>,
    pub oracle_text: String,
    pub is_double_faced: bool,
    pub alt_faces: Vec<OracleAltFace>,
}

impl OracleCardSpecOverlay {
    /// Projects this full overlay into the legacy 3-field [`OracleHydration`] struct.
    #[must_use]
    pub fn to_oracle_hydration(&self) -> OracleHydration {
        OracleHydration {
            oracle_text: self.oracle_text.clone(),
            keywords: self.keywords.clone(),
            subtypes: self.subtypes.clone(),
        }
    }
}

/// Normalizes MTGJSON Unicode punctuation to pure ASCII matching synthesizer conventions.
#[must_use]
pub fn normalize_oracle_ascii(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\u{2014}' | '\u{2013}' | '\u{2212}' => out.push('-'),
            '\u{2022}' => out.push('*'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push('"'),
            '\u{00a0}' => out.push(' '),
            c if c.is_ascii() => out.push(c),
            _ => {}
        }
    }
    out
}

#[derive(Deserialize)]
struct RawAtomicCardsFile {
    data: BTreeMap<String, Vec<RawAtomicFace>>,
}

#[derive(Deserialize)]
struct RawAtomicFace {
    #[serde(default)]
    name: String,
    #[serde(default, rename = "faceName")]
    face_name: Option<String>,
    #[serde(default)]
    side: Option<String>,
    #[serde(default, rename = "manaCost")]
    mana_cost: Option<String>,
    #[serde(default, rename = "manaValue")]
    mana_value: Option<f64>,
    #[serde(default, rename = "faceManaValue")]
    face_mana_value: Option<f64>,
    #[serde(default)]
    layout: Option<String>,
    #[serde(default)]
    supertypes: Vec<String>,
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    subtypes: Vec<String>,
    #[serde(default, rename = "type")]
    type_line: Option<String>,
    #[serde(default)]
    power: Option<String>,
    #[serde(default)]
    toughness: Option<String>,
    #[serde(default)]
    loyalty: Option<String>,
    #[serde(default)]
    colors: Vec<String>,
    #[serde(default, rename = "colorIdentity")]
    color_identity: Vec<String>,
    #[serde(default)]
    keywords: Vec<String>,
    #[serde(default)]
    text: Option<String>,
}

fn parse_optional_stat_i32(raw: Option<&str>) -> Option<i32> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let normalized = normalize_oracle_ascii(trimmed);
    normalized.parse::<i32>().ok()
}

fn parse_optional_mana_value(raw: Option<f64>) -> Option<u32> {
    let v = raw?;
    if !v.is_finite() || v < 0.0 {
        return None;
    }
    let rounded = v.round();
    if rounded > f64::from(u32::MAX) {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some(rounded as u32)
}

fn parse_card_type_name(raw: &str) -> Option<CardType> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "creature" => Some(CardType::Creature),
        "land" => Some(CardType::Land),
        "artifact" => Some(CardType::Artifact),
        "instant" => Some(CardType::Instant),
        "sorcery" => Some(CardType::Sorcery),
        "enchantment" => Some(CardType::Enchantment),
        "planeswalker" => Some(CardType::Planeswalker),
        "battle" => Some(CardType::Battle),
        _ => None,
    }
}

fn parse_color_code(raw: &str) -> Option<Color> {
    match raw.trim().to_ascii_uppercase().as_str() {
        "W" => Some(Color::White),
        "U" => Some(Color::Blue),
        "B" => Some(Color::Black),
        "R" => Some(Color::Red),
        "G" => Some(Color::Green),
        _ => None,
    }
}

fn raw_face_subtypes(face: &RawAtomicFace) -> Vec<String> {
    if !face.subtypes.is_empty() {
        return face
            .subtypes
            .iter()
            .map(|s| normalize_oracle_ascii(s).trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
    }
    face.type_line
        .as_deref()
        .map_or_else(Vec::new, extract_subtypes_from_type_line)
}

fn face_effective_mana_value(face: &RawAtomicFace) -> Option<u32> {
    if face.mana_cost.is_some()
        && let Some(fmv) = parse_optional_mana_value(face.face_mana_value)
    {
        return Some(fmv);
    }
    parse_optional_mana_value(face.mana_value)
}

fn push_unique_str(dst: &mut Vec<String>, value: String) {
    if !value.is_empty() && !dst.contains(&value) {
        dst.push(value);
    }
}

fn raw_face_to_alt(face: &RawAtomicFace) -> OracleAltFace {
    OracleAltFace {
        name: normalize_oracle_ascii(face.face_name.as_deref().unwrap_or(&face.name)),
        mana_cost: face.mana_cost.as_deref().map(normalize_oracle_ascii),
        mana_value: face_effective_mana_value(face),
        card_types: face
            .types
            .iter()
            .map(|s| normalize_oracle_ascii(s).trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        subtypes: raw_face_subtypes(face),
        power: parse_optional_stat_i32(face.power.as_deref()),
        toughness: parse_optional_stat_i32(face.toughness.as_deref()),
        loyalty: parse_optional_stat_i32(face.loyalty.as_deref()),
        colors: face
            .colors
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect(),
        keywords: face
            .keywords
            .iter()
            .map(|s| normalize_oracle_ascii(s).trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        oracle_text: face
            .text
            .as_deref()
            .map_or_else(String::new, normalize_oracle_ascii),
    }
}

fn raw_face_to_overlay(
    face: &RawAtomicFace,
    is_double_faced: bool,
    alt_faces: Vec<OracleAltFace>,
    use_face_mv: bool,
) -> OracleCardSpecOverlay {
    let mana_value = if use_face_mv {
        face_effective_mana_value(face)
    } else {
        parse_optional_mana_value(face.mana_value)
    };
    OracleCardSpecOverlay {
        name: normalize_oracle_ascii(face.face_name.as_deref().unwrap_or(&face.name)),
        mana_cost: face.mana_cost.as_deref().map(normalize_oracle_ascii),
        mana_value,
        supertypes: face
            .supertypes
            .iter()
            .map(|s| normalize_oracle_ascii(s).trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        card_types: face
            .types
            .iter()
            .map(|s| normalize_oracle_ascii(s).trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        subtypes: raw_face_subtypes(face),
        power: parse_optional_stat_i32(face.power.as_deref()),
        toughness: parse_optional_stat_i32(face.toughness.as_deref()),
        loyalty: parse_optional_stat_i32(face.loyalty.as_deref()),
        colors: face
            .colors
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect(),
        color_identity: face
            .color_identity
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect(),
        keywords: face
            .keywords
            .iter()
            .map(|s| normalize_oracle_ascii(s).trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect(),
        oracle_text: face
            .text
            .as_deref()
            .map_or_else(String::new, normalize_oracle_ascii),
        is_double_faced,
        alt_faces,
    }
}

/// Streams an MTGJSON v5 `AtomicCards.json` reader directly into full
/// [`OracleCardSpecOverlay`] entries without a 64 MiB buffer cap.
///
/// Unknown fields (`foreignData`, `purchaseUrls`, `identifiers`, `rulings`,
/// `printings`, `legalities`) are skipped during deserialization. Multi-face
/// cards keep front-face Oracle text isolated from `alt_faces` (CR 712.8a) and
/// index both the full `"front // back"` key and each individual `faceName`.
///
/// Returns `(overlay_map, unique_card_count)`.
pub fn load_atomic_cards_specs_reader<R: Read>(
    reader: R,
) -> Result<(BTreeMap<String, OracleCardSpecOverlay>, usize), XmageOracleError> {
    let parsed: RawAtomicCardsFile =
        serde_json::from_reader(reader).map_err(|err| XmageOracleError::SyntaxError {
            format: "atomic_cards_json",
            line: 1,
            message: format!("failed to parse AtomicCards JSON: {err}"),
        })?;
    let mut map = BTreeMap::new();
    let mut card_count = 0usize;
    for (raw_name, faces) in parsed.data {
        if faces.is_empty() {
            continue;
        }
        card_count += 1;
        let front_idx = faces
            .iter()
            .position(|f| {
                f.side
                    .as_deref()
                    .is_some_and(|s| s.eq_ignore_ascii_case("a"))
            })
            .unwrap_or(0);
        let is_double_faced = faces.len() > 1;
        let is_split_or_aftermath = is_double_faced
            && faces.iter().any(|f| {
                f.layout.as_deref().is_some_and(|l| {
                    l.eq_ignore_ascii_case("split") || l.eq_ignore_ascii_case("aftermath")
                })
            });
        let alt_faces: Vec<OracleAltFace> = faces
            .iter()
            .enumerate()
            .filter(|(idx, _)| *idx != front_idx)
            .map(|(_, f)| raw_face_to_alt(f))
            .collect();
        let mut front_overlay =
            raw_face_to_overlay(&faces[front_idx], is_double_faced, alt_faces, false);
        if is_split_or_aftermath {
            // CR 709.4 / 709.4b: outside the stack, split and aftermath cards
            // have the combined characteristics of both halves while keeping
            // their card-level mana value.
            let mut combined_oracle_parts = Vec::new();
            for face in &faces {
                for s in &face.supertypes {
                    push_unique_str(
                        &mut front_overlay.supertypes,
                        normalize_oracle_ascii(s).trim().to_owned(),
                    );
                }
                for t in &face.types {
                    push_unique_str(
                        &mut front_overlay.card_types,
                        normalize_oracle_ascii(t).trim().to_owned(),
                    );
                }
                for st in raw_face_subtypes(face) {
                    push_unique_str(&mut front_overlay.subtypes, st);
                }
                for c in &face.colors {
                    push_unique_str(&mut front_overlay.colors, c.trim().to_ascii_uppercase());
                }
                for ci in &face.color_identity {
                    push_unique_str(
                        &mut front_overlay.color_identity,
                        ci.trim().to_ascii_uppercase(),
                    );
                }
                for kw in &face.keywords {
                    push_unique_str(
                        &mut front_overlay.keywords,
                        normalize_oracle_ascii(kw).trim().to_owned(),
                    );
                }
                if let Some(txt) = face.text.as_deref() {
                    let norm_txt = normalize_oracle_ascii(txt);
                    if !norm_txt.trim().is_empty() {
                        combined_oracle_parts.push(norm_txt);
                    }
                }
            }
            front_overlay.oracle_text = combined_oracle_parts.join("\n");
        }
        let full_key = normalize_oracle_ascii(&raw_name)
            .trim()
            .to_ascii_lowercase();
        if !full_key.is_empty() {
            front_overlay.name = normalize_oracle_ascii(&raw_name).trim().to_owned();
            let _ = map.insert(full_key, front_overlay);
        }
        if is_double_faced {
            for face in &faces {
                let Some(face_name) = face.face_name.as_deref() else {
                    continue;
                };
                let face_key = normalize_oracle_ascii(face_name)
                    .trim()
                    .to_ascii_lowercase();
                if face_key.is_empty() {
                    continue;
                }
                let _ = map
                    .entry(face_key)
                    .or_insert_with(|| raw_face_to_overlay(face, true, Vec::new(), true));
            }
        }
    }
    Ok((map, card_count))
}

static ATOMIC_CARD_SPECS: OnceLock<RwLock<BTreeMap<String, OracleCardSpecOverlay>>> =
    OnceLock::new();

fn atomic_card_specs_slot() -> &'static RwLock<BTreeMap<String, OracleCardSpecOverlay>> {
    ATOMIC_CARD_SPECS.get_or_init(|| RwLock::new(BTreeMap::new()))
}

/// Installs a full MTGJSON [`OracleCardSpecOverlay`] index for runtime lookup across
/// `lookup_card_hydrated`, `card_mana_value`, `card_mana_produced`, and card-type checks.
pub fn install_atomic_card_specs(specs: BTreeMap<String, OracleCardSpecOverlay>) {
    if let Ok(mut guard) = atomic_card_specs_slot().write() {
        *guard = specs;
    }
}

/// Clears any installed global [`OracleCardSpecOverlay`] index (primarily for test isolation).
pub fn clear_atomic_card_specs() {
    if let Ok(mut guard) = atomic_card_specs_slot().write() {
        guard.clear();
    }
}

/// Returns the number of indexed lowercase keys in the installed global overlay map.
#[must_use]
pub fn atomic_card_specs_count() -> usize {
    atomic_card_specs_slot().read().map_or(0, |g| g.len())
}

fn lookup_atomic_overlay(norm: &str) -> Option<OracleCardSpecOverlay> {
    atomic_card_specs_slot().read().ok()?.get(norm).cloned()
}

fn merge_overlay_keywords(
    oracle_text: &str,
    raw_keywords: &[String],
    keywords: &mut Vec<KeywordAbility>,
    keyword_names: &mut BTreeSet<String>,
    ext_keywords: &mut ExtendedCombatKeywords,
) {
    if !oracle_text.trim().is_empty() {
        merge_leading_oracle_keywords(oracle_text, keywords, keyword_names, ext_keywords);
    }
    for kw_str in raw_keywords {
        let key = normalize_keyword_key(kw_str);
        if !key.is_empty() {
            let _ = keyword_names.insert(key.clone());
        }
        if let Some(kw) = keyword_from_name(kw_str)
            && !keywords.contains(&kw)
        {
            keywords.push(kw);
        }
        if key == "doublestrike" {
            *ext_keywords = ext_keywords.union(ExtendedCombatKeywords::DOUBLE_STRIKE);
        } else if key == "indestructible" {
            *ext_keywords = ext_keywords.union(ExtendedCombatKeywords::INDESTRUCTIBLE);
        }
    }
}

fn spec_from_oracle_card_overlay(ov: &OracleCardSpecOverlay) -> ResolvedCardSpec {
    let mut card_types = BTreeSet::new();
    for t in &ov.card_types {
        if let Some(ct) = parse_card_type_name(t) {
            let _ = card_types.insert(ct);
        }
    }
    let subtypes: BTreeSet<String> = ov
        .subtypes
        .iter()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    let mut keywords = Vec::new();
    let mut keyword_names = BTreeSet::new();
    let mut ext_keywords = ExtendedCombatKeywords::NONE;
    merge_overlay_keywords(
        &ov.oracle_text,
        &ov.keywords,
        &mut keywords,
        &mut keyword_names,
        &mut ext_keywords,
    );
    let mut color_identity = ColorIdentity::EMPTY;
    for code in ov.color_identity.iter().chain(ov.colors.iter()) {
        if let Some(c) = parse_color_code(code) {
            color_identity = color_identity.union(ColorIdentity::from_color(c));
        }
    }
    let is_land = card_types.contains(&CardType::Land);
    let (mana_produced, produced_colors) = if ov.oracle_text.trim().is_empty() {
        (0, Vec::new())
    } else {
        infer_oracle_mana_production(&ov.oracle_text.to_ascii_lowercase())
    };
    let is_legendary = ov
        .supertypes
        .iter()
        .any(|s| s.eq_ignore_ascii_case("legendary"));
    ResolvedCardSpec {
        card_types,
        power: ov.power.unwrap_or(0),
        toughness: ov.toughness.unwrap_or(0),
        oracle_text: ov.oracle_text.clone(),
        keywords,
        keyword_names,
        ext_keywords,
        subtypes,
        mana_value: ov.mana_value.unwrap_or(0),
        mana_produced,
        produced_colors,
        color_identity,
        enters_tapped: is_unconditional_etb_tapped(is_land, &ov.oracle_text),
        is_legendary,
        starting_loyalty: ov
            .loyalty
            .and_then(|v| u32::try_from(v).ok())
            .unwrap_or_else(|| parse_starting_loyalty(&ov.oracle_text)),
    }
}

fn apply_oracle_card_spec_overlay(
    base: &ResolvedCardSpec,
    ov: &OracleCardSpecOverlay,
) -> ResolvedCardSpec {
    if is_placeholder_catalog_entry(base) {
        return spec_from_oracle_card_overlay(ov);
    }
    let mut out = base.clone();
    if !ov.card_types.is_empty() {
        let mut parsed_types = BTreeSet::new();
        for t in &ov.card_types {
            if let Some(ct) = parse_card_type_name(t) {
                let _ = parsed_types.insert(ct);
            }
        }
        if !parsed_types.is_empty() {
            out.card_types = parsed_types;
        }
    }
    if let Some(mv) = ov.mana_value {
        out.mana_value = mv;
    }
    if let Some(loy) = ov.loyalty.and_then(|v| u32::try_from(v).ok()) {
        out.starting_loyalty = loy;
    } else if out.starting_loyalty == 0 {
        out.starting_loyalty = parse_starting_loyalty(&ov.oracle_text);
    }
    if let Some(p) = ov.power {
        out.power = p;
    }
    if let Some(t) = ov.toughness {
        out.toughness = t;
    }
    if !ov.supertypes.is_empty() {
        out.is_legendary = ov
            .supertypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("legendary"));
    }
    for st in &ov.subtypes {
        let up = st.trim().to_ascii_uppercase();
        if !up.is_empty() {
            let _ = out.subtypes.insert(up);
        }
    }
    if !ov.color_identity.is_empty() {
        let mut ci = ColorIdentity::EMPTY;
        for code in &ov.color_identity {
            if let Some(c) = parse_color_code(code) {
                ci = ci.union(ColorIdentity::from_color(c));
            }
        }
        if ci != ColorIdentity::EMPTY {
            out.color_identity = ci;
        }
    }
    if !ov.oracle_text.trim().is_empty() {
        out.oracle_text = ov.oracle_text.clone();
        out.enters_tapped = is_unconditional_etb_tapped(out.is_land(), &out.oracle_text);
        if out.mana_produced == 0 {
            let (amt, cols) = infer_oracle_mana_production(&out.oracle_text.to_ascii_lowercase());
            if amt > 0 {
                out.mana_produced = amt;
                for col in cols {
                    if !out.produced_colors.contains(&col) {
                        out.produced_colors.push(col);
                    }
                }
            }
        }
    }
    merge_overlay_keywords(
        &ov.oracle_text,
        &ov.keywords,
        &mut out.keywords,
        &mut out.keyword_names,
        &mut out.ext_keywords,
    );
    out
}

fn extract_subtypes_from_type_line(type_line: &str) -> Vec<String> {
    let tail = type_line
        .split_once('\u{2014}')
        .or_else(|| type_line.split_once(" - "))
        .map_or("", |(_, rhs)| rhs);
    tail.split_whitespace()
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Converts compiled offline `AtomicCards` entries into a deterministic lowercase-keyed
/// [`OracleHydration`] map for runtime overlay during live batch execution.
#[must_use]
pub fn build_oracle_hydration_map(
    cards: &[CompiledOracleCard],
) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for entry in cards {
        let mut keywords = Vec::new();
        let mut subtypes = Vec::new();
        for face in &entry.card.faces {
            for kw in &face.keywords {
                if !keywords.contains(kw) {
                    keywords.push(kw.clone());
                }
            }
            if let Some(stl) = &face.structured_type_line {
                for st in &stl.subtypes {
                    let up = st.trim().to_ascii_uppercase();
                    if !up.is_empty() && !subtypes.contains(&up) {
                        subtypes.push(up);
                    }
                }
            } else {
                for st in extract_subtypes_from_type_line(&face.type_line) {
                    if !subtypes.contains(&st) {
                        subtypes.push(st);
                    }
                }
            }
        }
        let full_key = entry.card.name.trim().to_ascii_lowercase();
        let _ = map.insert(
            full_key,
            OracleHydration {
                oracle_text: entry.card.combined_oracle_text(),
                keywords,
                subtypes,
            },
        );
        if entry.card.faces.len() > 1 {
            for face in &entry.card.faces {
                let face_key = face.name.trim().to_ascii_lowercase();
                if face_key.is_empty() {
                    continue;
                }
                let f_subtypes = face.structured_type_line.as_ref().map_or_else(
                    || extract_subtypes_from_type_line(&face.type_line),
                    |stl| {
                        stl.subtypes
                            .iter()
                            .map(|s| s.trim().to_ascii_uppercase())
                            .filter(|s| !s.is_empty())
                            .collect()
                    },
                );
                let _ = map.entry(face_key).or_insert_with(|| OracleHydration {
                    oracle_text: face.oracle_text.clone(),
                    keywords: face.keywords.clone(),
                    subtypes: f_subtypes,
                });
            }
        }
    }
    map
}

fn infer_oracle_mana_production(norm_oracle: &str) -> (u32, Vec<Color>) {
    let mut colors = Vec::new();
    let Some(add_idx) = norm_oracle.find("add ") else {
        return (0, colors);
    };
    let is_mana_ability = norm_oracle.contains("{t}: add")
        || norm_oracle.contains("{t}, ") && norm_oracle.contains(": add ")
        || norm_oracle.contains("add one mana of any")
        || norm_oracle.contains("add {");
    if !is_mana_ability {
        return (0, colors);
    }
    let after = &norm_oracle[add_idx + 4..];
    let clause = after.split(['.', ';', '\n']).next().unwrap_or(after);
    if clause.contains("any color") || clause.contains("any one color") {
        colors.extend([
            Color::White,
            Color::Blue,
            Color::Black,
            Color::Red,
            Color::Green,
        ]);
    } else {
        for (tok, col) in [
            ("{w}", Color::White),
            ("{u}", Color::Blue),
            ("{b}", Color::Black),
            ("{r}", Color::Red),
            ("{g}", Color::Green),
        ] {
            if clause.contains(tok) && !colors.contains(&col) {
                colors.push(col);
            }
        }
    }
    let pip_count = if clause.contains(" or ") {
        1u32
    } else {
        count_added_mana_pips(norm_oracle)
    };
    let word_count = if clause.starts_with("three mana") {
        3
    } else if clause.starts_with("two mana") {
        2
    } else {
        1
    };
    (pip_count.max(word_count).min(8), colors)
}

fn count_added_mana_pips(norm_ab: &str) -> u32 {
    let Some(add_idx) = norm_ab.find("add ") else {
        return 0;
    };
    let after = &norm_ab[add_idx + 4..];
    let clause = after.split(['.', ';', ',', '\n']).next().unwrap_or(after);
    if clause.contains(" or ") {
        return 1;
    }
    let mut total = 0u32;
    let mut rest = clause;
    while let Some(open) = rest.find('{') {
        let tail = &rest[open + 1..];
        let Some(close) = tail.find('}') else {
            break;
        };
        let sym = &tail[..close];
        if matches!(sym, "w" | "u" | "b" | "r" | "g" | "c") {
            total = total.saturating_add(1);
        }
        rest = &tail[close + 1..];
    }
    total.min(8)
}

fn drain_mana_pool_for_cost(pool: &mut ManaPool, cost: u32, preferred: ColorIdentity) {
    let mut rem = cost;
    let take_slot = |slot: &mut u32, rem: &mut u32| {
        let used = (*slot).min(*rem);
        *slot -= used;
        *rem -= used;
    };
    for (color, slot) in [
        (Color::White, &mut pool.white),
        (Color::Blue, &mut pool.blue),
        (Color::Black, &mut pool.black),
        (Color::Red, &mut pool.red),
        (Color::Green, &mut pool.green),
    ] {
        if rem > 0 && preferred.contains(color) {
            take_slot(slot, &mut rem);
        }
    }
    if rem > 0 {
        take_slot(&mut pool.colorless, &mut rem);
    }
    for slot in [
        &mut pool.white,
        &mut pool.blue,
        &mut pool.black,
        &mut pool.red,
        &mut pool.green,
    ] {
        if rem > 0 {
            take_slot(slot, &mut rem);
        }
    }
}

/// Pays a spell's generic mana value using floated mana pool FIRST (avoiding
/// double-tapping after explicit `activateManaAbility`), then tapping just
/// enough untapped mana sources (color-matching sources first) when total
/// available land mana covers the remaining cost.
fn pay_spell_mana_pool_first(
    controller: PlayerId,
    cost: u32,
    preferred: ColorIdentity,
    state: &mut GameState,
    mana_pool: &mut BTreeMap<PlayerId, u32>,
    hydration: &BTreeMap<String, OracleHydration>,
) {
    if cost == 0 {
        return;
    }
    let pool_avail = mana_pool.get(&controller).copied().unwrap_or(0);
    let use_pool = pool_avail.min(cost);
    if use_pool > 0 {
        let _ = mana_pool.insert(controller, pool_avail - use_pool);
        if let Some(ps) = state.players.get_mut(&controller) {
            drain_mana_pool_for_cost(&mut ps.mana_pool, use_pool, preferred);
        }
    }
    let mut rem = cost - use_pool;
    if rem == 0 {
        return;
    }
    let mut sources: Vec<(bool, ObjectId, u32)> = state
        .permanents
        .values()
        .filter_map(|p| {
            if p.controller != controller || p.tapped_state != TapState::Untapped {
                return None;
            }
            let prod = hydrated_mana_produced(p.card_def_id.as_str(), hydration);
            if prod == 0 {
                return None;
            }
            let matches_color = lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                .is_some_and(|sp| sp.produced_colors.iter().any(|&c| preferred.contains(c)));
            Some((!matches_color, p.object_id, prod))
        })
        .collect();
    let total_land_mana: u32 = sources
        .iter()
        .fold(0u32, |acc, &(_, _, prod)| acc.saturating_add(prod));
    if total_land_mana < rem {
        return;
    }
    // Avoid falsely tapping off-color lands when a single-color spell has no matching source.
    let req_colors: Vec<Color> = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ]
    .into_iter()
    .filter(|&c| preferred.contains(c))
    .collect();
    if req_colors.len() == 1 {
        let req = req_colors[0];
        let has_matching_source = sources.iter().any(|&(_, oid, _)| {
            state
                .permanents
                .get(&oid)
                .is_some_and(|p| source_can_produce_color(p, req, hydration))
        });
        if use_pool == 0 && !has_matching_source {
            return;
        }
    }
    sources.sort_by_key(|&(non_match, oid, _)| (non_match, oid.0));
    for (_, oid, prod) in sources {
        if rem == 0 {
            break;
        }
        if let Some(p) = state.permanents.get_mut(&oid) {
            p.tapped_state = TapState::Tapped;
            rem = rem.saturating_sub(prod);
        }
    }
}

/// Parses mana/tap pips inside a cost prefix (e.g. `"{2}{R}, {T}"` -> `Some((3, Red))`).
fn parse_mana_pips_in_slice(head: &str) -> Option<(u32, ColorIdentity)> {
    let mut sum = 0u32;
    let mut colors = ColorIdentity::EMPTY;
    let mut saw_pip = false;
    let mut rest = head;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        let tok = &after[..close];
        if let Ok(n) = tok.parse::<u32>() {
            sum = sum.saturating_add(n);
            saw_pip = true;
        } else {
            match tok {
                "W" | "w" => {
                    sum = sum.saturating_add(1);
                    colors = colors.union(ColorIdentity::from_color(Color::White));
                    saw_pip = true;
                }
                "U" | "u" => {
                    sum = sum.saturating_add(1);
                    colors = colors.union(ColorIdentity::from_color(Color::Blue));
                    saw_pip = true;
                }
                "B" | "b" => {
                    sum = sum.saturating_add(1);
                    colors = colors.union(ColorIdentity::from_color(Color::Black));
                    saw_pip = true;
                }
                "R" | "r" => {
                    sum = sum.saturating_add(1);
                    colors = colors.union(ColorIdentity::from_color(Color::Red));
                    saw_pip = true;
                }
                "G" | "g" => {
                    sum = sum.saturating_add(1);
                    colors = colors.union(ColorIdentity::from_color(Color::Green));
                    saw_pip = true;
                }
                "C" | "c" | "S" | "s" => {
                    sum = sum.saturating_add(1);
                    saw_pip = true;
                }
                "X" | "x" | "T" | "t" => {
                    saw_pip = true;
                }
                _ => {}
            }
        }
        rest = &after[close + 1..];
    }
    saw_pip.then_some((sum, colors))
}

/// Parses the leading mana/tap cost before `:` on an activated ability string
/// (e.g. `"{2}{R}, {T}: Draw"` -> `Some((3, Red))`, `"{T}: Add"` -> `Some((0, EMPTY))`).
fn parse_leading_ability_mana_cost(text: &str) -> Option<(u32, ColorIdentity)> {
    let trimmed = text.trim_start();
    if !trimmed.starts_with('{') || !trimmed.contains(':') {
        return None;
    }
    let head = trimmed.split(':').next()?;
    parse_mana_pips_in_slice(head)
}

/// Parses a single standalone `kicker {cost}` mana cost (excluding `multikicker`).
fn parse_kicker_mana_cost(oracle_lo: &str) -> Option<(u32, ColorIdentity)> {
    let mut search = oracle_lo;
    while let Some(pos) = search.find("kicker") {
        let before = search[..pos].chars().next_back();
        let after = &search[pos + "kicker".len()..];
        let boundary_ok = before.is_none_or(|c| !c.is_alphanumeric());
        if boundary_ok && (after.starts_with(' ') || after.starts_with('\u{2014}')) {
            let trimmed = after.trim_start_matches([' ', '\u{2014}']).trim_start();
            if trimmed.starts_with('{') {
                let end = trimmed
                    .find(['\n', '.', '(', ',', ';'])
                    .unwrap_or(trimmed.len());
                return parse_mana_pips_in_slice(&trimmed[..end]);
            }
        }
        search = after;
    }
    None
}

fn source_can_produce_color(
    perm: &PermanentState,
    req: Color,
    hydration: &BTreeMap<String, OracleHydration>,
) -> bool {
    if perm.card_def_id.as_str().eq_ignore_ascii_case("Treasure")
        || perm
            .card_def_id
            .as_str()
            .eq_ignore_ascii_case("Treasure Token")
    {
        return true;
    }
    let pip = match req {
        Color::White => "{w}",
        Color::Blue => "{u}",
        Color::Black => "{b}",
        Color::Red => "{r}",
        Color::Green => "{g}",
    };
    lookup_card_hydrated(perm.card_def_id.as_str(), hydration).is_some_and(|src| {
        let lo = src.oracle_text.to_ascii_lowercase();
        lo.contains("any color")
            || lo.contains("any type")
            || src.produced_colors.contains(&req)
            || (lo.contains("add ") && lo.contains(pip))
    })
}

fn hydrated_mana_produced(name: &str, hydration: &BTreeMap<String, OracleHydration>) -> u32 {
    let base = card_mana_produced(name);
    if base > 0 {
        return base;
    }
    lookup_card_hydrated(name, hydration).map_or(0, |sp| {
        if sp.mana_produced > 0 {
            sp.mana_produced
        } else {
            infer_oracle_mana_production(&sp.oracle_text.to_ascii_lowercase()).0
        }
    })
}

fn apply_oracle_hydration(base: &ResolvedCardSpec, h: &OracleHydration) -> ResolvedCardSpec {
    let mut out = base.clone();
    if !h.oracle_text.trim().is_empty() {
        out.oracle_text = h.oracle_text.clone();
        out.enters_tapped = is_unconditional_etb_tapped(out.is_land(), &out.oracle_text);
        merge_leading_oracle_keywords(
            &out.oracle_text,
            &mut out.keywords,
            &mut out.keyword_names,
            &mut out.ext_keywords,
        );
        if out.mana_produced == 0 {
            let norm = out.oracle_text.to_ascii_lowercase();
            let (amt, cols) = infer_oracle_mana_production(&norm);
            if amt > 0 {
                out.mana_produced = amt;
                for col in cols {
                    if !out.produced_colors.contains(&col) {
                        out.produced_colors.push(col);
                    }
                }
            }
        }
    }
    for kw_str in &h.keywords {
        let key = normalize_keyword_key(kw_str);
        if !key.is_empty() {
            let _ = out.keyword_names.insert(key.clone());
        }
        if let Some(kw) = keyword_from_name(kw_str)
            && !out.keywords.contains(&kw)
        {
            out.keywords.push(kw);
        }
        if key == "doublestrike" {
            out.ext_keywords = out
                .ext_keywords
                .union(ExtendedCombatKeywords::DOUBLE_STRIKE);
        } else if key == "indestructible" {
            out.ext_keywords = out
                .ext_keywords
                .union(ExtendedCombatKeywords::INDESTRUCTIBLE);
        }
    }
    for st in &h.subtypes {
        let up = st.trim().to_ascii_uppercase();
        if !up.is_empty() {
            let _ = out.subtypes.insert(up);
        }
    }
    out
}

fn strip_cast_mode_suffix(name: &str) -> &str {
    let lo = name.to_ascii_lowercase();
    for suffix in [
        " using mutate",
        " using morph",
        " using flashback",
        " using foretell",
        " using plot",
        " using escape",
        " using dash",
        " using blitz",
        " using overload",
        " using kicker",
        " using evoke",
        " using suspend",
        " using warp",
        " using craft",
        " using bestow",
    ] {
        if let Some(idx) = lo.rfind(suffix) {
            return name[..idx].trim();
        }
    }
    name
}

fn lookup_card(name: &str) -> Option<&'static ResolvedCardSpec> {
    let norm = strip_cast_mode_suffix(&strip_card_tag(name).trim().to_ascii_lowercase()).to_owned();
    builtin_card_index().get(&norm)
}

fn lookup_card_hydrated(
    name: &str,
    hydration: &BTreeMap<String, OracleHydration>,
) -> Option<Cow<'static, ResolvedCardSpec>> {
    let norm = strip_cast_mode_suffix(&strip_card_tag(name).trim().to_ascii_lowercase()).to_owned();
    let base_opt = builtin_card_index().get(&norm);
    let overlay_opt = lookup_atomic_overlay(&norm);
    let resolved = match (overlay_opt, base_opt) {
        (Some(ov), Some(base)) => Cow::Owned(apply_oracle_card_spec_overlay(base, &ov)),
        (Some(ov), None) => Cow::Owned(spec_from_oracle_card_overlay(&ov)),
        (None, Some(base)) => Cow::Borrowed(base),
        (None, None) => return None,
    };
    if let Some(h) = hydration.get(&norm) {
        Some(Cow::Owned(apply_oracle_hydration(&resolved, h)))
    } else {
        Some(resolved)
    }
}

fn card_mana_value(name: &str) -> Option<u32> {
    let norm = strip_cast_mode_suffix(&strip_card_tag(name).trim().to_ascii_lowercase()).to_owned();
    if let Some(ov) = lookup_atomic_overlay(&norm)
        && let Some(mv) = ov.mana_value
    {
        return Some(mv);
    }
    lookup_card(name)
        .map(|c| c.mana_value)
        .or_else(|| staple_mana_value(name))
}

fn card_mana_produced(name: &str) -> u32 {
    if let Some(c) = lookup_card(name)
        && c.mana_produced > 0
    {
        return c.mana_produced;
    }
    let norm = strip_cast_mode_suffix(&strip_card_tag(name).trim().to_ascii_lowercase()).to_owned();
    if let Some(ov) = lookup_atomic_overlay(&norm)
        && !ov.oracle_text.trim().is_empty()
    {
        let amt = infer_oracle_mana_production(&ov.oracle_text.to_ascii_lowercase()).0;
        if amt > 0 {
            return amt;
        }
    }
    lookup_card(name).map_or_else(|| staple_mana_produced(name), |c| c.mana_produced)
}

fn color_to_mana_unit(c: Color) -> ManaUnit {
    ManaUnit::Colored(c)
}

fn parse_mana_unit_token(raw: &str) -> Option<ManaUnit> {
    match raw
        .trim()
        .trim_matches(|c| c == '{' || c == '}')
        .to_ascii_uppercase()
        .as_str()
    {
        "W" => Some(ManaUnit::Colored(Color::White)),
        "U" => Some(ManaUnit::Colored(Color::Blue)),
        "B" => Some(ManaUnit::Colored(Color::Black)),
        "R" => Some(ManaUnit::Colored(Color::Red)),
        "G" => Some(ManaUnit::Colored(Color::Green)),
        "C" => Some(ManaUnit::Colorless),
        _ => None,
    }
}

fn mana_pool_matching(pool: &ManaPool, colors: &str) -> u32 {
    let trimmed = colors.trim().to_ascii_uppercase();
    if trimmed.is_empty() || trimmed == "*" {
        return pool
            .white
            .saturating_add(pool.blue)
            .saturating_add(pool.black)
            .saturating_add(pool.red)
            .saturating_add(pool.green)
            .saturating_add(pool.colorless);
    }
    let mut seen = [false; 6];
    let mut total = 0u32;
    for ch in trimmed.chars() {
        let (idx, val) = match ch {
            'W' => (0, pool.white),
            'U' => (1, pool.blue),
            'B' => (2, pool.black),
            'R' => (3, pool.red),
            'G' => (4, pool.green),
            'C' => (5, pool.colorless),
            _ => continue,
        };
        if !seen[idx] {
            seen[idx] = true;
            total = total.saturating_add(val);
        }
    }
    total
}

fn known_corpus_cards() -> &'static BTreeSet<String> {
    static KNOWN: OnceLock<BTreeSet<String>> = OnceLock::new();
    KNOWN.get_or_init(default_known_card_names)
}

fn strip_card_tag(name: &str) -> &str {
    name.split_once('@').map_or(name, |(base, _)| base)
}

fn is_basic_or_mana_land(name: &str) -> bool {
    let norm = strip_card_tag(name).trim().to_ascii_lowercase();
    matches!(
        norm.as_str(),
        "plains" | "island" | "swamp" | "mountain" | "forest" | "wastes" | "command tower"
    )
}

fn parse_counter_kind(raw: &str) -> Option<CounterKind> {
    let norm = raw
        .trim()
        .trim_start_matches("CounterType.")
        .to_ascii_uppercase();
    match norm.as_str() {
        "P1P1" | "+1/+1" => Some(CounterKind::PlusOnePlusOne),
        "M1M1" | "-1/-1" => Some(CounterKind::MinusOneMinusOne),
        "LOYALTY" => Some(CounterKind::Loyalty),
        "CHARGE" => Some(CounterKind::Charge),
        "LORE" => Some(CounterKind::Lore),
        "STUN" => Some(CounterKind::Stun),
        "POISON" => Some(CounterKind::Poison),
        _ => None,
    }
}

/// Parses standard/Ikoria keyword and named counters not yet represented in
/// `ef_mtg_rules::CounterKind`, returning `(normalized_key, optional_keyword, optional_ext_name)`.
fn parse_named_counter_key(
    raw: &str,
) -> Option<(String, Option<KeywordAbility>, Option<&'static str>)> {
    let norm = raw
        .trim()
        .trim_start_matches("CounterType.")
        .to_ascii_uppercase();
    match norm.as_str() {
        "PLAN" => Some(("PLAN".to_owned(), None, None)),
        "QUEST" => Some(("QUEST".to_owned(), None, None)),
        "TIDE" => Some(("TIDE".to_owned(), None, None)),
        "HONE" => Some(("HONE".to_owned(), None, None)),
        "REV" => Some(("REV".to_owned(), None, None)),
        "TOWER" => Some(("TOWER".to_owned(), None, None)),
        "SAURIAN" => Some(("SAURIAN".to_owned(), None, None)),
        "REPRIEVE" => Some(("REPRIEVE".to_owned(), None, None)),
        "LUCK" => Some(("LUCK".to_owned(), None, None)),
        "GROWTH" => Some(("GROWTH".to_owned(), None, None)),
        "FADE" => Some(("FADE".to_owned(), None, None)),
        "REJECTION" => Some(("REJECTION".to_owned(), None, None)),
        "HASTE" => Some((
            "HASTE".to_owned(),
            Some(KeywordAbility::Haste),
            Some("haste"),
        )),
        "FLYING" => Some((
            "FLYING".to_owned(),
            Some(KeywordAbility::Flying),
            Some("flying"),
        )),
        "DEATHTROUCH" => Some((
            "DEATHTROUCH".to_owned(),
            Some(KeywordAbility::Deathtouch),
            Some("deathtouch"),
        )),
        "FIRST_STRIKE" | "FIRSTSTRIKE" => Some((
            "FIRST_STRIKE".to_owned(),
            Some(KeywordAbility::FirstStrike),
            Some("firststrike"),
        )),
        "DOUBLE_STRIKE" | "DOUBLESTRIKE" => {
            Some(("DOUBLE_STRIKE".to_owned(), None, Some("doublestrike")))
        }
        "HEXPROOF" => Some(("HEXPROOF".to_owned(), None, Some("hexproof"))),
        "INDESTRUCTIBLE" => Some(("INDESTRUCTIBLE".to_owned(), None, Some("indestructible"))),
        "LIFELINK" => Some((
            "LIFELINK".to_owned(),
            Some(KeywordAbility::Lifelink),
            Some("lifelink"),
        )),
        "MENACE" => Some((
            "MENACE".to_owned(),
            Some(KeywordAbility::Menace),
            Some("menace"),
        )),
        "REACH" => Some((
            "REACH".to_owned(),
            Some(KeywordAbility::Reach),
            Some("reach"),
        )),
        "TRAMPLE" => Some((
            "TRAMPLE".to_owned(),
            Some(KeywordAbility::Trample),
            Some("trample"),
        )),
        "VIGILANCE" => Some((
            "VIGILANCE".to_owned(),
            Some(KeywordAbility::Vigilance),
            Some("vigilance"),
        )),
        "SHIELD" | "FINALITY" | "OIL" | "TIME" | "DEFENSE" | "FLOOD" | "SLIME" | "BOUNTY"
        | "SPORE" | "KI" | "DIVINITY" | "STORAGE" | "DEPLETION" | "AGE" | "BLAST" | "BLOOD"
        | "BRICK" | "COIN" | "ENERGY" | "FEATHER" | "GOLD" | "ICE" | "KNOWLEDGE" | "LEVEL"
        | "MINING" | "MUSIC" | "OMEN" | "PAGE" | "PRESSURE" | "SOUL" | "STUDY" | "VOID"
        | "WISH" => Some((norm, None, None)),
        _ => None,
    }
}

/// Applies CR 122.6 self-only `"enters with N <counter> counter(s)"` clauses.
/// Conditional clauses fail closed except `"if ... was kicked"` when `was_kicked` is `true` (CR 702.33d).
fn apply_enters_with_counters(
    oid: ObjectId,
    norm_or: &str,
    was_kicked: bool,
    state: &mut GameState,
    obj_named_counters: &mut BTreeMap<ObjectId, BTreeMap<String, u32>>,
    obj_keywords: &mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &mut BTreeMap<ObjectId, BTreeSet<String>>,
) {
    let Some((prefix, rest)) = norm_or
        .split_once("enters with ")
        .or_else(|| norm_or.split_once("enters the battlefield with "))
    else {
        return;
    };
    let before_clause = prefix.rsplit('.').next().unwrap_or(prefix).trim();
    let after_clause = rest.split('.').next().unwrap_or(rest).trim();
    let is_kicked_clause = before_clause.contains("was kicked");
    let has_other_condition = before_clause.contains("unless ")
        || after_clause.contains("unless ")
        || after_clause.contains(" if ")
        || (!is_kicked_clause
            && (before_clause.starts_with("if ") || before_clause.contains(" if ")));
    let applies_to_self = !before_clause.contains("other ")
        && !before_clause.contains("creatures you control")
        && !has_other_condition
        && (!is_kicked_clause || was_kicked);
    let mut toks = after_clause.split_whitespace();
    if !applies_to_self {
        return;
    }
    let (Some(n_tok), Some(ck_tok)) = (toks.next(), toks.next()) else {
        return;
    };
    let Some(n) = parse_word_count(n_tok)
        .and_then(|v| u32::try_from(v).ok())
        .filter(|&v| v > 0 && v <= 20)
    else {
        return;
    };
    let ck_clean = ck_tok
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '+' && c != '-' && c != '/');
    if let Some(ck) = parse_counter_kind(ck_clean) {
        if let Some(perm) = state.permanents.get_mut(&oid) {
            let entry = perm.counters.entry(ck).or_insert(0);
            *entry = entry.saturating_add(n);
        }
    } else if let Some((key, kw_opt, ext_opt)) = parse_named_counter_key(ck_clean) {
        let entry = obj_named_counters
            .entry(oid)
            .or_default()
            .entry(key)
            .or_insert(0);
        *entry = entry.saturating_add(n);
        if let Some(kw) = kw_opt {
            let _ = obj_keywords.entry(oid).or_default().insert(kw);
        }
        if let Some(ext) = ext_opt {
            let _ = obj_keyword_names
                .entry(oid)
                .or_default()
                .insert(ext.to_owned());
        }
    }
}

/// Extracts only the sentence(s) containing an ETB trigger so activated-ability
/// or loyalty clauses later on the card do not misfire on ETB.
fn etb_clause_text(norm_or: &str) -> String {
    let mut parts = Vec::new();
    for raw in norm_or.split('.') {
        let s = raw.trim();
        if (s.contains("enters,") || s.contains("enters the battlefield")) && !s.contains(':') {
            parts.push(s);
        }
    }
    parts.join(". ")
}

/// Matches a Planeswalker loyalty line (`+1:`, `0:`, `-3:`) in oracle text.
fn find_loyalty_oracle_line(oracle_text: &str, delta: i32) -> Option<String> {
    let norm = oracle_text
        .to_ascii_lowercase()
        .replace("&mdash;", "-")
        .replace('\u{2014}', "-");
    let tag = if delta > 0 {
        format!("+{delta}:")
    } else {
        format!("{delta}:")
    };
    for raw in norm.split(['.', '\n']) {
        let s = raw.trim();
        if let Some(idx) = s.find(&tag) {
            let before = s[..idx].trim();
            if before.is_empty() || before.ends_with([' ', ',']) {
                return Some(s[idx..].to_owned());
            }
        }
    }
    None
}

struct LandSearchCtx<'a> {
    state: &'a mut GameState,
    obj_names: &'a BTreeMap<ObjectId, String>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
    hydration: &'a BTreeMap<String, OracleHydration>,
}

/// Parses `"search your library for a ... land"` and moves one matching basic
/// or subtype-typed land (including `"Plains or Island"` dual/shock/triome lands)
/// from library to battlefield (tapped if `"tapped"`) or hand.
fn exec_basic_land_search(clause: &str, controller: PlayerId, ctx: &mut LandSearchCtx<'_>) {
    let land_types: Vec<(&str, &str)> = [
        ("plains", "PLAINS"),
        ("island", "ISLAND"),
        ("swamp", "SWAMP"),
        ("mountain", "MOUNTAIN"),
        ("forest", "FOREST"),
    ]
    .into_iter()
    .filter(|(word, _)| clause.contains(word))
    .collect();
    let only_basic = clause.contains("basic land") || clause.contains("basic ");
    if !clause.contains("search your library for a")
        || (!clause.contains("basic land") && land_types.is_empty())
    {
        return;
    }
    let lib_id = zone_key(ZoneKind::Library, Some(controller));
    let found = ctx.state.zones.get(&lib_id).and_then(|z| {
        z.objects().iter().copied().find(|oid| {
            ctx.obj_names.get(oid).is_some_and(|nm| {
                let lo = strip_card_tag(nm).trim().to_ascii_lowercase();
                if land_types.is_empty() {
                    is_basic_land_name(&lo)
                } else {
                    land_types.iter().any(|(word, sub)| {
                        lo == *word
                            || lo == format!("snow-covered {word}")
                            || (!only_basic
                                && lookup_card_hydrated(nm, ctx.hydration)
                                    .is_some_and(|s| s.subtypes.contains(*sub)))
                    })
                }
            })
        })
    });
    let Some(land_oid) = found else {
        return;
    };
    let Some(land_name) = ctx.obj_names.get(&land_oid).cloned() else {
        return;
    };
    if let Some(lib) = ctx.state.zones.get_mut(&lib_id) {
        let _ = lib.remove(land_oid);
    }
    if clause.contains("into your hand") {
        ensure_zone(ctx.state, ZoneKind::Hand, Some(controller)).push_top(land_oid);
    } else {
        let tapped = clause.contains("tapped");
        if let Some(sp) = lookup_card_hydrated(&land_name, ctx.hydration) {
            let _ = ctx
                .obj_keywords
                .insert(land_oid, sp.keywords.iter().copied().collect());
            let _ = ctx
                .obj_keyword_names
                .insert(land_oid, sp.keyword_names.clone());
            let _ = ctx.obj_ext_keywords.insert(land_oid, sp.ext_keywords);
        }
        ensure_zone(ctx.state, ZoneKind::Battlefield, Some(controller)).push_top(land_oid);
        let _ = ctx.state.permanents.insert(
            land_oid,
            PermanentState {
                object_id: land_oid,
                card_def_id: CardDefId::new(&land_name),
                controller,
                owner: controller,
                tapped_state: if tapped {
                    TapState::Tapped
                } else {
                    TapState::Untapped
                },
                counters: BTreeMap::new(),
                power: 0,
                toughness: 0,
                marked_damage: 0,
                is_creature: false,
            },
        );
    }
}

struct EdictAndGyCtx<'a> {
    state: &'a mut GameState,
    obj_names: &'a BTreeMap<ObjectId, String>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
    hydration: &'a BTreeMap<String, OracleHydration>,
}

fn sacrifice_one_creature_for_player(
    player: PlayerId,
    state: &mut GameState,
    chosen_name: Option<&str>,
) -> bool {
    let target = chosen_name
        .and_then(|nm| find_perm_by_alias_or_name(state, Some(player), nm))
        .filter(|oid| state.permanents.get(oid).is_some_and(|p| p.is_creature))
        .or_else(|| {
            state
                .permanents
                .values()
                .filter(|p| p.controller == player && p.is_creature)
                .map(|p| p.object_id)
                .min_by_key(|id| id.0)
        });
    if let Some(oid) = target {
        move_perm_to_zone(state, oid, ZoneKind::Graveyard, None);
        return true;
    }
    false
}

/// Applies CR 701.17 creature edicts and single-target graveyard-to-hand /
/// graveyard-to-battlefield return clauses.
fn exec_edict_and_gy_return(
    clause: &str,
    controller: PlayerId,
    opp: PlayerId,
    players: &[PlayerId],
    target_card: Option<&str>,
    ctx: &mut EdictAndGyCtx<'_>,
) {
    if clause.contains("each player sacrifices a creature") {
        for &p in players {
            let _ = sacrifice_one_creature_for_player(p, ctx.state, None);
        }
    } else if clause.contains("each opponent sacrifices a creature") {
        for &p in players {
            if p != controller {
                let _ = sacrifice_one_creature_for_player(p, ctx.state, None);
            }
        }
    } else if clause.contains("target opponent sacrifices a creature")
        || clause.contains("target player sacrifices a creature")
    {
        let _ = sacrifice_one_creature_for_player(opp, ctx.state, None);
    }

    let is_action = clause.contains("return ") || clause.contains("put ");
    let to_hand = is_action
        && (clause.contains("from your graveyard to your hand")
            || (clause.contains("from a graveyard") && clause.contains("to your hand")));
    let to_bf = is_action
        && (clause.contains("from your graveyard onto the battlefield")
            || (clause.contains("from a graveyard") && clause.contains("onto the battlefield")));
    if !to_hand && !to_bf {
        return;
    }
    let clean_target = target_card.map(|raw| {
        strip_card_tag(raw.split('^').next().unwrap_or(raw))
            .trim()
            .to_ascii_lowercase()
    });
    let want_creature = clause.contains("creature card");
    let gy_owners: Vec<PlayerId> = if clause.contains("from a graveyard") {
        vec![controller, opp]
    } else {
        vec![controller]
    };
    let mut found: Option<(PlayerId, ObjectId, String)> = None;
    for owner in gy_owners {
        let gy_id = zone_key(ZoneKind::Graveyard, Some(owner));
        let hit = ctx.state.zones.get(&gy_id).and_then(|z| {
            z.objects().iter().rev().copied().find_map(|oid| {
                let nm = ctx.obj_names.get(&oid)?;
                let lo = strip_card_tag(nm).trim().to_ascii_lowercase();
                let matches = if let Some(ref want) = clean_target {
                    lo == *want
                } else if want_creature {
                    lookup_card_hydrated(nm, ctx.hydration).is_some_and(|s| s.is_creature())
                } else {
                    true
                };
                matches.then(|| (owner, oid, nm.clone()))
            })
        });
        if hit.is_some() {
            found = hit;
            break;
        }
    }
    let Some((src_owner, gy_oid, card_name)) = found else {
        return;
    };
    let gy_id = zone_key(ZoneKind::Graveyard, Some(src_owner));
    if let Some(gy) = ctx.state.zones.get_mut(&gy_id) {
        let _ = gy.remove(gy_oid);
    }
    if to_hand {
        ensure_zone(ctx.state, ZoneKind::Hand, Some(controller)).push_top(gy_oid);
    } else {
        let sp = lookup_card_hydrated(&card_name, ctx.hydration);
        let (power, toughness, is_creature) = match sp.as_deref() {
            Some(s) => (s.power, s.toughness, s.is_creature()),
            None => (0, 0, false),
        };
        if let Some(s) = sp {
            let _ = ctx
                .obj_keywords
                .insert(gy_oid, s.keywords.iter().copied().collect());
            let _ = ctx
                .obj_keyword_names
                .insert(gy_oid, s.keyword_names.clone());
            let _ = ctx.obj_ext_keywords.insert(gy_oid, s.ext_keywords);
        }
        ensure_zone(ctx.state, ZoneKind::Battlefield, Some(controller)).push_top(gy_oid);
        let _ = ctx.state.permanents.insert(
            gy_oid,
            PermanentState {
                object_id: gy_oid,
                card_def_id: CardDefId::new(&card_name),
                controller,
                owner: src_owner,
                tapped_state: if clause.contains("tapped") {
                    TapState::Tapped
                } else {
                    TapState::Untapped
                },
                counters: BTreeMap::new(),
                power,
                toughness,
                marked_damage: 0,
                is_creature,
            },
        );
    }
}

/// Applies CR 122.1a `"put <N> +1/+1 (or -1/-1) counter(s) on ..."` clauses.
fn exec_put_counters(
    clause: &str,
    controller: PlayerId,
    target_perm: Option<ObjectId>,
    self_oid: Option<ObjectId>,
    state: &mut GameState,
) -> bool {
    let mut applied = false;
    for rest in clause.split("put ").skip(1) {
        let mut toks = rest.split_whitespace();
        let (Some(n_tok), Some(ck_tok)) = (toks.next(), toks.next()) else {
            continue;
        };
        let Some(n) = parse_word_count(n_tok)
            .and_then(|v| u32::try_from(v).ok())
            .filter(|&v| v > 0 && v <= 20)
        else {
            continue;
        };
        let ck = match ck_tok {
            "+1/+1" => CounterKind::PlusOnePlusOne,
            "-1/-1" => CounterKind::MinusOneMinusOne,
            _ => continue,
        };
        let after = rest.split('.').next().unwrap_or(rest);
        if after.contains("on each other creature you control") {
            let team: Vec<ObjectId> = state
                .permanents
                .values()
                .filter(|p| {
                    p.controller == controller && p.is_creature && Some(p.object_id) != self_oid
                })
                .map(|p| p.object_id)
                .collect();
            for tid in team {
                if let Some(perm) = state.permanents.get_mut(&tid) {
                    let c = perm.counters.entry(ck).or_insert(0);
                    *c = c.saturating_add(n);
                    applied = true;
                }
            }
        } else if after.contains("on each creature you control") {
            let team: Vec<ObjectId> = state
                .permanents
                .values()
                .filter(|p| p.controller == controller && p.is_creature)
                .map(|p| p.object_id)
                .collect();
            for tid in team {
                if let Some(perm) = state.permanents.get_mut(&tid) {
                    let c = perm.counters.entry(ck).or_insert(0);
                    *c = c.saturating_add(n);
                    applied = true;
                }
            }
        } else if after.contains("on each creature") {
            let all_c: Vec<ObjectId> = state
                .permanents
                .values()
                .filter(|p| p.is_creature)
                .map(|p| p.object_id)
                .collect();
            for tid in all_c {
                if let Some(perm) = state.permanents.get_mut(&tid) {
                    let c = perm.counters.entry(ck).or_insert(0);
                    *c = c.saturating_add(n);
                    applied = true;
                }
            }
        } else if after.contains("on target")
            && let Some(oid) = target_perm
            && let Some(perm) = state.permanents.get_mut(&oid)
        {
            let c = perm.counters.entry(ck).or_insert(0);
            *c = c.saturating_add(n);
            applied = true;
        } else if (after.contains("on {this}")
            || after.contains("on this creature")
            || after.contains("on it"))
            && let Some(oid) = self_oid
            && let Some(perm) = state.permanents.get_mut(&oid)
        {
            let c = perm.counters.entry(ck).or_insert(0);
            *c = c.saturating_add(n);
            applied = true;
        }
    }
    applied
}

struct ProliferateCtx<'a> {
    state: &'a mut GameState,
    obj_named_counters: &'a mut BTreeMap<ObjectId, BTreeMap<String, u32>>,
    player_energy: &'a mut BTreeMap<PlayerId, u32>,
    player_rad: &'a mut BTreeMap<PlayerId, u32>,
    player_experience: &'a mut BTreeMap<PlayerId, u32>,
}

/// Applies CR 701.27 Proliferate across permanents and players that already
/// hold at least one counter of a given kind.
fn exec_proliferate(ctx: &mut ProliferateCtx<'_>) {
    let live_ids: BTreeSet<ObjectId> = ctx.state.permanents.keys().copied().collect();
    for perm in ctx.state.permanents.values_mut() {
        for cnt in perm.counters.values_mut() {
            if *cnt > 0 {
                *cnt = cnt.saturating_add(1);
            }
        }
    }
    for (oid, cmap) in ctx.obj_named_counters.iter_mut() {
        if live_ids.contains(oid) {
            for cnt in cmap.values_mut() {
                if *cnt > 0 {
                    *cnt = cnt.saturating_add(1);
                }
            }
        }
    }
    for ps in ctx.state.players.values_mut() {
        if ps.poison_counters > 0 {
            ps.poison_counters = ps.poison_counters.saturating_add(1);
        }
    }
    for map in [
        &mut *ctx.player_energy,
        &mut *ctx.player_rad,
        &mut *ctx.player_experience,
    ] {
        for v in map.values_mut() {
            if *v > 0 {
                *v = v.saturating_add(1);
            }
        }
    }
}

/// Applies `"double the number of each kind of counter on ..."` clauses.
fn exec_double_counters(
    clause: &str,
    controller: PlayerId,
    target_perm: Option<ObjectId>,
    state: &mut GameState,
    obj_named_counters: &mut BTreeMap<ObjectId, BTreeMap<String, u32>>,
) {
    if !clause.contains("double the number of") || !clause.contains("counter") {
        return;
    }
    let targets: Vec<ObjectId> = if clause.contains("each permanent you control")
        || (clause.contains("any number of target permanents") && target_perm.is_none())
    {
        state
            .permanents
            .values()
            .filter(|p| p.controller == controller)
            .map(|p| p.object_id)
            .collect()
    } else if clause.contains("each creature you control") {
        state
            .permanents
            .values()
            .filter(|p| p.controller == controller && p.is_creature)
            .map(|p| p.object_id)
            .collect()
    } else if let Some(oid) = target_perm {
        vec![oid]
    } else {
        Vec::new()
    };
    let skip_minus_on_own =
        clause.contains("any number of target permanents") && target_perm.is_none();
    for oid in targets {
        if let Some(perm) = state.permanents.get_mut(&oid) {
            for (ck, cnt) in &mut perm.counters {
                if skip_minus_on_own && *ck == CounterKind::MinusOneMinusOne {
                    continue;
                }
                *cnt = cnt.saturating_mul(2);
            }
        }
        if let Some(cmap) = obj_named_counters.get_mut(&oid) {
            for cnt in cmap.values_mut() {
                *cnt = cnt.saturating_mul(2);
            }
        }
    }
}

/// Applies symmetric destroy / exile / bounce sweeper clauses.
fn exec_sweepers_clause(
    clause: &str,
    hydration: &BTreeMap<String, OracleHydration>,
    state: &mut GameState,
) {
    if clause.contains("destroy all nonland permanents") {
        let victims: Vec<ObjectId> = state
            .permanents
            .values()
            .filter(|p| {
                !lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                    .is_some_and(|sp| sp.is_land())
            })
            .map(|p| p.object_id)
            .collect();
        for oid in victims {
            move_perm_to_zone(state, oid, ZoneKind::Graveyard, None);
        }
    } else if clause.contains("destroy all creatures") {
        let victims: Vec<ObjectId> = state
            .permanents
            .values()
            .filter(|p| p.is_creature)
            .map(|p| p.object_id)
            .collect();
        for oid in victims {
            move_perm_to_zone(state, oid, ZoneKind::Graveyard, None);
        }
    }
    if clause.contains("exile all nonland permanents") {
        let victims: Vec<ObjectId> = state
            .permanents
            .values()
            .filter(|p| {
                !lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                    .is_some_and(|sp| sp.is_land())
            })
            .map(|p| p.object_id)
            .collect();
        for oid in victims {
            move_perm_to_zone(state, oid, ZoneKind::Exile, None);
        }
    } else if clause.contains("exile all creatures") {
        let victims: Vec<ObjectId> = state
            .permanents
            .values()
            .filter(|p| p.is_creature)
            .map(|p| p.object_id)
            .collect();
        for oid in victims {
            move_perm_to_zone(state, oid, ZoneKind::Exile, None);
        }
    }
    if clause.contains("return all nonland permanents to their owners' hands") {
        let victims: Vec<ObjectId> = state
            .permanents
            .values()
            .filter(|p| {
                !lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                    .is_some_and(|sp| sp.is_land())
            })
            .map(|p| p.object_id)
            .collect();
        for oid in victims {
            move_perm_to_zone(state, oid, ZoneKind::Hand, None);
        }
    } else if clause.contains("return all creatures to their owners' hands") {
        let victims: Vec<ObjectId> = state
            .permanents
            .values()
            .filter(|p| p.is_creature)
            .map(|p| p.object_id)
            .collect();
        for oid in victims {
            move_perm_to_zone(state, oid, ZoneKind::Hand, None);
        }
    }
}

/// Resolves CR 700.2 `"Choose one"` modal spells by selecting the 1-indexed
/// branch chosen via `setModeChoice`, falling back to full oracle text.
fn resolve_modal_oracle(oracle_text: &str, mode_opt: Option<&str>) -> String {
    let Some(mode_raw) = mode_opt else {
        return oracle_text.to_owned();
    };
    let mode_idx = mode_raw
        .trim()
        .trim_start_matches("mode ")
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=10).contains(n));
    let Some(idx) = mode_idx else {
        return oracle_text.to_owned();
    };
    let lo = oracle_text.to_ascii_lowercase();
    if lo.contains("choose one or more") {
        return oracle_text.to_owned();
    }
    let Some(pos) = lo.find("choose one") else {
        return oracle_text.to_owned();
    };
    let after = &oracle_text[pos + 10..];
    let body = after
        .trim_start()
        .trim_start_matches("--")
        .trim_start_matches(['-', ':', '.', ' ']);
    let mut modes: Vec<&str> = if body.contains('\n') {
        body.lines()
            .map(|l| l.trim().trim_start_matches(['*', '-', ' ']).trim())
            .filter(|l| !l.is_empty())
            .collect()
    } else if body.contains(" - ") {
        body.split(" - ")
            .map(|s| s.trim().trim_end_matches(';').trim())
            .filter(|s| !s.is_empty())
            .collect()
    } else {
        body.split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect()
    };
    if modes.len() < 2 {
        modes = body
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
    }
    modes
        .get(idx - 1)
        .map_or_else(|| oracle_text.to_owned(), |&m| m.to_owned())
}

struct TriggerExecCtx<'a> {
    next_oid: &'a mut u64,
    state: &'a mut GameState,
    obj_names: &'a mut BTreeMap<ObjectId, String>,
    obj_owners: &'a mut BTreeMap<ObjectId, PlayerId>,
    obj_is_token: &'a mut BTreeSet<ObjectId>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
}

fn exec_trigger_clause_effects(
    clause: &str,
    source_oid: ObjectId,
    controller: PlayerId,
    opp: PlayerId,
    players: &[PlayerId],
    ctx: &mut TriggerExecCtx<'_>,
) {
    let before_trig_fp = crate::synth_ir_bridge::state_fingerprint(
        ctx.state,
        ctx.obj_keyword_names,
        ctx.obj_ext_keywords,
    );
    let mut trig_drew_cards = false;
    if let Some(draw_n) = parse_draw_count(clause) {
        trig_drew_cards = true;
        let lib_id = zone_key(ZoneKind::Library, Some(controller));
        for _ in 0..draw_n {
            if let Some(drawn) = ctx
                .state
                .zones
                .get_mut(&lib_id)
                .and_then(ZoneContents::pop_top)
            {
                ensure_zone(ctx.state, ZoneKind::Hand, Some(controller)).push_top(drawn);
            }
        }
    }
    if let Some(gain) = parse_gain_life(clause)
        && let Some(ps) = ctx.state.players.get_mut(&controller)
    {
        ps.life = ps.life.saturating_add(gain);
    }
    if let Some(loss) = parse_lose_life(clause) {
        if clause.contains("each opponent loses") {
            for &p in players {
                if p != controller
                    && let Some(ps) = ctx.state.players.get_mut(&p)
                {
                    ps.life = ps.life.saturating_sub(loss);
                }
            }
        } else if clause.contains("you lose")
            && let Some(ps) = ctx.state.players.get_mut(&controller)
        {
            ps.life = ps.life.saturating_sub(loss);
        } else if (clause.contains("target opponent loses")
            || clause.contains("target player loses"))
            && let Some(ps) = ctx.state.players.get_mut(&opp)
        {
            ps.life = ps.life.saturating_sub(loss);
        }
    }
    if let Some(dmg) = parse_ping_damage(clause)
        && clause.contains("each opponent")
    {
        let dmg_i = i32::try_from(dmg).unwrap_or(i32::MAX);
        for &p in players {
            if p != controller
                && let Some(ps) = ctx.state.players.get_mut(&p)
            {
                ps.life = ps.life.saturating_sub(dmg_i);
            }
        }
    }
    let token_specs = parse_token_creations(clause);
    if !token_specs.is_empty() {
        spawn_tokens(
            &token_specs,
            controller,
            &mut TokenSpawnCtx {
                next_oid: ctx.next_oid,
                state: ctx.state,
                obj_names: ctx.obj_names,
                obj_owners: ctx.obj_owners,
                obj_is_token: ctx.obj_is_token,
                obj_keywords: ctx.obj_keywords,
                obj_keyword_names: ctx.obj_keyword_names,
                obj_ext_keywords: ctx.obj_ext_keywords,
            },
        );
    }
    let _ = exec_put_counters(clause, controller, None, Some(source_oid), ctx.state);
    if !trig_drew_cards
        && crate::synth_ir_bridge::state_fingerprint(
            ctx.state,
            ctx.obj_keyword_names,
            ctx.obj_ext_keywords,
        ) == before_trig_fp
    {
        let params = crate::synth_ir_bridge::SynthTargetParams {
            controller,
            opp,
            players,
            source_oid: Some(source_oid),
            target_player: None,
            target_perm: None,
            target_card: None,
        };
        let mut sctx = crate::synth_ir_bridge::SynthExecCtx {
            next_oid: ctx.next_oid,
            state: ctx.state,
            obj_names: ctx.obj_names,
            obj_owners: ctx.obj_owners,
            obj_is_token: ctx.obj_is_token,
            obj_keywords: ctx.obj_keywords,
            obj_keyword_names: ctx.obj_keyword_names,
            obj_ext_keywords: ctx.obj_ext_keywords,
            eot_pt_deltas: None,
        };
        let _ = crate::synth_ir_bridge::execute_trigger_ir_fallback(clause, &params, &mut sctx);
    }
}

fn extract_triggered_clause<'a>(norm_oracle: &'a str, marker: &str) -> Option<&'a str> {
    let idx = norm_oracle.find(marker)?;
    let rest = &norm_oracle[idx + marker.len()..];
    let after = rest.split_once(',').map_or(rest, |(_, rhs)| rhs);
    let end = after.find(['.', '\n']).unwrap_or(after.len());
    let seg = after[..end].trim();
    if seg.is_empty()
        || seg.starts_with("if ")
        || seg.starts_with("unless ")
        || seg.starts_with("you may ")
        || seg.contains("you may ")
        || seg.contains("unless you")
        || seg.contains("otherwise")
    {
        return None;
    }
    Some(seg)
}

/// Fires CR 503.1 upkeep triggers (`at the beginning of your/each upkeep`).
fn fire_upkeep_triggers(
    turn_owners: &[PlayerId],
    players: &[PlayerId],
    hydration: &BTreeMap<String, OracleHydration>,
    ctx: &mut TriggerExecCtx<'_>,
) {
    for &turn_owner in turn_owners {
        let triggers: Vec<(ObjectId, PlayerId, String)> = ctx
            .state
            .permanents
            .values()
            .filter_map(|p| {
                let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
                let lo = sp.oracle_text.to_ascii_lowercase();
                let seg = if p.controller == turn_owner {
                    extract_triggered_clause(&lo, "at the beginning of your upkeep").or_else(|| {
                        extract_triggered_clause(&lo, "at the beginning of each upkeep")
                    })
                } else {
                    extract_triggered_clause(&lo, "at the beginning of each upkeep")
                }?;
                Some((p.object_id, p.controller, seg.to_owned()))
            })
            .collect();
        for (src_oid, ctrl, clause) in triggers {
            let opp = default_opponent(players, ctrl);
            exec_trigger_clause_effects(&clause, src_oid, ctrl, opp, players, ctx);
        }
    }
}

/// Fires ETB watcher triggers (`whenever a/another creature enters ...`).
fn fire_creature_etb_watcher_triggers(
    entering_oid: ObjectId,
    entering_ctrl: PlayerId,
    players: &[PlayerId],
    hydration: &BTreeMap<String, OracleHydration>,
    ctx: &mut TriggerExecCtx<'_>,
) {
    let watchers: Vec<(ObjectId, PlayerId, String)> = ctx
        .state
        .permanents
        .values()
        .filter(|p| p.object_id != entering_oid)
        .filter_map(|p| {
            let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
            let lo = sp.oracle_text.to_ascii_lowercase();
            let seg = if p.controller == entering_ctrl {
                extract_triggered_clause(&lo, "whenever another creature you control enters")
                    .or_else(|| {
                        extract_triggered_clause(&lo, "whenever a creature you control enters")
                    })
                    .or_else(|| extract_triggered_clause(&lo, "whenever another creature enters"))
                    .or_else(|| extract_triggered_clause(&lo, "whenever a creature enters"))
            } else {
                extract_triggered_clause(&lo, "whenever another creature enters")
                    .or_else(|| extract_triggered_clause(&lo, "whenever a creature enters"))
            }?;
            Some((p.object_id, p.controller, seg.to_owned()))
        })
        .collect();
    for (src_oid, ctrl, clause) in watchers {
        let opp = default_opponent(players, ctrl);
        exec_trigger_clause_effects(&clause, src_oid, ctrl, opp, players, ctx);
    }
}

/// Fires self and watcher dies triggers when a creature moves to a graveyard.
fn fire_dies_triggers(
    dying_oid: ObjectId,
    dying_ctrl: PlayerId,
    dying_name: &str,
    dying_oracle: &str,
    players: &[PlayerId],
    hydration: &BTreeMap<String, OracleHydration>,
    ctx: &mut TriggerExecCtx<'_>,
) {
    let lo_self = dying_oracle.to_ascii_lowercase();
    let named_marker = format!(
        "when {} dies",
        strip_card_tag(dying_name).trim().to_ascii_lowercase()
    );
    let mut self_dies_fired = false;
    if let Some(seg) = extract_triggered_clause(&lo_self, "when this creature dies")
        .or_else(|| extract_triggered_clause(&lo_self, "when {this} dies"))
        .or_else(|| extract_triggered_clause(&lo_self, &named_marker))
    {
        let opp = default_opponent(players, dying_ctrl);
        exec_trigger_clause_effects(seg, dying_oid, dying_ctrl, opp, players, ctx);
        self_dies_fired = true;
    }
    if !self_dies_fired && !dying_oracle.trim().is_empty() {
        let opp = default_opponent(players, dying_ctrl);
        let params = crate::synth_ir_bridge::SynthTargetParams {
            controller: dying_ctrl,
            opp,
            players,
            source_oid: Some(dying_oid),
            target_player: None,
            target_perm: None,
            target_card: None,
        };
        let mut sctx = crate::synth_ir_bridge::SynthExecCtx {
            next_oid: ctx.next_oid,
            state: ctx.state,
            obj_names: ctx.obj_names,
            obj_owners: ctx.obj_owners,
            obj_is_token: ctx.obj_is_token,
            obj_keywords: ctx.obj_keywords,
            obj_keyword_names: ctx.obj_keyword_names,
            obj_ext_keywords: ctx.obj_ext_keywords,
            eot_pt_deltas: None,
        };
        let _ = crate::synth_ir_bridge::execute_ltb_triggers_ir(
            strip_card_tag(dying_name).trim(),
            "",
            dying_oracle,
            &params,
            &mut sctx,
        );
    }
    let watchers: Vec<(ObjectId, PlayerId, String)> = ctx
        .state
        .permanents
        .values()
        .filter(|p| p.object_id != dying_oid)
        .filter_map(|p| {
            let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
            let lo = sp.oracle_text.to_ascii_lowercase();
            let seg = if p.controller == dying_ctrl {
                extract_triggered_clause(&lo, "whenever another creature you control dies")
                    .or_else(|| {
                        extract_triggered_clause(&lo, "whenever a creature you control dies")
                    })
                    .or_else(|| extract_triggered_clause(&lo, "whenever another creature dies"))
                    .or_else(|| extract_triggered_clause(&lo, "whenever a creature dies"))
            } else {
                extract_triggered_clause(&lo, "whenever another creature dies")
                    .or_else(|| extract_triggered_clause(&lo, "whenever a creature dies"))
            }?;
            Some((p.object_id, p.controller, seg.to_owned()))
        })
        .collect();
    for (src_oid, ctrl, clause) in watchers {
        let opp = default_opponent(players, ctrl);
        exec_trigger_clause_effects(&clause, src_oid, ctrl, opp, players, ctx);
    }
}

/// Fires CR 601.2i cast triggers (`whenever you cast ...`).
fn fire_cast_triggers(
    caster: PlayerId,
    spec: &ResolvedCardSpec,
    players: &[PlayerId],
    hydration: &BTreeMap<String, OracleHydration>,
    ctx: &mut TriggerExecCtx<'_>,
) {
    let is_inst_sorc = spec.is_instant_or_sorcery();
    let is_creature = spec.is_creature();
    let is_artifact = spec.card_types.contains(&CardType::Artifact);
    let is_enchantment = spec.card_types.contains(&CardType::Enchantment);
    let watchers: Vec<(ObjectId, PlayerId, String)> = ctx
        .state
        .permanents
        .values()
        .filter(|p| p.controller == caster)
        .filter_map(|p| {
            let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
            let lo = sp.oracle_text.to_ascii_lowercase();
            let seg = extract_triggered_clause(&lo, "whenever you cast a spell")
                .or_else(|| {
                    (is_inst_sorc)
                        .then(|| {
                            extract_triggered_clause(&lo, "whenever you cast an instant or sorcery")
                        })
                        .flatten()
                })
                .or_else(|| {
                    (!is_creature)
                        .then(|| {
                            extract_triggered_clause(&lo, "whenever you cast a noncreature spell")
                        })
                        .flatten()
                })
                .or_else(|| {
                    is_creature
                        .then(|| {
                            extract_triggered_clause(&lo, "whenever you cast a creature spell")
                        })
                        .flatten()
                })
                .or_else(|| {
                    is_artifact
                        .then(|| {
                            extract_triggered_clause(&lo, "whenever you cast an artifact spell")
                        })
                        .flatten()
                })
                .or_else(|| {
                    is_enchantment
                        .then(|| {
                            extract_triggered_clause(&lo, "whenever you cast an enchantment spell")
                        })
                        .flatten()
                })?;
            Some((p.object_id, p.controller, seg.to_owned()))
        })
        .collect();
    for (src_oid, ctrl, clause) in watchers {
        let opp = default_opponent(players, ctrl);
        exec_trigger_clause_effects(&clause, src_oid, ctrl, opp, players, ctx);
    }
}

/// Applies CR 701.12 Fight (`fights target creature` / `fight target creature`):
/// each creature deals damage equal to its effective power to the other.
fn exec_fight(
    clause: &str,
    controller: PlayerId,
    opp: PlayerId,
    target_perm: Option<ObjectId>,
    raw_target: Option<&str>,
    state: &mut GameState,
) {
    if !(clause.contains("fights target") || clause.contains("fight target")) {
        return;
    }
    let mut ids: Vec<ObjectId> = Vec::new();
    if let Some(raw) = raw_target
        && raw.contains('^')
    {
        for part in raw.split('^') {
            let clean = part.trim().to_ascii_lowercase();
            if let Some(oid) = find_perm_by_alias_or_name(state, Some(controller), &clean)
                .or_else(|| find_perm_by_alias_or_name(state, Some(opp), &clean))
                && !ids.contains(&oid)
            {
                ids.push(oid);
            }
        }
    }
    if ids.len() < 2
        && let Some(t1) = target_perm
    {
        let partner = state
            .permanents
            .get(&t1)
            .map(|p| p.controller)
            .and_then(|t1_ctrl| {
                let want_ctrl = if t1_ctrl == controller {
                    opp
                } else {
                    controller
                };
                state
                    .permanents
                    .values()
                    .find(|p| p.controller == want_ctrl && p.is_creature && p.object_id != t1)
                    .map(|p| p.object_id)
            });
        if let Some(t2) = partner {
            ids = vec![t1, t2];
        }
    }
    if ids.len() >= 2 {
        let a = ids[0];
        let b = ids[1];
        let (pa, pb) = (
            state.permanents.get(&a).map_or(0, |p| {
                u32::try_from(p.effective_power().max(0)).unwrap_or(0)
            }),
            state.permanents.get(&b).map_or(0, |p| {
                u32::try_from(p.effective_power().max(0)).unwrap_or(0)
            }),
        );
        if let Some(perm_a) = state.permanents.get_mut(&a) {
            perm_a.marked_damage = perm_a.marked_damage.saturating_add(pb);
        }
        if let Some(perm_b) = state.permanents.get_mut(&b) {
            perm_b.marked_damage = perm_b.marked_damage.saturating_add(pa);
        }
    }
}

fn parse_cost_less_amount(clause: &str, marker: &str) -> Option<u32> {
    let idx = clause.find(marker)?;
    let rest = &clause[idx + marker.len()..];
    let inner = rest.strip_prefix('{')?.split('}').next()?;
    inner.parse::<u32>().ok().filter(|&n| n > 0 && n <= 10)
}

/// Computes CR 601.2f generic mana cost reduction from static permanents
/// controlled by `controller` (`spells you cast cost {N} less`).
fn static_spell_cost_reduction(
    controller: PlayerId,
    spec: &ResolvedCardSpec,
    state: &GameState,
    hydration: &BTreeMap<String, OracleHydration>,
) -> u32 {
    let is_inst_sorc = spec.is_instant_or_sorcery();
    let is_creature = spec.is_creature();
    let is_artifact = spec.card_types.contains(&CardType::Artifact);
    let is_enchantment = spec.card_types.contains(&CardType::Enchantment);
    let mut total = 0u32;
    // CR 702.41: Affinity for artifacts reduces generic cost by controlled artifacts.
    if spec
        .oracle_text
        .to_ascii_lowercase()
        .contains("affinity for artifacts")
    {
        let art_count = state
            .permanents
            .values()
            .filter(|p| {
                p.controller == controller
                    && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                        .is_some_and(|sp| sp.card_types.contains(&CardType::Artifact))
            })
            .count();
        total = total.saturating_add(u32::try_from(art_count).unwrap_or(u32::MAX));
    }
    for p in state.permanents.values() {
        if p.controller != controller {
            continue;
        }
        let Some(sp) = lookup_card_hydrated(p.card_def_id.as_str(), hydration) else {
            continue;
        };
        let lo = sp.oracle_text.to_ascii_lowercase();
        if !lo.contains("spells you cast cost ") {
            continue;
        }
        if is_inst_sorc
            && let Some(n) =
                parse_cost_less_amount(&lo, "instant and sorcery spells you cast cost ")
        {
            total = total.saturating_add(n);
        }
        if !is_creature
            && let Some(n) = parse_cost_less_amount(&lo, "noncreature spells you cast cost ")
        {
            total = total.saturating_add(n);
        }
        if is_creature
            && let Some(n) = parse_cost_less_amount(&lo, "creature spells you cast cost ")
        {
            total = total.saturating_add(n);
        }
        if is_artifact
            && let Some(n) = parse_cost_less_amount(&lo, "artifact spells you cast cost ")
        {
            total = total.saturating_add(n);
        }
        if is_enchantment
            && let Some(n) = parse_cost_less_amount(&lo, "enchantment spells you cast cost ")
        {
            total = total.saturating_add(n);
        }
        if let Some(n) = parse_cost_less_amount(&lo, "spells you cast cost ")
            && !lo.contains("creature spells you cast cost ")
            && !lo.contains("noncreature spells you cast cost ")
            && !lo.contains("instant and sorcery spells you cast cost ")
            && !lo.contains("artifact spells you cast cost ")
            && !lo.contains("enchantment spells you cast cost ")
        {
            total = total.saturating_add(n);
        }
    }
    total
}

/// Checks CR 101.2 / CR 601.2 static casting restrictions imposed by permanents on the battlefield.
/// Returns `Some(reason)` when `caster` may not cast a spell with `mana_value` on `turn`.
fn static_cast_blocked_reason(
    caster: PlayerId,
    mana_value: u32,
    turn: u32,
    is_casters_turn: bool,
    spells_cast_this_turn: &BTreeMap<(PlayerId, u32), u32>,
    state: &GameState,
    hydration: &BTreeMap<String, OracleHydration>,
) -> Option<&'static str> {
    let cast_count = spells_cast_this_turn
        .get(&(caster, turn))
        .copied()
        .unwrap_or(0);
    for p in state.permanents.values() {
        let Some(sp) = lookup_card_hydrated(p.card_def_id.as_str(), hydration) else {
            continue;
        };
        let lo = sp.oracle_text.to_ascii_lowercase();
        if cast_count >= 1
            && (lo.contains("each player can't cast more than one spell each turn")
                || lo.contains("players can't cast more than one spell each turn"))
        {
            return Some("rule_of_law");
        }
        if p.controller != caster {
            if mana_value.is_multiple_of(2)
                && (lo.contains("can't cast spells with even mana value")
                    || lo.contains("can't cast spells with even converted mana cost"))
            {
                return Some("cant_cast_even_mv");
            }
            if !mana_value.is_multiple_of(2)
                && (lo.contains("can't cast spells with odd mana value")
                    || lo.contains("can't cast spells with odd converted mana cost"))
            {
                return Some("cant_cast_odd_mv");
            }
            if !is_casters_turn && lo.contains("opponents can't cast spells during your turn") {
                return Some("cant_cast_opponents_turn");
            }
        }
    }
    None
}

/// Strips solved-gated Case text (`Solved -` / `Solved em-dash`) whose solve state is untracked.
fn active_unsolved_oracle_text(oracle_lo: &str) -> &str {
    let a = oracle_lo.split("solved -").next().unwrap_or(oracle_lo);
    a.split("solved \u{2014}").next().unwrap_or(a)
}

/// Checks CR 601.3b / CR 307.5 static flash-grant permissions on permanents `controller` controls.
/// Ignores activated (`:`) abilities, triggered clauses, solved-gated Case text, and unmodeled qualifiers.
fn perm_grants_flash_for_spell(
    controller: PlayerId,
    query_sp: Option<&ResolvedCardSpec>,
    state: &GameState,
    hydration: &BTreeMap<String, OracleHydration>,
) -> bool {
    state.permanents.values().any(|p| {
        if p.controller != controller {
            return false;
        }
        let Some(sp) = lookup_card_hydrated(p.card_def_id.as_str(), hydration) else {
            return false;
        };
        let lo = sp.oracle_text.to_ascii_lowercase();
        let active_text = active_unsolved_oracle_text(&lo);
        active_text.split(['.', '\n']).any(|raw_clause| {
            let c = raw_clause.trim();
            if c.is_empty()
                || c.contains(':')
                || c.starts_with("when ")
                || c.starts_with("whenever ")
                || c.contains("with mana value")
                || c.contains("by paying")
            {
                return false;
            }
            if c.contains("you may cast spells as though they had flash") {
                true
            } else if let Some(q) = query_sp {
                if c.contains("you may cast green creature spells as though they had flash") {
                    q.is_creature() && q.color_identity.contains(Color::Green)
                } else if c.contains("you may cast creature spells as though they had flash") {
                    q.is_creature()
                } else if c.contains("you may cast sorcery spells as though they had flash") {
                    q.card_types.contains(&CardType::Sorcery)
                } else if c.contains("you may cast noncreature spells as though they had flash") {
                    !q.is_creature()
                } else if c.contains("you may cast artifact spells as though they had flash") {
                    q.card_types.contains(&CardType::Artifact)
                } else {
                    false
                }
            } else {
                false
            }
        })
    })
}

/// Checks whether a player controls a permanent allowing casting spells/playing lands from
/// the top of their library or playing/casting permanent cards from their graveyard.
fn static_zone_cast_perms(
    controller: PlayerId,
    state: &GameState,
    hydration: &BTreeMap<String, OracleHydration>,
) -> (bool, bool, bool, bool, bool) {
    let mut lands_from_top = false;
    let mut spells_from_top = false;
    let mut lands_from_gy = false;
    let mut perms_from_gy = false;
    let mut free_once_per_turn = false;
    for p in state.permanents.values() {
        if p.controller != controller {
            continue;
        }
        let Some(sp) = lookup_card_hydrated(p.card_def_id.as_str(), hydration) else {
            continue;
        };
        let lo = sp.oracle_text.to_ascii_lowercase();
        let active_text = active_unsolved_oracle_text(&lo);
        for raw_clause in active_text.split(['.', '\n']) {
            let c = raw_clause.trim();
            if c.is_empty()
                || c.contains(':')
                || c.starts_with("when ")
                || c.starts_with("whenever ")
            {
                continue;
            }
            if c.contains("play lands and cast spells from the top of your library") {
                lands_from_top = true;
                spells_from_top = true;
            } else {
                if c.contains("play lands from the top of your library") {
                    lands_from_top = true;
                }
                if c.contains("cast spells from the top of your library")
                    || c.contains("cast a spell from your hand or the top of your library")
                {
                    spells_from_top = true;
                }
            }
            if c.contains("play lands from your graveyard") {
                lands_from_gy = true;
            }
            if (c.contains("cast permanent spells") || c.contains("play up to one permanent card"))
                && c.contains("from your graveyard")
            {
                perms_from_gy = true;
                if c.contains("play up to one permanent card") {
                    lands_from_gy = true;
                }
            }
            if c.contains("without paying its mana cost")
                && c.contains("once during each of your turns")
            {
                free_once_per_turn = true;
            }
        }
    }
    (
        lands_from_top,
        spells_from_top,
        lands_from_gy,
        perms_from_gy,
        free_once_per_turn,
    )
}

/// Applies CR 601.2d divided damage or `+1/+1` counter distribution from
/// `addTargetAmount` entries.
fn exec_divided_amounts(
    clause: &str,
    controller: PlayerId,
    opp: PlayerId,
    amounts: &[(String, u32)],
    state: &mut GameState,
) -> bool {
    if amounts.is_empty() {
        // AI fallback for "distribute <N> +1/+1 counters among ..." when no
        // explicit `addTargetAmount` entries are scripted (CR 601.2d).
        if clause.contains("+1/+1 counter")
            && let Some((_, rest)) = clause.split_once("distribute ")
            && let Some(n_tok) = rest.split_whitespace().next()
            && let Some(n) = parse_word_count(n_tok)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0 && v <= 20)
            && let Some(best_oid) = state
                .permanents
                .values()
                .filter(|p| p.controller == controller && p.is_creature)
                .min_by_key(|p| p.object_id.0)
                .map(|p| p.object_id)
            && let Some(perm) = state.permanents.get_mut(&best_oid)
        {
            let entry = perm
                .counters
                .entry(CounterKind::PlusOnePlusOne)
                .or_insert(0);
            *entry = entry.saturating_add(n);
            return true;
        }
        return false;
    }
    if clause.contains("damage") && clause.contains("divided as you choose") {
        let mut applied = false;
        for (tgt, amt) in amounts {
            if let Some(seat) = ExecSeat::parse(tgt) {
                if let Some(ps) = state.players.get_mut(&seat.to_player_id()) {
                    ps.life = ps
                        .life
                        .saturating_sub(i32::try_from(*amt).unwrap_or(i32::MAX));
                    applied = true;
                }
            } else {
                let clean = tgt
                    .split('^')
                    .next()
                    .unwrap_or(tgt)
                    .trim()
                    .to_ascii_lowercase();
                if let Some(oid) = find_perm_by_alias_or_name(state, Some(opp), &clean)
                    .or_else(|| find_perm_by_alias_or_name(state, Some(controller), &clean))
                    && let Some(perm) = state.permanents.get_mut(&oid)
                {
                    perm.marked_damage = perm.marked_damage.saturating_add(*amt);
                    applied = true;
                }
            }
        }
        return applied;
    }
    if clause.contains("+1/+1 counter") && clause.contains("distribute ") {
        let mut applied = false;
        for (tgt, amt) in amounts {
            let clean = tgt
                .split('^')
                .next()
                .unwrap_or(tgt)
                .trim()
                .to_ascii_lowercase();
            if let Some(oid) = find_perm_by_alias_or_name(state, Some(controller), &clean)
                .or_else(|| find_perm_by_alias_or_name(state, Some(opp), &clean))
                && let Some(perm) = state.permanents.get_mut(&oid)
            {
                let entry = perm
                    .counters
                    .entry(CounterKind::PlusOnePlusOne)
                    .or_insert(0);
                *entry = entry.saturating_add(*amt);
                applied = true;
            }
        }
        return applied;
    }
    false
}

/// Parses a Planeswalker loyalty cost prefix (`+1:`, `-2:`, `0:`, etc.) per CR 306.
fn parse_loyalty_delta(norm_ab: &str) -> Option<i32> {
    let (prefix, _rest) = norm_ab.trim().split_once(':')?;
    let p = prefix.trim();
    if p == "0" {
        return Some(0);
    }
    if let Some(num) = p.strip_prefix('+') {
        let n = num.parse::<i32>().ok()?;
        return (0..=30).contains(&n).then_some(n);
    }
    if let Some(num) = p.strip_prefix('-') {
        let n = num.parse::<i32>().ok()?;
        return (0..=30).contains(&n).then_some(-n);
    }
    None
}

fn staple_mana_value(name: &str) -> Option<u32> {
    let norm = strip_card_tag(name).trim().to_ascii_lowercase();
    match norm.as_str() {
        "memnite" | "ornithopter" => Some(0),
        "lightning bolt"
        | "shock"
        | "flame slash"
        | "giant growth"
        | "healing salve"
        | "swords to plowshares"
        | "path to exile"
        | "unsummon"
        | "savannah lions"
        | "raging goblin"
        | "eager cadet"
        | "fugitive wizard"
        | "kraken hatchling"
        | "elvish mystic"
        | "llanowar elves"
        | "birds of paradise"
        | "goblin guide"
        | "isamaru, hound of konda"
        | "elite vanguard"
        | "ancestral recall"
        | "dark ritual"
        | "sol ring" => Some(1),
        "grizzly bears"
        | "runeclaw bear"
        | "balduvian bears"
        | "silvercoat lion"
        | "goblin piker"
        | "squire"
        | "doom blade"
        | "storm crow"
        | "canopy spider"
        | "igneous cur"
        | "maritime guard"
        | "anvilwrought raptor"
        | "raptor companion"
        | "wall of omens"
        | "arcane signet" => Some(2),
        "murder" | "divination" | "vampire nighthawk" | "barony vampire" | "devilthorn fox"
        | "darksteel myr" | "alpine grizzly" => Some(3),
        "hill giant" | "centaur courser" | "wrath of god" | "day of judgment" | "damnation"
        | "giant spider" | "pillarfield ox" => Some(4),
        "air elemental" | "serra angel" | "nessian asp" | "baneslayer angel" => Some(5),
        "craw wurm" | "barktooth warbeard" => Some(6),
        _ => None,
    }
}

fn staple_mana_produced(name: &str) -> u32 {
    let norm = strip_card_tag(name).trim().to_ascii_lowercase();
    match norm.as_str() {
        "sol ring" => 2,
        "plains" | "island" | "swamp" | "mountain" | "forest" | "wastes" | "command tower"
        | "arcane signet" => 1,
        _ => 0,
    }
}

/// Extracts class-level `String` field constants (`[private|protected|public] [static] [final] String name = "lit";`),
/// running two passes so order-independent aliases (e.g. `static final String B = A + "@tag";`) resolve cleanly.
fn extract_class_string_consts(java_source: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let lines = strip_line_comments(java_source);
    let mut decls: Vec<(String, String)> = Vec::new();
    for raw in &lines {
        let mut s = raw.trim();
        loop {
            let mut stripped = false;
            for kw in ["private ", "protected ", "public ", "static ", "final "] {
                if let Some(rest) = s.strip_prefix(kw) {
                    s = rest.trim_start();
                    stripped = true;
                }
            }
            if !stripped {
                break;
            }
        }
        let Some(rest) = s.strip_prefix("String ") else {
            continue;
        };
        let rest = rest.strip_suffix(';').unwrap_or(rest).trim();
        let Some((lhs, rhs)) = rest.split_once('=') else {
            continue;
        };
        let ident = lhs.trim();
        if ident.is_empty() || !ident.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        decls.push((ident.to_owned(), rhs.trim().to_owned()));
    }
    for _pass in 0..4 {
        for (ident, rhs) in &decls {
            if !map.contains_key(ident)
                && let Some(val) = resolve_arg_str(rhs, &map)
            {
                let _ = map.insert(ident.clone(), val);
            }
        }
    }
    map
}

fn zone_key(kind: ZoneKind, owner: Option<PlayerId>) -> ZoneId {
    let kind_code = match kind {
        ZoneKind::Library => 1u64,
        ZoneKind::Hand => 2,
        ZoneKind::Battlefield => 3,
        ZoneKind::Graveyard => 4,
        ZoneKind::Exile => 5,
        ZoneKind::Command => 6,
        ZoneKind::Stack => 7,
    };
    let owner_code = match owner {
        Some(p) => u64::from(p.0).saturating_add(1),
        None => 0,
    };
    ZoneId((owner_code << 8) | kind_code)
}

fn ensure_zone(
    state: &mut GameState,
    kind: ZoneKind,
    owner: Option<PlayerId>,
) -> &mut ZoneContents {
    let zid = zone_key(kind, owner);
    state
        .zones
        .entry(zid)
        .or_insert_with(|| ZoneContents::new(zid, kind, owner))
}

fn parse_zone(raw: &str) -> Option<ZoneKind> {
    match raw.trim().trim_start_matches("Zone.") {
        "LIBRARY" => Some(ZoneKind::Library),
        "HAND" => Some(ZoneKind::Hand),
        "BATTLEFIELD" => Some(ZoneKind::Battlefield),
        "GRAVEYARD" => Some(ZoneKind::Graveyard),
        "EXILED" | "EXILE" => Some(ZoneKind::Exile),
        "COMMAND" => Some(ZoneKind::Command),
        "STACK" => Some(ZoneKind::Stack),
        _ => None,
    }
}

fn strip_java_string(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        Some(t[1..t.len() - 1].replace("\\\"", "\""))
    } else {
        None
    }
}

fn parse_simple_int(raw: &str) -> Option<i32> {
    let empty = BTreeMap::new();
    eval_int_expr(raw, &empty)
}

/// Recursive-descent deterministic integer expression evaluator supporting
/// `+`, `-`, `*`, `/`, unary `-`/`+`, nested parentheses `( ... )`, and local
/// `int` variable references (bounded depth `<= 32`).
fn eval_int_expr(raw: &str, vars: &BTreeMap<String, i32>) -> Option<i32> {
    struct Parser<'a> {
        bytes: &'a [u8],
        pos: usize,
        vars: &'a BTreeMap<String, i32>,
    }
    impl<'a> Parser<'a> {
        fn skip_ws(&mut self) {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
                self.pos += 1;
            }
        }
        fn parse_expr(&mut self, depth: u8) -> Option<i32> {
            if depth > 32 {
                return None;
            }
            let mut val = self.parse_term(depth + 1)?;
            loop {
                self.skip_ws();
                let op = match self.bytes.get(self.pos).copied() {
                    Some(b'+') => b'+',
                    Some(b'-') => b'-',
                    _ => break,
                };
                self.pos += 1;
                let rhs = self.parse_term(depth + 1)?;
                val = if op == b'+' {
                    val.saturating_add(rhs)
                } else {
                    val.saturating_sub(rhs)
                };
            }
            Some(val)
        }
        fn parse_term(&mut self, depth: u8) -> Option<i32> {
            if depth > 32 {
                return None;
            }
            let mut val = self.parse_unary(depth + 1)?;
            loop {
                self.skip_ws();
                let op = match self.bytes.get(self.pos).copied() {
                    Some(b'*') => b'*',
                    Some(b'/') => b'/',
                    _ => break,
                };
                self.pos += 1;
                let rhs = self.parse_unary(depth + 1)?;
                if op == b'*' {
                    val = val.saturating_mul(rhs);
                } else {
                    if rhs == 0 {
                        return None;
                    }
                    val = val.saturating_div(rhs);
                }
            }
            Some(val)
        }
        fn parse_unary(&mut self, depth: u8) -> Option<i32> {
            if depth > 32 {
                return None;
            }
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b'-') => {
                    self.pos += 1;
                    Some(self.parse_unary(depth + 1)?.saturating_neg())
                }
                Some(b'+') => {
                    self.pos += 1;
                    self.parse_unary(depth + 1)
                }
                _ => self.parse_primary(depth + 1),
            }
        }
        fn parse_primary(&mut self, depth: u8) -> Option<i32> {
            if depth > 32 {
                return None;
            }
            self.skip_ws();
            if self.bytes.get(self.pos).copied() == Some(b'(') {
                self.pos += 1;
                let val = self.parse_expr(depth + 1)?;
                self.skip_ws();
                if self.bytes.get(self.pos).copied() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                return Some(val);
            }
            let start = self.pos;
            while self.pos < self.bytes.len()
                && (self.bytes[self.pos].is_ascii_alphanumeric() || self.bytes[self.pos] == b'_')
            {
                self.pos += 1;
            }
            if self.pos == start {
                return None;
            }
            let token = std::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
            if let Ok(n) = token.parse::<i32>() {
                Some(n)
            } else {
                self.vars.get(token).copied()
            }
        }
    }
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let normalized = s
        .replace("currentGame.getStartingLife()", "20")
        .replace("ANY_LIFE_TOTAL", "20");
    let mut p = Parser {
        bytes: normalized.as_bytes(),
        pos: 0,
        vars,
    };
    let val = p.parse_expr(0)?;
    p.skip_ws();
    if p.pos == p.bytes.len() {
        Some(val)
    } else {
        None
    }
}

fn parse_ability_assert_key(raw: &str) -> Option<String> {
    let norm = raw.trim();
    let no_new = norm.strip_prefix("new ").unwrap_or(norm).trim();
    let stripped = no_new
        .strip_suffix(".getInstance()")
        .or_else(|| no_new.strip_suffix(".class"))
        .or_else(|| no_new.strip_suffix("()"))
        .unwrap_or(no_new)
        .trim();
    let key = stripped.rsplit('.').next().unwrap_or(stripped);
    match key {
        "FlyingAbility" => Some("flying".to_owned()),
        "ReachAbility" => Some("reach".to_owned()),
        "FirstStrikeAbility" => Some("firststrike".to_owned()),
        "DoubleStrikeAbility" => Some("doublestrike".to_owned()),
        "TrampleAbility" => Some("trample".to_owned()),
        "DeathtouchAbility" => Some("deathtouch".to_owned()),
        "LifelinkAbility" => Some("lifelink".to_owned()),
        "VigilanceAbility" => Some("vigilance".to_owned()),
        "HasteAbility" => Some("haste".to_owned()),
        "DefenderAbility" => Some("defender".to_owned()),
        "MenaceAbility" => Some("menace".to_owned()),
        "IndestructibleAbility" => Some("indestructible".to_owned()),
        "HexproofAbility" => Some("hexproof".to_owned()),
        "FlashAbility" => Some("flash".to_owned()),
        "ShroudAbility" => Some("shroud".to_owned()),
        "RiotAbility" => Some("riot".to_owned()),
        "IntimidateAbility" => Some("intimidate".to_owned()),
        "FearAbility" => Some("fear".to_owned()),
        "InfectAbility" => Some("infect".to_owned()),
        "SwampwalkAbility" => Some("swampwalk".to_owned()),
        "IslandwalkAbility" => Some("islandwalk".to_owned()),
        "ForestwalkAbility" => Some("forestwalk".to_owned()),
        "MountainwalkAbility" => Some("mountainwalk".to_owned()),
        "PlainswalkAbility" => Some("plainswalk".to_owned()),
        _ => None,
    }
}

fn card_has_card_type(name: &str, card_type: &str) -> Option<bool> {
    let empty = BTreeMap::new();
    let spec = lookup_card_hydrated(name, &empty)?;
    let norm_ty = card_type
        .trim()
        .trim_start_matches("CardType.")
        .to_ascii_uppercase();
    let matched = match norm_ty.as_str() {
        "CREATURE" => spec.card_types.contains(&CardType::Creature),
        "LAND" => spec.card_types.contains(&CardType::Land),
        "ARTIFACT" => spec.card_types.contains(&CardType::Artifact),
        "INSTANT" => spec.card_types.contains(&CardType::Instant),
        "SORCERY" => spec.card_types.contains(&CardType::Sorcery),
        "ENCHANTMENT" => spec.card_types.contains(&CardType::Enchantment),
        "PLANESWALKER" => spec.card_types.contains(&CardType::Planeswalker),
        "BATTLE" => spec.card_types.contains(&CardType::Battle),
        _ => return None,
    };
    Some(matched)
}

fn staple_subtypes_for(norm_name: &str) -> &'static [&'static str] {
    match norm_name {
        "plains" => &["PLAINS"],
        "island" => &["ISLAND"],
        "swamp" => &["SWAMP"],
        "mountain" => &["MOUNTAIN"],
        "forest" => &["FOREST"],
        "grizzly bears" | "runeclaw bear" | "balduvian bears" | "alpine grizzly" | "bear" => {
            &["BEAR"]
        }
        "silvercoat lion" | "savannah lions" | "cat" => &["CAT"],
        "goblin piker" | "raging goblin" | "goblin guide" | "goblin" => &["GOBLIN"],
        "eager cadet" | "squire" | "elite vanguard" | "soldier" => &["HUMAN", "SOLDIER"],
        "elvish mystic" | "llanowar elves" | "elf" => &["ELF", "DRUID"],
        "hill giant" => &["GIANT"],
        "centaur courser" => &["CENTAUR", "WARRIOR"],
        "air elemental" => &["ELEMENTAL"],
        "serra angel" | "baneslayer angel" => &["ANGEL"],
        "vampire nighthawk" | "barony vampire" => &["VAMPIRE"],
        "giant spider" | "canopy spider" => &["SPIDER"],
        "bird" | "birds of paradise" | "storm crow" => &["BIRD"],
        "fugitive wizard" => &["HUMAN", "WIZARD"],
        "kraken hatchling" => &["KRAKEN"],
        "craw wurm" => &["WURM"],
        "zombie" => &["ZOMBIE"],
        "spirit" => &["SPIRIT"],
        "memnite" => &["CONSTRUCT"],
        "ornithopter" => &["THOPTER"],
        "anvilwrought raptor" => &["BIRD"],
        "darksteel myr" => &["MYR"],
        "wall of omens" => &["WALL"],
        "isamaru, hound of konda" => &["DOG"],
        "devilthorn fox" | "rune-tail, kitsune ascendant" => &["FOX"],
        "raptor companion" => &["DINOSAUR"],
        "pillarfield ox" => &["OX"],
        "barktooth warbeard" => &["HUMAN", "WARRIOR"],
        "maritime guard" => &["MERFOLK", "SOLDIER"],
        "nessian asp" => &["SNAKE"],
        "igneous cur" => &["ELEMENTAL", "DOG"],
        "snapcaster mage" | "delver of secrets" | "rowan, scion of war" => &["HUMAN", "WIZARD"],
        "gonti, lord of luxury" => &["AETHERBORN", "ROGUE"],
        "ambush viper" => &["SNAKE"],
        "colossal dreadmaw" => &["DINOSAUR"],
        "thalia, guardian of thraben" | "hanweir garrison" => &["HUMAN", "SOLDIER"],
        "thraben inspector" => &["HUMAN", "SOLDIER"],
        "soul warden" => &["HUMAN", "CLERIC"],
        "kitesail corsair" => &["HUMAN", "PIRATE"],
        "sejiri merfolk" => &["MERFOLK", "SOLDIER"],
        "ancient bronze dragon" => &["ELDER", "DRAGON"],
        "mulldrifter" => &["ELEMENTAL"],
        "myr enforcer" | "alpha myr" => &["MYR"],
        "bear cub" => &["BEAR"],
        "bonecrusher giant" => &["GIANT"],
        "krovikan vampire" => &["VAMPIRE"],
        "asylum visitor" => &["VAMPIRE", "WIZARD"],
        "putrid imp" => &["ZOMBIE", "IMP"],
        "stitcher's supplier" | "rotcrown ghoul" => &["ZOMBIE"],
        "juggernaut" => &["JUGGERNAUT"],
        "painter's servant" => &["SCARECROW"],
        "sea-dasher octopus" => &["OCTOPUS"],
        "jhoira, weatherlight captain" => &["HUMAN", "ARTIFICER"],
        "karador, ghost chieftain" => &["CENTAUR", "SPIRIT"],
        "phantasmal image" | "spark double" => &["ILLUSION"],
        "indominus rex, alpha" => &["DINOSAUR", "MUTANT"],
        "skullclamp" | "lightning greaves" | "loxodon warhammer" | "sword of war and peace" => {
            &["EQUIPMENT"]
        }
        _ => &[],
    }
}

fn parse_bool(raw: &str) -> Option<bool> {
    match raw.trim() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

fn split_java_args(args_str: &str) -> Option<Vec<String>> {
    if args_str.trim().is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_str = false;
    let mut escaped = false;
    let mut depth = 0i32;

    for ch in args_str.chars() {
        if in_str {
            cur.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                cur.push(ch);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                if depth < 0 {
                    return None;
                }
                cur.push(ch);
            }
            ',' if depth == 0 => {
                out.push(cur.trim().to_owned());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if in_str || depth != 0 {
        return None;
    }
    out.push(cur.trim().to_owned());
    Some(out)
}

fn resolve_arg_str(arg: &str, vars: &BTreeMap<String, String>) -> Option<String> {
    let trimmed = arg.trim();
    if trimmed == "EmptyNames.FACE_DOWN_CREATURE.getTestCommand()" {
        return Some("face down creature".to_owned());
    }
    if let Some(lit) = strip_java_string(trimmed) {
        return Some(lit);
    }
    if let Some(val) = vars.get(trimmed) {
        return Some(val.clone());
    }
    // Support simple string concatenation like `card + "@tag"` or `"A" + "B"`.
    if trimmed.contains('+') {
        let mut out = String::new();
        for part in trimmed.split('+') {
            let p = part.trim();
            if let Some(lit) = strip_java_string(p) {
                out.push_str(&lit);
            } else {
                let val = vars.get(p)?;
                out.push_str(val);
            }
        }
        if !out.is_empty() {
            return Some(out);
        }
    }
    None
}

fn strip_line_comments(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    for raw in body.lines() {
        let bytes = raw.as_bytes();
        let mut line = String::with_capacity(raw.len());
        let mut i = 0;
        let mut in_str = false;
        let mut esc = false;
        while i < bytes.len() {
            if in_block {
                if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    in_block = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if in_str {
                let ch = raw[i..].chars().next().unwrap_or('\0');
                line.push(ch);
                if esc {
                    esc = false;
                } else if ch == '\\' {
                    esc = true;
                } else if ch == '"' {
                    in_str = false;
                }
                i += ch.len_utf8();
                continue;
            }
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
                break;
            }
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                in_block = true;
                i += 2;
                continue;
            }
            let ch = raw[i..].chars().next().unwrap_or('\0');
            if ch == '"' {
                in_str = true;
            }
            line.push(ch);
            i += ch.len_utf8();
        }
        out.push(line);
    }
    out
}

fn paren_depth_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for ch in line.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '(' => delta += 1,
            ')' => delta -= 1,
            _ => {}
        }
    }
    delta
}

/// Joins multi-line Java call statements while parentheses remain unbalanced.
fn join_java_statements(lines: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    for raw in lines {
        let t = raw.trim();
        if t.is_empty() {
            continue;
        }
        if depth > 0 {
            buf.push(' ');
            buf.push_str(t);
            depth += paren_depth_delta(t);
            if depth <= 0 {
                out.push(std::mem::take(&mut buf));
                depth = 0;
            }
        } else {
            let d = paren_depth_delta(t);
            if d > 0 {
                buf.push_str(t);
                depth = d;
            } else {
                out.push(t.to_owned());
            }
        }
    }
    if !buf.is_empty() {
        out.push(buf);
    }
    out
}

fn parse_color_token(raw: &str) -> Option<Option<Color>> {
    let norm = raw
        .trim()
        .trim_matches(|c| c == '"' || c == '{' || c == '}')
        .trim_start_matches("ObjectColor.")
        .trim_start_matches("ManaType.")
        .to_ascii_uppercase();
    match norm.as_str() {
        "W" | "WHITE" => Some(Some(Color::White)),
        "U" | "BLUE" => Some(Some(Color::Blue)),
        "B" | "BLACK" => Some(Some(Color::Black)),
        "R" | "RED" => Some(Some(Color::Red)),
        "G" | "GREEN" => Some(Some(Color::Green)),
        "C" | "COLORLESS" => Some(None),
        _ => None,
    }
}

fn parse_mana_type_str(raw: &str) -> Option<String> {
    let norm = raw
        .trim()
        .trim_matches('"')
        .trim_start_matches("ManaType.")
        .to_ascii_uppercase();
    match norm.as_str() {
        "W" | "WHITE" => Some("W".to_owned()),
        "U" | "BLUE" => Some("U".to_owned()),
        "B" | "BLACK" => Some("B".to_owned()),
        "R" | "RED" => Some("R".to_owned()),
        "G" | "GREEN" => Some("G".to_owned()),
        "C" | "COLORLESS" => Some("C".to_owned()),
        _ => None,
    }
}

fn parse_exiled_counter_kind(raw: &str) -> ExiledCardCounterKind {
    let norm = raw
        .trim()
        .trim_start_matches("CounterType.")
        .to_ascii_uppercase();
    match norm.as_str() {
        "TIME" => ExiledCardCounterKind::Time,
        "SILVER" => ExiledCardCounterKind::Silver,
        "HIT" => ExiledCardCounterKind::Hit,
        "CAGE" => ExiledCardCounterKind::Cage,
        other => ExiledCardCounterKind::Custom(other.to_owned()),
    }
}

fn parse_ternary_card_arg(
    raw: &str,
    string_vars: &BTreeMap<String, String>,
    bool_vars: &BTreeMap<String, bool>,
) -> Option<String> {
    let t = raw.trim();
    let (cond_raw, rest) = t.split_once('?')?;
    let (then_raw, else_raw) = rest.split_once(':')?;
    let cond_t = cond_raw.trim();
    let cond = if let Some(b) = parse_bool(cond_t) {
        b
    } else if let Some(neg) = cond_t.strip_prefix('!') {
        !*bool_vars.get(neg.trim())?
    } else {
        *bool_vars.get(cond_t)?
    };
    let branch = if cond { then_raw } else { else_raw };
    resolve_arg_str(branch, string_vars)
}

fn parse_bool_expr(raw: &str, bool_vars: &BTreeMap<String, bool>) -> Option<bool> {
    let t = raw.trim();
    if let Some(b) = parse_bool(t) {
        return Some(b);
    }
    if let Some(rest) = t.strip_prefix('!') {
        return parse_bool_expr(rest, bool_vars).map(|v| !v);
    }
    bool_vars.get(t).copied()
}

/// Expands simple bounded static `for (int i = A; i < B; i++) { ... }` loops (`<= 32` iters).
fn expand_bounded_for_loops(lines: Vec<String>, int_vars: &BTreeMap<String, i32>) -> Vec<String> {
    let pass1 = expand_bounded_for_loops_once(lines, int_vars);
    expand_bounded_for_loops_once(pass1, int_vars)
}

fn expand_bounded_for_loops_once(
    lines: Vec<String>,
    int_vars: &BTreeMap<String, i32>,
) -> Vec<String> {
    let mut out = Vec::with_capacity(lines.len());
    let mut idx = 0usize;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        if let Some(rest) = trimmed.strip_prefix("for")
            && rest.trim_start().starts_with('(')
            && let Some(open) = rest.find('(')
            && let Some(close) = rest.find(')')
            && let Some((var_name, start, end_incl, step)) =
                parse_static_for_header(&rest[open + 1..close], int_vars)
        {
            let after_close = rest[close + 1..].trim();
            // Single-line form: `for (int i = 0; i < N; i++) { stmt1; stmt2; }`
            if let Some(inline_body) = after_close
                .strip_prefix('{')
                .and_then(|s| s.strip_suffix('}'))
            {
                let span = for_loop_span(start, end_incl, step);
                if let Some(n) = span
                    && n <= MAX_FOR_LOOP_ITERS
                {
                    let inner = inline_body.trim();
                    let inner_stmts: Vec<&str> = inner
                        .split(';')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    for k in 0..n {
                        let delta = i32::try_from(k).unwrap_or(0).saturating_mul(step);
                        let val = start.saturating_add(delta);
                        out.push(format!("int {var_name} = {val};"));
                        for s in &inner_stmts {
                            out.push(format!("{s};"));
                        }
                    }
                    idx += 1;
                    continue;
                }
            } else if after_close == "{" {
                let mut depth = 1i32;
                let mut end_idx = idx + 1;
                while end_idx < lines.len() && depth > 0 {
                    let lt = lines[end_idx].trim();
                    for ch in lt.chars() {
                        if ch == '{' {
                            depth += 1;
                        } else if ch == '}' {
                            depth -= 1;
                        }
                    }
                    if depth > 0 {
                        end_idx += 1;
                    }
                }
                if depth == 0
                    && let Some(n) = for_loop_span(start, end_incl, step)
                    && n <= MAX_FOR_LOOP_ITERS
                {
                    let body = &lines[idx + 1..end_idx];
                    for k in 0..n {
                        let delta = i32::try_from(k).unwrap_or(0).saturating_mul(step);
                        let val = start.saturating_add(delta);
                        out.push(format!("int {var_name} = {val};"));
                        out.extend(body.iter().cloned());
                    }
                    idx = end_idx + 1;
                    continue;
                }
            }
        }
        out.push(lines[idx].clone());
        idx += 1;
    }
    out
}

fn for_loop_span(start: i32, end_incl: i32, step: i32) -> Option<usize> {
    if step == 0 {
        return None;
    }
    if step > 0 {
        if end_incl < start {
            Some(0)
        } else {
            let dist = i64::from(end_incl) - i64::from(start);
            let s = i64::from(step);
            usize::try_from(dist / s + 1).ok()
        }
    } else if start < end_incl {
        Some(0)
    } else {
        let dist = i64::from(start) - i64::from(end_incl);
        let s = i64::from(step).abs();
        usize::try_from(dist / s + 1).ok()
    }
}

fn parse_static_for_header(
    header: &str,
    int_vars: &BTreeMap<String, i32>,
) -> Option<(String, i32, i32, i32)> {
    let parts: Vec<&str> = header.split(';').map(str::trim).collect();
    if parts.len() != 3 {
        return None;
    }
    let init = parts[0].strip_prefix("int ")?.trim();
    let (var_raw, start_raw) = init.split_once('=')?;
    let var_name = var_raw.trim();
    if var_name.is_empty()
        || !var_name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return None;
    }
    let start = eval_int_expr(start_raw, int_vars)?;
    let cond = parts[1];
    let step_raw = parts[2].trim();
    let step_compact: String = step_raw
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let step = if step_compact == format!("{var_name}++")
        || step_compact == format!("++{var_name}")
        || step_compact == format!("{var_name}={var_name}+1")
    {
        1
    } else if step_compact == format!("{var_name}--")
        || step_compact == format!("--{var_name}")
        || step_compact == format!("{var_name}={var_name}-1")
    {
        -1
    } else if let Some(delta_raw) = step_compact.strip_prefix(&format!("{var_name}+=")) {
        let d = eval_int_expr(delta_raw, int_vars)?;
        if d <= 0 {
            return None;
        }
        d
    } else {
        let delta_raw = step_compact.strip_prefix(&format!("{var_name}-="))?;
        let d = eval_int_expr(delta_raw, int_vars)?;
        if d <= 0 {
            return None;
        }
        -d
    };
    if step > 0 {
        let end_incl = if let Some((lhs, rhs)) = cond.split_once("<=") {
            if lhs.trim() != var_name {
                return None;
            }
            eval_int_expr(rhs, int_vars)?
        } else if let Some((lhs, rhs)) = cond.split_once('<') {
            if lhs.trim() != var_name {
                return None;
            }
            eval_int_expr(rhs, int_vars)?.saturating_sub(1)
        } else {
            return None;
        };
        return Some((var_name.to_owned(), start, end_incl, step));
    }
    let end_incl = if let Some((lhs, rhs)) = cond.split_once(">=") {
        if lhs.trim() != var_name {
            return None;
        }
        eval_int_expr(rhs, int_vars)?
    } else if let Some((lhs, rhs)) = cond.split_once('>') {
        if lhs.trim() != var_name {
            return None;
        }
        eval_int_expr(rhs, int_vars)?.saturating_add(1)
    } else {
        return None;
    };
    Some((var_name.to_owned(), start, end_incl, step))
}

/// Exact bounded mana-pip matcher for `assertManaOptions("{R}{G}{G}", manaOptions)`.
/// Sources are `(allowed_channels, amount)` where channel indices are
/// `0=W, 1=U, 2=B, 3=R, 4=G, 5=C`.
#[derive(Debug, Clone, Default)]
struct ManaOptionsAvailability {
    sources: Vec<(Vec<usize>, u32)>,
    pool: [u32; 6],
}

fn color_to_channel(c: Color) -> usize {
    match c {
        Color::White => 0,
        Color::Blue => 1,
        Color::Black => 2,
        Color::Red => 3,
        Color::Green => 4,
    }
}

fn parse_mana_pip_vector(raw: &str) -> Option<[u32; 6]> {
    let mut req = [0u32; 6];
    let bytes = raw.as_bytes();
    let mut i = 0usize;
    let mut saw_any = false;
    while i < bytes.len() {
        if bytes[i] == b'{'
            && let Some(end) = raw[i + 1..].find('}')
        {
            let tok = raw[i + 1..i + 1 + end].trim().to_ascii_uppercase();
            saw_any = true;
            match tok.as_str() {
                "W" => req[0] = req[0].saturating_add(1),
                "U" => req[1] = req[1].saturating_add(1),
                "B" => req[2] = req[2].saturating_add(1),
                "R" => req[3] = req[3].saturating_add(1),
                "G" => req[4] = req[4].saturating_add(1),
                "C" => req[5] = req[5].saturating_add(1),
                other => {
                    if let Ok(n) = other.parse::<u32>() {
                        req[5] = req[5].saturating_add(n);
                    } else {
                        return None;
                    }
                }
            }
            i += end + 2;
        } else if bytes[i].is_ascii_whitespace() {
            i += 1;
        } else {
            return None;
        }
    }
    if saw_any { Some(req) } else { None }
}

fn can_satisfy_mana_pips(
    sources: &[(Vec<usize>, u32)],
    idx: usize,
    rem: &mut [u32; 6],
    nodes: &mut usize,
) -> bool {
    if rem.iter().all(|&v| v == 0) {
        return true;
    }
    if idx >= sources.len() || *nodes > 2048 {
        return false;
    }
    *nodes = nodes.saturating_add(1);
    let (ref chans, amt) = sources[idx];
    if amt == 0 {
        return can_satisfy_mana_pips(sources, idx + 1, rem, nodes);
    }
    // Option A: skip this source.
    if can_satisfy_mana_pips(sources, idx + 1, rem, nodes) {
        return true;
    }
    // Option B: tap this source for one of its available channels (respecting color).
    for &ch in chans {
        if rem[ch] > 0 {
            let take = rem[ch].min(amt);
            rem[ch] -= take;
            if can_satisfy_mana_pips(sources, idx + 1, rem, nodes) {
                rem[ch] += take;
                return true;
            }
            rem[ch] += take;
        }
    }
    false
}

fn mana_availability_satisfies(avail: &ManaOptionsAvailability, req_str: &str) -> bool {
    let Some(mut rem) = parse_mana_pip_vector(req_str) else {
        return false;
    };
    for (i, r) in rem.iter_mut().enumerate() {
        let used = (*r).min(avail.pool[i]);
        *r -= used;
    }
    let mut nodes = 0usize;
    let capped = &avail.sources[..avail.sources.len().min(20)];
    can_satisfy_mana_pips(capped, 0, &mut rem, &mut nodes)
}

fn parse_pt_delta_after(norm_oracle: &str, marker: &str) -> Option<(i32, i32)> {
    let idx = norm_oracle.find(marker)?;
    let rest = &norm_oracle[idx + marker.len()..];
    let tok = rest
        .split_whitespace()
        .next()?
        .trim_end_matches([',', ';', '.']);
    let (p_s, t_s) = tok.split_once('/')?;
    let p = p_s.parse::<i32>().ok()?;
    let t = t_s.parse::<i32>().ok()?;
    Some((p, t))
}

fn parse_equipment_pt_bonus(norm_oracle: &str) -> (i32, i32) {
    parse_pt_delta_after(norm_oracle, "equipped creature gets ").unwrap_or((0, 0))
}

fn parse_aura_pt_bonus(norm_oracle: &str) -> (i32, i32) {
    parse_pt_delta_after(norm_oracle, "enchanted creature gets ").unwrap_or((0, 0))
}

fn attachment_has_keyword_clause(norm_oracle: &str) -> bool {
    norm_oracle.contains("equipped creature has ")
        || norm_oracle.contains("enchanted creature has ")
        || norm_oracle.contains("and has ")
}

fn equipment_granted_extra_keywords(norm_oracle: &str) -> Vec<&'static str> {
    let mut out = Vec::new();
    if !attachment_has_keyword_clause(norm_oracle) {
        return out;
    }
    for (needle, key) in [
        ("double strike", "doublestrike"),
        ("indestructible", "indestructible"),
        ("hexproof", "hexproof"),
        ("shroud", "shroud"),
        ("flash", "flash"),
    ] {
        if norm_oracle.contains(needle) {
            out.push(key);
        }
    }
    out
}

fn equipment_granted_keywords(norm_oracle: &str) -> Vec<KeywordAbility> {
    let mut out = Vec::new();
    if !attachment_has_keyword_clause(norm_oracle) {
        return out;
    }
    for (needle, kw) in [
        ("flying", KeywordAbility::Flying),
        ("vigilance", KeywordAbility::Vigilance),
        ("trample", KeywordAbility::Trample),
        ("lifelink", KeywordAbility::Lifelink),
        ("deathtouch", KeywordAbility::Deathtouch),
        ("first strike", KeywordAbility::FirstStrike),
        ("haste", KeywordAbility::Haste),
        ("menace", KeywordAbility::Menace),
        ("reach", KeywordAbility::Reach),
    ] {
        if norm_oracle.contains(needle) {
            out.push(kw);
        }
    }
    out
}

struct AttachmentGrantCtx<'a> {
    state: &'a mut GameState,
    applied: &'a mut BTreeMap<ObjectId, (ObjectId, i32, i32)>,
    aura_control_original: &'a mut BTreeMap<ObjectId, (ObjectId, PlayerId)>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
}

/// Applies Aura or Equipment P/T, keyword, and Layer 2 control grants to
/// `host_id`, reverting any prior grant tracked for `attach_id`.
fn apply_attachment_grants(
    attach_id: ObjectId,
    host_id: ObjectId,
    oracle_lo: &str,
    ctx: &mut AttachmentGrantCtx<'_>,
) {
    if let Some((prev_host, prev_p, prev_t)) = ctx.applied.remove(&attach_id)
        && let Some(pp) = ctx.state.permanents.get_mut(&prev_host)
    {
        pp.power = pp.power.saturating_sub(prev_p);
        pp.toughness = pp.toughness.saturating_sub(prev_t);
    }
    if let Some((prev_host, prev_ctrl)) = ctx.aura_control_original.remove(&attach_id)
        && let Some(pp) = ctx.state.permanents.get_mut(&prev_host)
    {
        pp.controller = prev_ctrl;
    }
    // CR 613.1b Layer 2 control-changing Auras ("You control enchanted ...").
    if oracle_lo.contains("you control enchanted ")
        && let Some(attach_ctrl) = ctx.state.permanents.get(&attach_id).map(|p| p.controller)
        && let Some(hp) = ctx.state.permanents.get_mut(&host_id)
        && hp.controller != attach_ctrl
    {
        let prev_ctrl = hp.controller;
        hp.controller = attach_ctrl;
        let _ = ctx
            .aura_control_original
            .insert(attach_id, (host_id, prev_ctrl));
    }
    let (dp, dt) = if oracle_lo.contains("enchanted creature gets ") {
        parse_aura_pt_bonus(oracle_lo)
    } else {
        parse_equipment_pt_bonus(oracle_lo)
    };
    if (dp != 0 || dt != 0)
        && let Some(hp) = ctx.state.permanents.get_mut(&host_id)
    {
        hp.power = hp.power.saturating_add(dp);
        hp.toughness = hp.toughness.saturating_add(dt);
        let _ = ctx.applied.insert(attach_id, (host_id, dp, dt));
    }
    let granted = equipment_granted_keywords(oracle_lo);
    if !granted.is_empty() {
        let entry = ctx.obj_keywords.entry(host_id).or_default();
        let names_entry = ctx.obj_keyword_names.entry(host_id).or_default();
        for kw in granted {
            let _ = entry.insert(kw);
            let kw_name = format!("{kw:?}").to_ascii_lowercase();
            let _ = names_entry.insert(kw_name);
        }
    }
    let extra_granted = equipment_granted_extra_keywords(oracle_lo);
    if !extra_granted.is_empty() {
        let names_entry = ctx.obj_keyword_names.entry(host_id).or_default();
        let ext_entry = ctx
            .obj_ext_keywords
            .entry(host_id)
            .or_insert(ExtendedCombatKeywords::NONE);
        for key in extra_granted {
            let _ = names_entry.insert(key.to_owned());
            if key == "doublestrike" {
                *ext_entry = ext_entry.union(ExtendedCombatKeywords::DOUBLE_STRIKE);
            } else if key == "indestructible" {
                *ext_entry = ext_entry.union(ExtendedCombatKeywords::INDESTRUCTIBLE);
            }
        }
    }
}

/// Reverts P/T bonuses granted by any Aura or Equipment that has left the battlefield.
fn revert_orphaned_attachment_bonuses(
    state: &mut GameState,
    applied: &mut BTreeMap<ObjectId, (ObjectId, i32, i32)>,
) {
    let orphaned: Vec<ObjectId> = applied
        .keys()
        .copied()
        .filter(|aid| !state.permanents.contains_key(aid))
        .collect();
    for aid in orphaned {
        if let Some((host_id, dp, dt)) = applied.remove(&aid)
            && let Some(hp) = state.permanents.get_mut(&host_id)
        {
            hp.power = hp.power.saturating_sub(dp);
            hp.toughness = hp.toughness.saturating_sub(dt);
        }
    }
}

/// Restores original controller for any Layer 2 control-changing Aura that has
/// left the battlefield (CR 613.1b).
fn revert_orphaned_aura_control(
    state: &mut GameState,
    aura_control_original: &mut BTreeMap<ObjectId, (ObjectId, PlayerId)>,
) {
    let orphaned: Vec<ObjectId> = aura_control_original
        .keys()
        .copied()
        .filter(|aid| !state.permanents.contains_key(aid))
        .collect();
    for aid in orphaned {
        if let Some((host_id, prev_ctrl)) = aura_control_original.remove(&aid)
            && let Some(hp) = state.permanents.get_mut(&host_id)
        {
            hp.controller = prev_ctrl;
        }
    }
}

struct AutoAiMainCtx<'a> {
    is_ai_base: bool,
    explicit_ai_ops: bool,
    has_scripted_ops: bool,
    current_turn_num: i32,
    auto_ai_ran: &'a mut bool,
    players: &'a [PlayerId],
    hydration: &'a BTreeMap<String, OracleHydration>,
    lands_played_turn: &'a mut BTreeSet<(PlayerId, u32)>,
    mana_pool: &'a BTreeMap<PlayerId, u32>,
    next_oid: &'a mut u64,
    state: &'a mut GameState,
    obj_names: &'a mut BTreeMap<ObjectId, String>,
    obj_owners: &'a mut BTreeMap<ObjectId, PlayerId>,
    obj_is_token: &'a mut BTreeSet<ObjectId>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
    obj_named_counters: &'a mut BTreeMap<ObjectId, BTreeMap<String, u32>>,
}

/// Runs deterministic turn-1 (and multi-turn when `current_turn_num >= 3` with
/// no scripted actions) AI main phases once per `CardTestPlayerBaseAI` test.
fn maybe_run_auto_ai_main(ctx: &mut AutoAiMainCtx<'_>) {
    if !ctx.is_ai_base || ctx.explicit_ai_ops || *ctx.auto_ai_ran {
        return;
    }
    run_ai_main_phase(
        PlayerId(0),
        1,
        &mut AiMainCtx {
            hydration: ctx.hydration,
            lands_played_turn: ctx.lands_played_turn,
            mana_pool: ctx.mana_pool,
            obj_names: ctx.obj_names,
            obj_keywords: ctx.obj_keywords,
            obj_keyword_names: ctx.obj_keyword_names,
            obj_ext_keywords: ctx.obj_ext_keywords,
            obj_named_counters: ctx.obj_named_counters,
            state: ctx.state,
        },
    );
    if !ctx.has_scripted_ops && ctx.current_turn_num >= 3 {
        let max_t = u32::try_from(ctx.current_turn_num.min(19)).unwrap_or(1);
        let mut t = 3u32;
        while t <= max_t {
            for perm in ctx.state.permanents.values_mut() {
                if perm.controller == PlayerId(0) && perm.tapped_state == TapState::Tapped {
                    let doesnt_untap =
                        lookup_card_hydrated(perm.card_def_id.as_str(), ctx.hydration).is_some_and(
                            |sp| {
                                sp.oracle_text
                                    .to_ascii_lowercase()
                                    .contains("doesn't untap")
                            },
                        );
                    if !doesnt_untap {
                        perm.tapped_state = TapState::Untapped;
                    }
                }
            }
            let lib_id = zone_key(ZoneKind::Library, Some(PlayerId(0)));
            if let Some(drawn) = ctx
                .state
                .zones
                .get_mut(&lib_id)
                .and_then(ZoneContents::pop_top)
            {
                ensure_zone(ctx.state, ZoneKind::Hand, Some(PlayerId(0))).push_top(drawn);
            }
            fire_upkeep_triggers(
                &[PlayerId(0)],
                ctx.players,
                ctx.hydration,
                &mut TriggerExecCtx {
                    next_oid: ctx.next_oid,
                    state: ctx.state,
                    obj_names: ctx.obj_names,
                    obj_owners: ctx.obj_owners,
                    obj_is_token: ctx.obj_is_token,
                    obj_keywords: ctx.obj_keywords,
                    obj_keyword_names: ctx.obj_keyword_names,
                    obj_ext_keywords: ctx.obj_ext_keywords,
                },
            );
            run_ai_main_phase(
                PlayerId(0),
                t,
                &mut AiMainCtx {
                    hydration: ctx.hydration,
                    lands_played_turn: ctx.lands_played_turn,
                    mana_pool: ctx.mana_pool,
                    obj_names: ctx.obj_names,
                    obj_keywords: ctx.obj_keywords,
                    obj_keyword_names: ctx.obj_keyword_names,
                    obj_ext_keywords: ctx.obj_ext_keywords,
                    obj_named_counters: ctx.obj_named_counters,
                    state: ctx.state,
                },
            );
            t += 2;
        }
    }
    *ctx.auto_ai_ran = true;
}

struct PumpGrantCtx<'a> {
    state: &'a mut GameState,
    eot_pt_deltas: &'a mut Vec<(ObjectId, i32, i32)>,
    obj_keywords: &'a mut BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_keyword_names: &'a mut BTreeMap<ObjectId, BTreeSet<String>>,
    obj_ext_keywords: &'a mut BTreeMap<ObjectId, ExtendedCombatKeywords>,
}

/// Applies CR 613.4c team anthem/pump (`creatures you control get +X/+Y`) and
/// keyword grants (`have`/`gain`), recording `"until end of turn"` deltas for
/// cleanup at turn advance.
fn apply_team_pump_and_keywords(
    clause: &str,
    controller: PlayerId,
    self_oid: Option<ObjectId>,
    ctx: &mut PumpGrantCtx<'_>,
) {
    let is_eot = clause.contains("until end of turn");
    let (marker, skip_self) = if clause.contains("other creatures you control get ") {
        ("other creatures you control get ", true)
    } else if clause.contains("creatures you control get ") {
        ("creatures you control get ", false)
    } else {
        ("", false)
    };
    if !marker.is_empty()
        && let Some((dp, dt)) = parse_pt_delta_after(clause, marker)
    {
        let team: Vec<ObjectId> = ctx
            .state
            .permanents
            .values()
            .filter(|p| {
                p.controller == controller
                    && p.is_creature
                    && (!skip_self || Some(p.object_id) != self_oid)
            })
            .map(|p| p.object_id)
            .collect();
        for cid in team {
            if let Some(cp) = ctx.state.permanents.get_mut(&cid) {
                cp.power = cp.power.saturating_add(dp);
                cp.toughness = cp.toughness.saturating_add(dt);
                if is_eot {
                    ctx.eot_pt_deltas.push((cid, dp, dt));
                }
            }
        }
    }
    let kw_clause = clause
        .split("creatures you control have ")
        .nth(1)
        .or_else(|| clause.split("creatures you control gain ").nth(1))
        .or_else(|| {
            if !marker.is_empty() {
                clause
                    .split("and have ")
                    .nth(1)
                    .or_else(|| clause.split("and gain ").nth(1))
            } else {
                None
            }
        });
    if let Some(kw_text) = kw_clause {
        let seg = kw_text.split('.').next().unwrap_or(kw_text);
        let team: Vec<ObjectId> = ctx
            .state
            .permanents
            .values()
            .filter(|p| {
                p.controller == controller
                    && p.is_creature
                    && (!skip_self || Some(p.object_id) != self_oid)
            })
            .map(|p| p.object_id)
            .collect();
        for (needle, kw_opt, key_opt, ext_opt) in [
            ("flying", Some(KeywordAbility::Flying), Some("flying"), None),
            (
                "vigilance",
                Some(KeywordAbility::Vigilance),
                Some("vigilance"),
                None,
            ),
            (
                "trample",
                Some(KeywordAbility::Trample),
                Some("trample"),
                None,
            ),
            (
                "lifelink",
                Some(KeywordAbility::Lifelink),
                Some("lifelink"),
                None,
            ),
            (
                "deathtouch",
                Some(KeywordAbility::Deathtouch),
                Some("deathtouch"),
                None,
            ),
            (
                "first strike",
                Some(KeywordAbility::FirstStrike),
                Some("firststrike"),
                None,
            ),
            (
                "double strike",
                None,
                Some("doublestrike"),
                Some(ExtendedCombatKeywords::DOUBLE_STRIKE),
            ),
            ("haste", Some(KeywordAbility::Haste), Some("haste"), None),
            ("menace", Some(KeywordAbility::Menace), Some("menace"), None),
            ("reach", Some(KeywordAbility::Reach), Some("reach"), None),
            ("infect", None, Some("infect"), None),
            (
                "indestructible",
                None,
                Some("indestructible"),
                Some(ExtendedCombatKeywords::INDESTRUCTIBLE),
            ),
            ("hexproof", None, Some("hexproof"), None),
        ] {
            if seg.contains(needle) {
                for &cid in &team {
                    if let Some(kw) = kw_opt {
                        let _ = ctx.obj_keywords.entry(cid).or_default().insert(kw);
                    }
                    if let Some(key) = key_opt {
                        let _ = ctx
                            .obj_keyword_names
                            .entry(cid)
                            .or_default()
                            .insert(key.to_owned());
                    }
                    if let Some(ext) = ext_opt {
                        let entry = ctx
                            .obj_ext_keywords
                            .entry(cid)
                            .or_insert(ExtendedCombatKeywords::NONE);
                        *entry = entry.union(ext);
                    }
                }
            }
        }
    }
}

/// Applies CR 613.1b control-changing effects (`gain control of target ...`).
fn exec_gain_control(
    clause: &str,
    controller: PlayerId,
    target_perm: Option<ObjectId>,
    state: &mut GameState,
) {
    if !clause.contains("gain control of target") {
        return;
    }
    let Some(tid) = target_perm else {
        return;
    };
    let Some(old_ctrl) = state.permanents.get(&tid).map(|p| p.controller) else {
        return;
    };
    if old_ctrl != controller {
        let old_bf = zone_key(ZoneKind::Battlefield, Some(old_ctrl));
        if let Some(z) = state.zones.get_mut(&old_bf) {
            let _ = z.remove(tid);
        }
        ensure_zone(state, ZoneKind::Battlefield, Some(controller)).push_top(tid);
    }
    if let Some(perm) = state.permanents.get_mut(&tid) {
        perm.controller = controller;
        if clause.contains("untap it") || clause.contains("untap that creature") {
            perm.tapped_state = TapState::Untapped;
        }
    }
}

fn brace_depth_delta(s: &str) -> i32 {
    let mut delta = 0i32;
    for ch in s.chars() {
        if ch == '{' {
            delta = delta.saturating_add(1);
        } else if ch == '}' {
            delta = delta.saturating_sub(1);
        }
    }
    delta
}

/// Recognizes `try { execute(); ... } catch (AssertionError|Throwable ...) { ... }`
/// blocks so expected-error tests run honestly instead of failing at `} catch`.
/// Non-`execute()` `try/catch` blocks are left untouched (honestly unsupported).
fn preprocess_try_catch(stmts: Vec<String>, expect_error: &mut bool) -> Vec<String> {
    let mut out = Vec::with_capacity(stmts.len());
    let mut idx = 0usize;
    while idx < stmts.len() {
        let t = stmts[idx].trim();
        let is_try = t == "try {" || t.starts_with("try {");
        if is_try {
            let mut joined_block = t.to_owned();
            let mut end_idx = idx;
            let mut depth = brace_depth_delta(&joined_block);
            while end_idx + 1 < stmts.len() && (depth > 0 || !joined_block.contains("catch")) {
                end_idx += 1;
                let next_t = stmts[end_idx].trim();
                joined_block.push(' ');
                joined_block.push_str(next_t);
                depth = depth.saturating_add(brace_depth_delta(next_t));
                if depth == 0 && joined_block.contains("catch") {
                    break;
                }
            }
            if joined_block.contains("execute()")
                && (joined_block.contains("catch (AssertionError")
                    || joined_block.contains("catch (Throwable")
                    || joined_block.contains("catch (Exception")
                    || joined_block.contains("catch (UnsupportedOperationException")
                    || joined_block.contains("catch (IllegalArgumentException")
                    || joined_block.contains("catch (IllegalStateException")
                    || joined_block.contains("catch (RuntimeException")
                    || joined_block.contains("catch (Error"))
            {
                *expect_error = true;
                idx = end_idx + 1;
                continue;
            }
        }
        out.push(stmts[idx].clone());
        idx += 1;
    }
    out
}

/// Parses a strictly safe, deterministic subset of `runCode(...)` lambdas
/// (`playerX.setLife(N)` and `Assert.assertEquals(expected, playerX.getLife()/size())`).
/// Arbitrary lambdas calling unknown Java APIs return `None` (honestly rejected).
fn parse_safe_run_code_lambda(
    stmt: &str,
    int_vars: &BTreeMap<String, i32>,
    string_vars: &BTreeMap<String, String>,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
) -> Option<Vec<LiveExecIrOp>> {
    let (head, lambda_body) = stmt.split_once("->")?;
    let outer_player: Option<ExecSeat> = head
        .strip_prefix("runCode(")
        .and_then(|r| r.split_once(", (").map(|(pre, _)| pre).or(Some(r)))
        .and_then(split_java_args)
        .and_then(|a| a.get(3).and_then(|p| ExecSeat::parse(p)));
    let resolve_run_code_seat = |raw: &str| -> Option<ExecSeat> {
        let t = raw.trim();
        if t == "player" {
            outer_player
        } else {
            ExecSeat::parse(t)
        }
    };
    let trimmed = lambda_body
        .trim()
        .strip_suffix(')')
        .unwrap_or(lambda_body.trim())
        .trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut ops = Vec::new();
    for raw_piece in trimmed.split(';') {
        let no_comment = raw_piece.split("//").next().unwrap_or(raw_piece);
        let s = no_comment.trim();
        if s.is_empty() {
            continue;
        }
        if let Some(inner) = s.strip_prefix("assertLife(")
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
            && args.len() == 2
            && let Some(player) = resolve_run_code_seat(&args[0])
            && let Some(expected) = eval_int_expr(&args[1], int_vars)
        {
            ops.push(LiveExecIrOp::AssertLife { player, expected });
            continue;
        }
        if let Some(inner) = s.strip_prefix("assertTapped(")
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            match args.len() {
                2 => {
                    if let (Some(card_name), Some(expected)) =
                        (resolve_arg_str(&args[0], string_vars), parse_bool(&args[1]))
                    {
                        ops.push(LiveExecIrOp::AssertTapped {
                            player: outer_player,
                            card_name,
                            expected,
                        });
                        continue;
                    }
                }
                3 => {
                    if let (Some(player), Some(card_name), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        resolve_arg_str(&args[1], string_vars),
                        parse_bool(&args[2]),
                    ) {
                        ops.push(LiveExecIrOp::AssertTapped {
                            player: Some(player),
                            card_name,
                            expected,
                        });
                        continue;
                    }
                }
                _ => {}
            }
            return None;
        }
        if let Some(inner) = s.strip_prefix("assertPermanentCount(")
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            match args.len() {
                2 => {
                    if let (Some(player), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        eval_int_expr(&args[1], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertPermanentCount {
                            player,
                            card_name: None,
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                3 => {
                    if let (Some(player), Some(card_name), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        resolve_arg_str(&args[1], string_vars),
                        eval_int_expr(&args[2], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertPermanentCount {
                            player,
                            card_name: Some(card_name),
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                _ => {}
            }
            return None;
        }
        if let Some(inner) = s.strip_prefix("assertHandCount(")
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            match args.len() {
                2 => {
                    if let (Some(player), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        eval_int_expr(&args[1], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertHandCount {
                            player,
                            card_name: None,
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                3 => {
                    if let (Some(player), Some(card_name), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        resolve_arg_str(&args[1], string_vars),
                        eval_int_expr(&args[2], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertHandCount {
                            player,
                            card_name: Some(card_name),
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                _ => {}
            }
            return None;
        }
        if let Some(inner) = s.strip_prefix("assertGraveyardCount(")
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            match args.len() {
                2 => {
                    if let (Some(player), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        eval_int_expr(&args[1], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertGraveyardCount {
                            player,
                            card_name: None,
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                3 => {
                    if let (Some(player), Some(card_name), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        resolve_arg_str(&args[1], string_vars),
                        eval_int_expr(&args[2], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertGraveyardCount {
                            player,
                            card_name: Some(card_name),
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                _ => {}
            }
            return None;
        }
        if let Some(inner) = s.strip_prefix("assertExileCount(")
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            match args.len() {
                1 => {
                    if let Some(expected) = eval_int_expr(&args[0], int_vars) {
                        ops.push(LiveExecIrOp::AssertExileCount {
                            player: None,
                            card_name: None,
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                2 => {
                    if let (Some(card_name), Some(expected)) = (
                        resolve_arg_str(&args[0], string_vars),
                        eval_int_expr(&args[1], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertExileCount {
                            player: None,
                            card_name: Some(card_name),
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                3 => {
                    if let (Some(player), Some(card_name), Some(expected)) = (
                        resolve_run_code_seat(&args[0]),
                        resolve_arg_str(&args[1], string_vars),
                        eval_int_expr(&args[2], int_vars),
                    ) {
                        ops.push(LiveExecIrOp::AssertExileCount {
                            player: Some(player),
                            card_name: Some(card_name),
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                        continue;
                    }
                }
                _ => {}
            }
            return None;
        }
        if let Some((seat_raw, rest)) = s.split_once(".setLife(")
            && let Some(player) = resolve_run_code_seat(seat_raw)
            && let Some(arg_raw) = rest.split(',').next()
            && let Some(life) = eval_int_expr(arg_raw.trim_end_matches(')').trim(), int_vars)
        {
            ops.push(LiveExecIrOp::SetLife { player, life });
            continue;
        }
        if let Some(prefix) = s.strip_prefix("checkGraveyardSize(")
            && let Some(close) = prefix.rfind(')')
            && let Some(args) = split_java_args(&prefix[..close])
            && args.len() == 3
            && let Some(player) = resolve_run_code_seat(&args[1])
            && let Some(expected) = eval_int_expr(&args[2], int_vars)
        {
            ops.push(LiveExecIrOp::AssertPlayerStat {
                player,
                stat: "graveyard",
                expected,
            });
            continue;
        }
        if let Some(prefix) = s.strip_prefix("checkRadCounters(")
            && let Some(close) = prefix.rfind(')')
            && let Some(args) = split_java_args(&prefix[..close])
            && args.len() == 5
        {
            let seats = [ExecSeat(0), ExecSeat(1), ExecSeat(2), ExecSeat(3)];
            let mut ok = true;
            for (idx, seat) in seats.into_iter().enumerate() {
                if let Some(expected) = eval_int_expr(&args[idx + 1], int_vars) {
                    ops.push(LiveExecIrOp::AssertPlayerCounterCount {
                        player: seat,
                        counter_type: "RAD".to_owned(),
                        expected: u32::try_from(expected.max(0)).unwrap_or(0),
                    });
                } else {
                    ok = false;
                    break;
                }
            }
            if ok {
                continue;
            }
            return None;
        }
        if let Some((prefix, counter_type)) = s
            .strip_prefix("checkEnergyCount(")
            .map(|r| (r, "ENERGY"))
            .or_else(|| s.strip_prefix("checkRadCounterCount(").map(|r| (r, "RAD")))
            .or_else(|| s.strip_prefix("checkRadCounters(").map(|r| (r, "RAD")))
            && let Some(close) = prefix.rfind(')')
            && let Some(args) = split_java_args(&prefix[..close])
            && args.len() == 3
            && let Some(player) = resolve_run_code_seat(&args[1])
            && let Some(expected) = eval_int_expr(&args[2], int_vars)
        {
            ops.push(LiveExecIrOp::AssertPlayerCounterCount {
                player,
                counter_type: counter_type.to_owned(),
                expected: u32::try_from(expected.max(0)).unwrap_or(0),
            });
            continue;
        }
        if let Some(inner) = s
            .strip_prefix("Assert.assertEquals(")
            .or_else(|| s.strip_prefix("assertEquals("))
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            let (exp_arg, act_arg) = match args.len() {
                2 => (&args[0], &args[1]),
                3 => (&args[1], &args[2]),
                _ => return None,
            };
            if let (Some(expected), Some((player, stat))) = (
                eval_int_expr(exp_arg, int_vars),
                parse_player_stat_query(act_arg),
            ) {
                ops.push(LiveExecIrOp::AssertPlayerStat {
                    player,
                    stat,
                    expected,
                });
                continue;
            }
            if let (Some((player, stat)), Some(expected)) = (
                parse_player_stat_query(exp_arg),
                eval_int_expr(act_arg, int_vars),
            ) {
                ops.push(LiveExecIrOp::AssertPlayerStat {
                    player,
                    stat,
                    expected,
                });
                continue;
            }
            if let (Some(expected), Some((player, card_name, stat))) = (
                eval_int_expr(exp_arg, int_vars),
                parse_perm_var_stat(act_arg, perm_vars, string_vars),
            ) {
                ops.push(LiveExecIrOp::AssertPermStat {
                    player,
                    card_name,
                    stat,
                    expected,
                });
                continue;
            }
            if let (Some((player, card_name, stat)), Some(expected)) = (
                parse_perm_var_stat(exp_arg, perm_vars, string_vars),
                eval_int_expr(act_arg, int_vars),
            ) {
                ops.push(LiveExecIrOp::AssertPermStat {
                    player,
                    card_name,
                    stat,
                    expected,
                });
                continue;
            }
            if let (Some(expected), Some((player, card_name))) = (
                eval_int_expr(exp_arg, int_vars),
                parse_perm_attachments_size(act_arg, perm_vars, string_vars),
            ) {
                ops.push(LiveExecIrOp::AssertPermAttachmentsSize {
                    player,
                    card_name,
                    op: "==",
                    expected: usize::try_from(expected.max(0)).unwrap_or(0),
                });
                continue;
            }
            if let (Some(expected), Some(stat)) = (
                eval_int_expr(exp_arg, int_vars),
                parse_game_stat_query(act_arg),
            ) {
                ops.push(LiveExecIrOp::AssertGameStat { stat, expected });
                continue;
            }
            if let (Some(expected_player), Some(query)) =
                (parse_player_id_expr(exp_arg), parse_game_id_query(act_arg))
            {
                ops.push(LiveExecIrOp::AssertGameIdQuery {
                    query,
                    expected_player,
                });
                continue;
            }
            return None;
        }
        if let Some((inner, mut expected_bool)) = s
            .strip_prefix("Assert.assertTrue(")
            .or_else(|| s.strip_prefix("assertTrue("))
            .map(|r| (r, true))
            .or_else(|| {
                s.strip_prefix("Assert.assertFalse(")
                    .or_else(|| s.strip_prefix("assertFalse("))
                    .map(|r| (r, false))
            })
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            let mut cond_raw = match args.len() {
                1 => args[0].trim(),
                2 => args[1].trim(),
                _ => return None,
            };
            if let Some(neg) = cond_raw.strip_prefix('!') {
                expected_bool = !expected_bool;
                cond_raw = neg.trim();
            }
            let cond_arg = cond_raw;
            if let Some((player, query)) = parse_player_state_bool(cond_arg) {
                ops.push(LiveExecIrOp::AssertPlayerStateBool {
                    player,
                    query,
                    expected: expected_bool,
                });
                continue;
            }
            if let Some(query) = parse_game_state_bool(cond_arg) {
                ops.push(LiveExecIrOp::AssertGameStateBool {
                    query,
                    expected: expected_bool,
                });
                continue;
            }
            if let Some((query, expected_player)) = parse_game_id_equals(cond_arg) {
                if expected_bool {
                    ops.push(LiveExecIrOp::AssertGameIdQuery {
                        query,
                        expected_player,
                    });
                    continue;
                }
                return None;
            }
            if expected_bool
                && let Some((player, stat, op, rhs)) = parse_player_stat_cmp(cond_arg, int_vars)
            {
                ops.push(LiveExecIrOp::AssertPlayerStatCmp {
                    player,
                    stat,
                    op,
                    rhs,
                });
                continue;
            }
            if let Some((player, card_name, sub_type)) =
                parse_perm_var_has_subtype(cond_arg, perm_vars, string_vars)
            {
                ops.push(LiveExecIrOp::AssertSubtype {
                    player,
                    card_name,
                    subtype: sub_type,
                    expected: expected_bool,
                });
                continue;
            }
            if let Some((player, card_name, kw)) =
                parse_perm_has_keyword(cond_arg, perm_vars, string_vars)
            {
                ops.push(LiveExecIrOp::AssertPermHasKeyword {
                    player,
                    card_name,
                    keyword: kw,
                    expected: expected_bool,
                });
                continue;
            }
            if let Some((player, card_name, color)) =
                parse_perm_color_query(cond_arg, perm_vars, string_vars)
            {
                ops.push(LiveExecIrOp::AssertPermColor {
                    player,
                    card_name,
                    color,
                    expected: expected_bool,
                });
                continue;
            }
            if let Some((player, card_name)) =
                parse_perm_is_colorless(cond_arg, perm_vars, string_vars)
            {
                ops.push(LiveExecIrOp::AssertPermBool {
                    player,
                    card_name,
                    query: "isColorless",
                    expected: expected_bool,
                });
                continue;
            }
            if let Some((player, card_name, query, flag)) =
                parse_perm_bool_query(cond_arg, perm_vars, string_vars)
            {
                ops.push(LiveExecIrOp::AssertPermBool {
                    player,
                    card_name,
                    query,
                    expected: if flag { expected_bool } else { !expected_bool },
                });
                continue;
            }
            if expected_bool
                && let Some((player, card_name, op, expected)) =
                    parse_perm_attachments_size_cmp(cond_arg, perm_vars, string_vars, int_vars)
            {
                ops.push(LiveExecIrOp::AssertPermAttachmentsSize {
                    player,
                    card_name,
                    op,
                    expected,
                });
                continue;
            }
            if let Some((player, card_name)) =
                parse_perm_var_is_tapped(cond_arg, perm_vars, string_vars)
            {
                ops.push(LiveExecIrOp::AssertTapped {
                    player,
                    card_name,
                    expected: expected_bool,
                });
                continue;
            }
            return None;
        }
        if let Some((inner, expected_exists)) = s
            .strip_prefix("Assert.assertNotNull(")
            .or_else(|| s.strip_prefix("assertNotNull("))
            .map(|r| (r, true))
            .or_else(|| {
                s.strip_prefix("Assert.assertNull(")
                    .or_else(|| s.strip_prefix("assertNull("))
                    .map(|r| (r, false))
            })
            && let Some(close) = inner.rfind(')')
            && let Some(args) = split_java_args(&inner[..close])
        {
            let target_arg = match args.len() {
                1 => args[0].trim(),
                2 => args[1].trim(),
                _ => return None,
            };
            if let Some((player, card_name)) = perm_vars.get(target_arg) {
                ops.push(LiveExecIrOp::AssertPermExists {
                    player: *player,
                    card_name: card_name.clone(),
                    expected: expected_exists,
                });
                continue;
            }
            return None;
        }
        return None;
    }
    if ops.is_empty() { None } else { Some(ops) }
}

fn resolve_perm_ref(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    if let Some(found) = perm_vars.get(t) {
        return Some(found.clone());
    }
    let inner = t
        .strip_prefix("getPermanent(")
        .and_then(|s| s.strip_suffix(')'))?;
    let args = split_java_args(inner)?;
    if args.len() != 1 && args.len() != 2 {
        return None;
    }
    let card_name = resolve_arg_str(&args[0], string_vars)?;
    let seat = if args.len() == 2 {
        let raw_p = args[1].trim();
        let clean_p = raw_p.strip_suffix(".getId()").unwrap_or(raw_p).trim();
        ExecSeat::parse(clean_p)
    } else {
        None
    };
    Some((seat, card_name))
}

fn parse_player_id_expr(raw: &str) -> Option<ExecSeat> {
    let t = raw.trim();
    let seat_s = t.strip_suffix(".getId()")?.trim();
    ExecSeat::parse(seat_s)
}

fn parse_perm_id_ref(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let pref = t.strip_suffix(".getId()")?;
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_game_stat_query(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "currentGame.getTurnNum()" | "game.getTurnNum()" => Some("turnNum"),
        _ => None,
    }
}

fn parse_game_id_query(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "currentGame.getMonarchId()" | "game.getMonarchId()" => Some("monarchId"),
        "currentGame.getActivePlayerId()" | "game.getActivePlayerId()" => Some("activePlayerId"),
        _ => None,
    }
}

fn parse_game_id_equals(raw: &str) -> Option<(&'static str, ExecSeat)> {
    let t = raw.trim();
    let (lhs, rest) = t.split_once(".equals(")?;
    let rhs = rest.strip_suffix(')')?.trim();
    if let (Some(q), Some(seat)) = (parse_game_id_query(lhs), parse_player_id_expr(rhs)) {
        return Some((q, seat));
    }
    if let (Some(seat), Some(q)) = (parse_player_id_expr(lhs), parse_game_id_query(rhs)) {
        return Some((q, seat));
    }
    None
}

fn parse_perm_var_stat(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String, &'static str)> {
    let t = raw.trim();
    for (suffix, stat) in [
        (".getPower().getValue()", "power"),
        (".getToughness().getValue()", "toughness"),
        (".getManaValue()", "mana_value"),
        (".getDamage()", "damage"),
    ] {
        if let Some(pref) = t.strip_suffix(suffix)
            && let Some(res) = resolve_perm_ref(pref, perm_vars, string_vars)
        {
            return Some((res.0, res.1, stat));
        }
    }
    None
}

fn parse_perm_var_has_subtype(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String, String)> {
    let t = raw.trim();
    let (pref, rest) = t.split_once(".hasSubtype(")?;
    let (player, card_name) = resolve_perm_ref(pref, perm_vars, string_vars)?;
    let sub_raw = rest.split(',').next()?.trim().trim_end_matches(')');
    let sub = sub_raw.strip_prefix("SubType.").unwrap_or(sub_raw).trim();
    if sub.is_empty() {
        return None;
    }
    Some((player, card_name, sub.to_owned()))
}

fn parse_perm_var_is_tapped(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let pref = t.strip_suffix(".isTapped()")?;
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_perm_has_keyword(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String, String)> {
    let t = raw.trim();
    let (pref, rest) = t
        .split_once(".getAbilities().contains(")
        .or_else(|| t.split_once(".getAbilities().containsRule("))?;
    let (player, card_name) = resolve_perm_ref(pref, perm_vars, string_vars)?;
    let arg = rest.strip_suffix(')')?.trim();
    let cls = arg.strip_suffix(".getInstance()")?.trim();
    let kw_raw = cls.strip_suffix("Ability")?;
    let kw = normalize_keyword_key(kw_raw);
    if kw.is_empty() {
        return None;
    }
    Some((player, card_name, kw))
}

fn parse_perm_color_query(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String, Color)> {
    let t = raw.trim();
    let (pref, rest) = t
        .split_once(".getColor(currentGame).")
        .or_else(|| t.split_once(".getColor(game)."))?;
    let (player, card_name) = resolve_perm_ref(pref, perm_vars, string_vars)?;
    let color = match rest.trim() {
        "isWhite()" => Color::White,
        "isBlue()" => Color::Blue,
        "isBlack()" => Color::Black,
        "isRed()" => Color::Red,
        "isGreen()" => Color::Green,
        _ => return None,
    };
    Some((player, card_name, color))
}

fn parse_perm_is_colorless(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let (pref, rest) = t
        .split_once(".getColor(currentGame).")
        .or_else(|| t.split_once(".getColor(game)."))?;
    if rest.trim() != "isColorless()" {
        return None;
    }
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_player_counter_count(raw: &str) -> Option<(ExecSeat, String)> {
    let t = raw.trim();
    let (pref, rest) = t.split_once(".getCountersCount(")?;
    let seat = ExecSeat::parse(pref.trim())?;
    let ct_raw = rest.strip_suffix(')')?.trim();
    let ct = ct_raw.strip_prefix("CounterType.").unwrap_or(ct_raw).trim();
    if ct.is_empty() {
        return None;
    }
    Some((seat, ct.to_owned()))
}

fn parse_player_mana_pool_get(raw: &str) -> Option<(ExecSeat, Option<Color>)> {
    let t = raw.trim();
    for (suffix, color) in [
        (".getManaPool().getWhite()", Some(Color::White)),
        (".getManaPool().getBlue()", Some(Color::Blue)),
        (".getManaPool().getBlack()", Some(Color::Black)),
        (".getManaPool().getRed()", Some(Color::Red)),
        (".getManaPool().getGreen()", Some(Color::Green)),
        (".getManaPool().getColorless()", None),
    ] {
        if let Some(pref) = t.strip_suffix(suffix)
            && let Some(seat) = ExecSeat::parse(pref.trim())
        {
            return Some((seat, color));
        }
    }
    let (pref, rest) = t.split_once(".getManaPool().get(")?;
    let seat = ExecSeat::parse(pref.trim())?;
    let mt = rest.strip_suffix(')')?.trim();
    let color = match mt {
        "ManaType.WHITE" => Some(Color::White),
        "ManaType.BLUE" => Some(Color::Blue),
        "ManaType.BLACK" => Some(Color::Black),
        "ManaType.RED" => Some(Color::Red),
        "ManaType.GREEN" => Some(Color::Green),
        "ManaType.COLORLESS" => None,
        _ => return None,
    };
    Some((seat, color))
}

fn parse_game_battlefield_count(raw: &str) -> Option<Option<CardType>> {
    let t = raw.trim();
    if t == "currentGame.getBattlefield().getAllActivePermanents().size()"
        || t == "game.getBattlefield().getAllActivePermanents().size()"
    {
        return Some(None);
    }
    let rest = t
        .strip_prefix("currentGame.getBattlefield().getAllActivePermanents(")
        .or_else(|| t.strip_prefix("game.getBattlefield().getAllActivePermanents("))?;
    let inner = rest.strip_suffix(").size()")?;
    let ct_tok = inner.split(',').next()?.trim();
    let ct = match ct_tok {
        "CardType.CREATURE" => CardType::Creature,
        "CardType.LAND" => CardType::Land,
        "CardType.ARTIFACT" => CardType::Artifact,
        "CardType.ENCHANTMENT" => CardType::Enchantment,
        "CardType.PLANESWALKER" => CardType::Planeswalker,
        _ => return None,
    };
    Some(Some(ct))
}

fn parse_player_mana_str_query(raw: &str) -> Option<(ExecSeat, &'static str)> {
    let t = raw.trim();
    for (suffix, query) in [
        (".getManaAvailable(currentGame).toString()", "manaAvailable"),
        (".getManaAvailable(game).toString()", "manaAvailable"),
        (".getManaPool().getMana().toString()", "manaPool"),
    ] {
        if let Some(pref) = t.strip_suffix(suffix)
            && let Some(seat) = ExecSeat::parse(pref.trim())
        {
            return Some((seat, query));
        }
    }
    None
}

fn parse_player_mana_str_equals(
    raw: &str,
    string_vars: &BTreeMap<String, String>,
) -> Option<(ExecSeat, &'static str, String)> {
    let t = raw.trim();
    let (lhs, rest) = t.split_once(".equals(")?;
    let rhs = rest.strip_suffix(')')?;
    let (seat, query) = parse_player_mana_str_query(lhs)?;
    let expected = resolve_arg_str(rhs, string_vars)?;
    Some((seat, query, expected))
}

fn eval_distribute_values_eq(
    exp_arg: &str,
    act_arg: &str,
    int_vars: &BTreeMap<String, i32>,
) -> Option<(Vec<i32>, Vec<i32>)> {
    let (list_raw, call_raw) = if act_arg.trim().starts_with("CardUtil.distributeValues(") {
        (exp_arg.trim(), act_arg.trim())
    } else if exp_arg.trim().starts_with("CardUtil.distributeValues(") {
        (act_arg.trim(), exp_arg.trim())
    } else {
        return None;
    };
    let list_inner = list_raw
        .strip_prefix("Arrays.asList(")
        .and_then(|s| s.strip_suffix(')'))?;
    let mut expected = Vec::new();
    if !list_inner.trim().is_empty() {
        for part in split_java_args(list_inner)? {
            expected.push(eval_int_expr(&part, int_vars)?);
        }
    }
    let call_inner = call_raw
        .strip_prefix("CardUtil.distributeValues(")
        .and_then(|s| s.strip_suffix(')'))?;
    let cargs = split_java_args(call_inner)?;
    if cargs.len() != 3 {
        return None;
    }
    let count = eval_int_expr(&cargs[0], int_vars)?;
    let min = eval_int_expr(&cargs[1], int_vars)?;
    let max = eval_int_expr(&cargs[2], int_vars)?;
    let mut actual = Vec::new();
    if count > 0 && min <= max {
        if min == max {
            actual.push(min);
        } else {
            let range = i64::from(max) - i64::from(min) + 1;
            if range <= i64::from(count) {
                for i in 0..range {
                    actual.push(min.saturating_add(i32::try_from(i).unwrap_or(0)));
                }
            } else {
                let step = (f64::from(max) - f64::from(min)) / f64::from(count - 1);
                for i in 0..count {
                    let off = (f64::from(i) * step).round() as i32;
                    actual.push(min.saturating_add(off));
                }
            }
        }
    }
    Some((expected, actual))
}

fn parse_player_zone_edge_name(raw: &str) -> Option<(ExecSeat, ZoneKind, bool)> {
    let t = raw.trim();
    for (suffix, zone, from_top) in [
        (
            ".getLibrary().getFromTop(currentGame).getName()",
            ZoneKind::Library,
            true,
        ),
        (
            ".getLibrary().getFromTop(game).getName()",
            ZoneKind::Library,
            true,
        ),
        (
            ".getLibrary().getFromBottom(currentGame).getName()",
            ZoneKind::Library,
            false,
        ),
        (
            ".getLibrary().getFromBottom(game).getName()",
            ZoneKind::Library,
            false,
        ),
    ] {
        if let Some(pref) = t.strip_suffix(suffix)
            && let Some(seat) = ExecSeat::parse(pref.trim())
        {
            return Some((seat, zone, from_top));
        }
    }
    None
}

fn parse_perm_bool_query(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String, &'static str, bool)> {
    let t = raw.trim();
    if let Some(pref) = t.strip_suffix(" instanceof PermanentToken")
        && let Some((player, card_name)) = resolve_perm_ref(pref, perm_vars, string_vars)
    {
        return Some((player, card_name, "isToken", true));
    }
    if let Some(pref) = t.strip_suffix(".getAttachedTo() == null")
        && let Some((player, card_name)) = resolve_perm_ref(pref, perm_vars, string_vars)
    {
        return Some((player, card_name, "attachedToNull", true));
    }
    if let Some(pref) = t.strip_suffix(".getAttachedTo() != null")
        && let Some((player, card_name)) = resolve_perm_ref(pref, perm_vars, string_vars)
    {
        return Some((player, card_name, "attachedToNull", false));
    }
    for (suffix, query) in [
        (".isLegendary(currentGame)", "isLegendary"),
        (".isLegendary(game)", "isLegendary"),
        (".isArtifact(currentGame)", "isArtifact"),
        (".isArtifact(game)", "isArtifact"),
        (".isCreature(currentGame)", "isCreature"),
        (".isCreature(game)", "isCreature"),
        (".isEnchantment(currentGame)", "isEnchantment"),
        (".isEnchantment(game)", "isEnchantment"),
        (".isLand(currentGame)", "isLand"),
        (".isLand(game)", "isLand"),
        (".isPlaneswalker(currentGame)", "isPlaneswalker"),
        (".isPlaneswalker(game)", "isPlaneswalker"),
        (
            ".getCardType(currentGame).contains(CardType.ARTIFACT)",
            "isArtifact",
        ),
        (
            ".getCardType(currentGame).contains(CardType.CREATURE)",
            "isCreature",
        ),
        (
            ".getCardType(currentGame).contains(CardType.ENCHANTMENT)",
            "isEnchantment",
        ),
        (
            ".getCardType(currentGame).contains(CardType.LAND)",
            "isLand",
        ),
        (
            ".getCardType(currentGame).contains(CardType.PLANESWALKER)",
            "isPlaneswalker",
        ),
        (".getAttachments().isEmpty()", "attachmentsEmpty"),
        (".getCounters(currentGame).isEmpty()", "countersEmpty"),
        (".getCounters(game).isEmpty()", "countersEmpty"),
    ] {
        if let Some(pref) = t.strip_suffix(suffix)
            && let Some((player, card_name)) = resolve_perm_ref(pref, perm_vars, string_vars)
        {
            return Some((player, card_name, query, true));
        }
    }
    None
}

fn parse_perm_attachments_size(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let pref = t.strip_suffix(".getAttachments().size()")?;
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_perm_attachments_size_cmp(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
    int_vars: &BTreeMap<String, i32>,
) -> Option<(Option<ExecSeat>, String, &'static str, usize)> {
    let t = raw.trim();
    for op in ["<=", ">=", "==", "!=", "<", ">"] {
        if let Some((lhs, rhs)) = t.split_once(op)
            && let Some((player, card_name)) =
                parse_perm_attachments_size(lhs, perm_vars, string_vars)
            && let Some(val) = eval_int_expr(rhs, int_vars)
        {
            return Some((
                player,
                card_name,
                op,
                usize::try_from(val.max(0)).unwrap_or(0),
            ));
        }
    }
    None
}

fn parse_perm_name_query(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let pref = t.strip_suffix(".getName()")?;
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_perm_controller_query(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let pref = t.strip_suffix(".getControllerId()")?;
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_perm_attached_to_query(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String)> {
    let t = raw.trim();
    let pref = t.strip_suffix(".getAttachedTo()")?;
    resolve_perm_ref(pref, perm_vars, string_vars)
}

fn parse_perm_var_counter(
    raw: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    string_vars: &BTreeMap<String, String>,
) -> Option<(Option<ExecSeat>, String, String)> {
    let t = raw.trim();
    let (pref, rest) = t.split_once(".getCounters(")?;
    let (player, card_name) = resolve_perm_ref(pref, perm_vars, string_vars)?;
    let (_, after_gc) = rest.split_once(".getCount(")?;
    let ct_raw = after_gc.trim().trim_end_matches(')').trim();
    if ct_raw.is_empty() {
        return None;
    }
    Some((player, card_name, ct_raw.to_owned()))
}

fn parse_mana_options_size_call(
    raw: &str,
    mana_option_vars: &BTreeSet<String>,
) -> Option<(String, usize)> {
    let t = raw.trim();
    let var = t.strip_suffix(".size()")?.trim();
    if mana_option_vars.contains(var) {
        Some((var.to_owned(), 0))
    } else {
        None
    }
}

fn parse_mana_options_empty_call(raw: &str, mana_option_vars: &BTreeSet<String>) -> Option<String> {
    let t = raw.trim();
    let var = t.strip_suffix(".isEmpty()")?.trim();
    if mana_option_vars.contains(var) {
        Some(var.to_owned())
    } else {
        None
    }
}

fn parse_player_stat_query(raw: &str) -> Option<(ExecSeat, &'static str)> {
    let t = raw.trim();
    if let Some(inner) = t
        .strip_prefix("getHandCards(")
        .and_then(|s| s.strip_suffix(").size()"))
        && let Some(seat) = ExecSeat::parse(inner.trim())
    {
        return Some((seat, "hand"));
    }
    for (suffix, stat) in [
        (".getLife()", "life"),
        (".getHand().size()", "hand"),
        (".getGraveyard().size()", "graveyard"),
        (".getExile().size()", "exile"),
        (".getLibrary().size()", "library"),
        (".getBattlefield().size()", "battlefield"),
        (".getLandsPlayed()", "landsPlayed"),
        (".getManaPool().count()", "manaPool"),
    ] {
        if let Some(prefix) = t.strip_suffix(suffix) {
            let p_trim = prefix.trim();
            if let Some(seat) = ExecSeat::parse(p_trim) {
                return Some((seat, stat));
            }
            if let Some(inner) = p_trim
                .strip_prefix("currentGame.getPlayer(")
                .and_then(|s| s.strip_suffix(".getId())"))
                && let Some(seat) = ExecSeat::parse(inner.trim())
            {
                return Some((seat, stat));
            }
        }
    }
    None
}

fn parse_player_state_bool(raw: &str) -> Option<(ExecSeat, &'static str)> {
    let t = raw.trim();
    for (suffix, query) in [(".hasLost()", "hasLost"), (".isInGame()", "isInGame")] {
        if let Some(prefix) = t.strip_suffix(suffix)
            && let Some(seat) = ExecSeat::parse(prefix.trim())
        {
            return Some((seat, query));
        }
    }
    None
}

fn parse_game_state_bool(raw: &str) -> Option<&'static str> {
    match raw.trim() {
        "currentGame.hasEnded()" => Some("hasEnded"),
        "currentGame.isADraw()" => Some("isADraw"),
        _ => None,
    }
}

fn parse_player_stat_cmp(
    raw: &str,
    int_vars: &BTreeMap<String, i32>,
) -> Option<(ExecSeat, &'static str, &'static str, i32)> {
    let t = raw.trim();
    for op in ["<=", ">=", "==", "!=", "<", ">"] {
        if let Some((lhs, rhs)) = t.split_once(op)
            && let Some((player, stat)) = parse_player_stat_query(lhs)
            && let Some(val) = eval_int_expr(rhs, int_vars)
        {
            return Some((player, stat, op, val));
        }
    }
    None
}

fn eval_pure_int_call(raw: &str, string_vars: &BTreeMap<String, String>) -> Option<i32> {
    let t = raw.trim();
    let inner = t
        .strip_prefix("CardUtil.parseCardNumberAsInt(")
        .and_then(|s| s.strip_suffix(')'))?;
    let s = resolve_arg_str(inner, string_vars)?;
    let digits: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return Some(0);
    }
    digits.parse::<i32>().ok()
}

fn eval_pure_str_call(
    raw: &str,
    string_vars: &BTreeMap<String, String>,
    int_vars: &BTreeMap<String, i32>,
) -> Option<String> {
    let t = raw.trim();
    if let Some(inner) = t
        .strip_prefix("getColorIdentityString(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let card_name = resolve_arg_str(inner, string_vars)?;
        let empty = BTreeMap::new();
        let spec = lookup_card_hydrated(&card_name, &empty)?;
        let mut out = String::new();
        let or_up = spec.oracle_text.to_ascii_uppercase();
        for (color, ch, tok) in [
            (Color::White, 'W', "{W"),
            (Color::Blue, 'U', "{U"),
            (Color::Black, 'B', "{B"),
            (Color::Red, 'R', "{R"),
            (Color::Green, 'G', "{G"),
        ] {
            let slash_tok = format!("/{ch}}}");
            if spec.color_identity.contains(color)
                || spec.produced_colors.contains(&color)
                || or_up.contains(tok)
                || or_up.contains(&slash_tok)
            {
                out.push(ch);
            }
        }
        return Some(out);
    }
    if let Some(inner) = t
        .strip_prefix("ManaUtil.condenseManaCostString(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let cost = resolve_arg_str(inner, string_vars)?;
        return Some(eval_condense_mana_cost(&cost));
    }
    if let Some(inner) = t
        .strip_prefix("CardUtil.substring(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts = split_java_args(inner)?;
        if parts.len() == 2 {
            let s = resolve_arg_str(&parts[0], string_vars)?;
            let max_len = usize::try_from(eval_int_expr(&parts[1], int_vars)?.max(0)).unwrap_or(0);
            if s.len() <= max_len {
                return Some(s);
            }
            return Some(s.chars().take(max_len).collect());
        }
        if parts.len() == 3 {
            let s = resolve_arg_str(&parts[0], string_vars)?;
            let max_len = usize::try_from(eval_int_expr(&parts[1], int_vars)?.max(0)).unwrap_or(0);
            let ending = resolve_arg_str(&parts[2], string_vars)?;
            if s.len() <= max_len {
                return Some(s);
            }
            let mut cut: String = s.chars().take(max_len).collect();
            cut.push_str(&ending);
            return Some(cut);
        }
    }
    None
}

fn eval_condense_mana_cost(cost: &str) -> String {
    let mut generic = 0u32;
    let mut has_generic = false;
    let mut symbols: Vec<String> = Vec::new();
    let mut cursor = 0usize;
    while let Some(open_rel) = cost[cursor..].find('{') {
        let open = cursor + open_rel;
        let Some(close_rel) = cost[open + 1..].find('}') else {
            break;
        };
        let close = open + 1 + close_rel;
        let tok = &cost[open + 1..close];
        if !tok.is_empty() && tok.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = tok.parse::<u32>() {
                generic = generic.saturating_add(n);
                has_generic = true;
            }
        } else if !tok.is_empty() {
            symbols.push(format!("{{{tok}}}"));
        }
        cursor = close + 1;
    }
    let mut out = String::new();
    if has_generic && (generic > 0 || symbols.is_empty()) {
        out.push('{');
        out.push_str(&generic.to_string());
        out.push('}');
    }
    for s in symbols {
        out.push_str(&s);
    }
    out
}

fn eval_have_same_names(raw: &str, string_vars: &BTreeMap<String, String>) -> Option<bool> {
    let t = raw.trim();
    let inner = t
        .strip_prefix("CardUtil.haveSameNames(")
        .and_then(|s| s.strip_suffix(')'))?;
    let parts = split_java_args(inner)?;
    if parts.len() != 2 && parts.len() != 3 {
        return None;
    }
    let a = resolve_arg_str(&parts[0], string_vars)?;
    let b = resolve_arg_str(&parts[1], string_vars)?;
    let ignore_empty = if parts.len() == 3 {
        parse_bool(&parts[2])?
    } else {
        false
    };
    if a.trim().is_empty() && b.trim().is_empty() {
        return Some(ignore_empty);
    }
    if a.trim().is_empty() || b.trim().is_empty() {
        return Some(false);
    }
    let parts_a: Vec<&str> = a.split(" // ").map(str::trim).collect();
    let parts_b: Vec<&str> = b.split(" // ").map(str::trim).collect();
    Some(
        a.trim().eq_ignore_ascii_case(b.trim())
            || (parts_a.len() == 2
                && parts_b.len() == 1
                && parts_a.iter().any(|p| p.eq_ignore_ascii_case(parts_b[0])))
            || (parts_b.len() == 2
                && parts_a.len() == 1
                && parts_b.iter().any(|p| p.eq_ignore_ascii_case(parts_a[0]))),
    )
}

fn seat_label(seat: ExecSeat) -> Option<&'static str> {
    match seat.0 {
        0 => Some("playerA"),
        1 => Some("playerB"),
        2 => Some("playerC"),
        3 => Some("playerD"),
        _ => None,
    }
}

/// Bridges `xmage_dsl::lower_assert_equals_expr` into an existing
/// [`LiveExecIrOp`] variant without duplicating getter parsing.
fn trace_assertion_to_live_op(assertion: TraceAssertion) -> Option<LiveExecIrOp> {
    match assertion {
        TraceAssertion::Life { player, expected } => Some(LiveExecIrOp::AssertLife {
            player: ExecSeat::parse(&player)?,
            expected,
        }),
        TraceAssertion::PermanentCount {
            player,
            card_name,
            expected,
        } => Some(LiveExecIrOp::AssertPermanentCount {
            player: ExecSeat::parse(&player)?,
            card_name: Some(card_name),
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::HandCount { player, expected } => Some(LiveExecIrOp::AssertHandCount {
            player: ExecSeat::parse(&player)?,
            card_name: None,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::GraveyardCount { player, expected } => {
            Some(LiveExecIrOp::AssertGraveyardCount {
                player: ExecSeat::parse(&player)?,
                card_name: None,
                expected: usize::try_from(expected).ok()?,
            })
        }
        TraceAssertion::PowerToughness {
            player,
            card_name,
            power,
            toughness,
        } => Some(LiveExecIrOp::AssertPowerToughness {
            player: ExecSeat::parse(&player)?,
            card_name,
            expected_power: power,
            expected_toughness: toughness,
        }),
        TraceAssertion::Winner { player } => Some(LiveExecIrOp::AssertPlayerStateBool {
            player: ExecSeat::parse(&player)?,
            query: "hasWon",
            expected: true,
        }),
        TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Library,
            card_name,
            expected,
        } => Some(LiveExecIrOp::AssertLibraryCount {
            player: ExecSeat::parse(&player)?,
            card_name,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Hand,
            card_name,
            expected,
        } => Some(LiveExecIrOp::AssertHandCount {
            player: ExecSeat::parse(&player)?,
            card_name,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Graveyard,
            card_name,
            expected,
        } => Some(LiveExecIrOp::AssertGraveyardCount {
            player: ExecSeat::parse(&player)?,
            card_name,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Battlefield,
            card_name,
            expected,
        } => Some(LiveExecIrOp::AssertPermanentCount {
            player: ExecSeat::parse(&player)?,
            card_name,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::ZoneCardCount {
            player,
            zone: TraceZone::Command,
            card_name,
            expected,
        } => Some(LiveExecIrOp::AssertCommandZoneCount {
            player: ExecSeat::parse(&player)?,
            card_name,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::ZoneCardCount {
            zone: TraceZone::Exile,
            card_name,
            expected,
            ..
        } => Some(LiveExecIrOp::AssertExileCount {
            player: None,
            card_name,
            expected: usize::try_from(expected).ok()?,
        }),
        TraceAssertion::ZoneCardCount {
            zone: TraceZone::Stack,
            ..
        } => None,
        TraceAssertion::CounterCount {
            player,
            card_name,
            counter_kind,
            expected,
        } => Some(LiveExecIrOp::AssertCounterCount {
            player: ExecSeat::parse(&player),
            card_name,
            counter_type: counter_kind,
            expected,
        }),
    }
}

struct DslEvalCtx {
    players: Vec<String>,
    perms: BTreeMap<String, (String, Option<String>)>,
    ints: BTreeMap<String, i64>,
}

fn dsl_ctx_from_live(
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    int_vars: &BTreeMap<String, i32>,
) -> DslEvalCtx {
    let players = vec![
        "playerA".to_owned(),
        "playerB".to_owned(),
        "playerC".to_owned(),
        "playerD".to_owned(),
    ];
    let perms = perm_vars
        .iter()
        .map(|(var, (seat, card))| {
            (
                var.clone(),
                (card.clone(), seat.and_then(seat_label).map(str::to_owned)),
            )
        })
        .collect();
    let ints = int_vars
        .iter()
        .map(|(k, v)| (k.clone(), i64::from(*v)))
        .collect();
    DslEvalCtx {
        players,
        perms,
        ints,
    }
}

fn lower_dsl_assert_equals_op(
    args: &[String],
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    int_vars: &BTreeMap<String, i32>,
) -> Option<LiveExecIrOp> {
    let ctx = dsl_ctx_from_live(perm_vars, int_vars);
    trace_assertion_to_live_op(lower_assert_equals_expr(
        args,
        &ctx.players,
        &ctx.perms,
        &ctx.ints,
    )?)
}

fn lower_dsl_assert_true_op(
    args: &[String],
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    int_vars: &BTreeMap<String, i32>,
) -> Option<LiveExecIrOp> {
    let ctx = dsl_ctx_from_live(perm_vars, int_vars);
    trace_assertion_to_live_op(lower_assert_true_expr(
        args,
        &ctx.players,
        &ctx.perms,
        &ctx.ints,
    )?)
}

fn lower_dsl_assert_false_op(
    args: &[String],
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    int_vars: &BTreeMap<String, i32>,
) -> Option<LiveExecIrOp> {
    let ctx = dsl_ctx_from_live(perm_vars, int_vars);
    trace_assertion_to_live_op(lower_assert_false_expr(
        args,
        &ctx.players,
        &ctx.perms,
        &ctx.ints,
    )?)
}

fn lower_dsl_safe_run_code_ops(
    stmt: &str,
    perm_vars: &BTreeMap<String, (Option<ExecSeat>, String)>,
    int_vars: &BTreeMap<String, i32>,
) -> Option<Vec<LiveExecIrOp>> {
    let ctx = dsl_ctx_from_live(perm_vars, int_vars);
    let assertions = lower_safe_run_code_lambda(stmt, &ctx.players, &ctx.perms, &ctx.ints)?;
    let mut ops = Vec::with_capacity(assertions.len());
    for a in assertions {
        ops.push(trace_assertion_to_live_op(a)?);
    }
    (!ops.is_empty()).then_some(ops)
}

fn parse_method_to_ir(
    body: &str,
    class_consts: &BTreeMap<String, String>,
) -> Result<Vec<LiveExecIrOp>, String> {
    let mut ops = Vec::new();
    let mut string_vars: BTreeMap<String, String> = class_consts.clone();
    let mut int_vars: BTreeMap<String, i32> = BTreeMap::new();
    let mut bool_vars: BTreeMap<String, bool> = BTreeMap::new();

    let raw_lines = strip_line_comments(body);
    let mut pre_ints = BTreeMap::new();
    let mut pre_ints_i64: BTreeMap<String, i64> = BTreeMap::new();
    for line in &raw_lines {
        let t = line.trim().strip_suffix(';').unwrap_or(line.trim()).trim();
        if let Some((name, val)) = parse_int_const_decl(t)
            && let Ok(v32) = i32::try_from(val)
        {
            let _ = pre_ints_i64.insert(name.clone(), val);
            let _ = pre_ints.insert(name, v32);
        } else if let Some(rest) = t.strip_prefix("final ").unwrap_or(t).strip_prefix("int ")
            && let Some((lhs, rhs)) = rest.split_once('=')
            && let Some(val) = eval_int_expr(rhs, &pre_ints)
        {
            let name = lhs.trim().to_owned();
            let _ = pre_ints_i64.insert(name.clone(), i64::from(val));
            let _ = pre_ints.insert(name, val);
        }
    }
    // First apply shared `xmage_dsl` bounded ascending for-loop expansion
    // (atomic cap rollback, single-line `;` splitting, whole-ident subst),
    // then run local pass for decrementing / stepped / arithmetic-bound loops.
    let numbered: Vec<(usize, String)> = raw_lines
        .into_iter()
        .enumerate()
        .map(|(idx, line)| (idx + 1, line))
        .collect();
    let dsl_expanded: Vec<String> = dsl_expand_bounded_for_loops(&numbered, &pre_ints_i64)
        .into_iter()
        .map(|(_, line)| line)
        .collect();
    let expanded = expand_bounded_for_loops(dsl_expanded, &pre_ints);
    let mut mana_option_vars: BTreeSet<String> = BTreeSet::new();
    let mut perm_vars: BTreeMap<String, (Option<ExecSeat>, String)> = BTreeMap::new();
    let mut try_catch_expect_error = false;
    let stmts = preprocess_try_catch(join_java_statements(expanded), &mut try_catch_expect_error);
    if try_catch_expect_error {
        ops.push(LiveExecIrOp::ExpectExecuteError);
    }
    for raw in stmts {
        let stmt = raw.trim();
        if stmt.is_empty()
            || stmt == "{"
            || stmt == "}"
            || stmt == "};"
            || stmt.starts_with('@')
            || stmt.starts_with("public ")
            || stmt.starts_with("private ")
            || stmt.starts_with("protected ")
        {
            continue;
        }
        let no_semi = stmt.strip_suffix(';').unwrap_or(stmt).trim();

        // Local integer variable aliases (`int startLife = 20;`, `long ...`),
        // reusing `xmage_dsl::parse_int_const_decl` for literals first.
        if let Some((name, val)) = parse_int_const_decl(no_semi)
            && let Ok(v32) = i32::try_from(val)
        {
            int_vars.insert(name, v32);
            continue;
        }
        if let Some(rest) = no_semi
            .strip_prefix("final ")
            .unwrap_or(no_semi)
            .strip_prefix("int ")
            && let Some((lhs, rhs)) = rest.split_once('=')
            && let Some(val) = eval_int_expr(rhs, &int_vars)
        {
            int_vars.insert(lhs.trim().to_owned(), val);
            continue;
        }

        // Local boolean variable aliases (`boolean isDay = true;`).
        if let Some(rest) = no_semi
            .strip_prefix("final ")
            .unwrap_or(no_semi)
            .strip_prefix("boolean ")
            && let Some((lhs, rhs)) = rest.split_once('=')
            && let Some(val) = parse_bool_expr(rhs, &bool_vars)
        {
            bool_vars.insert(lhs.trim().to_owned(), val);
            continue;
        }

        // String variable aliases (`String name = "Lightning Bolt";`, `final String ...`, or `var name = "...";`),
        // reusing `xmage_dsl::parse_string_const_decl` first.
        if let Some((name, val)) = parse_string_const_decl(no_semi) {
            string_vars.insert(name, val);
            continue;
        }
        let no_final = no_semi.strip_prefix("final ").unwrap_or(no_semi);
        if let Some(rest) = no_final
            .strip_prefix("String ")
            .or_else(|| no_final.strip_prefix("var "))
        {
            if let Some((lhs, rhs)) = rest.split_once('=')
                && let Some(val) = resolve_arg_str(rhs, &string_vars)
            {
                string_vars.insert(lhs.trim().to_owned(), val);
                continue;
            }
            if no_final.starts_with("String ") {
                return Err("unsupported_decl:String".to_owned());
            }
        }

        // `[final] Permanent <var> = getPermanent("<cardName>"[, <player>[.getId()]]);`
        // (reuses `xmage_dsl::parse_permanent_lookup_decl` first).
        if let Some((var_name, card_name, player_opt)) =
            parse_permanent_lookup_decl(no_semi, &string_vars)
        {
            let seat = player_opt.as_deref().and_then(ExecSeat::parse);
            let _ = perm_vars.insert(var_name, (seat, card_name));
            continue;
        }

        // `ManaOptions manaOptions = playerA.getAvailableManaTest(currentGame);`
        if let Some(rest) = no_semi.strip_prefix("ManaOptions ")
            && let Some((lhs, rhs)) = rest.split_once('=')
            && rhs.contains(".getAvailableManaTest(")
            && let Some((p_raw, _)) = rhs.trim().split_once('.')
            && let Some(player) = ExecSeat::parse(p_raw)
        {
            let var_name = lhs.trim().to_owned();
            let _ = mana_option_vars.insert(var_name.clone());
            ops.push(LiveExecIrOp::SnapshotManaOptions { var_name, player });
            continue;
        }

        let no_this = no_semi.strip_prefix("this.").unwrap_or(no_semi).trim();
        if let Some(seat_str) = no_this.strip_suffix(".getLibrary().clear()")
            && let Some(player) = ExecSeat::parse(seat_str.trim())
        {
            ops.push(LiveExecIrOp::ClearLibrary { player });
            continue;
        }
        let Some(open) = no_this.find('(') else {
            if no_this.contains('=') || no_this.starts_with("if ") || no_this.starts_with("for ") {
                return Err(format!(
                    "unsupported_stmt:{}",
                    no_this.split_whitespace().next().unwrap_or("expr")
                ));
            }
            continue;
        };
        let call = no_this[..open].trim();
        if call.contains(' ') {
            return Err(format!("unsupported_call:{call}"));
        }
        if call == "runCode" {
            // Execute only a safe deterministic subset; reject arbitrary lambdas honestly.
            if let Some(safe_ops) =
                parse_safe_run_code_lambda(no_this, &int_vars, &string_vars, &perm_vars)
                    .or_else(|| lower_dsl_safe_run_code_ops(no_this, &perm_vars, &int_vars))
            {
                ops.extend(safe_ops);
                continue;
            }
            return Err("unsupported_run_code".to_owned());
        }
        let Some(close) = no_this.rfind(')') else {
            return Err(format!("unterminated_call:{call}"));
        };
        let args = split_java_args(&no_this[open + 1..close])
            .ok_or_else(|| format!("malformed_args:{call}"))?;

        match call {
            // Harmless declarative test-runner boilerplate.
            "execute"
            | "setStrictChooseMode"
            | "showBattlefield"
            | "showAvailableAbilities"
            | "showHand"
            | "showLibrary"
            | "showGraveyard" => {}
            "waitStackResolved" => {
                let only_one = args.len() >= 3 && parse_bool(&args[2]) == Some(true);
                ops.push(LiveExecIrOp::WaitStackResolved { only_one });
            }
            "addCard" => {
                if !(3..=5).contains(&args.len()) {
                    return Err(format!("bad_arity:addCard/{}", args.len()));
                }
                let zone = parse_zone(&args[0]).ok_or_else(|| "bad_zone:addCard".to_owned())?;
                let player =
                    ExecSeat::parse(&args[1]).ok_or_else(|| "bad_player:addCard".to_owned())?;
                let card_name = resolve_arg_str(&args[2], &string_vars)
                    .ok_or_else(|| "dynamic_card:addCard".to_owned())?;
                let count = if args.len() >= 4 {
                    let c = parse_simple_int(&args[3])
                        .ok_or_else(|| "dynamic_count:addCard".to_owned())?;
                    u32::try_from(c.clamp(0, 64)).unwrap_or(0)
                } else {
                    1
                };
                let tapped = if args.len() == 5 {
                    parse_bool(&args[4]).ok_or_else(|| "dynamic_bool:addCard".to_owned())?
                } else {
                    false
                };
                ops.push(LiveExecIrOp::AddCard {
                    zone,
                    player,
                    card_name,
                    count,
                    tapped,
                });
            }
            "setLife" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:setLife/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:setLife".to_owned())?;
                let life =
                    parse_simple_int(&args[1]).ok_or_else(|| "dynamic_int:setLife".to_owned())?;
                ops.push(LiveExecIrOp::SetLife { player, life });
            }
            "castSpell" => {
                if !(4..=7).contains(&args.len()) {
                    return Err(format!("bad_arity:castSpell/{}", args.len()));
                }
                let turn_i = parse_simple_int(&args[0])
                    .ok_or_else(|| "dynamic_turn:castSpell".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let phase = args[1].trim().to_owned();
                let player =
                    ExecSeat::parse(&args[2]).ok_or_else(|| "bad_player:castSpell".to_owned())?;
                let card_name = resolve_arg_str(&args[3], &string_vars)
                    .ok_or_else(|| "dynamic_card:castSpell".to_owned())?;
                let (target_player, target_card) = if args.len() >= 5 {
                    let t_arg = args[4].trim();
                    if let Some(tp) = ExecSeat::parse(t_arg) {
                        (Some(tp), None)
                    } else if let Some(tp_stripped) = t_arg
                        .strip_prefix("TargetPlayer.")
                        .and_then(ExecSeat::parse)
                    {
                        (Some(tp_stripped), None)
                    } else if let Some(tc) = resolve_arg_str(t_arg, &string_vars)
                        .or_else(|| parse_ternary_card_arg(t_arg, &string_vars, &bool_vars))
                    {
                        (None, Some(tc))
                    } else if t_arg == "true" || t_arg == "false" || t_arg == "null" {
                        (None, None)
                    } else {
                        return Err("dynamic_target:castSpell".to_owned());
                    }
                } else {
                    (None, None)
                };
                ops.push(LiveExecIrOp::CastSpell {
                    turn,
                    phase,
                    player,
                    card_name,
                    target_player,
                    target_card,
                });
            }
            "activateAbility" => {
                if !(4..=6).contains(&args.len()) {
                    return Err(format!("bad_arity:activateAbility/{}", args.len()));
                }
                let turn_i = parse_simple_int(&args[0])
                    .ok_or_else(|| "dynamic_turn:activateAbility".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let phase = args[1].trim().to_owned();
                let player = ExecSeat::parse(&args[2])
                    .ok_or_else(|| "bad_player:activateAbility".to_owned())?;
                let ability_text = resolve_arg_str(&args[3], &string_vars)
                    .ok_or_else(|| "dynamic_ability:activateAbility".to_owned())?;
                let (target_player, target_card) = if args.len() >= 5 {
                    if let Some(tp) = ExecSeat::parse(&args[4]) {
                        (Some(tp), None)
                    } else if let Some(tc) = resolve_arg_str(&args[4], &string_vars) {
                        (None, Some(tc))
                    } else if args[4].trim() == "null" {
                        (None, None)
                    } else {
                        return Err("dynamic_target:activateAbility".to_owned());
                    }
                } else {
                    (None, None)
                };
                ops.push(LiveExecIrOp::ActivateAbility {
                    turn,
                    phase,
                    player,
                    ability_text,
                    target_player,
                    target_card,
                });
            }
            "attack" => {
                if !(3..=4).contains(&args.len()) {
                    return Err(format!("bad_arity:attack/{}", args.len()));
                }
                let turn_i =
                    parse_simple_int(&args[0]).ok_or_else(|| "dynamic_turn:attack".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let attacker_controller =
                    ExecSeat::parse(&args[1]).ok_or_else(|| "bad_player:attack".to_owned())?;
                let attacker_name = resolve_arg_str(&args[2], &string_vars)
                    .ok_or_else(|| "dynamic_card:attack".to_owned())?;
                let (defender, defender_name) = if args.len() == 4 {
                    if let Some(def) = ExecSeat::parse(&args[3]) {
                        (Some(def), None)
                    } else if let Some(nm) = resolve_arg_str(&args[3], &string_vars) {
                        (None, Some(nm))
                    } else {
                        return Err("dynamic_defender:attack".to_owned());
                    }
                } else {
                    (None, None)
                };
                ops.push(LiveExecIrOp::Attack {
                    turn,
                    attacker_controller,
                    attacker_name,
                    defender,
                    defender_name,
                });
            }
            "block" => {
                if args.len() != 4 {
                    return Err(format!("bad_arity:block/{}", args.len()));
                }
                let turn_i =
                    parse_simple_int(&args[0]).ok_or_else(|| "dynamic_turn:block".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let blocker_controller =
                    ExecSeat::parse(&args[1]).ok_or_else(|| "bad_player:block".to_owned())?;
                let blocker_name = resolve_arg_str(&args[2], &string_vars)
                    .ok_or_else(|| "dynamic_card:block".to_owned())?;
                let attacker_name = resolve_arg_str(&args[3], &string_vars)
                    .ok_or_else(|| "dynamic_card:block".to_owned())?;
                ops.push(LiveExecIrOp::Block {
                    turn,
                    blocker_controller,
                    blocker_name,
                    attacker_name,
                });
            }
            "setStopAt" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:setStopAt/{}", args.len()));
                }
                let turn_i = parse_simple_int(&args[0])
                    .ok_or_else(|| "dynamic_turn:setStopAt".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                ops.push(LiveExecIrOp::SetStopAt {
                    turn,
                    phase: args[1].trim().to_owned(),
                });
            }
            "assertLife" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:assertLife/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:assertLife".to_owned())?;
                let expected = eval_int_expr(&args[1], &int_vars)
                    .ok_or_else(|| "dynamic_int:assertLife".to_owned())?;
                ops.push(LiveExecIrOp::AssertLife { player, expected });
            }
            "assertPermanentCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertPermanentCount".to_owned())?;
                    let expected = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertPermanentCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertPermanentCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertPermanentCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .or_else(|| parse_ternary_card_arg(&args[1], &string_vars, &bool_vars))
                        .ok_or_else(|| "dynamic_card:assertPermanentCount".to_owned())?;
                    let expected = eval_int_expr(&args[2], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertPermanentCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertPermanentCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertPermanentCount/{n}")),
            },
            "assertGraveyardCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertGraveyardCount".to_owned())?;
                    let expected = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertGraveyardCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertGraveyardCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertGraveyardCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertGraveyardCount".to_owned())?;
                    let expected = parse_simple_int(&args[2])
                        .ok_or_else(|| "dynamic_int:assertGraveyardCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertGraveyardCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertGraveyardCount/{n}")),
            },
            "assertHandCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertHandCount".to_owned())?;
                    let expected = parse_simple_int(&args[1])
                        .ok_or_else(|| "dynamic_int:assertHandCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertHandCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertHandCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertHandCount".to_owned())?;
                    let expected = parse_simple_int(&args[2])
                        .ok_or_else(|| "dynamic_int:assertHandCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertHandCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertHandCount/{n}")),
            },
            "assertPowerToughness" => {
                if args.len() != 4 && args.len() != 5 {
                    return Err(format!("bad_arity:assertPowerToughness/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertPowerToughness".to_owned())?;
                let card_name = resolve_arg_str(&args[1], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertPowerToughness".to_owned())?;
                let expected_power = parse_simple_int(&args[2])
                    .ok_or_else(|| "dynamic_int:assertPowerToughness".to_owned())?;
                let expected_toughness = parse_simple_int(&args[3])
                    .ok_or_else(|| "dynamic_int:assertPowerToughness".to_owned())?;
                ops.push(LiveExecIrOp::AssertPowerToughness {
                    player,
                    card_name,
                    expected_power,
                    expected_toughness,
                });
            }
            "assertTapped" => match args.len() {
                2 => {
                    let card_name = resolve_arg_str(&args[0], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertTapped".to_owned())?;
                    let expected = parse_bool(&args[1])
                        .ok_or_else(|| "dynamic_bool:assertTapped".to_owned())?;
                    ops.push(LiveExecIrOp::AssertTapped {
                        player: None,
                        card_name,
                        expected,
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertTapped".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertTapped".to_owned())?;
                    let expected = parse_bool(&args[2])
                        .ok_or_else(|| "dynamic_bool:assertTapped".to_owned())?;
                    ops.push(LiveExecIrOp::AssertTapped {
                        player: Some(player),
                        card_name,
                        expected,
                    });
                }
                n => return Err(format!("bad_arity:assertTapped/{n}")),
            },
            "assertExileCount" => match args.len() {
                1 => {
                    let expected = parse_simple_int(&args[0])
                        .ok_or_else(|| "dynamic_int:assertExileCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertExileCount {
                        player: None,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                2 => {
                    if let Some(player) = ExecSeat::parse(&args[0]) {
                        let expected = eval_int_expr(&args[1], &int_vars)
                            .ok_or_else(|| "dynamic_int:assertExileCount".to_owned())?;
                        ops.push(LiveExecIrOp::AssertExileCount {
                            player: Some(player),
                            card_name: None,
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                    } else {
                        let card_name = resolve_arg_str(&args[0], &string_vars)
                            .ok_or_else(|| "dynamic_card:assertExileCount".to_owned())?;
                        let expected = eval_int_expr(&args[1], &int_vars)
                            .ok_or_else(|| "dynamic_int:assertExileCount".to_owned())?;
                        ops.push(LiveExecIrOp::AssertExileCount {
                            player: None,
                            card_name: Some(card_name),
                            expected: usize::try_from(expected.max(0)).unwrap_or(0),
                        });
                    }
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertExileCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertExileCount".to_owned())?;
                    let expected = parse_simple_int(&args[2])
                        .ok_or_else(|| "dynamic_int:assertExileCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertExileCount {
                        player: Some(player),
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertExileCount/{n}")),
            },
            "skipInitShuffling" => {
                ops.push(LiveExecIrOp::SkipInitShuffling);
            }
            "removeAllCardsFromLibrary" => {
                if args.len() != 1 {
                    return Err(format!(
                        "bad_arity:removeAllCardsFromLibrary/{}",
                        args.len()
                    ));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:removeAllCardsFromLibrary".to_owned())?;
                ops.push(LiveExecIrOp::RemoveAllCardsFromLibrary { player });
            }
            "removeAllCardsFromHand" => {
                if args.len() != 1 {
                    return Err(format!("bad_arity:removeAllCardsFromHand/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:removeAllCardsFromHand".to_owned())?;
                ops.push(LiveExecIrOp::RemoveAllCardsFromHand { player });
            }
            "setChoice" => {
                if !(2..=3).contains(&args.len()) {
                    return Err(format!("bad_arity:setChoice/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:setChoice".to_owned())?;
                let choice = resolve_arg_str(&args[1], &string_vars)
                    .unwrap_or_else(|| args[1].trim().to_owned());
                let repeat = if args.len() == 3 {
                    parse_simple_int(&args[2]).unwrap_or(1).clamp(1, 16)
                } else {
                    1
                };
                for _ in 0..repeat {
                    ops.push(LiveExecIrOp::SetChoice {
                        player,
                        choice: choice.clone(),
                    });
                }
            }
            "addTarget" => {
                if !(2..=3).contains(&args.len()) {
                    return Err(format!("bad_arity:addTarget/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:addTarget".to_owned())?;
                let raw_target = args[1].trim();
                if raw_target.contains("TARGET_SKIP") {
                    continue;
                }
                let target = resolve_arg_str(raw_target, &string_vars)
                    .unwrap_or_else(|| raw_target.to_owned());
                let repeat = if args.len() == 3 {
                    parse_simple_int(&args[2]).unwrap_or(1).clamp(1, 16)
                } else {
                    1
                };
                for _ in 0..repeat {
                    ops.push(LiveExecIrOp::AddTarget {
                        player,
                        target: target.clone(),
                    });
                }
            }
            "addTargetAmount" => {
                if !(2..=3).contains(&args.len()) {
                    return Err(format!("bad_arity:addTargetAmount/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:addTargetAmount".to_owned())?;
                let raw_target = args[1].trim();
                if raw_target.contains("TARGET_SKIP") {
                    continue;
                }
                let target = resolve_arg_str(raw_target, &string_vars)
                    .unwrap_or_else(|| raw_target.to_owned());
                let amount = if args.len() == 3 {
                    u32::try_from(eval_int_expr(&args[2], &int_vars).unwrap_or(1).max(0))
                        .unwrap_or(1)
                } else {
                    1
                };
                ops.push(LiveExecIrOp::AddTargetAmount {
                    player,
                    target,
                    amount,
                });
            }
            "setChoiceAmount" => {
                if args.len() < 2 {
                    return Err(format!("bad_arity:setChoiceAmount/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:setChoiceAmount".to_owned())?;
                let mut amounts = Vec::with_capacity(args.len().saturating_sub(1).min(32));
                for a in args.iter().skip(1).take(32) {
                    let v = eval_int_expr(a, &int_vars)
                        .ok_or_else(|| "dynamic_int:setChoiceAmount".to_owned())?;
                    amounts.push(v);
                }
                ops.push(LiveExecIrOp::SetChoiceAmount { player, amounts });
            }
            "setModeChoice" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:setModeChoice/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:setModeChoice".to_owned())?;
                let mode = resolve_arg_str(&args[1], &string_vars)
                    .unwrap_or_else(|| args[1].trim().to_owned());
                ops.push(LiveExecIrOp::SetModeChoice { player, mode });
            }
            "playLand" => match args.len() {
                3 => {
                    let turn_i = parse_simple_int(&args[0])
                        .ok_or_else(|| "dynamic_turn:playLand".to_owned())?;
                    let player = ExecSeat::parse(&args[1])
                        .ok_or_else(|| "bad_player:playLand".to_owned())?;
                    let card_name = resolve_arg_str(&args[2], &string_vars)
                        .ok_or_else(|| "dynamic_card:playLand".to_owned())?;
                    ops.push(LiveExecIrOp::PlayLand {
                        turn: u32::try_from(turn_i.max(1)).unwrap_or(1),
                        player,
                        card_name,
                    });
                }
                4 => {
                    let turn_i = parse_simple_int(&args[0])
                        .ok_or_else(|| "dynamic_turn:playLand".to_owned())?;
                    let player = ExecSeat::parse(&args[2])
                        .ok_or_else(|| "bad_player:playLand".to_owned())?;
                    let card_name = resolve_arg_str(&args[3], &string_vars)
                        .ok_or_else(|| "dynamic_card:playLand".to_owned())?;
                    ops.push(LiveExecIrOp::PlayLand {
                        turn: u32::try_from(turn_i.max(1)).unwrap_or(1),
                        player,
                        card_name,
                    });
                }
                n => return Err(format!("bad_arity:playLand/{n}")),
            },
            "activateManaAbility" => {
                if args.len() != 4 && args.len() != 5 {
                    return Err(format!("bad_arity:activateManaAbility/{}", args.len()));
                }
                let turn_i = eval_int_expr(&args[0], &int_vars)
                    .ok_or_else(|| "dynamic_turn:activateManaAbility".to_owned())?;
                let player = ExecSeat::parse(&args[2])
                    .ok_or_else(|| "bad_player:activateManaAbility".to_owned())?;
                let ability_text = resolve_arg_str(&args[3], &string_vars)
                    .ok_or_else(|| "dynamic_ability:activateManaAbility".to_owned())?;
                let repeat = if args.len() == 5 {
                    eval_int_expr(&args[4], &int_vars)
                        .ok_or_else(|| "dynamic_int:activateManaAbility".to_owned())?
                        .clamp(1, 64)
                } else {
                    1
                };
                for _ in 0..repeat {
                    ops.push(LiveExecIrOp::ActivateManaAbility {
                        turn: u32::try_from(turn_i.max(1)).unwrap_or(1),
                        phase: args[1].trim().to_owned(),
                        player,
                        ability_text: ability_text.clone(),
                    });
                }
            }
            "checkPlayableAbility" => match args.len() {
                5 => {
                    let turn_i = eval_int_expr(&args[0], &int_vars)
                        .ok_or_else(|| "dynamic_turn:checkPlayableAbility".to_owned())?;
                    let player = ExecSeat::parse(&args[2])
                        .ok_or_else(|| "bad_player:checkPlayableAbility".to_owned())?;
                    let ability_text = resolve_arg_str(&args[3], &string_vars)
                        .ok_or_else(|| "dynamic_ability:checkPlayableAbility".to_owned())?;
                    let expected = parse_bool(&args[4])
                        .ok_or_else(|| "dynamic_bool:checkPlayableAbility".to_owned())?;
                    ops.push(LiveExecIrOp::CheckPlayableAbility {
                        turn: u32::try_from(turn_i.max(1)).unwrap_or(1),
                        phase: args[1].trim().to_owned(),
                        player,
                        ability_text,
                        expected,
                    });
                }
                6 => {
                    // 6-arg overload: checkPlayableAbility(desc, turn, phase, player, abilityText, expected)
                    let turn_i = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_turn:checkPlayableAbility".to_owned())?;
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkPlayableAbility".to_owned())?;
                    let ability_text = resolve_arg_str(&args[4], &string_vars)
                        .ok_or_else(|| "dynamic_ability:checkPlayableAbility".to_owned())?;
                    let expected = parse_bool(&args[5])
                        .ok_or_else(|| "dynamic_bool:checkPlayableAbility".to_owned())?;
                    ops.push(LiveExecIrOp::CheckPlayableAbility {
                        turn: u32::try_from(turn_i.max(1)).unwrap_or(1),
                        phase: args[2].trim().to_owned(),
                        player,
                        ability_text,
                        expected,
                    });
                }
                n => return Err(format!("bad_arity:checkPlayableAbility/{n}")),
            },
            "assertTappedCount" => match args.len() {
                3 => {
                    let card_name = resolve_arg_str(&args[0], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertTappedCount".to_owned())?;
                    let expected_tapped = parse_bool(&args[1])
                        .ok_or_else(|| "dynamic_bool:assertTappedCount".to_owned())?;
                    let expected_count = eval_int_expr(&args[2], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertTappedCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertTappedCount {
                        player: None,
                        card_name,
                        expected_tapped,
                        expected_count: usize::try_from(expected_count.max(0)).unwrap_or(0),
                    });
                }
                4 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertTappedCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertTappedCount".to_owned())?;
                    let expected_tapped = parse_bool(&args[2])
                        .ok_or_else(|| "dynamic_bool:assertTappedCount".to_owned())?;
                    let expected_count = eval_int_expr(&args[3], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertTappedCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertTappedCount {
                        player: Some(player),
                        card_name,
                        expected_tapped,
                        expected_count: usize::try_from(expected_count.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertTappedCount/{n}")),
            },
            "assertAbility" => {
                if args.len() != 4 {
                    return Err(format!("bad_arity:assertAbility/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertAbility".to_owned())?;
                let card_name = resolve_arg_str(&args[1], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertAbility".to_owned())?;
                let ability_expr = args[2].trim().to_owned();
                let expected =
                    parse_bool(&args[3]).ok_or_else(|| "dynamic_bool:assertAbility".to_owned())?;
                ops.push(LiveExecIrOp::AssertAbility {
                    player,
                    card_name,
                    ability_expr,
                    expected,
                });
            }
            "assertNotType" => match args.len() {
                2 => {
                    let card_name = resolve_arg_str(&args[0], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertNotType".to_owned())?;
                    let card_type = args[1].trim().to_owned();
                    ops.push(LiveExecIrOp::AssertType {
                        player: None,
                        card_name,
                        card_type,
                        expected: false,
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertNotType".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertNotType".to_owned())?;
                    let card_type = args[2].trim().to_owned();
                    ops.push(LiveExecIrOp::AssertType {
                        player: Some(player),
                        card_name,
                        card_type,
                        expected: false,
                    });
                }
                n => return Err(format!("bad_arity:assertNotType/{n}")),
            },
            "rollbackTurns" => {
                if args.len() != 4 {
                    return Err(format!("bad_arity:rollbackTurns/{}", args.len()));
                }
                let n = eval_int_expr(&args[3], &int_vars)
                    .ok_or_else(|| "dynamic_int:rollbackTurns".to_owned())?;
                ops.push(LiveExecIrOp::RollbackTurns {
                    count: usize::try_from(n.max(0)).unwrap_or(0),
                });
            }
            "assertType" => match args.len() {
                3 => {
                    let card_name = resolve_arg_str(&args[0], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertType".to_owned())?;
                    let card_type = args[1].trim().to_owned();
                    let arg2 = args[2].trim();
                    if arg2.starts_with("SubType.") {
                        ops.push(LiveExecIrOp::AssertType {
                            player: None,
                            card_name: card_name.clone(),
                            card_type,
                            expected: true,
                        });
                        ops.push(LiveExecIrOp::AssertSubtype {
                            player: None,
                            card_name,
                            subtype: arg2.to_owned(),
                            expected: true,
                        });
                    } else {
                        let expected =
                            parse_bool(arg2).ok_or_else(|| "dynamic_bool:assertType".to_owned())?;
                        ops.push(LiveExecIrOp::AssertType {
                            player: None,
                            card_name,
                            card_type,
                            expected,
                        });
                    }
                }
                4 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertType".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertType".to_owned())?;
                    let card_type = args[2].trim().to_owned();
                    let arg3 = args[3].trim();
                    if arg3.starts_with("SubType.") {
                        ops.push(LiveExecIrOp::AssertType {
                            player: Some(player),
                            card_name: card_name.clone(),
                            card_type,
                            expected: true,
                        });
                        ops.push(LiveExecIrOp::AssertSubtype {
                            player: Some(player),
                            card_name,
                            subtype: arg3.to_owned(),
                            expected: true,
                        });
                    } else {
                        let expected =
                            parse_bool(arg3).ok_or_else(|| "dynamic_bool:assertType".to_owned())?;
                        ops.push(LiveExecIrOp::AssertType {
                            player: Some(player),
                            card_name,
                            card_type,
                            expected,
                        });
                    }
                }
                n => return Err(format!("bad_arity:assertType/{n}")),
            },
            "checkPermanentCount" => match args.len() {
                5 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkPermanentCount".to_owned())?;
                    let expected = eval_int_expr(&args[4], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkPermanentCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertPermanentCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                6 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkPermanentCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[4], &string_vars)
                        .ok_or_else(|| "dynamic_card:checkPermanentCount".to_owned())?;
                    let expected = eval_int_expr(&args[5], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkPermanentCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertPermanentCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                7 => {
                    let player = ExecSeat::parse(&args[4])
                        .ok_or_else(|| "bad_player:checkPermanentCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[5], &string_vars)
                        .ok_or_else(|| "dynamic_card:checkPermanentCount".to_owned())?;
                    let expected = eval_int_expr(&args[6], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkPermanentCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertPermanentCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:checkPermanentCount/{n}")),
            },
            "checkExileCount" => match args.len() {
                5 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkExileCount".to_owned())?;
                    let expected = eval_int_expr(&args[4], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkExileCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertExileCount {
                        player: Some(player),
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                6 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkExileCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[4], &string_vars)
                        .ok_or_else(|| "dynamic_card:checkExileCount".to_owned())?;
                    let expected = eval_int_expr(&args[5], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkExileCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertExileCount {
                        player: Some(player),
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:checkExileCount/{n}")),
            },
            "checkLibraryCount" => match args.len() {
                5 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkLibraryCount".to_owned())?;
                    let expected = eval_int_expr(&args[4], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkLibraryCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertLibraryCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                6 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkLibraryCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[4], &string_vars)
                        .ok_or_else(|| "dynamic_card:checkLibraryCount".to_owned())?;
                    let expected = eval_int_expr(&args[5], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkLibraryCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertLibraryCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:checkLibraryCount/{n}")),
            },
            "assertLibraryCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertLibraryCount".to_owned())?;
                    let expected = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertLibraryCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertLibraryCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertLibraryCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertLibraryCount".to_owned())?;
                    let expected = eval_int_expr(&args[2], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertLibraryCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertLibraryCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertLibraryCount/{n}")),
            },
            "assertDamageReceived" => {
                if args.len() != 3 {
                    return Err(format!("bad_arity:assertDamageReceived/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertDamageReceived".to_owned())?;
                let card_name = resolve_arg_str(&args[1], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertDamageReceived".to_owned())?;
                let expected = eval_int_expr(&args[2], &int_vars)
                    .ok_or_else(|| "dynamic_int:assertDamageReceived".to_owned())?;
                ops.push(LiveExecIrOp::AssertDamageReceived {
                    player,
                    card_name,
                    expected: u32::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "assertSubtype" => match args.len() {
                2 => {
                    let card_name = resolve_arg_str(&args[0], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertSubtype".to_owned())?;
                    ops.push(LiveExecIrOp::AssertSubtype {
                        player: None,
                        card_name,
                        subtype: args[1].trim().to_owned(),
                        expected: true,
                    });
                }
                3 => {
                    if let Some(player) = ExecSeat::parse(&args[0]) {
                        let card_name = resolve_arg_str(&args[1], &string_vars)
                            .ok_or_else(|| "dynamic_card:assertSubtype".to_owned())?;
                        ops.push(LiveExecIrOp::AssertSubtype {
                            player: Some(player),
                            card_name,
                            subtype: args[2].trim().to_owned(),
                            expected: true,
                        });
                    } else {
                        let card_name = resolve_arg_str(&args[0], &string_vars)
                            .ok_or_else(|| "dynamic_card:assertSubtype".to_owned())?;
                        let expected = parse_bool(&args[2])
                            .ok_or_else(|| "dynamic_bool:assertSubtype".to_owned())?;
                        ops.push(LiveExecIrOp::AssertSubtype {
                            player: None,
                            card_name,
                            subtype: args[1].trim().to_owned(),
                            expected,
                        });
                    }
                }
                n => return Err(format!("bad_arity:assertSubtype/{n}")),
            },
            "addCustomEffect_TargetDestroy" => {
                if !(1..=2).contains(&args.len()) {
                    return Err(format!(
                        "bad_arity:addCustomEffect_TargetDestroy/{}",
                        args.len()
                    ));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:addCustomEffect_TargetDestroy".to_owned())?;
                ops.push(LiveExecIrOp::AddCustomEffectTargetDestroy { player });
            }
            "addCustomEffect_TargetBlink" => {
                if !(1..=2).contains(&args.len()) {
                    return Err(format!(
                        "bad_arity:addCustomEffect_TargetBlink/{}",
                        args.len()
                    ));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:addCustomEffect_TargetBlink".to_owned())?;
                ops.push(LiveExecIrOp::AddCustomEffectTargetBlink { player });
            }
            "assertAbilityCount" => {
                if args.len() != 4 {
                    return Err(format!("bad_arity:assertAbilityCount/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertAbilityCount".to_owned())?;
                let card_name = resolve_arg_str(&args[1], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertAbilityCount".to_owned())?;
                let ability_expr = args[2].trim().to_owned();
                let expected = eval_int_expr(&args[3], &int_vars)
                    .ok_or_else(|| "dynamic_int:assertAbilityCount".to_owned())?;
                ops.push(LiveExecIrOp::AssertAbilityCount {
                    player,
                    card_name,
                    ability_expr,
                    expected: usize::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "addCustomEffect_TargetDamage" => {
                if args.len() != 2 {
                    return Err(format!(
                        "bad_arity:addCustomEffect_TargetDamage/{}",
                        args.len()
                    ));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:addCustomEffect_TargetDamage".to_owned())?;
                let amount = eval_int_expr(&args[1], &int_vars)
                    .ok_or_else(|| "dynamic_int:addCustomEffect_TargetDamage".to_owned())?;
                ops.push(LiveExecIrOp::AddCustomEffectTargetDamage {
                    player,
                    amount: u32::try_from(amount.max(0)).unwrap_or(0),
                });
            }
            "assertEmblemCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertEmblemCount".to_owned())?;
                    let expected = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertEmblemCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertEmblemCount {
                        player,
                        emblem_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertEmblemCount".to_owned())?;
                    let emblem_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertEmblemCount".to_owned())?;
                    let expected = eval_int_expr(&args[2], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertEmblemCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertEmblemCount {
                        player,
                        emblem_name: Some(emblem_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertEmblemCount/{n}")),
            },
            "assertAttachedTo" => {
                if args.len() != 4 {
                    return Err(format!("bad_arity:assertAttachedTo/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertAttachedTo".to_owned())?;
                let attachment_name = resolve_arg_str(&args[1], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertAttachedTo".to_owned())?;
                let host_name = resolve_arg_str(&args[2], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertAttachedTo".to_owned())?;
                let expected = parse_bool(&args[3])
                    .ok_or_else(|| "dynamic_bool:assertAttachedTo".to_owned())?;
                ops.push(LiveExecIrOp::AssertAttachedTo {
                    player,
                    attachment_name,
                    host_name,
                    expected,
                });
            }
            "checkStackSize" => {
                if args.len() != 5 {
                    return Err(format!("bad_arity:checkStackSize/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkStackSize".to_owned())?;
                let expected = eval_int_expr(&args[4], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkStackSize".to_owned())?;
                ops.push(LiveExecIrOp::CheckStackSize {
                    player,
                    expected: usize::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "checkMonarch" => {
                if args.len() != 5 {
                    return Err(format!("bad_arity:checkMonarch/{}", args.len()));
                }
                let raw_exp = args[4].trim();
                let expected = if raw_exp == "null" {
                    None
                } else {
                    Some(
                        ExecSeat::parse(raw_exp)
                            .ok_or_else(|| "bad_player:checkMonarch".to_owned())?,
                    )
                };
                ops.push(LiveExecIrOp::CheckMonarch { expected });
            }
            "checkPT" => {
                if args.len() != 7 {
                    return Err(format!("bad_arity:checkPT/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[3]).ok_or_else(|| "bad_player:checkPT".to_owned())?;
                let card_name = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_card:checkPT".to_owned())?;
                let expected_power = eval_int_expr(&args[5], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkPT".to_owned())?;
                let expected_toughness = eval_int_expr(&args[6], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkPT".to_owned())?;
                ops.push(LiveExecIrOp::AssertPowerToughness {
                    player,
                    card_name,
                    expected_power,
                    expected_toughness,
                });
            }
            "addCounters" => {
                if args.len() != 6 {
                    return Err(format!("bad_arity:addCounters/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[2]).ok_or_else(|| "bad_player:addCounters".to_owned())?;
                let card_name = resolve_arg_str(&args[3], &string_vars)
                    .ok_or_else(|| "dynamic_card:addCounters".to_owned())?;
                let counter_type = args[4].trim().to_owned();
                let count = eval_int_expr(&args[5], &int_vars)
                    .ok_or_else(|| "dynamic_int:addCounters".to_owned())?;
                ops.push(LiveExecIrOp::AddCounters {
                    player,
                    card_name,
                    counter_type,
                    count: u32::try_from(count.max(0)).unwrap_or(0),
                });
            }
            "runCode" => {
                // Arbitrary Java lambdas are honestly rejected (never executed or stubbed).
                return Err("unsupported_run_code".to_owned());
            }
            "checkGraveyardCount" => match args.len() {
                5 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkGraveyardCount".to_owned())?;
                    let expected = eval_int_expr(&args[4], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkGraveyardCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertGraveyardCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                6 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkGraveyardCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[4], &string_vars)
                        .ok_or_else(|| "dynamic_card:checkGraveyardCount".to_owned())?;
                    let expected = eval_int_expr(&args[5], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkGraveyardCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertGraveyardCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:checkGraveyardCount/{n}")),
            },
            "checkLife" => {
                if args.len() != 5 {
                    return Err(format!("bad_arity:checkLife/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[3]).ok_or_else(|| "bad_player:checkLife".to_owned())?;
                let expected = eval_int_expr(&args[4], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkLife".to_owned())?;
                ops.push(LiveExecIrOp::AssertLife { player, expected });
            }
            "checkPermanentCounters" => {
                if args.len() != 7 {
                    return Err(format!("bad_arity:checkPermanentCounters/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkPermanentCounters".to_owned())?;
                let card_name = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_card:checkPermanentCounters".to_owned())?;
                let counter_type = args[5].trim().to_owned();
                let expected = eval_int_expr(&args[6], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkPermanentCounters".to_owned())?;
                ops.push(LiveExecIrOp::AssertCounterCount {
                    player: Some(player),
                    card_name,
                    counter_type,
                    expected: u32::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "assertNotSubtype" => match args.len() {
                2 => {
                    let card_name = resolve_arg_str(&args[0], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertNotSubtype".to_owned())?;
                    ops.push(LiveExecIrOp::AssertSubtype {
                        player: None,
                        card_name,
                        subtype: args[1].trim().to_owned(),
                        expected: false,
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertNotSubtype".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertNotSubtype".to_owned())?;
                    ops.push(LiveExecIrOp::AssertSubtype {
                        player: Some(player),
                        card_name,
                        subtype: args[2].trim().to_owned(),
                        expected: false,
                    });
                }
                n => return Err(format!("bad_arity:assertNotSubtype/{n}")),
            },
            "checkAbility" => {
                if args.len() != 7 {
                    return Err(format!("bad_arity:checkAbility/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkAbility".to_owned())?;
                let card_name = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_card:checkAbility".to_owned())?;
                let ability_expr = args[5].trim().to_owned();
                let expected =
                    parse_bool(&args[6]).ok_or_else(|| "dynamic_bool:checkAbility".to_owned())?;
                ops.push(LiveExecIrOp::AssertAbility {
                    player,
                    card_name,
                    ability_expr,
                    expected,
                });
            }
            "checkManaPool" => {
                if args.len() != 6 {
                    return Err(format!("bad_arity:checkManaPool/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkManaPool".to_owned())?;
                let colors = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_color:checkManaPool".to_owned())?;
                let expected = eval_int_expr(&args[5], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkManaPool".to_owned())?;
                ops.push(LiveExecIrOp::CheckManaPool {
                    player,
                    colors,
                    expected: u32::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "concede" => {
                if args.len() != 3 {
                    return Err(format!("bad_arity:concede/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[2]).ok_or_else(|| "bad_player:concede".to_owned())?;
                ops.push(LiveExecIrOp::Concede { player });
            }
            "aiPlayStep" => {
                if args.len() != 3 {
                    return Err(format!("bad_arity:aiPlayStep/{}", args.len()));
                }
                let turn_i = eval_int_expr(&args[0], &int_vars)
                    .ok_or_else(|| "dynamic_turn:aiPlayStep".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let player =
                    ExecSeat::parse(&args[2]).ok_or_else(|| "bad_player:aiPlayStep".to_owned())?;
                ops.push(LiveExecIrOp::AiPlayStep {
                    turn,
                    phase: args[1].trim().to_owned(),
                    player,
                });
            }
            "aiPlayPriority" => {
                if args.len() != 3 {
                    return Err(format!("bad_arity:aiPlayPriority/{}", args.len()));
                }
                let turn_i = eval_int_expr(&args[0], &int_vars)
                    .ok_or_else(|| "dynamic_turn:aiPlayPriority".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let player = ExecSeat::parse(&args[2])
                    .ok_or_else(|| "bad_player:aiPlayPriority".to_owned())?;
                ops.push(LiveExecIrOp::AiPlayPriority {
                    turn,
                    phase: args[1].trim().to_owned(),
                    player,
                });
            }
            "currentGame.setDaytime" => {
                if args.len() != 1 {
                    return Err(format!("bad_arity:currentGame.setDaytime/{}", args.len()));
                }
                let is_day = parse_bool_expr(&args[0], &bool_vars)
                    .ok_or_else(|| "dynamic_bool:setDaytime".to_owned())?;
                ops.push(LiveExecIrOp::SetDaytime { is_day });
            }
            "checkStackObject" => {
                if args.len() != 6 {
                    return Err(format!("bad_arity:checkStackObject/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkStackObject".to_owned())?;
                let text = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_text:checkStackObject".to_owned())?;
                let expected = eval_int_expr(&args[5], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkStackObject".to_owned())?;
                ops.push(LiveExecIrOp::CheckStackObject {
                    player,
                    text,
                    expected: usize::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "assertColor" => {
                if args.len() != 4 {
                    return Err(format!("bad_arity:assertColor/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:assertColor".to_owned())?;
                let card_name = resolve_arg_str(&args[1], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertColor".to_owned())?;
                let color_expr = args[2].trim().to_owned();
                let expected = parse_bool_expr(&args[3], &bool_vars)
                    .ok_or_else(|| "dynamic_bool:assertColor".to_owned())?;
                ops.push(LiveExecIrOp::AssertColor {
                    player,
                    card_name,
                    color_expr,
                    expected,
                });
            }
            "assertManaPool" => {
                if args.len() != 3 {
                    return Err(format!("bad_arity:assertManaPool/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertManaPool".to_owned())?;
                let colors = parse_mana_type_str(&args[1])
                    .ok_or_else(|| "dynamic_color:assertManaPool".to_owned())?;
                let expected = eval_int_expr(&args[2], &int_vars)
                    .ok_or_else(|| "dynamic_int:assertManaPool".to_owned())?;
                ops.push(LiveExecIrOp::CheckManaPool {
                    player,
                    colors,
                    expected: u32::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "assertManaOptions" => {
                if !(2..=3).contains(&args.len()) {
                    return Err(format!("bad_arity:assertManaOptions/{}", args.len()));
                }
                let expected_mana = resolve_arg_str(&args[0], &string_vars)
                    .ok_or_else(|| "dynamic_mana:assertManaOptions".to_owned())?;
                let var_name = args[1].trim().to_owned();
                ops.push(LiveExecIrOp::AssertManaOptions {
                    expected_mana,
                    var_name,
                });
            }
            "assertLostTheGame" => {
                if args.len() != 1 {
                    return Err(format!("bad_arity:assertLostTheGame/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertLostTheGame".to_owned())?;
                ops.push(LiveExecIrOp::AssertPlayerStateBool {
                    player,
                    query: "hasLost",
                    expected: true,
                });
            }
            "assertWonTheGame" => {
                if args.len() != 1 {
                    return Err(format!("bad_arity:assertWonTheGame/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertWonTheGame".to_owned())?;
                ops.push(LiveExecIrOp::AssertPlayerStateBool {
                    player,
                    query: "hasWon",
                    expected: true,
                });
            }
            "assertHasNotWonTheGame" => {
                if args.len() != 1 {
                    return Err(format!("bad_arity:assertHasNotWonTheGame/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertHasNotWonTheGame".to_owned())?;
                ops.push(LiveExecIrOp::AssertPlayerStateBool {
                    player,
                    query: "hasWon",
                    expected: false,
                });
            }
            "checkCommandCardCount" => match args.len() {
                5 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkCommandCardCount".to_owned())?;
                    let expected = eval_int_expr(&args[4], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkCommandCardCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertCommandZoneCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                6 => {
                    let player = ExecSeat::parse(&args[3])
                        .ok_or_else(|| "bad_player:checkCommandCardCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[4], &string_vars)
                        .ok_or_else(|| "dynamic_card:checkCommandCardCount".to_owned())?;
                    let expected = eval_int_expr(&args[5], &int_vars)
                        .ok_or_else(|| "dynamic_int:checkCommandCardCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertCommandZoneCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:checkCommandCardCount/{n}")),
            },
            "Assert.assertNotNull" | "assertNotNull" => {
                let target_arg = match args.len() {
                    1 => args[0].trim(),
                    2 => args[1].trim(),
                    n => return Err(format!("bad_arity:Assert.assertNotNull/{n}")),
                };
                if let Some((player, card_name)) = perm_vars.get(target_arg) {
                    ops.push(LiveExecIrOp::AssertPermExists {
                        player: *player,
                        card_name: card_name.clone(),
                        expected: true,
                    });
                } else {
                    return Err("unsupported_junit_expr:Assert.assertNotNull".to_owned());
                }
            }
            "Assert.assertNull" | "assertNull" => {
                let target_arg = match args.len() {
                    1 => args[0].trim(),
                    2 => args[1].trim(),
                    n => return Err(format!("bad_arity:Assert.assertNull/{n}")),
                };
                if let Some((player, card_name)) = perm_vars.get(target_arg) {
                    ops.push(LiveExecIrOp::AssertPermExists {
                        player: *player,
                        card_name: card_name.clone(),
                        expected: false,
                    });
                } else {
                    return Err("unsupported_junit_expr:Assert.assertNull".to_owned());
                }
            }
            "Assert.assertEquals" | "assertEquals" => {
                let (exp_arg, act_arg) = match args.len() {
                    2 => (&args[0], &args[1]),
                    3 => (&args[1], &args[2]),
                    n => return Err(format!("bad_arity:Assert.assertEquals/{n}")),
                };
                if let (Some(e), Some(a)) = (
                    eval_int_expr(exp_arg, &int_vars),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    if e != a {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: format!("assertEquals:exp={e}:act={a}"),
                        });
                    }
                } else if let (Some(e), Some(a)) = (
                    resolve_arg_str(exp_arg, &string_vars),
                    resolve_arg_str(act_arg, &string_vars),
                ) {
                    if e != a {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: format!("assertEquals:exp={e}:act={a}"),
                        });
                    }
                } else if let (Some(e), Some((var_name, expected_sz))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_mana_options_size_call(act_arg, &mana_option_vars),
                ) {
                    let _ = expected_sz;
                    ops.push(LiveExecIrOp::AssertManaOptionsSize {
                        var_name,
                        expected: usize::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(e), Some((player, stat))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_player_stat_query(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerStat {
                        player,
                        stat,
                        expected: e,
                    });
                } else if let (Some((player, stat)), Some(e)) = (
                    parse_player_stat_query(exp_arg),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerStat {
                        player,
                        stat,
                        expected: e,
                    });
                } else if let (Some(e), Some((player, card_name, stat))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_perm_var_stat(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermStat {
                        player,
                        card_name,
                        stat,
                        expected: e,
                    });
                } else if let (Some((player, card_name, stat)), Some(e)) = (
                    parse_perm_var_stat(exp_arg, &perm_vars, &string_vars),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermStat {
                        player,
                        card_name,
                        stat,
                        expected: e,
                    });
                } else if let (Some(e), Some((player, card_name))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_perm_attachments_size(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermAttachmentsSize {
                        player,
                        card_name,
                        op: "==",
                        expected: usize::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some((player, card_name)), Some(e)) = (
                    parse_perm_attachments_size(exp_arg, &perm_vars, &string_vars),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermAttachmentsSize {
                        player,
                        card_name,
                        op: "==",
                        expected: usize::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(e), Some(stat)) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_game_stat_query(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertGameStat { stat, expected: e });
                } else if let (Some(stat), Some(e)) = (
                    parse_game_stat_query(exp_arg),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertGameStat { stat, expected: e });
                } else if let (Some(expected_player), Some(query)) =
                    (parse_player_id_expr(exp_arg), parse_game_id_query(act_arg))
                {
                    ops.push(LiveExecIrOp::AssertGameIdQuery {
                        query,
                        expected_player,
                    });
                } else if let (Some(query), Some(expected_player)) =
                    (parse_game_id_query(exp_arg), parse_player_id_expr(act_arg))
                {
                    ops.push(LiveExecIrOp::AssertGameIdQuery {
                        query,
                        expected_player,
                    });
                } else if let (Some(expected), Some((player, card_name))) = (
                    resolve_arg_str(exp_arg, &string_vars),
                    parse_perm_name_query(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermName {
                        player,
                        card_name,
                        expected,
                    });
                } else if let (Some((player, card_name)), Some(expected)) = (
                    parse_perm_name_query(exp_arg, &perm_vars, &string_vars),
                    resolve_arg_str(act_arg, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermName {
                        player,
                        card_name,
                        expected,
                    });
                } else if let (Some(expected), Some((player, card_name))) = (
                    parse_player_id_expr(exp_arg),
                    parse_perm_controller_query(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermController {
                        player,
                        card_name,
                        expected,
                    });
                } else if let (Some((player, card_name)), Some(expected)) = (
                    parse_perm_controller_query(exp_arg, &perm_vars, &string_vars),
                    parse_player_id_expr(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertPermController {
                        player,
                        card_name,
                        expected,
                    });
                } else if let (Some((_, host_name)), Some((player, card_name))) = (
                    parse_perm_id_ref(exp_arg, &perm_vars, &string_vars),
                    parse_perm_attached_to_query(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermAttachedTo {
                        player,
                        card_name,
                        expected_host: host_name,
                    });
                } else if let (Some((player, card_name)), Some((_, host_name))) = (
                    parse_perm_attached_to_query(exp_arg, &perm_vars, &string_vars),
                    parse_perm_id_ref(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermAttachedTo {
                        player,
                        card_name,
                        expected_host: host_name,
                    });
                } else if let Some((exp_v, act_v)) =
                    eval_distribute_values_eq(exp_arg, act_arg, &int_vars)
                {
                    if exp_v != act_v {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: format!("assertEquals:exp={exp_v:?}:act={act_v:?}"),
                        });
                    }
                } else if let (Some(expected), Some((player, query))) = (
                    resolve_arg_str(exp_arg, &string_vars),
                    parse_player_mana_str_query(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerManaStr {
                        player,
                        query,
                        expected,
                    });
                } else if let (Some((player, query)), Some(expected)) = (
                    parse_player_mana_str_query(exp_arg),
                    resolve_arg_str(act_arg, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerManaStr {
                        player,
                        query,
                        expected,
                    });
                } else if let (Some(expected), Some((player, zone, from_top))) = (
                    resolve_arg_str(exp_arg, &string_vars),
                    parse_player_zone_edge_name(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerZoneEdgeName {
                        player,
                        zone,
                        from_top,
                        expected,
                    });
                } else if let (Some((player, zone, from_top)), Some(expected)) = (
                    parse_player_zone_edge_name(exp_arg),
                    resolve_arg_str(act_arg, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerZoneEdgeName {
                        player,
                        zone,
                        from_top,
                        expected,
                    });
                } else if let (Some(e), Some((player, counter_type))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_player_counter_count(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerCounterCount {
                        player,
                        counter_type,
                        expected: u32::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some((player, counter_type)), Some(e)) = (
                    parse_player_counter_count(exp_arg),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerCounterCount {
                        player,
                        counter_type,
                        expected: u32::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(e), Some((player, color))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_player_mana_pool_get(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerManaPoolUnit {
                        player,
                        color,
                        expected: u32::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some((player, color)), Some(e)) = (
                    parse_player_mana_pool_get(exp_arg),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPlayerManaPoolUnit {
                        player,
                        color,
                        expected: u32::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(e), Some(card_type)) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_game_battlefield_count(act_arg),
                ) {
                    ops.push(LiveExecIrOp::AssertGameBattlefieldCount {
                        card_type,
                        expected: usize::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(card_type), Some(e)) = (
                    parse_game_battlefield_count(exp_arg),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertGameBattlefieldCount {
                        card_type,
                        expected: usize::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(exp_bool), Some((player, card_name, query, flag))) = (
                    parse_bool_expr(exp_arg, &bool_vars),
                    parse_perm_bool_query(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermBool {
                        player,
                        card_name,
                        query,
                        expected: if flag { exp_bool } else { !exp_bool },
                    });
                } else if let (Some((player, card_name, query, flag)), Some(exp_bool)) = (
                    parse_perm_bool_query(exp_arg, &perm_vars, &string_vars),
                    parse_bool_expr(act_arg, &bool_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermBool {
                        player,
                        card_name,
                        query,
                        expected: if flag { exp_bool } else { !exp_bool },
                    });
                } else if let (Some(exp_bool), Some((player, card_name))) = (
                    parse_bool_expr(exp_arg, &bool_vars),
                    parse_perm_var_is_tapped(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertTapped {
                        player,
                        card_name,
                        expected: exp_bool,
                    });
                } else if let (Some((player, card_name)), Some(exp_bool)) = (
                    parse_perm_var_is_tapped(exp_arg, &perm_vars, &string_vars),
                    parse_bool_expr(act_arg, &bool_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertTapped {
                        player,
                        card_name,
                        expected: exp_bool,
                    });
                } else if let (Some(exp_bool), Some((player, card_name, color))) = (
                    parse_bool_expr(exp_arg, &bool_vars),
                    parse_perm_color_query(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermColor {
                        player,
                        card_name,
                        color,
                        expected: exp_bool,
                    });
                } else if let (Some((player, card_name, color)), Some(exp_bool)) = (
                    parse_perm_color_query(exp_arg, &perm_vars, &string_vars),
                    parse_bool_expr(act_arg, &bool_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertPermColor {
                        player,
                        card_name,
                        color,
                        expected: exp_bool,
                    });
                } else if let (Some(e), Some((player, card_name, counter_type))) = (
                    eval_int_expr(exp_arg, &int_vars),
                    parse_perm_var_counter(act_arg, &perm_vars, &string_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertCounterCount {
                        player,
                        card_name,
                        counter_type,
                        expected: u32::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some((player, card_name, counter_type)), Some(e)) = (
                    parse_perm_var_counter(exp_arg, &perm_vars, &string_vars),
                    eval_int_expr(act_arg, &int_vars),
                ) {
                    ops.push(LiveExecIrOp::AssertCounterCount {
                        player,
                        card_name,
                        counter_type,
                        expected: u32::try_from(e.max(0)).unwrap_or(0),
                    });
                } else if let (Some(e), Some(a)) = (
                    eval_pure_int_call(exp_arg, &string_vars)
                        .or_else(|| eval_int_expr(exp_arg, &int_vars)),
                    eval_pure_int_call(act_arg, &string_vars)
                        .or_else(|| eval_int_expr(act_arg, &int_vars)),
                ) {
                    if e != a {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: format!("assertEquals:exp={e}:act={a}"),
                        });
                    }
                } else if let (Some(e), Some(a)) = (
                    resolve_arg_str(exp_arg, &string_vars)
                        .or_else(|| eval_pure_str_call(exp_arg, &string_vars, &int_vars)),
                    resolve_arg_str(act_arg, &string_vars)
                        .or_else(|| eval_pure_str_call(act_arg, &string_vars, &int_vars)),
                ) {
                    if e != a {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: format!("assertEquals:exp={e}:act={a}"),
                        });
                    }
                } else if let Some(dsl_op) =
                    lower_dsl_assert_equals_op(&args, &perm_vars, &int_vars)
                {
                    ops.push(dsl_op);
                } else {
                    return Err("unsupported_junit_expr:Assert.assertEquals".to_owned());
                }
            }
            "Assert.assertTrue" | "assertTrue" => {
                let mut cond_raw = match args.len() {
                    1 => args[0].trim(),
                    2 => args[1].trim(),
                    n => return Err(format!("bad_arity:Assert.assertTrue/{n}")),
                };
                let mut expected_bool = true;
                if let Some((lhs, rhs)) = cond_raw.split_once("!= null &&")
                    && resolve_perm_ref(lhs, &perm_vars, &string_vars).is_some()
                {
                    cond_raw = rhs.trim();
                }
                if let Some(neg) = cond_raw.strip_prefix('!') {
                    expected_bool = !expected_bool;
                    cond_raw = neg.trim();
                }
                let cond_arg = cond_raw;
                if let Some(var_name) = parse_mana_options_empty_call(cond_arg, &mana_option_vars) {
                    ops.push(LiveExecIrOp::AssertManaOptionsEmpty {
                        var_name,
                        expected_empty: expected_bool,
                    });
                } else if let Some((player, query)) = parse_player_state_bool(cond_arg) {
                    ops.push(LiveExecIrOp::AssertPlayerStateBool {
                        player,
                        query,
                        expected: expected_bool,
                    });
                } else if let Some(query) = parse_game_state_bool(cond_arg) {
                    ops.push(LiveExecIrOp::AssertGameStateBool {
                        query,
                        expected: expected_bool,
                    });
                } else if expected_bool
                    && let Some((query, expected_player)) = parse_game_id_equals(cond_arg)
                {
                    ops.push(LiveExecIrOp::AssertGameIdQuery {
                        query,
                        expected_player,
                    });
                } else if expected_bool
                    && let Some((player, query, expected)) =
                        parse_player_mana_str_equals(cond_arg, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPlayerManaStr {
                        player,
                        query,
                        expected,
                    });
                } else if expected_bool
                    && let Some((player, stat, op, rhs)) =
                        parse_player_stat_cmp(cond_arg, &int_vars)
                {
                    ops.push(LiveExecIrOp::AssertPlayerStatCmp {
                        player,
                        stat,
                        op,
                        rhs,
                    });
                } else if expected_bool
                    && let Some((player, card_name, op, expected)) = parse_perm_attachments_size_cmp(
                        cond_arg,
                        &perm_vars,
                        &string_vars,
                        &int_vars,
                    )
                {
                    ops.push(LiveExecIrOp::AssertPermAttachmentsSize {
                        player,
                        card_name,
                        op,
                        expected,
                    });
                } else if let Some((player, card_name, sub_type)) =
                    parse_perm_var_has_subtype(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertSubtype {
                        player,
                        card_name,
                        subtype: sub_type,
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name, kw)) =
                    parse_perm_has_keyword(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermHasKeyword {
                        player,
                        card_name,
                        keyword: kw,
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name, color)) =
                    parse_perm_color_query(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermColor {
                        player,
                        card_name,
                        color,
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name)) =
                    parse_perm_is_colorless(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermBool {
                        player,
                        card_name,
                        query: "isColorless",
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name, query, flag)) =
                    parse_perm_bool_query(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermBool {
                        player,
                        card_name,
                        query,
                        expected: if flag { expected_bool } else { !expected_bool },
                    });
                } else if let Some((player, card_name)) =
                    parse_perm_var_is_tapped(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertTapped {
                        player,
                        card_name,
                        expected: expected_bool,
                    });
                } else if let Some(val) = eval_have_same_names(cond_arg, &string_vars)
                    .or_else(|| parse_bool_expr(cond_arg, &bool_vars))
                {
                    if val != expected_bool {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: if expected_bool {
                                "assertTrue:false".to_owned()
                            } else {
                                "assertFalse:true".to_owned()
                            },
                        });
                    }
                } else if let Some(dsl_op) = lower_dsl_assert_true_op(&args, &perm_vars, &int_vars)
                {
                    ops.push(dsl_op);
                } else {
                    return Err("unsupported_junit_expr:Assert.assertTrue".to_owned());
                }
            }
            "Assert.assertFalse" | "assertFalse" => {
                let mut cond_raw = match args.len() {
                    1 => args[0].trim(),
                    2 => args[1].trim(),
                    n => return Err(format!("bad_arity:Assert.assertFalse/{n}")),
                };
                let mut expected_bool = false;
                if let Some(neg) = cond_raw.strip_prefix('!') {
                    expected_bool = !expected_bool;
                    cond_raw = neg.trim();
                }
                let cond_arg = cond_raw;
                if let Some(var_name) = parse_mana_options_empty_call(cond_arg, &mana_option_vars) {
                    ops.push(LiveExecIrOp::AssertManaOptionsEmpty {
                        var_name,
                        expected_empty: expected_bool,
                    });
                } else if let Some((player, query)) = parse_player_state_bool(cond_arg) {
                    ops.push(LiveExecIrOp::AssertPlayerStateBool {
                        player,
                        query,
                        expected: expected_bool,
                    });
                } else if let Some(query) = parse_game_state_bool(cond_arg) {
                    ops.push(LiveExecIrOp::AssertGameStateBool {
                        query,
                        expected: expected_bool,
                    });
                } else if expected_bool
                    && let Some((query, expected_player)) = parse_game_id_equals(cond_arg)
                {
                    ops.push(LiveExecIrOp::AssertGameIdQuery {
                        query,
                        expected_player,
                    });
                } else if expected_bool
                    && let Some((player, query, expected)) =
                        parse_player_mana_str_equals(cond_arg, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPlayerManaStr {
                        player,
                        query,
                        expected,
                    });
                } else if expected_bool
                    && let Some((player, stat, op, rhs)) =
                        parse_player_stat_cmp(cond_arg, &int_vars)
                {
                    ops.push(LiveExecIrOp::AssertPlayerStatCmp {
                        player,
                        stat,
                        op,
                        rhs,
                    });
                } else if let Some((player, card_name, sub_type)) =
                    parse_perm_var_has_subtype(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertSubtype {
                        player,
                        card_name,
                        subtype: sub_type,
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name, kw)) =
                    parse_perm_has_keyword(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermHasKeyword {
                        player,
                        card_name,
                        keyword: kw,
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name, color)) =
                    parse_perm_color_query(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermColor {
                        player,
                        card_name,
                        color,
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name)) =
                    parse_perm_is_colorless(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermBool {
                        player,
                        card_name,
                        query: "isColorless",
                        expected: expected_bool,
                    });
                } else if let Some((player, card_name, query, flag)) =
                    parse_perm_bool_query(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertPermBool {
                        player,
                        card_name,
                        query,
                        expected: if flag { expected_bool } else { !expected_bool },
                    });
                } else if let Some((player, card_name)) =
                    parse_perm_var_is_tapped(cond_arg, &perm_vars, &string_vars)
                {
                    ops.push(LiveExecIrOp::AssertTapped {
                        player,
                        card_name,
                        expected: expected_bool,
                    });
                } else if let Some(val) = eval_have_same_names(cond_arg, &string_vars)
                    .or_else(|| parse_bool_expr(cond_arg, &bool_vars))
                {
                    if val != expected_bool {
                        ops.push(LiveExecIrOp::AssertFail {
                            message: if expected_bool {
                                "assertTrue:false".to_owned()
                            } else {
                                "assertFalse:true".to_owned()
                            },
                        });
                    }
                } else if let Some(dsl_op) = lower_dsl_assert_false_op(&args, &perm_vars, &int_vars)
                {
                    ops.push(dsl_op);
                } else {
                    return Err("unsupported_junit_expr:Assert.assertFalse".to_owned());
                }
            }
            "addCustomCardWithAbility" => {
                if args.len() < 3 {
                    return Err(format!("bad_arity:addCustomCardWithAbility/{}", args.len()));
                }
                let name = resolve_arg_str(&args[0], &string_vars)
                    .unwrap_or_else(|| args[0].trim().to_owned());
                let player = ExecSeat::parse(&args[1])
                    .ok_or_else(|| "bad_player:addCustomCardWithAbility".to_owned())?;
                let mut zone = ZoneKind::Battlefield;
                let mut is_creature = false;
                for a in args.iter().skip(2) {
                    let t = a.trim();
                    if let Some(z) = parse_zone(t) {
                        zone = z;
                    }
                    if t.contains("CardType.CREATURE") {
                        is_creature = true;
                    }
                }
                ops.push(LiveExecIrOp::AddCustomCard {
                    name,
                    player,
                    zone,
                    is_creature,
                });
            }
            "Assert.fail" | "fail" => {
                let message = args
                    .first()
                    .and_then(|a| resolve_arg_str(a, &string_vars))
                    .unwrap_or_else(|| "Assert.fail".to_owned());
                ops.push(LiveExecIrOp::AssertFail { message });
            }
            "addEmblem" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:addEmblem/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:addEmblem".to_owned())?;
                let emblem_name = resolve_arg_str(&args[1], &string_vars)
                    .unwrap_or_else(|| args[1].trim().to_owned());
                ops.push(LiveExecIrOp::AddEmblem {
                    player,
                    emblem_name,
                });
            }
            "setFlipCoinResult" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:setFlipCoinResult/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:setFlipCoinResult".to_owned())?;
                let heads = parse_bool_expr(&args[1], &bool_vars)
                    .ok_or_else(|| "dynamic_bool:setFlipCoinResult".to_owned())?;
                ops.push(LiveExecIrOp::SetFlipCoinResult { player, heads });
            }
            "assertBattle" => {
                if args.len() != 3 {
                    return Err(format!("bad_arity:assertBattle/{}", args.len()));
                }
                let owner = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertBattle".to_owned())?;
                let protector = ExecSeat::parse(&args[1])
                    .ok_or_else(|| "bad_player:assertBattle".to_owned())?;
                let card_name = resolve_arg_str(&args[2], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertBattle".to_owned())?;
                ops.push(LiveExecIrOp::AssertBattle {
                    owner,
                    protector,
                    card_name,
                });
            }
            "assertBlitzed" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:assertBlitzed/{}", args.len()));
                }
                let card_name = resolve_arg_str(&args[0], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertBlitzed".to_owned())?;
                let expected = parse_bool_expr(&args[1], &bool_vars)
                    .ok_or_else(|| "dynamic_bool:assertBlitzed".to_owned())?;
                ops.push(LiveExecIrOp::AssertBlitzed {
                    card_name,
                    expected,
                });
            }
            "assertSpeed" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:assertSpeed/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:assertSpeed".to_owned())?;
                let expected = eval_int_expr(&args[1], &int_vars)
                    .ok_or_else(|| "dynamic_int:assertSpeed".to_owned())?;
                ops.push(LiveExecIrOp::AssertSpeed {
                    player,
                    expected: u8::try_from(expected.clamp(0, 4)).unwrap_or(0),
                });
            }
            "assertCounterOnExiledCardCount" => {
                if args.len() != 3 {
                    return Err(format!(
                        "bad_arity:assertCounterOnExiledCardCount/{}",
                        args.len()
                    ));
                }
                let card_name = resolve_arg_str(&args[0], &string_vars)
                    .ok_or_else(|| "dynamic_card:assertCounterOnExiledCardCount".to_owned())?;
                let counter_type = args[1].trim().to_owned();
                let expected = eval_int_expr(&args[2], &int_vars)
                    .ok_or_else(|| "dynamic_int:assertCounterOnExiledCardCount".to_owned())?;
                ops.push(LiveExecIrOp::AssertCounterOnExiledCardCount {
                    card_name,
                    counter_type,
                    expected: u32::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "initLibrary" => {
                if !args.is_empty() {
                    return Err(format!("bad_arity:initLibrary/{}", args.len()));
                }
                ops.push(LiveExecIrOp::InitLibrary);
            }
            "assertLibrary" => {
                if args.len() < 2 {
                    return Err(format!("bad_arity:assertLibrary/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:assertLibrary".to_owned())?;
                let mut cards = Vec::with_capacity(args.len() - 1);
                for a in &args[1..] {
                    let cname = resolve_arg_str(a, &string_vars)
                        .ok_or_else(|| "dynamic_card:assertLibrary".to_owned())?;
                    cards.push(cname);
                }
                ops.push(LiveExecIrOp::AssertLibrary { player, cards });
            }
            "addPlane" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:addPlane/{}", args.len()));
                }
                let player =
                    ExecSeat::parse(&args[0]).ok_or_else(|| "bad_player:addPlane".to_owned())?;
                let plane_name = resolve_arg_str(&args[1], &string_vars)
                    .unwrap_or_else(|| args[1].trim().to_owned());
                ops.push(LiveExecIrOp::AddPlane { player, plane_name });
            }
            "rollbackAfterActionsStart" => {
                ops.push(LiveExecIrOp::RollbackStart);
            }
            "rollbackAfterActionsEnd" => {
                ops.push(LiveExecIrOp::RollbackEnd);
            }
            "disableManaAutoPayment" => {
                ops.push(LiveExecIrOp::SkipInitShuffling);
            }
            "setDieRollResult" => {
                if args.len() != 2 {
                    return Err(format!("bad_arity:setDieRollResult/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[0])
                    .ok_or_else(|| "bad_player:setDieRollResult".to_owned())?;
                let value = eval_int_expr(&args[1], &int_vars)
                    .ok_or_else(|| "dynamic_int:setDieRollResult".to_owned())?;
                ops.push(LiveExecIrOp::SetDieRollResult { player, value });
            }
            "assertCommandZoneCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertCommandZoneCount".to_owned())?;
                    let expected = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertCommandZoneCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertCommandZoneCount {
                        player,
                        card_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertCommandZoneCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertCommandZoneCount".to_owned())?;
                    let expected = eval_int_expr(&args[2], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertCommandZoneCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertCommandZoneCount {
                        player,
                        card_name: Some(card_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertCommandZoneCount/{n}")),
            },
            "checkHandCardCount" => {
                if args.len() != 6 {
                    return Err(format!("bad_arity:checkHandCardCount/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkHandCardCount".to_owned())?;
                let card_name = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_card:checkHandCardCount".to_owned())?;
                let expected = eval_int_expr(&args[5], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkHandCardCount".to_owned())?;
                ops.push(LiveExecIrOp::AssertHandCount {
                    player,
                    card_name: Some(card_name),
                    expected: usize::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "checkAttackers" => {
                if args.len() < 3 {
                    return Err(format!("bad_arity:checkAttackers/{}", args.len()));
                }
                let turn_i = eval_int_expr(&args[1], &int_vars)
                    .ok_or_else(|| "dynamic_turn:checkAttackers".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let player = ExecSeat::parse(&args[2])
                    .ok_or_else(|| "bad_player:checkAttackers".to_owned())?;
                let mut attackers = Vec::with_capacity(args.len().saturating_sub(3));
                for a in &args[3..] {
                    let cname = resolve_arg_str(a, &string_vars)
                        .ok_or_else(|| "dynamic_card:checkAttackers".to_owned())?;
                    attackers.push(cname);
                }
                ops.push(LiveExecIrOp::CheckAttackers {
                    turn,
                    player,
                    attackers,
                });
            }
            "checkHandCount" => {
                if args.len() != 5 {
                    return Err(format!("bad_arity:checkHandCount/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkHandCount".to_owned())?;
                let expected = eval_int_expr(&args[4], &int_vars)
                    .ok_or_else(|| "dynamic_int:checkHandCount".to_owned())?;
                ops.push(LiveExecIrOp::CheckHandCount {
                    player,
                    expected: usize::try_from(expected.max(0)).unwrap_or(0),
                });
            }
            "checkPermanentTapped" => {
                if !(6..=7).contains(&args.len()) {
                    return Err(format!("bad_arity:checkPermanentTapped/{}", args.len()));
                }
                let player = ExecSeat::parse(&args[3])
                    .ok_or_else(|| "bad_player:checkPermanentTapped".to_owned())?;
                let card_name = resolve_arg_str(&args[4], &string_vars)
                    .ok_or_else(|| "dynamic_card:checkPermanentTapped".to_owned())?;
                let expected_tapped = match args[5].trim() {
                    "true" => true,
                    "false" => false,
                    _ => return Err("dynamic_bool:checkPermanentTapped".to_owned()),
                };
                let expected_count = if args.len() == 7 {
                    eval_int_expr(&args[6], &int_vars)
                        .map(|n| usize::try_from(n.max(0)).unwrap_or(0))
                } else {
                    None
                };
                ops.push(LiveExecIrOp::CheckPermanentTapped {
                    player,
                    card_name,
                    expected_tapped,
                    expected_count,
                });
            }
            "checkBlockers" => {
                if args.len() < 3 {
                    return Err(format!("bad_arity:checkBlockers/{}", args.len()));
                }
                let turn_i = eval_int_expr(&args[1], &int_vars)
                    .ok_or_else(|| "dynamic_turn:checkBlockers".to_owned())?;
                let turn = u32::try_from(turn_i.max(1)).unwrap_or(1);
                let player = ExecSeat::parse(&args[2])
                    .ok_or_else(|| "bad_player:checkBlockers".to_owned())?;
                let mut blockers = Vec::with_capacity(args.len().saturating_sub(3));
                for a in &args[3..] {
                    let cname = resolve_arg_str(a, &string_vars)
                        .ok_or_else(|| "dynamic_card:checkBlockers".to_owned())?;
                    blockers.push(cname);
                }
                ops.push(LiveExecIrOp::CheckBlockers {
                    turn,
                    player,
                    blockers,
                });
            }
            "assertTokenCount" => match args.len() {
                2 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertTokenCount".to_owned())?;
                    let expected = eval_int_expr(&args[1], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertTokenCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertTokenCount {
                        player,
                        token_name: None,
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                3 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertTokenCount".to_owned())?;
                    let token_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertTokenCount".to_owned())?;
                    let expected = eval_int_expr(&args[2], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertTokenCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertTokenCount {
                        player,
                        token_name: Some(token_name),
                        expected: usize::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertTokenCount/{n}")),
            },
            "assertCounterCount" => match args.len() {
                3 => {
                    if let Some(player) = ExecSeat::parse(&args[0])
                        && args[1].trim().starts_with("CounterType.")
                    {
                        let counter_type = args[1].trim().to_owned();
                        let expected = eval_int_expr(&args[2], &int_vars)
                            .ok_or_else(|| "dynamic_int:assertCounterCount".to_owned())?;
                        ops.push(LiveExecIrOp::AssertPlayerCounterCount {
                            player,
                            counter_type,
                            expected: u32::try_from(expected.max(0)).unwrap_or(0),
                        });
                    } else {
                        let card_name = resolve_arg_str(&args[0], &string_vars)
                            .ok_or_else(|| "dynamic_card:assertCounterCount".to_owned())?;
                        let counter_type = args[1].trim().to_owned();
                        let expected = eval_int_expr(&args[2], &int_vars)
                            .ok_or_else(|| "dynamic_int:assertCounterCount".to_owned())?;
                        ops.push(LiveExecIrOp::AssertCounterCount {
                            player: None,
                            card_name,
                            counter_type,
                            expected: u32::try_from(expected.max(0)).unwrap_or(0),
                        });
                    }
                }
                4 => {
                    let player = ExecSeat::parse(&args[0])
                        .ok_or_else(|| "bad_player:assertCounterCount".to_owned())?;
                    let card_name = resolve_arg_str(&args[1], &string_vars)
                        .ok_or_else(|| "dynamic_card:assertCounterCount".to_owned())?;
                    let counter_type = args[2].trim().to_owned();
                    let expected = eval_int_expr(&args[3], &int_vars)
                        .ok_or_else(|| "dynamic_int:assertCounterCount".to_owned())?;
                    ops.push(LiveExecIrOp::AssertCounterCount {
                        player: Some(player),
                        card_name,
                        counter_type,
                        expected: u32::try_from(expected.max(0)).unwrap_or(0),
                    });
                }
                n => return Err(format!("bad_arity:assertCounterCount/{n}")),
            },
            other => return Err(format!("unsupported_call:{other}")),
        }
    }

    Ok(ops)
}

fn parse_starting_loyalty(oracle_text: &str) -> u32 {
    let lower = oracle_text.to_ascii_lowercase();
    lower
        .split("starting loyalty ")
        .nth(1)
        .and_then(|rest| rest.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|digits| digits.parse::<u32>().ok())
        .unwrap_or(0)
}

fn strip_leading_alias_prefix(norm: &str) -> (&str, Option<&str>) {
    let trimmed = norm.trim_start();
    if let Some(rest) = trimmed.strip_prefix('@')
        && let Some((alias, tail)) = rest.split_once(char::is_whitespace)
    {
        return (tail.trim_start(), Some(alias));
    }
    (trimmed, None)
}

fn find_perm_by_alias_or_name(
    state: &GameState,
    controller: Option<PlayerId>,
    norm_filter: &str,
) -> Option<ObjectId> {
    if let Some(al) = norm_filter.strip_prefix('@') {
        let base_al = al.split('.').next().unwrap_or(al);
        return state
            .permanents
            .values()
            .find(|p| {
                controller.is_none_or(|c| p.controller == c)
                    && p.card_def_id
                        .as_str()
                        .to_ascii_lowercase()
                        .split('@')
                        .nth(1)
                        .is_some_and(|tag| tag == al || tag == base_al)
            })
            .map(|p| p.object_id);
    }
    state
        .permanents
        .values()
        .find(|p| {
            controller.is_none_or(|c| p.controller == c)
                && card_name_matches_filter(p.card_def_id.as_str(), norm_filter)
        })
        .map(|p| p.object_id)
}

fn find_perm_by_name(state: &GameState, player: PlayerId, name: &str) -> Option<ObjectId> {
    let norm = name.to_ascii_lowercase();
    state
        .permanents
        .values()
        .find(|p| p.controller == player && card_name_matches_filter(p.card_def_id.as_str(), &norm))
        .map(|p| p.object_id)
}

fn has_dies_exile_replacement(
    state: &GameState,
    dying_oid: ObjectId,
    dying_name: &str,
    dying_oracle: &str,
    hydration: &BTreeMap<String, OracleHydration>,
) -> bool {
    if crate::synth_ir_bridge::has_self_dies_exile_replacement_ir(dying_name, "", dying_oracle) {
        return true;
    }
    state.permanents.values().any(|p| {
        if p.object_id == dying_oid {
            return false;
        }
        let Some(sp) = lookup_card_hydrated(p.card_def_id.as_str(), hydration) else {
            return false;
        };
        crate::synth_ir_bridge::has_broad_dies_exile_replacement_ir(
            p.card_def_id.as_str(),
            "",
            &sp.oracle_text,
        )
    })
}

fn move_perm_to_zone(
    state: &mut GameState,
    oid: ObjectId,
    dest: ZoneKind,
    owner_hint: Option<PlayerId>,
) {
    if let Some(perm) = state.permanents.remove(&oid) {
        let bf_id = zone_key(ZoneKind::Battlefield, Some(perm.controller));
        if let Some(bf) = state.zones.get_mut(&bf_id) {
            let _ = bf.remove(oid);
        }
        let target_owner = if dest == ZoneKind::Exile {
            None
        } else {
            owner_hint.or(Some(perm.owner))
        };
        ensure_zone(state, dest, target_owner).push_top(oid);
    }
}

fn card_name_matches_filter(actual_name: &str, filter_lower: &str) -> bool {
    if filter_lower.contains('@') {
        actual_name.to_ascii_lowercase() == filter_lower
    } else {
        strip_card_tag(actual_name).trim().to_ascii_lowercase() == filter_lower
    }
}

fn count_in_zone(
    state: &GameState,
    obj_names: &BTreeMap<ObjectId, String>,
    zone: ZoneKind,
    owner: Option<PlayerId>,
    name_filter: Option<&str>,
) -> usize {
    let norm = name_filter.map(str::to_ascii_lowercase);
    if zone == ZoneKind::Battlefield
        && let Some(p) = owner
    {
        return state
            .permanents
            .values()
            .filter(|perm| {
                perm.controller == p
                    && norm
                        .as_deref()
                        .is_none_or(|n| card_name_matches_filter(perm.card_def_id.as_str(), n))
            })
            .count();
    }
    let zid = zone_key(zone, owner);
    let Some(contents) = state.zones.get(&zid) else {
        return 0;
    };
    match norm {
        None => contents.len(),
        Some(target) => contents
            .objects()
            .iter()
            .filter(|oid| {
                obj_names
                    .get(oid)
                    .is_some_and(|nm| card_name_matches_filter(nm, &target))
            })
            .count(),
    }
}

fn default_opponent(players: &[PlayerId], actor: PlayerId) -> PlayerId {
    players
        .iter()
        .copied()
        .find(|&p| p != actor)
        .unwrap_or(actor)
}

fn unsupported_result(
    file_label: &str,
    test_id: &str,
    reason: String,
    ops_executed: usize,
) -> LiveExecTestResult {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(test_id.as_bytes());
    bytes.extend_from_slice(b"UNSUPPORTED");
    bytes.extend_from_slice(reason.as_bytes());
    LiveExecTestResult {
        file_label: file_label.to_owned(),
        test_id: test_id.to_owned(),
        bucket: LiveExecBucket::UnsupportedCall,
        ops_executed,
        assertions_checked: 0,
        primary_reason: reason,
        mismatch: None,
        receipt_digest: fnv1a_64(&bytes),
    }
}

fn resolve_pending_pw_attacks(
    file_label: &str,
    test_id: &str,
    ops_executed: usize,
    players: &[PlayerId],
    pending_pw_attacks: &[(u32, PlayerId, String, String)],
    hydration: &BTreeMap<String, OracleHydration>,
    state: &mut GameState,
) -> Option<LiveExecTestResult> {
    for (_t, ac, aname, dname) in pending_pw_attacks {
        let def_pid = default_opponent(players, *ac);
        let pw_id = find_perm_by_name(state, def_pid, dname);
        let is_pw = pw_id.is_some_and(|oid| {
            state.permanents.get(&oid).is_some_and(|p| {
                lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                    .is_some_and(|sp| sp.card_types.contains(&CardType::Planeswalker))
            })
        });
        if !is_pw {
            return Some(unsupported_result(
                file_label,
                test_id,
                "unmodeled_defender_target".to_owned(),
                ops_executed,
            ));
        }
        if let (Some(aid), Some(pwid)) = (find_perm_by_name(state, *ac, aname), pw_id) {
            let atk_pow = state
                .permanents
                .get(&aid)
                .map_or(0, PermanentState::effective_power)
                .max(0);
            if let Some(aperm) = state.permanents.get_mut(&aid) {
                aperm.tapped_state = TapState::Tapped;
            }
            let destroyed_pw = if let Some(pw) = state.permanents.get_mut(&pwid) {
                let cur = pw.counters.get(&CounterKind::Loyalty).copied().unwrap_or(0);
                let dmg = u32::try_from(atk_pow).unwrap_or(0);
                let next = cur.saturating_sub(dmg);
                if next == 0 {
                    let _ = pw.counters.remove(&CounterKind::Loyalty);
                    true
                } else {
                    let _ = pw.counters.insert(CounterKind::Loyalty, next);
                    false
                }
            } else {
                false
            };
            if destroyed_pw {
                move_perm_to_zone(state, pwid, ZoneKind::Graveyard, None);
            }
        }
    }
    let sba = state.check_state_based_actions();
    state.apply_sba(&sba);
    None
}

#[allow(clippy::too_many_arguments)]
fn resolve_pending_combat(
    file_label: &str,
    test_id: &str,
    ops_executed: usize,
    pending_attacks: &[(u32, PlayerId, String, PlayerId)],
    pending_blocks: &BTreeMap<(u32, String), Vec<(PlayerId, String)>>,
    obj_keywords: &BTreeMap<ObjectId, BTreeSet<KeywordAbility>>,
    obj_ext_keywords: &BTreeMap<ObjectId, ExtendedCombatKeywords>,
    state: &mut GameState,
) -> Option<LiveExecTestResult> {
    let mut assignments = Vec::new();
    let mut profiles = BTreeMap::new();
    for (turn, ac, aname, def) in pending_attacks {
        let Some(aid) = find_perm_by_name(state, *ac, aname) else {
            return Some(unsupported_result(
                file_label,
                test_id,
                format!("missing_attacker:{}", aname.to_ascii_lowercase()),
                ops_executed,
            ));
        };
        let Some(aperm) = state.permanents.get(&aid) else {
            continue;
        };
        if !aperm.is_creature {
            return Some(unsupported_result(
                file_label,
                test_id,
                format!("unknown_card_stats:{}", aname.to_ascii_lowercase()),
                ops_executed,
            ));
        }
        let mut blocker_ids = Vec::new();
        if let Some(blist) = pending_blocks.get(&(*turn, aname.to_ascii_lowercase())) {
            for (bc, bname) in blist {
                if let Some(bid) = find_perm_by_name(state, *bc, bname)
                    && let Some(bperm) = state.permanents.get(&bid)
                {
                    if !bperm.is_creature {
                        return Some(unsupported_result(
                            file_label,
                            test_id,
                            format!("unknown_card_stats:{}", bname.to_ascii_lowercase()),
                            ops_executed,
                        ));
                    }
                    blocker_ids.push(bid);
                    let _ = profiles.insert(
                        bid,
                        ExtendedCombatProfile::new(
                            ef_mtg_rules::CombatCreature {
                                object_id: bid,
                                controller: bperm.controller,
                                power: bperm.effective_power(),
                                toughness: bperm.effective_toughness(),
                                marked_damage: bperm.marked_damage,
                                tapped_state: bperm.tapped_state,
                                summoning_sickness: SummoningSickness::Ready,
                                commander_status: CommanderStatus::Standard,
                                keywords: obj_keywords.get(&bid).cloned().unwrap_or_default(),
                            },
                            obj_ext_keywords
                                .get(&bid)
                                .copied()
                                .unwrap_or(ExtendedCombatKeywords::NONE),
                        ),
                    );
                }
            }
        }
        let _ = profiles.insert(
            aid,
            ExtendedCombatProfile::new(
                ef_mtg_rules::CombatCreature {
                    object_id: aid,
                    controller: aperm.controller,
                    power: aperm.effective_power(),
                    toughness: aperm.effective_toughness(),
                    marked_damage: aperm.marked_damage,
                    tapped_state: aperm.tapped_state,
                    summoning_sickness: SummoningSickness::Ready,
                    commander_status: CommanderStatus::Standard,
                    keywords: obj_keywords.get(&aid).cloned().unwrap_or_default(),
                },
                obj_ext_keywords
                    .get(&aid)
                    .copied()
                    .unwrap_or(ExtendedCombatKeywords::NONE),
            ),
        );
        assignments.push(OrderedMultiBlockAssignment {
            attacker: aid,
            target: CombatDefenderTarget::Player(*def),
            ordered_blockers: blocker_ids,
        });
    }
    if let Ok(outcome) = resolve_multi_blocker_combat_cr509_510(
        &assignments,
        &mut profiles,
        &mut state.players,
        &mut state.commander_tracker,
    ) {
        for &tid in &outcome.summary.attacker_tapped_ids {
            if let Some(p) = state.permanents.get_mut(&tid) {
                p.tapped_state = TapState::Tapped;
            }
        }
        // Write back surviving marked damage so assertDamageReceived sees real combat damage.
        for (&oid, prof) in &profiles {
            if let Some(p) = state.permanents.get_mut(&oid) {
                p.marked_damage = prof.creature.marked_damage;
            }
        }
        for &dead_id in &outcome.summary.creatures_to_destroy {
            move_perm_to_zone(state, dead_id, ZoneKind::Graveyard, None);
        }
        let sba = state.check_state_based_actions();
        state.apply_sba(&sba);
    }
    None
}

/// Parses and executes a single Java test method body against `ef-mtg-rules` and `ef-mtg-oracle`.
#[must_use]
pub fn execute_single_java_test(
    file_label: &str,
    test_id: &str,
    base_class: &str,
    body: &str,
) -> LiveExecTestResult {
    let empty = BTreeMap::new();
    execute_single_java_test_with_consts(file_label, test_id, base_class, body, &empty)
}

/// Parses and executes a single Java test method body with class-level `String` constants.
#[must_use]
pub fn execute_single_java_test_with_consts(
    file_label: &str,
    test_id: &str,
    base_class: &str,
    body: &str,
    class_consts: &BTreeMap<String, String>,
) -> LiveExecTestResult {
    let empty = BTreeMap::new();
    execute_single_java_test_with_hydration(
        file_label,
        test_id,
        base_class,
        body,
        class_consts,
        &empty,
    )
}

/// Parses and executes a single Java test method body with class constants and optional
/// runtime MTGJSON [`OracleHydration`] metadata overlays.
#[must_use]
pub fn execute_single_java_test_with_hydration(
    file_label: &str,
    test_id: &str,
    base_class: &str,
    body: &str,
    class_consts: &BTreeMap<String, String>,
    hydration: &BTreeMap<String, OracleHydration>,
) -> LiveExecTestResult {
    let ops = match parse_method_to_ir(body, class_consts) {
        Ok(list) => list,
        Err(reason) => return unsupported_result(file_label, test_id, reason, 0),
    };

    let has_assertion = ops.iter().any(|op| {
        matches!(
            op,
            LiveExecIrOp::AssertLife { .. }
                | LiveExecIrOp::AssertPermanentCount { .. }
                | LiveExecIrOp::AssertGraveyardCount { .. }
                | LiveExecIrOp::AssertHandCount { .. }
                | LiveExecIrOp::AssertPowerToughness { .. }
                | LiveExecIrOp::AssertTapped { .. }
                | LiveExecIrOp::AssertExileCount { .. }
                | LiveExecIrOp::AssertCounterCount { .. }
                | LiveExecIrOp::AssertPlayerCounterCount { .. }
                | LiveExecIrOp::AssertTappedCount { .. }
                | LiveExecIrOp::AssertAbility { .. }
                | LiveExecIrOp::AssertAbilityCount { .. }
                | LiveExecIrOp::AssertType { .. }
                | LiveExecIrOp::AssertLibraryCount { .. }
                | LiveExecIrOp::AssertDamageReceived { .. }
                | LiveExecIrOp::AssertSubtype { .. }
                | LiveExecIrOp::AssertAttachedTo { .. }
                | LiveExecIrOp::CheckStackSize { .. }
                | LiveExecIrOp::CheckMonarch { .. }
                | LiveExecIrOp::CheckStackObject { .. }
                | LiveExecIrOp::AssertColor { .. }
                | LiveExecIrOp::AssertFail { .. }
                | LiveExecIrOp::AssertBattle { .. }
                | LiveExecIrOp::AssertBlitzed { .. }
                | LiveExecIrOp::AssertSpeed { .. }
                | LiveExecIrOp::AssertCounterOnExiledCardCount { .. }
                | LiveExecIrOp::AssertCommandZoneCount { .. }
                | LiveExecIrOp::CheckAttackers { .. }
                | LiveExecIrOp::CheckBlockers { .. }
                | LiveExecIrOp::AssertTokenCount { .. }
                | LiveExecIrOp::CheckHandCount { .. }
                | LiveExecIrOp::CheckPermanentTapped { .. }
                | LiveExecIrOp::ExpectExecuteError
                | LiveExecIrOp::AssertManaOptionsSize { .. }
                | LiveExecIrOp::AssertManaOptionsEmpty { .. }
                | LiveExecIrOp::AssertManaOptions { .. }
                | LiveExecIrOp::AssertPlayerStat { .. }
                | LiveExecIrOp::AssertPlayerStatCmp { .. }
                | LiveExecIrOp::AssertPlayerStateBool { .. }
                | LiveExecIrOp::AssertPermExists { .. }
                | LiveExecIrOp::AssertPermStat { .. }
                | LiveExecIrOp::AssertPermBool { .. }
                | LiveExecIrOp::AssertPermAttachmentsSize { .. }
                | LiveExecIrOp::AssertPermName { .. }
                | LiveExecIrOp::AssertPermController { .. }
                | LiveExecIrOp::AssertPermAttachedTo { .. }
                | LiveExecIrOp::AssertPermHasKeyword { .. }
                | LiveExecIrOp::AssertPermColor { .. }
                | LiveExecIrOp::AssertPlayerZoneEdgeName { .. }
                | LiveExecIrOp::AssertGameBattlefieldCount { .. }
                | LiveExecIrOp::AssertPlayerManaPoolUnit { .. }
                | LiveExecIrOp::AssertPlayerManaStr { .. }
                | LiveExecIrOp::AssertGameStat { .. }
                | LiveExecIrOp::AssertGameIdQuery { .. }
                | LiveExecIrOp::AssertGameStateBool { .. }
                | LiveExecIrOp::AssertEmblemCount { .. }
                | LiveExecIrOp::AssertLibrary { .. }
                | LiveExecIrOp::CheckPlayableAbility { .. }
                | LiveExecIrOp::CheckManaPool { .. }
        )
    });
    if !has_assertion {
        return unsupported_result(file_label, test_id, "no_assertions".to_owned(), 0);
    }

    let is_commander = base_class.contains("Commander");
    let is_multi = base_class.contains("MultiPlayer") || base_class.contains("4Players");
    let players = if is_multi {
        vec![PlayerId(0), PlayerId(1), PlayerId(2), PlayerId(3)]
    } else {
        vec![PlayerId(0), PlayerId(1)]
    };
    let format = if is_commander {
        FormatRules::Commander
    } else {
        FormatRules::Standard
    };

    let Ok(mut state) = GameState::new_game(format, players.clone()) else {
        return unsupported_result(file_label, test_id, "gamestate_init_failed".to_owned(), 0);
    };
    for &p in &players {
        for z in [
            ZoneKind::Library,
            ZoneKind::Hand,
            ZoneKind::Battlefield,
            ZoneKind::Graveyard,
            ZoneKind::Command,
        ] {
            let _ = ensure_zone(&mut state, z, Some(p));
        }
    }
    let _ = ensure_zone(&mut state, ZoneKind::Exile, None);

    let mut next_oid = 1u64;
    let mut obj_names: BTreeMap<ObjectId, String> = BTreeMap::new();
    let mut obj_owners: BTreeMap<ObjectId, PlayerId> = BTreeMap::new();
    let mut obj_keywords: BTreeMap<ObjectId, BTreeSet<KeywordAbility>> = BTreeMap::new();
    let mut obj_keyword_names: BTreeMap<ObjectId, BTreeSet<String>> = BTreeMap::new();
    let mut obj_ext_keywords: BTreeMap<ObjectId, ExtendedCombatKeywords> = BTreeMap::new();
    let mut obj_named_counters: BTreeMap<ObjectId, BTreeMap<String, u32>> = BTreeMap::new();
    let mut obj_is_token: BTreeSet<ObjectId> = BTreeSet::new();
    let mut skip_init_shuffling: bool;
    let mut choice_queue: BTreeMap<PlayerId, VecDeque<String>> = BTreeMap::new();
    let mut choice_amount_queue: BTreeMap<PlayerId, VecDeque<i32>> = BTreeMap::new();
    let mut target_queue: BTreeMap<PlayerId, VecDeque<String>> = BTreeMap::new();
    let mut target_amount_queue: BTreeMap<PlayerId, VecDeque<(String, u32)>> = BTreeMap::new();
    let mut mode_queue: BTreeMap<PlayerId, VecDeque<String>> = BTreeMap::new();
    let mut mana_pool: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut player_energy: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut player_rad: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut player_experience: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut lands_played_turn: BTreeSet<(PlayerId, u32)> = BTreeSet::new();
    let mut custom_destroy_effects: BTreeSet<PlayerId> = BTreeSet::new();
    let mut custom_blink_effects: BTreeSet<PlayerId> = BTreeSet::new();
    let mut custom_damage_effects: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut emblem_names: BTreeMap<PlayerId, Vec<String>> = BTreeMap::new();
    let mut mana_options_snapshots: BTreeMap<String, usize> = BTreeMap::new();
    let mut mana_options_avail: BTreeMap<String, ManaOptionsAvailability> = BTreeMap::new();
    let mut equipment_applied: BTreeMap<ObjectId, (ObjectId, i32, i32)> = BTreeMap::new();
    let mut aura_control_original: BTreeMap<ObjectId, (ObjectId, PlayerId)> = BTreeMap::new();
    let mut eot_pt_deltas: Vec<(ObjectId, i32, i32)> = Vec::new();
    let mut turn_snapshots: Vec<(u32, GameState)> = Vec::new();
    let mut expect_execute_error = false;
    let mut attachment_registry = AttachmentRegistry::new();
    let mut aura_hosts: BTreeMap<ObjectId, ObjectId> = BTreeMap::new();
    let mut day_night = DayNightController::new();
    let mut emblem_registry = EmblemEffectRegistry::new();
    let mut coin_queue = CoinFlipQueue::new(16);
    let battle_registry = BattleRegistry::new();
    let blitz_tracker = BlitzTracker::new();
    let speed_tracker = SpeedTracker::new();
    let exiled_counters = ExiledCardCounterLedger::new();
    let mut ordered_lib = OrderedLibraryHarness::new();
    let mut planar_deck: Option<PlanarDeckState>;
    let mut rollback_scope: BatchedRollbackScope<GameState> = BatchedRollbackScope::default();
    let mut die_roll_queue: BTreeMap<PlayerId, VecDeque<i32>> = BTreeMap::new();
    let mut last_equipment_id: Option<ObjectId> = None;
    let is_ai_base = base_class.contains("BaseAI") || base_class.contains("WithAIHelps");
    let explicit_ai_ops = ops.iter().any(|op| {
        matches!(
            op,
            LiveExecIrOp::AiPlayStep { .. } | LiveExecIrOp::AiPlayPriority { .. }
        )
    });
    let mut auto_ai_ran = false;
    let mut ai_combat_ran = false;
    let mut lifo_stack: Vec<String> = Vec::new();
    let mut split_second_on_stack: Option<(u32, String)> = None;
    let mut spells_cast_this_turn: BTreeMap<(PlayerId, u32), u32> = BTreeMap::new();
    let mut free_cast_used_turn: BTreeSet<(PlayerId, u32)> = BTreeSet::new();
    let has_scripted_ops = ops.iter().any(|op| {
        matches!(
            op,
            LiveExecIrOp::CastSpell { .. }
                | LiveExecIrOp::PlayLand { .. }
                | LiveExecIrOp::ActivateAbility { .. }
                | LiveExecIrOp::Attack { .. }
        )
    });
    let mut ir_ctx = IrExecutionContext::default();
    let mut ops_executed = 0usize;
    let mut assertions_checked = 0usize;
    let mut first_mismatch: Option<LiveExecMismatch> = None;
    let mut spell_cost_discount: BTreeMap<PlayerId, u32> = BTreeMap::new();
    let mut cop_shields: BTreeMap<PlayerId, BTreeSet<String>> = BTreeMap::new();
    let mut monarch: Option<PlayerId> = None;
    let mut next_spell_convoke: BTreeSet<PlayerId> = BTreeSet::new();
    let mut flashback_granted: BTreeSet<ObjectId> = BTreeSet::new();
    let mut current_turn_num: i32 = 1;
    let mut active_player_id: PlayerId = players[0];

    // Collect combat declarations per turn so `block` pairs cleanly with `attack`.
    let mut pending_attacks: Vec<(u32, PlayerId, String, PlayerId)> = Vec::new();
    let mut pending_pw_attacks: Vec<(u32, PlayerId, String, String)> = Vec::new();
    let mut pending_blocks: BTreeMap<(u32, String), Vec<(PlayerId, String)>> = BTreeMap::new();
    for op in &ops {
        if let LiveExecIrOp::Attack {
            turn,
            attacker_controller,
            attacker_name,
            defender,
            defender_name,
        } = op
        {
            let ac = attacker_controller.to_player_id();
            if let Some(dname) = defender_name {
                pending_pw_attacks.push((*turn, ac, attacker_name.clone(), dname.clone()));
                continue;
            }
            let def = defender
                .map(ExecSeat::to_player_id)
                .unwrap_or_else(|| default_opponent(&players, ac));
            pending_attacks.push((*turn, ac, attacker_name.clone(), def));
        } else if let LiveExecIrOp::Block {
            turn,
            blocker_controller,
            blocker_name,
            attacker_name,
        } = op
        {
            pending_blocks
                .entry((*turn, attacker_name.to_ascii_lowercase()))
                .or_default()
                .push((blocker_controller.to_player_id(), blocker_name.clone()));
        }
    }
    let mut combat_resolved = false;
    let mut consumed_choice_ops: BTreeSet<usize> = BTreeSet::new();

    for (op_idx, op) in ops.iter().enumerate() {
        if consumed_choice_ops.contains(&op_idx) {
            continue;
        }
        let advance_turn_to = |tn: i32,
                               current_turn_num: &mut i32,
                               state: &mut GameState,
                               mana_pool: &mut BTreeMap<PlayerId, u32>|
         -> Vec<PlayerId> {
            let mut stepped = Vec::new();
            if tn <= *current_turn_num || players.is_empty() {
                return stepped;
            }
            let prev = *current_turn_num;
            *current_turn_num = tn;
            let span = (tn - prev).min(i32::try_from(players.len()).unwrap_or(1));
            for offset in 1..=span {
                let t = prev.saturating_add(offset);
                let turn_owner =
                    players[usize::try_from((t - 1).max(0)).unwrap_or(0) % players.len()];
                stepped.push(turn_owner);
                for perm in state.permanents.values_mut() {
                    if perm.controller == turn_owner && perm.tapped_state == TapState::Tapped {
                        let doesnt_untap =
                            lookup_card_hydrated(perm.card_def_id.as_str(), hydration).is_some_and(
                                |sp| {
                                    sp.oracle_text
                                        .to_ascii_lowercase()
                                        .contains("doesn't untap")
                                },
                            );
                        if !doesnt_untap {
                            perm.tapped_state = TapState::Untapped;
                        }
                    }
                }
                if let Some(ps) = state.players.get_mut(&turn_owner) {
                    ps.mana_pool.empty_on_step_end();
                }
                let _ = mana_pool.insert(turn_owner, 0);
            }
            stepped
        };
        match op {
            LiveExecIrOp::CastSpell { turn, player, .. }
            | LiveExecIrOp::PlayLand { turn, player, .. }
            | LiveExecIrOp::ActivateAbility { turn, player, .. }
            | LiveExecIrOp::ActivateManaAbility { turn, player, .. }
            | LiveExecIrOp::CheckPlayableAbility { turn, player, .. } => {
                let tn = i32::try_from(*turn).unwrap_or(i32::MAX);
                if tn > current_turn_num && !eot_pt_deltas.is_empty() {
                    for (oid, dp, dt) in eot_pt_deltas.drain(..) {
                        if let Some(p) = state.permanents.get_mut(&oid) {
                            p.power = p.power.saturating_sub(dp);
                            p.toughness = p.toughness.saturating_sub(dt);
                        }
                    }
                }
                let stepped =
                    advance_turn_to(tn, &mut current_turn_num, &mut state, &mut mana_pool);
                if !stepped.is_empty() {
                    lifo_stack.clear();
                    fire_upkeep_triggers(
                        &stepped,
                        &players,
                        hydration,
                        &mut TriggerExecCtx {
                            next_oid: &mut next_oid,
                            state: &mut state,
                            obj_names: &mut obj_names,
                            obj_owners: &mut obj_owners,
                            obj_is_token: &mut obj_is_token,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                        },
                    );
                }
                active_player_id = player.to_player_id();
            }
            LiveExecIrOp::SetStopAt { turn, .. } => {
                let tn = i32::try_from(*turn).unwrap_or(i32::MAX);
                if tn > current_turn_num && !eot_pt_deltas.is_empty() {
                    for (oid, dp, dt) in eot_pt_deltas.drain(..) {
                        if let Some(p) = state.permanents.get_mut(&oid) {
                            p.power = p.power.saturating_sub(dp);
                            p.toughness = p.toughness.saturating_sub(dt);
                        }
                    }
                }
                let stepped =
                    advance_turn_to(tn, &mut current_turn_num, &mut state, &mut mana_pool);
                if !stepped.is_empty() {
                    lifo_stack.clear();
                    fire_upkeep_triggers(
                        &stepped,
                        &players,
                        hydration,
                        &mut TriggerExecCtx {
                            next_oid: &mut next_oid,
                            state: &mut state,
                            obj_names: &mut obj_names,
                            obj_owners: &mut obj_owners,
                            obj_is_token: &mut obj_is_token,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                        },
                    );
                }
            }
            _ => {}
        }
        // In standard test ordering, `setChoice` / `addTarget` immediately follow
        // `castSpell` / `playLand` / `activateAbility` / `activateManaAbility`.
        if matches!(
            op,
            LiveExecIrOp::CastSpell { .. }
                | LiveExecIrOp::PlayLand { .. }
                | LiveExecIrOp::ActivateAbility { .. }
                | LiveExecIrOp::ActivateManaAbility { .. }
        ) {
            let mut look = op_idx + 1;
            loop {
                match ops.get(look) {
                    Some(LiveExecIrOp::SetChoice { player, choice }) => {
                        choice_queue
                            .entry(player.to_player_id())
                            .or_default()
                            .push_back(choice.clone());
                        let _ = consumed_choice_ops.insert(look);
                        look += 1;
                    }
                    Some(LiveExecIrOp::SetModeChoice { player, mode }) => {
                        mode_queue
                            .entry(player.to_player_id())
                            .or_default()
                            .push_back(mode.clone());
                        let _ = consumed_choice_ops.insert(look);
                        look += 1;
                    }
                    Some(LiveExecIrOp::AddTarget { player, target })
                        if matches!(
                            op,
                            LiveExecIrOp::CastSpell { .. }
                                | LiveExecIrOp::ActivateAbility { .. }
                                | LiveExecIrOp::ActivateManaAbility { .. }
                        ) =>
                    {
                        target_queue
                            .entry(player.to_player_id())
                            .or_default()
                            .push_back(target.clone());
                        let _ = consumed_choice_ops.insert(look);
                        look += 1;
                    }
                    Some(LiveExecIrOp::AddTargetAmount {
                        player,
                        target,
                        amount,
                    }) if matches!(
                        op,
                        LiveExecIrOp::CastSpell { .. } | LiveExecIrOp::ActivateAbility { .. }
                    ) =>
                    {
                        target_amount_queue
                            .entry(player.to_player_id())
                            .or_default()
                            .push_back((target.clone(), *amount));
                        let _ = consumed_choice_ops.insert(look);
                        look += 1;
                    }
                    _ => break,
                }
            }
        }
        match op {
            LiveExecIrOp::AddCard {
                zone,
                player,
                card_name,
                count,
                tapped,
            } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                let owner_opt = if *zone == ZoneKind::Exile {
                    None
                } else {
                    Some(pid)
                };
                let spec = lookup_card_hydrated(card_name, hydration);
                for _ in 0..*count {
                    let oid = ObjectId(next_oid);
                    next_oid = next_oid.saturating_add(1);
                    let _ = obj_names.insert(oid, card_name.clone());
                    let _ = obj_owners.insert(oid, pid);
                    if is_token_card_name(card_name) {
                        let _ = obj_is_token.insert(oid);
                    }
                    if let Some(s) = spec.as_deref() {
                        let _ = obj_keywords.insert(oid, s.keywords.iter().copied().collect());
                        let _ = obj_keyword_names.insert(oid, s.keyword_names.clone());
                        let _ = obj_ext_keywords.insert(oid, s.ext_keywords);
                    }
                    ensure_zone(&mut state, *zone, owner_opt).push_top(oid);
                    if *zone == ZoneKind::Battlefield {
                        let (is_c, pow, tough) = spec
                            .as_deref()
                            .map_or((false, 0, 0), |s| (s.is_creature(), s.power, s.toughness));
                        let mut counters = BTreeMap::new();
                        if let Some(s) = spec.as_deref()
                            && s.card_types.contains(&CardType::Planeswalker)
                        {
                            let loy = s
                                .starting_loyalty
                                .max(parse_starting_loyalty(&s.oracle_text));
                            if loy > 0 {
                                let _ = counters.insert(CounterKind::Loyalty, loy);
                            }
                        }
                        let _ = state.permanents.insert(
                            oid,
                            PermanentState {
                                object_id: oid,
                                card_def_id: CardDefId::new(card_name),
                                controller: pid,
                                owner: pid,
                                tapped_state: if *tapped {
                                    TapState::Tapped
                                } else {
                                    TapState::Untapped
                                },
                                counters,
                                power: pow,
                                toughness: tough,
                                marked_damage: 0,
                                is_creature: is_c,
                            },
                        );
                        // CR 122.6: Apply self-only unconditional "enters with N counters".
                        if let Some(s) = spec.as_deref() {
                            let norm_or = s.oracle_text.to_ascii_lowercase();
                            apply_enters_with_counters(
                                oid,
                                &norm_or,
                                false,
                                &mut state,
                                &mut obj_named_counters,
                                &mut obj_keywords,
                                &mut obj_keyword_names,
                            );
                        }
                    }
                }
            }
            LiveExecIrOp::SetLife { player, life } => {
                ops_executed += 1;
                if let Some(ps) = state.players.get_mut(&player.to_player_id()) {
                    ps.life = *life;
                }
            }
            LiveExecIrOp::CastSpell {
                turn,
                phase,
                player,
                card_name,
                target_player,
                target_card,
                ..
            } => {
                if turn_snapshots.len() < 16
                    && turn_snapshots.last().is_none_or(|(t, _)| *t != *turn)
                {
                    turn_snapshots.push((*turn, state.clone()));
                }
                let norm_raw_cast = strip_card_tag(card_name).trim().to_ascii_lowercase();
                let face_down_base = norm_raw_cast
                    .strip_suffix(" using morph")
                    .or_else(|| norm_raw_cast.strip_suffix(" using disguise"));
                if let Some(base_nm) = face_down_base
                    && lookup_card_hydrated(base_nm, hydration).is_some()
                {
                    let controller = player.to_player_id();
                    let hand_id = zone_key(ZoneKind::Hand, Some(controller));
                    let from_hand = state.zones.get(&hand_id).and_then(|z| {
                        z.objects().iter().copied().find(|id| {
                            obj_names
                                .get(id)
                                .is_some_and(|n| card_name_matches_filter(n, base_nm))
                        })
                    });
                    if let Some(cid) = from_hand {
                        let pool_m = mana_pool.get(&controller).copied().unwrap_or(0);
                        let land_m: u32 = state
                            .permanents
                            .values()
                            .filter(|p| {
                                p.controller == controller && p.tapped_state == TapState::Untapped
                            })
                            .map(|p| hydrated_mana_produced(p.card_def_id.as_str(), hydration))
                            .sum();
                        if pool_m.saturating_add(land_m) >= 3 {
                            let use_pool = pool_m.min(3);
                            if use_pool > 0 {
                                let _ = mana_pool.insert(controller, pool_m - use_pool);
                            }
                            let mut rem = 3 - use_pool;
                            let tap_ids: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| {
                                    p.controller == controller
                                        && p.tapped_state == TapState::Untapped
                                        && hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                                            > 0
                                })
                                .map(|p| p.object_id)
                                .collect();
                            for tid in tap_ids {
                                if rem == 0 {
                                    break;
                                }
                                let prod = state.permanents.get(&tid).map_or(0, |p| {
                                    hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                                });
                                if let Some(tp) = state.permanents.get_mut(&tid) {
                                    tp.tapped_state = TapState::Tapped;
                                    rem = rem.saturating_sub(prod);
                                }
                            }
                            if let Some(h) = state.zones.get_mut(&hand_id) {
                                let _ = h.remove(cid);
                            }
                            ensure_zone(&mut state, ZoneKind::Battlefield, Some(controller))
                                .push_top(cid);
                            let _ = obj_names.insert(cid, "Face Down Creature".to_owned());
                            let _ = state.permanents.insert(
                                cid,
                                PermanentState {
                                    object_id: cid,
                                    card_def_id: CardDefId::new("Face Down Creature"),
                                    controller,
                                    owner: controller,
                                    tapped_state: TapState::Untapped,
                                    counters: BTreeMap::new(),
                                    power: 2,
                                    toughness: 2,
                                    marked_damage: 0,
                                    is_creature: true,
                                },
                            );
                            let _ = obj_keywords.insert(cid, BTreeSet::new());
                            let _ = obj_keyword_names.insert(cid, BTreeSet::new());
                            ops_executed += 1;
                            continue;
                        }
                    }
                }
                let Some(spec) = lookup_card_hydrated(card_name, hydration) else {
                    let norm_base = strip_card_tag(card_name).trim().to_ascii_lowercase();
                    let tag = if known_corpus_cards().contains(&norm_base) {
                        format!("unmodeled_known_card:{norm_base}")
                    } else {
                        format!("unmodeled_card:{norm_base}")
                    };
                    return unsupported_result(file_label, test_id, tag, ops_executed);
                };
                ops_executed += 1;
                let controller = player.to_player_id();
                let mut eff_target_player = target_player.map(ExecSeat::to_player_id);
                let mut eff_target_card = target_card.clone();
                let mut first_target_amount: Option<(String, u32)> = None;
                if eff_target_player.is_none()
                    && eff_target_card.is_none()
                    && let Some(queued) = target_queue
                        .get_mut(&controller)
                        .and_then(VecDeque::pop_front)
                        .or_else(|| {
                            let pair = target_amount_queue
                                .get_mut(&controller)
                                .and_then(VecDeque::pop_front);
                            if let Some((ref t, amt)) = pair {
                                first_target_amount = Some((t.clone(), amt));
                            }
                            pair.map(|(t, _amt)| t)
                        })
                {
                    if let Some(seat) = ExecSeat::parse(&queued) {
                        eff_target_player = Some(seat.to_player_id());
                    } else if !queued.contains("TARGET_SKIP") {
                        eff_target_card = Some(queued);
                    }
                }
                let opp =
                    eff_target_player.unwrap_or_else(|| default_opponent(&players, controller));
                let cast_turn = (*turn).max(1);
                let cast_phase_up = phase.to_ascii_uppercase();
                let is_casters_turn = players.is_empty()
                    || players
                        .get(((cast_turn - 1) as usize) % players.len())
                        .copied()
                        == Some(controller);
                let cast_mode_lo = card_name.to_ascii_lowercase();
                let is_face_down_cast = cast_mode_lo.contains(" using morph")
                    || cast_mode_lo.contains(" using disguise");
                let is_flashback_cast = cast_mode_lo.contains(" using flashback");
                let is_escape_cast = cast_mode_lo.contains(" using escape");
                let is_gy_cast = is_flashback_cast || is_escape_cast;
                let clean_card_name = strip_cast_mode_suffix(card_name).to_owned();
                // CR 702.61a: While a spell with split second is on the stack, players can't cast spells.
                if !spec.is_land()
                    && let Some((ss_turn, ref ss_phase)) = split_second_on_stack
                    && ss_turn == cast_turn
                    && ss_phase == &cast_phase_up
                {
                    if first_mismatch.is_none() {
                        first_mismatch = Some(LiveExecMismatch {
                            test_id: test_id.to_owned(),
                            kind: "splitSecond".to_owned(),
                            expected: "cannot cast while split second is on stack".to_owned(),
                            actual: format!("Cast {clean_card_name}"),
                        });
                    }
                    continue;
                }
                // CR 101.2 / CR 601.2 / CR 708.2a / CR 202.3b: Static casting restrictions
                // (face-down Morph/Disguise spells have mana value 0 on the stack).
                let stack_mv = if is_face_down_cast {
                    0
                } else {
                    spec.mana_value
                };
                if !spec.is_land()
                    && let Some(block_reason) = static_cast_blocked_reason(
                        controller,
                        stack_mv,
                        cast_turn,
                        is_casters_turn,
                        &spells_cast_this_turn,
                        &state,
                        hydration,
                    )
                {
                    if first_mismatch.is_none() {
                        first_mismatch = Some(LiveExecMismatch {
                            test_id: test_id.to_owned(),
                            kind: block_reason.to_owned(),
                            expected: "casting restricted".to_owned(),
                            actual: format!("Cast {clean_card_name}"),
                        });
                    }
                    continue;
                }
                let (_, has_spells_from_top, _, has_perms_from_gy, has_free_once) =
                    static_zone_cast_perms(controller, &state, hydration);
                // Remove one copy from hand (or top of library / graveyard if permitted by static effect).
                let hand_id = zone_key(ZoneKind::Hand, Some(controller));
                let target_norm = strip_cast_mode_suffix(card_name).to_ascii_lowercase();
                let mut from_hand = state.zones.get(&hand_id).and_then(|z| {
                    z.objects().iter().copied().find(|oid| {
                        obj_names
                            .get(oid)
                            .is_some_and(|nm| card_name_matches_filter(nm, &target_norm))
                    })
                });
                if let Some(oid) = from_hand
                    && let Some(h) = state.zones.get_mut(&hand_id)
                {
                    let _ = h.remove(oid);
                } else if has_spells_from_top {
                    let lib_id = zone_key(ZoneKind::Library, Some(controller));
                    let top_match = state
                        .zones
                        .get(&lib_id)
                        .and_then(|z| z.objects().last().copied())
                        .filter(|oid| {
                            obj_names
                                .get(oid)
                                .is_some_and(|nm| card_name_matches_filter(nm, &target_norm))
                        });
                    if let Some(oid) = top_match
                        && let Some(lib) = state.zones.get_mut(&lib_id)
                    {
                        let _ = lib.remove(oid);
                        from_hand = Some(oid);
                    }
                }
                if from_hand.is_none()
                    && has_perms_from_gy
                    && is_casters_turn
                    && !spec.is_instant_or_sorcery()
                    && !spec.is_land()
                {
                    let gy_id = zone_key(ZoneKind::Graveyard, Some(controller));
                    let gy_match = state.zones.get(&gy_id).and_then(|z| {
                        z.objects().iter().copied().find(|oid| {
                            obj_names
                                .get(oid)
                                .is_some_and(|nm| card_name_matches_filter(nm, &target_norm))
                        })
                    });
                    if let Some(oid) = gy_match
                        && let Some(gy) = state.zones.get_mut(&gy_id)
                    {
                        let _ = gy.remove(oid);
                        from_hand = Some(oid);
                    }
                }
                if !spec.is_land() {
                    lifo_stack.push(format!("Cast {clean_card_name}"));
                    let cnt = spells_cast_this_turn
                        .entry((controller, cast_turn))
                        .or_insert(0);
                    *cnt = cnt.saturating_add(1);
                    let has_split_second = spec.keyword_names.contains("splitsecond")
                        || spec
                            .oracle_text
                            .to_ascii_lowercase()
                            .contains("split second");
                    if has_split_second {
                        split_second_on_stack = Some((cast_turn, cast_phase_up));
                    } else if let Some((ss_turn, ref ss_phase)) = split_second_on_stack
                        && (ss_turn != cast_turn || ss_phase != &cast_phase_up)
                    {
                        split_second_on_stack = None;
                    }
                }
                let mut used_free_cast = false;
                let mut spell_was_kicked = cast_mode_lo.contains(" using kicker");
                if !is_flashback_cast
                    && !spec.is_land()
                    && !spec.oracle_text.to_ascii_lowercase().contains("convoke")
                    && !spec.keyword_names.contains("convoke")
                    && !next_spell_convoke.contains(&controller)
                {
                    let mut discount =
                        static_spell_cost_reduction(controller, &spec, &state, hydration);
                    if spec.color_identity.contains(Color::Black)
                        || spec.color_identity.contains(Color::Red)
                    {
                        discount = discount.saturating_add(
                            spell_cost_discount.get(&controller).copied().unwrap_or(0),
                        );
                    }
                    if has_free_once && is_casters_turn {
                        let perm_name_match = choice_queue
                            .get(&controller)
                            .and_then(VecDeque::front)
                            .is_some_and(|s| {
                                let lo_c = s.trim().to_ascii_lowercase();
                                !lo_c.contains("without paying")
                                    && state.permanents.values().any(|p| {
                                        p.controller == controller
                                            && strip_card_tag(p.card_def_id.as_str())
                                                .trim()
                                                .to_ascii_lowercase()
                                                == lo_c
                                    })
                            });
                        if perm_name_match {
                            let _ = choice_queue
                                .get_mut(&controller)
                                .and_then(VecDeque::pop_front);
                        }
                    }
                    let free_choice = choice_queue
                        .get(&controller)
                        .and_then(VecDeque::front)
                        .is_some_and(|s| s.to_ascii_lowercase().contains("without paying"));
                    if has_free_once
                        && is_casters_turn
                        && !free_cast_used_turn.contains(&(controller, cast_turn))
                        && free_choice
                    {
                        let _ = choice_queue
                            .get_mut(&controller)
                            .and_then(VecDeque::pop_front);
                        let _ = free_cast_used_turn.insert((controller, cast_turn));
                        used_free_cast = true;
                    }
                    let eff_cost = if used_free_cast {
                        0
                    } else {
                        spec.mana_value.saturating_sub(discount)
                    };
                    if eff_cost > 0 {
                        pay_spell_mana_pool_first(
                            controller,
                            eff_cost,
                            spec.color_identity,
                            &mut state,
                            &mut mana_pool,
                            hydration,
                        );
                    }
                }
                if !spell_was_kicked && !spec.is_land() {
                    let or_lo_k = spec.oracle_text.to_ascii_lowercase();
                    if let Some(kicker_cost) = parse_kicker_mana_cost(&or_lo_k) {
                        let choice_opt = choice_queue
                            .get(&controller)
                            .and_then(VecDeque::front)
                            .map(|s| s.trim().to_ascii_lowercase());
                        match choice_opt.as_deref() {
                            Some("true" | "yes") => {
                                let pool_m = mana_pool.get(&controller).copied().unwrap_or(0);
                                let land_m: u32 = state
                                    .permanents
                                    .values()
                                    .filter(|p| {
                                        p.controller == controller
                                            && p.tapped_state == TapState::Untapped
                                    })
                                    .map(|p| {
                                        hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                                    })
                                    .sum();
                                if pool_m.saturating_add(land_m) >= kicker_cost.0 {
                                    let _ = choice_queue
                                        .get_mut(&controller)
                                        .and_then(VecDeque::pop_front);
                                    pay_spell_mana_pool_first(
                                        controller,
                                        kicker_cost.0,
                                        kicker_cost.1,
                                        &mut state,
                                        &mut mana_pool,
                                        hydration,
                                    );
                                    spell_was_kicked = true;
                                }
                            }
                            Some("false" | "no") => {
                                let _ = choice_queue
                                    .get_mut(&controller)
                                    .and_then(VecDeque::pop_front);
                            }
                            _ => {}
                        }
                    }
                }
                let from_hand = if is_gy_cast {
                    let gy_id = zone_key(ZoneKind::Graveyard, Some(controller));
                    let clean_lo = clean_card_name.to_ascii_lowercase();
                    let found_gy = state.zones.get(&gy_id).and_then(|z| {
                        z.objects().iter().copied().find(|oid| {
                            obj_names
                                .get(oid)
                                .is_some_and(|nm| card_name_matches_filter(nm, &clean_lo))
                        })
                    });
                    if let Some(oid) = found_gy
                        && let Some(gy) = state.zones.get_mut(&gy_id)
                    {
                        let _ = gy.remove(oid);
                    }
                    if is_escape_cast {
                        let or_lo = spec.oracle_text.to_ascii_lowercase();
                        let ex_n = or_lo
                            .split("exile ")
                            .nth(1)
                            .and_then(|r| r.split_whitespace().next())
                            .and_then(parse_word_count)
                            .unwrap_or(0);
                        for _ in 0..ex_n {
                            if let Some(fodder) =
                                state.zones.get_mut(&gy_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Exile, None).push_top(fodder);
                            }
                        }
                    }
                    found_gy.or(from_hand)
                } else {
                    from_hand
                };
                if !spec.is_land() {
                    fire_cast_triggers(
                        controller,
                        &spec,
                        &players,
                        hydration,
                        &mut TriggerExecCtx {
                            next_oid: &mut next_oid,
                            state: &mut state,
                            obj_names: &mut obj_names,
                            obj_owners: &mut obj_owners,
                            obj_is_token: &mut obj_is_token,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                        },
                    );
                }
                if spec.is_instant_or_sorcery() {
                    let eff_first_target = eff_target_card
                        .as_deref()
                        .map(|nm| nm.split('^').next().unwrap_or(nm).trim());
                    let target_perm = eff_first_target.and_then(|nm| {
                        find_perm_by_name(&state, opp, nm)
                            .or_else(|| find_perm_by_name(&state, controller, nm))
                    });
                    // Multi-zone target check (Stack, Graveyard, Exile, Command, Library) before rejecting.
                    let target_in_other_zone = eff_first_target.is_some_and(|nm| {
                        let norm = strip_card_tag(nm).trim().to_ascii_lowercase();
                        [
                            (ZoneKind::Stack, Some(opp)),
                            (ZoneKind::Stack, Some(controller)),
                            (ZoneKind::Graveyard, Some(opp)),
                            (ZoneKind::Graveyard, Some(controller)),
                            (ZoneKind::Exile, None),
                            (ZoneKind::Command, Some(opp)),
                            (ZoneKind::Command, Some(controller)),
                            (ZoneKind::Library, Some(opp)),
                            (ZoneKind::Library, Some(controller)),
                        ]
                        .into_iter()
                        .any(|(zk, owner)| {
                            let zid = zone_key(zk, owner);
                            state.zones.get(&zid).is_some_and(|z| {
                                z.objects().iter().any(|oid| {
                                    obj_names
                                        .get(oid)
                                        .is_some_and(|n| card_name_matches_filter(n, &norm))
                                })
                            })
                        })
                    });
                    if eff_target_card.is_some() && target_perm.is_none() && !target_in_other_zone {
                        return unsupported_result(
                            file_label,
                            test_id,
                            format!(
                                "missing_target:{}",
                                eff_target_card
                                    .as_deref()
                                    .unwrap_or("")
                                    .to_ascii_lowercase()
                            ),
                            ops_executed,
                        );
                    }
                    let before_spell_fp = crate::synth_ir_bridge::state_fingerprint(
                        &state,
                        &obj_keyword_names,
                        &obj_ext_keywords,
                    );
                    let _queued_amt = choice_amount_queue
                        .get_mut(&controller)
                        .and_then(VecDeque::pop_front);
                    let ir_target = target_perm.map_or_else(
                        || IrTargetRef::Player(u8::try_from(opp.0).unwrap_or(0)),
                        |oid| IrTargetRef::Permanent(oid.0),
                    );
                    let chosen_mode =
                        if spec.oracle_text.to_ascii_lowercase().contains("choose one") {
                            mode_queue
                                .get_mut(&controller)
                                .and_then(VecDeque::pop_front)
                        } else {
                            None
                        };
                    let eff_oracle_text =
                        resolve_modal_oracle(&spec.oracle_text, chosen_mode.as_deref());
                    let eff_lo_div = eff_oracle_text.to_ascii_lowercase();
                    let mut divided_amounts: Vec<(String, u32)> = Vec::new();
                    if eff_lo_div.contains("divided as you choose")
                        || eff_lo_div.contains("distribute ")
                    {
                        if let Some(first_pair) = first_target_amount.take() {
                            divided_amounts.push(first_pair);
                        }
                        if let Some(q) = target_amount_queue.get_mut(&controller) {
                            divided_amounts.extend(q.drain(..));
                        }
                    }
                    let divided_applied = exec_divided_amounts(
                        &eff_lo_div,
                        controller,
                        opp,
                        &divided_amounts,
                        &mut state,
                    );
                    let mut ir_added_counters = divided_applied;
                    let mut ir_drew_cards = false;
                    let (_rep, receipt) =
                        execute_oracle_text_ir(&eff_oracle_text, &mut ir_ctx, ir_target);
                    for ev in &receipt.events {
                        match ev {
                            IrExecutionEvent::Damaged { amount, target } => {
                                if divided_applied {
                                    continue;
                                }
                                match target {
                                    IrTargetRef::Permanent(_) => {
                                        if let Some(oid) = target_perm
                                            && let Some(perm) = state.permanents.get_mut(&oid)
                                        {
                                            perm.marked_damage =
                                                perm.marked_damage.saturating_add(*amount);
                                        }
                                    }
                                    IrTargetRef::Player(_) => {
                                        let dmg = i32::try_from(*amount).unwrap_or(i32::MAX);
                                        if let Some(p) = state.players.get_mut(&opp) {
                                            p.life = p.life.saturating_sub(dmg);
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            IrExecutionEvent::GainedLife { amount } => {
                                let gain = i32::try_from(*amount).unwrap_or(i32::MAX);
                                if let Some(p) = state.players.get_mut(&controller) {
                                    p.life = p.life.saturating_add(gain);
                                }
                            }
                            IrExecutionEvent::LostLife { amount } => {
                                let loss = i32::try_from(*amount).unwrap_or(i32::MAX);
                                if let Some(p) = state.players.get_mut(&controller) {
                                    p.life = p.life.saturating_sub(loss);
                                }
                            }
                            IrExecutionEvent::Destroyed { all: false, .. } => {
                                if let Some(oid) = target_perm {
                                    let dying_info = state.permanents.get(&oid).and_then(|p| {
                                        p.is_creature.then(|| {
                                            let or_s = lookup_card_hydrated(
                                                p.card_def_id.as_str(),
                                                hydration,
                                            )
                                            .map(|sp| sp.oracle_text.clone())
                                            .unwrap_or_default();
                                            (p.controller, p.card_def_id.as_str().to_owned(), or_s)
                                        })
                                    });
                                    let eff_lo = eff_oracle_text.to_ascii_lowercase();
                                    if eff_lo.contains("lose life equal to its toughness")
                                        && let Some(t) = state
                                            .permanents
                                            .get(&oid)
                                            .map(PermanentState::effective_toughness)
                                        && let Some(ps) = state.players.get_mut(&controller)
                                    {
                                        ps.life = ps.life.saturating_sub(t.max(0));
                                    }
                                    let exile_instead =
                                        dying_info.as_ref().is_some_and(|(_, dn, dor)| {
                                            has_dies_exile_replacement(
                                                &state, oid, dn, dor, hydration,
                                            )
                                        });
                                    let dest = if exile_instead {
                                        ZoneKind::Exile
                                    } else {
                                        ZoneKind::Graveyard
                                    };
                                    move_perm_to_zone(&mut state, oid, dest, None);
                                    if !exile_instead && let Some((dc, dn, dor)) = dying_info {
                                        fire_dies_triggers(
                                            oid,
                                            dc,
                                            &dn,
                                            &dor,
                                            &players,
                                            hydration,
                                            &mut TriggerExecCtx {
                                                next_oid: &mut next_oid,
                                                state: &mut state,
                                                obj_names: &mut obj_names,
                                                obj_owners: &mut obj_owners,
                                                obj_is_token: &mut obj_is_token,
                                                obj_keywords: &mut obj_keywords,
                                                obj_keyword_names: &mut obj_keyword_names,
                                                obj_ext_keywords: &mut obj_ext_keywords,
                                            },
                                        );
                                    }
                                }
                            }
                            IrExecutionEvent::Destroyed { all: true, .. } => {
                                if let Some(unknown) = state.permanents.values().find(|p| {
                                    lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_none()
                                }) {
                                    return unsupported_result(
                                        file_label,
                                        test_id,
                                        format!(
                                            "unknown_card_type:{}",
                                            unknown.card_def_id.as_str().to_ascii_lowercase()
                                        ),
                                        ops_executed,
                                    );
                                }
                                let victims: Vec<ObjectId> = state
                                    .permanents
                                    .values()
                                    .filter(|p| p.is_creature)
                                    .map(|p| p.object_id)
                                    .collect();
                                for oid in victims {
                                    move_perm_to_zone(&mut state, oid, ZoneKind::Graveyard, None);
                                }
                                cleanup_detached_auras(&mut state, &mut aura_hosts);
                            }
                            IrExecutionEvent::Exiled { all: false, .. } => {
                                let lo_sp = spec.oracle_text.to_ascii_lowercase();
                                let is_flicker = lo_sp
                                    .contains("then return it to the battlefield")
                                    || lo_sp.contains("then return that card to the battlefield");
                                if !is_flicker && let Some(oid) = target_perm {
                                    move_perm_to_zone(&mut state, oid, ZoneKind::Exile, None);
                                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                                }
                            }
                            IrExecutionEvent::Exiled { all: true, .. } => {
                                if let Some(unknown) = state.permanents.values().find(|p| {
                                    lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_none()
                                }) {
                                    return unsupported_result(
                                        file_label,
                                        test_id,
                                        format!(
                                            "unknown_card_type:{}",
                                            unknown.card_def_id.as_str().to_ascii_lowercase()
                                        ),
                                        ops_executed,
                                    );
                                }
                                let victims: Vec<ObjectId> = state
                                    .permanents
                                    .values()
                                    .filter(|p| p.is_creature)
                                    .map(|p| p.object_id)
                                    .collect();
                                for oid in victims {
                                    move_perm_to_zone(&mut state, oid, ZoneKind::Exile, None);
                                }
                                cleanup_detached_auras(&mut state, &mut aura_hosts);
                            }
                            IrExecutionEvent::Bounced {
                                overload_all: false,
                                ..
                            } => {
                                if let Some(oid) = target_perm {
                                    move_perm_to_zone(&mut state, oid, ZoneKind::Hand, None);
                                }
                            }
                            IrExecutionEvent::AddedCounters { label, count } => {
                                if let Some(oid) = target_perm
                                    && let Some(perm) = state.permanents.get_mut(&oid)
                                    && let Some(ck) = parse_counter_kind(label)
                                {
                                    let entry = perm.counters.entry(ck).or_insert(0);
                                    *entry = entry.saturating_add(*count);
                                    ir_added_counters = true;
                                }
                            }
                            IrExecutionEvent::AddedMana { symbols } => {
                                let gained = u32::try_from(symbols.len()).unwrap_or(0);
                                let entry = mana_pool.entry(controller).or_insert(0);
                                *entry = entry.saturating_add(gained);
                                if let Some(ps) = state.players.get_mut(&controller) {
                                    for sym in symbols {
                                        let unit = parse_mana_unit_token(sym)
                                            .unwrap_or(ManaUnit::Colorless);
                                        ps.mana_pool.add(unit, 1);
                                    }
                                }
                            }
                            IrExecutionEvent::ModifiedPt {
                                power_delta,
                                toughness_delta,
                                ..
                            } => {
                                if let Some(oid) = target_perm
                                    && let Some(perm) = state.permanents.get_mut(&oid)
                                {
                                    perm.power = perm.power.saturating_add(*power_delta);
                                    perm.toughness =
                                        perm.toughness.saturating_add(*toughness_delta);
                                }
                            }
                            IrExecutionEvent::DrewCards { count } => {
                                ir_drew_cards = true;
                                for _ in 0..*count {
                                    let lib_id = zone_key(ZoneKind::Library, Some(controller));
                                    if let Some(drawn) =
                                        state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                                    {
                                        ensure_zone(&mut state, ZoneKind::Hand, Some(controller))
                                            .push_top(drawn);
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                    let norm_or = eff_oracle_text.to_ascii_lowercase();
                    // Synthesized clean-room spell resolution for high-frequency corpus effects.
                    if norm_or.contains("exile target creature")
                        && norm_or.contains("return")
                        && let Some(oid) = target_perm
                        && let Some(perm) = state.permanents.get_mut(&oid)
                    {
                        perm.marked_damage = 0;
                        perm.tapped_state = TapState::Untapped;
                        perm.counters.clear();
                    }
                    let token_specs = parse_token_creations(&norm_or);
                    if !token_specs.is_empty() {
                        spawn_tokens(
                            &token_specs,
                            controller,
                            &mut TokenSpawnCtx {
                                next_oid: &mut next_oid,
                                state: &mut state,
                                obj_names: &mut obj_names,
                                obj_owners: &mut obj_owners,
                                obj_is_token: &mut obj_is_token,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                            },
                        );
                    }
                    if norm_or.contains("discard a card") || norm_or.contains("discards a card") {
                        let hand_id = zone_key(ZoneKind::Hand, Some(opp));
                        if let Some(discarded) = state
                            .zones
                            .get_mut(&hand_id)
                            .and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Graveyard, Some(opp))
                                .push_top(discarded);
                        }
                    }
                    if norm_or.contains("tap target permanent")
                        && let Some(oid) = target_perm
                        && let Some(perm) = state.permanents.get_mut(&oid)
                    {
                        perm.tapped_state = TapState::Tapped;
                    }
                    // Mass graveyard-to-battlefield return (Replenish, Open the Vaults, Retether, etc.)
                    // including CR 303.4f/g Aura host attachment.
                    if norm_or.contains("return all enchantment cards from your graveyard")
                        || norm_or.contains(
                            "return all artifact and enchantment cards from all graveyards",
                        )
                        || norm_or.contains("return all aura cards from your graveyard")
                        || norm_or.contains("return each aura card from your graveyard")
                    {
                        let all_gys = norm_or.contains("from all graveyards");
                        let want_art = norm_or.contains("artifact");
                        let want_aura_only = norm_or.contains("all aura cards")
                            || norm_or.contains("each aura card");
                        let owners: Vec<PlayerId> = if all_gys {
                            players.clone()
                        } else {
                            vec![controller]
                        };
                        for owner_cand in owners {
                            let gy_id = zone_key(ZoneKind::Graveyard, Some(owner_cand));
                            let gy_objs: Vec<ObjectId> = state
                                .zones
                                .get(&gy_id)
                                .map(|z| z.objects().to_vec())
                                .unwrap_or_default();
                            for roid in gy_objs {
                                let Some(rname) = obj_names.get(&roid).cloned() else {
                                    continue;
                                };
                                let Some(rspec) = lookup_card_hydrated(&rname, hydration) else {
                                    continue;
                                };
                                let is_ench = rspec.card_types.contains(&CardType::Enchantment);
                                let is_art = rspec.card_types.contains(&CardType::Artifact);
                                let is_aura = rspec.subtypes.contains("AURA");
                                let eligible = if want_aura_only {
                                    is_aura
                                } else if want_art {
                                    is_art || is_ench
                                } else {
                                    is_ench
                                };
                                if !eligible {
                                    continue;
                                }
                                let host_opt = if is_aura {
                                    // CR 303.4f/g: Aura needs a legal creature host on the battlefield.
                                    let found_host = state
                                        .permanents
                                        .values()
                                        .find(|p| p.controller == owner_cand && p.is_creature)
                                        .or_else(|| {
                                            state.permanents.values().find(|p| p.is_creature)
                                        })
                                        .map(|p| p.object_id);
                                    if found_host.is_none() {
                                        continue;
                                    }
                                    found_host
                                } else {
                                    None
                                };
                                if let Some(gy) = state.zones.get_mut(&gy_id) {
                                    let _ = gy.remove(roid);
                                }
                                ensure_zone(&mut state, ZoneKind::Battlefield, Some(owner_cand))
                                    .push_top(roid);
                                let _ = state.permanents.insert(
                                    roid,
                                    PermanentState {
                                        object_id: roid,
                                        card_def_id: CardDefId::new(&rname),
                                        controller: owner_cand,
                                        owner: owner_cand,
                                        tapped_state: TapState::Untapped,
                                        counters: BTreeMap::new(),
                                        power: rspec.power,
                                        toughness: rspec.toughness,
                                        marked_damage: 0,
                                        is_creature: rspec.is_creature(),
                                    },
                                );
                                if let Some(host_id) = host_opt {
                                    let _ = aura_hosts.insert(roid, host_id);
                                    let aura_or = rspec.oracle_text.to_ascii_lowercase();
                                    apply_attachment_grants(
                                        roid,
                                        host_id,
                                        &aura_or,
                                        &mut AttachmentGrantCtx {
                                            state: &mut state,
                                            applied: &mut equipment_applied,
                                            aura_control_original: &mut aura_control_original,
                                            obj_keywords: &mut obj_keywords,
                                            obj_keyword_names: &mut obj_keyword_names,
                                            obj_ext_keywords: &mut obj_ext_keywords,
                                        },
                                    );
                                }
                            }
                        }
                    }
                    if (norm_or.contains("from a graveyard onto the battlefield")
                        || norm_or.contains("from your graveyard to the battlefield"))
                        && let Some(tname) = eff_target_card.as_deref()
                    {
                        for owner_cand in [controller, opp] {
                            let gy_id = zone_key(ZoneKind::Graveyard, Some(owner_cand));
                            let found_oid = state.zones.get(&gy_id).and_then(|z| {
                                z.objects().iter().copied().find(|oid| {
                                    obj_names.get(oid).is_some_and(|nm| {
                                        strip_card_tag(nm)
                                            .eq_ignore_ascii_case(strip_card_tag(tname))
                                    })
                                })
                            });
                            if let Some(roid) = found_oid
                                && let Some(rspec) = lookup_card_hydrated(tname, hydration)
                            {
                                if let Some(gy) = state.zones.get_mut(&gy_id) {
                                    let _ = gy.remove(roid);
                                }
                                ensure_zone(&mut state, ZoneKind::Battlefield, Some(controller))
                                    .push_top(roid);
                                let _ = state.permanents.insert(
                                    roid,
                                    PermanentState {
                                        object_id: roid,
                                        card_def_id: CardDefId::new(tname),
                                        controller,
                                        owner: owner_cand,
                                        tapped_state: TapState::Untapped,
                                        counters: BTreeMap::new(),
                                        power: rspec.power,
                                        toughness: rspec.toughness,
                                        marked_damage: 0,
                                        is_creature: rspec.is_creature(),
                                    },
                                );
                                break;
                            }
                        }
                    }
                    if norm_or.starts_with("counter target spell") {
                        let stk_id = zone_key(ZoneKind::Stack, Some(opp));
                        if let Some(countered) =
                            state.zones.get_mut(&stk_id).and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Graveyard, Some(opp))
                                .push_top(countered);
                        }
                    }
                    if norm_or.contains("damage to each creature")
                        && let Some(dmg) = parse_ping_damage(&norm_or)
                    {
                        for perm in state.permanents.values_mut().filter(|p| p.is_creature) {
                            perm.marked_damage = perm.marked_damage.saturating_add(dmg);
                        }
                    }
                    if norm_or.contains("target creature gets -")
                        && let Some(oid) = target_perm
                        && let Some(perm) = state.permanents.get_mut(&oid)
                        && let Some(rest) = norm_or.split("gets -").nth(1)
                        && let Some((p_s, t_rest)) = rest.split_once("/-")
                        && let Ok(pd) = p_s.parse::<i32>()
                        && let Some(t_tok) = t_rest.split_whitespace().next()
                        && let Ok(td) = t_tok.parse::<i32>()
                        && !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::ModifiedPt { .. }))
                    {
                        perm.power = perm.power.saturating_sub(pd);
                        perm.toughness = perm.toughness.saturating_sub(td);
                    }
                    // Fallback resolution for high-frequency corpus instant/sorcery effects.
                    if norm_or.contains("sacrifices a creature")
                        && let Some(soid) = state
                            .permanents
                            .values()
                            .find(|p| p.controller == opp && p.is_creature)
                            .map(|p| p.object_id)
                    {
                        move_perm_to_zone(&mut state, soid, ZoneKind::Graveyard, None);
                    }
                    if norm_or.contains("discard your hand") {
                        let hid = zone_key(ZoneKind::Hand, Some(controller));
                        while let Some(d) =
                            state.zones.get_mut(&hid).and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Graveyard, Some(controller))
                                .push_top(d);
                        }
                    }
                    if let Some(loss) = parse_lose_life(&norm_or)
                        && !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::LostLife { .. }))
                    {
                        if norm_or.contains("each opponent loses") {
                            for &p in &players {
                                if p != controller
                                    && let Some(ps) = state.players.get_mut(&p)
                                {
                                    ps.life = ps.life.saturating_sub(loss);
                                }
                            }
                        } else if norm_or.contains("opponent")
                            && let Some(ps) = state.players.get_mut(&opp)
                        {
                            ps.life = ps.life.saturating_sub(loss);
                        }
                    }
                    if let Some(gain) = parse_gain_life(&norm_or)
                        && !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::GainedLife { .. }))
                        && let Some(ps) = state.players.get_mut(&controller)
                    {
                        ps.life = ps.life.saturating_add(gain);
                    }
                    if let Some(mill_n) = parse_mill_count(&norm_or) {
                        let lib_id = zone_key(ZoneKind::Library, Some(opp));
                        for _ in 0..mill_n {
                            if let Some(m) =
                                state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Graveyard, Some(opp)).push_top(m);
                            }
                        }
                    }
                    if let Some(rest) = norm_or.split("you get ").nth(1) {
                        let e_count = rest.split('.').next().unwrap_or("").matches("{e}").count();
                        if e_count > 0 {
                            let entry = player_energy.entry(controller).or_insert(0);
                            *entry = entry.saturating_add(u32::try_from(e_count).unwrap_or(0));
                        }
                    }
                    if norm_or.contains("you get an experience counter") {
                        let entry = player_experience.entry(controller).or_insert(0);
                        *entry = entry.saturating_add(1);
                    }
                    if norm_or.contains("a rad counter") || norm_or.contains("rad counters") {
                        let target_pid =
                            if norm_or.contains("opponent") || norm_or.contains("target player") {
                                opp
                            } else {
                                controller
                            };
                        let entry = player_rad.entry(target_pid).or_insert(0);
                        *entry = entry.saturating_add(1);
                    }
                    if !receipt
                        .events
                        .iter()
                        .any(|e| matches!(e, IrExecutionEvent::Damaged { .. }))
                        && !norm_or.contains("damage to each creature")
                        && let Some(dmg) = parse_ping_damage(&norm_or)
                    {
                        if norm_or.contains("each opponent") {
                            for &p in &players {
                                if p != controller
                                    && let Some(ps) = state.players.get_mut(&p)
                                {
                                    ps.life = ps
                                        .life
                                        .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                                }
                            }
                        } else if let Some(oid) = target_perm
                            && let Some(perm) = state.permanents.get_mut(&oid)
                        {
                            perm.marked_damage = perm.marked_damage.saturating_add(dmg);
                        } else if let Some(ps) = state.players.get_mut(&opp) {
                            ps.life = ps
                                .life
                                .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                        }
                    }
                    // Scry N check (CR 701.18): acknowledge scry count cleanly before draw effects.
                    let _scry_n = parse_scry_count(&norm_or);
                    // Convoke cost payment (CR 702.51): tap untapped creatures to help pay mana value.
                    if norm_or.contains("convoke") {
                        let pool_m = mana_pool.get(&controller).copied().unwrap_or(0);
                        let land_m: u32 = state
                            .permanents
                            .values()
                            .filter(|p| {
                                p.controller == controller && p.tapped_state == TapState::Untapped
                            })
                            .map(|p| hydrated_mana_produced(p.card_def_id.as_str(), hydration))
                            .sum();
                        let shortfall = spec
                            .mana_value
                            .saturating_sub(pool_m.saturating_add(land_m));
                        if shortfall > 0 {
                            let c_ids: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| {
                                    p.controller == controller
                                        && p.is_creature
                                        && p.tapped_state == TapState::Untapped
                                })
                                .take(shortfall as usize)
                                .map(|p| p.object_id)
                                .collect();
                            for cid in c_ids {
                                if let Some(p) = state.permanents.get_mut(&cid) {
                                    p.tapped_state = TapState::Tapped;
                                }
                            }
                        }
                    }
                    // Conspire copy (CR 702.77): tap two untapped creatures to copy the spell.
                    if norm_or.contains("conspire") {
                        let wants_conspire = choice_queue
                            .get(&controller)
                            .and_then(VecDeque::front)
                            .is_some_and(|s| {
                                let l = s.to_ascii_lowercase();
                                l == "true" || l == "yes"
                            });
                        if wants_conspire {
                            let _ = choice_queue
                                .get_mut(&controller)
                                .and_then(VecDeque::pop_front);
                            let mut tapped_for_conspire = Vec::new();
                            if let Some(names_raw) = choice_queue
                                .get(&controller)
                                .and_then(VecDeque::front)
                                .filter(|s| s.contains('^'))
                                .cloned()
                            {
                                let _ = choice_queue
                                    .get_mut(&controller)
                                    .and_then(VecDeque::pop_front);
                                for nm in names_raw.split('^') {
                                    if let Some(cid) =
                                        find_perm_by_name(&state, controller, nm.trim())
                                    {
                                        tapped_for_conspire.push(cid);
                                    }
                                }
                            } else {
                                tapped_for_conspire = state
                                    .permanents
                                    .values()
                                    .filter(|p| {
                                        p.controller == controller
                                            && p.is_creature
                                            && p.tapped_state == TapState::Untapped
                                    })
                                    .take(2)
                                    .map(|p| p.object_id)
                                    .collect();
                            }
                            if tapped_for_conspire.len() >= 2 {
                                for cid in tapped_for_conspire.into_iter().take(2) {
                                    if let Some(p) = state.permanents.get_mut(&cid) {
                                        p.tapped_state = TapState::Tapped;
                                    }
                                }
                                if let Some(dmg) = parse_ping_damage(&norm_or) {
                                    if let Some(oid) = target_perm
                                        && let Some(perm) = state.permanents.get_mut(&oid)
                                    {
                                        perm.marked_damage = perm.marked_damage.saturating_add(dmg);
                                    } else if let Some(ps) = state.players.get_mut(&opp) {
                                        ps.life = ps
                                            .life
                                            .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                                    }
                                }
                            }
                        }
                    }
                    if !receipt.events.iter().any(|e| {
                        matches!(
                            e,
                            IrExecutionEvent::Destroyed { .. }
                                | IrExecutionEvent::Exiled { .. }
                                | IrExecutionEvent::Bounced { .. }
                        )
                    }) {
                        exec_sweepers_clause(&norm_or, hydration, &mut state);
                    }
                    if norm_or.contains("exile target")
                        && !(norm_or.contains("then return it to the battlefield")
                            || norm_or.contains("then return that card to the battlefield"))
                        && !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::Exiled { .. }))
                        && let Some(oid) = target_perm
                    {
                        move_perm_to_zone(&mut state, oid, ZoneKind::Exile, None);
                    }
                    if norm_or.contains("destroy target")
                        && !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::Destroyed { .. }))
                        && let Some(oid) = target_perm
                    {
                        let dname = obj_names.get(&oid).cloned().unwrap_or_default();
                        let dor = lookup_card_hydrated(&dname, hydration)
                            .map(|sp| sp.oracle_text.clone())
                            .unwrap_or_default();
                        let dest =
                            if has_dies_exile_replacement(&state, oid, &dname, &dor, hydration) {
                                ZoneKind::Exile
                            } else {
                                ZoneKind::Graveyard
                            };
                        move_perm_to_zone(&mut state, oid, dest, None);
                    }
                    if (norm_or.contains("to its owner's hand")
                        || (norm_or.contains("return target") && norm_or.contains("to your hand")))
                        && !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::Bounced { .. }))
                        && let Some(oid) = target_perm
                    {
                        move_perm_to_zone(&mut state, oid, ZoneKind::Hand, None);
                    }
                    // CR 122.1a: "put N +1/+1 (or -1/-1) counter(s) on ...".
                    if !ir_added_counters {
                        let _ =
                            exec_put_counters(&norm_or, controller, target_perm, None, &mut state);
                    }
                    if norm_or.contains("proliferate") {
                        exec_proliferate(&mut ProliferateCtx {
                            state: &mut state,
                            obj_named_counters: &mut obj_named_counters,
                            player_energy: &mut player_energy,
                            player_rad: &mut player_rad,
                            player_experience: &mut player_experience,
                        });
                    }
                    exec_double_counters(
                        &norm_or,
                        controller,
                        target_perm,
                        &mut state,
                        &mut obj_named_counters,
                    );
                    if norm_or.contains("tap target creature")
                        && let Some(oid) = target_perm
                        && let Some(perm) = state.permanents.get_mut(&oid)
                    {
                        perm.tapped_state = TapState::Tapped;
                    }
                    if norm_or.contains("untap target")
                        && let Some(oid) = target_perm
                        && let Some(perm) = state.permanents.get_mut(&oid)
                    {
                        perm.tapped_state = TapState::Untapped;
                    }
                    if norm_or.contains("become the monarch") {
                        monarch = Some(controller);
                    }
                    apply_team_pump_and_keywords(
                        &norm_or,
                        controller,
                        None,
                        &mut PumpGrantCtx {
                            state: &mut state,
                            eot_pt_deltas: &mut eot_pt_deltas,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                        },
                    );
                    exec_gain_control(&norm_or, controller, target_perm, &mut state);
                    exec_fight(
                        &norm_or,
                        controller,
                        opp,
                        target_perm,
                        eff_target_card.as_deref(),
                        &mut state,
                    );
                    if norm_or.contains("each player draws") {
                        let n = parse_draw_count(&norm_or).unwrap_or(1);
                        for &p in &players {
                            if ir_drew_cards && p == controller {
                                continue;
                            }
                            let lib_id = zone_key(ZoneKind::Library, Some(p));
                            for _ in 0..n {
                                if let Some(drawn) =
                                    state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                                {
                                    ensure_zone(&mut state, ZoneKind::Hand, Some(p))
                                        .push_top(drawn);
                                }
                            }
                        }
                        ir_drew_cards = true;
                    } else if !ir_drew_cards && let Some(draw_n) = parse_draw_count(&norm_or) {
                        ir_drew_cards = true;
                        let lib_id = zone_key(ZoneKind::Library, Some(controller));
                        for _ in 0..draw_n {
                            if let Some(drawn) =
                                state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Hand, Some(controller))
                                    .push_top(drawn);
                            }
                        }
                    }
                    if norm_or.contains("search your library for a") {
                        exec_basic_land_search(
                            &norm_or,
                            controller,
                            &mut LandSearchCtx {
                                state: &mut state,
                                obj_names: &obj_names,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                                hydration,
                            },
                        );
                    }
                    exec_edict_and_gy_return(
                        &norm_or,
                        controller,
                        opp,
                        &players,
                        eff_target_card.as_deref(),
                        &mut EdictAndGyCtx {
                            state: &mut state,
                            obj_names: &obj_names,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                            hydration,
                        },
                    );
                    if !ir_drew_cards
                        && !ir_added_counters
                        && crate::synth_ir_bridge::state_fingerprint(
                            &state,
                            &obj_keyword_names,
                            &obj_ext_keywords,
                        ) == before_spell_fp
                    {
                        let params = crate::synth_ir_bridge::SynthTargetParams {
                            controller,
                            opp,
                            players: &players,
                            source_oid: None,
                            target_player: eff_target_player,
                            target_perm,
                            target_card: eff_target_card.as_deref(),
                        };
                        let mut sctx = crate::synth_ir_bridge::SynthExecCtx {
                            next_oid: &mut next_oid,
                            state: &mut state,
                            obj_names: &mut obj_names,
                            obj_owners: &mut obj_owners,
                            obj_is_token: &mut obj_is_token,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                            eot_pt_deltas: Some(&mut eot_pt_deltas),
                        };
                        let modal_applied = crate::synth_ir_bridge::execute_modal_ir_fallback(
                            &clean_card_name,
                            &spec.oracle_text,
                            chosen_mode.as_deref(),
                            &params,
                            &mut sctx,
                        );
                        if modal_applied == 0 {
                            let _ = crate::synth_ir_bridge::execute_spell_ir_fallback(
                                &clean_card_name,
                                "",
                                "",
                                &eff_oracle_text,
                                &params,
                                &mut sctx,
                            );
                        }
                    }
                    let actions = state.check_state_based_actions();
                    state.apply_sba(&actions);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    let gy_oid = from_hand.unwrap_or_else(|| {
                        let id = ObjectId(next_oid);
                        next_oid = next_oid.saturating_add(1);
                        let _ = obj_names.insert(id, clean_card_name.clone());
                        let _ = obj_owners.insert(id, controller);
                        id
                    });
                    if is_flashback_cast {
                        ensure_zone(&mut state, ZoneKind::Exile, None).push_top(gy_oid);
                    } else {
                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(controller))
                            .push_top(gy_oid);
                    }
                } else {
                    // Permanent spell resolves onto battlefield.
                    let oid = from_hand.unwrap_or_else(|| {
                        let id = ObjectId(next_oid);
                        next_oid = next_oid.saturating_add(1);
                        let _ = obj_names.insert(id, clean_card_name.clone());
                        let _ = obj_owners.insert(id, controller);
                        let _ = obj_keywords.insert(id, spec.keywords.iter().copied().collect());
                        let _ = obj_keyword_names.insert(id, spec.keyword_names.clone());
                        let _ = obj_ext_keywords.insert(id, spec.ext_keywords);
                        id
                    });
                    ensure_zone(&mut state, ZoneKind::Battlefield, Some(controller)).push_top(oid);
                    let enters_tap = eval_etb_tapped(
                        &spec,
                        controller,
                        &mut state,
                        &mut choice_queue,
                        hydration,
                    );
                    let mut counters = BTreeMap::new();
                    if spec.card_types.contains(&CardType::Planeswalker) {
                        let loy = spec
                            .starting_loyalty
                            .max(parse_starting_loyalty(&spec.oracle_text));
                        if loy > 0 {
                            let _ = counters.insert(CounterKind::Loyalty, loy);
                        }
                    }
                    let _ = state.permanents.insert(
                        oid,
                        PermanentState {
                            object_id: oid,
                            card_def_id: CardDefId::new(&clean_card_name),
                            controller,
                            owner: controller,
                            tapped_state: if enters_tap {
                                TapState::Tapped
                            } else {
                                TapState::Untapped
                            },
                            counters,
                            power: spec.power,
                            toughness: spec.toughness,
                            marked_damage: 0,
                            is_creature: spec.is_creature(),
                        },
                    );
                    // Attach Aura permanents to their chosen host for CR 704.5m SBA & CR 303.4 grants.
                    if spec.subtypes.contains("AURA")
                        && let Some(tname) = eff_target_card.as_deref()
                        && let Some(host_id) = find_perm_by_name(&state, opp, tname)
                            .or_else(|| find_perm_by_name(&state, controller, tname))
                    {
                        let _ = aura_hosts.insert(oid, host_id);
                        let aura_or = spec.oracle_text.to_ascii_lowercase();
                        apply_attachment_grants(
                            oid,
                            host_id,
                            &aura_or,
                            &mut AttachmentGrantCtx {
                                state: &mut state,
                                applied: &mut equipment_applied,
                                aura_control_original: &mut aura_control_original,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                            },
                        );
                    }
                    if spec.is_creature() {
                        fire_creature_etb_watcher_triggers(
                            oid,
                            controller,
                            &players,
                            hydration,
                            &mut TriggerExecCtx {
                                next_oid: &mut next_oid,
                                state: &mut state,
                                obj_names: &mut obj_names,
                                obj_owners: &mut obj_owners,
                                obj_is_token: &mut obj_is_token,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                            },
                        );
                    }
                    // Deterministic ETB resolution for hydrated staples.
                    let norm_or = spec.oracle_text.to_ascii_lowercase();
                    // Clone / Copy ETB (`enters as a copy of ...`, CR 707.2 / 707.9).
                    if norm_or.contains("as a copy of") {
                        let mut declined_copy = false;
                        let copy_query = eff_target_card.clone().or_else(|| {
                            let q = choice_queue.get_mut(&controller)?;
                            while let Some(front) = q.front() {
                                let lo = front.trim().to_ascii_lowercase();
                                if lo == "true" || lo == "yes" {
                                    let _ = q.pop_front();
                                } else if lo == "false" || lo == "no" {
                                    let _ = q.pop_front();
                                    declined_copy = true;
                                    return None;
                                } else {
                                    break;
                                }
                            }
                            q.front().cloned()
                        });
                        // CR 707.2 AI fallback: when no target/choice is scripted on
                        // a `CardTestPlayerBaseAI` test, copy the highest-power other
                        // creature on the battlefield (preferring own on ties).
                        let copy_query = copy_query.or_else(|| {
                            if !declined_copy && is_ai_base {
                                state
                                    .permanents
                                    .values()
                                    .filter(|p| p.object_id != oid && p.is_creature)
                                    .max_by_key(|p| {
                                        (
                                            p.effective_power(),
                                            u8::from(p.controller == controller),
                                            std::cmp::Reverse(p.object_id.0),
                                        )
                                    })
                                    .map(|p| p.card_def_id.as_str().to_owned())
                            } else {
                                None
                            }
                        });
                        if !declined_copy && let Some(raw_copy) = copy_query {
                            let clean = raw_copy
                                .split('^')
                                .next()
                                .unwrap_or(&raw_copy)
                                .trim()
                                .to_ascii_lowercase();
                            if let Some(src_oid) =
                                find_perm_by_alias_or_name(&state, Some(controller), &clean)
                                    .or_else(|| {
                                        find_perm_by_alias_or_name(&state, Some(opp), &clean)
                                    })
                                && src_oid != oid
                                && let Some((sp_name, sp_p, sp_t, sp_c)) =
                                    state.permanents.get(&src_oid).map(|p| {
                                        (
                                            p.card_def_id.as_str().to_owned(),
                                            p.power,
                                            p.toughness,
                                            p.is_creature,
                                        )
                                    })
                            {
                                if eff_target_card.is_none()
                                    && let Some(q) = choice_queue.get_mut(&controller)
                                {
                                    let _ = q.pop_front();
                                }
                                if let Some(cp) = state.permanents.get_mut(&oid) {
                                    cp.card_def_id = CardDefId::new(&sp_name);
                                    cp.power = sp_p;
                                    cp.toughness = sp_t;
                                    cp.is_creature = sp_c;
                                }
                                let _ = obj_names.insert(oid, sp_name);
                                if let Some(kws) = obj_keywords.get(&src_oid).cloned() {
                                    let _ = obj_keywords.insert(oid, kws);
                                }
                                if let Some(kwn) = obj_keyword_names.get(&src_oid).cloned() {
                                    let _ = obj_keyword_names.insert(oid, kwn);
                                }
                                if let Some(ext) = obj_ext_keywords.get(&src_oid).copied() {
                                    let _ = obj_ext_keywords.insert(oid, ext);
                                }
                            }
                        }
                    }
                    if norm_or.contains("become the monarch") {
                        monarch = Some(controller);
                    }
                    apply_team_pump_and_keywords(
                        &norm_or,
                        controller,
                        Some(oid),
                        &mut PumpGrantCtx {
                            state: &mut state,
                            eot_pt_deltas: &mut eot_pt_deltas,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                        },
                    );
                    if norm_or.contains("gains flashback") {
                        let gy_id = zone_key(ZoneKind::Graveyard, Some(controller));
                        let granted_oid = eff_target_card
                            .as_deref()
                            .and_then(|tname| {
                                let tlo = tname
                                    .split('^')
                                    .next()
                                    .unwrap_or(tname)
                                    .trim()
                                    .to_ascii_lowercase();
                                state.zones.get(&gy_id).and_then(|z| {
                                    z.objects().iter().copied().find(|gid| {
                                        obj_names
                                            .get(gid)
                                            .is_some_and(|on| card_name_matches_filter(on, &tlo))
                                    })
                                })
                            })
                            .or_else(|| {
                                state.zones.get(&gy_id).and_then(|z| {
                                    z.objects().iter().copied().find(|gid| {
                                        obj_names.get(gid).is_some_and(|on| {
                                            lookup_card_hydrated(on, hydration)
                                                .is_some_and(|sp| sp.is_instant_or_sorcery())
                                        })
                                    })
                                })
                            });
                        if let Some(gid) = granted_oid {
                            let _ = flashback_granted.insert(gid);
                        }
                    }
                    // CR 122.6 / CR 702.33d: Permanent enters with N counters (`Enters with 2 +1/+1 counters.`).
                    apply_enters_with_counters(
                        oid,
                        &norm_or,
                        spell_was_kicked,
                        &mut state,
                        &mut obj_named_counters,
                        &mut obj_keywords,
                        &mut obj_keyword_names,
                    );
                    if norm_or.contains("enters,") || norm_or.contains("enters the battlefield") {
                        let before_etb_fp = crate::synth_ir_bridge::state_fingerprint(
                            &state,
                            &obj_keyword_names,
                            &obj_ext_keywords,
                        );
                        let etb_txt = etb_clause_text(&norm_or);
                        let etb_scope = if etb_txt.is_empty() {
                            norm_or.as_str()
                        } else {
                            etb_txt.as_str()
                        };
                        let mut etb_drew_cards = false;
                        if let Some(draw_n) = parse_draw_count(etb_scope) {
                            etb_drew_cards = true;
                            let lib_id = zone_key(ZoneKind::Library, Some(controller));
                            for _ in 0..draw_n {
                                if let Some(drawn) =
                                    state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                                {
                                    ensure_zone(&mut state, ZoneKind::Hand, Some(controller))
                                        .push_top(drawn);
                                }
                            }
                        }
                        if etb_scope.contains("each opponent discards") {
                            for &p in &players {
                                if p != controller {
                                    let hid = zone_key(ZoneKind::Hand, Some(p));
                                    if let Some(d) =
                                        state.zones.get_mut(&hid).and_then(ZoneContents::pop_top)
                                    {
                                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(p))
                                            .push_top(d);
                                    }
                                }
                            }
                        } else if etb_scope.contains("target opponent discards")
                            || etb_scope.contains("target player discards")
                        {
                            let hid = zone_key(ZoneKind::Hand, Some(opp));
                            if let Some(d) =
                                state.zones.get_mut(&hid).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Graveyard, Some(opp)).push_top(d);
                            }
                        } else if etb_scope.contains("you discard a card") {
                            let hid = zone_key(ZoneKind::Hand, Some(controller));
                            if let Some(d) =
                                state.zones.get_mut(&hid).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Graveyard, Some(controller))
                                    .push_top(d);
                            }
                        }
                        if let Some(gain) = parse_gain_life(etb_scope)
                            && let Some(ps) = state.players.get_mut(&controller)
                        {
                            ps.life = ps.life.saturating_add(gain);
                        }
                        if etb_scope.contains("search your library for a") {
                            exec_basic_land_search(
                                etb_scope,
                                controller,
                                &mut LandSearchCtx {
                                    state: &mut state,
                                    obj_names: &obj_names,
                                    obj_keywords: &mut obj_keywords,
                                    obj_keyword_names: &mut obj_keyword_names,
                                    obj_ext_keywords: &mut obj_ext_keywords,
                                    hydration,
                                },
                            );
                        }
                        exec_edict_and_gy_return(
                            etb_scope,
                            controller,
                            opp,
                            &players,
                            eff_target_card.as_deref(),
                            &mut EdictAndGyCtx {
                                state: &mut state,
                                obj_names: &obj_names,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                                hydration,
                            },
                        );
                        if let Some(loss) = parse_lose_life(&norm_or) {
                            if norm_or.contains("each opponent loses") {
                                for &p in &players {
                                    if p != controller
                                        && let Some(ps) = state.players.get_mut(&p)
                                    {
                                        ps.life = ps.life.saturating_sub(loss);
                                    }
                                }
                            } else if (norm_or.contains("target opponent loses")
                                || norm_or.contains("target player loses"))
                                && let Some(ps) = state.players.get_mut(&opp)
                            {
                                ps.life = ps.life.saturating_sub(loss);
                            }
                        }
                        if norm_or.contains("creatures you control gain trample and get +x/+x") {
                            let team: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| p.controller == controller && p.is_creature)
                                .map(|p| p.object_id)
                                .collect();
                            let boost = i32::try_from(team.len()).unwrap_or(i32::MAX);
                            for cid in team {
                                if let Some(cp) = state.permanents.get_mut(&cid) {
                                    cp.power = cp.power.saturating_add(boost);
                                    cp.toughness = cp.toughness.saturating_add(boost);
                                }
                                let _ = obj_keywords
                                    .entry(cid)
                                    .or_default()
                                    .insert(KeywordAbility::Trample);
                                let _ = obj_keyword_names
                                    .entry(cid)
                                    .or_default()
                                    .insert("trample".to_owned());
                            }
                        }
                        if norm_or.contains("pay {e}{e}")
                            && norm_or.contains("return it to its owner's hand")
                        {
                            let cur_e = player_energy.get(&controller).copied().unwrap_or(0);
                            if cur_e >= 2 {
                                let _ = player_energy.insert(controller, cur_e - 2);
                            } else {
                                move_perm_to_zone(&mut state, oid, ZoneKind::Hand, None);
                                let entry = player_energy.entry(controller).or_insert(0);
                                *entry = entry.saturating_add(1);
                            }
                        } else if let Some(rest) = norm_or.split("you get ").nth(1) {
                            let e_count =
                                rest.split('.').next().unwrap_or("").matches("{e}").count();
                            if e_count > 0 {
                                let entry = player_energy.entry(controller).or_insert(0);
                                *entry = entry.saturating_add(u32::try_from(e_count).unwrap_or(0));
                            }
                        }
                        if norm_or.contains("you get an experience counter") {
                            let entry = player_experience.entry(controller).or_insert(0);
                            *entry = entry.saturating_add(1);
                        }
                        if norm_or.contains("a rad counter") || norm_or.contains("rad counters") {
                            let target_pid = if norm_or.contains("opponent")
                                || norm_or.contains("target player")
                            {
                                opp
                            } else {
                                controller
                            };
                            let entry = player_rad.entry(target_pid).or_insert(0);
                            *entry = entry.saturating_add(1);
                        }
                        let etb_target = eff_target_card.as_deref().and_then(|raw| {
                            let clean = raw
                                .split('^')
                                .next()
                                .unwrap_or(raw)
                                .trim()
                                .to_ascii_lowercase();
                            find_perm_by_alias_or_name(&state, Some(opp), &clean).or_else(|| {
                                find_perm_by_alias_or_name(&state, Some(controller), &clean)
                            })
                        });
                        let _ = exec_put_counters(
                            etb_scope,
                            controller,
                            etb_target,
                            Some(oid),
                            &mut state,
                        );
                        if etb_scope.contains("proliferate") {
                            exec_proliferate(&mut ProliferateCtx {
                                state: &mut state,
                                obj_named_counters: &mut obj_named_counters,
                                player_energy: &mut player_energy,
                                player_rad: &mut player_rad,
                                player_experience: &mut player_experience,
                            });
                        }
                        exec_double_counters(
                            etb_scope,
                            controller,
                            etb_target,
                            &mut state,
                            &mut obj_named_counters,
                        );
                        let token_specs = parse_token_creations(etb_scope);
                        if !token_specs.is_empty() {
                            spawn_tokens(
                                &token_specs,
                                controller,
                                &mut TokenSpawnCtx {
                                    next_oid: &mut next_oid,
                                    state: &mut state,
                                    obj_names: &mut obj_names,
                                    obj_owners: &mut obj_owners,
                                    obj_is_token: &mut obj_is_token,
                                    obj_keywords: &mut obj_keywords,
                                    obj_keyword_names: &mut obj_keyword_names,
                                    obj_ext_keywords: &mut obj_ext_keywords,
                                },
                            );
                        }
                        exec_sweepers_clause(etb_scope, hydration, &mut state);
                        if etb_scope.contains("destroy target")
                            && let Some(toid) = etb_target
                        {
                            let dname = obj_names.get(&toid).cloned().unwrap_or_default();
                            let dor = lookup_card_hydrated(&dname, hydration)
                                .map(|sp| sp.oracle_text.clone())
                                .unwrap_or_default();
                            let dest = if has_dies_exile_replacement(
                                &state, toid, &dname, &dor, hydration,
                            ) {
                                ZoneKind::Exile
                            } else {
                                ZoneKind::Graveyard
                            };
                            move_perm_to_zone(&mut state, toid, dest, None);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                        } else if etb_scope.contains("exile target")
                            && let Some(toid) = etb_target
                        {
                            move_perm_to_zone(&mut state, toid, ZoneKind::Exile, None);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                        } else if etb_scope.contains("to its owner's hand")
                            && let Some(toid) = etb_target
                        {
                            move_perm_to_zone(&mut state, toid, ZoneKind::Hand, None);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            revert_orphaned_attachment_bonuses(&mut state, &mut equipment_applied);
                            revert_orphaned_aura_control(&mut state, &mut aura_control_original);
                        }
                        exec_gain_control(etb_scope, controller, etb_target, &mut state);
                        if let Some(dmg) = parse_ping_damage(etb_scope) {
                            if etb_scope.contains("each opponent") {
                                for &p in &players {
                                    if p != controller
                                        && let Some(ps) = state.players.get_mut(&p)
                                    {
                                        ps.life = ps
                                            .life
                                            .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                                    }
                                }
                            } else if let Some(toid) = etb_target
                                && let Some(tperm) = state.permanents.get_mut(&toid)
                            {
                                tperm.marked_damage = tperm.marked_damage.saturating_add(dmg);
                            } else if let Some(tp) = eff_target_player
                                && let Some(ps) = state.players.get_mut(&tp)
                            {
                                ps.life = ps
                                    .life
                                    .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                            }
                            let actions = state.check_state_based_actions();
                            state.apply_sba(&actions);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                        }
                        if !etb_drew_cards
                            && crate::synth_ir_bridge::state_fingerprint(
                                &state,
                                &obj_keyword_names,
                                &obj_ext_keywords,
                            ) == before_etb_fp
                        {
                            let params = crate::synth_ir_bridge::SynthTargetParams {
                                controller,
                                opp,
                                players: &players,
                                source_oid: Some(oid),
                                target_player: eff_target_player,
                                target_perm: etb_target,
                                target_card: eff_target_card.as_deref(),
                            };
                            let mut sctx = crate::synth_ir_bridge::SynthExecCtx {
                                next_oid: &mut next_oid,
                                state: &mut state,
                                obj_names: &mut obj_names,
                                obj_owners: &mut obj_owners,
                                obj_is_token: &mut obj_is_token,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                                eot_pt_deltas: Some(&mut eot_pt_deltas),
                            };
                            let _ = crate::synth_ir_bridge::execute_trigger_ir_fallback(
                                etb_scope, &params, &mut sctx,
                            );
                            let actions = state.check_state_based_actions();
                            state.apply_sba(&actions);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                        }
                    }
                    // Static keyword grant lines (e.g. "Creatures you control have flying").
                    {
                        let mut sctx = crate::synth_ir_bridge::SynthExecCtx {
                            next_oid: &mut next_oid,
                            state: &mut state,
                            obj_names: &mut obj_names,
                            obj_owners: &mut obj_owners,
                            obj_is_token: &mut obj_is_token,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                            eot_pt_deltas: Some(&mut eot_pt_deltas),
                        };
                        let _ = crate::synth_ir_bridge::apply_static_keyword_grants_ir(
                            oid,
                            controller,
                            &spec.oracle_text,
                            &mut sctx,
                        );
                        if !norm_or.contains("creatures you control get ")
                            && !norm_or.contains("other creatures you control get ")
                        {
                            let _ = crate::synth_ir_bridge::apply_static_effects_ir(
                                oid,
                                controller,
                                "",
                                &spec.oracle_text,
                                &mut sctx,
                            );
                        }
                    }
                    // CR 714.2: Saga chapter I (or current lore count) on ETB.
                    if spec.subtypes.contains("SAGA") {
                        let lore = state
                            .permanents
                            .get(&oid)
                            .and_then(|p| p.counters.get(&CounterKind::Lore).copied())
                            .unwrap_or(1)
                            .min(u32::from(u8::MAX)) as u8;
                        let params = crate::synth_ir_bridge::SynthTargetParams {
                            controller,
                            opp,
                            players: &players,
                            source_oid: Some(oid),
                            target_player: eff_target_player,
                            target_perm: None,
                            target_card: eff_target_card.as_deref(),
                        };
                        let mut sctx = crate::synth_ir_bridge::SynthExecCtx {
                            next_oid: &mut next_oid,
                            state: &mut state,
                            obj_names: &mut obj_names,
                            obj_owners: &mut obj_owners,
                            obj_is_token: &mut obj_is_token,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                            eot_pt_deltas: Some(&mut eot_pt_deltas),
                        };
                        let _ = crate::synth_ir_bridge::execute_saga_chapter_ir(
                            &clean_card_name,
                            &spec.oracle_text,
                            lore,
                            &params,
                            &mut sctx,
                        );
                        let actions = state.check_state_based_actions();
                        state.apply_sba(&actions);
                        cleanup_detached_auras(&mut state, &mut aura_hosts);
                    }
                    // Soulbond pairing on creature ETB (CR 702.95).
                    if spec.is_creature() {
                        let wants_pair = choice_queue
                            .get(&controller)
                            .and_then(VecDeque::front)
                            .is_some_and(|s| {
                                let l = s.to_ascii_lowercase();
                                l == "true" || l == "yes"
                            });
                        let self_sb = norm_or.contains("soulbond");
                        let partner_opt = if wants_pair {
                            let named = choice_queue
                                .get(&controller)
                                .and_then(|q| q.get(1))
                                .cloned();
                            named
                                .as_deref()
                                .and_then(|nm| find_perm_by_name(&state, controller, nm))
                                .filter(|&id| id != oid)
                                .or_else(|| {
                                    state
                                        .permanents
                                        .values()
                                        .find(|p| {
                                            p.controller == controller
                                                && p.is_creature
                                                && p.object_id != oid
                                                && (self_sb
                                                    || lookup_card_hydrated(
                                                        p.card_def_id.as_str(),
                                                        hydration,
                                                    )
                                                    .is_some_and(|s| {
                                                        s.oracle_text
                                                            .to_ascii_lowercase()
                                                            .contains("soulbond")
                                                    }))
                                        })
                                        .map(|p| p.object_id)
                                })
                        } else {
                            None
                        };
                        if let Some(partner_id) = partner_opt {
                            let partner_or = state
                                .permanents
                                .get(&partner_id)
                                .and_then(|p| {
                                    lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                })
                                .map(|s| s.oracle_text.to_ascii_lowercase())
                                .unwrap_or_default();
                            if self_sb || partner_or.contains("soulbond") {
                                let _ = choice_queue
                                    .get_mut(&controller)
                                    .and_then(VecDeque::pop_front);
                                if let Some(next_nm) = choice_queue
                                    .get(&controller)
                                    .and_then(VecDeque::front)
                                    .cloned()
                                    && find_perm_by_name(&state, controller, &next_nm)
                                        == Some(partner_id)
                                {
                                    let _ = choice_queue
                                        .get_mut(&controller)
                                        .and_then(VecDeque::pop_front);
                                }
                                apply_soulbond_bonus(
                                    oid,
                                    partner_id,
                                    &norm_or,
                                    &partner_or,
                                    &mut state,
                                    &mut obj_keywords,
                                    &mut obj_keyword_names,
                                );
                            }
                        }
                    }
                }
            }
            LiveExecIrOp::SkipInitShuffling => {
                ops_executed += 1;
                skip_init_shuffling = true;
                let _ = skip_init_shuffling;
            }
            LiveExecIrOp::RemoveAllCardsFromLibrary { player } => {
                ops_executed += 1;
                let lib_id = zone_key(ZoneKind::Library, Some(player.to_player_id()));
                if let Some(lib) = state.zones.get_mut(&lib_id) {
                    while lib.pop_top().is_some() {}
                }
            }
            LiveExecIrOp::RemoveAllCardsFromHand { player } => {
                ops_executed += 1;
                let hand_id = zone_key(ZoneKind::Hand, Some(player.to_player_id()));
                if let Some(hand) = state.zones.get_mut(&hand_id) {
                    while hand.pop_top().is_some() {}
                }
            }
            LiveExecIrOp::SetChoice { player, choice } => {
                ops_executed += 1;
                choice_queue
                    .entry(player.to_player_id())
                    .or_default()
                    .push_back(choice.clone());
            }
            LiveExecIrOp::AddTarget { player, target } => {
                ops_executed += 1;
                target_queue
                    .entry(player.to_player_id())
                    .or_default()
                    .push_back(target.clone());
            }
            LiveExecIrOp::AddTargetAmount {
                player,
                target,
                amount,
            } => {
                ops_executed += 1;
                target_amount_queue
                    .entry(player.to_player_id())
                    .or_default()
                    .push_back((target.clone(), *amount));
            }
            LiveExecIrOp::SetChoiceAmount { player, amounts } => {
                ops_executed += 1;
                let q = choice_amount_queue
                    .entry(player.to_player_id())
                    .or_default();
                for &amt in amounts {
                    q.push_back(amt);
                }
            }
            LiveExecIrOp::SetModeChoice { player, mode } => {
                ops_executed += 1;
                mode_queue
                    .entry(player.to_player_id())
                    .or_default()
                    .push_back(mode.clone());
            }
            LiveExecIrOp::PlayLand {
                turn,
                player,
                card_name,
            } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                if !lands_played_turn.insert((pid, *turn)) {
                    if first_mismatch.is_none() {
                        first_mismatch = Some(LiveExecMismatch {
                            test_id: test_id.to_owned(),
                            kind: "playLand".to_owned(),
                            expected: "one land per turn".to_owned(),
                            actual: "second land attempted".to_owned(),
                        });
                    }
                    continue;
                }
                let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                let norm = card_name.to_ascii_lowercase();
                let from_hand = state.zones.get(&hand_id).and_then(|z| {
                    z.objects().iter().copied().find(|oid| {
                        obj_names
                            .get(oid)
                            .is_some_and(|nm| card_name_matches_filter(nm, &norm))
                    })
                });
                let land_spec = lookup_card_hydrated(card_name, hydration);
                let oid = if let Some(existing) = from_hand {
                    if let Some(h) = state.zones.get_mut(&hand_id) {
                        let _ = h.remove(existing);
                    }
                    existing
                } else if is_basic_or_mana_land(card_name)
                    || land_spec.as_deref().is_some_and(ResolvedCardSpec::is_land)
                {
                    let id = ObjectId(next_oid);
                    next_oid = next_oid.saturating_add(1);
                    let _ = obj_names.insert(id, card_name.clone());
                    let _ = obj_owners.insert(id, pid);
                    id
                } else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "unmodeled_land:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                if let Some(s) = land_spec.as_deref() {
                    let _ = obj_keywords.insert(oid, s.keywords.iter().copied().collect());
                    let _ = obj_keyword_names.insert(oid, s.keyword_names.clone());
                    let _ = obj_ext_keywords.insert(oid, s.ext_keywords);
                }
                let land_enters_tapped = land_spec.as_deref().is_some_and(|s| {
                    eval_etb_tapped(s, pid, &mut state, &mut choice_queue, hydration)
                });
                ensure_zone(&mut state, ZoneKind::Battlefield, Some(pid)).push_top(oid);
                let _ = state.permanents.insert(
                    oid,
                    PermanentState {
                        object_id: oid,
                        card_def_id: CardDefId::new(card_name),
                        controller: pid,
                        owner: pid,
                        tapped_state: if land_enters_tapped {
                            TapState::Tapped
                        } else {
                            TapState::Untapped
                        },
                        counters: BTreeMap::new(),
                        power: 0,
                        toughness: 0,
                        marked_damage: 0,
                        is_creature: false,
                    },
                );
                if let Some(s) = land_spec.as_deref() {
                    let norm_land = s.oracle_text.to_ascii_lowercase();
                    apply_enters_with_counters(
                        oid,
                        &norm_land,
                        false,
                        &mut state,
                        &mut obj_named_counters,
                        &mut obj_keywords,
                        &mut obj_keyword_names,
                    );
                }
            }
            LiveExecIrOp::ActivateManaAbility {
                player,
                ability_text,
                ..
            } => {
                let pid = player.to_player_id();
                let raw_norm = ability_text.to_ascii_lowercase().replace("&mdash;", "-");
                let (norm, mana_alias) = strip_leading_alias_prefix(&raw_norm);
                let prefix_name = norm.split(':').next().unwrap_or("").trim();
                let is_exhaust = norm.contains("exhaust");
                let is_exert = norm.contains("exert");
                let is_sacrifice_mana = norm.contains("sacrifice");
                let is_discard_hand_mana = norm.contains("discard your hand");
                let is_devotion_mana = norm.starts_with("{2}, {t}: choose a color")
                    || norm.contains("add an amount of mana");
                let pay_life_mana = norm
                    .split("pay ")
                    .nth(1)
                    .and_then(|rest| rest.split_whitespace().next())
                    .and_then(|n| n.parse::<i32>().ok())
                    .filter(|_| norm.contains(" life"));
                let generic_tap_cost: usize =
                    if norm.starts_with("{2}, {t}") || norm.starts_with("{2}:") {
                        2
                    } else if norm.starts_with("{1}, {t}") || norm.starts_with("{1}:") {
                        1
                    } else {
                        0
                    };
                let explicit_unit = ["{w}", "{u}", "{b}", "{r}", "{g}", "{c}"]
                    .into_iter()
                    .find(|tok| norm.contains(tok))
                    .and_then(parse_mana_unit_token);
                let is_filter_mana = norm.contains("{w/u}")
                    || norm.contains("{u/b}")
                    || norm.contains("{b/r}")
                    || norm.contains("{r/g}")
                    || norm.contains("{g/w}")
                    || norm.contains("{w/b}")
                    || norm.contains("{u/r}")
                    || norm.contains("{b/g}")
                    || norm.contains("{r/w}")
                    || norm.contains("{g/u}");
                let requested_color = match explicit_unit {
                    Some(ManaUnit::Colored(c)) => Some(c),
                    _ => None,
                };
                let candidates: Vec<(u8, ObjectId)> = state
                    .permanents
                    .values()
                    .filter(|p| p.controller == pid && p.tapped_state == TapState::Untapped)
                    .filter_map(|p| {
                        let def_lo = strip_card_tag(p.card_def_id.as_str())
                            .trim()
                            .to_ascii_lowercase();
                        let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration);
                        let prod = hydrated_mana_produced(p.card_def_id.as_str(), hydration);
                        let oracle_lo = sp
                            .as_deref()
                            .map(|s| s.oracle_text.to_ascii_lowercase())
                            .unwrap_or_default();
                        let is_sac_token = def_lo == "treasure"
                            || def_lo == "treasure token"
                            || def_lo == "gold"
                            || def_lo == "gold token";
                        let h_mana = prod > 0 || oracle_lo.contains("add ") || is_sac_token;
                        let alias_hit = mana_alias.is_some_and(|al| {
                            let base_al = al.split('.').next().unwrap_or(al);
                            p.card_def_id
                                .as_str()
                                .to_ascii_lowercase()
                                .contains(base_al)
                        });
                        let matched = alias_hit
                            || def_lo == norm
                            || (!prefix_name.is_empty() && def_lo == prefix_name)
                            || (is_discard_hand_mana && oracle_lo.contains("discard your hand"))
                            || (is_devotion_mana && oracle_lo.contains("devotion"))
                            || (is_sacrifice_mana && is_sac_token)
                            || ((norm.contains("{t}")
                                || norm.contains("add")
                                || is_exhaust
                                || is_exert
                                || is_filter_mana
                                || is_sacrifice_mana
                                || generic_tap_cost > 0)
                                && h_mana
                                && (!is_exhaust || oracle_lo.contains("exhaust"))
                                && (!is_exert || oracle_lo.contains("exert"))
                                && (!is_sacrifice_mana
                                    || oracle_lo.contains("sacrifice")
                                    || is_sac_token));
                        if !matched {
                            return None;
                        }
                        let rank = if alias_hit
                            || def_lo == norm
                            || (!prefix_name.is_empty() && def_lo == prefix_name)
                            || (is_exhaust && oracle_lo.contains("exhaust"))
                            || (is_discard_hand_mana && oracle_lo.contains("discard your hand"))
                            || (is_devotion_mana && oracle_lo.contains("devotion"))
                        {
                            0
                        } else if norm.contains("any color") || norm.contains("any type") {
                            if oracle_lo.contains("any color") || oracle_lo.contains("any type") {
                                1
                            } else {
                                3
                            }
                        } else if let Some(rc) = requested_color {
                            if is_sac_token || source_can_produce_color(p, rc, hydration) {
                                1
                            } else {
                                3
                            }
                        } else if explicit_unit == Some(ManaUnit::Colorless) {
                            let req_pips = count_added_mana_pips(norm).max(1);
                            if prod >= req_pips
                                && sp.as_deref().is_some_and(|s| s.produced_colors.is_empty())
                            {
                                1
                            } else if sp.as_deref().is_some_and(|s| s.produced_colors.is_empty()) {
                                2
                            } else {
                                3
                            }
                        } else {
                            2
                        };
                        Some((rank, p.object_id))
                    })
                    .collect();
                let Some((_, oid)) = candidates.into_iter().min_by_key(|(r, id)| (*r, id.0)) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        "unmodeled_mana_source".to_owned(),
                        ops_executed,
                    );
                };
                ops_executed += 1;
                if generic_tap_cost > 0 {
                    let pay_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != oid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(generic_tap_cost)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in pay_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                }
                if let Some(life_cost) = pay_life_mana
                    && let Some(ps) = state.players.get_mut(&pid)
                {
                    ps.life = ps.life.saturating_sub(life_cost);
                }
                let source_spec = state
                    .permanents
                    .get(&oid)
                    .and_then(|p| lookup_card_hydrated(p.card_def_id.as_str(), hydration));
                let explicit_pips = count_added_mana_pips(norm);
                let produced = if is_devotion_mana {
                    let chosen_color = choice_queue
                        .get_mut(&pid)
                        .and_then(VecDeque::pop_front)
                        .and_then(|c| parse_color_token(&c))
                        .flatten();
                    state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        !sp.is_land()
                                            && chosen_color.map_or(
                                                sp.color_identity != ColorIdentity::EMPTY,
                                                |cc| sp.color_identity.contains(cc),
                                            )
                                    })
                        })
                        .count()
                        .max(1) as u32
                } else {
                    state.permanents.get(&oid).map_or(1, |p| {
                        let from_spec = hydrated_mana_produced(p.card_def_id.as_str(), hydration);
                        let base = card_mana_produced(p.card_def_id.as_str())
                            .max(from_spec)
                            .max(1);
                        if explicit_pips > base {
                            let ok = source_spec.as_deref().is_some_and(|s| {
                                let o = s.oracle_text.to_ascii_lowercase();
                                o.contains("add ") && count_added_mana_pips(&o) >= explicit_pips
                            });
                            if ok { explicit_pips } else { base }
                        } else {
                            base
                        }
                    })
                };
                let added_unit = explicit_unit
                    .or_else(|| {
                        source_spec
                            .and_then(|s| s.produced_colors.first().copied())
                            .map(color_to_mana_unit)
                    })
                    .unwrap_or(ManaUnit::Colorless);
                if is_discard_hand_mana {
                    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                    let cards: Vec<ObjectId> = state
                        .zones
                        .get(&hand_id)
                        .map(|z| z.objects().to_vec())
                        .unwrap_or_default();
                    for cid in cards {
                        if let Some(h) = state.zones.get_mut(&hand_id) {
                            let _ = h.remove(cid);
                        }
                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(pid)).push_top(cid);
                    }
                    move_perm_to_zone(&mut state, oid, ZoneKind::Graveyard, None);
                } else if is_sacrifice_mana {
                    move_perm_to_zone(&mut state, oid, ZoneKind::Graveyard, None);
                } else if let Some(perm) = state.permanents.get_mut(&oid) {
                    perm.tapped_state = TapState::Tapped;
                }
                let entry = mana_pool.entry(pid).or_insert(0);
                *entry = entry.saturating_add(produced);
                if let Some(ps) = state.players.get_mut(&pid) {
                    ps.mana_pool.add(added_unit, produced);
                }
            }
            LiveExecIrOp::CheckPlayableAbility {
                turn,
                phase,
                player,
                ability_text,
                expected,
            } => {
                let pid = player.to_player_id();
                let check_turn = (*turn).max(1);
                let phase_up = phase.to_ascii_uppercase();
                let is_main_phase = phase_up.is_empty()
                    || phase_up.contains("PRECOMBAT_MAIN")
                    || phase_up.contains("POSTCOMBAT_MAIN");
                let is_players_turn = players.is_empty()
                    || players
                        .get(((check_turn - 1) as usize) % players.len())
                        .copied()
                        == Some(pid);
                let (
                    lands_from_top,
                    spells_from_top,
                    lands_from_gy,
                    perms_from_gy,
                    free_once_per_turn,
                ) = static_zone_cast_perms(pid, &state, hydration);
                if let Some(land_q) = ability_text.strip_prefix("Play ") {
                    let norm_l = land_q.trim().to_ascii_lowercase();
                    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                    let gy_id = zone_key(ZoneKind::Graveyard, Some(pid));
                    let lib_id = zone_key(ZoneKind::Library, Some(pid));
                    let is_matching_land = |oid: &ObjectId| {
                        obj_names.get(oid).is_some_and(|nm| {
                            card_name_matches_filter(nm, &norm_l)
                                && lookup_card_hydrated(nm, hydration)
                                    .is_some_and(|sp| sp.card_types.contains(&CardType::Land))
                        })
                    };
                    let in_hand_land = state
                        .zones
                        .get(&hand_id)
                        .is_some_and(|z| z.objects().iter().any(is_matching_land));
                    let in_top_lib_land = lands_from_top
                        && state
                            .zones
                            .get(&lib_id)
                            .and_then(|z| z.objects().last())
                            .is_some_and(is_matching_land);
                    // CR 305.1: Allow playing lands from graveyard when controlled
                    // permanent grants it (e.g. Crucible of Worlds, Muldrotha).
                    let in_gy_land = lands_from_gy
                        && state
                            .zones
                            .get(&gy_id)
                            .is_some_and(|z| z.objects().iter().any(is_matching_land));
                    // CR 305.1 / CR 305.2: Lands may only be played during a main phase of your turn.
                    let can_play_land = is_main_phase
                        && is_players_turn
                        && (in_hand_land || in_gy_land || in_top_lib_land)
                        && !lands_played_turn.contains(&(pid, check_turn));
                    ops_executed += 1;
                    assertions_checked += 1;
                    if can_play_land != *expected && first_mismatch.is_none() {
                        first_mismatch = Some(LiveExecMismatch {
                            test_id: test_id.to_owned(),
                            kind: "checkPlayableAbility".to_owned(),
                            expected: expected.to_string(),
                            actual: can_play_land.to_string(),
                        });
                    }
                    continue;
                }
                let card_query_raw = ability_text
                    .strip_prefix("Cast ")
                    .unwrap_or(ability_text)
                    .trim();
                let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                // Resolve unique prefix match in hand (e.g. "Lightning" -> "Lightning Bolt").
                let resolved_query: String = if card_mana_value(card_query_raw)
                    .or_else(|| {
                        lookup_card_hydrated(card_query_raw, hydration).map(|s| s.mana_value)
                    })
                    .is_some()
                {
                    card_query_raw.to_owned()
                } else {
                    let lo_q = card_query_raw.to_ascii_lowercase();
                    let matches: Vec<String> = state
                        .zones
                        .get(&hand_id)
                        .into_iter()
                        .flat_map(|z| z.objects().iter())
                        .filter_map(|oid| obj_names.get(oid))
                        .filter(|nm| {
                            !lo_q.is_empty()
                                && strip_card_tag(nm)
                                    .trim()
                                    .to_ascii_lowercase()
                                    .starts_with(&lo_q)
                        })
                        .cloned()
                        .collect();
                    if let Some(first_nm) = matches.first()
                        && matches.iter().all(|m| m.eq_ignore_ascii_case(first_nm))
                    {
                        first_nm.clone()
                    } else {
                        card_query_raw.to_owned()
                    }
                };
                let card_query = resolved_query.as_str();
                let base_query = strip_cast_mode_suffix(card_query);
                let query_lo = card_query.to_ascii_lowercase();
                // Parse leading mana-pip cost for activated ability checks like "{3}, {T}: draw".
                let leading_ab = parse_leading_ability_mana_cost(card_query);
                let leading_ab_cost = leading_ab.map(|(c, _)| c);
                let leading_ab_colors = leading_ab
                    .map(|(_, cols)| cols)
                    .unwrap_or(ColorIdentity::EMPTY);
                let is_face_down_cast =
                    query_lo.contains(" using morph") || query_lo.contains(" using disguise");
                let Some(mv) = card_mana_value(base_query)
                    .or_else(|| lookup_card_hydrated(base_query, hydration).map(|s| s.mana_value))
                    .or(leading_ab_cost)
                else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "unknown_playable_cost:{}",
                            strip_card_tag(base_query).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                ops_executed += 1;
                assertions_checked += 1;
                let norm = base_query.to_ascii_lowercase();
                let in_hand = state.zones.get(&hand_id).is_some_and(|z| {
                    z.objects().iter().any(|oid| {
                        obj_names
                            .get(oid)
                            .is_some_and(|nm| card_name_matches_filter(nm, &norm))
                    })
                });
                // CR 903.8: Commanders may be cast from the command zone.
                let cmd_id = zone_key(ZoneKind::Command, Some(pid));
                let in_command = state.zones.get(&cmd_id).is_some_and(|z| {
                    z.objects().iter().any(|oid| {
                        obj_names
                            .get(oid)
                            .is_some_and(|nm| card_name_matches_filter(nm, &norm))
                    })
                });
                // CR 702.34 / CR 702.138: Cards with flashback or escape may be cast from graveyard.
                let gy_id = zone_key(ZoneKind::Graveyard, Some(pid));
                let in_gy_flashback = state.zones.get(&gy_id).is_some_and(|z| {
                    z.objects().iter().any(|oid| {
                        obj_names
                            .get(oid)
                            .is_some_and(|nm| card_name_matches_filter(nm, &norm))
                            && (flashback_granted.contains(oid)
                                || (perms_from_gy
                                    && is_players_turn
                                    && lookup_card_hydrated(base_query, hydration).is_some_and(
                                        |sp| !sp.is_instant_or_sorcery() && !sp.is_land(),
                                    ))
                                || lookup_card_hydrated(base_query, hydration).is_some_and(|sp| {
                                    let lo = sp.oracle_text.to_ascii_lowercase();
                                    lo.contains("flashback") || lo.contains("escape")
                                }))
                    })
                });
                let lib_id = zone_key(ZoneKind::Library, Some(pid));
                let in_top_lib_spell = spells_from_top
                    && state
                        .zones
                        .get(&lib_id)
                        .and_then(|z| z.objects().last())
                        .is_some_and(|oid| {
                            obj_names
                                .get(oid)
                                .is_some_and(|nm| card_name_matches_filter(nm, &norm))
                        });
                // CR 702.143 / CR 702.170: Foretold / plotted cards may be cast from exile.
                let ex_id = zone_key(ZoneKind::Exile, None);
                let in_exile_cast = (query_lo.contains(" using foretell")
                    || query_lo.contains(" using plot"))
                    && state.zones.get(&ex_id).is_some_and(|z| {
                        z.objects().iter().any(|oid| {
                            obj_names
                                .get(oid)
                                .is_some_and(|nm| card_name_matches_filter(nm, &norm))
                        })
                    });
                let in_castable_zone =
                    in_hand || in_command || in_gy_flashback || in_top_lib_spell || in_exile_cast;
                let untapped_mana: u32 = state
                    .permanents
                    .values()
                    .filter(|p| p.controller == pid && p.tapped_state == TapState::Untapped)
                    .map(|p| hydrated_mana_produced(p.card_def_id.as_str(), hydration))
                    .sum();
                let convoke_mana = if next_spell_convoke.contains(&pid)
                    || lookup_card_hydrated(base_query, hydration).is_some_and(|s| {
                        s.oracle_text.to_ascii_lowercase().contains("convoke")
                            || s.keyword_names.contains("convoke")
                    }) {
                    u32::try_from(
                        state
                            .permanents
                            .values()
                            .filter(|p| {
                                p.controller == pid
                                    && p.is_creature
                                    && p.tapped_state == TapState::Untapped
                            })
                            .count(),
                    )
                    .unwrap_or(0)
                } else {
                    0
                };
                let avail_mana = mana_pool
                    .get(&pid)
                    .copied()
                    .unwrap_or(0)
                    .saturating_add(untapped_mana)
                    .saturating_add(convoke_mana);
                let discount = if let Some(sp) = lookup_card_hydrated(base_query, hydration) {
                    let mut d = static_spell_cost_reduction(pid, &sp, &state, hydration);
                    if sp.color_identity.contains(Color::Black)
                        || sp.color_identity.contains(Color::Red)
                    {
                        d = d.saturating_add(spell_cost_discount.get(&pid).copied().unwrap_or(0));
                    }
                    d
                } else {
                    0
                };
                let free_perm_ready = free_once_per_turn
                    && is_players_turn
                    && (in_hand || in_top_lib_spell)
                    && !free_cast_used_turn.contains(&(pid, check_turn));
                let eff_mv = if free_perm_ready && leading_ab_cost.is_none() {
                    0
                } else if is_face_down_cast {
                    3u32.saturating_sub(discount)
                } else {
                    mv.saturating_sub(discount)
                };
                let split_second_blocking = split_second_on_stack
                    .as_ref()
                    .is_some_and(|(ss_t, ss_p)| *ss_t == check_turn && ss_p == &phase_up);
                let stack_mv = if is_face_down_cast { 0 } else { mv };
                let static_blocked = leading_ab_cost.is_none()
                    && (split_second_blocking
                        || static_cast_blocked_reason(
                            pid,
                            stack_mv,
                            check_turn,
                            is_players_turn,
                            &spells_cast_this_turn,
                            &state,
                            hydration,
                        )
                        .is_some());
                let face_down_legal = !is_face_down_cast
                    || lookup_card_hydrated(base_query, hydration).is_some_and(|sp| {
                        let lo = sp.oracle_text.to_ascii_lowercase();
                        lo.contains("morph")
                            || lo.contains("megamorph")
                            || lo.contains("disguise")
                            || sp.keyword_names.contains("morph")
                            || sp.keyword_names.contains("disguise")
                    });
                let query_sp_opt = if is_face_down_cast {
                    None
                } else {
                    lookup_card_hydrated(base_query, hydration)
                };
                let perm_grants_flash =
                    perm_grants_flash_for_spell(pid, query_sp_opt.as_deref(), &state, hydration);
                let is_instant_speed = leading_ab_cost.is_some()
                    || perm_grants_flash
                    || query_sp_opt.as_deref().is_some_and(|sp| {
                        let lo = sp.oracle_text.to_ascii_lowercase();
                        sp.card_types.contains(&CardType::Instant)
                            || sp.keyword_names.contains("flash")
                            || lo.contains("as though it had flash")
                    });
                // CR 307.1 / CR 307.5: Sorcery-speed spells require a main phase of your turn.
                let timing_ok = is_instant_speed || (is_main_phase && is_players_turn);
                let ab_has_source = if leading_ab_cost.is_some() {
                    let lo_ab = card_query.to_ascii_lowercase();
                    let needs_tap = lo_ab.contains("{t}");
                    let raw_tail = lo_ab
                        .split_once(':')
                        .map(|(_, rhs)| rhs.trim())
                        .unwrap_or("")
                        .trim_end_matches('.');
                    let effect_tail = raw_tail
                        .strip_prefix("{this} ")
                        .or_else(|| raw_tail.strip_prefix("this creature "))
                        .unwrap_or(raw_tail);
                    state.permanents.values().any(|p| {
                        p.controller == pid
                            && (!needs_tap || p.tapped_state == TapState::Untapped)
                            && (effect_tail.is_empty()
                                || lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        let or_lo = sp.oracle_text.to_ascii_lowercase();
                                        let def_lo = strip_card_tag(p.card_def_id.as_str())
                                            .trim()
                                            .to_ascii_lowercase();
                                        or_lo.contains(effect_tail)
                                            || (effect_tail.contains("{this}")
                                                && or_lo.contains(
                                                    &effect_tail.replace("{this}", &def_lo),
                                                ))
                                    }))
                    })
                } else {
                    false
                };
                let can_supply_color = |req: Color| {
                    let pool_has = state
                        .players
                        .get(&pid)
                        .is_some_and(|ps| ps.mana_pool.amount(color_to_mana_unit(req)) > 0);
                    let source_has = state.permanents.values().any(|p| {
                        p.controller == pid
                            && p.tapped_state == TapState::Untapped
                            && source_can_produce_color(p, req, hydration)
                    });
                    pool_has || source_has
                };
                let ab_color_ok = if leading_ab_cost.is_some() && eff_mv > 0 {
                    [
                        Color::White,
                        Color::Blue,
                        Color::Black,
                        Color::Red,
                        Color::Green,
                    ]
                    .into_iter()
                    .filter(|&c| leading_ab_colors.contains(c))
                    .all(can_supply_color)
                } else {
                    true
                };
                let has_color_source = if leading_ab_cost.is_none()
                    && !is_face_down_cast
                    && eff_mv > 0
                    && let Some(sp) = lookup_card_hydrated(base_query, hydration)
                    && !sp
                        .oracle_text
                        .to_ascii_lowercase()
                        .contains("without paying")
                    && !sp.oracle_text.to_ascii_lowercase().contains("phyrexian")
                    && !sp.oracle_text.to_ascii_lowercase().contains("hybrid")
                    && !sp.oracle_text.to_ascii_lowercase().contains("convoke")
                    && !next_spell_convoke.contains(&pid)
                {
                    let colors: Vec<Color> = [
                        Color::White,
                        Color::Blue,
                        Color::Black,
                        Color::Red,
                        Color::Green,
                    ]
                    .into_iter()
                    .filter(|&c| sp.color_identity.contains(c))
                    .collect();
                    if colors.len() == 1 {
                        can_supply_color(colors[0])
                    } else if colors.len() >= 2
                        && !sp.oracle_text.contains(':')
                        && u32::try_from(colors.len()).unwrap_or(u32::MAX) <= mv
                    {
                        colors.iter().copied().all(can_supply_color)
                    } else {
                        true
                    }
                } else {
                    true
                };
                let actual = if leading_ab_cost.is_some() {
                    ab_has_source && avail_mana >= eff_mv && ab_color_ok
                } else {
                    in_castable_zone
                        && face_down_legal
                        && timing_ok
                        && !static_blocked
                        && avail_mana >= eff_mv
                        && has_color_source
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkPlayableAbility".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertCounterCount {
                player,
                card_name,
                counter_type,
                expected,
            } => {
                maybe_run_auto_ai_main(&mut AutoAiMainCtx {
                    is_ai_base,
                    explicit_ai_ops,
                    has_scripted_ops,
                    current_turn_num,
                    auto_ai_ran: &mut auto_ai_ran,
                    players: &players,
                    hydration,
                    lands_played_turn: &mut lands_played_turn,
                    mana_pool: &mana_pool,
                    next_oid: &mut next_oid,
                    state: &mut state,
                    obj_names: &mut obj_names,
                    obj_owners: &mut obj_owners,
                    obj_is_token: &mut obj_is_token,
                    obj_keywords: &mut obj_keywords,
                    obj_keyword_names: &mut obj_keyword_names,
                    obj_ext_keywords: &mut obj_ext_keywords,
                    obj_named_counters: &mut obj_named_counters,
                });
                let ck_opt = parse_counter_kind(counter_type);
                let named_opt = if ck_opt.is_none() {
                    parse_named_counter_key(counter_type)
                } else {
                    None
                };
                if ck_opt.is_none() && named_opt.is_none() {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!("unmodeled_counter_type:{counter_type}"),
                        ops_executed,
                    );
                }
                if !combat_resolved
                    && !pending_pw_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_pw_attacks(
                        file_label,
                        test_id,
                        ops_executed,
                        &players,
                        &pending_pw_attacks,
                        hydration,
                        &mut state,
                    )
                {
                    return err_res;
                }
                if !combat_resolved && !pending_pw_attacks.is_empty() && pending_attacks.is_empty()
                {
                    combat_resolved = true;
                }
                if !combat_resolved
                    && !pending_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_combat(
                        file_label,
                        test_id,
                        ops_executed,
                        &pending_attacks,
                        &pending_blocks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &mut state,
                    )
                {
                    return err_res;
                }
                combat_resolved = true;
                assertions_checked += 1;
                let norm = card_name.to_ascii_lowercase();
                let found_perm = state.permanents.values().find(|p| {
                    card_name_matches_filter(p.card_def_id.as_str(), &norm)
                        && player.is_none_or(|s| p.controller == s.to_player_id())
                });
                let actual = if let Some(ck) = ck_opt {
                    found_perm
                        .and_then(|p| p.counters.get(&ck))
                        .copied()
                        .unwrap_or(0)
                } else if let Some((ref key, _, _)) = named_opt {
                    found_perm
                        .and_then(|p| obj_named_counters.get(&p.object_id))
                        .and_then(|m| m.get(key))
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertCounterCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerCounterCount {
                player,
                counter_type,
                expected,
            } => {
                let norm = counter_type
                    .trim()
                    .trim_start_matches("CounterType.")
                    .to_ascii_uppercase();
                let pid = player.to_player_id();
                let actual = match norm.as_str() {
                    "POISON" => state.players.get(&pid).map_or(0, |p| p.poison_counters),
                    "ENERGY" => player_energy.get(&pid).copied().unwrap_or(0),
                    "RAD" => player_rad.get(&pid).copied().unwrap_or(0),
                    "EXPERIENCE" => player_experience.get(&pid).copied().unwrap_or(0),
                    _ => {
                        return unsupported_result(
                            file_label,
                            test_id,
                            format!("unmodeled_player_counter:{norm}"),
                            ops_executed,
                        );
                    }
                };
                assertions_checked += 1;
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertCounterCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertTappedCount {
                player,
                card_name,
                expected_tapped,
                expected_count,
            } => {
                maybe_run_auto_ai_main(&mut AutoAiMainCtx {
                    is_ai_base,
                    explicit_ai_ops,
                    has_scripted_ops,
                    current_turn_num,
                    auto_ai_ran: &mut auto_ai_ran,
                    players: &players,
                    hydration,
                    lands_played_turn: &mut lands_played_turn,
                    mana_pool: &mana_pool,
                    next_oid: &mut next_oid,
                    state: &mut state,
                    obj_names: &mut obj_names,
                    obj_owners: &mut obj_owners,
                    obj_is_token: &mut obj_is_token,
                    obj_keywords: &mut obj_keywords,
                    obj_keyword_names: &mut obj_keyword_names,
                    obj_ext_keywords: &mut obj_ext_keywords,
                    obj_named_counters: &mut obj_named_counters,
                });
                if !combat_resolved
                    && !pending_pw_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_pw_attacks(
                        file_label,
                        test_id,
                        ops_executed,
                        &players,
                        &pending_pw_attacks,
                        hydration,
                        &mut state,
                    )
                {
                    return err_res;
                }
                if !combat_resolved && !pending_pw_attacks.is_empty() && pending_attacks.is_empty()
                {
                    combat_resolved = true;
                }
                if !combat_resolved
                    && !pending_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_combat(
                        file_label,
                        test_id,
                        ops_executed,
                        &pending_attacks,
                        &pending_blocks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &mut state,
                    )
                {
                    return err_res;
                }
                combat_resolved = true;
                assertions_checked += 1;
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .filter(|p| {
                        p.card_def_id.as_str().to_ascii_lowercase() == norm
                            && player.is_none_or(|s| p.controller == s.to_player_id())
                            && (p.tapped_state == TapState::Tapped) == *expected_tapped
                    })
                    .count();
                if actual != *expected_count && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertTappedCount".to_owned(),
                        expected: expected_count.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertAbility {
                player,
                card_name,
                ability_expr,
                expected,
            } => {
                let Some(ability_key) = parse_ability_assert_key(ability_expr) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!("unmodeled_ability_assert:{ability_expr}"),
                        ops_executed,
                    );
                };
                let ab_perm_oid = find_perm_by_name(&state, player.to_player_id(), card_name);
                if lookup_card_hydrated(card_name, hydration).is_none()
                    && !ab_perm_oid.is_some_and(|oid| obj_is_token.contains(&oid))
                {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "unknown_card_stats:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                }
                assertions_checked += 1;
                let actual = ab_perm_oid.is_some_and(|oid| {
                    obj_keyword_names
                        .get(&oid)
                        .is_some_and(|kws| kws.contains(&ability_key))
                });
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertAbility".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertType {
                player,
                card_name,
                card_type,
                expected,
            } => {
                let Some(actual) = card_has_card_type(card_name, card_type) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "unknown_card_type:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                let norm = card_name.to_ascii_lowercase();
                let on_bf = state.permanents.values().any(|p| {
                    p.card_def_id.as_str().to_ascii_lowercase() == norm
                        && player.is_none_or(|s| p.controller == s.to_player_id())
                });
                if !on_bf {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "missing_permanent:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                }
                assertions_checked += 1;
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertType".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AddCustomEffectTargetDestroy { player } => {
                ops_executed += 1;
                let _ = custom_destroy_effects.insert(player.to_player_id());
            }
            LiveExecIrOp::AddCustomEffectTargetBlink { player } => {
                ops_executed += 1;
                let _ = custom_blink_effects.insert(player.to_player_id());
            }
            LiveExecIrOp::AssertAbilityCount {
                player,
                card_name,
                ability_expr,
                expected,
            } => {
                assertions_checked += 1;
                let ab_cls = ability_expr
                    .trim()
                    .strip_suffix(".class")
                    .or_else(|| ability_expr.trim().strip_suffix(".getInstance()"))
                    .unwrap_or(ability_expr.trim());
                let ab_key = ab_cls.rsplit('.').next().unwrap_or(ab_cls);
                let perm_opt = find_perm_by_name(&state, player.to_player_id(), card_name);
                let actual: usize = perm_opt.map_or(0, |oid| {
                    let Some(perm) = state.permanents.get(&oid) else {
                        return 0;
                    };
                    let sp = lookup_card_hydrated(perm.card_def_id.as_str(), hydration);
                    let or_lo = sp
                        .as_deref()
                        .map(|s| s.oracle_text.to_ascii_lowercase())
                        .unwrap_or_default();
                    match ab_key {
                        "ColorlessManaAbility" => usize::from(
                            or_lo.contains("{t}: add {c}")
                                || sp.as_deref().is_some_and(|s| {
                                    s.mana_produced > 0 && s.produced_colors.is_empty()
                                }),
                        ),
                        "WhiteManaAbility" => usize::from(
                            or_lo.contains("{t}: add {w}")
                                || sp
                                    .as_deref()
                                    .is_some_and(|s| s.produced_colors.contains(&Color::White)),
                        ),
                        "BlueManaAbility" => usize::from(
                            or_lo.contains("{t}: add {u}")
                                || sp
                                    .as_deref()
                                    .is_some_and(|s| s.produced_colors.contains(&Color::Blue)),
                        ),
                        "BlackManaAbility" => usize::from(
                            or_lo.contains("{t}: add {b}")
                                || sp
                                    .as_deref()
                                    .is_some_and(|s| s.produced_colors.contains(&Color::Black)),
                        ),
                        "RedManaAbility" => usize::from(
                            or_lo.contains("{t}: add {r}")
                                || sp
                                    .as_deref()
                                    .is_some_and(|s| s.produced_colors.contains(&Color::Red)),
                        ),
                        "GreenManaAbility" => usize::from(
                            or_lo.contains("{t}: add {g}")
                                || sp
                                    .as_deref()
                                    .is_some_and(|s| s.produced_colors.contains(&Color::Green)),
                        ),
                        "SagaAbility" => {
                            usize::from(sp.as_deref().is_some_and(|s| s.subtypes.contains("SAGA")))
                        }
                        "WerewolfFrontTriggeredAbility" => usize::from(
                            or_lo.contains("no spells were cast")
                                || or_lo.contains("if a player cast two or more spells"),
                        ),
                        _ => parse_ability_assert_key(ability_expr).map_or(0, |k| {
                            usize::from(
                                obj_keyword_names
                                    .get(&oid)
                                    .is_some_and(|set| set.contains(&k)),
                            )
                        }),
                    }
                });
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertAbilityCount:{ab_key}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AddCustomEffectTargetDamage { player, amount } => {
                ops_executed += 1;
                let _ = custom_damage_effects.insert(player.to_player_id(), *amount);
            }
            LiveExecIrOp::AssertEmblemCount {
                player,
                emblem_name,
                expected,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let actual = emblem_names.get(&pid).map_or(0, |list| match emblem_name {
                    None => list.len(),
                    Some(target) => {
                        let norm = target.trim().to_ascii_lowercase();
                        list.iter()
                            .filter(|n| n.to_ascii_lowercase().contains(&norm))
                            .count()
                    }
                });
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertEmblemCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AddCounters {
                player,
                card_name,
                counter_type,
                count,
            } => {
                let ck_opt = parse_counter_kind(counter_type);
                let named_opt = if ck_opt.is_none() {
                    parse_named_counter_key(counter_type)
                } else {
                    None
                };
                if ck_opt.is_none() && named_opt.is_none() {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!("unmodeled_counter_type:{counter_type}"),
                        ops_executed,
                    );
                }
                let Some(oid) = find_perm_by_name(&state, player.to_player_id(), card_name) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "missing_permanent:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                ops_executed += 1;
                if let Some(ck) = ck_opt {
                    if let Some(perm) = state.permanents.get_mut(&oid) {
                        let entry = perm.counters.entry(ck).or_insert(0);
                        *entry = entry.saturating_add(*count);
                    }
                } else if let Some((key, kw_opt, ext_name_opt)) = named_opt {
                    let entry = obj_named_counters
                        .entry(oid)
                        .or_default()
                        .entry(key.clone())
                        .or_insert(0);
                    *entry = entry.saturating_add(*count);
                    if let Some(kw) = kw_opt {
                        let _ = obj_keywords.entry(oid).or_default().insert(kw);
                    }
                    if let Some(ext_name) = ext_name_opt {
                        let _ = obj_keyword_names
                            .entry(oid)
                            .or_default()
                            .insert(ext_name.to_owned());
                        if ext_name == "doublestrike" {
                            let cur = obj_ext_keywords
                                .get(&oid)
                                .copied()
                                .unwrap_or(ExtendedCombatKeywords::NONE);
                            let _ = obj_ext_keywords
                                .insert(oid, cur.union(ExtendedCombatKeywords::DOUBLE_STRIKE));
                        } else if ext_name == "indestructible" {
                            let cur = obj_ext_keywords
                                .get(&oid)
                                .copied()
                                .unwrap_or(ExtendedCombatKeywords::NONE);
                            let _ = obj_ext_keywords
                                .insert(oid, cur.union(ExtendedCombatKeywords::INDESTRUCTIBLE));
                        }
                    }
                }
            }
            LiveExecIrOp::AssertAttachedTo {
                player,
                attachment_name,
                host_name,
                expected,
            } => {
                let pid = player.to_player_id();
                let att_id = find_perm_by_name(&state, pid, attachment_name);
                let host_id = state
                    .permanents
                    .values()
                    .find(|p| p.card_def_id.as_str().eq_ignore_ascii_case(host_name))
                    .map(|p| p.object_id);
                let (Some(aid), Some(hid)) = (att_id, host_id) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "missing_permanent:{}",
                            if att_id.is_none() {
                                strip_card_tag(attachment_name)
                            } else {
                                strip_card_tag(host_name)
                            }
                            .to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                assertions_checked += 1;
                let actual = is_attached_to(&attachment_registry, aid, hid);
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertAttachedTo".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::WaitStackResolved { only_one } => {
                ops_executed += 1;
                if *only_one {
                    let _ = lifo_stack.pop();
                } else {
                    lifo_stack.clear();
                }
                split_second_on_stack = None;
            }
            LiveExecIrOp::CheckStackSize { player, expected } => {
                assertions_checked += 1;
                let stack_id = zone_key(ZoneKind::Stack, Some(player.to_player_id()));
                let actual = lifo_stack
                    .len()
                    .saturating_add(state.zones.get(&stack_id).map_or(0, ZoneContents::len));
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkStackSize".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::CheckMonarch { expected } => {
                assertions_checked += 1;
                let exp_pid = expected.map(ExecSeat::to_player_id);
                if monarch != exp_pid && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkMonarch".to_owned(),
                        expected: format!("{exp_pid:?}"),
                        actual: format!("{monarch:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertLibraryCount {
                player,
                card_name,
                expected,
            } => {
                maybe_run_auto_ai_main(&mut AutoAiMainCtx {
                    is_ai_base,
                    explicit_ai_ops,
                    has_scripted_ops,
                    current_turn_num,
                    auto_ai_ran: &mut auto_ai_ran,
                    players: &players,
                    hydration,
                    lands_played_turn: &mut lands_played_turn,
                    mana_pool: &mana_pool,
                    next_oid: &mut next_oid,
                    state: &mut state,
                    obj_names: &mut obj_names,
                    obj_owners: &mut obj_owners,
                    obj_is_token: &mut obj_is_token,
                    obj_keywords: &mut obj_keywords,
                    obj_keyword_names: &mut obj_keyword_names,
                    obj_ext_keywords: &mut obj_ext_keywords,
                    obj_named_counters: &mut obj_named_counters,
                });
                assertions_checked += 1;
                let actual = count_in_zone(
                    &state,
                    &obj_names,
                    ZoneKind::Library,
                    Some(player.to_player_id()),
                    card_name.as_deref(),
                );
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertLibraryCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertDamageReceived {
                player,
                card_name,
                expected,
            } => {
                if !combat_resolved
                    && !pending_pw_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_pw_attacks(
                        file_label,
                        test_id,
                        ops_executed,
                        &players,
                        &pending_pw_attacks,
                        hydration,
                        &mut state,
                    )
                {
                    return err_res;
                }
                if !combat_resolved && !pending_pw_attacks.is_empty() && pending_attacks.is_empty()
                {
                    combat_resolved = true;
                }
                if !combat_resolved
                    && !pending_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_combat(
                        file_label,
                        test_id,
                        ops_executed,
                        &pending_attacks,
                        &pending_blocks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &mut state,
                    )
                {
                    return err_res;
                }
                combat_resolved = true;
                assertions_checked += 1;
                let actual = find_perm_by_name(&state, player.to_player_id(), card_name)
                    .and_then(|oid| state.permanents.get(&oid))
                    .map_or(0, |p| p.marked_damage);
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertDamageReceived".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertSubtype {
                player,
                card_name,
                subtype,
                expected,
            } => {
                let Some(actual) = lookup_card_hydrated(card_name, hydration).map(|spec| {
                    let norm_sub = subtype
                        .trim()
                        .trim_start_matches("SubType.")
                        .to_ascii_uppercase();
                    spec.subtypes.contains(&norm_sub)
                }) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "unknown_card_subtype:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                let norm = card_name.to_ascii_lowercase();
                let on_bf = state.permanents.values().any(|p| {
                    p.card_def_id.as_str().to_ascii_lowercase() == norm
                        && player.is_none_or(|s| p.controller == s.to_player_id())
                });
                if !on_bf {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "missing_permanent:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                }
                assertions_checked += 1;
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertSubtype".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::CheckManaPool {
                player,
                colors,
                expected,
            } => {
                if !combat_resolved
                    && !pending_pw_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_pw_attacks(
                        file_label,
                        test_id,
                        ops_executed,
                        &players,
                        &pending_pw_attacks,
                        hydration,
                        &mut state,
                    )
                {
                    return err_res;
                }
                if !combat_resolved && !pending_pw_attacks.is_empty() && pending_attacks.is_empty()
                {
                    combat_resolved = true;
                }
                if !combat_resolved
                    && !pending_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_combat(
                        file_label,
                        test_id,
                        ops_executed,
                        &pending_attacks,
                        &pending_blocks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &mut state,
                    )
                {
                    return err_res;
                }
                combat_resolved = true;
                assertions_checked += 1;
                let pid = player.to_player_id();
                let actual = state
                    .players
                    .get(&pid)
                    .map_or(0, |ps| mana_pool_matching(&ps.mana_pool, colors));
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkManaPool".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::Concede { player } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                if let Some(ps) = state.players.get_mut(&pid) {
                    ps.status = PlayerStatus::Lost(LossReason::Conceded);
                    ps.mana_pool.empty_on_step_end();
                }
                let _ = mana_pool.insert(pid, 0);
                // CR 800.4a: remove conceded player's permanents from the battlefield.
                let departing: Vec<ObjectId> = state
                    .permanents
                    .values()
                    .filter(|p| p.owner == pid || p.controller == pid)
                    .map(|p| p.object_id)
                    .collect();
                let bf_id = zone_key(ZoneKind::Battlefield, None);
                for oid in departing {
                    let _ = state.permanents.remove(&oid);
                    if let Some(bf) = state.zones.get_mut(&bf_id) {
                        let _ = bf.remove(oid);
                    }
                    let owner = obj_owners.get(&oid).copied().unwrap_or(pid);
                    let owner_bf = zone_key(ZoneKind::Battlefield, Some(owner));
                    if let Some(obf) = state.zones.get_mut(&owner_bf) {
                        let _ = obf.remove(oid);
                    }
                }
            }
            LiveExecIrOp::ActivateAbility {
                player,
                ability_text,
                target_player,
                target_card,
                ..
            } => {
                let pid = player.to_player_id();
                let raw_norm_ab = ability_text.to_ascii_lowercase().replace("&mdash;", "-");
                let (norm_ab_str, ab_alias) = strip_leading_alias_prefix(&raw_norm_ab);
                let norm_ab = norm_ab_str.to_owned();
                // Handle CR 605 mana abilities (`{T}: Add {R}`, `{T}: Add {G}`, `{T}: Add {C}`, etc.).
                if norm_ab.starts_with("{t}: add") {
                    let want_unit = if norm_ab.contains("{w}") {
                        Some(ManaUnit::Colored(Color::White))
                    } else if norm_ab.contains("{u}") {
                        Some(ManaUnit::Colored(Color::Blue))
                    } else if norm_ab.contains("{b}") {
                        Some(ManaUnit::Colored(Color::Black))
                    } else if norm_ab.contains("{r}") {
                        Some(ManaUnit::Colored(Color::Red))
                    } else if norm_ab.contains("{g}") {
                        Some(ManaUnit::Colored(Color::Green))
                    } else if norm_ab.contains("{c}") {
                        Some(ManaUnit::Colorless)
                    } else {
                        None
                    };
                    let src_id = state.permanents.values().find_map(|p| {
                        if p.controller != pid || p.tapped_state != TapState::Untapped {
                            return None;
                        }
                        let prod = hydrated_mana_produced(p.card_def_id.as_str(), hydration);
                        if prod == 0 {
                            return None;
                        }
                        let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
                        let or_lo = sp.oracle_text.to_ascii_lowercase();
                        let ok = match want_unit {
                            Some(ManaUnit::Colored(Color::White)) => {
                                or_lo.contains("{w}") || sp.produced_colors.contains(&Color::White)
                            }
                            Some(ManaUnit::Colored(Color::Blue)) => {
                                or_lo.contains("{u}") || sp.produced_colors.contains(&Color::Blue)
                            }
                            Some(ManaUnit::Colored(Color::Black)) => {
                                or_lo.contains("{b}") || sp.produced_colors.contains(&Color::Black)
                            }
                            Some(ManaUnit::Colored(Color::Red)) => {
                                or_lo.contains("{r}") || sp.produced_colors.contains(&Color::Red)
                            }
                            Some(ManaUnit::Colored(Color::Green)) => {
                                or_lo.contains("{g}") || sp.produced_colors.contains(&Color::Green)
                            }
                            Some(ManaUnit::Colorless) => {
                                or_lo.contains("{c}") || sp.produced_colors.is_empty()
                            }
                            None => true,
                        };
                        ok.then_some((p.object_id, prod))
                    });
                    if let Some((sid, prod)) = src_id {
                        if let Some(sp) = state.permanents.get_mut(&sid) {
                            sp.tapped_state = TapState::Tapped;
                        }
                        let entry = mana_pool.entry(pid).or_insert(0);
                        *entry = entry.saturating_add(prod);
                        if let Some(ps) = state.players.get_mut(&pid) {
                            ps.mana_pool
                                .add(want_unit.unwrap_or(ManaUnit::Colorless), prod);
                        }
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle Wand of the Worldsoul (`{T}: The next spell you cast this turn has convoke.`).
                if norm_ab.starts_with("{t}: the next spell you cast")
                    && let Some(w_id) = find_perm_by_name(&state, pid, "Wand of the Worldsoul")
                    && state
                        .permanents
                        .get(&w_id)
                        .is_some_and(|p| p.tapped_state == TapState::Untapped)
                {
                    if let Some(w) = state.permanents.get_mut(&w_id) {
                        w.tapped_state = TapState::Tapped;
                    }
                    let _ = next_spell_convoke.insert(pid);
                    ops_executed += 1;
                    continue;
                }
                // Handle Roon of the Hidden Realm (`{2}, {T}: Exile another target creature.`).
                if norm_ab == "{2}"
                    && let Some(r_id) = find_perm_by_name(&state, pid, "Roon of the Hidden Realm")
                    && state
                        .permanents
                        .get(&r_id)
                        .is_some_and(|p| p.tapped_state == TapState::Untapped)
                    && let Some(raw_tname) = target_card.as_deref()
                    && let Some(toid) = find_perm_by_name(
                        &state,
                        default_opponent(&players, pid),
                        raw_tname.split('^').next().unwrap_or(raw_tname).trim(),
                    )
                    .or_else(|| {
                        find_perm_by_name(
                            &state,
                            pid,
                            raw_tname.split('^').next().unwrap_or(raw_tname).trim(),
                        )
                    })
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != r_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(r) = state.permanents.get_mut(&r_id) {
                        r.tapped_state = TapState::Tapped;
                    }
                    move_perm_to_zone(&mut state, toid, ZoneKind::Exile, None);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                // Handle Cycling / Typecycling (CR 702.29): discard cycling card from hand and draw 1.
                if norm_ab.contains("cycling") {
                    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                    let found_cyc = state
                        .zones
                        .get(&hand_id)
                        .and_then(|z| {
                            z.objects().iter().copied().find(|oid| {
                                obj_names.get(oid).is_some_and(|nm| {
                                    lookup_card_hydrated(nm, hydration).is_some_and(|sp| {
                                        sp.oracle_text.to_ascii_lowercase().contains("cycling")
                                    })
                                })
                            })
                        })
                        .or_else(|| {
                            let has_cyc_granter = state.permanents.values().any(|p| {
                                p.controller == pid
                                    && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_some_and(|sp| {
                                            let lo = sp.oracle_text.to_ascii_lowercase();
                                            lo.contains("have cycling")
                                                || lo.contains("has cycling")
                                                || lo.contains("gains cycling")
                                        })
                            });
                            if has_cyc_granter {
                                state
                                    .zones
                                    .get(&hand_id)
                                    .and_then(|z| z.objects().first().copied())
                            } else {
                                None
                            }
                        });
                    if let Some(c_oid) = found_cyc
                        && let Some(cname) = obj_names.get(&c_oid).cloned()
                    {
                        if let Some(h) = state.zones.get_mut(&hand_id) {
                            let _ = h.remove(c_oid);
                        }
                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(pid)).push_top(c_oid);
                        if let Some(drawn) = state
                            .zones
                            .get_mut(&zone_key(ZoneKind::Library, Some(pid)))
                            .and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                        }
                        if let Some(sp) = lookup_card_hydrated(&cname, hydration) {
                            let cyc_or = sp.oracle_text.to_ascii_lowercase();
                            let search_phrase = if cyc_or.contains("basic landcycling") {
                                Some(
                                    "search your library for a basic land card, put it into your hand",
                                )
                            } else if cyc_or.contains("plainscycling") {
                                Some("search your library for a plains card, put it into your hand")
                            } else if cyc_or.contains("islandcycling") {
                                Some("search your library for a island card, put it into your hand")
                            } else if cyc_or.contains("swampcycling") {
                                Some("search your library for a swamp card, put it into your hand")
                            } else if cyc_or.contains("mountaincycling") {
                                Some(
                                    "search your library for a mountain card, put it into your hand",
                                )
                            } else if cyc_or.contains("forestcycling") {
                                Some("search your library for a forest card, put it into your hand")
                            } else {
                                None
                            };
                            if let Some(phrase) = search_phrase {
                                exec_basic_land_search(
                                    phrase,
                                    pid,
                                    &mut LandSearchCtx {
                                        state: &mut state,
                                        obj_names: &obj_names,
                                        obj_keywords: &mut obj_keywords,
                                        obj_keyword_names: &mut obj_keyword_names,
                                        obj_ext_keywords: &mut obj_ext_keywords,
                                        hydration,
                                    },
                                );
                            }
                            if cyc_or.contains("when you cycle")
                                && cyc_or.contains("all creatures get -2/-2")
                            {
                                for p in state.permanents.values_mut().filter(|p| p.is_creature) {
                                    p.power = p.power.saturating_sub(2);
                                    p.toughness = p.toughness.saturating_sub(2);
                                }
                                let sba = state.check_state_based_actions();
                                state.apply_sba(&sba);
                                cleanup_detached_auras(&mut state, &mut aura_hosts);
                            } else if cyc_or.contains("when you cycle")
                                && cyc_or.contains("gain 2 life")
                                && let Some(ps) = state.players.get_mut(&pid)
                            {
                                ps.life = ps.life.saturating_add(2);
                            } else if let Some(cyc_clause) =
                                extract_triggered_clause(&cyc_or, "when you cycle").or_else(|| {
                                    extract_triggered_clause(&cyc_or, "whenever you cycle")
                                })
                            {
                                let opp = default_opponent(&players, pid);
                                let cyc_clause_owned = cyc_clause.to_owned();
                                exec_trigger_clause_effects(
                                    &cyc_clause_owned,
                                    c_oid,
                                    pid,
                                    opp,
                                    &players,
                                    &mut TriggerExecCtx {
                                        next_oid: &mut next_oid,
                                        state: &mut state,
                                        obj_names: &mut obj_names,
                                        obj_owners: &mut obj_owners,
                                        obj_is_token: &mut obj_is_token,
                                        obj_keywords: &mut obj_keywords,
                                        obj_keyword_names: &mut obj_keyword_names,
                                        obj_ext_keywords: &mut obj_ext_keywords,
                                    },
                                );
                            }
                        }
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle generic `Discard` activated ability cost (e.g. Wild Mongrel, Chainer, Mayhem).
                if norm_ab.starts_with("discard") {
                    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                    let preferred = target_card
                        .clone()
                        .or_else(|| choice_queue.get_mut(&pid).and_then(VecDeque::pop_front));
                    let disc_oid = preferred
                        .as_deref()
                        .and_then(|nm| {
                            let nlo = nm.to_ascii_lowercase();
                            state.zones.get(&hand_id).and_then(|z| {
                                z.objects().iter().copied().find(|oid| {
                                    obj_names
                                        .get(oid)
                                        .is_some_and(|on| card_name_matches_filter(on, &nlo))
                                })
                            })
                        })
                        .or_else(|| {
                            state
                                .zones
                                .get(&hand_id)
                                .and_then(|z| z.objects().first().copied())
                        });
                    if let Some(d_oid) = disc_oid {
                        if let Some(h) = state.zones.get_mut(&hand_id) {
                            let _ = h.remove(d_oid);
                        }
                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(pid)).push_top(d_oid);
                        if norm_ab.contains("gets +1/+1")
                            && let Some(wm) = find_perm_by_name(&state, pid, "Wild Mongrel")
                            && let Some(p) = state.permanents.get_mut(&wm)
                        {
                            p.power = p.power.saturating_add(1);
                            p.toughness = p.toughness.saturating_add(1);
                        }
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle Animal Sanctuary (`{2}, {T}: Put a +1/+1 counter on target ...`).
                if norm_ab.starts_with("{2}, {t}:")
                    && let Some(san_id) = find_perm_by_name(&state, pid, "Animal Sanctuary")
                    && let Some(raw_tname) = target_card.as_deref()
                    && let Some(toid) = find_perm_by_name(
                        &state,
                        pid,
                        raw_tname.split('^').next().unwrap_or(raw_tname).trim(),
                    )
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != san_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(s) = state.permanents.get_mut(&san_id) {
                        s.tapped_state = TapState::Tapped;
                    }
                    if let Some(tp) = state.permanents.get_mut(&toid) {
                        let c = tp.counters.entry(CounterKind::PlusOnePlusOne).or_insert(0);
                        *c = c.saturating_add(1);
                        tp.power = tp.power.saturating_add(1);
                        tp.toughness = tp.toughness.saturating_add(1);
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle Argent Dais (`{2}, {T}, Sacrifice another creature: Exile target creature.`).
                if (norm_ab == "{2}" || norm_ab.starts_with("{2}, {t}, sacrifice"))
                    && let Some(d_id) = find_perm_by_name(&state, pid, "Argent Dais")
                    && state
                        .permanents
                        .get(&d_id)
                        .is_some_and(|p| p.tapped_state == TapState::Untapped)
                    && let Some(sac_id) = state
                        .permanents
                        .values()
                        .find(|p| p.controller == pid && p.is_creature && p.object_id != d_id)
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != d_id
                                && p.object_id != sac_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(d) = state.permanents.get_mut(&d_id) {
                        d.tapped_state = TapState::Tapped;
                    }
                    move_perm_to_zone(&mut state, sac_id, ZoneKind::Graveyard, None);
                    let eff_tc = target_card
                        .clone()
                        .or_else(|| target_queue.get_mut(&pid).and_then(VecDeque::pop_front));
                    if let Some(raw_tname) = eff_tc.as_deref() {
                        let clean = raw_tname.split('^').next().unwrap_or(raw_tname).trim();
                        if let Some(toid) =
                            find_perm_by_name(&state, default_opponent(&players, pid), clean)
                                .or_else(|| find_perm_by_name(&state, pid, clean))
                        {
                            move_perm_to_zone(&mut state, toid, ZoneKind::Exile, None);
                        }
                    }
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                // Handle generic `{2}, Sacrifice` (e.g., Clue token draw) and `{2}, {T}, Sacrifice` draw/search.
                if (norm_ab.starts_with("{2}, sacrifice")
                    || norm_ab.starts_with("{2}, {t}, sacrifice"))
                    && let Some(sac_id) = state
                        .permanents
                        .values()
                        .find(|p| {
                            if p.controller != pid {
                                return false;
                            }
                            let nm_lo = p.card_def_id.as_str().to_ascii_lowercase();
                            let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration);
                            let or_lo = sp
                                .as_deref()
                                .map(|s| s.oracle_text.to_ascii_lowercase())
                                .unwrap_or_default();
                            (norm_ab.contains("clue") && nm_lo.contains("clue"))
                                || or_lo.contains("sacrifice")
                        })
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != sac_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    let sac_oracle = state
                        .permanents
                        .get(&sac_id)
                        .and_then(|p| lookup_card_hydrated(p.card_def_id.as_str(), hydration))
                        .map(|sp| sp.oracle_text.to_ascii_lowercase())
                        .unwrap_or_default();
                    let is_clue = state.permanents.get(&sac_id).is_some_and(|p| {
                        p.card_def_id.as_str().to_ascii_lowercase().contains("clue")
                    });
                    move_perm_to_zone(&mut state, sac_id, ZoneKind::Graveyard, None);
                    if is_clue
                        || sac_oracle.contains("draw two cards")
                        || norm_ab.contains("draw two cards")
                        || sac_oracle.contains("draw a card")
                        || norm_ab.contains("draw a card")
                    {
                        let count = if sac_oracle.contains("draw two cards")
                            || norm_ab.contains("draw two cards")
                        {
                            2
                        } else {
                            1
                        };
                        let lib_id = zone_key(ZoneKind::Library, Some(pid));
                        for _ in 0..count {
                            if let Some(drawn) =
                                state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                            }
                        }
                    }
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                // Handle `{2}, {T}: Exile another target creature you control` (Gilraen).
                if norm_ab.starts_with("{2}, {t}: exile another target creature")
                    && let Some(g_id) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        sp.oracle_text
                                            .to_ascii_lowercase()
                                            .contains("exile another target creature")
                                    })
                        })
                        .map(|p| p.object_id)
                {
                    let eff_tc = target_card
                        .clone()
                        .or_else(|| target_queue.get_mut(&pid).and_then(VecDeque::pop_front));
                    if let Some(raw_tname) = eff_tc.as_deref() {
                        let clean = raw_tname
                            .split('^')
                            .next()
                            .unwrap_or(raw_tname)
                            .trim()
                            .to_ascii_lowercase();
                        if let Some(toid) = find_perm_by_alias_or_name(&state, Some(pid), &clean)
                            && toid != g_id
                        {
                            let tap_lands: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| {
                                    p.controller == pid
                                        && p.object_id != g_id
                                        && p.tapped_state == TapState::Untapped
                                        && hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                                            > 0
                                })
                                .take(2)
                                .map(|p| p.object_id)
                                .collect();
                            for lid in tap_lands {
                                if let Some(l) = state.permanents.get_mut(&lid) {
                                    l.tapped_state = TapState::Tapped;
                                }
                            }
                            if let Some(g) = state.permanents.get_mut(&g_id) {
                                g.tapped_state = TapState::Tapped;
                            }
                            move_perm_to_zone(&mut state, toid, ZoneKind::Exile, None);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            ops_executed += 1;
                            continue;
                        }
                    }
                }
                // Handle `{2}: Transform` (Incubator token / double-faced transform activations).
                if norm_ab.starts_with("{2}: transform")
                    && let Some(tid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && (p
                                    .card_def_id
                                    .as_str()
                                    .to_ascii_lowercase()
                                    .contains("incubator")
                                    || lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_some_and(|sp| {
                                            sp.oracle_text
                                                .to_ascii_lowercase()
                                                .contains("transform")
                                        }))
                        })
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(tp) = state.permanents.get_mut(&tid) {
                        tp.is_creature = true;
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle `{2}, {T}: Copy target triggered ability` (Strionic Resonator).
                if norm_ab.starts_with("{2}, {t}: copy target triggered")
                    && let Some(r_id) = find_perm_by_name(&state, pid, "Strionic Resonator")
                    && state
                        .permanents
                        .get(&r_id)
                        .is_some_and(|p| p.tapped_state == TapState::Untapped)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != r_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(r) = state.permanents.get_mut(&r_id) {
                        r.tapped_state = TapState::Tapped;
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle generic `{2}: Put a +1/+1 counter` and `{2}, {T}: Draw a card`.
                if norm_ab.starts_with("{2}: put a +1/+1 counter")
                    && let Some(cid) = state
                        .permanents
                        .values()
                        .find(|p| p.controller == pid && p.is_creature)
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(cp) = state.permanents.get_mut(&cid) {
                        let c = cp.counters.entry(CounterKind::PlusOnePlusOne).or_insert(0);
                        *c = c.saturating_add(1);
                        cp.power = cp.power.saturating_add(1);
                        cp.toughness = cp.toughness.saturating_add(1);
                    }
                    ops_executed += 1;
                    continue;
                }
                if norm_ab.starts_with("{2}, {t}: draw a card")
                    && let Some(src_id) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        sp.oracle_text.to_ascii_lowercase().contains("draw a card")
                                    })
                        })
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != src_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(s) = state.permanents.get_mut(&src_id) {
                        s.tapped_state = TapState::Tapped;
                    }
                    let lib_id = zone_key(ZoneKind::Library, Some(pid));
                    if let Some(drawn) =
                        state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                    {
                        ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle Hypnotic Grifter / Connive (`{3}: <this> connives`).
                if norm_ab == "{3}"
                    && let Some(gr_id) = find_perm_by_name(&state, pid, "Hypnotic Grifter")
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(3)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    let lib_id = zone_key(ZoneKind::Library, Some(pid));
                    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                    if let Some(drawn) =
                        state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                    {
                        ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                    }
                    let disc_pref = choice_queue.get_mut(&pid).and_then(VecDeque::pop_front);
                    let disc_oid = disc_pref
                        .as_deref()
                        .and_then(|nm| {
                            let nlo = nm.to_ascii_lowercase();
                            state.zones.get(&hand_id).and_then(|z| {
                                z.objects().iter().copied().find(|oid| {
                                    obj_names
                                        .get(oid)
                                        .is_some_and(|on| card_name_matches_filter(on, &nlo))
                                })
                            })
                        })
                        .or_else(|| {
                            state
                                .zones
                                .get(&hand_id)
                                .and_then(|z| z.objects().first().copied())
                        });
                    if let Some(d_oid) = disc_oid {
                        let is_nonland = obj_names.get(&d_oid).is_some_and(|nm| {
                            lookup_card_hydrated(nm, hydration).is_some_and(|sp| !sp.is_land())
                        });
                        if let Some(h) = state.zones.get_mut(&hand_id) {
                            let _ = h.remove(d_oid);
                        }
                        ensure_zone(&mut state, ZoneKind::Graveyard, Some(pid)).push_top(d_oid);
                        if is_nonland && let Some(gp) = state.permanents.get_mut(&gr_id) {
                            let c = gp.counters.entry(CounterKind::PlusOnePlusOne).or_insert(0);
                            *c = c.saturating_add(1);
                        }
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle Hanweir Meld (CR 712.4): exile Battlements + Garrison -> Writhing Township.
                if norm_ab.starts_with("{3}{r}{r}")
                    && let Some(bat_id) = find_perm_by_name(&state, pid, "Hanweir Battlements")
                    && let Some(gar_id) = find_perm_by_name(&state, pid, "Hanweir Garrison")
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != bat_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(5)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(l) = state.permanents.get_mut(&lid) {
                            l.tapped_state = TapState::Tapped;
                        }
                    }
                    move_perm_to_zone(&mut state, bat_id, ZoneKind::Exile, None);
                    move_perm_to_zone(&mut state, gar_id, ZoneKind::Exile, None);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    let m_id = ObjectId(next_oid);
                    next_oid = next_oid.saturating_add(1);
                    let m_name = "Hanweir, the Writhing Township";
                    let _ = obj_names.insert(m_id, m_name.to_owned());
                    let _ = obj_owners.insert(m_id, pid);
                    let _ = obj_keywords.insert(
                        m_id,
                        [KeywordAbility::Trample, KeywordAbility::Haste]
                            .into_iter()
                            .collect(),
                    );
                    let _ = obj_keyword_names.insert(
                        m_id,
                        ["trample".to_owned(), "haste".to_owned()]
                            .into_iter()
                            .collect(),
                    );
                    ensure_zone(&mut state, ZoneKind::Battlefield, Some(pid)).push_top(m_id);
                    let _ = state.permanents.insert(
                        m_id,
                        PermanentState {
                            object_id: m_id,
                            card_def_id: CardDefId::new(m_name),
                            controller: pid,
                            owner: pid,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power: 7,
                            toughness: 4,
                            marked_damage: 0,
                            is_creature: true,
                        },
                    );
                    ops_executed += 1;
                    continue;
                }
                // Handle Rowan, Scion of War (`{T}: Spells you cast this turn ...`).
                if norm_ab.starts_with("{t}: spells you cast")
                    && let Some(r_id) = find_perm_by_name(&state, pid, "Rowan, Scion of War")
                    && state
                        .permanents
                        .get(&r_id)
                        .is_some_and(|p| p.tapped_state == TapState::Untapped)
                {
                    if let Some(r) = state.permanents.get_mut(&r_id) {
                        r.tapped_state = TapState::Tapped;
                    }
                    let life_now = state.players.get(&pid).map_or(20, |ps| ps.life);
                    let lost = u32::try_from((20 - life_now).max(0)).unwrap_or(0);
                    let _ = spell_cost_discount.insert(pid, lost);
                    ops_executed += 1;
                    continue;
                }
                // Handle `{1}:` manland / artifact animation (Mutavault, Blinkmoth/Inkmoth Nexus, Chimeric Mass).
                if (norm_ab == "{1}" || norm_ab.starts_with("{1}:"))
                    && let Some((anim_oid, new_p, new_t, grant_fly)) =
                        state.permanents.values().find_map(|p| {
                            if p.controller != pid {
                                return None;
                            }
                            let nm = p.card_def_id.as_str().to_ascii_lowercase();
                            if nm == "mutavault" {
                                Some((p.object_id, 2, 2, false))
                            } else if nm == "blinkmoth nexus" || nm == "inkmoth nexus" {
                                Some((p.object_id, 1, 1, true))
                            } else if nm == "chimeric mass" {
                                let cc = p.counters.values().copied().sum::<u32>();
                                let pt = i32::try_from(cc).unwrap_or(0);
                                Some((p.object_id, pt, pt, false))
                            } else {
                                None
                            }
                        })
                {
                    if let Some(lid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.object_id != anim_oid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .map(|p| p.object_id)
                        && let Some(lp) = state.permanents.get_mut(&lid)
                    {
                        lp.tapped_state = TapState::Tapped;
                    }
                    if let Some(ap) = state.permanents.get_mut(&anim_oid) {
                        ap.is_creature = true;
                        ap.power = new_p;
                        ap.toughness = new_t;
                    }
                    if grant_fly {
                        let _ = obj_keywords
                            .entry(anim_oid)
                            .or_default()
                            .insert(KeywordAbility::Flying);
                        let _ = obj_keyword_names
                            .entry(anim_oid)
                            .or_default()
                            .insert("flying".to_owned());
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle Urza's Saga `{2}` / `{2}, {T}`: create a Construct artifact creature token.
                if (norm_ab == "{2}" || norm_ab.starts_with("{2}, {t}"))
                    && let Some(saga_id) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && p.card_def_id.as_str().eq_ignore_ascii_case("Urza's Saga")
                        })
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != saga_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(lp) = state.permanents.get_mut(&lid) {
                            lp.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(sp) = state.permanents.get_mut(&saga_id) {
                        sp.tapped_state = TapState::Tapped;
                    }
                    let art_n = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|s| s.card_types.contains(&CardType::Artifact))
                        })
                        .count();
                    let pt = i32::try_from(art_n + 1).unwrap_or(1);
                    let tid = ObjectId(next_oid);
                    next_oid = next_oid.saturating_add(1);
                    let _ = obj_names.insert(tid, "Construct".to_owned());
                    let _ = obj_owners.insert(tid, pid);
                    let _ = obj_is_token.insert(tid);
                    ensure_zone(&mut state, ZoneKind::Battlefield, Some(pid)).push_top(tid);
                    let _ = state.permanents.insert(
                        tid,
                        PermanentState {
                            object_id: tid,
                            card_def_id: CardDefId::new("Construct"),
                            controller: pid,
                            owner: pid,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power: pt,
                            toughness: pt,
                            marked_damage: 0,
                            is_creature: true,
                        },
                    );
                    ops_executed += 1;
                    continue;
                }
                // Handle Strionic Resonator `{2}` / `{2}, {T}` copy trigger.
                if (norm_ab == "{2}" || norm_ab.starts_with("{2}, {t}"))
                    && let Some(res_id) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && p.card_def_id
                                    .as_str()
                                    .eq_ignore_ascii_case("Strionic Resonator")
                        })
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.object_id != res_id
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(lp) = state.permanents.get_mut(&lid) {
                            lp.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(rp) = state.permanents.get_mut(&res_id) {
                        rp.tapped_state = TapState::Tapped;
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle Ring of Evos Isle `{2}`: equipped creature gains hexproof until EOT.
                if norm_ab == "{2}"
                    && let Some(ring_id) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.card_def_id
                                    .as_str()
                                    .eq_ignore_ascii_case("Ring of Evos Isle")
                        })
                        .map(|p| p.object_id)
                {
                    let tap_lands: Vec<ObjectId> = state
                        .permanents
                        .values()
                        .filter(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .take(2)
                        .map(|p| p.object_id)
                        .collect();
                    for lid in tap_lands {
                        if let Some(lp) = state.permanents.get_mut(&lid) {
                            lp.tapped_state = TapState::Tapped;
                        }
                    }
                    if let Some(host_id) = attachment_registry.host_of(ring_id) {
                        let _ = obj_keyword_names
                            .entry(host_id)
                            .or_default()
                            .insert("hexproof".to_owned());
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle Circle of Protection `{1}` damage-prevention shield.
                if norm_ab == "{1}"
                    && state.permanents.values().any(|p| {
                        p.controller == pid
                            && p.card_def_id
                                .as_str()
                                .to_ascii_lowercase()
                                .starts_with("circle of protection:")
                    })
                {
                    if let Some(lid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                        })
                        .map(|p| p.object_id)
                        && let Some(lp) = state.permanents.get_mut(&lid)
                    {
                        lp.tapped_state = TapState::Tapped;
                    }
                    let chosen = choice_queue
                        .get_mut(&pid)
                        .and_then(VecDeque::pop_front)
                        .unwrap_or_else(|| "*".to_owned());
                    let _ = cop_shields
                        .entry(pid)
                        .or_default()
                        .insert(chosen.to_ascii_lowercase());
                    ops_executed += 1;
                    continue;
                }
                // Handle `{T}: Attach target Equipment you control to target creature you control.`
                if norm_ab.contains("attach target equipment")
                    && let Some(raw_eq) = target_card.as_deref()
                    && let Some(eq_id) = find_perm_by_alias_or_name(
                        &state,
                        Some(pid),
                        &raw_eq
                            .split('^')
                            .next()
                            .unwrap_or(raw_eq)
                            .trim()
                            .to_ascii_lowercase(),
                    )
                    && let Some(raw_host) = target_queue.get_mut(&pid).and_then(VecDeque::pop_front)
                    && let Some(host_id) = find_perm_by_alias_or_name(
                        &state,
                        Some(pid),
                        &raw_host
                            .split('^')
                            .next()
                            .unwrap_or(&raw_host)
                            .trim()
                            .to_ascii_lowercase(),
                    )
                    && let Some(host_perm) = state.permanents.get(&host_id)
                    && let Some(eq_perm) = state.permanents.get(&eq_id)
                {
                    let ctx = EquipTimingContext {
                        actor: pid,
                        active_player: pid,
                        equipment_controller: eq_perm.controller,
                        sorcery_speed: true,
                        equipment_is_creature: false,
                    };
                    let host_spec = AttachHostSpec {
                        host_id,
                        exists: true,
                        is_creature: host_perm.is_creature,
                        blocked_by_warding: HostBlockReason::None,
                    };
                    let _ =
                        attach_equipment_checked(&mut attachment_registry, eq_id, ctx, host_spec);
                    last_equipment_id = Some(eq_id);
                    ops_executed += 1;
                    continue;
                }
                // Handle real Equipment `Equip` activations via `g155_attachments_daynight_xspells`.
                if norm_ab.starts_with("equip") || norm_ab.contains("equip {") {
                    let mut eff_target = target_card.clone();
                    if eff_target.is_none()
                        && let Some(q) = target_queue.get_mut(&pid).and_then(VecDeque::pop_front)
                    {
                        eff_target = Some(q);
                    }
                    let equip_id = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && norm_ab.contains("equip {")
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        (sp.subtypes.contains("EQUIPMENT")
                                            || sp
                                                .oracle_text
                                                .to_ascii_lowercase()
                                                .contains("equip"))
                                            && sp
                                                .oracle_text
                                                .to_ascii_lowercase()
                                                .contains(&norm_ab)
                                    })
                        })
                        .map(|p| p.object_id)
                        .or_else(|| {
                            last_equipment_id.filter(|id| state.permanents.contains_key(id))
                        })
                        .or_else(|| {
                            state
                                .permanents
                                .values()
                                .find(|p| {
                                    p.controller == pid
                                        && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                            .is_some_and(|sp| {
                                                sp.subtypes.contains("EQUIPMENT")
                                                    || sp
                                                        .oracle_text
                                                        .to_ascii_lowercase()
                                                        .contains("equip")
                                            })
                                })
                                .map(|p| p.object_id)
                        });
                    if let (Some(eq_id), Some(raw_tname)) = (equip_id, eff_target.as_deref())
                        && let Some(host_id) = find_perm_by_alias_or_name(
                            &state,
                            Some(pid),
                            &raw_tname
                                .split('^')
                                .next()
                                .unwrap_or(raw_tname)
                                .trim()
                                .to_ascii_lowercase(),
                        )
                        && let Some(host_perm) = state.permanents.get(&host_id)
                        && let Some(eq_perm) = state.permanents.get(&eq_id)
                    {
                        let eq_oracle_pre =
                            lookup_card_hydrated(eq_perm.card_def_id.as_str(), hydration)
                                .map(|sp| sp.oracle_text.to_ascii_lowercase())
                                .unwrap_or_default();
                        let host_is_legendary =
                            lookup_card_hydrated(host_perm.card_def_id.as_str(), hydration)
                                .is_some_and(|sp| sp.is_legendary);
                        // CR 702.6c / 701.3b: illegal quality/power equip leaves Equipment unmoved.
                        if (norm_ab.contains("equip legendary") && !host_is_legendary)
                            || (eq_oracle_pre.contains("with power 3 or greater")
                                && host_perm.effective_power() < 3)
                        {
                            ops_executed += 1;
                            continue;
                        }
                        let ctx = EquipTimingContext {
                            actor: pid,
                            active_player: pid,
                            equipment_controller: eq_perm.controller,
                            sorcery_speed: true,
                            equipment_is_creature: eq_perm.is_creature
                                && !eq_oracle_pre.contains("reconfigure"),
                        };
                        let host_spec = AttachHostSpec {
                            host_id,
                            exists: true,
                            is_creature: host_perm.is_creature,
                            blocked_by_warding: HostBlockReason::None,
                        };
                        if attach_equipment_checked(&mut attachment_registry, eq_id, ctx, host_spec)
                            .is_ok()
                        {
                            let eq_oracle = state
                                .permanents
                                .get(&eq_id)
                                .and_then(|p| {
                                    lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                })
                                .map(|sp| sp.oracle_text.to_ascii_lowercase())
                                .unwrap_or_default();
                            apply_attachment_grants(
                                eq_id,
                                host_id,
                                &eq_oracle,
                                &mut AttachmentGrantCtx {
                                    state: &mut state,
                                    applied: &mut equipment_applied,
                                    aura_control_original: &mut aura_control_original,
                                    obj_keywords: &mut obj_keywords,
                                    obj_keyword_names: &mut obj_keyword_names,
                                    obj_ext_keywords: &mut obj_ext_keywords,
                                },
                            );
                            last_equipment_id = Some(eq_id);
                            let eq_cost: usize = norm_ab
                                .split("equip {")
                                .nth(1)
                                .or_else(|| eq_oracle.split("equip {").nth(1))
                                .and_then(|s| s.split('}').next())
                                .and_then(|n| n.parse::<usize>().ok())
                                .unwrap_or(0);
                            if eq_cost > 0 {
                                let tap_lands: Vec<ObjectId> = state
                                    .permanents
                                    .values()
                                    .filter(|p| {
                                        p.controller == pid
                                            && p.object_id != eq_id
                                            && p.tapped_state == TapState::Untapped
                                            && hydrated_mana_produced(
                                                p.card_def_id.as_str(),
                                                hydration,
                                            ) > 0
                                    })
                                    .take(eq_cost)
                                    .map(|p| p.object_id)
                                    .collect();
                                for lid in tap_lands {
                                    if let Some(lp) = state.permanents.get_mut(&lid) {
                                        lp.tapped_state = TapState::Tapped;
                                    }
                                }
                            }
                            ops_executed += 1;
                            continue;
                        }
                        // Illegal equip (e.g. creature Equipment CR 301.5c): leave unmoved.
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle `{T}: Target player mills N/a card(s).` (CR 701.13).
                if norm_ab.contains("mills ")
                    && let Some(src_oid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        let lo = sp.oracle_text.to_ascii_lowercase();
                                        lo.contains("mill") || lo.contains("into their graveyard")
                                    })
                        })
                        .map(|p| p.object_id)
                {
                    if let Some(src) = state.permanents.get_mut(&src_oid) {
                        src.tapped_state = TapState::Tapped;
                    }
                    let mill_tp = target_player
                        .map(ExecSeat::to_player_id)
                        .or_else(|| {
                            target_queue
                                .get_mut(&pid)
                                .and_then(VecDeque::pop_front)
                                .and_then(|s| ExecSeat::parse(&s))
                                .map(ExecSeat::to_player_id)
                        })
                        .unwrap_or_else(|| default_opponent(&players, pid));
                    let mill_n = if norm_ab.contains("two") || norm_ab.contains(" 2 ") {
                        2
                    } else if norm_ab.contains("three") || norm_ab.contains(" 3 ") {
                        3
                    } else {
                        1
                    };
                    let lib_id = zone_key(ZoneKind::Library, Some(mill_tp));
                    for _ in 0..mill_n {
                        if let Some(milled) =
                            state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Graveyard, Some(mill_tp))
                                .push_top(milled);
                        }
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle `{T}: ... deals N damage` and `{T}: {this} deals` activated ping abilities.
                let is_ping_pattern = parse_ping_damage(&norm_ab).is_some()
                    || (norm_ab.contains("{t}:") && norm_ab.contains("deals"))
                    || norm_ab.contains("{this} deals")
                    || (norm_ab.contains("deals ") && norm_ab.contains("damage"));
                if is_ping_pattern
                    && let Some((src_oid, oracle_dmg)) = state
                        .permanents
                        .values()
                        .filter_map(|p| {
                            if p.controller != pid || p.tapped_state != TapState::Untapped {
                                return None;
                            }
                            let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
                            let lo = sp.oracle_text.to_ascii_lowercase();
                            if lo.contains("deals ") && lo.contains("damage") {
                                Some((p.object_id, parse_ping_damage(&lo)))
                            } else {
                                None
                            }
                        })
                        .next()
                    && let Some(dmg) = parse_ping_damage(&norm_ab).or(oracle_dmg)
                {
                    if let Some(src) = state.permanents.get_mut(&src_oid) {
                        src.tapped_state = TapState::Tapped;
                    }
                    let mut eff_tc = target_card.clone();
                    let mut eff_tp = target_player.map(ExecSeat::to_player_id);
                    if eff_tc.is_none()
                        && eff_tp.is_none()
                        && let Some(q) = target_queue.get_mut(&pid).and_then(VecDeque::pop_front)
                    {
                        if let Some(seat) = ExecSeat::parse(&q) {
                            eff_tp = Some(seat.to_player_id());
                        } else {
                            eff_tc = Some(q);
                        }
                    }
                    if let Some(raw_tname) = eff_tc.as_deref()
                        && let Some(toid) = {
                            let clean = raw_tname
                                .split('^')
                                .next()
                                .unwrap_or(raw_tname)
                                .trim()
                                .to_ascii_lowercase();
                            find_perm_by_alias_or_name(
                                &state,
                                Some(eff_tp.unwrap_or_else(|| default_opponent(&players, pid))),
                                &clean,
                            )
                            .or_else(|| find_perm_by_alias_or_name(&state, Some(pid), &clean))
                            .or_else(|| find_perm_by_alias_or_name(&state, None, &clean))
                        }
                        && let Some(tperm) = state.permanents.get_mut(&toid)
                    {
                        tperm.marked_damage = tperm.marked_damage.saturating_add(dmg);
                    } else if let Some(tp) = eff_tp
                        && let Some(ps) = state.players.get_mut(&tp)
                    {
                        ps.life = ps
                            .life
                            .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                    }
                    let _ = ab_alias;
                    let actions = state.check_state_based_actions();
                    state.apply_sba(&actions);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                // Handle Foretell special action (CR 702.143): exile card from hand face-down for {2}.
                if norm_ab.starts_with("foretell") {
                    let hand_id = zone_key(ZoneKind::Hand, Some(pid));
                    let has_dream_devourer = state.permanents.values().any(|p| {
                        p.controller == pid
                            && p.card_def_id
                                .as_str()
                                .eq_ignore_ascii_case("Dream Devourer")
                    });
                    let pref = choice_queue.get_mut(&pid).and_then(VecDeque::pop_front);
                    let f_oid = pref
                        .as_deref()
                        .and_then(|nm| {
                            let nlo = nm.to_ascii_lowercase();
                            state.zones.get(&hand_id).and_then(|z| {
                                z.objects().iter().copied().find(|oid| {
                                    obj_names
                                        .get(oid)
                                        .is_some_and(|on| card_name_matches_filter(on, &nlo))
                                })
                            })
                        })
                        .or_else(|| {
                            state.zones.get(&hand_id).and_then(|z| {
                                z.objects().iter().copied().find(|oid| {
                                    has_dream_devourer
                                        || obj_names.get(oid).is_some_and(|on| {
                                            lookup_card_hydrated(on, hydration).is_some_and(|sp| {
                                                sp.oracle_text
                                                    .to_ascii_lowercase()
                                                    .contains("foretell")
                                            })
                                        })
                                })
                            })
                        })
                        .or_else(|| {
                            state
                                .zones
                                .get(&hand_id)
                                .and_then(|z| z.objects().first().copied())
                        });
                    if let Some(oid) = f_oid {
                        let tap_lands: Vec<ObjectId> = state
                            .permanents
                            .values()
                            .filter(|p| {
                                p.controller == pid
                                    && p.tapped_state == TapState::Untapped
                                    && hydrated_mana_produced(p.card_def_id.as_str(), hydration) > 0
                            })
                            .take(2)
                            .map(|p| p.object_id)
                            .collect();
                        for lid in tap_lands {
                            if let Some(lp) = state.permanents.get_mut(&lid) {
                                lp.tapped_state = TapState::Tapped;
                            }
                        }
                        if let Some(h) = state.zones.get_mut(&hand_id) {
                            let _ = h.remove(oid);
                        }
                        ensure_zone(&mut state, ZoneKind::Exile, None).push_top(oid);
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle Flashback activations from controller's graveyard (CR 702.34a).
                if norm_ab.starts_with("flashback") || norm_ab.contains("flashback {") {
                    let gy_id = zone_key(ZoneKind::Graveyard, Some(pid));
                    let found_gy = state.zones.get(&gy_id).and_then(|z| {
                        z.objects()
                            .iter()
                            .copied()
                            .find(|oid| {
                                obj_names.get(oid).is_some_and(|nm| {
                                    lookup_card_hydrated(nm, hydration).is_some_and(|sp| {
                                        sp.is_instant_or_sorcery()
                                            && (sp
                                                .oracle_text
                                                .to_ascii_lowercase()
                                                .contains("flashback")
                                                || flashback_granted.contains(oid))
                                    })
                                })
                            })
                            .or_else(|| {
                                z.objects()
                                    .iter()
                                    .copied()
                                    .find(|oid| flashback_granted.contains(oid))
                            })
                    });
                    if let Some(gy_oid) = found_gy
                        && let Some(cname) = obj_names.get(&gy_oid).cloned()
                        && let Some(sp) = lookup_card_hydrated(&cname, hydration)
                    {
                        let _ = flashback_granted.remove(&gy_oid);
                        if let Some(gy) = state.zones.get_mut(&gy_id) {
                            let _ = gy.remove(gy_oid);
                        }
                        ensure_zone(&mut state, ZoneKind::Exile, None).push_top(gy_oid);
                        let opp = target_player
                            .map(ExecSeat::to_player_id)
                            .unwrap_or_else(|| default_opponent(&players, pid));
                        let eff_tc = target_card
                            .clone()
                            .or_else(|| target_queue.get_mut(&pid).and_then(VecDeque::pop_front));
                        let fb_or_pre = sp.oracle_text.to_ascii_lowercase();
                        // Reanimation flashback spells (e.g. Unburial Rites).
                        if fb_or_pre.contains("from your graveyard to the battlefield")
                            && let Some(reanim_oid) = eff_tc
                                .as_deref()
                                .and_then(|nm| {
                                    let clean = nm
                                        .split('^')
                                        .next()
                                        .unwrap_or(nm)
                                        .trim()
                                        .to_ascii_lowercase();
                                    state.zones.get(&gy_id).and_then(|z| {
                                        z.objects().iter().copied().find(|oid| {
                                            obj_names.get(oid).is_some_and(|on| {
                                                card_name_matches_filter(on, &clean)
                                            })
                                        })
                                    })
                                })
                                .or_else(|| {
                                    state.zones.get(&gy_id).and_then(|z| {
                                        z.objects().iter().copied().find(|oid| {
                                            obj_names.get(oid).is_some_and(|on| {
                                                lookup_card_hydrated(on, hydration)
                                                    .is_some_and(|cs| cs.is_creature())
                                            })
                                        })
                                    })
                                })
                            && let Some(rc_name) = obj_names.get(&reanim_oid).cloned()
                            && let Some(rc_spec) = lookup_card_hydrated(&rc_name, hydration)
                        {
                            if let Some(gy) = state.zones.get_mut(&gy_id) {
                                let _ = gy.remove(reanim_oid);
                            }
                            ensure_zone(&mut state, ZoneKind::Battlefield, Some(pid))
                                .push_top(reanim_oid);
                            let _ = obj_keywords
                                .insert(reanim_oid, rc_spec.keywords.iter().copied().collect());
                            let _ =
                                obj_keyword_names.insert(reanim_oid, rc_spec.keyword_names.clone());
                            let _ = state.permanents.insert(
                                reanim_oid,
                                PermanentState {
                                    object_id: reanim_oid,
                                    card_def_id: CardDefId::new(&rc_name),
                                    controller: pid,
                                    owner: pid,
                                    tapped_state: TapState::Untapped,
                                    counters: BTreeMap::new(),
                                    power: rc_spec.power,
                                    toughness: rc_spec.toughness,
                                    marked_damage: 0,
                                    is_creature: rc_spec.is_creature(),
                                },
                            );
                            ops_executed += 1;
                            continue;
                        }
                        let target_perm = eff_tc.as_deref().and_then(|nm| {
                            let clean = nm
                                .split('^')
                                .next()
                                .unwrap_or(nm)
                                .trim()
                                .to_ascii_lowercase();
                            find_perm_by_alias_or_name(&state, Some(opp), &clean)
                                .or_else(|| find_perm_by_alias_or_name(&state, Some(pid), &clean))
                                .or_else(|| find_perm_by_alias_or_name(&state, None, &clean))
                        });
                        let ir_target = target_perm.map_or_else(
                            || IrTargetRef::Player(u8::try_from(opp.0).unwrap_or(0)),
                            |oid| IrTargetRef::Permanent(oid.0),
                        );
                        let (_rep, receipt) =
                            execute_oracle_text_ir(&sp.oracle_text, &mut ir_ctx, ir_target);
                        for ev in &receipt.events {
                            match ev {
                                IrExecutionEvent::Damaged { amount, target } => match target {
                                    IrTargetRef::Permanent(_) => {
                                        if let Some(oid) = target_perm
                                            && let Some(perm) = state.permanents.get_mut(&oid)
                                        {
                                            perm.marked_damage =
                                                perm.marked_damage.saturating_add(*amount);
                                        }
                                    }
                                    IrTargetRef::Player(_) => {
                                        if let Some(ps) = state.players.get_mut(&opp) {
                                            ps.life = ps.life.saturating_sub(
                                                i32::try_from(*amount).unwrap_or(i32::MAX),
                                            );
                                        }
                                    }
                                    _ => {}
                                },
                                IrExecutionEvent::LostLife { amount } => {
                                    if let Some(ps) = state.players.get_mut(&opp) {
                                        ps.life = ps.life.saturating_sub(
                                            i32::try_from(*amount).unwrap_or(i32::MAX),
                                        );
                                    }
                                }
                                IrExecutionEvent::Destroyed { all: false, .. } => {
                                    if let Some(oid) = target_perm {
                                        move_perm_to_zone(
                                            &mut state,
                                            oid,
                                            ZoneKind::Graveyard,
                                            None,
                                        );
                                    }
                                }
                                IrExecutionEvent::ModifiedPt {
                                    power_delta,
                                    toughness_delta,
                                    ..
                                } => {
                                    if let Some(oid) = target_perm
                                        && let Some(perm) = state.permanents.get_mut(&oid)
                                    {
                                        perm.power = perm.power.saturating_add(*power_delta);
                                        perm.toughness =
                                            perm.toughness.saturating_add(*toughness_delta);
                                    }
                                }
                                IrExecutionEvent::DrewCards { count } => {
                                    let lib_id = zone_key(ZoneKind::Library, Some(pid));
                                    for _ in 0..*count {
                                        if let Some(drawn) = state
                                            .zones
                                            .get_mut(&lib_id)
                                            .and_then(ZoneContents::pop_top)
                                        {
                                            ensure_zone(&mut state, ZoneKind::Hand, Some(pid))
                                                .push_top(drawn);
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                        let token_specs =
                            parse_token_creations(&sp.oracle_text.to_ascii_lowercase());
                        if !token_specs.is_empty() {
                            spawn_tokens(
                                &token_specs,
                                pid,
                                &mut TokenSpawnCtx {
                                    next_oid: &mut next_oid,
                                    state: &mut state,
                                    obj_names: &mut obj_names,
                                    obj_owners: &mut obj_owners,
                                    obj_is_token: &mut obj_is_token,
                                    obj_keywords: &mut obj_keywords,
                                    obj_keyword_names: &mut obj_keyword_names,
                                    obj_ext_keywords: &mut obj_ext_keywords,
                                },
                            );
                        }
                        let fb_or = sp.oracle_text.to_ascii_lowercase();
                        if !receipt
                            .events
                            .iter()
                            .any(|e| matches!(e, IrExecutionEvent::ModifiedPt { .. }))
                            && let Some(oid) = target_perm
                            && let Some(rest) = fb_or.split("gets +").nth(1)
                            && let Some((p_s, t_rest)) = rest.split_once("/+")
                            && let Ok(pd) = p_s.parse::<i32>()
                            && let Some(t_tok) = t_rest.split_whitespace().next()
                            && let Ok(td) = t_tok.trim_end_matches('.').parse::<i32>()
                            && let Some(perm) = state.permanents.get_mut(&oid)
                        {
                            perm.power = perm.power.saturating_add(pd);
                            perm.toughness = perm.toughness.saturating_add(td);
                        }
                        if let Some(oid) = target_perm {
                            for (phrase, kw, key) in [
                                ("gains trample", KeywordAbility::Trample, "trample"),
                                ("gains flying", KeywordAbility::Flying, "flying"),
                                ("gains haste", KeywordAbility::Haste, "haste"),
                                ("gains lifelink", KeywordAbility::Lifelink, "lifelink"),
                                ("gains deathtouch", KeywordAbility::Deathtouch, "deathtouch"),
                                ("gains vigilance", KeywordAbility::Vigilance, "vigilance"),
                                (
                                    "gains first strike",
                                    KeywordAbility::FirstStrike,
                                    "firststrike",
                                ),
                            ] {
                                if fb_or.contains(phrase) {
                                    let _ = obj_keywords.entry(oid).or_default().insert(kw);
                                    let _ = obj_keyword_names
                                        .entry(oid)
                                        .or_default()
                                        .insert(key.to_owned());
                                }
                            }
                        }
                        let sba = state.check_state_based_actions();
                        state.apply_sba(&sba);
                        cleanup_detached_auras(&mut state, &mut aura_hosts);
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle `Sacrifice ...` and `{T}, Sacrifice ...` activated abilities when a matching permanent exists.
                if norm_ab.starts_with("sacrifice")
                    || norm_ab.starts_with("{t}, sacrifice")
                    || norm_ab.contains(", sacrifice")
                {
                    let sac_target = target_card
                        .as_deref()
                        .and_then(|nm| find_perm_by_name(&state, pid, nm))
                        .or_else(|| {
                            choice_queue
                                .get_mut(&pid)
                                .and_then(VecDeque::pop_front)
                                .and_then(|nm| find_perm_by_name(&state, pid, &nm))
                        })
                        .or_else(|| {
                            if norm_ab.contains("creature") {
                                state
                                    .permanents
                                    .values()
                                    .find(|p| p.controller == pid && p.is_creature)
                                    .map(|p| p.object_id)
                            } else if norm_ab.contains("artifact") {
                                state
                                    .permanents
                                    .values()
                                    .find(|p| {
                                        p.controller == pid
                                            && lookup_card_hydrated(
                                                p.card_def_id.as_str(),
                                                hydration,
                                            )
                                            .is_some_and(|sp| {
                                                sp.card_types.contains(&CardType::Artifact)
                                            })
                                    })
                                    .map(|p| p.object_id)
                            } else if norm_ab.contains("land") {
                                state
                                    .permanents
                                    .values()
                                    .find(|p| {
                                        p.controller == pid
                                            && lookup_card_hydrated(
                                                p.card_def_id.as_str(),
                                                hydration,
                                            )
                                            .is_some_and(|sp| sp.is_land())
                                    })
                                    .map(|p| p.object_id)
                            } else if norm_ab.contains("enchantment") {
                                state
                                    .permanents
                                    .values()
                                    .find(|p| {
                                        p.controller == pid
                                            && lookup_card_hydrated(
                                                p.card_def_id.as_str(),
                                                hydration,
                                            )
                                            .is_some_and(|sp| {
                                                sp.card_types.contains(&CardType::Enchantment)
                                            })
                                    })
                                    .map(|p| p.object_id)
                            } else if norm_ab.contains("token") {
                                state
                                    .permanents
                                    .values()
                                    .find(|p| {
                                        p.controller == pid && obj_is_token.contains(&p.object_id)
                                    })
                                    .map(|p| p.object_id)
                            } else {
                                state
                                    .permanents
                                    .values()
                                    .find(|p| {
                                        p.controller == pid
                                            && lookup_card_hydrated(
                                                p.card_def_id.as_str(),
                                                hydration,
                                            )
                                            .is_some_and(|sp| {
                                                sp.oracle_text
                                                    .to_ascii_lowercase()
                                                    .contains("sacrifice")
                                            })
                                    })
                                    .map(|p| p.object_id)
                            }
                        });
                    if let Some(soid) = sac_target {
                        let sac_mana = state.permanents.get(&soid).map_or(0, |p| {
                            hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                        });
                        let sac_oracle = state
                            .permanents
                            .get(&soid)
                            .and_then(|p| lookup_card_hydrated(p.card_def_id.as_str(), hydration))
                            .map(|sp| sp.oracle_text.to_ascii_lowercase())
                            .unwrap_or_default();
                        move_perm_to_zone(&mut state, soid, ZoneKind::Graveyard, None);
                        cleanup_detached_auras(&mut state, &mut aura_hosts);
                        if sac_mana > 0 || sac_oracle.contains("add ") {
                            let amt = sac_mana.max(1);
                            let entry = mana_pool.entry(pid).or_insert(0);
                            *entry = entry.saturating_add(amt);
                            if let Some(ps) = state.players.get_mut(&pid) {
                                ps.mana_pool.add(ManaUnit::Colorless, amt);
                            }
                        }
                        // Dies trigger handling for sacrificed permanents.
                        if sac_oracle.contains("dies,") {
                            if let Some(dmg) = parse_ping_damage(&sac_oracle) {
                                let tgt = target_queue.get_mut(&pid).and_then(VecDeque::pop_front);
                                if let Some(tp) = tgt
                                    .as_deref()
                                    .and_then(ExecSeat::parse)
                                    .map(ExecSeat::to_player_id)
                                    .or(target_player.map(ExecSeat::to_player_id))
                                    && let Some(ps) = state.players.get_mut(&tp)
                                {
                                    ps.life = ps
                                        .life
                                        .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                                } else if let Some(tname) = tgt.as_deref()
                                    && let Some(toid) = find_perm_by_name(
                                        &state,
                                        default_opponent(&players, pid),
                                        tname,
                                    )
                                    .or_else(|| find_perm_by_name(&state, pid, tname))
                                    && let Some(tperm) = state.permanents.get_mut(&toid)
                                {
                                    tperm.marked_damage = tperm.marked_damage.saturating_add(dmg);
                                }
                                let sba = state.check_state_based_actions();
                                state.apply_sba(&sba);
                                cleanup_detached_auras(&mut state, &mut aura_hosts);
                            }
                            if sac_oracle.contains("draw a card")
                                && let Some(drawn) = state
                                    .zones
                                    .get_mut(&zone_key(ZoneKind::Library, Some(pid)))
                                    .and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                            }
                            let token_specs = parse_token_creations(&sac_oracle);
                            if !token_specs.is_empty() {
                                spawn_tokens(
                                    &token_specs,
                                    pid,
                                    &mut TokenSpawnCtx {
                                        next_oid: &mut next_oid,
                                        state: &mut state,
                                        obj_names: &mut obj_names,
                                        obj_owners: &mut obj_owners,
                                        obj_is_token: &mut obj_is_token,
                                        obj_keywords: &mut obj_keywords,
                                        obj_keyword_names: &mut obj_keyword_names,
                                        obj_ext_keywords: &mut obj_ext_keywords,
                                    },
                                );
                            }
                        }
                        if (sac_oracle.contains("draw a card") || norm_ab.contains("draw a card"))
                            && let Some(drawn) = state
                                .zones
                                .get_mut(&zone_key(ZoneKind::Library, Some(pid)))
                                .and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                        }
                        if (sac_oracle.contains("gain 3 life") || norm_ab.contains("gain 3 life"))
                            && let Some(ps) = state.players.get_mut(&pid)
                        {
                            ps.life = ps.life.saturating_add(3);
                        } else if (sac_oracle.contains("gain 2 life")
                            || norm_ab.contains("gain 2 life"))
                            && let Some(ps) = state.players.get_mut(&pid)
                        {
                            ps.life = ps.life.saturating_add(2);
                        } else if (sac_oracle.contains("gain 1 life")
                            || norm_ab.contains("gain 1 life"))
                            && let Some(ps) = state.players.get_mut(&pid)
                        {
                            ps.life = ps.life.saturating_add(1);
                        }
                        if sac_oracle.contains("target player loses 1 life")
                            || norm_ab.contains("target player loses 1 life")
                        {
                            let opp = target_player
                                .map(ExecSeat::to_player_id)
                                .unwrap_or_else(|| default_opponent(&players, pid));
                            if let Some(ps) = state.players.get_mut(&opp) {
                                ps.life = ps.life.saturating_sub(1);
                            }
                        }
                        if (sac_oracle.contains("gets +2/+2") || norm_ab.contains("gets +2/+2"))
                            && let Some(pump_id) = state
                                .permanents
                                .values()
                                .find(|p| {
                                    p.controller == pid
                                        && p.is_creature
                                        && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                            .is_some_and(|sp| {
                                                sp.oracle_text
                                                    .to_ascii_lowercase()
                                                    .contains("gets +2/+2")
                                            })
                                })
                                .map(|p| p.object_id)
                            && let Some(pp) = state.permanents.get_mut(&pump_id)
                        {
                            pp.power = pp.power.saturating_add(2);
                            pp.toughness = pp.toughness.saturating_add(2);
                        }
                        if sac_oracle.contains("become the monarch")
                            || norm_ab.contains("become the monarch")
                        {
                            monarch = Some(pid);
                        }
                        if let Some(outlet_id) = state
                            .permanents
                            .values()
                            .find(|p| {
                                p.controller == pid
                                    && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_some_and(|sp| {
                                            sp.oracle_text
                                                .to_ascii_lowercase()
                                                .contains("put a +1/+1 counter on ")
                                        })
                            })
                            .map(|p| p.object_id)
                            && let Some(outlet) = state.permanents.get_mut(&outlet_id)
                        {
                            let entry = outlet
                                .counters
                                .entry(CounterKind::PlusOnePlusOne)
                                .or_insert(0);
                            *entry = entry.saturating_add(1);
                        }
                        let actions = state.check_state_based_actions();
                        state.apply_sba(&actions);
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle Planeswalker loyalty activations (`+N:`, `-N:`, `0:`) per CR 306 & CR 704.5i.
                if let Some(delta) = parse_loyalty_delta(&norm_ab)
                    && let Some(pw_oid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        sp.card_types.contains(&CardType::Planeswalker)
                                    })
                        })
                        .map(|p| p.object_id)
                {
                    let cur = state
                        .permanents
                        .get(&pw_oid)
                        .and_then(|p| p.counters.get(&CounterKind::Loyalty))
                        .copied()
                        .unwrap_or(0);
                    if delta < 0 {
                        let cost = delta.unsigned_abs();
                        if cur < cost {
                            return unsupported_result(
                                file_label,
                                test_id,
                                "insufficient_loyalty".to_owned(),
                                ops_executed,
                            );
                        }
                        let next = cur - cost;
                        if next == 0 {
                            if let Some(pw) = state.permanents.get_mut(&pw_oid) {
                                let _ = pw.counters.remove(&CounterKind::Loyalty);
                            }
                            move_perm_to_zone(&mut state, pw_oid, ZoneKind::Graveyard, None);
                        } else if let Some(pw) = state.permanents.get_mut(&pw_oid) {
                            let _ = pw.counters.insert(CounterKind::Loyalty, next);
                        }
                    } else if delta > 0 {
                        let gain = u32::try_from(delta).unwrap_or(0);
                        if let Some(pw) = state.permanents.get_mut(&pw_oid) {
                            let _ = pw
                                .counters
                                .insert(CounterKind::Loyalty, cur.saturating_add(gain));
                        }
                    }
                    let pw_oracle = state
                        .permanents
                        .get(&pw_oid)
                        .and_then(|p| lookup_card_hydrated(p.card_def_id.as_str(), hydration))
                        .map(|sp| sp.oracle_text.clone())
                        .unwrap_or_default();
                    let matched_loyalty_line = find_loyalty_oracle_line(&pw_oracle, delta);
                    let eff_loyalty_text = matched_loyalty_line
                        .as_deref()
                        .unwrap_or(norm_ab.as_str())
                        .to_owned();
                    let opp = target_player
                        .map(ExecSeat::to_player_id)
                        .unwrap_or_else(|| default_opponent(&players, pid));
                    let eff_tc = target_card
                        .clone()
                        .or_else(|| target_queue.get_mut(&pid).and_then(VecDeque::pop_front));
                    let eff_toid = eff_tc.as_deref().and_then(|tname| {
                        let clean = tname
                            .split('^')
                            .next()
                            .unwrap_or(tname)
                            .trim()
                            .to_ascii_lowercase();
                        find_perm_by_alias_or_name(&state, Some(opp), &clean)
                            .or_else(|| find_perm_by_alias_or_name(&state, Some(pid), &clean))
                    });
                    if eff_loyalty_text.contains("you get an emblem") {
                        let eid = ObjectId(next_oid);
                        next_oid = next_oid.saturating_add(1);
                        let _ = emblem_registry.push_effect(
                            eid,
                            pid,
                            "Loyalty Emblem".to_owned(),
                            ability_text.clone(),
                            EmblemEffectKind::StaticCostReduction { generic: 0 },
                        );
                        emblem_names
                            .entry(pid)
                            .or_default()
                            .push("Loyalty Emblem".to_owned());
                    }
                    if let Some(draw_n) = parse_draw_count(&eff_loyalty_text) {
                        let lib_id = zone_key(ZoneKind::Library, Some(pid));
                        for _ in 0..draw_n {
                            if let Some(drawn) =
                                state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                            }
                        }
                    }
                    if let Some(gain) = parse_gain_life(&eff_loyalty_text)
                        && let Some(ps) = state.players.get_mut(&pid)
                    {
                        ps.life = ps.life.saturating_add(gain);
                    }
                    if let Some(loss) = parse_lose_life(&eff_loyalty_text) {
                        if eff_loyalty_text.contains("each opponent loses") {
                            for &p in &players {
                                if p != pid
                                    && let Some(ps) = state.players.get_mut(&p)
                                {
                                    ps.life = ps.life.saturating_sub(loss);
                                }
                            }
                        } else if eff_loyalty_text.contains("you lose")
                            && let Some(ps) = state.players.get_mut(&pid)
                        {
                            ps.life = ps.life.saturating_sub(loss);
                        } else if let Some(ps) = state.players.get_mut(&opp) {
                            ps.life = ps.life.saturating_sub(loss);
                        }
                    }
                    if eff_loyalty_text.contains("destroy target")
                        && let Some(toid) = eff_toid
                    {
                        move_perm_to_zone(&mut state, toid, ZoneKind::Graveyard, None);
                    } else if eff_loyalty_text.contains("exile target")
                        && let Some(toid) = eff_toid
                    {
                        move_perm_to_zone(&mut state, toid, ZoneKind::Exile, None);
                    }
                    if let Some(dmg) = parse_ping_damage(&eff_loyalty_text) {
                        if let Some(toid) = eff_toid
                            && let Some(tperm) = state.permanents.get_mut(&toid)
                        {
                            tperm.marked_damage = tperm.marked_damage.saturating_add(dmg);
                        } else if (target_player.is_some()
                            || eff_loyalty_text.contains("opponent")
                            || eff_loyalty_text.contains("any target"))
                            && let Some(ps) = state.players.get_mut(&opp)
                        {
                            ps.life = ps
                                .life
                                .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                        }
                    }
                    if let Some(rest) = eff_loyalty_text.split("put ").nth(1) {
                        let mut toks = rest.split_whitespace();
                        if let (Some(n_tok), Some("+1/+1")) = (toks.next(), toks.next())
                            && let Some(n) = parse_word_count(n_tok)
                                .and_then(|v| u32::try_from(v).ok())
                                .filter(|&v| v > 0 && v <= 20)
                            && let Some(toid) = eff_toid
                            && let Some(tperm) = state.permanents.get_mut(&toid)
                        {
                            let c = tperm
                                .counters
                                .entry(CounterKind::PlusOnePlusOne)
                                .or_insert(0);
                            *c = c.saturating_add(n);
                        }
                    }
                    let token_specs = parse_activated_token_creations(&eff_loyalty_text);
                    if !token_specs.is_empty() {
                        spawn_tokens(
                            &token_specs,
                            pid,
                            &mut TokenSpawnCtx {
                                next_oid: &mut next_oid,
                                state: &mut state,
                                obj_names: &mut obj_names,
                                obj_owners: &mut obj_owners,
                                obj_is_token: &mut obj_is_token,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                            },
                        );
                    }
                    let actions = state.check_state_based_actions();
                    state.apply_sba(&actions);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                if (custom_damage_effects.contains_key(&pid)
                    || norm_ab.starts_with("target damage"))
                    && (norm_ab.contains("target damage") || norm_ab.contains("damage target"))
                {
                    let dmg = custom_damage_effects.get(&pid).copied().unwrap_or(1);
                    let mut eff_tc = target_card.clone();
                    let mut eff_tp = target_player.map(ExecSeat::to_player_id);
                    if eff_tc.is_none()
                        && eff_tp.is_none()
                        && let Some(q) = target_queue.get_mut(&pid).and_then(VecDeque::pop_front)
                    {
                        if let Some(seat) = ExecSeat::parse(&q) {
                            eff_tp = Some(seat.to_player_id());
                        } else {
                            eff_tc = Some(q);
                        }
                    }
                    if let Some(tname) = eff_tc.as_deref() {
                        let clean_t = tname.split('^').next().unwrap_or(tname).trim();
                        let norm_t = clean_t.to_ascii_lowercase();
                        if let Some(oid) = state
                            .permanents
                            .values()
                            .find(|p| card_name_matches_filter(p.card_def_id.as_str(), &norm_t))
                            .map(|p| p.object_id)
                            && let Some(perm) = state.permanents.get_mut(&oid)
                        {
                            perm.marked_damage = perm.marked_damage.saturating_add(dmg);
                            let actions = state.check_state_based_actions();
                            state.apply_sba(&actions);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            ops_executed += 1;
                            continue;
                        }
                    } else if let Some(tp) = eff_tp
                        && let Some(ps) = state.players.get_mut(&tp)
                    {
                        ps.life = ps
                            .life
                            .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle Vehicle `Crew N` (CR 702.122): tap untapped creatures with total power >= N to animate.
                if let Some(crew_rest) = norm_ab.strip_prefix("crew ")
                    && let Ok(req_pow) = crew_rest
                        .split_whitespace()
                        .next()
                        .unwrap_or("")
                        .parse::<i32>()
                    && let Some(veh_oid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        sp.subtypes.contains("VEHICLE")
                                            || sp.oracle_text.to_ascii_lowercase().contains("crew ")
                                    })
                        })
                        .map(|p| p.object_id)
                {
                    let mut crew_ids = Vec::new();
                    let mut total_pow = 0i32;
                    for p in state.permanents.values() {
                        if p.controller == pid
                            && p.object_id != veh_oid
                            && p.is_creature
                            && p.tapped_state == TapState::Untapped
                        {
                            crew_ids.push(p.object_id);
                            total_pow = total_pow.saturating_add(p.effective_power().max(0));
                            if total_pow >= req_pow {
                                break;
                            }
                        }
                    }
                    if total_pow >= req_pow {
                        for cid in crew_ids {
                            if let Some(cp) = state.permanents.get_mut(&cid) {
                                cp.tapped_state = TapState::Tapped;
                            }
                        }
                        if let Some(vp) = state.permanents.get_mut(&veh_oid) {
                            vp.is_creature = true;
                        }
                        ops_executed += 1;
                        continue;
                    }
                }
                // Handle Edge of Eternities `Station` activated ability (tap another creature, add Charge counters = power).
                if norm_ab.starts_with("station")
                    && let Some(host_oid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        sp.oracle_text.to_ascii_lowercase().contains("station")
                                    })
                        })
                        .map(|p| p.object_id)
                    && let Some(crew_oid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.object_id != host_oid
                                && p.is_creature
                                && p.tapped_state == TapState::Untapped
                        })
                        .map(|p| p.object_id)
                {
                    let pwr = state.permanents.get(&crew_oid).map_or(0, |p| {
                        u32::try_from(p.effective_power().max(0)).unwrap_or(0)
                    });
                    if let Some(cp) = state.permanents.get_mut(&crew_oid) {
                        cp.tapped_state = TapState::Tapped;
                    }
                    if let Some(hp) = state.permanents.get_mut(&host_oid) {
                        let entry = hp.counters.entry(CounterKind::Charge).or_insert(0);
                        *entry = entry.saturating_add(pwr);
                    }
                    ops_executed += 1;
                    continue;
                }
                // Handle custom blink (`addCustomEffect_TargetBlink`) per CR 400.7.
                if custom_blink_effects.contains(&pid) && norm_ab.contains("target blink") {
                    let mut eff_target = target_card.clone();
                    if eff_target.is_none()
                        && let Some(q) = target_queue.get_mut(&pid).and_then(VecDeque::pop_front)
                    {
                        eff_target = Some(q);
                    }
                    if let Some(tname) = eff_target.as_deref() {
                        let clean_t = tname
                            .split('^')
                            .next()
                            .unwrap_or(tname)
                            .trim()
                            .to_ascii_lowercase();
                        if let Some(old_oid) = find_perm_by_alias_or_name(&state, None, &clean_t)
                            && let Some(old_perm) = state.permanents.get(&old_oid).cloned()
                        {
                            let owner = obj_owners.get(&old_oid).copied().unwrap_or(old_perm.owner);
                            let card_name = old_perm.card_def_id.as_str().to_owned();
                            move_perm_to_zone(&mut state, old_oid, ZoneKind::Exile, None);
                            let _ = state
                                .zones
                                .get_mut(&zone_key(ZoneKind::Exile, None))
                                .map(|z| z.remove(old_oid));
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            let _ = attachment_registry.unattach(old_oid);
                            let _ = equipment_applied.remove(&old_oid);
                            let new_oid = ObjectId(next_oid);
                            next_oid = next_oid.saturating_add(1);
                            let _ = obj_names.insert(new_oid, card_name.clone());
                            let _ = obj_owners.insert(new_oid, owner);
                            let spec_opt = lookup_card_hydrated(&card_name, hydration);
                            let (is_c, pow, tough) = spec_opt.as_deref().map_or(
                                (old_perm.is_creature, old_perm.power, old_perm.toughness),
                                |sp| {
                                    let _ = obj_keywords
                                        .insert(new_oid, sp.keywords.iter().copied().collect());
                                    let _ =
                                        obj_keyword_names.insert(new_oid, sp.keyword_names.clone());
                                    let _ = obj_ext_keywords.insert(new_oid, sp.ext_keywords);
                                    (sp.is_creature(), sp.power, sp.toughness)
                                },
                            );
                            ensure_zone(&mut state, ZoneKind::Battlefield, Some(owner))
                                .push_top(new_oid);
                            let _ = state.permanents.insert(
                                new_oid,
                                PermanentState {
                                    object_id: new_oid,
                                    card_def_id: CardDefId::new(&card_name),
                                    controller: owner,
                                    owner,
                                    tapped_state: TapState::Untapped,
                                    counters: BTreeMap::new(),
                                    power: pow,
                                    toughness: tough,
                                    marked_damage: 0,
                                    is_creature: is_c,
                                },
                            );
                            ops_executed += 1;
                            continue;
                        }
                    }
                }
                // Handle custom destroy / `: destroy target` (matching alias-prefixed targets too).
                if (custom_destroy_effects.contains(&pid)
                    || norm_ab.starts_with("target destroy")
                    || norm_ab.contains(": destroy target"))
                    && (norm_ab.contains("target destroy") || norm_ab.contains("destroy target"))
                {
                    let mut eff_target = target_card.clone();
                    if eff_target.is_none()
                        && target_player.is_none()
                        && let Some(q) = target_queue.get_mut(&pid).and_then(VecDeque::pop_front)
                    {
                        eff_target = Some(q);
                    }
                    let src_destroy = if norm_ab.contains(": destroy target") {
                        state
                            .permanents
                            .values()
                            .find(|p| {
                                p.controller == pid
                                    && (!norm_ab.contains("{t}")
                                        || p.tapped_state == TapState::Untapped)
                                    && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_some_and(|sp| {
                                            sp.oracle_text
                                                .to_ascii_lowercase()
                                                .contains("destroy target")
                                        })
                            })
                            .map(|p| p.object_id)
                    } else {
                        None
                    };
                    if let Some(tname) = eff_target.as_deref() {
                        let clean_t = tname.split('^').next().unwrap_or(tname).trim();
                        let norm_t = clean_t.to_ascii_lowercase();
                        let req_tapped = norm_ab.contains("tapped creature");
                        if let Some(oid) =
                            find_perm_by_alias_or_name(&state, None, &norm_t).filter(|id| {
                                !req_tapped
                                    || state
                                        .permanents
                                        .get(id)
                                        .is_some_and(|p| p.tapped_state == TapState::Tapped)
                            })
                        {
                            if let Some(sid) = src_destroy {
                                if norm_ab.contains("sacrifice {this}") {
                                    move_perm_to_zone(&mut state, sid, ZoneKind::Graveyard, None);
                                } else if norm_ab.contains("{t}")
                                    && let Some(sp) = state.permanents.get_mut(&sid)
                                {
                                    sp.tapped_state = TapState::Tapped;
                                }
                            }
                            if let Some((ab_cost, ab_cols)) =
                                parse_leading_ability_mana_cost(&norm_ab)
                                && ab_cost > 0
                            {
                                pay_spell_mana_pool_first(
                                    pid,
                                    ab_cost,
                                    ab_cols,
                                    &mut state,
                                    &mut mana_pool,
                                    hydration,
                                );
                            }
                            ops_executed += 1;
                            move_perm_to_zone(&mut state, oid, ZoneKind::Graveyard, None);
                            let actions = state.check_state_based_actions();
                            state.apply_sba(&actions);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            continue;
                        }
                    }
                }
                // Generic modeled activated-ability clauses: `: untap`, `: draw`, `: gain N life`.
                if norm_ab.contains(": untap") {
                    let t_opt = target_card.as_deref().and_then(|tname| {
                        find_perm_by_name(&state, pid, tname).or_else(|| {
                            find_perm_by_name(&state, default_opponent(&players, pid), tname)
                        })
                    });
                    let oid_opt = t_opt.or_else(|| {
                        state
                            .permanents
                            .values()
                            .find(|p| p.controller == pid && p.tapped_state == TapState::Tapped)
                            .map(|p| p.object_id)
                    });
                    if let Some(oid) = oid_opt {
                        if let Some((ab_cost, ab_cols)) = parse_leading_ability_mana_cost(&norm_ab)
                            && ab_cost > 0
                        {
                            pay_spell_mana_pool_first(
                                pid,
                                ab_cost,
                                ab_cols,
                                &mut state,
                                &mut mana_pool,
                                hydration,
                            );
                        }
                        if let Some(p) = state.permanents.get_mut(&oid) {
                            p.tapped_state = TapState::Untapped;
                        }
                        ops_executed += 1;
                        continue;
                    }
                }
                if let Some(draw_n) = parse_draw_count(&norm_ab)
                    && norm_ab.contains(':')
                    && !(norm_ab.contains("discard")
                        || state.permanents.values().any(|p| {
                            p.controller == pid
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        let lo = sp.oracle_text.to_ascii_lowercase();
                                        lo.contains("draw") && lo.contains("discard")
                                    })
                        }))
                {
                    if norm_ab.contains("{t}")
                        && let Some(sid) = state
                            .permanents
                            .values()
                            .find(|p| {
                                p.controller == pid
                                    && p.tapped_state == TapState::Untapped
                                    && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_some_and(|sp| {
                                            sp.oracle_text.to_ascii_lowercase().contains("draw")
                                        })
                            })
                            .map(|p| p.object_id)
                        && let Some(sp) = state.permanents.get_mut(&sid)
                    {
                        sp.tapped_state = TapState::Tapped;
                    }
                    if let Some((ab_cost, ab_cols)) = parse_leading_ability_mana_cost(&norm_ab)
                        && ab_cost > 0
                    {
                        pay_spell_mana_pool_first(
                            pid,
                            ab_cost,
                            ab_cols,
                            &mut state,
                            &mut mana_pool,
                            hydration,
                        );
                    }
                    let lib_id = zone_key(ZoneKind::Library, Some(pid));
                    for _ in 0..draw_n {
                        if let Some(drawn) =
                            state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                        }
                    }
                    ops_executed += 1;
                    continue;
                }
                if norm_ab.contains(':')
                    && (norm_ab.contains("create ") || norm_ab.contains("investigate"))
                {
                    let token_specs = parse_activated_token_creations(&norm_ab);
                    if !token_specs.is_empty() {
                        if norm_ab.contains("{t}")
                            && let Some(sid) = state
                                .permanents
                                .values()
                                .find(|p| {
                                    p.controller == pid
                                        && p.tapped_state == TapState::Untapped
                                        && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                            .is_some_and(|sp| {
                                                let lo = sp.oracle_text.to_ascii_lowercase();
                                                lo.contains("create ") || lo.contains("investigate")
                                            })
                                })
                                .map(|p| p.object_id)
                            && let Some(sp) = state.permanents.get_mut(&sid)
                        {
                            sp.tapped_state = TapState::Tapped;
                        }
                        if let Some((ab_cost, ab_cols)) = parse_leading_ability_mana_cost(&norm_ab)
                            && ab_cost > 0
                        {
                            pay_spell_mana_pool_first(
                                pid,
                                ab_cost,
                                ab_cols,
                                &mut state,
                                &mut mana_pool,
                                hydration,
                            );
                        }
                        spawn_tokens(
                            &token_specs,
                            pid,
                            &mut TokenSpawnCtx {
                                next_oid: &mut next_oid,
                                state: &mut state,
                                obj_names: &mut obj_names,
                                obj_owners: &mut obj_owners,
                                obj_is_token: &mut obj_is_token,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                            },
                        );
                        ops_executed += 1;
                        continue;
                    }
                }
                if let Some(gain) = parse_gain_life(&norm_ab)
                    && norm_ab.contains(':')
                    && state.players.contains_key(&pid)
                {
                    if let Some(ps) = state.players.get_mut(&pid) {
                        ps.life = ps.life.saturating_add(gain);
                    }
                    if norm_ab.contains("{t}")
                        && let Some(sid) = state
                            .permanents
                            .values()
                            .find(|p| {
                                p.controller == pid
                                    && p.tapped_state == TapState::Untapped
                                    && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                        .is_some_and(|sp| {
                                            sp.oracle_text.to_ascii_lowercase().contains("gain ")
                                        })
                            })
                            .map(|p| p.object_id)
                        && let Some(sp) = state.permanents.get_mut(&sid)
                    {
                        sp.tapped_state = TapState::Tapped;
                    }
                    if let Some((ab_cost, ab_cols)) = parse_leading_ability_mana_cost(&norm_ab)
                        && ab_cost > 0
                    {
                        pay_spell_mana_pool_first(
                            pid,
                            ab_cost,
                            ab_cols,
                            &mut state,
                            &mut mana_pool,
                            hydration,
                        );
                    }
                    ops_executed += 1;
                    continue;
                }
                // Generic CR 119 tap-ping (`{T}: {this} deals N damage`) & CR 121 tap-draw (`{T}: draw`).
                if norm_ab.starts_with("{t}") && norm_ab.contains("deals") {
                    let ab_dmg = parse_ping_damage(&norm_ab);
                    let src_hit = state.permanents.values().find_map(|p| {
                        if p.controller != pid || p.tapped_state != TapState::Untapped {
                            return None;
                        }
                        let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
                        let lo = sp.oracle_text.to_ascii_lowercase();
                        if lo.contains("deals") && lo.contains("damage") {
                            let dmg = ab_dmg.or_else(|| parse_ping_damage(&lo))?;
                            Some((p.object_id, dmg))
                        } else {
                            None
                        }
                    });
                    if let Some((sid, dmg)) = src_hit {
                        if let Some(tname) = target_card.as_deref()
                            && let Some(tid) = find_perm_by_alias_or_name(
                                &state,
                                None,
                                tname.split('^').next().unwrap_or(tname).trim(),
                            )
                            && let Some(tp) = state.permanents.get_mut(&tid)
                        {
                            tp.marked_damage = tp.marked_damage.saturating_add(dmg);
                            if let Some(sp) = state.permanents.get_mut(&sid) {
                                sp.tapped_state = TapState::Tapped;
                            }
                            let actions = state.check_state_based_actions();
                            state.apply_sba(&actions);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            ops_executed += 1;
                            continue;
                        } else if let Some(tpid) = target_player
                            .map(ExecSeat::to_player_id)
                            .or_else(|| Some(default_opponent(&players, pid)))
                            && let Some(ps) = state.players.get_mut(&tpid)
                        {
                            ps.life = ps
                                .life
                                .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                            if let Some(sp) = state.permanents.get_mut(&sid) {
                                sp.tapped_state = TapState::Tapped;
                            }
                            let actions = state.check_state_based_actions();
                            state.apply_sba(&actions);
                            cleanup_detached_auras(&mut state, &mut aura_hosts);
                            ops_executed += 1;
                            continue;
                        }
                    }
                }
                if norm_ab.starts_with("{t}: draw")
                    && let Some(sid) = state
                        .permanents
                        .values()
                        .find(|p| {
                            p.controller == pid
                                && p.tapped_state == TapState::Untapped
                                && lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                                    .is_some_and(|sp| {
                                        let lo = sp.oracle_text.to_ascii_lowercase();
                                        lo.contains("draw") && !lo.contains("discard")
                                    })
                        })
                        .map(|p| p.object_id)
                {
                    if let Some(sp) = state.permanents.get_mut(&sid) {
                        sp.tapped_state = TapState::Tapped;
                    }
                    let lib_id = zone_key(ZoneKind::Library, Some(pid));
                    if let Some(drawn) =
                        state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                    {
                        ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                    }
                    ops_executed += 1;
                    continue;
                }
                // General CR 602.2 oracle-text activated-ability matcher for abbreviated
                // queries (`"{T}"`, `"{2}:"`, `"{W}"`, `"{1}, {T}:"`, etc.).
                let matched_ab = {
                    let needle = norm_ab.trim().trim_end_matches([':', '.']);
                    state.permanents.values().find_map(|p| {
                        if p.controller != pid {
                            return None;
                        }
                        if let Some(al) = ab_alias
                            && obj_names
                                .get(&p.object_id)
                                .is_some_and(|n| !card_name_matches_filter(n, al))
                        {
                            return None;
                        }
                        let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration)?;
                        let lo = sp.oracle_text.to_ascii_lowercase();
                        for para in lo.lines() {
                            let para_t = para.trim();
                            for raw in para_t.split('.') {
                                let clause = raw.trim();
                                if let Some((cost_part, eff_part)) = clause.split_once(':') {
                                    let cost_t = cost_part.trim();
                                    let needs_tap = cost_t.contains("{t}");
                                    if needs_tap && p.tapped_state != TapState::Untapped {
                                        continue;
                                    }
                                    let matches_query = !needle.is_empty()
                                        && (clause.contains(needle) || cost_t.starts_with(needle));
                                    if !matches_query {
                                        continue;
                                    }
                                    let eff_t = eff_part.trim();
                                    let modeled = parse_draw_count(eff_t).is_some()
                                        || parse_gain_life(eff_t).is_some()
                                        || parse_lose_life(eff_t).is_some()
                                        || parse_ping_damage(eff_t).is_some()
                                        || eff_t.contains("destroy target")
                                        || eff_t.contains("exile target")
                                        || eff_t.contains("to its owner's hand")
                                        || eff_t.contains("search your library for a")
                                        || eff_t.contains("proliferate")
                                        || eff_t.contains("double the number of")
                                        || parse_mill_count(eff_t).is_some()
                                        || eff_t.contains("discard a card")
                                        || eff_t.contains("tap target")
                                        || eff_t.contains("untap target")
                                        || eff_t.contains("gets +")
                                        || eff_t.contains("gets -")
                                        || !parse_activated_token_creations(clause).is_empty()
                                        || eff_t.contains("+1/+1 counter")
                                        || eff_t.contains("-1/-1 counter");
                                    if modeled {
                                        return Some((
                                            p.object_id,
                                            needs_tap,
                                            cost_t.to_owned(),
                                            eff_t.to_owned(),
                                            para_t.to_owned(),
                                        ));
                                    }
                                }
                            }
                        }
                        None
                    })
                };
                if let Some((src_oid, needs_tap, cost_str, eff_str, full_clause)) = matched_ab {
                    if needs_tap && let Some(sp) = state.permanents.get_mut(&src_oid) {
                        sp.tapped_state = TapState::Tapped;
                    }
                    if let Some((ab_cost, ab_cols)) =
                        parse_leading_ability_mana_cost(&format!("{cost_str}:"))
                        && ab_cost > 0
                    {
                        pay_spell_mana_pool_first(
                            pid,
                            ab_cost,
                            ab_cols,
                            &mut state,
                            &mut mana_pool,
                            hydration,
                        );
                    }
                    if cost_str.contains("pay 1 life")
                        && let Some(ps) = state.players.get_mut(&pid)
                    {
                        ps.life = ps.life.saturating_sub(1);
                    } else if cost_str.contains("pay 2 life")
                        && let Some(ps) = state.players.get_mut(&pid)
                    {
                        ps.life = ps.life.saturating_sub(2);
                    }
                    if cost_str.contains("sacrifice ")
                        && let Some(src_nm) = state.permanents.get(&src_oid).map(|p| {
                            strip_card_tag(p.card_def_id.as_str())
                                .trim()
                                .to_ascii_lowercase()
                        })
                        && (cost_str.contains("sacrifice {this}")
                            || cost_str.contains("sacrifice this ")
                            || (!src_nm.is_empty()
                                && cost_str.contains(&format!("sacrifice {src_nm}"))))
                    {
                        move_perm_to_zone(&mut state, src_oid, ZoneKind::Graveyard, None);
                    }
                    let opp = target_player
                        .map(ExecSeat::to_player_id)
                        .unwrap_or_else(|| default_opponent(&players, pid));
                    let eff_tc = target_card
                        .clone()
                        .or_else(|| target_queue.get_mut(&pid).and_then(VecDeque::pop_front));
                    let eff_toid = eff_tc.as_deref().and_then(|tname| {
                        let clean = tname
                            .split('^')
                            .next()
                            .unwrap_or(tname)
                            .trim()
                            .to_ascii_lowercase();
                        find_perm_by_alias_or_name(&state, Some(opp), &clean)
                            .or_else(|| find_perm_by_alias_or_name(&state, Some(pid), &clean))
                    });
                    if let Some(draw_n) = parse_draw_count(&eff_str) {
                        let lib_id = zone_key(ZoneKind::Library, Some(pid));
                        for _ in 0..draw_n {
                            if let Some(drawn) =
                                state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Hand, Some(pid)).push_top(drawn);
                            }
                        }
                    }
                    if eff_str.contains("discard a card") {
                        let hid = zone_key(ZoneKind::Hand, Some(pid));
                        if let Some(disc) =
                            state.zones.get_mut(&hid).and_then(ZoneContents::pop_top)
                        {
                            ensure_zone(&mut state, ZoneKind::Graveyard, Some(pid)).push_top(disc);
                        }
                    }
                    if let Some(mill_n) = parse_mill_count(&eff_str) {
                        let mill_pid = if eff_str.contains("target player")
                            || eff_str.contains("target opponent")
                        {
                            opp
                        } else {
                            pid
                        };
                        let lib_id = zone_key(ZoneKind::Library, Some(mill_pid));
                        for _ in 0..mill_n {
                            if let Some(m) =
                                state.zones.get_mut(&lib_id).and_then(ZoneContents::pop_top)
                            {
                                ensure_zone(&mut state, ZoneKind::Graveyard, Some(mill_pid))
                                    .push_top(m);
                            }
                        }
                    }
                    if eff_str.contains("tap target")
                        && let Some(toid) = eff_toid
                        && let Some(tp) = state.permanents.get_mut(&toid)
                    {
                        tp.tapped_state = TapState::Tapped;
                    } else if eff_str.contains("untap target")
                        && let Some(toid) = eff_toid
                        && let Some(tp) = state.permanents.get_mut(&toid)
                    {
                        tp.tapped_state = TapState::Untapped;
                    }
                    if let Some((dp, dt)) = parse_pt_delta_after(&eff_str, "gets ") {
                        let p_oid = eff_toid.unwrap_or(src_oid);
                        if let Some(tp) = state.permanents.get_mut(&p_oid) {
                            tp.power = tp.power.saturating_add(dp);
                            tp.toughness = tp.toughness.saturating_add(dt);
                            if eff_str.contains("until end of turn") {
                                eot_pt_deltas.push((p_oid, dp, dt));
                            }
                        }
                    }
                    if let Some(gain) = parse_gain_life(&eff_str)
                        && let Some(ps) = state.players.get_mut(&pid)
                    {
                        ps.life = ps.life.saturating_add(gain);
                    }
                    if let Some(loss) = parse_lose_life(&eff_str)
                        && let Some(ps) = state.players.get_mut(&opp)
                    {
                        ps.life = ps.life.saturating_sub(loss);
                    }
                    if full_clause.contains("exile target creature card from a graveyard")
                        && full_clause.contains("becomes a copy of")
                        && let Some(raw_t) = eff_tc.as_deref()
                    {
                        let clean_t = raw_t
                            .split('^')
                            .next()
                            .unwrap_or(raw_t)
                            .trim()
                            .to_ascii_lowercase();
                        let mut found_gy: Option<(PlayerId, ObjectId, String)> = None;
                        for owner_cand in [opp, pid] {
                            let gy_id = zone_key(ZoneKind::Graveyard, Some(owner_cand));
                            if let Some(gy_oid) = state.zones.get(&gy_id).and_then(|z| {
                                z.objects().iter().copied().find(|id| {
                                    obj_names
                                        .get(id)
                                        .is_some_and(|n| card_name_matches_filter(n, &clean_t))
                                })
                            }) {
                                let nm = obj_names.get(&gy_oid).cloned().unwrap_or_default();
                                found_gy = Some((owner_cand, gy_oid, nm));
                                break;
                            }
                        }
                        if let Some((owner_cand, gy_oid, card_nm)) = found_gy {
                            let gy_id = zone_key(ZoneKind::Graveyard, Some(owner_cand));
                            if let Some(gy) = state.zones.get_mut(&gy_id) {
                                let _ = gy.remove(gy_oid);
                            }
                            ensure_zone(&mut state, ZoneKind::Exile, None).push_top(gy_oid);
                            if let Some(cspec) = lookup_card_hydrated(&card_nm, hydration) {
                                if let Some(sp) = state.permanents.get_mut(&src_oid) {
                                    sp.card_def_id = CardDefId::new(&card_nm);
                                    sp.power = cspec.power;
                                    sp.toughness = cspec.toughness;
                                    sp.is_creature = cspec.is_creature();
                                }
                                let _ = obj_names.insert(src_oid, card_nm);
                                let _ = obj_keywords
                                    .insert(src_oid, cspec.keywords.iter().copied().collect());
                                let _ =
                                    obj_keyword_names.insert(src_oid, cspec.keyword_names.clone());
                                let _ = obj_ext_keywords.insert(src_oid, cspec.ext_keywords);
                            }
                        }
                    } else if eff_str.contains("destroy target")
                        && let Some(toid) = eff_toid
                    {
                        move_perm_to_zone(&mut state, toid, ZoneKind::Graveyard, None);
                    } else if eff_str.contains("exile target")
                        && let Some(toid) = eff_toid
                    {
                        move_perm_to_zone(&mut state, toid, ZoneKind::Exile, None);
                    } else if eff_str.contains("to its owner's hand")
                        && let Some(toid) = eff_toid
                    {
                        move_perm_to_zone(&mut state, toid, ZoneKind::Hand, None);
                    }
                    if let Some(dmg) = parse_ping_damage(&eff_str) {
                        if let Some(toid) = eff_toid
                            && let Some(tp) = state.permanents.get_mut(&toid)
                        {
                            tp.marked_damage = tp.marked_damage.saturating_add(dmg);
                        } else if let Some(ps) = state.players.get_mut(&opp) {
                            ps.life = ps
                                .life
                                .saturating_sub(i32::try_from(dmg).unwrap_or(i32::MAX));
                        }
                    }
                    let _ = exec_put_counters(&eff_str, pid, eff_toid, Some(src_oid), &mut state);
                    if eff_str.contains("proliferate") {
                        exec_proliferate(&mut ProliferateCtx {
                            state: &mut state,
                            obj_named_counters: &mut obj_named_counters,
                            player_energy: &mut player_energy,
                            player_rad: &mut player_rad,
                            player_experience: &mut player_experience,
                        });
                    }
                    exec_double_counters(
                        &eff_str,
                        pid,
                        eff_toid,
                        &mut state,
                        &mut obj_named_counters,
                    );
                    let token_specs = parse_activated_token_creations(&full_clause);
                    if !token_specs.is_empty() {
                        spawn_tokens(
                            &token_specs,
                            pid,
                            &mut TokenSpawnCtx {
                                next_oid: &mut next_oid,
                                state: &mut state,
                                obj_names: &mut obj_names,
                                obj_owners: &mut obj_owners,
                                obj_is_token: &mut obj_is_token,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                            },
                        );
                    }
                    if eff_str.contains("search your library for a") {
                        exec_basic_land_search(
                            &eff_str,
                            pid,
                            &mut LandSearchCtx {
                                state: &mut state,
                                obj_names: &obj_names,
                                obj_keywords: &mut obj_keywords,
                                obj_keyword_names: &mut obj_keyword_names,
                                obj_ext_keywords: &mut obj_ext_keywords,
                                hydration,
                            },
                        );
                    }
                    let actions = state.check_state_based_actions();
                    state.apply_sba(&actions);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                // Synthesized IR fallback for unmodeled activated abilities before classifying unsupported.
                let synth_opp = players.iter().copied().find(|&p| p != pid).unwrap_or(pid);
                let synth_target_perm = target_card.as_deref().and_then(|raw| {
                    let clean = raw
                        .split(':')
                        .next()
                        .unwrap_or(raw)
                        .trim()
                        .to_ascii_lowercase();
                    find_perm_by_alias_or_name(&state, Some(synth_opp), &clean)
                        .or_else(|| find_perm_by_alias_or_name(&state, Some(pid), &clean))
                });
                let synth_params = crate::synth_ir_bridge::SynthTargetParams {
                    controller: pid,
                    opp: synth_opp,
                    players: &players,
                    source_oid: None,
                    target_player: target_player.map(ExecSeat::to_player_id),
                    target_perm: synth_target_perm,
                    target_card: target_card.as_deref(),
                };
                let mut synth_ctx = crate::synth_ir_bridge::SynthExecCtx {
                    next_oid: &mut next_oid,
                    state: &mut state,
                    obj_names: &mut obj_names,
                    obj_owners: &mut obj_owners,
                    obj_is_token: &mut obj_is_token,
                    obj_keywords: &mut obj_keywords,
                    obj_keyword_names: &mut obj_keyword_names,
                    obj_ext_keywords: &mut obj_ext_keywords,
                    eot_pt_deltas: Some(&mut eot_pt_deltas),
                };
                if crate::synth_ir_bridge::execute_activated_ir_fallback(
                    ability_text,
                    &synth_params,
                    &mut synth_ctx,
                ) > 0
                {
                    let actions = state.check_state_based_actions();
                    state.apply_sba(&actions);
                    cleanup_detached_auras(&mut state, &mut aura_hosts);
                    ops_executed += 1;
                    continue;
                }
                // Arbitrary card-specific abilities honestly classify as UNSUPPORTED_CALL.
                return unsupported_result(
                    file_label,
                    test_id,
                    format!(
                        "unmodeled_ability:{}",
                        ability_text
                            .split_whitespace()
                            .take(3)
                            .collect::<Vec<_>>()
                            .join("_")
                            .to_ascii_lowercase()
                    ),
                    ops_executed,
                );
            }
            LiveExecIrOp::AiPlayStep {
                turn,
                phase,
                player,
            }
            | LiveExecIrOp::AiPlayPriority {
                turn,
                phase,
                player,
            } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                let norm_phase = phase.to_ascii_uppercase();
                if norm_phase.contains("PRECOMBAT_MAIN") || norm_phase.contains("POSTCOMBAT_MAIN") {
                    run_ai_main_phase(
                        pid,
                        *turn,
                        &mut AiMainCtx {
                            hydration,
                            lands_played_turn: &mut lands_played_turn,
                            mana_pool: &mana_pool,
                            obj_names: &obj_names,
                            obj_keywords: &mut obj_keywords,
                            obj_keyword_names: &mut obj_keyword_names,
                            obj_ext_keywords: &mut obj_ext_keywords,
                            obj_named_counters: &mut obj_named_counters,
                            state: &mut state,
                        },
                    );
                } else if norm_phase.contains("DECLARE_ATTACKERS") {
                    let opp = default_opponent(&players, pid);
                    let ai_atks = run_ai_combat_attackers(
                        pid,
                        opp,
                        *turn,
                        hydration,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &state,
                    );
                    pending_attacks.extend(ai_atks);
                    ai_combat_ran = true;
                } else if norm_phase.contains("DECLARE_BLOCKERS") {
                    let ai_blks = run_ai_combat_blockers(
                        pid,
                        &pending_attacks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &state,
                    );
                    for (bc, bname, aname) in ai_blks {
                        pending_blocks
                            .entry((*turn, aname.to_ascii_lowercase()))
                            .or_default()
                            .push((bc, bname));
                    }
                }
            }
            LiveExecIrOp::SetDaytime { is_day } => {
                ops_executed += 1;
                if *is_day {
                    let _ = day_night.set_daytime();
                } else {
                    let _ = day_night.set_nighttime();
                }
            }
            LiveExecIrOp::CheckStackObject {
                player,
                text,
                expected,
            } => {
                assertions_checked += 1;
                let norm = text.to_ascii_lowercase();
                let stack_id = zone_key(ZoneKind::Stack, Some(player.to_player_id()));
                let actual = lifo_stack
                    .iter()
                    .filter(|s| s.to_ascii_lowercase().contains(&norm))
                    .count()
                    .saturating_add(state.zones.get(&stack_id).map_or(0, |z| {
                        z.objects()
                            .iter()
                            .filter(|oid| {
                                obj_names
                                    .get(oid)
                                    .is_some_and(|nm| nm.to_ascii_lowercase().contains(&norm))
                            })
                            .count()
                    }));
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkStackObject".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertColor {
                player,
                card_name,
                color_expr,
                expected,
            } => {
                let Some(color_opt) = parse_color_token(color_expr) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!("unmodeled_color:{color_expr}"),
                        ops_executed,
                    );
                };
                let norm_raw_cast = strip_card_tag(card_name).trim().to_ascii_lowercase();
                let face_down_base = norm_raw_cast
                    .strip_suffix(" using morph")
                    .or_else(|| norm_raw_cast.strip_suffix(" using disguise"));
                if let Some(base_nm) = face_down_base
                    && lookup_card_hydrated(base_nm, hydration).is_some()
                {
                    let controller = player.to_player_id();
                    let hand_id = zone_key(ZoneKind::Hand, Some(controller));
                    let from_hand = state.zones.get(&hand_id).and_then(|z| {
                        z.objects().iter().copied().find(|id| {
                            obj_names
                                .get(id)
                                .is_some_and(|n| card_name_matches_filter(n, base_nm))
                        })
                    });
                    if let Some(cid) = from_hand {
                        let pool_m = mana_pool.get(&controller).copied().unwrap_or(0);
                        let land_m: u32 = state
                            .permanents
                            .values()
                            .filter(|p| {
                                p.controller == controller && p.tapped_state == TapState::Untapped
                            })
                            .map(|p| hydrated_mana_produced(p.card_def_id.as_str(), hydration))
                            .sum();
                        if pool_m.saturating_add(land_m) >= 3 {
                            let use_pool = pool_m.min(3);
                            if use_pool > 0 {
                                let _ = mana_pool.insert(controller, pool_m - use_pool);
                            }
                            let mut rem = 3 - use_pool;
                            let tap_ids: Vec<ObjectId> = state
                                .permanents
                                .values()
                                .filter(|p| {
                                    p.controller == controller
                                        && p.tapped_state == TapState::Untapped
                                        && hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                                            > 0
                                })
                                .map(|p| p.object_id)
                                .collect();
                            for tid in tap_ids {
                                if rem == 0 {
                                    break;
                                }
                                let prod = state.permanents.get(&tid).map_or(0, |p| {
                                    hydrated_mana_produced(p.card_def_id.as_str(), hydration)
                                });
                                if let Some(tp) = state.permanents.get_mut(&tid) {
                                    tp.tapped_state = TapState::Tapped;
                                    rem = rem.saturating_sub(prod);
                                }
                            }
                            if let Some(h) = state.zones.get_mut(&hand_id) {
                                let _ = h.remove(cid);
                            }
                            ensure_zone(&mut state, ZoneKind::Battlefield, Some(controller))
                                .push_top(cid);
                            let _ = obj_names.insert(cid, "Face Down Creature".to_owned());
                            let _ = state.permanents.insert(
                                cid,
                                PermanentState {
                                    object_id: cid,
                                    card_def_id: CardDefId::new("Face Down Creature"),
                                    controller,
                                    owner: controller,
                                    tapped_state: TapState::Untapped,
                                    counters: BTreeMap::new(),
                                    power: 2,
                                    toughness: 2,
                                    marked_damage: 0,
                                    is_creature: true,
                                },
                            );
                            let _ = obj_keywords.insert(cid, BTreeSet::new());
                            let _ = obj_keyword_names.insert(cid, BTreeSet::new());
                            ops_executed += 1;
                            continue;
                        }
                    }
                }
                let Some(spec) = lookup_card_hydrated(card_name, hydration) else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "unknown_card_color:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                };
                if find_perm_by_name(&state, player.to_player_id(), card_name).is_none() {
                    return unsupported_result(
                        file_label,
                        test_id,
                        format!(
                            "missing_permanent:{}",
                            strip_card_tag(card_name).to_ascii_lowercase()
                        ),
                        ops_executed,
                    );
                }
                assertions_checked += 1;
                let actual = match color_opt {
                    Some(c) => spec.color_identity.contains(c),
                    None => spec.color_identity == ColorIdentity::EMPTY,
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertColor".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertFail { message } => {
                assertions_checked += 1;
                if first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "Assert.fail".to_owned(),
                        expected: "pass".to_owned(),
                        actual: message.clone(),
                    });
                }
            }
            LiveExecIrOp::AddEmblem {
                player,
                emblem_name,
            } => {
                ops_executed += 1;
                let eid = ObjectId(next_oid);
                next_oid = next_oid.saturating_add(1);
                let _ = emblem_registry.push_effect(
                    eid,
                    player.to_player_id(),
                    emblem_name.clone(),
                    emblem_name.clone(),
                    EmblemEffectKind::StaticCostReduction { generic: 0 },
                );
                emblem_names
                    .entry(player.to_player_id())
                    .or_default()
                    .push(emblem_name.clone());
            }
            LiveExecIrOp::SetFlipCoinResult { heads, .. } => {
                ops_executed += 1;
                let _ = coin_queue.enqueue_face(if *heads {
                    CoinFace::Heads
                } else {
                    CoinFace::Tails
                });
            }
            LiveExecIrOp::AssertBattle {
                owner,
                protector,
                card_name,
            } => {
                assertions_checked += 1;
                let actual_ok = find_perm_by_name(&state, owner.to_player_id(), card_name)
                    .and_then(|oid| battle_registry.get(oid))
                    .is_some_and(|entry| entry.state.protector == protector.to_player_id());
                if !actual_ok && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertBattle".to_owned(),
                        expected: format!("protector={protector:?}"),
                        actual: "not_registered".to_owned(),
                    });
                }
            }
            LiveExecIrOp::AssertBlitzed {
                card_name,
                expected,
            } => {
                assertions_checked += 1;
                let actual = state.permanents.values().any(|p| {
                    p.card_def_id.as_str().eq_ignore_ascii_case(card_name)
                        && blitz_tracker.get(p.object_id).is_some()
                });
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertBlitzed".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertSpeed { player, expected } => {
                assertions_checked += 1;
                let actual = speed_tracker.speed_of(player.to_player_id()).unwrap_or(0);
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertSpeed".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertCounterOnExiledCardCount {
                card_name,
                counter_type,
                expected,
            } => {
                assertions_checked += 1;
                let kind = parse_exiled_counter_kind(counter_type);
                let exile_id = zone_key(ZoneKind::Exile, None);
                let actual = state
                    .zones
                    .get(&exile_id)
                    .and_then(|z| {
                        z.objects().iter().copied().find(|oid| {
                            obj_names.get(oid).is_some_and(|nm| {
                                strip_card_tag(nm).eq_ignore_ascii_case(strip_card_tag(card_name))
                            })
                        })
                    })
                    .map_or(0, |oid| exiled_counters.count(oid, &kind));
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertCounterOnExiledCardCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::InitLibrary => {
                ops_executed += 1;
                for &p in &players {
                    let lib_id = zone_key(ZoneKind::Library, Some(p));
                    let mut names: Vec<String> =
                        state.zones.get(&lib_id).map_or_else(Vec::new, |z| {
                            z.objects()
                                .iter()
                                .filter_map(|oid| obj_names.get(oid).cloned())
                                .collect()
                        });
                    names.reverse();
                    ordered_lib.init_top_to_bottom(p, names);
                }
            }
            LiveExecIrOp::AssertLibrary { player, cards } => {
                assertions_checked += 1;
                let refs: Vec<&str> = cards.iter().map(String::as_str).collect();
                if let Err(mm) = ordered_lib.assert_top_order(player.to_player_id(), &refs)
                    && first_mismatch.is_none()
                {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertLibrary".to_owned(),
                        expected: format!("{cards:?}"),
                        actual: format!("{mm:?}"),
                    });
                }
            }
            LiveExecIrOp::AddPlane { plane_name, .. } => {
                ops_executed += 1;
                let plane = PlaneCardSpec::new_plane(plane_name, plane_name, plane_name);
                let deck = PlanarDeckState::new(vec![plane], 1);
                planar_deck = Some(deck);
                let _ = &planar_deck;
            }
            LiveExecIrOp::RollbackStart => {
                ops_executed += 1;
                rollback_scope.begin_scope("test", &state);
            }
            LiveExecIrOp::RollbackEnd => {
                ops_executed += 1;
                let _ = rollback_scope.rollback_scope(&mut state);
            }
            LiveExecIrOp::SetDieRollResult { player, value } => {
                ops_executed += 1;
                die_roll_queue
                    .entry(player.to_player_id())
                    .or_default()
                    .push_back(*value);
            }
            LiveExecIrOp::AssertCommandZoneCount {
                player,
                card_name,
                expected,
            } => {
                assertions_checked += 1;
                let actual = count_in_zone(
                    &state,
                    &obj_names,
                    ZoneKind::Command,
                    Some(player.to_player_id()),
                    card_name.as_deref(),
                );
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertCommandZoneCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::RollbackTurns { count } => {
                if *count == 0 {
                    ops_executed += 1;
                } else if turn_snapshots.len() >= *count {
                    let target_len = turn_snapshots.len() - *count;
                    if let Some((_t, snap)) = turn_snapshots.get(target_len).cloned() {
                        state = snap;
                        turn_snapshots.truncate(target_len);
                        ops_executed += 1;
                    }
                } else {
                    return unsupported_result(
                        file_label,
                        test_id,
                        "unsupported_call:rollbackTurns".to_owned(),
                        ops_executed,
                    );
                }
            }
            LiveExecIrOp::ExpectExecuteError => {
                ops_executed += 1;
                expect_execute_error = true;
            }
            LiveExecIrOp::SnapshotManaOptions { var_name, player } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                let mut avail = ManaOptionsAvailability::default();
                if let Some(ps) = state.players.get(&pid) {
                    avail.pool = [
                        ps.mana_pool.white,
                        ps.mana_pool.blue,
                        ps.mana_pool.black,
                        ps.mana_pool.red,
                        ps.mana_pool.green,
                        ps.mana_pool.colorless,
                    ];
                }
                for p in state.permanents.values() {
                    if p.controller == pid && p.tapped_state == TapState::Untapped {
                        let base_prod = card_mana_produced(p.card_def_id.as_str());
                        let spec = lookup_card_hydrated(p.card_def_id.as_str(), hydration);
                        let (spec_prod, oracle_lo, cols) = spec.as_deref().map_or_else(
                            || (0u32, String::new(), Vec::new()),
                            |sp| {
                                (
                                    sp.mana_produced,
                                    sp.oracle_text.to_ascii_lowercase(),
                                    sp.produced_colors.clone(),
                                )
                            },
                        );
                        let prod = base_prod.max(spec_prod);
                        let produces = prod > 0 || oracle_lo.contains("add ");
                        if produces {
                            let amt = prod.max(1);
                            let any_color = oracle_lo.contains("any color")
                                || oracle_lo.contains("any one color");
                            let chans = if any_color {
                                vec![0, 1, 2, 3, 4]
                            } else if !cols.is_empty() {
                                cols.into_iter().map(color_to_channel).collect()
                            } else {
                                vec![5]
                            };
                            avail.sources.push((chans, amt));
                        }
                    }
                }
                let pool_total: u32 = avail.pool.iter().sum();
                let opts_count = if !avail.sources.is_empty() || pool_total > 0 {
                    1
                } else {
                    0
                };
                let _ = mana_options_snapshots.insert(var_name.clone(), opts_count);
                let _ = mana_options_avail.insert(var_name.clone(), avail);
            }
            LiveExecIrOp::AssertManaOptions {
                expected_mana,
                var_name,
            } => {
                assertions_checked += 1;
                let ok = mana_options_avail
                    .get(var_name)
                    .is_some_and(|avail| mana_availability_satisfies(avail, expected_mana));
                if !ok && first_mismatch.is_none() {
                    let src_count = mana_options_avail
                        .get(var_name)
                        .map_or(0, |a| a.sources.len());
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertManaOptions".to_owned(),
                        expected: expected_mana.clone(),
                        actual: format!("sources={src_count}"),
                    });
                }
            }
            LiveExecIrOp::AssertManaOptionsSize { var_name, expected } => {
                assertions_checked += 1;
                let actual = mana_options_snapshots.get(var_name).copied().unwrap_or(0);
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertManaOptionsSize".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertManaOptionsEmpty {
                var_name,
                expected_empty,
            } => {
                assertions_checked += 1;
                let actual_empty = mana_options_snapshots.get(var_name).copied().unwrap_or(0) == 0;
                if actual_empty != *expected_empty && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertManaOptionsEmpty".to_owned(),
                        expected: expected_empty.to_string(),
                        actual: actual_empty.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerStat {
                player,
                stat,
                expected,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let actual: i32 = match *stat {
                    "life" => state.players.get(&pid).map_or(0, |p| p.life),
                    "hand" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Hand,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "graveyard" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Graveyard,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "library" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Library,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "exile" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Exile,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "battlefield" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Battlefield,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "manaPool" => {
                        i32::try_from(mana_pool.get(&pid).copied().unwrap_or(0)).unwrap_or(0)
                    }
                    "landsPlayed" => i32::try_from(
                        lands_played_turn
                            .iter()
                            .filter(|(p, t)| {
                                *p == pid
                                    && *t == u32::try_from(current_turn_num.max(1)).unwrap_or(1)
                            })
                            .count(),
                    )
                    .unwrap_or(0),
                    _ => 0,
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPlayerStat:{stat}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerStatCmp {
                player,
                stat,
                op,
                rhs,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let actual: i32 = match *stat {
                    "life" => state.players.get(&pid).map_or(0, |p| p.life),
                    "hand" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Hand,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "graveyard" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Graveyard,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "library" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Library,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "exile" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Exile,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "battlefield" => i32::try_from(count_in_zone(
                        &state,
                        &obj_names,
                        ZoneKind::Battlefield,
                        Some(pid),
                        None,
                    ))
                    .unwrap_or(0),
                    "manaPool" => {
                        i32::try_from(mana_pool.get(&pid).copied().unwrap_or(0)).unwrap_or(0)
                    }
                    "landsPlayed" => i32::try_from(
                        lands_played_turn
                            .iter()
                            .filter(|(p, t)| {
                                *p == pid
                                    && *t == u32::try_from(current_turn_num.max(1)).unwrap_or(1)
                            })
                            .count(),
                    )
                    .unwrap_or(0),
                    _ => 0,
                };
                let ok = match *op {
                    "<=" => actual <= *rhs,
                    ">=" => actual >= *rhs,
                    "==" => actual == *rhs,
                    "!=" => actual != *rhs,
                    "<" => actual < *rhs,
                    ">" => actual > *rhs,
                    _ => false,
                };
                if !ok && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPlayerStatCmp:{stat}{op}{rhs}"),
                        expected: "true".to_owned(),
                        actual: format!("{actual}{op}{rhs}=false"),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerStateBool {
                player,
                query,
                expected,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let sba = state.check_state_based_actions();
                state.apply_sba(&sba);
                let is_lost = state
                    .players
                    .get(&pid)
                    .is_some_and(|ps| matches!(ps.status, PlayerStatus::Lost(_)));
                let alive = state
                    .players
                    .values()
                    .filter(|ps| !matches!(ps.status, PlayerStatus::Lost(_)))
                    .count();
                let actual = match *query {
                    "hasLost" => is_lost,
                    "isInGame" => !is_lost,
                    "hasWon" => !is_lost && alive == 1,
                    _ => false,
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPlayerState:{query}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPermExists {
                player,
                card_name,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state.permanents.values().any(|p| {
                    pid_opt.is_none_or(|c| p.controller == c)
                        && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                });
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPermExists:{norm}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPermStat {
                player,
                card_name,
                stat,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| match *stat {
                        "power" => p.effective_power(),
                        "toughness" => p.effective_toughness(),
                        "mana_value" => lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                            .map_or(0, |sp| i32::try_from(sp.mana_value).unwrap_or(0)),
                        "damage" => i32::try_from(p.marked_damage).unwrap_or(0),
                        _ => 0,
                    });
                if actual != Some(*expected) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPermStat:{stat}"),
                        expected: expected.to_string(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermBool {
                player,
                card_name,
                query,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| {
                        let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration);
                        match *query {
                            "isLegendary" => sp.is_some_and(|s| s.is_legendary),
                            "isArtifact" => {
                                sp.is_some_and(|s| s.card_types.contains(&CardType::Artifact))
                            }
                            "isCreature" => p.is_creature,
                            "isEnchantment" => {
                                sp.is_some_and(|s| s.card_types.contains(&CardType::Enchantment))
                            }
                            "isLand" => sp.is_some_and(|s| s.is_land()),
                            "isPlaneswalker" => {
                                sp.is_some_and(|s| s.card_types.contains(&CardType::Planeswalker))
                            }
                            "isTapped" => p.tapped_state == TapState::Tapped,
                            "attachmentsEmpty" => {
                                let reg_n = attachment_registry.attachments_on(p.object_id).len();
                                let aura_n =
                                    aura_hosts.values().filter(|h| **h == p.object_id).count();
                                reg_n + aura_n == 0
                            }
                            "attachedToNull" => {
                                attachment_registry.host_of(p.object_id).is_none()
                                    && !aura_hosts.contains_key(&p.object_id)
                            }
                            "countersEmpty" => p.counters.values().copied().sum::<u32>() == 0,
                            "isToken" => obj_is_token.contains(&p.object_id),
                            "isColorless" => {
                                sp.is_some_and(|s| s.color_identity == ColorIdentity::EMPTY)
                            }
                            _ => false,
                        }
                    });
                if actual != Some(*expected) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPermBool:{query}"),
                        expected: expected.to_string(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermAttachmentsSize {
                player,
                card_name,
                op,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| {
                        let reg_n = attachment_registry.attachments_on(p.object_id).len();
                        let aura_n = aura_hosts.values().filter(|h| **h == p.object_id).count();
                        reg_n + aura_n
                    });
                let ok = actual.is_some_and(|a| match *op {
                    "<=" => a <= *expected,
                    ">=" => a >= *expected,
                    "==" => a == *expected,
                    "!=" => a != *expected,
                    "<" => a < *expected,
                    ">" => a > *expected,
                    _ => false,
                });
                if !ok && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPermAttachmentsSize{op}{expected}"),
                        expected: expected.to_string(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermName {
                player,
                card_name,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| p.card_def_id.as_str().to_owned());
                let ok = actual
                    .as_deref()
                    .is_some_and(|a| a.eq_ignore_ascii_case(expected));
                if !ok && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertPermName".to_owned(),
                        expected: expected.clone(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermController {
                player,
                card_name,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| p.controller);
                if actual != Some(expected.to_player_id()) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertPermController".to_owned(),
                        expected: format!("{:?}", expected.to_player_id()),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermAttachedTo {
                player,
                card_name,
                expected_host,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let hnorm = expected_host.to_ascii_lowercase();
                let host_id = state.permanents.values().find_map(|p| {
                    card_name_matches_filter(p.card_def_id.as_str(), &hnorm).then_some(p.object_id)
                });
                let att_host = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .and_then(|p| {
                        attachment_registry
                            .host_of(p.object_id)
                            .or_else(|| aura_hosts.get(&p.object_id).copied())
                    });
                if (host_id.is_none() || att_host != host_id) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertPermAttachedTo".to_owned(),
                        expected: format!("{host_id:?}"),
                        actual: format!("{att_host:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertGameStat { stat, expected } => {
                assertions_checked += 1;
                let actual = match *stat {
                    "turnNum" => current_turn_num,
                    _ => 0,
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertGameStat:{stat}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertGameIdQuery {
                query,
                expected_player,
            } => {
                assertions_checked += 1;
                let exp_pid = expected_player.to_player_id();
                let actual = match *query {
                    "monarchId" => monarch,
                    "activePlayerId" => Some(active_player_id),
                    _ => None,
                };
                if actual != Some(exp_pid) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertGameId:{query}"),
                        expected: format!("{exp_pid:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermHasKeyword {
                player,
                card_name,
                keyword,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let kw_norm = keyword.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| {
                        let has_name = obj_keyword_names
                            .get(&p.object_id)
                            .is_some_and(|set| set.contains(&kw_norm));
                        let has_ext = match kw_norm.as_str() {
                            "doublestrike" => obj_ext_keywords
                                .get(&p.object_id)
                                .is_some_and(|e| e.contains(ExtendedCombatKeywords::DOUBLE_STRIKE)),
                            "indestructible" => {
                                obj_ext_keywords.get(&p.object_id).is_some_and(|e| {
                                    e.contains(ExtendedCombatKeywords::INDESTRUCTIBLE)
                                })
                            }
                            _ => false,
                        };
                        let has_kw = keyword_from_name(&kw_norm).is_some_and(|kw| {
                            obj_keywords
                                .get(&p.object_id)
                                .is_some_and(|set| set.contains(&kw))
                        });
                        has_name || has_ext || has_kw
                    });
                if actual != Some(*expected) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPermHasKeyword:{kw_norm}"),
                        expected: expected.to_string(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPermColor {
                player,
                card_name,
                color,
                expected,
            } => {
                assertions_checked += 1;
                let pid_opt = player.map(ExecSeat::to_player_id);
                let norm = card_name.to_ascii_lowercase();
                let actual = state
                    .permanents
                    .values()
                    .find(|p| {
                        pid_opt.is_none_or(|c| p.controller == c)
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                    })
                    .map(|p| {
                        lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                            .is_some_and(|sp| sp.color_identity.contains(*color))
                    });
                if actual != Some(*expected) && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPermColor:{color:?}"),
                        expected: expected.to_string(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerZoneEdgeName {
                player,
                zone,
                from_top,
                expected,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let zid = zone_key(*zone, Some(pid));
                let actual = state.zones.get(&zid).and_then(|z| {
                    let oid = if *from_top {
                        z.objects().last().copied()
                    } else {
                        z.objects().first().copied()
                    }?;
                    obj_names.get(&oid).cloned()
                });
                let ok = actual
                    .as_deref()
                    .is_some_and(|a| a.eq_ignore_ascii_case(expected));
                if !ok && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertPlayerZoneEdgeName".to_owned(),
                        expected: expected.clone(),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertGameBattlefieldCount {
                card_type,
                expected,
            } => {
                assertions_checked += 1;
                let actual = state
                    .permanents
                    .values()
                    .filter(|p| match card_type {
                        None => true,
                        Some(CardType::Creature) => p.is_creature,
                        Some(ct) => lookup_card_hydrated(p.card_def_id.as_str(), hydration)
                            .is_some_and(|sp| sp.card_types.contains(ct)),
                    })
                    .count();
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertGameBattlefieldCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerManaPoolUnit {
                player,
                color,
                expected,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let unit = match color {
                    Some(c) => ManaUnit::Colored(*c),
                    None => ManaUnit::Colorless,
                };
                let actual = state
                    .players
                    .get(&pid)
                    .map_or(0, |ps| ps.mana_pool.amount(unit));
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertPlayerManaPoolUnit".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::AssertPlayerManaStr {
                player,
                query,
                expected,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let actual = match *query {
                    "manaAvailable" => {
                        let mut pips: Vec<&'static str> = Vec::new();
                        for p in state.permanents.values() {
                            if p.controller != pid || p.tapped_state != TapState::Untapped {
                                continue;
                            }
                            let prod = hydrated_mana_produced(p.card_def_id.as_str(), hydration);
                            if prod == 0 && !p.card_def_id.as_str().eq_ignore_ascii_case("Treasure")
                            {
                                continue;
                            }
                            let sp = lookup_card_hydrated(p.card_def_id.as_str(), hydration);
                            let cols = sp
                                .as_deref()
                                .map_or(&[][..], |s| s.produced_colors.as_slice());
                            if cols.is_empty() {
                                pips.extend(std::iter::repeat_n(
                                    "{C}",
                                    usize::try_from(prod.max(1)).unwrap_or(1),
                                ));
                            } else {
                                for c in cols {
                                    pips.push(match c {
                                        Color::White => "{W}",
                                        Color::Blue => "{U}",
                                        Color::Black => "{B}",
                                        Color::Red => "{R}",
                                        Color::Green => "{G}",
                                    });
                                }
                            }
                        }
                        pips.sort_unstable();
                        if pips.is_empty() {
                            "[]".to_owned()
                        } else {
                            format!("[{}]", pips.concat())
                        }
                    }
                    "manaPool" => {
                        let mut s = String::new();
                        if let Some(ps) = state.players.get(&pid) {
                            for (unit, tok) in [
                                (ManaUnit::Colored(Color::White), "{W}"),
                                (ManaUnit::Colored(Color::Blue), "{U}"),
                                (ManaUnit::Colored(Color::Black), "{B}"),
                                (ManaUnit::Colored(Color::Red), "{R}"),
                                (ManaUnit::Colored(Color::Green), "{G}"),
                                (ManaUnit::Colorless, "{C}"),
                            ] {
                                for _ in 0..ps.mana_pool.amount(unit) {
                                    s.push_str(tok);
                                }
                            }
                        }
                        s
                    }
                    _ => String::new(),
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertPlayerManaStr:{query}"),
                        expected: expected.clone(),
                        actual,
                    });
                }
            }
            LiveExecIrOp::AssertGameStateBool { query, expected } => {
                assertions_checked += 1;
                let alive = state
                    .players
                    .values()
                    .filter(|ps| !matches!(ps.status, PlayerStatus::Lost(_)))
                    .count();
                let actual = match *query {
                    "hasEnded" => alive <= 1,
                    "isADraw" => alive == 0,
                    _ => false,
                };
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: format!("assertGameState:{query}"),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::ClearLibrary { player } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                let lib_id = zone_key(ZoneKind::Library, Some(pid));
                if let Some(lib) = state.zones.get_mut(&lib_id) {
                    let ids: Vec<ObjectId> = lib.objects().to_vec();
                    for oid in ids {
                        let _ = lib.remove(oid);
                    }
                }
            }
            LiveExecIrOp::AddCustomCard {
                name,
                player,
                zone,
                is_creature,
            } => {
                ops_executed += 1;
                let pid = player.to_player_id();
                let oid = ObjectId(next_oid);
                next_oid = next_oid.saturating_add(1);
                let _ = obj_names.insert(oid, name.clone());
                let _ = obj_owners.insert(oid, pid);
                let owner_opt = if *zone == ZoneKind::Exile {
                    None
                } else {
                    Some(pid)
                };
                ensure_zone(&mut state, *zone, owner_opt).push_top(oid);
                if *zone == ZoneKind::Battlefield {
                    let _ = state.permanents.insert(
                        oid,
                        PermanentState {
                            object_id: oid,
                            card_def_id: CardDefId::new(name),
                            controller: pid,
                            owner: pid,
                            tapped_state: TapState::Untapped,
                            counters: BTreeMap::new(),
                            power: 0,
                            toughness: 0,
                            marked_damage: 0,
                            is_creature: *is_creature,
                        },
                    );
                }
            }
            LiveExecIrOp::CheckHandCount { player, expected } => {
                assertions_checked += 1;
                let actual = count_in_zone(
                    &state,
                    &obj_names,
                    ZoneKind::Hand,
                    Some(player.to_player_id()),
                    None,
                );
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkHandCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::CheckPermanentTapped {
                player,
                card_name,
                expected_tapped,
                expected_count,
            } => {
                assertions_checked += 1;
                let pid = player.to_player_id();
                let norm = card_name.to_ascii_lowercase();
                let actual_count = state
                    .permanents
                    .values()
                    .filter(|p| {
                        p.controller == pid
                            && card_name_matches_filter(p.card_def_id.as_str(), &norm)
                            && (p.tapped_state == TapState::Tapped) == *expected_tapped
                    })
                    .count();
                let exp = expected_count.unwrap_or(1);
                if actual_count != exp && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkPermanentTapped".to_owned(),
                        expected: exp.to_string(),
                        actual: actual_count.to_string(),
                    });
                }
            }
            LiveExecIrOp::CheckAttackers {
                turn,
                player,
                attackers,
            } => {
                let pid = player.to_player_id();
                if is_ai_base && !explicit_ai_ops && !ai_combat_ran && pending_attacks.is_empty() {
                    let def = default_opponent(&players, pid);
                    let ai_atks = run_ai_combat_attackers(
                        pid,
                        def,
                        *turn,
                        hydration,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &state,
                    );
                    pending_attacks.extend(ai_atks);
                    ai_combat_ran = true;
                }
                assertions_checked += 1;
                let mut actual: Vec<String> = pending_attacks
                    .iter()
                    .filter(|(t, ac, _, _)| *t == *turn && *ac == pid)
                    .map(|(_, _, nm, _)| strip_card_tag(nm).to_ascii_lowercase())
                    .collect();
                let mut expected_norm: Vec<String> = attackers
                    .iter()
                    .map(|nm| strip_card_tag(nm).trim().to_ascii_lowercase())
                    .filter(|nm| !nm.is_empty())
                    .collect();
                actual.sort();
                expected_norm.sort();
                if actual != expected_norm && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkAttackers".to_owned(),
                        expected: format!("{expected_norm:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::CheckBlockers {
                turn,
                player,
                blockers,
            } => {
                let pid = player.to_player_id();
                if is_ai_base && !explicit_ai_ops && pending_blocks.is_empty() {
                    if !ai_combat_ran && pending_attacks.is_empty() {
                        let opp = default_opponent(&players, pid);
                        let ai_atks = run_ai_combat_attackers(
                            opp,
                            pid,
                            *turn,
                            hydration,
                            &obj_keywords,
                            &obj_ext_keywords,
                            &state,
                        );
                        pending_attacks.extend(ai_atks);
                        ai_combat_ran = true;
                    }
                    let ai_blks = run_ai_combat_blockers(
                        pid,
                        &pending_attacks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &state,
                    );
                    for (bc, bname, aname) in ai_blks {
                        pending_blocks
                            .entry((*turn, aname.to_ascii_lowercase()))
                            .or_default()
                            .push((bc, bname));
                    }
                }
                assertions_checked += 1;
                let mut actual: Vec<String> = pending_blocks
                    .iter()
                    .filter(|((t, _), _)| *t == *turn)
                    .flat_map(|(_, list)| list.iter())
                    .filter(|(bc, _)| *bc == pid)
                    .map(|(_, nm)| strip_card_tag(nm).to_ascii_lowercase())
                    .collect();
                let mut expected_norm: Vec<String> = blockers
                    .iter()
                    .map(|nm| strip_card_tag(nm).trim().to_ascii_lowercase())
                    .filter(|nm| !nm.is_empty())
                    .collect();
                actual.sort();
                expected_norm.sort();
                if actual != expected_norm && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "checkBlockers".to_owned(),
                        expected: format!("{expected_norm:?}"),
                        actual: format!("{actual:?}"),
                    });
                }
            }
            LiveExecIrOp::AssertTokenCount {
                player,
                token_name,
                expected,
            } => {
                maybe_run_auto_ai_main(&mut AutoAiMainCtx {
                    is_ai_base,
                    explicit_ai_ops,
                    has_scripted_ops,
                    current_turn_num,
                    auto_ai_ran: &mut auto_ai_ran,
                    players: &players,
                    hydration,
                    lands_played_turn: &mut lands_played_turn,
                    mana_pool: &mana_pool,
                    next_oid: &mut next_oid,
                    state: &mut state,
                    obj_names: &mut obj_names,
                    obj_owners: &mut obj_owners,
                    obj_is_token: &mut obj_is_token,
                    obj_keywords: &mut obj_keywords,
                    obj_keyword_names: &mut obj_keyword_names,
                    obj_ext_keywords: &mut obj_ext_keywords,
                    obj_named_counters: &mut obj_named_counters,
                });
                assertions_checked += 1;
                let pid = player.to_player_id();
                let norm_filter = token_name.as_deref().map(|s| s.trim().to_ascii_lowercase());
                let actual = state
                    .permanents
                    .values()
                    .filter(|p| {
                        p.controller == pid
                            && obj_is_token.contains(&p.object_id)
                            && norm_filter
                                .as_deref()
                                .is_none_or(|f| card_name_matches_filter(p.card_def_id.as_str(), f))
                    })
                    .count();
                if actual != *expected && first_mismatch.is_none() {
                    first_mismatch = Some(LiveExecMismatch {
                        test_id: test_id.to_owned(),
                        kind: "assertTokenCount".to_owned(),
                        expected: expected.to_string(),
                        actual: actual.to_string(),
                    });
                }
            }
            LiveExecIrOp::Attack { .. }
            | LiveExecIrOp::Block { .. }
            | LiveExecIrOp::SetStopAt { .. } => {
                ops_executed += 1;
            }
            LiveExecIrOp::AssertLife { .. }
            | LiveExecIrOp::AssertPermanentCount { .. }
            | LiveExecIrOp::AssertGraveyardCount { .. }
            | LiveExecIrOp::AssertHandCount { .. }
            | LiveExecIrOp::AssertPowerToughness { .. }
            | LiveExecIrOp::AssertTapped { .. }
            | LiveExecIrOp::AssertExileCount { .. } => {
                // Auto-run deterministic AI main phase(s) + combat on `CardTestPlayerBaseAI` tests.
                maybe_run_auto_ai_main(&mut AutoAiMainCtx {
                    is_ai_base,
                    explicit_ai_ops,
                    has_scripted_ops,
                    current_turn_num,
                    auto_ai_ran: &mut auto_ai_ran,
                    players: &players,
                    hydration,
                    lands_played_turn: &mut lands_played_turn,
                    mana_pool: &mana_pool,
                    next_oid: &mut next_oid,
                    state: &mut state,
                    obj_names: &mut obj_names,
                    obj_owners: &mut obj_owners,
                    obj_is_token: &mut obj_is_token,
                    obj_keywords: &mut obj_keywords,
                    obj_keyword_names: &mut obj_keyword_names,
                    obj_ext_keywords: &mut obj_ext_keywords,
                    obj_named_counters: &mut obj_named_counters,
                });
                if is_ai_base && !explicit_ai_ops && !ai_combat_ran && pending_attacks.is_empty() {
                    let def = default_opponent(&players, PlayerId(0));
                    let ai_atks = run_ai_combat_attackers(
                        PlayerId(0),
                        def,
                        1,
                        hydration,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &state,
                    );
                    pending_attacks.extend(ai_atks);
                    ai_combat_ran = true;
                }
                // Resolve queued combat once right before the first assertion.
                if !combat_resolved
                    && !pending_pw_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_pw_attacks(
                        file_label,
                        test_id,
                        ops_executed,
                        &players,
                        &pending_pw_attacks,
                        hydration,
                        &mut state,
                    )
                {
                    return err_res;
                }
                if !combat_resolved && !pending_pw_attacks.is_empty() && pending_attacks.is_empty()
                {
                    combat_resolved = true;
                }
                if !combat_resolved
                    && !pending_attacks.is_empty()
                    && let Some(err_res) = resolve_pending_combat(
                        file_label,
                        test_id,
                        ops_executed,
                        &pending_attacks,
                        &pending_blocks,
                        &obj_keywords,
                        &obj_ext_keywords,
                        &mut state,
                    )
                {
                    return err_res;
                }
                combat_resolved = true;

                assertions_checked += 1;
                match op {
                    LiveExecIrOp::AssertLife { player, expected } => {
                        let actual = state
                            .players
                            .get(&player.to_player_id())
                            .map_or(0, |p| p.life);
                        if actual != *expected && first_mismatch.is_none() {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertLife".to_owned(),
                                expected: expected.to_string(),
                                actual: actual.to_string(),
                            });
                        }
                    }
                    LiveExecIrOp::AssertPermanentCount {
                        player,
                        card_name,
                        expected,
                    } => {
                        let actual = count_in_zone(
                            &state,
                            &obj_names,
                            ZoneKind::Battlefield,
                            Some(player.to_player_id()),
                            card_name.as_deref(),
                        );
                        if actual != *expected && first_mismatch.is_none() {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertPermanentCount".to_owned(),
                                expected: expected.to_string(),
                                actual: actual.to_string(),
                            });
                        }
                    }
                    LiveExecIrOp::AssertGraveyardCount {
                        player,
                        card_name,
                        expected,
                    } => {
                        let actual = count_in_zone(
                            &state,
                            &obj_names,
                            ZoneKind::Graveyard,
                            Some(player.to_player_id()),
                            card_name.as_deref(),
                        );
                        if actual != *expected && first_mismatch.is_none() {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertGraveyardCount".to_owned(),
                                expected: expected.to_string(),
                                actual: actual.to_string(),
                            });
                        }
                    }
                    LiveExecIrOp::AssertHandCount {
                        player,
                        card_name,
                        expected,
                    } => {
                        let actual = count_in_zone(
                            &state,
                            &obj_names,
                            ZoneKind::Hand,
                            Some(player.to_player_id()),
                            card_name.as_deref(),
                        );
                        if actual != *expected && first_mismatch.is_none() {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertHandCount".to_owned(),
                                expected: expected.to_string(),
                                actual: actual.to_string(),
                            });
                        }
                    }
                    LiveExecIrOp::AssertPowerToughness {
                        player,
                        card_name,
                        expected_power,
                        expected_toughness,
                    } => {
                        let pt_perm_oid =
                            find_perm_by_name(&state, player.to_player_id(), card_name);
                        if lookup_card_hydrated(card_name, hydration).is_none()
                            && !pt_perm_oid.is_some_and(|oid| obj_is_token.contains(&oid))
                        {
                            return unsupported_result(
                                file_label,
                                test_id,
                                format!("unknown_card_stats:{}", card_name.to_ascii_lowercase()),
                                ops_executed,
                            );
                        }
                        let actual = pt_perm_oid
                            .and_then(|oid| state.permanents.get(&oid))
                            .map(|p| (p.effective_power(), p.effective_toughness()));
                        if actual != Some((*expected_power, *expected_toughness))
                            && first_mismatch.is_none()
                        {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertPowerToughness".to_owned(),
                                expected: format!("{expected_power}/{expected_toughness}"),
                                actual: format!("{actual:?}"),
                            });
                        }
                    }
                    LiveExecIrOp::AssertTapped {
                        player,
                        card_name,
                        expected,
                    } => {
                        let norm = card_name.to_ascii_lowercase();
                        let actual = state
                            .permanents
                            .values()
                            .find(|p| {
                                p.card_def_id.as_str().to_ascii_lowercase() == norm
                                    && player.is_none_or(|s| p.controller == s.to_player_id())
                            })
                            .map(|p| p.tapped_state == TapState::Tapped);
                        if actual != Some(*expected) && first_mismatch.is_none() {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertTapped".to_owned(),
                                expected: expected.to_string(),
                                actual: format!("{actual:?}"),
                            });
                        }
                    }
                    LiveExecIrOp::AssertExileCount {
                        player,
                        card_name,
                        expected,
                    } => {
                        let norm = card_name.as_deref().map(str::to_ascii_lowercase);
                        let zid = zone_key(ZoneKind::Exile, None);
                        let actual = state.zones.get(&zid).map_or(0, |z| {
                            z.objects()
                                .iter()
                                .filter(|oid| {
                                    let owner_ok = player.is_none_or(|s| {
                                        obj_owners.get(oid).copied() == Some(s.to_player_id())
                                    });
                                    let name_ok = norm.as_deref().is_none_or(|n| {
                                        obj_names
                                            .get(oid)
                                            .is_some_and(|nm| card_name_matches_filter(nm, n))
                                    });
                                    owner_ok && name_ok
                                })
                                .count()
                        });
                        if actual != *expected && first_mismatch.is_none() {
                            first_mismatch = Some(LiveExecMismatch {
                                test_id: test_id.to_owned(),
                                kind: "assertExileCount".to_owned(),
                                expected: expected.to_string(),
                                actual: actual.to_string(),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    let (bucket, primary_reason) = if expect_execute_error {
        if first_mismatch.is_some() {
            (LiveExecBucket::Pass, "ok:expected_error_caught".to_owned())
        } else {
            (
                LiveExecBucket::EngineMismatch,
                "expected_error_not_thrown".to_owned(),
            )
        }
    } else {
        match &first_mismatch {
            None => (LiveExecBucket::Pass, "ok".to_owned()),
            Some(m) => (
                LiveExecBucket::EngineMismatch,
                format!("{}:exp={}:act={}", m.kind, m.expected, m.actual),
            ),
        }
    };

    let mut bytes = Vec::new();
    bytes.extend_from_slice(test_id.as_bytes());
    bytes.extend_from_slice(bucket.as_str().as_bytes());
    bytes.extend_from_slice(&(ops_executed as u64).to_le_bytes());
    bytes.extend_from_slice(&(assertions_checked as u64).to_le_bytes());
    LiveExecTestResult {
        file_label: file_label.to_owned(),
        test_id: test_id.to_owned(),
        bucket,
        ops_executed,
        assertions_checked,
        primary_reason,
        mismatch: first_mismatch,
        receipt_digest: fnv1a_64(&bytes),
    }
}

/// Executes all `@Test` methods across an in-memory collection of `(file_label, java_source)`.
#[must_use]
pub fn execute_java_sources(
    sources: &[(String, String)],
    limit: Option<usize>,
) -> LiveBatchExecReport {
    let empty = BTreeMap::new();
    execute_java_sources_with_hydration(sources, limit, &empty)
}

/// Executes all `@Test` methods across `(file_label, java_source)` with optional runtime
/// MTGJSON [`OracleHydration`] metadata overlays.
#[must_use]
pub fn execute_java_sources_with_hydration(
    sources: &[(String, String)],
    limit: Option<usize>,
    hydration: &BTreeMap<String, OracleHydration>,
) -> LiveBatchExecReport {
    let mut bucket_counts: BTreeMap<String, usize> = BTreeMap::new();
    for b in [
        LiveExecBucket::Pass,
        LiveExecBucket::EngineMismatch,
        LiveExecBucket::UnsupportedCall,
    ] {
        let _ = bucket_counts.insert(b.as_str().to_owned(), 0);
    }
    let mut mismatch_freq: BTreeMap<String, usize> = BTreeMap::new();
    let mut unsupported_freq: BTreeMap<String, usize> = BTreeMap::new();
    let mut mismatch_samples: Vec<LiveExecTestResult> = Vec::new();
    let mut tests_executed = 0usize;
    let mut digest_bytes = Vec::new();

    'outer: for (label, src) in sources {
        let inlined_src = inline_private_helpers(src);
        let class_consts = extract_class_string_consts(&inlined_src);
        let cases = split_junit_test_methods(label, &inlined_src);
        for case in cases {
            if let Some(max) = limit
                && tests_executed >= max
            {
                break 'outer;
            }
            let test_id = format!("{}::{}", case.class_name, case.method_name);
            let res = execute_single_java_test_with_hydration(
                label,
                &test_id,
                &case.base_class,
                &case.body,
                &class_consts,
                hydration,
            );
            tests_executed += 1;
            *bucket_counts
                .entry(res.bucket.as_str().to_owned())
                .or_insert(0) += 1;
            digest_bytes.extend_from_slice(&res.receipt_digest.to_le_bytes());

            match res.bucket {
                LiveExecBucket::Pass => {}
                LiveExecBucket::EngineMismatch => {
                    *mismatch_freq.entry(res.primary_reason.clone()).or_insert(0) += 1;
                    if mismatch_samples.len() < 40 {
                        mismatch_samples.push(res);
                    }
                }
                LiveExecBucket::UnsupportedCall => {
                    *unsupported_freq
                        .entry(res.primary_reason.clone())
                        .or_insert(0) += 1;
                }
            }
        }
    }

    let rank = |map: BTreeMap<String, usize>, top_n: usize| -> Vec<LiveExecRankEntry> {
        let mut items: Vec<LiveExecRankEntry> = map
            .into_iter()
            .map(|(key, count)| LiveExecRankEntry { key, count })
            .collect();
        items.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.key.cmp(&b.key)));
        items.truncate(top_n);
        items
    };

    LiveBatchExecReport {
        schema_version: 1,
        files_scanned: sources.len(),
        tests_executed,
        bucket_counts,
        top_mismatch_signatures: rank(mismatch_freq, 30),
        top_unsupported_calls: rank(unsupported_freq, 30),
        mismatch_samples,
        digest_hex: format!("{:016x}", fnv1a_64(&digest_bytes)),
    }
}

fn collect_java_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<PathBuf>,
) -> Result<(), XmageOracleError> {
    let entries = fs::read_dir(dir).map_err(|err| XmageOracleError::SyntaxError {
        format: "xmage_live_exec",
        line: 1,
        message: format!("failed to read directory {}: {err}", dir.display()),
    })?;
    for entry in entries {
        let entry = entry.map_err(|err| XmageOracleError::SyntaxError {
            format: "xmage_live_exec",
            line: 1,
            message: format!("failed to read entry under {}: {err}", root.display()),
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_java_files(root, &path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("java") {
            out.push(path);
        }
    }
    Ok(())
}

/// Scans `dir` recursively for `.java` test files and executes them honestly.
pub fn execute_corpus_dir(
    dir: &Path,
    limit: Option<usize>,
) -> Result<LiveBatchExecReport, XmageOracleError> {
    let empty = BTreeMap::new();
    execute_corpus_dir_with_hydration(dir, limit, &empty)
}

/// Scans `dir` recursively for `.java` test files and executes them with optional runtime
/// MTGJSON [`OracleHydration`] metadata overlays.
pub fn execute_corpus_dir_with_hydration(
    dir: &Path,
    limit: Option<usize>,
    hydration: &BTreeMap<String, OracleHydration>,
) -> Result<LiveBatchExecReport, XmageOracleError> {
    execute_corpus_dir_with_filter_and_hydration(dir, limit, None, hydration)
}

/// Scans `dir` recursively for `.java` test files, optionally keeping only relative paths
/// containing `filter_path`, and executes them with runtime [`OracleHydration`] overlays.
pub fn execute_corpus_dir_with_filter_and_hydration(
    dir: &Path,
    limit: Option<usize>,
    filter_path: Option<&str>,
    hydration: &BTreeMap<String, OracleHydration>,
) -> Result<LiveBatchExecReport, XmageOracleError> {
    let mut files = Vec::new();
    collect_java_files(dir, dir, &mut files)?;
    files.sort();
    let filter_norm = filter_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.replace('\\', "/").to_ascii_lowercase());
    let mut sources = Vec::with_capacity(files.len());
    for path in files {
        let label = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        if let Some(ref needle) = filter_norm
            && !label.to_ascii_lowercase().contains(needle)
        {
            continue;
        }
        if let Ok(text) = fs::read_to_string(&path) {
            sources.push((label, text));
        }
    }
    Ok(execute_java_sources_with_hydration(
        &sources, limit, hydration,
    ))
}

/// Renders a concise Markdown report for [`LiveBatchExecReport`].
#[must_use]
pub fn render_live_exec_markdown(report: &LiveBatchExecReport) -> String {
    let mut md = String::new();
    md.push_str("# Live Batch Execution Report\n\n");
    md.push_str(&format!("- Schema version: `{}`\n", report.schema_version));
    md.push_str(&format!(
        "- Java files scanned: `{}`\n",
        report.files_scanned
    ));
    md.push_str(&format!("- Tests executed: `{}`\n", report.tests_executed));
    md.push_str(&format!(
        "- Digest (FNV-1a 64): `{}`\n\n",
        report.digest_hex
    ));

    md.push_str("## Bucket Counts\n\n| Bucket | Count |\n| --- | ---: |\n");
    for (bucket, count) in &report.bucket_counts {
        md.push_str(&format!("| `{bucket}` | {count} |\n"));
    }

    md.push_str(
        "\n## Top Mismatch Signatures\n\n| Rank | Signature | Count |\n| ---: | --- | ---: |\n",
    );
    for (i, item) in report.top_mismatch_signatures.iter().enumerate() {
        md.push_str(&format!(
            "| {} | `{}` | {} |\n",
            i + 1,
            item.key,
            item.count
        ));
    }

    md.push_str("\n## Top Unsupported Calls / Reasons\n\n| Rank | Reason | Count |\n| ---: | --- | ---: |\n");
    for (i, item) in report.top_unsupported_calls.iter().enumerate() {
        md.push_str(&format!(
            "| {} | `{}` | {} |\n",
            i + 1,
            item.key,
            item.count
        ));
    }

    md.push_str("\n## Mismatch Samples\n\n| Test | Reason | File |\n| --- | --- | --- |\n");
    for s in &report.mismatch_samples {
        md.push_str(&format!(
            "| `{}` | `{}` | `{}` |\n",
            s.test_id, s.primary_reason, s.file_label
        ));
    }

    md
}
