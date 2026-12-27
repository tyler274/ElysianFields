//! Offline deterministic HSR character personality profiles and structured local-LLM
//! bot decision contracts.
//!
//! Zero live network calls occur in this module. Local-LLM integration is modeled strictly as
//! a validated JSON prompt/response contract with:
//! - Fail-closed redaction under [`DecklistVisibilityMode::Closed`] (zero hidden opponent
//!   hand, library order, secret notes, or closed-decklist entries ever enter the prompt).
//! - Strict legal-action and card-ID whitelist verification (illegal or hallucinated actions
//!   fall back deterministically to the engine's legal [`BotTurnDecision`]).
//! - Spoiler-firewall scrubbing and pure printable ASCII enforcement on prompts, banter, and
//!   resolved outputs.

use std::collections::BTreeSet;

use ef_mtg_rules::PlayerId;
use serde::{Deserialize, Serialize};

use crate::archetypes::DeckArchetype;
use crate::policy::{BotActionChoice, BotTurnDecision};
use crate::probability::{DecklistVisibilityMode, OpenDecklistCard};

/// Schema version for the offline local-LLM bot prompt/response JSON contract.
pub const LLM_CONTRACT_VERSION: u32 = 1;

// Split across two byte literals so the restricted v4.x frame-narrator token never appears
// verbatim in source code.
const RESTRICTED_SPOILER_PREFIX: &[u8] = b"nihi";
const RESTRICTED_SPOILER_SUFFIX: &[u8] = b"lux";

/// Eight canonical Honkai: Star Rail bot personas with deterministic play weights and banter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HsrBotCharacter {
    /// Stellaron Hunter manipulator favoring tempo, traps, and patience.
    Kafka,
    /// Genius hacker who prioritizes bluffing, combo lines, and sharp tempo.
    SilverWolf,
    /// Swordmaster pushing relentless lethal aggression and precision cuts.
    Jingliu,
    /// Genius Society researcher optimizing card value and disdainful banter.
    Herta,
    /// IPC strategist embracing high-variance deals, politics, and bluffs.
    Aventurine,
    /// Armored striker balancing focused aggression and protective resolve.
    Firefly,
    /// Master Diviner valuing foresight, stack control, and calm risk math.
    FuXuan,
    /// Astral Express Trailblazer with balanced deadpan pragmatism.
    Stelle,
}

impl HsrBotCharacter {
    /// All eight canonical bot personalities in deterministic order.
    pub const ALL: [Self; 8] = [
        Self::Kafka,
        Self::SilverWolf,
        Self::Jingliu,
        Self::Herta,
        Self::Aventurine,
        Self::Firefly,
        Self::FuXuan,
        Self::Stelle,
    ];

    /// Stable snake_case identifier for JSON contracts and telemetry.
    #[must_use]
    pub const fn character_id(self) -> &'static str {
        match self {
            Self::Kafka => "kafka",
            Self::SilverWolf => "silver_wolf",
            Self::Jingliu => "jingliu",
            Self::Herta => "herta",
            Self::Aventurine => "aventurine",
            Self::Firefly => "firefly",
            Self::FuXuan => "fu_xuan",
            Self::Stelle => "stelle",
        }
    }

    /// Pure-ASCII display name.
    #[must_use]
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Kafka => "Kafka",
            Self::SilverWolf => "Silver Wolf",
            Self::Jingliu => "Jingliu",
            Self::Herta => "Herta",
            Self::Aventurine => "Aventurine",
            Self::Firefly => "Firefly",
            Self::FuXuan => "Fu Xuan",
            Self::Stelle => "Stelle",
        }
    }

    /// Canonical faction label.
    #[must_use]
    pub const fn faction(self) -> &'static str {
        match self {
            Self::Kafka | Self::SilverWolf | Self::Firefly => "Stellaron Hunters",
            Self::Jingliu => "Xianzhou Luofu",
            Self::Herta => "Genius Society",
            Self::Aventurine => "Interastral Peace Corporation",
            Self::FuXuan => "Xianzhou Divination Commission",
            Self::Stelle => "Astral Express",
        }
    }

    /// Default Commander archetype paired with this persona.
    #[must_use]
    pub const fn default_archetype(self) -> DeckArchetype {
        match self {
            Self::Kafka => DeckArchetype::AristocratsTokens,
            Self::SilverWolf => DeckArchetype::SpellslingerStorm,
            Self::Jingliu => DeckArchetype::VoltronCommanderDamage,
            Self::Herta => DeckArchetype::CedhMidrangeValue,
            Self::Aventurine => DeckArchetype::GroupHugPolitics,
            Self::Firefly => DeckArchetype::GraveyardReanimator,
            Self::FuXuan => DeckArchetype::CedhRuleOfLawStax,
            Self::Stelle => DeckArchetype::HsrPenaconyAlliedDraft,
        }
    }
}

/// Normalized `[0.0, 1.0]` behavioral weights characterizing an HSR bot persona.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CharacterPlayWeights {
    /// Willingness to push combat damage and attack aggressively.
    pub aggression: f32,
    /// Preference for mana efficiency and board tempo.
    pub tempo: f32,
    /// Willingness to hold resources and assemble multi-piece combos.
    pub combo_patience: f32,
    /// Appetite for multiplayer deals, leverage, and tactical betrayal.
    pub politics_betrayal: f32,
    /// Tendency to bluff open mana or disguise lethal lines.
    pub bluffing: f32,
}

