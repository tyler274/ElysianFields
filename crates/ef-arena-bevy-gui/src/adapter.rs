//! Adapters uniting `ef-commander-live-session`, `ef-commander-tcp-net`, and `ef-arena-gui-state`.
//!
//! Provides:
//! - [`LiveSessionPodHandler`]: implements [`PodCommandHandler`] around [`CommanderLiveSession`].
//! - [`project_snapshot_to_gui_view`]: projects a per-seat [`RedactedTableSnapshot`] into [`GuiTableView`].
//! - [`project_mulligan_view`] and [`project_match_summary`]: build modal and post-match projections.
//! - [`gui_intent_to_client_command`]: translates UI intents into typed [`ClientCommand`] values.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use ef_arena_gui_state::{
    CardBadgeKind, CardKindFlag, CardZone, CombatStepMode, GuiActionIntent, GuiCardView,
    GuiTableView, LegalityStatus, LobbySeatStatus, LobbySeatView, LobbyView, LocalPlayerView,
    MatchSummaryView, MulliganView, OpponentPanelView, PhaseStop, SeatKind, SeatTurnState,
    StackItemView as GuiStackItemView, StandingEntry, TokenClusterView,
};
use ef_commander_live_session::{
    CardView, ClientCommand, CommanderDeckBlueprint, CommanderLiveSession, CustomDeckSubmission,
    DeckId, LobbyRulesetConfig, PublicSeatView, RedactedTableSnapshot, SeatConfig, SeatRole,
    SessionConfig, SessionPhase, StackItemView as SessionStackItemView, deck_by_id,
    partner_commander_for_deck,
};
use ef_commander_tcp_net::{LobbySeat, LobbySnapshot, PodCommandHandler};
use ef_format_ruleset_engine::EffectiveRuleset;
use ef_mtg_deckbuilder::CardCatalogSnapshot;
use ef_mtg_rules::{
    ActionTarget, AttackerDeclaration, BeginningStep, BlockerDeclaration, CardKind, Color,
    CombatStep, CommanderStatus, EndingStep, KeywordAbility, LossReason, ManaCost, ManaPool,
    ManaSymbol, ObjectId, Phase, PlayerId, PlayerStatus, SpellTiming, SummoningSickness,
    TargetRequirement,
};

use crate::ruleset_bridge::{
    apply_config_to_effective_ruleset, build_deckbuilder_catalog, default_effective_ruleset,
    effective_ruleset_to_config, validate_custom_deck_submission,
};

/// Converts an authoritative [`PlayerId`] (`1..=4`) back to a wire seat index (`0..=3`),
/// saturating at `u8::MAX` instead of wrapping for oversized IDs.
#[must_use]
pub const fn seat_u8(pid: PlayerId) -> u8 {
    let idx = pid.0.saturating_sub(1);
    if idx > u8::MAX as u32 {
        u8::MAX
    } else {
        idx as u8
    }
}

/// Converts a wire seat index (`0..=3`) to an authoritative [`PlayerId`] (`1..=4`),
/// avoiding collision with the `PlayerId(0)` system log sentinel.
#[must_use]
pub const fn seat_id(seat: u8) -> PlayerId {
    PlayerId(seat as u32 + 1)
}

/// Default deterministic seed used by [`LiveSessionPodHandler`] when none is supplied.
pub const DEFAULT_POD_SEED: u64 = 0xE175_1A4E_C0DE_0052;

/// Maps any GUI or protocol deck identifier string to a canonical [`DeckId`].
#[must_use]
pub fn deck_id_from_str(raw: &str) -> DeckId {
    let normalized = raw.trim().to_ascii_lowercase().replace('-', "_");
    match normalized.as_str() {
        "belobog_bastion" | "belobog_citadel" | "belobog_architects" | "belobog" => {
            DeckId::BelobogCitadel
        }
        "xianzhou_vanguard" | "xianzhou_luofu" | "xianzhou" => DeckId::XianzhouLuofu,
        "penacony_velvet" | "penacony_reverie" | "penacony_dream" | "penacony" => {
            DeckId::PenaconyReverie
        }
        _ => DeckId::AstralExpress,
    }
}

/// Maps a [`DeckId`] to the canonical deck slug used by `ef-arena-gui-state::default_decks`.
#[must_use]
pub const fn deck_slug_for_gui(deck_id: DeckId) -> &'static str {
    match deck_id {
        DeckId::AstralExpress => "astral-express",
        DeckId::BelobogCitadel => "belobog-bastion",
        DeckId::XianzhouLuofu => "xianzhou-vanguard",
        DeckId::PenaconyReverie => "penacony-velvet",
    }
}

/// Formats a [`ManaCost`] into standard brace notation (for example, `"{2}{W}{U}"`).
#[must_use]
pub fn format_mana_cost(cost: &ManaCost) -> String {
    if cost.symbols.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    for sym in &cost.symbols {
        match *sym {
            ManaSymbol::Generic(n) => {
                out.push('{');
                out.push_str(&n.to_string());
                out.push('}');
            }
            ManaSymbol::Colorless => out.push_str("{C}"),
            ManaSymbol::Colored(color) => {
                out.push('{');
                out.push(color.code());
                out.push('}');
            }
            ManaSymbol::Hybrid(a, b) => {
                out.push('{');
                out.push(a.code());
                out.push('/');
                out.push(b.code());
                out.push('}');
            }
            ManaSymbol::Phyrexian(color) => {
                out.push('{');
                out.push(color.code());
                out.push_str("/P}");
            }
            ManaSymbol::VariableX => out.push_str("{X}"),
        }
    }
    out
}

/// Formats a [`ManaPool`] into a compact readable summary string.
#[must_use]
pub fn format_mana_pool(pool: &ManaPool) -> String {
    let mut out = String::new();
    let entries = [
        (pool.white, 'W'),
        (pool.blue, 'U'),
        (pool.black, 'B'),
        (pool.red, 'R'),
        (pool.green, 'G'),
        (pool.colorless, 'C'),
    ];
    for (count, code) in entries {
        for _ in 0..count.min(6) {
            out.push('{');
            out.push(code);
            out.push('}');
        }
        if count > 6 {
            out.push_str(&format!("{{+{}}}", count - 6));
        }
    }
    if out.is_empty() {
        "Empty".to_owned()
    } else {
        out
    }
}

/// Computes total unspent mana currently floating in a [`ManaPool`].
#[must_use]
pub const fn mana_pool_total(pool: &ManaPool) -> u32 {
    pool.white
        .saturating_add(pool.blue)
        .saturating_add(pool.black)
        .saturating_add(pool.red)
        .saturating_add(pool.green)
        .saturating_add(pool.colorless)
}

/// Maps an [`ef_mtg_rules::Phase`] onto the 9-pill [`PhaseStop`] bar.
#[must_use]
pub const fn phase_to_phase_stop(phase: Phase) -> PhaseStop {
    match phase {
        Phase::Beginning(BeginningStep::Untap | BeginningStep::Upkeep) => PhaseStop::Upkeep,
        Phase::Beginning(BeginningStep::Draw) => PhaseStop::Draw,
        Phase::PrecombatMain => PhaseStop::Main1,
        Phase::Combat(CombatStep::BeginningOfCombat) => PhaseStop::Combat,
        Phase::Combat(CombatStep::DeclareAttackers) => PhaseStop::Attackers,
        Phase::Combat(CombatStep::DeclareBlockers) => PhaseStop::Blockers,
        Phase::Combat(CombatStep::CombatDamage | CombatStep::EndOfCombat) => PhaseStop::Damage,
        Phase::PostcombatMain => PhaseStop::Main2,
        Phase::Ending(EndingStep::End | EndingStep::Cleanup) => PhaseStop::End,
    }
}

/// Maps an [`ef_mtg_rules::Phase`] onto [`CombatStepMode`].
#[must_use]
pub const fn phase_to_combat_mode(phase: Phase) -> CombatStepMode {
    match phase {
        Phase::Combat(CombatStep::DeclareAttackers) => CombatStepMode::DeclareAttackers,
        Phase::Combat(CombatStep::DeclareBlockers) => CombatStepMode::DeclareBlockers,
        Phase::Combat(CombatStep::CombatDamage) => CombatStepMode::CombatDamage,
        _ => CombatStepMode::None,
    }
}

fn color_identity_from_card(card: &CardView) -> String {
    let mut colors = BTreeSet::new();
    for sym in &card.mana_cost.symbols {
        match *sym {
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => {
                let _ = colors.insert(c);
            }
            ManaSymbol::Hybrid(a, b) => {
                let _ = colors.insert(a);
                let _ = colors.insert(b);
            }
            ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => {}
        }
    }
    for &c in &card.mana_production {
        let _ = colors.insert(c);
    }
    let ordered = [
        Color::White,
        Color::Blue,
        Color::Black,
        Color::Red,
        Color::Green,
    ];
    let out: String = ordered
        .into_iter()
        .filter(|c| colors.contains(c))
        .map(Color::code)
        .collect();
    if out.is_empty() { "C".to_owned() } else { out }
}

