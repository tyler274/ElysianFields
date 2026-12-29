//! MTG Arena 11-step phase rail, HSR character emote wheel, and combat choreography preview
//! projections powered by `ef-turn-phase-cinema-ux` and `ef-combat-choreography-ux`.

#![forbid(unsafe_code)]

use ef_combat_choreography_ux::{
    AttackTarget as UxAttackTarget, CombatCreature, CombatPrediction, CombatRole,
    CombatUxController, DefenderState, Keyword as UxKeyword, OutcomeBadge, ViewportPoint,
};
use ef_commander_live_session::{CardView, RedactedTableSnapshot};
use ef_mtg_rules::{
    AttackerDeclaration, BeginningStep, CardKind, CombatStep, CommanderStatus, EndingStep,
    KeywordAbility, ObjectId, Phase, PlayerId, SummoningSickness,
};
use ef_turn_phase_cinema_ux::{
    EmoteDispatchOutcome, EmoteKind, EmoteWheelController, PhaseRailState, PhaseRailStep,
    SlotStopPin, StopPinScope,
};
use serde::{Deserialize, Serialize};

/// One entry in the 11-step interactive Arena phase rail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRailSlotSnapshot {
    /// Machine-readable step code (matches `PhaseRailStep` serde variant).
    pub step: PhaseRailStep,
    /// Full accessible step label.
    pub label: String,
    /// Compact label for the rail pill (`Untap`, `Upkeep`, `Draw`, `Main 1`, etc.).
    pub rail_label: String,
    /// Two-letter Arena short code (`UT`, `UP`, ...).
    pub short_label: String,
    /// Zero-based rail position (`0..=10`).
    pub index: u8,
    /// `"passed"`, `"active"`, or `"upcoming"`.
    pub timeline: String,
    /// `"none"`, `"own"`, `"opponent"`, or `"both"`.
    pub stop_pin: String,
    /// Whether the viewer currently has a stop pin enabled for this turn owner.
    pub is_pinned: bool,
    /// Whether this step is the active step on the rail.
    pub is_active: bool,
    /// Whether this step belongs to the combat phase.
    pub is_combat: bool,
}

/// Complete 11-step phase rail view exposed in `WasmSnapshot`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhaseRailView {
    /// Active turn number.
    pub turn_number: u32,
    /// Active player seat.
    pub active_seat: u8,
    /// Currently active step on the 11-step rail.
    pub active_step: PhaseRailStep,
    /// Ordered 11 slots (`Untap` ..= `Cleanup`).
    pub slots: Vec<PhaseRailSlotSnapshot>,
}

/// One selectable option in the 10-emote HSR character emote wheel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteOptionView {
    /// Enum variant for `SendEmote`.
    pub kind: EmoteKind,
    /// Stable snake_case code.
    pub code: String,
    /// Player-facing bubble & button text.
    pub label: String,
}

/// Floating speech bubble currently active over a player seat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveEmoteBubble {
    /// Monotonic emote event ID.
    pub id: u64,
    /// Sending seat ID.
    pub seat: u8,
    /// Emote enum variant.
    pub kind: EmoteKind,
    /// Display bubble text.
    pub text: String,
    /// Timestamp when emitted (ms since controller clock start).
    pub timestamp_ms: u64,
    /// Expiration timestamp (ms).
    pub display_until_ms: u64,
}

/// Emote wheel catalog, active floating bubbles, and anti-spam status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmoteWheelView {
    /// All 10 HSR / Commander wheel emotes.
    pub options: Vec<EmoteOptionView>,
    /// Currently visible unmuted speech bubbles.
    pub active_bubbles: Vec<ActiveEmoteBubble>,
    /// Remaining anti-spam tokens for the human seat in the current 10s window.
    pub remaining_quota: u32,
    /// Optional anti-spam notice when rate-limited.
    #[serde(default)]
    pub rate_limit_notice: Option<String>,
    /// Total rate-limited attempts.
    pub rate_limited_count: u64,
}

/// Compact per-creature badge summary emitted by `ef-combat-choreography-ux`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatBadgeView {
    /// Backing object ID (parsed from creature ID string).
    pub object_id: ObjectId,
    /// Creature display name.
    pub name: String,
    /// Owning seat ID.
    pub controller: u8,
    /// `"attacker"`, `"blocker"`, or `"idle"`.
    pub role: String,
    /// Total damage dealt by this creature in combat.
    pub damage_dealt_total: u32,
    /// Damage directed at the defending player.
    pub damage_to_player: u32,
    /// Whether the creature is predicted to die (Skull badge).
    pub dies: bool,
    /// Whether the creature deals lethal player or commander damage (Crown badge).
    pub lethal_crown: bool,
    /// Compact badge strings for UI rendering.
    pub badges: Vec<String>,
}