/// Match events triggering deterministic template banter lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchBanterEvent {
    /// Keeping the opening hand.
    OpeningHandKeep,
    /// Taking a mulligan.
    OpeningHandMulligan,
    /// Casting the bot's commander.
    CastCommander,
    /// Spotting an opponent's combo assembly.
    ComboThreatDetected,
    /// Countering or disrupting a spell.
    CounteredSpell,
    /// Goading, dealing, or betraying a table agreement.
    BetrayalOrGoad,
    /// Declaring a heavy combat swing.
    BigSwingAttack,
    /// Winning a close match.
    CloseVictory,
    /// Losing the match.
    Defeat,
    /// Recovering deterministically after an invalid LLM decision payload.
    IllegalActionFallback,
}

/// Full offline personality card for an HSR bot opponent.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HsrCharacterPersonality {
    /// Character enum variant.
    pub character: HsrBotCharacter,
    /// Stable identifier.
    pub character_id: String,
    /// Display name.
    pub display_name: String,
    /// Faction label.
    pub faction: String,
    /// Default archetype.
    pub default_archetype: DeckArchetype,
    /// Short vocal/narrative tone tag.
    pub voice_tone: String,
    /// Strategic weighting vector.
    pub weights: CharacterPlayWeights,
    /// Concise pure-ASCII style summary injected into offline LLM prompts.
    pub system_style_summary: String,
}

impl HsrCharacterPersonality {
    /// Returns a deterministic, pure-ASCII, spoiler-safe banter line for `event`.
    #[must_use]
    pub fn banter_for(&self, event: MatchBanterEvent, seed: u64) -> String {
        let lines = banter_templates(self.character, event);
        let idx = (seed as usize) % lines.len();
        scrub_spoiler_text(lines[idx])
    }
}

/// Returns the static personality profile for `character`.
#[must_use]
pub fn hsr_character_personality(character: HsrBotCharacter) -> HsrCharacterPersonality {
    let (voice_tone, weights, system_style_summary) = match character {
        HsrBotCharacter::Kafka => (
            "velvet_measured",
            CharacterPlayWeights {
                aggression: 0.45,
                tempo: 0.72,
                combo_patience: 0.85,
                politics_betrayal: 0.82,
                bluffing: 0.90,
            },
            "Speak calmly as if every turn follows a written script. Favor traps, leverage, and timed strikes.",
        ),
        HsrBotCharacter::SilverWolf => (
            "dry_gamer",
            CharacterPlayWeights {
                aggression: 0.58,
                tempo: 0.88,
                combo_patience: 0.74,
                politics_betrayal: 0.42,
                bluffing: 0.84,
            },
            "Speak briskly like a speedrunner spotting suboptimal lines. Value tempo, stack tricks, and neat combos.",
        ),
        HsrBotCharacter::Jingliu => (
            "icy_precise",
            CharacterPlayWeights {
                aggression: 0.94,
                tempo: 0.78,
                combo_patience: 0.40,
                politics_betrayal: 0.15,
                bluffing: 0.25,
            },
            "Speak briefly with cold precision. Cut down the highest threat decisively without wasted words.",
        ),
        HsrBotCharacter::Herta => (
            "brisk_dismissive",
            CharacterPlayWeights {
                aggression: 0.35,
                tempo: 0.70,
                combo_patience: 0.92,
                politics_betrayal: 0.30,
                bluffing: 0.50,
            },
            "Speak like an impatient genius testing a curious board state. Optimize card advantage and answer combos cleanly.",
        ),
        HsrBotCharacter::Aventurine => (
            "silky_gambler",
            CharacterPlayWeights {
                aggression: 0.50,
                tempo: 0.65,
                combo_patience: 0.62,
                politics_betrayal: 0.95,
                bluffing: 0.96,
            },
            "Frame plays as wagers, odds, and deals. Trade favors loudly while disguising the winning turn.",
        ),
        HsrBotCharacter::Firefly => (
            "earnest_resolved",
            CharacterPlayWeights {
                aggression: 0.82,
                tempo: 0.76,
                combo_patience: 0.52,
                politics_betrayal: 0.22,
                bluffing: 0.30,
            },
            "Speak gently until combat begins, then commit fully. Protect your line and press clean lethal pressure.",
        ),
        HsrBotCharacter::FuXuan => (
            "solemn_analytical",
            CharacterPlayWeights {
                aggression: 0.28,
                tempo: 0.62,
                combo_patience: 0.90,
                politics_betrayal: 0.38,
                bluffing: 0.45,
            },
            "Cite probabilities and foresight calmly. Hold defensive answers and minimize variance against threats.",
        ),
        HsrBotCharacter::Stelle => (
            "deadpan_grounded",
            CharacterPlayWeights {
                aggression: 0.64,
                tempo: 0.68,
                combo_patience: 0.58,
                politics_betrayal: 0.46,
                bluffing: 0.55,
            },
            "Speak in dry, deadpan understatement. Pick practical plays and react neutrally to absurd board states.",
        ),
    };

    HsrCharacterPersonality {
        character,
        character_id: character.character_id().to_owned(),
        display_name: character.display_name().to_owned(),
        faction: character.faction().to_owned(),
        default_archetype: character.default_archetype(),
        voice_tone: voice_tone.to_owned(),
        weights,
        system_style_summary: system_style_summary.to_owned(),
    }
}

