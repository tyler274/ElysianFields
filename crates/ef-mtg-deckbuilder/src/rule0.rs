//! Rule-0 validation diagnostics for banlists, decklist visibility, ante mode,
//! forged variant policy, and multi-commander color identity unions.

use std::collections::{BTreeMap, BTreeSet};

use ef_mtg_rules::{ColorIdentity, CommanderLegality};
use serde::{Deserialize, Serialize};

use crate::decklist::{
    CardCatalogSnapshot, CatalogCardEntry, DeckFormat, DeckLegalityIssue, DeckLegalityReport,
    DeckList, DeckSection, validate_deck_legality,
};

/// Visibility policy controlling whether peers and spectators may inspect validated decklists.
///
/// Mirrors `ef_format_ruleset_engine::DecklistVisibility` 1:1 with `#[serde(rename_all = "snake_case")]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecklistVisibility {
    /// Default: only the host server (for validation) and owning seat see the decklist.
    #[default]
    Closed,
    /// Open-decklist mode: validated decklists may be inspected by peers and allowed spectators.
    Open,
}

/// Opt-in ante wagering mode controlled by Lobby Admin Rule-0 overrides.
///
/// Mirrors `ef_format_ruleset_engine::AnteRulesetMode` 1:1 with `#[serde(rename_all = "snake_case")]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnteRulesetMode {
    /// Default: ante wagering is disabled.
    #[default]
    Disabled,
    /// Opt-in ante wagering requiring unanimous consent from every wagering seat.
    EnabledUnanimousOnly,
}

impl AnteRulesetMode {
    /// Returns `true` when opt-in unanimous ante wagering is enabled.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::EnabledUnanimousOnly)
    }
}

/// Format legality policy separating competitive parity play from forged ascendancy play.
///
/// Mirrors `ef_format_ruleset_engine::ForgedVariantPolicy` 1:1 with `#[serde(rename_all = "snake_case")]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForgedVariantPolicy {
    /// Competitive parity default: forged stat/ability bonuses are zeroed while cosmetics stay.
    #[default]
    TournamentNormalized,
    /// Roguelike, PvPvE, or Rule-0 forged play: full forged bonuses apply.
    ForgedEnabled,
}

impl ForgedVariantPolicy {
    /// Returns `true` when forged gameplay stat/ability bonuses are enabled.
    #[must_use]
    pub const fn allows_forged(self) -> bool {
        matches!(self, Self::ForgedEnabled)
    }
}

/// Standardized format banlist paired with optional Rule-0 overrides.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BanlistPolicy {
    /// Base format standardized banlist.
    #[serde(default)]
    pub standard_banned_cards: BTreeSet<String>,
    /// Disable the base standardized banlist (`house_banned_cards` still apply).
    #[serde(default)]
    pub disable_banlist: bool,
    /// Cards explicitly unbanned via Rule-0 (`house_banned_cards` takes precedence).
    #[serde(default)]
    pub unbanned_cards: BTreeSet<String>,
    /// Cards explicitly house-banned via Rule-0 (highest precedence, fail-closed).
    #[serde(default)]
    pub house_banned_cards: BTreeSet<String>,
}

/// Commander pairing archetype used for multi-commander legality and identity union checks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommanderPairingKind {
    /// Standard solo commander.
    Solo,
    /// Generic `Partner`.
    Partner,
    /// Specific `Partner with <Name>`.
    PartnerWith {
        /// Expected partner name if known.
        expected_partner: Option<String>,
    },
    /// Creature with `Choose a Background`.
    ChooseABackground,
    /// Enchantment with subtype `Background`.
    Background,
    /// Creature with `Doctor's companion`.
    DoctorsCompanion,
    /// Time Lord Doctor paired with a `Doctor's companion`.
    TimeLordDoctor,
    /// Explicit multi-slot commander flag.
    MultiSlot,
}

impl CommanderPairingKind {
    /// Pure-ASCII human-readable label.
    #[must_use]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Solo => "Solo",
            Self::Partner => "Partner",
            Self::PartnerWith { .. } => "Partner with",
            Self::ChooseABackground => "Choose a Background",
            Self::Background => "Background",
            Self::DoctorsCompanion => "Doctor's Companion",
            Self::TimeLordDoctor => "Time Lord Doctor",
            Self::MultiSlot => "Multi-Slot",
        }
    }
}