/// Predicted combat damage summary for the Combat Quick Bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatPreviewView {
    /// Whether the current phase is Precombat Main or Combat with human creatures available.
    pub show_quick_bar: bool,
    /// Whether the human player can immediately click `Attack All`.
    pub can_attack_all: bool,
    /// Count of human creatures legally able to attack right now.
    pub legal_attacker_count: usize,
    /// Default target opponent seat ID used for `Attack All` / preview.
    #[serde(default)]
    pub default_defender_seat: Option<u8>,
    /// Total predicted combat damage to the defending seat(s).
    pub total_predicted_damage: u32,
    /// Whether any defender faces lethal combat damage.
    pub any_lethal: bool,
    /// Per-creature predicted outcomes and Skull/Crown badge flags.
    pub creatures: Vec<CombatBadgeView>,
    /// Raw deterministic digest from `ef-combat-choreography-ux`.
    pub digest: String,
}

/// Maps an `ef-mtg-rules::Phase` onto the 11-step Arena phase rail.
#[must_use]
pub const fn phase_to_rail_step(phase: Phase) -> PhaseRailStep {
    match phase {
        Phase::Beginning(BeginningStep::Untap) => PhaseRailStep::Untap,
        Phase::Beginning(BeginningStep::Upkeep) => PhaseRailStep::Upkeep,
        Phase::Beginning(BeginningStep::Draw) => PhaseRailStep::Draw,
        Phase::PrecombatMain => PhaseRailStep::Main1,
        Phase::Combat(CombatStep::BeginningOfCombat) => PhaseRailStep::BeginCombat,
        Phase::Combat(CombatStep::DeclareAttackers) => PhaseRailStep::DeclareAttackers,
        Phase::Combat(CombatStep::DeclareBlockers) => PhaseRailStep::DeclareBlockers,
        Phase::Combat(CombatStep::CombatDamage | CombatStep::EndOfCombat) => {
            PhaseRailStep::CombatDamage
        }
        Phase::PostcombatMain => PhaseRailStep::Main2,
        Phase::Ending(EndingStep::End) => PhaseRailStep::EndStep,
        Phase::Ending(EndingStep::Cleanup) => PhaseRailStep::Cleanup,
    }
}

/// Compact display label matching the 11-step Arena rail layout.
#[must_use]
pub const fn rail_step_display_label(step: PhaseRailStep) -> &'static str {
    match step {
        PhaseRailStep::Untap => "Untap",
        PhaseRailStep::Upkeep => "Upkeep",
        PhaseRailStep::Draw => "Draw",
        PhaseRailStep::Main1 => "Main 1",
        PhaseRailStep::BeginCombat => "Begin Combat",
        PhaseRailStep::DeclareAttackers => "Attackers",
        PhaseRailStep::DeclareBlockers => "Blockers",
        PhaseRailStep::CombatDamage => "Damage",
        PhaseRailStep::Main2 => "Main 2",
        PhaseRailStep::EndStep => "End",
        PhaseRailStep::Cleanup => "Cleanup",
    }
}

/// Parses a `PhaseRailStep` from a flexible string (variant name, label, or short code).
#[must_use]
pub fn parse_phase_rail_step(raw: &str) -> Option<PhaseRailStep> {
    let key = raw.trim().to_ascii_lowercase().replace([' ', '-', '_'], "");
    match key.as_str() {
        "untap" | "ut" => Some(PhaseRailStep::Untap),
        "upkeep" | "up" => Some(PhaseRailStep::Upkeep),
        "draw" | "dr" => Some(PhaseRailStep::Draw),
        "main1" | "firstmain" | "precombatmain" | "m1" => Some(PhaseRailStep::Main1),
        "begincombat" | "beginningofcombat" | "bc" => Some(PhaseRailStep::BeginCombat),
        "attackers" | "declareattackers" | "da" => Some(PhaseRailStep::DeclareAttackers),
        "blockers" | "declareblockers" | "db" => Some(PhaseRailStep::DeclareBlockers),
        "damage" | "combatdamage" | "cd" => Some(PhaseRailStep::CombatDamage),
        "main2" | "secondmain" | "postcombatmain" | "m2" => Some(PhaseRailStep::Main2),
        "end" | "endstep" | "es" => Some(PhaseRailStep::EndStep),
        "cleanup" | "cl" => Some(PhaseRailStep::Cleanup),
        _ => None,
    }
}