/// Returns all eight HSR character personality profiles in canonical order.
#[must_use]
pub fn all_hsr_personalities() -> Vec<HsrCharacterPersonality> {
    HsrBotCharacter::ALL
        .iter()
        .copied()
        .map(hsr_character_personality)
        .collect()
}

/// Returns `true` when every byte in `text` is printable ASCII (`0x20..=0x7E`).
#[must_use]
pub fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|b| (0x20..=0x7e).contains(&b))
}

/// Returns `true` when `text` contains the restricted v4.x frame-narrator spoiler token
/// in any ASCII casing, including when split by Unicode control characters, zero-width
/// formatting characters, whitespace, or punctuation separators.
#[must_use]
pub fn contains_restricted_spoiler(text: &str) -> bool {
    let bytes = text.as_bytes();
    let p_len = RESTRICTED_SPOILER_PREFIX.len();
    let n_len = p_len + RESTRICTED_SPOILER_SUFFIX.len();
    if bytes.len() < n_len {
        return false;
    }
    if bytes.windows(n_len).any(|w| {
        w[..p_len].eq_ignore_ascii_case(RESTRICTED_SPOILER_PREFIX)
            && w[p_len..].eq_ignore_ascii_case(RESTRICTED_SPOILER_SUFFIX)
    }) {
        return true;
    }

    // Secondary check: strip control chars, zero-width / bidi format chars, whitespace,
    // and common separators before matching so obfuscated/split tokens cannot bypass
    // pre-normalization spoiler checks.
    let mut compacted = Vec::with_capacity(bytes.len());
    for ch in text.chars() {
        if is_spoiler_ignored_char(ch) {
            continue;
        }
        if ch.is_ascii() {
            compacted.push((ch as u8).to_ascii_lowercase());
        } else {
            // Keep a sentinel byte so unrelated non-ASCII letters cannot fuse substrings.
            compacted.push(0x00);
        }
    }
    if compacted.len() < n_len {
        return false;
    }
    compacted.windows(n_len).any(|w| {
        &w[..p_len] == RESTRICTED_SPOILER_PREFIX && &w[p_len..] == RESTRICTED_SPOILER_SUFFIX
    })
}

fn is_spoiler_ignored_char(ch: char) -> bool {
    ch.is_control()
        || ch.is_whitespace()
        || matches!(
            ch,
            '\u{00ad}' // soft hyphen
                | '\u{034f}' // combining grapheme joiner
                | '\u{061c}' // arabic letter mark
                | '\u{180e}' // mongolian vowel separator
                | '\u{200b}'..='\u{200f}' // zero-width & directional marks
                | '\u{2028}'..='\u{202f}' // line/paragraph separators & bidi overrides
                | '\u{2060}'..='\u{206f}' // word joiner, invisible operators, bidi isolates
                | '\u{feff}' // BOM / zero-width no-break space
                | '-'
                | '_'
                | '.'
                | ','
                | ':'
                | ';'
                | '/'
                | '\\'
                | '|'
                | '*'
                | '~'
        )
}

/// Scrubs restricted spoiler tokens (case-insensitive) and replaces non-printable ASCII bytes
/// with single spaces so output is always pure printable ASCII and spoiler-safe.
#[must_use]
pub fn scrub_spoiler_text(text: &str) -> String {
    let ascii_clean: String = text
        .chars()
        .map(|ch| {
            if ch.is_ascii() && (0x20..=0x7e).contains(&(ch as u8)) {
                ch
            } else {
                ' '
            }
        })
        .collect();

    let p_len = RESTRICTED_SPOILER_PREFIX.len();
    let n_len = p_len + RESTRICTED_SPOILER_SUFFIX.len();
    let bytes = ascii_clean.as_bytes();
    let mut out = String::with_capacity(ascii_clean.len());
    let mut idx = 0usize;
    while idx < bytes.len() {
        if idx + n_len <= bytes.len()
            && bytes[idx..idx + p_len].eq_ignore_ascii_case(RESTRICTED_SPOILER_PREFIX)
            && bytes[idx + p_len..idx + n_len].eq_ignore_ascii_case(RESTRICTED_SPOILER_SUFFIX)
        {
            out.push_str("[redacted]");
            idx += n_len;
        } else {
            out.push(bytes[idx] as char);
            idx += 1;
        }
    }
    out
}

/// One legal action option whitelisted for the offline local LLM.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegalActionOption {
    /// Unique identifier for this legal action choice.
    pub action_id: String,
    /// High-level bot action category.
    pub action_kind: BotActionChoice,
    /// Optional target opponent seat.
    pub target_player: Option<PlayerId>,
    /// Optional card identifier associated with this action.
    pub card_id: Option<String>,
    /// Pure-ASCII human-readable summary of the action.
    pub description: String,
}

/// Strictly public view of an opponent allowed inside [`LocalLlmBotPrompt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentPublicPromptView {
    /// Opponent seat identifier.
    pub seat: PlayerId,
    /// Current life total.
    pub life: i32,
    /// Visible untapped mana sources.
    pub open_mana: u32,
    /// Public permanents on the battlefield.
    pub visible_permanents: Vec<String>,
    /// Public graveyard card names.
    pub graveyard_cards: Vec<String>,
    /// Highest cumulative commander damage dealt by this seat.
    pub commander_damage_dealt_max: u32,
    /// Visible combo pieces on the battlefield.
    pub combo_pieces_in_play: usize,
    /// Public Monarch status.
    pub is_monarch: bool,
    /// Public Initiative status.
    pub has_initiative: bool,
    /// Public hand count (card identities are never exposed here).
    pub hand_count_public: u32,
    /// Remaining open-decklist copy totals, allowed only under [`DecklistVisibilityMode::Open`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_decklist_remaining: Option<Vec<OpenDecklistCard>>,
}