/// Severity level for a Rule-0 diagnostic item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0DiagnosticSeverity {
    /// Informational readiness or normalization notice.
    Info,
    /// Non-blocking configuration override or caution.
    Warning,
    /// Blocking legality or policy violation.
    Error,
}

/// Machine-readable category code for a [`Rule0Diagnostic`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rule0DiagnosticCode {
    StandardBanlistViolation,
    HouseBannedCardViolation,
    HouseBanOverridesUnban,
    Rule0UnbannedCardNotice,
    BanlistDisabledNotice,
    RedundantUnbanNotice,
    DecklistVisibilityNotice,
    AnteDisabledNotice,
    AnteUnanimousConsentNotice,
    SoulboundStarterStakeBlocked,
    ForgedNormalizationSummary,
    MultiCommanderColorIdentityUnion,
    IncompatibleMultiCommanders,
    BaseLegalityIssue,
}

/// Single pure-ASCII structured diagnostic emitted by [`validate_deck_with_rule0`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0Diagnostic {
    /// Severity (`info`, `warning`, `error`).
    pub severity: Rule0DiagnosticSeverity,
    /// Stable diagnostic code.
    pub code: Rule0DiagnosticCode,
    /// Affected card name(s), if applicable.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cards: Vec<String>,
    /// Concise pure-ASCII human-readable summary.
    pub message: String,
}

impl Rule0Diagnostic {
    fn new(
        severity: Rule0DiagnosticSeverity,
        code: Rule0DiagnosticCode,
        cards: Vec<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            code,
            cards,
            message: message.into(),
        }
    }
}

/// Configuration for running Rule-0 deck validation diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Rule0DiagnosticConfig {
    /// Standardized format banlist and Rule-0 ban/unban overrides.
    #[serde(default)]
    pub banlist: BanlistPolicy,
    /// Peer/spectator decklist visibility mode (`closed` default vs `open`).
    #[serde(default)]
    pub decklist_visibility: DecklistVisibility,
    /// Opt-in unanimous ante wagering mode (`disabled` default vs `enabled_unanimous_only`).
    #[serde(default)]
    pub ante_mode: AnteRulesetMode,
    /// Forged variant stat legality policy (`tournament_normalized` default vs `forged_enabled`).
    #[serde(default)]
    pub forged_variant_policy: ForgedVariantPolicy,
    /// Whether the submitted deck is a soulbound starter deck.
    #[serde(default)]
    pub is_starter_deck: bool,
    /// Whether the caller is attempting to mark the deck/starter cards as stakeable for ante.
    #[serde(default)]
    pub attempt_stake_starter_deck: bool,
    /// Optional explicit set of soulbound card names in the player's collection.
    #[serde(default)]
    pub soulbound_cards: BTreeSet<String>,
    /// Number of forged-variant cards present in the deck.
    #[serde(default)]
    pub forged_card_count: usize,
    /// Optional per-card pairing overrides keyed by normalized lowercase card name.
    ///
    /// # Trust Boundary
    ///
    /// Only authoritative server or host ruleset loaders may populate this field.
    /// Never accept, deserialize, or merge `commander_pairing_overrides` from untrusted
    /// client payloads: overrides can bypass base `IneligibleCommander` and
    /// `IncompatibleCommanders` checks, and `PartnerWith { expected_partner: None }`
    /// permits pairing with any other `PartnerWith` entry.
    #[serde(default)]
    pub commander_pairing_overrides: BTreeMap<String, CommanderPairingKind>,
}

/// Complete Rule-0 validation report combining base legality and policy diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule0DiagnosticReport {
    /// Base format legality result from [`validate_deck_legality`].
    pub base_legality: DeckLegalityReport,
    /// Combined commander color identity after multi-commander union checks.
    pub effective_commander_identity: ColorIdentity,
    /// Effective decklist visibility policy.
    pub decklist_visibility: DecklistVisibility,
    /// Effective ante wagering mode.
    pub ante_mode: AnteRulesetMode,
    /// Effective forged variant normalization policy.
    pub forged_variant_policy: ForgedVariantPolicy,
    /// `true` when zero `Error`-severity diagnostics are present.
    pub is_legal: bool,
    /// Count of `Error`-severity diagnostics.
    pub error_count: usize,
    /// Count of `Warning`-severity diagnostics.
    pub warning_count: usize,
    /// Count of `Info`-severity diagnostics.
    pub info_count: usize,
    /// Ordered list of structured diagnostics.
    pub diagnostics: Vec<Rule0Diagnostic>,
    /// Pure-ASCII single-line summary strings suitable for lobby/CLI display.
    pub summary_lines: Vec<String>,
}