/// Parses an `EmoteKind` from its enum name, snake_case code, or label.
#[must_use]
pub fn parse_emote_kind(raw: &str) -> Option<EmoteKind> {
    let key = raw
        .trim()
        .to_ascii_lowercase()
        .replace([' ', '-', '_', '!', '?', '.'], "");
    EmoteKind::ALL.into_iter().find(|k| {
        let code_key = k.code().replace('_', "");
        let label_key = k
            .label()
            .to_ascii_lowercase()
            .replace([' ', '-', '_', '!', '?', '.'], "");
        code_key == key || label_key == key
    })
}

/// Builds the ordered 11-step phase rail projection synchronized to the live match snapshot.
#[must_use]
pub fn build_phase_rail_view(
    rail: &PhaseRailState,
    table_snapshot: Option<&RedactedTableSnapshot>,
    viewer_seat: u8,
) -> PhaseRailView {
    let (turn_number, active_seat, active_step) = match table_snapshot {
        Some(snap) => (
            snap.turn_number,
            u8::try_from(snap.active_player.0).unwrap_or(0),
            phase_to_rail_step(snap.phase),
        ),
        None => (rail.turn_number, rail.active_seat, rail.active_step),
    };

    let active_idx = active_step.index();
    let slots = PhaseRailStep::ALL
        .into_iter()
        .map(|step| {
            let idx = step.index();
            let timeline = if idx < active_idx {
                "passed"
            } else if idx == active_idx {
                "active"
            } else {
                "upcoming"
            };
            let pin = rail.stops.get(&viewer_seat).map_or(SlotStopPin::None, |s| {
                let own = s.own_stops.contains(&step);
                let opp = s.opponent_stops.contains(&step);
                match (own, opp) {
                    (false, false) => SlotStopPin::None,
                    (true, false) => SlotStopPin::Own,
                    (false, true) => SlotStopPin::Opponent,
                    (true, true) => SlotStopPin::Both,
                }
            });
            let stop_pin = match pin {
                SlotStopPin::None => "none",
                SlotStopPin::Own => "own",
                SlotStopPin::Opponent => "opponent",
                SlotStopPin::Both => "both",
            };
            let is_own_turn = viewer_seat == active_seat;
            let is_pinned = matches!(
                (pin, is_own_turn),
                (SlotStopPin::Both, _) | (SlotStopPin::Own, true) | (SlotStopPin::Opponent, false)
            );
            PhaseRailSlotSnapshot {
                step,
                label: step.label().to_owned(),
                rail_label: rail_step_display_label(step).to_owned(),
                short_label: step.short_label().to_owned(),
                index: idx as u8,
                timeline: timeline.to_owned(),
                stop_pin: stop_pin.to_owned(),
                is_pinned,
                is_active: step == active_step,
                is_combat: step.is_combat(),
            }
        })
        .collect();

    PhaseRailView {
        turn_number,
        active_seat,
        active_step,
        slots,
    }
}

/// Toggles a phase stop pin for `viewer_seat` on `step` using `StopPinScope::Both`.
pub fn toggle_phase_stop_pin(
    rail: &mut PhaseRailState,
    viewer_seat: u8,
    step: PhaseRailStep,
) -> bool {
    rail.toggle_stop_pin(viewer_seat, step, StopPinScope::Both)
}

/// Builds the 10-emote wheel catalog and current active speech bubbles.
#[must_use]
pub fn build_emote_wheel_view(
    emotes: &mut EmoteWheelController,
    viewer_seat: u8,
    now_ms: u64,
    rate_limit_notice: Option<&str>,
) -> EmoteWheelView {
    let _ = emotes.prune_expired(now_ms);
    let options = EmoteKind::ALL
        .into_iter()
        .map(|kind| EmoteOptionView {
            kind,
            code: kind.code().to_owned(),
            label: kind.label().to_owned(),
        })
        .collect();
    let active_bubbles = emotes
        .visible_emotes(now_ms)
        .into_iter()
        .map(|ev| ActiveEmoteBubble {
            id: ev.id,
            seat: ev.seat,
            kind: ev.kind,
            text: ev.text.clone(),
            timestamp_ms: ev.timestamp_ms,
            display_until_ms: ev.display_until_ms,
        })
        .collect();
    let remaining_quota = emotes.remaining_quota(viewer_seat, now_ms);

    EmoteWheelView {
        options,
        active_bubbles,
        remaining_quota,
        rate_limit_notice: rate_limit_notice.map(ToOwned::to_owned),
        rate_limited_count: emotes.rate_limited_count,
    }
}