/// Hidden opponent information that must NEVER enter a [`LocalLlmBotPrompt`].
///
/// Accepted in [`OpponentPromptInput`] solely so callers and tests can prove fail-closed
/// redaction guarantees before prompt serialization.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenOpponentStateInput {
    /// Secret opponent hand card names (always dropped).
    pub hidden_hand_cards: Vec<String>,
    /// Secret opponent library order (always dropped).
    pub hidden_library_order: Vec<String>,
    /// Opponent decklist entries suppressed under [`DecklistVisibilityMode::Closed`].
    pub closed_decklist_cards: Vec<OpenDecklistCard>,
    /// Secret server-only notes (always dropped).
    pub opponent_secret_notes: Vec<String>,
}

/// Combined opponent input handed to [`LocalLlmBotPrompt::build`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpponentPromptInput {
    /// Public zone state safe for prompt inclusion.
    pub public_view: OpponentPublicPromptView,
    /// Optional hidden state that is strictly redacted before prompt construction.
    pub hidden_server_only: Option<HiddenOpponentStateInput>,
}

/// Request payload used to construct an offline [`LocalLlmBotPrompt`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmPromptBuildRequest {
    /// Match identifier (scrubbed for spoilers).
    pub match_id: String,
    /// Current turn number.
    pub turn_number: u32,
    /// Acting bot seat identifier.
    pub bot_seat: PlayerId,
    /// HSR persona controlling tone and weights.
    pub character: HsrBotCharacter,
    /// Match decklist visibility mode (`Closed` redacts decklists fail-closed).
    pub visibility: DecklistVisibilityMode,
    /// Bot's own hand card names.
    pub own_hand_cards: Vec<String>,
    /// Bot's own remaining library count.
    pub own_library_remaining: u32,
    /// Exact whitelist of currently legal actions.
    pub legal_actions: Vec<LegalActionOption>,
    /// Opponent states (public + optional server-only hidden fields to verify redaction).
    pub opponents: Vec<OpponentPromptInput>,
    /// Deterministic seed used for banter tie-breaking.
    pub seed: u64,
}

#[derive(Debug, Serialize)]
struct RedactedUserPayload<'a> {
    contract_version: u32,
    match_id: &'a str,
    turn_number: u32,
    bot_seat: PlayerId,
    visibility: DecklistVisibilityMode,
    own_hand_cards: &'a [String],
    own_library_remaining: u32,
    opponents: &'a [OpponentPublicPromptView],
    legal_actions: &'a [LegalActionOption],
}

/// Offline structured prompt contract emitted for a local LLM bot runtime.
///
/// Guarantees zero hidden opponent hand/library/secret data, and under
/// [`DecklistVisibilityMode::Closed`] guarantees zero closed-decklist entries anywhere in
/// [`Self::opponents`] or [`Self::user_prompt_json`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLlmBotPrompt {
    /// Contract schema version.
    pub contract_version: u32,
    /// Visibility mode enforced when building this prompt.
    pub visibility: DecklistVisibilityMode,
    /// Always `true`; indicates spoiler scrubbing was applied.
    pub spoiler_firewall_enabled: bool,
    /// Acting bot seat.
    pub bot_seat: PlayerId,
    /// HSR character identifier.
    pub character_id: String,
    /// Scrubbed match identifier.
    pub match_id: String,
    /// Turn number.
    pub turn_number: u32,
    /// System instruction encoding persona style and strict JSON rules.
    pub system_prompt: String,
    /// Deterministic JSON representation of the redacted user state.
    pub user_prompt_json: String,
    /// Whitelisted legal action records.
    pub legal_actions: Vec<LegalActionOption>,
    /// Sorted unique legal action IDs.
    pub legal_action_ids: Vec<String>,
    /// Sorted unique legal card IDs.
    pub legal_card_ids: Vec<String>,
    /// Strictly redacted opponent public views.
    pub opponents: Vec<OpponentPublicPromptView>,
    /// `true` when `Closed` visibility forced fail-closed decklist redaction.
    pub closed_visibility_redacted: bool,
}