fn card_type_line(card: &CardView) -> String {
    let prefix = if card.commander_status == CommanderStatus::Commander {
        "Legendary "
    } else {
        ""
    };
    let kind_str = match card.kind {
        CardKind::Land => "Land",
        CardKind::Creature => "Creature",
        CardKind::Instant => "Instant",
        CardKind::Sorcery => "Sorcery",
        CardKind::Artifact => "Artifact",
        CardKind::Enchantment => "Enchantment",
        CardKind::Planeswalker => "Planeswalker",
    };
    format!("{prefix}{kind_str}")
}

fn build_oracle_text(card: &CardView, commander_tax: u32) -> String {
    let mut lines: Vec<String> = Vec::new();
    if card.timing == SpellTiming::Instant && !matches!(card.kind, CardKind::Instant) {
        lines.push("Flash".to_owned());
    }
    if !card.keywords.is_empty() {
        let kws: Vec<&str> = card
            .keywords
            .iter()
            .map(|kw| match kw {
                KeywordAbility::Flying => "Flying",
                KeywordAbility::Reach => "Reach",
                KeywordAbility::FirstStrike => "First strike",
                KeywordAbility::Trample => "Trample",
                KeywordAbility::Deathtouch => "Deathtouch",
                KeywordAbility::Lifelink => "Lifelink",
                KeywordAbility::Vigilance => "Vigilance",
                KeywordAbility::Haste => "Haste",
                KeywordAbility::Defender => "Defender",
                KeywordAbility::Menace => "Menace",
            })
            .collect();
        lines.push(kws.join(", "));
    }
    if !card.mana_production.is_empty() {
        let mana_codes: String = card
            .mana_production
            .iter()
            .map(|c| format!("{{{}}}", c.code()))
            .collect();
        lines.push(format!("{{T}}: Add {mana_codes}."));
    }
    if !matches!(card.target_requirement, TargetRequirement::None) {
        lines.push(format!("Target: {:?}", card.target_requirement));
    }
    if let Some(effect) = &card.spell_effect {
        lines.push(format!("{effect:?}"));
    }
    if card.commander_status == CommanderStatus::Commander {
        lines.push(format!("Commander tax: +{commander_tax}"));
    }
    lines.join("\n")
}

fn build_card_badges(
    card: &CardView,
    attacking_ids: &BTreeSet<u64>,
    blocking_ids: &BTreeSet<u64>,
) -> Vec<CardBadgeKind> {
    let mut badges = Vec::new();
    if card.commander_status == CommanderStatus::Commander {
        badges.push(CardBadgeKind::Commander);
    }
    if card.plus_one_counters > 0 || card.marked_damage > 0 {
        badges.push(CardBadgeKind::Counter);
    }
    if card.summoning_sickness == SummoningSickness::Sick && card.kind == CardKind::Creature {
        badges.push(CardBadgeKind::SummoningSickness);
    }
    if card.tapped {
        badges.push(CardBadgeKind::Tapped);
    }
    if attacking_ids.contains(&card.object_id.0) {
        badges.push(CardBadgeKind::Attacking);
    }
    if blocking_ids.contains(&card.object_id.0) {
        badges.push(CardBadgeKind::Blocking);
    }
    for kw in &card.keywords {
        match kw {
            KeywordAbility::Flying => badges.push(CardBadgeKind::Flying),
            KeywordAbility::FirstStrike => badges.push(CardBadgeKind::FirstStrike),
            KeywordAbility::Deathtouch => badges.push(CardBadgeKind::Deathtouch),
            KeywordAbility::Lifelink => badges.push(CardBadgeKind::Lifelink),
            KeywordAbility::Vigilance => badges.push(CardBadgeKind::Vigilance),
            KeywordAbility::Trample => badges.push(CardBadgeKind::Trample),
            KeywordAbility::Haste => badges.push(CardBadgeKind::Haste),
            KeywordAbility::Reach | KeywordAbility::Defender | KeywordAbility::Menace => {}
        }
    }
    badges
}

/// Converts a single [`CardView`] from `ef-commander-live-session` into a [`GuiCardView`].
#[must_use]
pub fn card_view_to_gui(
    card: &CardView,
    zone: CardZone,
    commander_tax: u32,
    legality: LegalityStatus,
    attacking_ids: &BTreeSet<u64>,
    blocking_ids: &BTreeSet<u64>,
) -> GuiCardView {
    let kind_flag = if card.commander_status == CommanderStatus::Commander {
        CardKindFlag::Commander
    } else if card.kind == CardKind::Land {
        CardKindFlag::Land
    } else {
        CardKindFlag::Standard
    };

    let mut counters = BTreeMap::new();
    if card.plus_one_counters > 0 {
        counters.insert(
            "+1/+1".to_owned(),
            i32::try_from(card.plus_one_counters).unwrap_or(i32::MAX),
        );
    }
    if card.marked_damage > 0 {
        counters.insert(
            "Damage".to_owned(),
            i32::try_from(card.marked_damage).unwrap_or(i32::MAX),
        );
    }

    let color_identity = color_identity_from_card(card);
    let art_key = card
        .card_def_id
        .0
        .to_ascii_lowercase()
        .replace([' ', ':'], "_");

    GuiCardView {
        object_id: card.object_id.0,
        name: card.name.clone(),
        mana_cost: format_mana_cost(&card.mana_cost),
        mana_value: card.mana_cost.mana_value().min(u32::from(u8::MAX)) as u8,
        type_line: card_type_line(card),
        oracle_text: build_oracle_text(card, commander_tax),
        power: card.power_toughness.map(|(p, _)| p),
        toughness: card.power_toughness.map(|(_, t)| t),
        controller_seat: seat_u8(card.controller),
        owner_seat: seat_u8(card.owner),
        zone,
        legality,
        tapped: card.tapped,
        kind_flag,
        token_count: 1,
        commander_tax,
        counters,
        badges: build_card_badges(card, attacking_ids, blocking_ids),
        art_key,
        color_identity,
    }
}

fn seat_commander_tax_for_card(seat: &PublicSeatView, card: &CardView) -> u32 {
    seat.commander_tax
        .get(&card.object_id.0.to_string())
        .copied()
        .or_else(|| seat.commander_tax.get(&card.card_def_id.0).copied())
        .unwrap_or(0)
}

fn seat_total_commander_tax(seat: &PublicSeatView) -> u32 {
    seat.commander_tax
        .values()
        .copied()
        .fold(0_u32, u32::saturating_add)
}

fn commander_damage_taken_by_seat(
    snapshot: &RedactedTableSnapshot,
    defender_seat: u8,
    commander_owner_by_obj: &BTreeMap<u64, u8>,
) -> BTreeMap<u8, u16> {
    let mut map = BTreeMap::new();
    for entry in &snapshot.commander_damage_entries {
        if seat_u8(entry.defender) == defender_seat {
            let attacker_seat = commander_owner_by_obj
                .get(&entry.commander_object_id.0)
                .copied()
                .unwrap_or(0);
            let slot = map.entry(attacker_seat).or_insert(0_u16);
            *slot = slot.saturating_add(entry.damage.min(u32::from(u16::MAX)) as u16);
        }
    }
    map
}

fn compute_turn_state(
    seat: &PublicSeatView,
    active_seat: u8,
    priority_seat: Option<u8>,
) -> SeatTurnState {
    if seat.status != PlayerStatus::Active {
        return SeatTurnState::Eliminated;
    }
    let is_active = seat_u8(seat.player) == active_seat;
    let has_priority = priority_seat == Some(seat_u8(seat.player));
    match (is_active, has_priority) {
        (true, true) => SeatTurnState::ActiveWithPriority,
        (true, false) => SeatTurnState::Active,
        (false, true) => SeatTurnState::HasPriority,
        (false, false) => SeatTurnState::Idle,
    }
}

fn format_target_label(target: &ActionTarget) -> String {
    match target {
        ActionTarget::Player(pid) => format!("Player {}", pid.0),
        ActionTarget::Permanent(oid) => format!("Object #{}", oid.0),
        ActionTarget::StackItem(idx) => format!("Stack #{idx}"),
    }
}

fn stack_item_to_gui(item: &SessionStackItemView) -> GuiStackItemView {
    GuiStackItemView {
        stack_id: item.stack_item_id.0,
        source_object_id: item.source_object_id.0,
        label: item.name.clone(),
        controller_seat: seat_u8(item.controller),
        kind_label: if item.is_spell {
            "Spell".to_owned()
        } else {
            "Ability".to_owned()
        },
        target_labels: item.targets.iter().map(format_target_label).collect(),
        mana_cost: String::new(),
        oracle_preview: item.effect_label.clone(),
        is_ability: !item.is_spell,
    }
}

fn is_token_card(card: &CardView) -> bool {
    if card.commander_status == CommanderStatus::Commander || card.kind == CardKind::Land {
        return false;
    }
    let def_lower = card.card_def_id.0.to_ascii_lowercase();
    let name_lower = card.name.to_ascii_lowercase();
    def_lower.starts_with("token") || def_lower.contains(":token") || name_lower.contains("token")
}