/// Dispatches an emote through `EmoteWheelController`, enforcing the 3-per-10s limiter.
pub fn dispatch_wheel_emote(
    emotes: &mut EmoteWheelController,
    seat: u8,
    kind: EmoteKind,
    now_ms: u64,
) -> EmoteDispatchOutcome {
    emotes.send_emote(seat, kind, now_ms)
}

const fn map_keyword(kw: KeywordAbility) -> Option<UxKeyword> {
    match kw {
        KeywordAbility::Flying => Some(UxKeyword::Flying),
        KeywordAbility::Reach => Some(UxKeyword::Reach),
        KeywordAbility::FirstStrike => Some(UxKeyword::FirstStrike),
        KeywordAbility::Trample => Some(UxKeyword::Trample),
        KeywordAbility::Deathtouch => Some(UxKeyword::Deathtouch),
        KeywordAbility::Lifelink => Some(UxKeyword::Lifelink),
        KeywordAbility::Vigilance => Some(UxKeyword::Vigilance),
        KeywordAbility::Haste => Some(UxKeyword::Haste),
        KeywordAbility::Defender => Some(UxKeyword::Defender),
        KeywordAbility::Menace => Some(UxKeyword::Menace),
    }
}

fn to_combat_creature(card: &CardView) -> Option<CombatCreature> {
    if card.kind != CardKind::Creature {
        return None;
    }
    let (power, toughness) = card.power_toughness.unwrap_or((1, 1));
    let mut creature = CombatCreature::new(
        card.object_id.0.to_string(),
        card.name.clone(),
        u8::try_from(card.controller.0).unwrap_or(0),
        power,
        toughness,
    );
    creature.marked_damage = card.marked_damage;
    creature.tapped = card.tapped;
    creature.summoning_sick = card.summoning_sickness == SummoningSickness::Sick;
    creature.is_commander = card.commander_status == CommanderStatus::Commander;
    for &kw in &card.keywords {
        if let Some(ux_kw) = map_keyword(kw) {
            creature.keywords.insert(ux_kw);
        }
    }
    Some(creature)
}

/// Computes the default opponent seat ID to target with `Attack All` / preview.
#[must_use]
pub fn default_opponent_seat(
    snap: &RedactedTableSnapshot,
    human_seat: PlayerId,
) -> Option<PlayerId> {
    snap.seats
        .iter()
        .find(|s| s.player != human_seat && s.life > 0)
        .map(|s| s.player)
}

/// Builds legal `AttackerDeclaration`s for all eligible human creatures against `defender`.
#[must_use]
pub fn build_attack_all_declarations(
    snap: &RedactedTableSnapshot,
    human_seat: PlayerId,
    defender: PlayerId,
) -> Vec<AttackerDeclaration> {
    let Some(seat) = snap.seats.iter().find(|s| s.player == human_seat) else {
        return Vec::new();
    };
    let mut ux = CombatUxController::new();
    let defender_u8 = u8::try_from(defender.0).unwrap_or(1);
    ux.register_defender(DefenderState::new(
        defender_u8,
        40,
        ViewportPoint::new(5_000, 1_500),
    ));
    for card in &seat.battlefield {
        if let Some(c) = to_combat_creature(card) {
            ux.register_creature(c);
        }
    }
    let human_u8 = u8::try_from(human_seat.0).unwrap_or(0);
    ux.attack_all_legal(human_u8, defender_u8)
        .into_iter()
        .filter_map(|id| id.parse::<u64>().ok())
        .map(|object_id| AttackerDeclaration {
            attacker: ObjectId(object_id),
            defender,
        })
        .collect()
}