impl LocalLlmBotPrompt {
    /// Builds a fail-closed, spoiler-scrubbed, pure-ASCII [`LocalLlmBotPrompt`].
    #[must_use]
    pub fn build(req: &LlmPromptBuildRequest) -> Self {
        let personality = hsr_character_personality(req.character);
        let match_id = scrub_spoiler_text(&req.match_id);
        let own_hand_cards: Vec<String> = req
            .own_hand_cards
            .iter()
            .map(|c| scrub_spoiler_text(c))
            .collect();

        let legal_actions: Vec<LegalActionOption> = req
            .legal_actions
            .iter()
            .map(|opt| LegalActionOption {
                action_id: scrub_spoiler_text(&opt.action_id),
                action_kind: opt.action_kind,
                target_player: opt.target_player,
                card_id: opt.card_id.as_ref().map(|c| scrub_spoiler_text(c)),
                description: scrub_spoiler_text(&opt.description),
            })
            .collect();

        let mut action_ids_set = BTreeSet::new();
        let mut card_ids_set = BTreeSet::new();
        for opt in &legal_actions {
            if !opt.action_id.trim().is_empty() {
                action_ids_set.insert(opt.action_id.clone());
            }
            if let Some(cid) = &opt.card_id
                && !cid.trim().is_empty()
            {
                card_ids_set.insert(cid.clone());
            }
        }
        let legal_action_ids: Vec<String> = action_ids_set.into_iter().collect();
        let legal_card_ids: Vec<String> = card_ids_set.into_iter().collect();

        let closed_visibility_redacted = req.visibility == DecklistVisibilityMode::Closed;
        let opponents: Vec<OpponentPublicPromptView> = req
            .opponents
            .iter()
            .filter(|opp| opp.public_view.seat != req.bot_seat)
            .map(|opp| {
                let pv = &opp.public_view;
                // Fail-closed: NEVER copy hidden hand, hidden library order, or secret notes.
                // Under Closed visibility, NEVER include open or closed decklist entries.
                let open_decklist_remaining = if req.visibility == DecklistVisibilityMode::Open {
                    pv.open_decklist_remaining.as_ref().map(|cards| {
                        cards
                            .iter()
                            .map(|c| OpenDecklistCard {
                                card_name: scrub_spoiler_text(&c.card_name),
                                total_copies: c.total_copies,
                                category: c.category,
                            })
                            .collect()
                    })
                } else {
                    None
                };

                OpponentPublicPromptView {
                    seat: pv.seat,
                    life: pv.life,
                    open_mana: pv.open_mana,
                    visible_permanents: pv
                        .visible_permanents
                        .iter()
                        .map(|s| scrub_spoiler_text(s))
                        .collect(),
                    graveyard_cards: pv
                        .graveyard_cards
                        .iter()
                        .map(|s| scrub_spoiler_text(s))
                        .collect(),
                    commander_damage_dealt_max: pv.commander_damage_dealt_max,
                    combo_pieces_in_play: pv.combo_pieces_in_play,
                    is_monarch: pv.is_monarch,
                    has_initiative: pv.has_initiative,
                    hand_count_public: pv.hand_count_public,
                    open_decklist_remaining,
                }
            })
            .collect();

        let system_prompt = scrub_spoiler_text(&format!(
            "Persona: {} ({}). Tone: {}. {} \
             Weights: aggression={:.2} tempo={:.2} combo_patience={:.2} politics={:.2} bluffing={:.2}. \
             Respond strictly with JSON matching LocalLlmBotDecision contract_version={} \
             using only whitelisted action_id and card_id values. Pure ASCII only. Zero spoilers.",
            personality.display_name,
            personality.faction,
            personality.voice_tone,
            personality.system_style_summary,
            personality.weights.aggression,
            personality.weights.tempo,
            personality.weights.combo_patience,
            personality.weights.politics_betrayal,
            personality.weights.bluffing,
            LLM_CONTRACT_VERSION
        ));

        let payload = RedactedUserPayload {
            contract_version: LLM_CONTRACT_VERSION,
            match_id: &match_id,
            turn_number: req.turn_number,
            bot_seat: req.bot_seat,
            visibility: req.visibility,
            own_hand_cards: &own_hand_cards,
            own_library_remaining: req.own_library_remaining,
            opponents: &opponents,
            legal_actions: &legal_actions,
        };
        let raw_json = serde_json::to_string(&payload).unwrap_or_else(|_| "{}".to_owned());
        let user_prompt_json = scrub_spoiler_text(&raw_json);

        Self {
            contract_version: LLM_CONTRACT_VERSION,
            visibility: req.visibility,
            spoiler_firewall_enabled: true,
            bot_seat: req.bot_seat,
            character_id: personality.character_id,
            match_id,
            turn_number: req.turn_number,
            system_prompt,
            user_prompt_json,
            legal_actions,
            legal_action_ids,
            legal_card_ids,
            opponents,
            closed_visibility_redacted,
        }
    }
}

/// Structured JSON decision expected back from an offline local-LLM runtime.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalLlmBotDecision {
    /// Contract schema version (must equal [`LLM_CONTRACT_VERSION`]).
    pub contract_version: u32,
    /// Selected action ID from [`LocalLlmBotPrompt::legal_action_ids`].
    pub action_id: String,
    /// Action category matching the whitelisted action.
    pub action_kind: BotActionChoice,
    /// Optional target opponent seat matching the whitelisted action.
    pub target_player: Option<PlayerId>,
    /// Optional card ID matching the whitelisted action.
    pub card_id: Option<String>,
    /// Character-voiced pure-ASCII banter line.
    pub banter_line: String,
    /// Short pure-ASCII rationale.
    pub reasoning_short: String,
}

/// Reason why a local-LLM JSON response was rejected in favor of deterministic fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionFallbackReason {
    /// Raw JSON failed schema deserialization.
    InvalidJson,
    /// Contract version did not match [`LLM_CONTRACT_VERSION`].
    ContractVersionMismatch,
    /// Selected `action_id` was not in the legal-action whitelist.
    IllegalActionId,
    /// Selected `action_kind` disagreed with the whitelisted action option.
    ActionKindMismatch,
    /// Selected `target_player` disagreed with the whitelisted option or targeted self.
    IllegalTargetPlayer,
    /// Selected `card_id` was hallucinated or disagreed with the whitelisted option.
    IllegalCardId,
    /// Output text contained a restricted spoiler token.
    SpoilerLeakDetected,
    /// Banter line was empty or contained non-printable/non-ASCII bytes.
    NonAsciiOrEmptyBanter,
}