/// Validates a decklist against format legality and full Rule-0 policies.
///
/// # Trust Boundary
///
/// Callers must ensure [`Rule0DiagnosticConfig::commander_pairing_overrides`] is populated
/// exclusively from authoritative server/host ruleset metadata and never from untrusted
/// client input.
#[must_use]
pub fn validate_deck_with_rule0(
    deck: &DeckList,
    format: DeckFormat,
    catalog: &CardCatalogSnapshot,
    config: &Rule0DiagnosticConfig,
) -> Rule0DiagnosticReport {
    let base_legality = validate_deck_legality(deck, format, catalog);
    let mut diagnostics = Vec::new();

    // 1. Multi-commander pairing & color identity union check (Commander100).
    let (effective_commander_identity, allow_rule0_pair) = if format == DeckFormat::Commander100 {
        check_multi_commanders(deck, catalog, config, &mut diagnostics)
    } else {
        (base_legality.commander_identity, false)
    };

    // Carry forward base legality errors, suppressing only IncompatibleCommanders when
    // Rule-0 recognized a valid Background / Doctor's Companion / Partner With pair.
    for issue in &base_legality.issues {
        if allow_rule0_pair
            && matches!(
                issue,
                DeckLegalityIssue::IncompatibleCommanders { .. }
                    | DeckLegalityIssue::IneligibleCommander { .. }
            )
        {
            continue;
        }
        diagnostics.push(Rule0Diagnostic::new(
            Rule0DiagnosticSeverity::Error,
            Rule0DiagnosticCode::BaseLegalityIssue,
            Vec::new(),
            format!("base legality: {issue:?}"),
        ));
    }

    // 2. Standardized banlist vs custom house_banned_cards / unbanned_cards / disable_banlist.
    check_banlist_policy(deck, format, &config.banlist, &mut diagnostics);

    // 3. DecklistVisibility lobby readiness notice.
    let visibility_msg = match config.decklist_visibility {
        DecklistVisibility::Closed => {
            "Decklist visibility CLOSED: host validates decks privately; peer and spectator inspection is redacted until post-game."
        }
        DecklistVisibility::Open => {
            "Decklist visibility OPEN: validated decklists and names may be inspected by seated peers and allowed spectators."
        }
    };
    diagnostics.push(Rule0Diagnostic::new(
        Rule0DiagnosticSeverity::Info,
        Rule0DiagnosticCode::DecklistVisibilityNotice,
        Vec::new(),
        visibility_msg,
    ));

    // 4. AnteRulesetMode and soulbound starter-deck protection.
    check_ante_policy(deck, config, &mut diagnostics);

    // 5. ForgedVariantPolicy normalization summary.
    let forged_msg = match config.forged_variant_policy {
        ForgedVariantPolicy::TournamentNormalized => format!(
            "Forged variant policy TOURNAMENT_NORMALIZED: {} forged card(s) have stat and ability-slot bonuses zeroed while cosmetic shimmer tier and grade remain preserved.",
            config.forged_card_count
        ),
        ForgedVariantPolicy::ForgedEnabled => format!(
            "Forged variant policy FORGED_ENABLED: {} forged card(s) keep full ascendancy stat and ability-slot bonuses for roguelike, PvPvE, or Rule-0 pods.",
            config.forged_card_count
        ),
    };
    diagnostics.push(Rule0Diagnostic::new(
        Rule0DiagnosticSeverity::Info,
        Rule0DiagnosticCode::ForgedNormalizationSummary,
        Vec::new(),
        forged_msg,
    ));

    let error_count = diagnostics
        .iter()
        .filter(|d| d.severity == Rule0DiagnosticSeverity::Error)
        .count();
    let warning_count = diagnostics
        .iter()
        .filter(|d| d.severity == Rule0DiagnosticSeverity::Warning)
        .count();
    let info_count = diagnostics
        .iter()
        .filter(|d| d.severity == Rule0DiagnosticSeverity::Info)
        .count();

    let summary_lines: Vec<String> = diagnostics
        .iter()
        .map(|d| {
            let tag = match d.severity {
                Rule0DiagnosticSeverity::Info => "INFO",
                Rule0DiagnosticSeverity::Warning => "WARN",
                Rule0DiagnosticSeverity::Error => "ERROR",
            };
            format!("[{tag}] {}", d.message)
        })
        .collect();

    Rule0DiagnosticReport {
        base_legality,
        effective_commander_identity,
        decklist_visibility: config.decklist_visibility,
        ante_mode: config.ante_mode,
        forged_variant_policy: config.forged_variant_policy,
        is_legal: error_count == 0,
        error_count,
        warning_count,
        info_count,
        diagnostics,
        summary_lines,
    }
}