/// Projects the current combat choreography preview (predicted damage + Skull/Crown badges).
#[must_use]
pub fn build_combat_preview(
    snap: &RedactedTableSnapshot,
    human_seat: PlayerId,
) -> CombatPreviewView {
    let mut ux = CombatUxController::new();
    for seat in &snap.seats {
        let seat_u8 = u8::try_from(seat.player.0).unwrap_or(0);
        let anchor_y = if seat_u8 == 0 { 8_500 } else { 1_500 };
        let anchor_x = match seat_u8 {
            1 => 2_000,
            2 => 5_000,
            3 => 8_000,
            _ => 5_000,
        };
        ux.register_defender(DefenderState::new(
            seat_u8,
            seat.life,
            ViewportPoint::new(anchor_x, anchor_y),
        ));
        for card in &seat.battlefield {
            if let Some(c) = to_combat_creature(card) {
                ux.register_creature(c);
            }
        }
    }

    let human_u8 = u8::try_from(human_seat.0).unwrap_or(0);
    let default_def = default_opponent_seat(snap, human_seat);
    let default_def_u8 = default_def.map(|p| u8::try_from(p.0).unwrap_or(1));

    let legal_attacker_count = ux
        .creatures()
        .values()
        .filter(|c| c.controller == human_u8 && c.can_attack())
        .count();

    let in_combat_or_main1 = matches!(snap.phase, Phase::PrecombatMain | Phase::Combat(_));
    let human_has_creatures = ux.creatures().values().any(|c| c.controller == human_u8);
    let has_declared_attackers = !snap.combat.attackers.is_empty();
    let show_quick_bar = (in_combat_or_main1 && human_has_creatures) || has_declared_attackers;
    let can_attack_all = snap.active_player == human_seat
        && snap.phase == Phase::Combat(CombatStep::DeclareAttackers)
        && legal_attacker_count > 0
        && default_def.is_some();

    if has_declared_attackers {
        for decl in &snap.combat.attackers {
            let atk_id = decl.attacker.0.to_string();
            let target = UxAttackTarget::Player {
                seat: u8::try_from(decl.defender.0).unwrap_or(1),
            };
            let _ = ux.declare_attacker(&atk_id, target);
        }
        for blk in &snap.combat.blockers {
            let _ = ux.declare_blocker(&blk.blocker.0.to_string(), &blk.attacker.0.to_string());
        }
    } else if show_quick_bar && let Some(target_seat) = default_def_u8 {
        // Hypothetical "Attack All" preview so players see Skull/Crown badges before declaring.
        let _ = ux.attack_all_legal(human_u8, target_seat);
    }

    let prediction: CombatPrediction = ux.predict_combat_outcomes();
    let total_predicted_damage = prediction
        .defenders
        .iter()
        .map(|d| d.combat_damage_taken)
        .sum();
    let any_lethal = prediction
        .defenders
        .iter()
        .any(|d| d.lethal_by_life || d.lethal_by_commander);

    let creatures = prediction
        .creatures
        .into_iter()
        .filter(|c| c.role != CombatRole::Idle)
        .map(|c| {
            let lethal_crown = c.badges.iter().any(|b| {
                matches!(
                    b,
                    OutcomeBadge::LethalToDefender | OutcomeBadge::LethalCommanderDamage(_)
                )
            });
            let badges = c
                .badges
                .iter()
                .map(|b| match b {
                    OutcomeBadge::DiesInCombat => "Skull: Dies".to_owned(),
                    OutcomeBadge::SurvivesWithDamage(d) => format!("Dmg {d}"),
                    OutcomeBadge::TramplesFor(d) => format!("Trample {d}"),
                    OutcomeBadge::LifelinkGain(g) => format!("+{g} Life"),
                    OutcomeBadge::LethalToDefender => "Crown: Lethal".to_owned(),
                    OutcomeBadge::LethalCommanderDamage(d) => format!("Crown: Cmd {d}/21"),
                    OutcomeBadge::UnblockedFor(d) => format!("Unblocked {d}"),
                    OutcomeBadge::PlaneswalkerDestroyed => "PW KO".to_owned(),
                    OutcomeBadge::VigilanceRemainsUntapped => "Vigilance".to_owned(),
                    OutcomeBadge::IllegalBlockReason(_) => "Illegal Block".to_owned(),
                })
                .collect();
            let role = match c.role {
                CombatRole::Attacker => "attacker",
                CombatRole::Blocker => "blocker",
                CombatRole::Idle => "idle",
            };
            CombatBadgeView {
                object_id: ObjectId(c.creature_id.parse::<u64>().unwrap_or(0)),
                name: c.creature_name,
                controller: c.controller,
                role: role.to_owned(),
                damage_dealt_total: c.damage_dealt_total,
                damage_to_player: c.damage_to_player,
                dies: c.dies,
                lethal_crown,
                badges,
            }
        })
        .collect();

    CombatPreviewView {
        show_quick_bar,
        can_attack_all,
        legal_attacker_count,
        default_defender_seat: default_def_u8,
        total_predicted_damage,
        any_lethal,
        creatures,
        digest: prediction.digest,
    }
}