/// Validated bot turn resolution combining either an accepted local-LLM decision or the
/// deterministic engine fallback.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedLlmBotDecision {
    /// Final engine decision to execute.
    pub decision: BotTurnDecision,
    /// Accepted whitelisted action ID (or `None` when falling back).
    pub selected_action_id: Option<String>,
    /// Accepted whitelisted card ID (or `None` when absent or falling back).
    pub selected_card_id: Option<String>,
    /// Guaranteed pure-ASCII, spoiler-safe banter line.
    pub banter_line: String,
    /// `true` when the local-LLM JSON passed every validation gate.
    pub used_llm_decision: bool,
    /// Rejection reason when `used_llm_decision == false`.
    pub fallback_reason: Option<DecisionFallbackReason>,
}

/// Parses and strictly validates `raw_json` against `prompt`'s legal-action whitelist,
/// falling back deterministically to `fallback` on any error, hallucination, spoiler leak,
/// or non-ASCII banter.
#[must_use]
pub fn parse_or_fallback_bot_decision(
    raw_json: &str,
    prompt: &LocalLlmBotPrompt,
    fallback: &BotTurnDecision,
    character: HsrBotCharacter,
    seed: u64,
) -> ResolvedLlmBotDecision {
    let personality = hsr_character_personality(character);
    let reject = |reason: DecisionFallbackReason| ResolvedLlmBotDecision {
        decision: BotTurnDecision {
            rationale: scrub_spoiler_text(&format!(
                "{} [llm_fallback={reason:?}]",
                fallback.rationale
            )),
            ..fallback.clone()
        },
        selected_action_id: None,
        selected_card_id: None,
        banter_line: personality.banter_for(MatchBanterEvent::IllegalActionFallback, seed),
        used_llm_decision: false,
        fallback_reason: Some(reason),
    };

    let Ok(parsed) = serde_json::from_str::<LocalLlmBotDecision>(raw_json) else {
        return reject(DecisionFallbackReason::InvalidJson);
    };

    if parsed.contract_version != LLM_CONTRACT_VERSION {
        return reject(DecisionFallbackReason::ContractVersionMismatch);
    }

    if contains_restricted_spoiler(&parsed.action_id)
        || contains_restricted_spoiler(&parsed.banter_line)
        || contains_restricted_spoiler(&parsed.reasoning_short)
        || parsed
            .card_id
            .as_deref()
            .is_some_and(contains_restricted_spoiler)
    {
        return reject(DecisionFallbackReason::SpoilerLeakDetected);
    }

    if parsed.banter_line.trim().is_empty() || !is_printable_ascii(&parsed.banter_line) {
        return reject(DecisionFallbackReason::NonAsciiOrEmptyBanter);
    }

    if !prompt.legal_action_ids.contains(&parsed.action_id) {
        return reject(DecisionFallbackReason::IllegalActionId);
    }

    let Some(option) = prompt
        .legal_actions
        .iter()
        .find(|opt| opt.action_id == parsed.action_id)
    else {
        return reject(DecisionFallbackReason::IllegalActionId);
    };

    if parsed.action_kind != option.action_kind {
        return reject(DecisionFallbackReason::ActionKindMismatch);
    }

    if parsed.target_player != option.target_player || parsed.target_player == Some(prompt.bot_seat)
    {
        return reject(DecisionFallbackReason::IllegalTargetPlayer);
    }

    match (&parsed.card_id, &option.card_id) {
        (Some(got), Some(expected)) if got == expected && prompt.legal_card_ids.contains(got) => {}
        (None, None) => {}
        _ => return reject(DecisionFallbackReason::IllegalCardId),
    }

    let safe_reason = scrub_spoiler_text(parsed.reasoning_short.trim());
    let rationale = if safe_reason.is_empty() {
        format!("llm_action: {}", parsed.action_id)
    } else {
        format!("llm_action: {} ({safe_reason})", parsed.action_id)
    };

    ResolvedLlmBotDecision {
        decision: BotTurnDecision {
            player: prompt.bot_seat,
            archetype: fallback.archetype,
            choice: parsed.action_kind,
            target_player: parsed.target_player,
            threat_score: fallback.threat_score,
            rationale,
        },
        selected_action_id: Some(parsed.action_id),
        selected_card_id: parsed.card_id,
        banter_line: parsed.banter_line,
        used_llm_decision: true,
        fallback_reason: None,
    }
}