fn norm_key(name: &str) -> String {
    ef_hsr_sets::ascii_safe_display_text(name.trim()).to_ascii_lowercase()
}

fn deck_card_names(deck: &DeckList, format: DeckFormat) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let sections: &[DeckSection] = if format == DeckFormat::Commander100 {
        &[
            DeckSection::Commander,
            DeckSection::Companion,
            DeckSection::Deck,
        ]
    } else {
        &[
            DeckSection::Commander,
            DeckSection::Companion,
            DeckSection::Deck,
            DeckSection::Sideboard,
        ]
    };
    for &sec in sections {
        for entry in deck.section(sec) {
            if entry.quantity > 0 {
                map.entry(norm_key(&entry.name))
                    .or_insert_with(|| entry.name.clone());
            }
        }
    }
    map
}

fn check_banlist_policy(
    deck: &DeckList,
    format: DeckFormat,
    policy: &BanlistPolicy,
    diagnostics: &mut Vec<Rule0Diagnostic>,
) {
    let deck_cards = deck_card_names(deck, format);
    let standard_norm: BTreeMap<String, String> = policy
        .standard_banned_cards
        .iter()
        .map(|s| (norm_key(s), s.clone()))
        .collect();
    let unbanned_norm: BTreeMap<String, String> = policy
        .unbanned_cards
        .iter()
        .map(|s| (norm_key(s), s.clone()))
        .collect();
    let house_banned_norm: BTreeMap<String, String> = policy
        .house_banned_cards
        .iter()
        .map(|s| (norm_key(s), s.clone()))
        .collect();

    // Detect conflicts where a card is both house-banned and unbanned (house ban wins).
    for (k, display) in &house_banned_norm {
        if unbanned_norm.contains_key(k) {
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Warning,
                Rule0DiagnosticCode::HouseBanOverridesUnban,
                vec![display.clone()],
                format!(
                    "Rule-0 conflict: '{display}' is listed in both house_banned_cards and unbanned_cards; house ban takes precedence."
                ),
            ));
        }
    }

    // Warn on redundant unbans.
    for (k, display) in &unbanned_norm {
        if !house_banned_norm.contains_key(k)
            && (policy.disable_banlist || !standard_norm.contains_key(k))
        {
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Info,
                Rule0DiagnosticCode::RedundantUnbanNotice,
                vec![display.clone()],
                format!("Rule-0 unban entry '{display}' is not banned in the active base banlist."),
            ));
        }
    }

    let mut suppressed_by_disable = Vec::new();
    for (k, display) in &deck_cards {
        let is_house_banned = house_banned_norm.contains_key(k);
        let is_standard_banned = standard_norm.contains_key(k);
        let is_unbanned = unbanned_norm.contains_key(k);

        if is_house_banned {
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Error,
                Rule0DiagnosticCode::HouseBannedCardViolation,
                vec![display.clone()],
                format!("House-banned card '{display}' is not legal under lobby Rule-0 policy."),
            ));
        } else if is_standard_banned {
            if policy.disable_banlist {
                suppressed_by_disable.push(display.clone());
            } else if is_unbanned {
                diagnostics.push(Rule0Diagnostic::new(
                    Rule0DiagnosticSeverity::Info,
                    Rule0DiagnosticCode::Rule0UnbannedCardNotice,
                    vec![display.clone()],
                    format!(
                        "Card '{display}' is on the standardized banlist but allowed via Rule-0 unbanned_cards."
                    ),
                ));
            } else {
                diagnostics.push(Rule0Diagnostic::new(
                    Rule0DiagnosticSeverity::Error,
                    Rule0DiagnosticCode::StandardBanlistViolation,
                    vec![display.clone()],
                    format!("Card '{display}' is banned under the standardized format banlist."),
                ));
            }
        }
    }

    if policy.disable_banlist {
        let msg = if suppressed_by_disable.is_empty() {
            "Standardized banlist is DISABLED via Rule-0 (explicit house_banned_cards still apply)."
                .to_string()
        } else {
            format!(
                "Standardized banlist is DISABLED via Rule-0; allowing {} normally banned card(s): {}.",
                suppressed_by_disable.len(),
                suppressed_by_disable.join(", ")
            )
        };
        diagnostics.push(Rule0Diagnostic::new(
            Rule0DiagnosticSeverity::Warning,
            Rule0DiagnosticCode::BanlistDisabledNotice,
            suppressed_by_disable,
            msg,
        ));
    }
}