fn build_token_clusters(
    snapshot: &RedactedTableSnapshot,
) -> (Vec<TokenClusterView>, BTreeSet<u64>) {
    type ClusterKey = (u8, String, i32, i32, String);
    let mut groups: BTreeMap<ClusterKey, TokenClusterView> = BTreeMap::new();
    let mut all_ids_by_key: BTreeMap<ClusterKey, Vec<u64>> = BTreeMap::new();

    for seat in &snapshot.seats {
        let controller_seat = seat_u8(seat.player);
        for card in &seat.battlefield {
            if !is_token_card(card) {
                continue;
            }
            let (power, toughness) = card.power_toughness.unwrap_or((0, 0));
            let color_identity = color_identity_from_card(card);
            let key = (
                controller_seat,
                card.name.clone(),
                power,
                toughness,
                color_identity.clone(),
            );
            let cluster_id = format!(
                "tok-s{}-{}-{power}-{toughness}",
                controller_seat,
                card.name.to_ascii_lowercase().replace(' ', "_")
            );
            let entry = groups
                .entry(key.clone())
                .or_insert_with(|| TokenClusterView {
                    cluster_id,
                    name: card.name.clone(),
                    controller_seat,
                    count: 0,
                    power,
                    toughness,
                    tapped_count: 0,
                    sample_object_ids: Vec::new(),
                    color_identity,
                });
            entry.count = entry.count.saturating_add(1);
            if card.tapped {
                entry.tapped_count = entry.tapped_count.saturating_add(1);
            }
            if entry.sample_object_ids.len() < 4 {
                entry.sample_object_ids.push(card.object_id.0);
            }
            all_ids_by_key
                .entry(key)
                .or_default()
                .push(card.object_id.0);
        }
    }

    let mut clustered_ids = BTreeSet::new();
    let mut clusters = Vec::new();
    for (key, cluster) in groups {
        if cluster.count >= 2 {
            if let Some(ids) = all_ids_by_key.get(&key) {
                clustered_ids.extend(ids.iter().copied());
            }
            clusters.push(cluster);
        }
    }
    (clusters, clustered_ids)
}