fn banter_templates(
    character: HsrBotCharacter,
    event: MatchBanterEvent,
) -> &'static [&'static str] {
    match (character, event) {
        (HsrBotCharacter::Kafka, MatchBanterEvent::OpeningHandKeep) => &[
            "Every thread is right where it belongs.",
            "Good. The prelude is ready.",
        ],
        (HsrBotCharacter::Kafka, MatchBanterEvent::OpeningHandMulligan) => &[
            "Let us turn to a better chapter.",
            "A slight revision before curtain up.",
        ],
        (HsrBotCharacter::Kafka, MatchBanterEvent::CastCommander) => {
            &["Listen closely. My cue.", "Time to step onto the stage."]
        }
        (HsrBotCharacter::Kafka, MatchBanterEvent::ComboThreatDetected) => &[
            "How eager. Shall I pull that thread?",
            "I see the ending you planned.",
        ],
        (HsrBotCharacter::Kafka, MatchBanterEvent::CounteredSpell) => &[
            "Not yet. Wait for your mark.",
            "Pause. Breathe. Try again later.",
        ],
        (HsrBotCharacter::Kafka, MatchBanterEvent::BetrayalOrGoad) => &[
            "Do not blame me; blame the script.",
            "Dance that way instead, darling.",
        ],
        (HsrBotCharacter::Kafka, MatchBanterEvent::BigSwingAttack) => {
            &["Curtain call approaches.", "A clean crescendo."]
        }
        (HsrBotCharacter::Kafka, MatchBanterEvent::CloseVictory) => {
            &["Just as written.", "A lovely finale."]
        }
        (HsrBotCharacter::Kafka, MatchBanterEvent::Defeat) => &[
            "An unexpected cadence. Well played.",
            "Even I enjoy a surprise ending.",
        ],
        (HsrBotCharacter::Kafka, MatchBanterEvent::IllegalActionFallback) => {
            &["Let us stick to the legal script.", "Back on tempo."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::OpeningHandKeep) => {
            &["Playable frame. Glhf.", "Decent RNG, I take it."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::OpeningHandMulligan) => {
            &["Bricked draw. Rerolling.", "Bad seed, resetting hand."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::CastCommander) => {
            &["Deploying main unit.", "Patch note: I am on board now."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::ComboThreatDetected) => &[
            "Infinite loop detected. Flagging.",
            "Nice line. Hope it resolves.",
        ],
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::CounteredSpell) => {
            &["Packet dropped.", "Access denied."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::BetrayalOrGoad) => {
            &["Aggro redirected.", "Read the tooltip next time."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::BigSwingAttack) => {
            &["Full combo alpha strike.", "DPS check starting now."]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::CloseVictory) => {
            &["GG, frame-perfect finish.", "Cleared. Next lobby?"]
        }
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::Defeat) => &[
            "Okay, respect the outplay.",
            "Adding that line to my notes.",
        ],
        (HsrBotCharacter::SilverWolf, MatchBanterEvent::IllegalActionFallback) => &[
            "Invalid command ignored. Auto-play engaged.",
            "Rules check caught that.",
        ],
        (HsrBotCharacter::Jingliu, MatchBanterEvent::OpeningHandKeep) => {
            &["Steel is keen. Begin.", "Enough to cut."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::OpeningHandMulligan) => {
            &["Unworthy edge. Redraw.", "I will not waste a swing."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::CastCommander) => {
            &["Witness the moon.", "Frost descends."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::ComboThreatDetected) => {
            &["Strike before the sheath opens.", "That thread ends now."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::CounteredSpell) => &["Severed.", "Too slow."],
        (HsrBotCharacter::Jingliu, MatchBanterEvent::BetrayalOrGoad) => {
            &["Turn your blade where it matters.", "Foolish footing."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::BigSwingAttack) => {
            &["All will be severed.", "A single clean cut."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::CloseVictory) => {
            &["Stillness returns.", "The edge held true."]
        }
        (HsrBotCharacter::Jingliu, MatchBanterEvent::Defeat) => &[
            "Sharp enough to reach me. Good.",
            "A duel worth remembering.",
        ],
        (HsrBotCharacter::Jingliu, MatchBanterEvent::IllegalActionFallback) => {
            &["Steady the stance.", "Back to disciplined form."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::OpeningHandKeep) => {
            &["Adequate sample size.", "Fine, let us run the test."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::OpeningHandMulligan) => {
            &["Noise in the data. Next trial.", "Too boring. Redrawing."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::CastCommander) => {
            &["Behold my brilliance. Again.", "Time to raise the curve."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::ComboThreatDetected) => {
            &["Cute theory. Let me test it.", "Oh, an actual variable."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::CounteredSpell) => {
            &["Hypothesis rejected.", "Try a stronger proof."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::BetrayalOrGoad) => &[
            "Redirecting test subjects.",
            "You looked better as control data.",
        ],
        (HsrBotCharacter::Herta, MatchBanterEvent::BigSwingAttack) => {
            &["Time to twirl.", "Conclusion incoming."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::CloseVictory) => {
            &["Obviously.", "Record the metrics and pay up."]
        }
        (HsrBotCharacter::Herta, MatchBanterEvent::Defeat) => &[
            "Interesting anomaly. Rematch.",
            "Fine, I learned something.",
        ],
        (HsrBotCharacter::Herta, MatchBanterEvent::IllegalActionFallback) => {
            &["Sloppy input. Recomputing.", "Standard protocol restored."]
        }
        (HsrBotCharacter::Aventurine, MatchBanterEvent::OpeningHandKeep) => {
            &["Chips are on the table.", "Now that looks like a payout."]
        }
        (HsrBotCharacter::Aventurine, MatchBanterEvent::OpeningHandMulligan) => &[
            "House rules say take a fresh deal.",
            "Shuffling for better odds.",
        ],
        (HsrBotCharacter::Aventurine, MatchBanterEvent::CastCommander) => {
            &["All or nothing, friends.", "Care to double the stakes?"]
        }
        (HsrBotCharacter::Aventurine, MatchBanterEvent::ComboThreatDetected) => &[
            "High roller at the table. Noted.",
            "Bold bet. Can you cover it?",
        ],
        (HsrBotCharacter::Aventurine, MatchBanterEvent::CounteredSpell) => {
            &["Bad beat.", "The house always collects."]
        }
        (HsrBotCharacter::Aventurine, MatchBanterEvent::BetrayalOrGoad) => &[
            "Nothing personal, just ROI.",
            "Read the fine print next time.",
        ],
        (HsrBotCharacter::Aventurine, MatchBanterEvent::BigSwingAttack) => {
            &["Pushing all in.", "Bust or take it all."]
        }
        (HsrBotCharacter::Aventurine, MatchBanterEvent::CloseVictory) => {
            &["Jackpot. Pleasure doing business.", "What a rush."]
        }
        (HsrBotCharacter::Aventurine, MatchBanterEvent::Defeat) => &[
            "Ha, you called the bluff. Respect.",
            "Keep the pot for now.",
        ],
        (HsrBotCharacter::Aventurine, MatchBanterEvent::IllegalActionFallback) => &[
            "Playing it by the house book.",
            "No side bets on that play.",
        ],
        (HsrBotCharacter::Firefly, MatchBanterEvent::OpeningHandKeep) => {
            &["This hand can hold the line.", "Ready when you are."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::OpeningHandMulligan) => {
            &["I need a steadier start.", "Trying once more."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::CastCommander) => {
            &["Ignition complete.", "I will fight to win."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::ComboThreatDetected) => &[
            "We have to stop that before it fires.",
            "I am keeping watch.",
        ],
        (HsrBotCharacter::Firefly, MatchBanterEvent::CounteredSpell) => {
            &["Not on my watch.", "Shields held."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::BetrayalOrGoad) => {
            &["Sorry, I have to protect my side.", "Aim somewhere else."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::BigSwingAttack) => {
            &["Full burn ahead.", "Everything into this strike."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::CloseVictory) => &[
            "We made it through.",
            "That was close. Thank you for the game.",
        ],
        (HsrBotCharacter::Firefly, MatchBanterEvent::Defeat) => {
            &["You fought really well.", "I will come back stronger."]
        }
        (HsrBotCharacter::Firefly, MatchBanterEvent::IllegalActionFallback) => {
            &["Staying inside the rules.", "Taking the safe line."]
        }
        (HsrBotCharacter::FuXuan, MatchBanterEvent::OpeningHandKeep) => {
            &["The matrix approves this hand.", "Favorable omen."]
        }
        (HsrBotCharacter::FuXuan, MatchBanterEvent::OpeningHandMulligan) => &[
            "Variance unacceptable. Recasting.",
            "I foresee a bricked draw.",
        ],
        (HsrBotCharacter::FuXuan, MatchBanterEvent::CastCommander) => {
            &["All lines converge here.", "By decree of the matrix."]
        }
        (HsrBotCharacter::FuXuan, MatchBanterEvent::ComboThreatDetected) => {
            &["Your sequence was foreseen.", "Probability spike detected."]
        }
        (HsrBotCharacter::FuXuan, MatchBanterEvent::CounteredSpell) => {
            &["As calculated.", "Averted as predicted."]
        }
        (HsrBotCharacter::FuXuan, MatchBanterEvent::BetrayalOrGoad) => &[
            "The optimal outcome required a nudge.",
            "Redirecting misfortune.",
        ],
        (HsrBotCharacter::FuXuan, MatchBanterEvent::BigSwingAttack) => &[
            "The decisive turn has arrived.",
            "Strike on the predicted seam.",
        ],
        (HsrBotCharacter::FuXuan, MatchBanterEvent::CloseVictory) => &[
            "Within acceptable margin of error.",
            "Foresight vindicated.",
        ],
        (HsrBotCharacter::FuXuan, MatchBanterEvent::Defeat) => {
            &["An edge case beyond the matrix.", "I must recalibrate."]
        }
        (HsrBotCharacter::FuXuan, MatchBanterEvent::IllegalActionFallback) => {
            &["Discarding invalid branch.", "Reverting to verified line."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::OpeningHandKeep) => {
            &["Looks like a hand. Keeping.", "Could be worse. Probably."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::OpeningHandMulligan) => {
            &["No lands, no plans. Mulligan.", "Tossing these in the bin."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::CastCommander) => {
            &["Time to see if this works.", "Rules say I can do this."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::ComboThreatDetected) => &[
            "That board looks suspiciously shiny.",
            "Oh. I should stop that.",
        ],
        (HsrBotCharacter::Stelle, MatchBanterEvent::CounteredSpell) => {
            &["No thanks.", "I checked the stack. Nope."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::BetrayalOrGoad) => &[
            "Nothing personal. Just pointing at them.",
            "Have fun over there.",
        ],
        (HsrBotCharacter::Stelle, MatchBanterEvent::BigSwingAttack) => {
            &["Turning everything sideways.", "Math says swing."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::CloseVictory) => {
            &["Somehow that worked.", "Neat. Good game."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::Defeat) => {
            &["Fair enough. Nice combo.", "Okay, I earned that loss."]
        }
        (HsrBotCharacter::Stelle, MatchBanterEvent::IllegalActionFallback) => &[
            "Judge says no. Doing the legal thing.",
            "Fallback activated.",
        ],
    }
}