fn check_ante_policy(
    deck: &DeckList,
    config: &Rule0DiagnosticConfig,
    diagnostics: &mut Vec<Rule0Diagnostic>,
) {
    match config.ante_mode {
        AnteRulesetMode::Disabled => {
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Info,
                Rule0DiagnosticCode::AnteDisabledNotice,
                Vec::new(),
                "Ante wagering is DISABLED (default safe mode); no cards are escrowed or transferred.",
            ));
        }
        AnteRulesetMode::EnabledUnanimousOnly => {
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Warning,
                Rule0DiagnosticCode::AnteUnanimousConsentNotice,
                Vec::new(),
                "Ante wagering is ENABLED_UNANIMOUS_ONLY: match start requires explicit consent from every wagering seat.",
            ));
        }
    }

    if config.attempt_stake_starter_deck {
        let soulbound_norm: BTreeSet<String> =
            config.soulbound_cards.iter().map(|c| norm_key(c)).collect();
        let mut blocked_cards: Vec<String> = deck
            .commander
            .iter()
            .chain(&deck.companion)
            .chain(&deck.deck)
            .chain(&deck.sideboard)
            .filter(|e| soulbound_norm.contains(&norm_key(&e.name)))
            .map(|e| e.name.clone())
            .collect();
        blocked_cards.sort();
        blocked_cards.dedup();

        if config.is_starter_deck || !blocked_cards.is_empty() {
            let reason = if config.is_starter_deck {
                "Soulbound starter decks cannot be marked as stakeable or wagered in ante matches (unlosable starter-deck floor)."
                    .to_string()
            } else {
                format!(
                    "Soulbound starter card(s) cannot be staked or wagered in ante matches: {}.",
                    blocked_cards.join(", ")
                )
            };
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Error,
                Rule0DiagnosticCode::SoulboundStarterStakeBlocked,
                blocked_cards,
                reason,
            ));
        }
    }
}

fn check_multi_commanders(
    deck: &DeckList,
    catalog: &CardCatalogSnapshot,
    config: &Rule0DiagnosticConfig,
    diagnostics: &mut Vec<Rule0Diagnostic>,
) -> (ColorIdentity, bool) {
    let mut resolved: Vec<(&str, &CatalogCardEntry, CommanderPairingKind)> = Vec::new();
    let mut identity = ColorIdentity::EMPTY;

    for entry in &deck.commander {
        if let Some(card) = catalog.find_by_name(&entry.name) {
            identity = identity.union(card.color_identity);
            let kind = infer_pairing_kind(&entry.name, card, &config.commander_pairing_overrides);
            for _ in 0..entry.quantity {
                resolved.push((entry.name.as_str(), card, kind.clone()));
            }
        }
    }

    let (valid_rule0_pair, pairing_label) = match resolved.as_slice() {
        [] => (false, "None"),
        [_] => (false, "Solo"),
        [(_, _, a), (_, _, b)] => evaluate_pair(a, b, resolved[0].0, resolved[1].0),
        _ => (false, "TooManyCommanders"),
    };

    if resolved.len() == 2 {
        let names = vec![resolved[0].0.to_owned(), resolved[1].0.to_owned()];
        if !valid_rule0_pair {
            diagnostics.push(Rule0Diagnostic::new(
                Rule0DiagnosticSeverity::Error,
                Rule0DiagnosticCode::IncompatibleMultiCommanders,
                names.clone(),
                format!(
                    "Incompatible multi-commander pairing: '{}' ({}) cannot pair with '{}' ({}).",
                    resolved[0].0,
                    resolved[0].2.label(),
                    resolved[1].0,
                    resolved[1].2.label()
                ),
            ));
        }

        let mut off_color = Vec::new();
        for entry in &deck.deck {
            if let Some(card) = catalog.find_by_name(&entry.name)
                && !card.color_identity.is_subset_of(identity)
            {
                off_color.push(entry.name.clone());
            }
        }
        let sev = if off_color.is_empty() {
            Rule0DiagnosticSeverity::Info
        } else {
            Rule0DiagnosticSeverity::Error
        };
        let msg = if off_color.is_empty() {
            format!(
                "Multi-commander color identity union ({pairing_label}): {} covers all mainboard cards.",
                format_identity(identity)
            )
        } else {
            format!(
                "Multi-commander color identity union ({pairing_label}): {} rejects off-color card(s): {}.",
                format_identity(identity),
                off_color.join(", ")
            )
        };
        diagnostics.push(Rule0Diagnostic::new(
            sev,
            Rule0DiagnosticCode::MultiCommanderColorIdentityUnion,
            off_color,
            msg,
        ));
    }

    (identity, valid_rule0_pair)
}