/// Projects a strictly redacted [`RedactedTableSnapshot`] into a [`GuiTableView`].
///
/// Guarantees zero hidden-info leaks: opponent hands are exposed strictly as `hand_count`.
#[must_use]
pub fn project_snapshot_to_gui_view(
    snapshot: &RedactedTableSnapshot,
    viewer_seat: u8,
) -> GuiTableView {
    let (token_clusters, clustered_token_ids) = build_token_clusters(snapshot);
    let active_seat = seat_u8(snapshot.active_player);
    let priority_seat = snapshot.priority_player.map(seat_u8);

    let attacking_ids: BTreeSet<u64> = snapshot
        .combat
        .attackers
        .iter()
        .map(|a| a.attacker.0)
        .collect();
    let blocking_ids: BTreeSet<u64> = snapshot
        .combat
        .blockers
        .iter()
        .map(|b| b.blocker.0)
        .collect();

    let mut commander_owner_by_obj: BTreeMap<u64, u8> = BTreeMap::new();
    for seat in &snapshot.seats {
        for card in seat
            .command_zone
            .iter()
            .chain(&seat.battlefield)
            .chain(&seat.graveyard)
        {
            if card.commander_status == CommanderStatus::Commander {
                commander_owner_by_obj.insert(card.object_id.0, seat_u8(seat.player));
            }
        }
    }

    let mut playable_lands = BTreeSet::new();
    let mut castable_spells = BTreeSet::new();
    let mut castable_commanders = BTreeSet::new();
    let mut can_declare_attackers = false;
    let mut can_declare_blockers = false;

    for action in &snapshot.legal_actions {
        match action.action_kind.as_str() {
            "play_land" => {
                if let Some(oid) = action.object_id {
                    playable_lands.insert(oid.0);
                }
            }
            "cast_spell" => {
                if let Some(oid) = action.object_id {
                    castable_spells.insert(oid.0);
                }
            }
            "cast_commander" => {
                if let Some(oid) = action.object_id {
                    castable_commanders.insert(oid.0);
                }
            }
            "declare_attackers" => can_declare_attackers = true,
            "declare_blockers" => can_declare_blockers = true,
            _ => {}
        }
    }

    let local_seat_view = snapshot
        .seats
        .iter()
        .find(|s| seat_u8(s.player) == viewer_seat)
        .or_else(|| snapshot.seats.first());

    let (local_player, legal_attacker_ids, legal_blocker_ids, auto_tap_preview_ids) =
        if let Some(seat) = local_seat_view {
            let untapped_mana_sources: Vec<u64> = seat
                .battlefield
                .iter()
                .filter(|c| !c.tapped && !c.mana_production.is_empty())
                .map(|c| c.object_id.0)
                .collect();
            let available_mana = mana_pool_total(&seat.mana_pool)
                .saturating_add(u32::try_from(untapped_mana_sources.len()).unwrap_or(u32::MAX));

            let hand: Vec<GuiCardView> = snapshot
                .viewer_hand
                .iter()
                .map(|card| {
                    let legality = if playable_lands.contains(&card.object_id.0) {
                        LegalityStatus::Playable
                    } else if castable_spells.contains(&card.object_id.0)
                        || (card.kind != CardKind::Land
                            && priority_seat == Some(viewer_seat)
                            && card.mana_cost.mana_value() <= available_mana
                            && (card.timing == SpellTiming::Instant
                                || (active_seat == viewer_seat
                                    && matches!(
                                        snapshot.phase,
                                        Phase::PrecombatMain | Phase::PostcombatMain
                                    )
                                    && snapshot.stack_top_to_bottom.is_empty())))
                    {
                        LegalityStatus::PlayableWithMana
                    } else {
                        LegalityStatus::NotPlayable
                    };
                    card_view_to_gui(
                        card,
                        CardZone::Hand,
                        0,
                        legality,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();

            let mut atk_ids = Vec::new();
            let mut blk_ids = Vec::new();
            let battlefield: Vec<GuiCardView> = seat
                .battlefield
                .iter()
                .filter(|card| !clustered_token_ids.contains(&card.object_id.0))
                .map(|card| {
                    let can_attack = can_declare_attackers
                        && card.kind == CardKind::Creature
                        && !card.tapped
                        && !card.keywords.contains(&KeywordAbility::Defender)
                        && (card.summoning_sickness == SummoningSickness::Ready
                            || card.keywords.contains(&KeywordAbility::Haste));
                    let can_block =
                        can_declare_blockers && card.kind == CardKind::Creature && !card.tapped;
                    if can_attack {
                        atk_ids.push(card.object_id.0);
                    }
                    if can_block {
                        blk_ids.push(card.object_id.0);
                    }
                    let legality = if can_attack {
                        LegalityStatus::LegalAttacker
                    } else if can_block {
                        LegalityStatus::LegalBlocker
                    } else {
                        LegalityStatus::NotPlayable
                    };
                    let tax = seat_commander_tax_for_card(seat, card);
                    card_view_to_gui(
                        card,
                        CardZone::Battlefield,
                        tax,
                        legality,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();

            let commanders: Vec<GuiCardView> = seat
                .command_zone
                .iter()
                .map(|card| {
                    let tax = seat_commander_tax_for_card(seat, card);
                    let effective_cost = card.mana_cost.mana_value().saturating_add(tax);
                    let legality = if castable_commanders.contains(&card.object_id.0)
                        || (priority_seat == Some(viewer_seat)
                            && active_seat == viewer_seat
                            && matches!(
                                snapshot.phase,
                                Phase::PrecombatMain | Phase::PostcombatMain
                            )
                            && snapshot.stack_top_to_bottom.is_empty()
                            && effective_cost <= available_mana)
                    {
                        LegalityStatus::CommanderCastable
                    } else {
                        LegalityStatus::NotPlayable
                    };
                    card_view_to_gui(
                        card,
                        CardZone::CommandZone,
                        tax,
                        legality,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();

            let graveyard_preview: Vec<GuiCardView> = seat
                .graveyard
                .iter()
                .map(|card| {
                    card_view_to_gui(
                        card,
                        CardZone::Graveyard,
                        0,
                        LegalityStatus::NotPlayable,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();

            let exile_preview: Vec<GuiCardView> = snapshot
                .exile_zone
                .iter()
                .filter(|c| seat_u8(c.owner) == viewer_seat)
                .map(|card| {
                    card_view_to_gui(
                        card,
                        CardZone::Exile,
                        0,
                        LegalityStatus::NotPlayable,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();

            let local = LocalPlayerView {
                seat: seat_u8(seat.player),
                player_name: seat.display_name.clone(),
                deck_name: seat.deck_id.display_name().to_owned(),
                life: seat.life,
                poison: seat.poison_counters.min(u32::from(u8::MAX)) as u8,
                commander_tax: seat_total_commander_tax(seat),
                commander_damage_taken: commander_damage_taken_by_seat(
                    snapshot,
                    seat_u8(seat.player),
                    &commander_owner_by_obj,
                ),
                mana_pool_summary: format_mana_pool(&seat.mana_pool),
                available_mana,
                land_drops_remaining: seat
                    .max_land_drops
                    .saturating_sub(seat.land_drops_used)
                    .min(u32::from(u8::MAX)) as u8,
                library_count: u32::try_from(snapshot.viewer_library_count).unwrap_or(u32::MAX),
                graveyard_count: u32::try_from(seat.graveyard_count).unwrap_or(u32::MAX),
                exile_count: u32::try_from(exile_preview.len()).unwrap_or(u32::MAX),
                hand,
                battlefield,
                commanders,
                graveyard_preview,
                exile_preview,
                turn_state: compute_turn_state(seat, active_seat, priority_seat),
            };
            (local, atk_ids, blk_ids, untapped_mana_sources)
        } else {
            (
                LocalPlayerView {
                    seat: viewer_seat,
                    player_name: format!("Player {}", u16::from(viewer_seat) + 1),
                    deck_name: DeckId::AstralExpress.display_name().to_owned(),
                    life: 40,
                    poison: 0,
                    commander_tax: 0,
                    commander_damage_taken: BTreeMap::new(),
                    mana_pool_summary: "Empty".to_owned(),
                    available_mana: 0,
                    land_drops_remaining: 1,
                    library_count: 0,
                    graveyard_count: 0,
                    exile_count: 0,
                    hand: Vec::new(),
                    battlefield: Vec::new(),
                    commanders: Vec::new(),
                    graveyard_preview: Vec::new(),
                    exile_preview: Vec::new(),
                    turn_state: SeatTurnState::Idle,
                },
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )
        };

    let opponents: Vec<OpponentPanelView> = snapshot
        .seats
        .iter()
        .filter(|s| seat_u8(s.player) != viewer_seat)
        .map(|seat| {
            let exile_count = u32::try_from(
                snapshot
                    .exile_zone
                    .iter()
                    .filter(|c| c.owner == seat.player)
                    .count(),
            )
            .unwrap_or(u32::MAX);
            let battlefield = seat
                .battlefield
                .iter()
                .filter(|card| !clustered_token_ids.contains(&card.object_id.0))
                .map(|card| {
                    let tax = seat_commander_tax_for_card(seat, card);
                    card_view_to_gui(
                        card,
                        CardZone::Battlefield,
                        tax,
                        LegalityStatus::NotPlayable,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();
            let commanders = seat
                .command_zone
                .iter()
                .map(|card| {
                    let tax = seat_commander_tax_for_card(seat, card);
                    card_view_to_gui(
                        card,
                        CardZone::CommandZone,
                        tax,
                        LegalityStatus::NotPlayable,
                        &attacking_ids,
                        &blocking_ids,
                    )
                })
                .collect();

            OpponentPanelView {
                seat: seat_u8(seat.player),
                player_name: seat.display_name.clone(),
                deck_name: seat.deck_id.display_name().to_owned(),
                life: seat.life,
                poison: seat.poison_counters.min(u32::from(u8::MAX)) as u8,
                commander_tax: seat_total_commander_tax(seat),
                commander_damage_taken: commander_damage_taken_by_seat(
                    snapshot,
                    seat_u8(seat.player),
                    &commander_owner_by_obj,
                ),
                hand_count: u32::try_from(seat.hand_count).unwrap_or(u32::MAX),
                library_count: u32::try_from(seat.library_count).unwrap_or(u32::MAX),
                graveyard_count: u32::try_from(seat.graveyard_count).unwrap_or(u32::MAX),
                exile_count,
                battlefield,
                commanders,
                turn_state: compute_turn_state(seat, active_seat, priority_seat),
            }
        })
        .collect();

    let legal_target_ids: Vec<u64> = snapshot
        .seats
        .iter()
        .flat_map(|s| s.battlefield.iter().map(|c| c.object_id.0))
        .collect();

    let action_log_entries: Vec<String> = snapshot
        .recent_log
        .iter()
        .map(|e| {
            if e.actor.0 == 0 {
                format!("T{} [SYS]: {}", e.turn_number, e.summary)
            } else {
                format!(
                    "T{} [P{}]: {}",
                    e.turn_number,
                    u16::from(seat_u8(e.actor)) + 1,
                    e.summary
                )
            }
        })
        .collect();

    let winner_seat = snapshot
        .winner
        .map(seat_u8)
        .or(match snapshot.session_phase {
            SessionPhase::GameOver { winner } => winner.map(seat_u8),
            _ => None,
        });

    let awaiting_viewer_blockers = snapshot
        .combat
        .awaiting_blockers_from
        .iter()
        .any(|pid| seat_u8(*pid) == viewer_seat);
    let combat_mode = match snapshot.phase {
        Phase::Combat(CombatStep::DeclareAttackers) if can_declare_attackers => {
            CombatStepMode::DeclareAttackers
        }
        Phase::Combat(CombatStep::DeclareBlockers)
            if can_declare_blockers || awaiting_viewer_blockers =>
        {
            CombatStepMode::DeclareBlockers
        }
        Phase::Combat(CombatStep::CombatDamage) => CombatStepMode::CombatDamage,
        _ => CombatStepMode::None,
    };

    GuiTableView {
        turn_number: snapshot.turn_number,
        active_seat,
        priority_seat: priority_seat.unwrap_or(active_seat),
        current_phase: phase_to_phase_stop(snapshot.phase),
        combat_mode,
        local_player,
        opponents,
        stack: snapshot
            .stack_top_to_bottom
            .iter()
            .map(stack_item_to_gui)
            .collect(),
        token_clusters,
        legal_attacker_ids,
        legal_blocker_ids,
        legal_target_ids,
        auto_tap_preview_ids,
        action_log_entries,
        winner_seat,
    }
}

/// Projects the local viewer's London Mulligan state into a [`MulliganView`].
#[must_use]
pub fn project_mulligan_view(snapshot: &RedactedTableSnapshot, viewer_seat: u8) -> MulliganView {
    let empty_ids = BTreeSet::new();
    let seat_view = snapshot
        .seats
        .iter()
        .find(|s| seat_u8(s.player) == viewer_seat);
    let mulligans_taken = seat_view.map_or(0, |s| s.mulligans_taken as u32);
    let bottom_required = seat_view.map_or(0, |s| s.awaiting_bottom_count as u32);
    let hand = snapshot
        .viewer_hand
        .iter()
        .map(|card| {
            card_view_to_gui(
                card,
                CardZone::Hand,
                0,
                LegalityStatus::NotPlayable,
                &empty_ids,
                &empty_ids,
            )
        })
        .collect();

    MulliganView {
        hand,
        mulligan_count: mulligans_taken,
        free_first_mulligan_available: mulligans_taken == 0,
        bottom_required,
        selected_bottom_ids: Vec::new(),
    }
}

/// Formats a rule-backed [`LossReason`] into a concise pure-ASCII display label.
#[must_use]
pub const fn format_loss_reason(reason: LossReason) -> &'static str {
    match reason {
        LossReason::ZeroOrLessLife => "Life <= 0",
        LossReason::LethalCommanderDamage(_) => "Commander Damage",
        LossReason::LethalPoison => "Poison Counters",
        LossReason::EmptyLibraryDraw => "Library Empty",
        LossReason::Conceded => "Player Conceded",
    }
}

fn commander_damage_dealt_by_seat(snapshot: &RedactedTableSnapshot) -> BTreeMap<u8, u16> {
    let mut dealt_by_seat: BTreeMap<u8, u16> = BTreeMap::new();
    let mut commander_owner_by_obj: BTreeMap<u64, u8> = BTreeMap::new();
    for seat in &snapshot.seats {
        for card in seat
            .command_zone
            .iter()
            .chain(&seat.battlefield)
            .chain(&seat.graveyard)
        {
            if card.commander_status == CommanderStatus::Commander {
                commander_owner_by_obj.insert(card.object_id.0, seat_u8(seat.player));
            }
        }
    }
    for entry in &snapshot.commander_damage_entries {
        if let Some(&owner_seat) = commander_owner_by_obj.get(&entry.commander_object_id.0) {
            let slot = dealt_by_seat.entry(owner_seat).or_insert(0_u16);
            *slot = slot.saturating_add(entry.damage.min(u32::from(u16::MAX)) as u16);
        }
    }
    dealt_by_seat
}

/// Projects a [`RedactedTableSnapshot`] into a [`MatchSummaryView`] tailored for `viewer_seat`.
///
/// During [`SessionPhase::ActiveGame`], returns `Some(...)` once any seat is eliminated,
/// reporting the viewer's own [`LossReason`] (or the first eliminated seat's reason when the
/// viewer is still active) instead of assuming every elimination was a concession.
#[must_use]
pub fn project_match_summary_for_seat(
    snapshot: &RedactedTableSnapshot,
    viewer_seat: u8,
) -> Option<MatchSummaryView> {
    let winner_opt = match snapshot.session_phase {
        SessionPhase::GameOver { winner } => winner.or(snapshot.winner),
        _ => snapshot.winner,
    };
    let dealt_by_seat = commander_damage_dealt_by_seat(snapshot);

    let SessionPhase::GameOver { .. } = snapshot.session_phase else {
        let eliminated_seat = snapshot
            .seats
            .iter()
            .find(|s| seat_u8(s.player) == viewer_seat && s.status != PlayerStatus::Active)
            .or_else(|| {
                snapshot
                    .seats
                    .iter()
                    .find(|s| s.status != PlayerStatus::Active)
            })?;

        let living_seats: Vec<&PublicSeatView> = snapshot
            .seats
            .iter()
            .filter(|s| s.status == PlayerStatus::Active)
            .collect();
        let (winner_seat, winner_name) = match living_seats.as_slice() {
            [only_living] => (
                seat_u8(only_living.player),
                only_living.display_name.clone(),
            ),
            [] => (0, "Draw".to_owned()),
            _ => (viewer_seat, "Match Ongoing".to_owned()),
        };

        let mut seats_sorted: Vec<&PublicSeatView> = snapshot.seats.iter().collect();
        seats_sorted.sort_by(|a, b| {
            (b.status == PlayerStatus::Active)
                .cmp(&(a.status == PlayerStatus::Active))
                .then_with(|| b.life.cmp(&a.life))
        });

        let standings = seats_sorted
            .into_iter()
            .enumerate()
            .map(|(idx, s)| StandingEntry {
                rank: u8::try_from(idx.saturating_add(1)).unwrap_or(u8::MAX),
                seat: seat_u8(s.player),
                player_name: s.display_name.clone(),
                deck_name: s.deck_id.display_name().to_owned(),
                final_life: s.life,
                commander_damage_dealt: dealt_by_seat.get(&seat_u8(s.player)).copied().unwrap_or(0),
                eliminated_on_turn: (s.status != PlayerStatus::Active)
                    .then_some(snapshot.turn_number),
            })
            .collect();

        let reason_label = match eliminated_seat.status {
            PlayerStatus::Lost(loss_reason) => format_loss_reason(loss_reason),
            PlayerStatus::Active => "Eliminated",
        };
        let reason = if living_seats.len() > 1 {
            format!("{reason_label} (Match Ongoing)")
        } else {
            reason_label.to_owned()
        };

        return Some(MatchSummaryView {
            winner_seat,
            winner_name,
            reason,
            total_turns: snapshot.turn_number,
            standings,
        });
    };

    let winner_seat = winner_opt.map_or(0, seat_u8);
    let winner_name = if winner_opt.is_some() {
        snapshot
            .seats
            .iter()
            .find(|s| seat_u8(s.player) == winner_seat)
            .map_or_else(|| "Draw".to_owned(), |s| s.display_name.clone())
    } else {
        "Draw".to_owned()
    };

    let mut seats_sorted: Vec<&PublicSeatView> = snapshot.seats.iter().collect();
    seats_sorted.sort_by(|a, b| {
        let a_win = winner_opt.is_some() && seat_u8(a.player) == winner_seat;
        let b_win = winner_opt.is_some() && seat_u8(b.player) == winner_seat;
        b_win
            .cmp(&a_win)
            .then_with(|| {
                (b.status == PlayerStatus::Active).cmp(&(a.status == PlayerStatus::Active))
            })
            .then_with(|| b.life.cmp(&a.life))
    });

    let standings = seats_sorted
        .into_iter()
        .enumerate()
        .map(|(idx, s)| StandingEntry {
            rank: u8::try_from(idx.saturating_add(1)).unwrap_or(u8::MAX),
            seat: seat_u8(s.player),
            player_name: s.display_name.clone(),
            deck_name: s.deck_id.display_name().to_owned(),
            final_life: s.life,
            commander_damage_dealt: dealt_by_seat.get(&seat_u8(s.player)).copied().unwrap_or(0),
            eliminated_on_turn: (s.status != PlayerStatus::Active).then_some(snapshot.turn_number),
        })
        .collect();

    let reason = if winner_opt.is_some() {
        "Last Player Standing".to_owned()
    } else {
        "All Seats Eliminated (Draw)".to_owned()
    };

    Some(MatchSummaryView {
        winner_seat,
        winner_name,
        reason,
        total_turns: snapshot.turn_number,
        standings,
    })
}

/// Projects a finished [`RedactedTableSnapshot`] into a [`MatchSummaryView`], if game over
/// or if any seat has been eliminated during active play.
#[must_use]
pub fn project_match_summary(snapshot: &RedactedTableSnapshot) -> Option<MatchSummaryView> {
    project_match_summary_for_seat(snapshot, seat_u8(snapshot.viewer))
}

/// Converts a wire [`LobbySnapshot`] into a GUI [`LobbyView`].
#[must_use]
pub fn lobby_snapshot_to_gui_view(
    lobby: &LobbySnapshot,
    local_seat: u8,
    room_address: &str,
) -> LobbyView {
    let host_seat = lobby.host_seat.unwrap_or(0);
    let mut seats: Vec<LobbySeatView> = (0_u8..4).map(LobbySeatView::empty).collect();
    for entry in &lobby.seats {
        if let Some(slot) = seats.get_mut(usize::from(entry.seat)) {
            let status = if entry.is_bot || entry.ready {
                LobbySeatStatus::Ready
            } else if entry.connected {
                LobbySeatStatus::NotReady
            } else {
                LobbySeatStatus::Disconnected
            };
            *slot = LobbySeatView {
                seat: entry.seat,
                kind: if entry.is_bot {
                    SeatKind::Bot
                } else {
                    SeatKind::Human
                },
                player_name: entry.name.clone(),
                deck_id: deck_slug_for_gui(deck_id_from_str(&entry.deck_id)).to_owned(),
                status,
                is_host: entry.seat == host_seat,
            };
        }
    }

    LobbyView {
        room_address: room_address.to_owned(),
        pod_code: lobby.pod_id.clone(),
        local_seat,
        host_seat,
        rule_zero_bracket: "Core".to_owned(),
        seats,
    }
}

/// Translates a [`GuiActionIntent`] into a typed [`ClientCommand`] when it maps to gameplay.
#[must_use]
pub fn gui_intent_to_client_command(intent: GuiActionIntent) -> Option<ClientCommand> {
    match intent {
        GuiActionIntent::KeepHand { bottom_ids } => Some(ClientCommand::KeepHand {
            bottom_card_ids: bottom_ids.into_iter().map(ObjectId).collect(),
        }),
        GuiActionIntent::RequestMulligan => Some(ClientCommand::Mulligan),
        GuiActionIntent::PlayLand { card_id } => Some(ClientCommand::PlayLand {
            object_id: ObjectId(card_id),
        }),
        GuiActionIntent::CastSpell {
            card_id,
            target_ids,
            auto_tap,
        } => {
            let targets = target_ids
                .into_iter()
                .map(|id| ActionTarget::Permanent(ObjectId(id)))
                .collect();
            if auto_tap {
                Some(ClientCommand::AutoTapAndCast {
                    object_id: ObjectId(card_id),
                    targets,
                    from_command_zone: false,
                })
            } else {
                Some(ClientCommand::CastSpell {
                    object_id: ObjectId(card_id),
                    targets,
                })
            }
        }
        GuiActionIntent::CastCommander {
            card_id,
            target_ids,
            auto_tap,
        } => {
            let targets = target_ids
                .into_iter()
                .map(|id| ActionTarget::Permanent(ObjectId(id)))
                .collect();
            if auto_tap {
                Some(ClientCommand::AutoTapAndCast {
                    object_id: ObjectId(card_id),
                    targets,
                    from_command_zone: true,
                })
            } else {
                Some(ClientCommand::CastCommander {
                    object_id: ObjectId(card_id),
                    targets,
                })
            }
        }
        GuiActionIntent::PassPriority => Some(ClientCommand::PassPriority),
        GuiActionIntent::ConfirmAttackers { assignments } => {
            let declarations = assignments
                .into_iter()
                .map(|(attacker, defender)| AttackerDeclaration {
                    attacker: ObjectId(attacker),
                    defender: seat_id(defender),
                })
                .collect();
            Some(ClientCommand::DeclareAttackers { declarations })
        }
        GuiActionIntent::ConfirmBlockers { assignments } => {
            let declarations = assignments
                .into_iter()
                .map(|(blocker, attacker)| BlockerDeclaration {
                    blocker: ObjectId(blocker),
                    attacker: ObjectId(attacker),
                })
                .collect();
            Some(ClientCommand::DeclareBlockers { declarations })
        }
        GuiActionIntent::Concede => Some(ClientCommand::Concede),
        GuiActionIntent::StartSoloMatch { .. }
        | GuiActionIntent::HostPod { .. }
        | GuiActionIntent::JoinPod { .. }
        | GuiActionIntent::SetReady { .. }
        | GuiActionIntent::SelectDeck { .. }
        | GuiActionIntent::AddBot
        | GuiActionIntent::RemoveBot { .. }
        | GuiActionIntent::StartMatch
        | GuiActionIntent::ActivateAbility { .. }
        | GuiActionIntent::RequestRematch
        | GuiActionIntent::ReturnToMenu
        | GuiActionIntent::ApplyLobbyRuleset { .. }
        | GuiActionIntent::SubmitCustomDeck { .. } => None,
    }
}

/// Authoritative [`PodCommandHandler`] wrapping [`CommanderLiveSession`].
///
/// Serves multiplayer lobbies, validates host-only match starts, auto-fills configured
/// AI bots, executes JSON [`ClientCommand`] payloads against `ef-mtg-rules`, and emits
/// strictly per-seat redacted [`RedactedTableSnapshot`] JSON.
pub struct LiveSessionPodHandler {
    pod_id: String,
    max_seats: u8,
    target_bots: u8,
    seed: u64,
    seats: Vec<LobbySeat>,
    session: Option<CommanderLiveSession>,
    ruleset: EffectiveRuleset,
    catalog: CardCatalogSnapshot,
    custom_decks: BTreeMap<u8, CustomDeckSubmission>,
    blueprint_overrides: BTreeMap<u8, CommanderDeckBlueprint>,
}

impl LiveSessionPodHandler {
    /// Creates a new lobby-phase pod handler backed by [`CommanderLiveSession`].
    #[must_use]
    pub fn new(pod_id: impl Into<String>, max_seats: u8, target_bots: u8, seed: u64) -> Self {
        let clamped_max = max_seats.clamp(2, 4);
        let clamped_bots = target_bots.min(clamped_max.saturating_sub(1));
        Self {
            pod_id: pod_id.into(),
            max_seats: clamped_max,
            target_bots: clamped_bots,
            seed,
            seats: Vec::new(),
            session: None,
            ruleset: default_effective_ruleset(),
            catalog: build_deckbuilder_catalog(),
            custom_decks: BTreeMap::new(),
            blueprint_overrides: BTreeMap::new(),
        }
    }

    /// Registers an explicit deck blueprint override for `seat` (for example, a Partner
    /// commander pair) before match start.
    pub fn set_seat_blueprint_override(
        &mut self,
        seat: u8,
        blueprint: CommanderDeckBlueprint,
    ) -> Result<(), String> {
        if self.session.is_some() {
            return Err("cannot change deck blueprint after match has started".to_owned());
        }
        let _ = self.blueprint_overrides.insert(seat, blueprint);
        Ok(())
    }

    /// Returns the currently active [`EffectiveRuleset`] enforced by this pod handler.
    #[must_use]
    pub const fn active_ruleset(&self) -> &EffectiveRuleset {
        &self.ruleset
    }

    /// Returns the active wire [`LobbyRulesetConfig`] snapshot for broadcast.
    #[must_use]
    pub fn active_ruleset_config(&self) -> LobbyRulesetConfig {
        effective_ruleset_to_config(&self.ruleset)
    }

    /// Returns the accepted custom deck for `seat`, if one was submitted.
    #[must_use]
    pub fn custom_deck_for_seat(&self, seat: u8) -> Option<&CustomDeckSubmission> {
        self.custom_decks.get(&seat)
    }

    /// Creates a handler with default pod ID and deterministic seed.
    #[must_use]
    pub fn new_with_defaults(max_seats: u8, target_bots: u8) -> Self {
        Self::new("commander-pod-1", max_seats, target_bots, DEFAULT_POD_SEED)
    }

    /// Returns a read-only reference to the active [`CommanderLiveSession`], if started.
    #[must_use]
    pub const fn session(&self) -> Option<&CommanderLiveSession> {
        self.session.as_ref()
    }

    /// Returns a mutable reference to the active [`CommanderLiveSession`], if started.
    #[must_use]
    pub const fn session_mut(&mut self) -> Option<&mut CommanderLiveSession> {
        self.session.as_mut()
    }

    /// Updates a lobby seat's ready flag before match start.
    pub fn set_seat_ready(&mut self, seat: u8, ready: bool) {
        if let Some(entry) = self.seats.iter_mut().find(|s| s.seat == seat) {
            entry.ready = ready;
        }
    }

    /// Updates a lobby seat's selected deck before match start.
    pub fn set_seat_deck(&mut self, seat: u8, deck_id: String) -> Result<(), String> {
        if self.session.is_some() {
            return Err("cannot change deck after match has started".to_owned());
        }
        let entry = self
            .seats
            .iter_mut()
            .find(|s| s.seat == seat)
            .ok_or_else(|| format!("seat {seat} is not occupied"))?;
        entry.deck_id = deck_id;
        Ok(())
    }

    /// Removes a departed non-bot seat from the lobby before match start.
    ///
    /// Designed to be invoked from `PodCommandHandler::on_leave`.
    pub fn remove_lobby_seat(&mut self, seat: u8) {
        if self.session.is_some() {
            return;
        }
        let had_human = self.seats.iter().any(|s| s.seat == seat && !s.is_bot);
        self.seats.retain(|s| s.seat != seat || s.is_bot);
        if had_human {
            self.custom_decks.remove(&seat);
            self.blueprint_overrides.remove(&seat);
        }
    }

    /// Adds the next default AI bot into the first open seat.
    pub fn add_next_bot(&mut self) -> Result<u8, String> {
        let bot_decks = [
            DeckId::BelobogCitadel,
            DeckId::XianzhouLuofu,
            DeckId::PenaconyReverie,
            DeckId::AstralExpress,
        ];
        let bot_count = self.seats.iter().filter(|s| s.is_bot).count();
        self.add_bot(bot_decks[bot_count % bot_decks.len()])
    }

    /// Adds a deterministic AI bot into the first open seat.
    pub fn add_bot(&mut self, deck: DeckId) -> Result<u8, String> {
        if self.session.is_some() {
            return Err("cannot add bots after match has started".to_owned());
        }
        let open_seat = (0_u8..self.max_seats)
            .find(|s| !self.seats.iter().any(|existing| existing.seat == *s))
            .ok_or_else(|| "pod is full".to_owned())?;
        let bot_name = match open_seat {
            1 => "March Bot",
            2 => "Dan Heng Bot",
            _ => "Welt Bot",
        };
        self.seats.push(LobbySeat {
            seat: open_seat,
            name: bot_name.to_owned(),
            deck_id: deck_slug_for_gui(deck).to_owned(),
            connected: true,
            ready: true,
            is_bot: true,
        });
        self.seats.sort_by_key(|s| s.seat);
        Ok(open_seat)
    }

    /// Removes a bot occupant from `seat` before match start.
    pub fn remove_bot(&mut self, seat: u8) -> Result<(), String> {
        if self.session.is_some() {
            return Err("cannot remove bots after match has started".to_owned());
        }
        let idx = self
            .seats
            .iter()
            .position(|s| s.seat == seat && s.is_bot)
            .ok_or_else(|| format!("seat {seat} is not an AI bot"))?;
        self.seats.remove(idx);
        let current_bots =
            u8::try_from(self.seats.iter().filter(|s| s.is_bot).count()).unwrap_or(u8::MAX);
        if self.target_bots > current_bots {
            self.target_bots = current_bots;
        }
        Ok(())
    }

    fn fill_configured_bots(&mut self) {
        let mut current_bots =
            u8::try_from(self.seats.iter().filter(|s| s.is_bot).count()).unwrap_or(u8::MAX);
        let bot_decks = [
            DeckId::BelobogCitadel,
            DeckId::XianzhouLuofu,
            DeckId::PenaconyReverie,
            DeckId::AstralExpress,
        ];
        while current_bots < self.target_bots
            && u8::try_from(self.seats.len()).unwrap_or(u8::MAX) < self.max_seats
        {
            let deck = bot_decks[usize::from(current_bots) % bot_decks.len()];
            if self.add_bot(deck).is_err() {
                break;
            }
            current_bots = current_bots.saturating_add(1);
        }
    }

    fn build_session(&self) -> Result<CommanderLiveSession, String> {
        let seat_configs: Vec<SeatConfig> = self
            .seats
            .iter()
            .map(|s| SeatConfig {
                seat: seat_id(s.seat),
                display_name: s.name.clone(),
                role: if s.is_bot {
                    SeatRole::Bot
                } else {
                    SeatRole::Human
                },
                deck: deck_id_from_str(&s.deck_id),
            })
            .collect();

        let mut overrides: BTreeMap<PlayerId, CommanderDeckBlueprint> = BTreeMap::new();
        for s in &self.seats {
            let pid = seat_id(s.seat);
            if let Some(bp) = self.blueprint_overrides.get(&s.seat) {
                let _ = overrides.insert(pid, bp.clone());
            } else if let Some(custom) = self.custom_decks.get(&s.seat)
                && let Some(partner_name) = custom.partner_name.as_deref()
            {
                let trimmed = partner_name.trim();
                if !trimmed.is_empty() {
                    let base_id = deck_id_from_str(&s.deck_id);
                    let mut partner = partner_commander_for_deck(base_id);
                    partner.name = trimmed.to_owned();
                    let bp = deck_by_id(base_id).with_partner_commander(partner);
                    let _ = overrides.insert(pid, bp);
                }
            }
        }

        let ruleset_cfg = effective_ruleset_to_config(&self.ruleset);
        CommanderLiveSession::new_with_ruleset_and_blueprints(
            SessionConfig::new(self.seed, seat_configs),
            ruleset_cfg,
            &overrides,
        )
        .map_err(|err| err.to_string())
    }
}

impl PodCommandHandler for LiveSessionPodHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        if self.session.is_some() {
            return Err("match has already started".to_owned());
        }
        if seat >= self.max_seats {
            return Err(format!("seat {seat} exceeds max_seats {}", self.max_seats));
        }
        if let Some(existing) = self.seats.iter_mut().find(|s| s.seat == seat) {
            if existing.is_bot {
                return Err(format!("seat {seat} is occupied by a bot"));
            }
            existing.name = name;
            existing.deck_id = deck_id;
            existing.connected = true;
            return Ok(());
        }
        self.seats.push(LobbySeat {
            seat,
            name,
            deck_id,
            connected: true,
            ready: false,
            is_bot: false,
        });
        self.seats.sort_by_key(|s| s.seat);
        Ok(())
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        if self.session.is_some() {
            return Err("match has already started".to_owned());
        }
        let host_seat = self.seats.first().map(|s| s.seat).unwrap_or(0);
        if requester_seat != host_seat {
            return Err(format!(
                "only host seat {host_seat} may start the match (requester {requester_seat})"
            ));
        }

        self.fill_configured_bots();
        if self.seats.len() < 2 {
            return Err("need at least 2 seated players or bots to start".to_owned());
        }

        let session = self.build_session()?;
        self.session = Some(session);
        Ok(())
    }

    fn on_request_rematch(&mut self, requester_seat: u8) -> Result<(), String> {
        let Some(existing) = self.session.as_ref() else {
            return Err("match has not started yet".to_owned());
        };
        if !matches!(existing.session_phase(), SessionPhase::GameOver { .. }) {
            return Err("cannot request rematch before the current match has finished".to_owned());
        }
        let host_seat = self.seats.first().map(|s| s.seat).unwrap_or(0);
        if requester_seat != host_seat {
            return Err(format!(
                "only host seat {host_seat} may request a rematch (requester {requester_seat})"
            ));
        }
        self.seed = self.seed.wrapping_add(1);
        let session = self.build_session()?;
        self.session = Some(session);
        Ok(())
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        let Some(session) = self.session.as_mut() else {
            return Err("match has not started yet".to_owned());
        };
        let command: ClientCommand = serde_json::from_str(payload_json)
            .map_err(|err| format!("invalid ClientCommand JSON: {err}"))?;
        let _outcome = session
            .submit_command(seat_id(seat), command)
            .map_err(|reason| reason.message())?;
        Ok(())
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        if let Some(session) = &self.session {
            match session.snapshot_for(seat_id(seat)) {
                Ok(snapshot) => {
                    return serde_json::to_string(&snapshot).unwrap_or_else(|err| {
                        serde_json::json!({
                            "error": err.to_string(),
                            "viewer_seat": seat,
                        })
                        .to_string()
                    });
                }
                Err(reason) => {
                    return serde_json::json!({
                        "error": reason.message(),
                        "viewer_seat": seat,
                    })
                    .to_string();
                }
            }
        }
        serde_json::json!({
            "phase": "lobby",
            "viewer_seat": seat,
            "lobby": self.lobby_snapshot(),
        })
        .to_string()
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        LobbySnapshot {
            pod_id: self.pod_id.clone(),
            max_seats: self.max_seats,
            host_seat: self.seats.first().map(|s| s.seat),
            match_started: self.session.is_some(),
            seats: self.seats.clone(),
        }
    }

    fn step_bots(&mut self) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        matches!(session.step_bot_if_priority(), Ok(Some(_)))
    }

    fn is_match_started(&self) -> bool {
        self.session.is_some()
    }

    fn on_leave(&mut self, seat: u8) {
        self.remove_lobby_seat(seat);
    }

    fn on_update_ruleset(
        &mut self,
        requester_seat: u8,
        ruleset_json: &str,
    ) -> Result<String, String> {
        if self.session.is_some() {
            return Err("cannot modify ruleset after match has started".to_owned());
        }
        let admin_seat = self.seats.first().map(|s| s.seat).unwrap_or(0);
        let cfg: LobbyRulesetConfig = serde_json::from_str(ruleset_json)
            .map_err(|err| format!("invalid LobbyRulesetConfig JSON: {err}"))?;
        let effective = apply_config_to_effective_ruleset(admin_seat, requester_seat, &cfg)?;
        let effective_cfg = effective_ruleset_to_config(&effective);
        let out_json = serde_json::to_string(&effective_cfg)
            .map_err(|err| format!("failed to serialize effective ruleset: {err}"))?;
        self.ruleset = effective;
        Ok(out_json)
    }

    fn on_submit_custom_deck(
        &mut self,
        seat: u8,
        deck_json: &str,
    ) -> Result<(String, String), String> {
        if self.session.is_some() {
            return Err("cannot submit custom deck after match has started".to_owned());
        }
        let submission: CustomDeckSubmission = serde_json::from_str(deck_json)
            .map_err(|err| format!("invalid CustomDeckSubmission JSON: {err}"))?;
        let (slug, name) =
            validate_custom_deck_submission(&submission, &self.ruleset, &self.catalog)?;
        if let Some(entry) = self.seats.iter_mut().find(|s| s.seat == seat) {
            entry.deck_id = slug.clone();
        }
        let _ = self.custom_decks.insert(seat, submission);
        Ok((slug, name))
    }

    fn ruleset_json(&self) -> Option<String> {
        let cfg = effective_ruleset_to_config(&self.ruleset);
        serde_json::to_string(&cfg).ok()
    }
}

/// Thread-safe handle allowing an embedded GUI host to mutate lobby seats/bots
/// on the live [`LiveSessionPodHandler`] owned by [`ef_commander_tcp_net::LiveTcpPodServer`].
#[derive(Clone)]
pub struct SharedLiveSessionPodHandler(pub Arc<Mutex<LiveSessionPodHandler>>);

impl PodCommandHandler for SharedLiveSessionPodHandler {
    fn on_join(&mut self, seat: u8, name: String, deck_id: String) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|err| format!("pod handler lock poisoned: {err}"))?
            .on_join(seat, name, deck_id)
    }

    fn on_start_match(&mut self, requester_seat: u8) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|err| format!("pod handler lock poisoned: {err}"))?
            .on_start_match(requester_seat)
    }

    fn on_request_rematch(&mut self, requester_seat: u8) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|err| format!("pod handler lock poisoned: {err}"))?
            .on_request_rematch(requester_seat)
    }

    fn on_command(&mut self, seat: u8, payload_json: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|err| format!("pod handler lock poisoned: {err}"))?
            .on_command(seat, payload_json)
    }

    fn snapshot_json_for_seat(&self, seat: u8) -> String {
        self.0.lock().map_or_else(
            |err| {
                serde_json::json!({
                    "error": format!("pod handler lock poisoned: {err}"),
                    "viewer_seat": seat,
                })
                .to_string()
            },
            |handler| handler.snapshot_json_for_seat(seat),
        )
    }

    fn lobby_snapshot(&self) -> LobbySnapshot {
        self.0.lock().map_or_else(
            |_| LobbySnapshot {
                pod_id: String::new(),
                max_seats: 4,
                host_seat: None,
                match_started: false,
                seats: Vec::new(),
            },
            |handler| handler.lobby_snapshot(),
        )
    }

    fn step_bots(&mut self) -> bool {
        self.0.lock().is_ok_and(|mut handler| handler.step_bots())
    }

    fn is_match_started(&self) -> bool {
        self.0
            .lock()
            .is_ok_and(|handler| handler.is_match_started())
    }

    fn on_leave(&mut self, seat: u8) {
        if let Ok(mut handler) = self.0.lock() {
            handler.on_leave(seat);
        }
    }

    fn on_update_ruleset(
        &mut self,
        requester_seat: u8,
        ruleset_json: &str,
    ) -> Result<String, String> {
        self.0
            .lock()
            .map_err(|err| format!("pod handler lock poisoned: {err}"))?
            .on_update_ruleset(requester_seat, ruleset_json)
    }

    fn on_submit_custom_deck(
        &mut self,
        seat: u8,
        deck_json: &str,
    ) -> Result<(String, String), String> {
        self.0
            .lock()
            .map_err(|err| format!("pod handler lock poisoned: {err}"))?
            .on_submit_custom_deck(seat, deck_json)
    }

    fn ruleset_json(&self) -> Option<String> {
        self.0
            .lock()
            .ok()
            .and_then(|handler| handler.ruleset_json())
    }
}

/// Converts a 0-based `DedicatedCommanderServer` [`RedactedTableSnapshot`] into the
/// 1-based `PlayerId` convention expected by [`project_snapshot_to_gui_view`].
///
/// Idempotent when `snapshot` already uses 1-based `PlayerId`s (`LiveSessionPodHandler`).
#[must_use]
pub fn normalize_dedicated_snapshot(mut snapshot: RedactedTableSnapshot) -> RedactedTableSnapshot {
    let uses_zero_based = snapshot.seats.iter().any(|s| s.player.0 == 0);
    if !uses_zero_based {
        return snapshot;
    }
    let bump = |pid: PlayerId| PlayerId(pid.0.saturating_add(1));
    let bump_opt = |pid: Option<PlayerId>| pid.map(bump);

    snapshot.viewer = bump(snapshot.viewer);
    snapshot.active_player = bump(snapshot.active_player);
    snapshot.priority_player = bump_opt(snapshot.priority_player);
    snapshot.winner = bump_opt(snapshot.winner);
    if let SessionPhase::GameOver { winner } = snapshot.session_phase {
        snapshot.session_phase = SessionPhase::GameOver {
            winner: bump_opt(winner),
        };
    }
    for card in &mut snapshot.viewer_hand {
        card.owner = bump(card.owner);
        card.controller = bump(card.controller);
    }
    for seat in &mut snapshot.seats {
        seat.player = bump(seat.player);
        for card in seat
            .graveyard
            .iter_mut()
            .chain(seat.battlefield.iter_mut())
            .chain(seat.command_zone.iter_mut())
        {
            card.owner = bump(card.owner);
            card.controller = bump(card.controller);
        }
    }
    for card in &mut snapshot.exile_zone {
        card.owner = bump(card.owner);
        card.controller = bump(card.controller);
    }
    for item in &mut snapshot.stack_top_to_bottom {
        item.controller = bump(item.controller);
        for target in &mut item.targets {
            if let ActionTarget::Player(pid) = target {
                *pid = bump(*pid);
            }
        }
    }
    for entry in &mut snapshot.commander_damage_entries {
        entry.defender = bump(entry.defender);
    }
    for atk in &mut snapshot.combat.attackers {
        atk.defender = bump(atk.defender);
    }
    for pid in &mut snapshot.combat.awaiting_blockers_from {
        *pid = bump(*pid);
    }
    for log in &mut snapshot.recent_log {
        log.actor = bump(log.actor);
    }
    for emote in &mut snapshot.recent_emotes {
        emote.seat = bump(emote.seat);
    }
    snapshot
}

/// Converts a strictly redacted [`ef_commander_dedicated_server::SpectatorTableSnapshot`]
/// into a [`RedactedTableSnapshot`] with empty `viewer_hand` and `legal_actions` so spectators
/// can reuse the Live Tabletop renderer with zero hidden-information leaks.
#[must_use]
pub fn spectator_snapshot_to_redacted(
    spec: &ef_commander_dedicated_server::SpectatorTableSnapshot,
) -> RedactedTableSnapshot {
    let viewer = spec.seats.first().map_or(PlayerId(0), |s| s.player);
    let seats = spec
        .seats
        .iter()
        .map(|s| PublicSeatView {
            player: s.player,
            display_name: s.display_name.clone(),
            role: s.role,
            deck_id: s.deck_id,
            life: s.life,
            poison_counters: s.poison_counters,
            status: s.status,
            hand_count: s.hand_count,
            library_count: s.library_count,
            graveyard_count: s.graveyard_count,
            graveyard: s.graveyard.iter().map(|c| c.card.clone()).collect(),
            battlefield: s.battlefield.iter().map(|c| c.card.clone()).collect(),
            command_zone: s.command_zone.iter().map(|c| c.card.clone()).collect(),
            commander_tax: s.commander_tax.clone(),
            mana_pool: s.mana_pool,
            land_drops_used: s.land_drops_used,
            max_land_drops: s.max_land_drops,
            mulligans_taken: s.mulligans_taken,
            has_kept_hand: s.has_kept_hand,
            awaiting_bottom_count: 0,
        })
        .collect();
    normalize_dedicated_snapshot(RedactedTableSnapshot {
        viewer,
        session_phase: spec.session_phase,
        turn_number: spec.turn_number,
        phase: spec.phase,
        active_player: spec.active_player,
        priority_player: spec.priority_player,
        winner: spec.winner,
        viewer_hand: Vec::new(),
        viewer_library_count: 0,
        seats,
        stack_top_to_bottom: spec.stack_top_to_bottom.clone(),
        exile_zone: spec.exile_zone.iter().map(|c| c.card.clone()).collect(),
        combat: spec.combat.clone(),
        commander_damage_matrix: spec.commander_damage_matrix.clone(),
        commander_damage_entries: spec.commander_damage_entries.clone(),
        legal_actions: Vec::new(),
        recent_log: spec.recent_log.clone(),
        recent_emotes: spec.recent_emotes.clone(),
        replay_digest: spec.replay_digest,
    })
}

/// Maps a [`ef_commander_dedicated_server::RoomSummary`] into the Lobby Browser ViewModel row.
#[must_use]
pub fn dedicated_room_summary_to_ux(
    room: &ef_commander_dedicated_server::RoomSummary,
) -> ef_arena_client_ux::RoomSummaryView {
    use ef_arena_client_ux::{
        LobbyRoomFormat, RoomLifecycleStatus, RoomPrivacy, RoomSummaryView, SpectatorPolicy,
    };
    let format = match room.format {
        ef_format_ruleset_engine::FormatId::Commander => LobbyRoomFormat::Commander,
        ef_format_ruleset_engine::FormatId::Brawl => LobbyRoomFormat::Brawl,
        ef_format_ruleset_engine::FormatId::Oathbreaker => LobbyRoomFormat::Oathbreaker,
        ef_format_ruleset_engine::FormatId::TinyLeaders => LobbyRoomFormat::TinyLeaders,
        ef_format_ruleset_engine::FormatId::PauperCommander => LobbyRoomFormat::PauperCommander,
        ef_format_ruleset_engine::FormatId::HsrPlanarCommander => LobbyRoomFormat::PlanarCommander,
        ef_format_ruleset_engine::FormatId::Standard => LobbyRoomFormat::Standard,
        ef_format_ruleset_engine::FormatId::Modern => LobbyRoomFormat::Modern,
        _ => LobbyRoomFormat::Sandbox,
    };
    let status = match room.status {
        ef_commander_dedicated_server::RoomStatus::Lobby => RoomLifecycleStatus::Waiting,
        ef_commander_dedicated_server::RoomStatus::InProgress => RoomLifecycleStatus::InProgress,
        ef_commander_dedicated_server::RoomStatus::GameOver => RoomLifecycleStatus::Finished,
    };
    let rule_zero_preset = if room.rule0_summary.is_empty() {
        "Core".to_owned()
    } else {
        room.rule0_summary.join(", ")
    };
    RoomSummaryView {
        room_id: room.room_id.0.clone(),
        name: room.name.clone(),
        host_name: room.admin_seat.map_or_else(
            || "Server".to_owned(),
            |s| format!("Seat {}", u16::from(s) + 1),
        ),
        format,
        rule_zero_preset,
        seated_count: u8::try_from(room.occupied_seats).unwrap_or(u8::MAX),
        max_seats: room.max_seats,
        spectator_count: u16::try_from(room.spectator_count).unwrap_or(u16::MAX),
        spectator_policy: if room.allow_spectators {
            SpectatorPolicy::Allowed
        } else {
            SpectatorPolicy::Disabled
        },
        privacy: if room.has_password {
            RoomPrivacy::PasswordProtected
        } else {
            RoomPrivacy::Public
        },
        chess_clock_secs: u32::try_from(room.chess_clock_secs).unwrap_or(u32::MAX),
        status,
        latency_ms: 1,
    }
}

/// Maps a Lobby Browser [`ef_arena_client_ux::LobbyRoomFormat`] to an engine [`ef_format_ruleset_engine::FormatId`].
#[must_use]
pub const fn engine_format_from_lobby_ux(
    format: ef_arena_client_ux::LobbyRoomFormat,
) -> ef_format_ruleset_engine::FormatId {
    use ef_arena_client_ux::LobbyRoomFormat;
    use ef_format_ruleset_engine::FormatId;
    match format {
        LobbyRoomFormat::Commander => FormatId::Commander,
        LobbyRoomFormat::Brawl => FormatId::Brawl,
        LobbyRoomFormat::Oathbreaker => FormatId::Oathbreaker,
        LobbyRoomFormat::TinyLeaders => FormatId::TinyLeaders,
        LobbyRoomFormat::PauperCommander => FormatId::PauperCommander,
        LobbyRoomFormat::PlanarCommander => FormatId::HsrPlanarCommander,
        LobbyRoomFormat::Standard => FormatId::Standard,
        LobbyRoomFormat::Modern => FormatId::Modern,
        LobbyRoomFormat::Sandbox => FormatId::Sandbox,
    }
}