fn infer_pairing_kind(
    name: &str,
    card: &CatalogCardEntry,
    overrides: &BTreeMap<String, CommanderPairingKind>,
) -> CommanderPairingKind {
    let key = norm_key(name);
    if let Some(kind) = overrides.get(&key) {
        return kind.clone();
    }

    let oracle_norm = card.oracle_text.replace('\u{2019}', "'");
    let oracle_lower = oracle_norm.to_ascii_lowercase();
    let type_lower = card.type_line.to_ascii_lowercase();

    if let Some(pos) = oracle_lower.find("partner with ") {
        let after = &oracle_norm[pos + "partner with ".len()..];
        let partner = after
            .split(['(', '\n', ';', '.'])
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        return CommanderPairingKind::PartnerWith {
            expected_partner: partner,
        };
    }
    if oracle_lower.contains("choose a background") {
        return CommanderPairingKind::ChooseABackground;
    }
    if oracle_lower.contains("doctor's companion") || oracle_lower.contains("doctors companion") {
        return CommanderPairingKind::DoctorsCompanion;
    }
    if type_lower.contains("time lord") && type_lower.contains("doctor") {
        return CommanderPairingKind::TimeLordDoctor;
    }
    if type_lower.contains("background") {
        return CommanderPairingKind::Background;
    }

    match card.commander_legality {
        CommanderLegality::Partner => CommanderPairingKind::Partner,
        CommanderLegality::MultiSlot => CommanderPairingKind::MultiSlot,
        CommanderLegality::Single | CommanderLegality::NotEligible => CommanderPairingKind::Solo,
    }
}

fn evaluate_pair(
    a: &CommanderPairingKind,
    b: &CommanderPairingKind,
    name_a: &str,
    name_b: &str,
) -> (bool, &'static str) {
    match (a, b) {
        (CommanderPairingKind::Partner, CommanderPairingKind::Partner) => (true, "Partner"),
        (
            CommanderPairingKind::PartnerWith {
                expected_partner: pa,
            },
            CommanderPairingKind::PartnerWith {
                expected_partner: pb,
            },
        ) => {
            let a_ok = pa
                .as_deref()
                .is_none_or(|p| norm_key(p) == norm_key(name_b));
            let b_ok = pb
                .as_deref()
                .is_none_or(|p| norm_key(p) == norm_key(name_a));
            (a_ok && b_ok, "Partner with")
        }
        (CommanderPairingKind::ChooseABackground, CommanderPairingKind::Background)
        | (CommanderPairingKind::Background, CommanderPairingKind::ChooseABackground) => {
            (true, "Choose a Background")
        }
        (CommanderPairingKind::DoctorsCompanion, CommanderPairingKind::TimeLordDoctor)
        | (CommanderPairingKind::TimeLordDoctor, CommanderPairingKind::DoctorsCompanion) => {
            (true, "Doctor's Companion")
        }
        (CommanderPairingKind::MultiSlot, CommanderPairingKind::MultiSlot) => (true, "Multi-Slot"),
        _ => (false, "Incompatible"),
    }
}

fn format_identity(id: ColorIdentity) -> String {
    let mut s = String::new();
    for color in id.colors() {
        let ch = match color {
            ef_mtg_rules::Color::White => 'W',
            ef_mtg_rules::Color::Blue => 'U',
            ef_mtg_rules::Color::Black => 'B',
            ef_mtg_rules::Color::Red => 'R',
            ef_mtg_rules::Color::Green => 'G',
        };
        s.push(ch);
    }
    if s.is_empty() { "C".to_owned() } else { s }
}
