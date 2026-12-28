#![forbid(unsafe_code)]
//! Rich span tokenizer for MTG/HSR oracle text, loyalty badges, Saga chapters,
//! modal bullets, bold keywords/ability words, reminder text, and flavor text.

use ef_crossplatform_perf_hud::ColorblindPalette;
use serde::{Deserialize, Serialize};

use crate::symbols::InlineSymbol;

/// Sentinel value representing `[-X]` inside [`RichTextSpan::LoyaltyBadge`].
pub const LOYALTY_MINUS_X: i16 = i16::MIN;

/// Sentinel value representing `[+X]` inside [`RichTextSpan::LoyaltyBadge`].
pub const LOYALTY_PLUS_X: i16 = i16::MAX;

/// A single styled token emitted by the oracle-text tokenizer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RichTextSpan {
    /// Unstyled body text.
    Plain(String),
    /// Recognized MTG or HSR keyword or ability word linked to a mechanic identifier.
    BoldKeyword {
        /// Display keyword text preserved from the oracle input (e.g. `"Flying"`, `"Landfall"`).
        keyword: String,
        /// Canonical snake-case mechanic identifier for hover tooltip hand-off.
        mechanic_id: String,
    },
    /// Parenthesized reminder text (e.g. `"(This creature can't be blocked...)"`).
    ItalicReminder(String),
    /// Italicized flavor text rendered below an optional horizontal divider.
    ItalicFlavor(String),
    /// Parsed inline mana/action symbol with WCAG AAA colorblind pip metadata.
    InlineSymbol(Box<InlineSymbol>),
    /// Planeswalker loyalty activation badge (`[+1]`, `[0]`, `[-3]`, `[-X]`).
    LoyaltyBadge(i16),
    /// Saga chapter header badge (e.g. `I -` -> `[1]`, `I, II -` -> `[1, 2]`).
    SagaChapterBadge(Vec<u8>),
    /// Modal spell bullet (`* `).
    ModalBullet,
    /// Single newline within a paragraph.
    LineBreak,
    /// Paragraph separator between distinct oracle abilities.
    ParagraphBreak,
}

/// Mapping from a recognized MTG/HSR keyword or ability word to its canonical mechanic ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeywordDefinition {
    /// Display phrase matched case-insensitively on word boundaries.
    pub phrase: &'static str,
    /// Canonical mechanic identifier consumed by hover tooltip engines.
    pub mechanic_id: &'static str,
    /// When `true`, only tagged when used as an ability word prefix before a dash (`-`/`-`/`-`).
    pub ability_word_only: bool,
}

/// Canonical list of recognized MTG and HSR keywords and ability words,
/// ordered so longer multi-word phrases match before shorter prefixes.
pub const KNOWN_KEYWORDS: &[KeywordDefinition] = &[
    // HSR / Elysian Fields mechanics (longest first)
    KeywordDefinition {
        phrase: "Boss Phase Transition",
        mechanic_id: "boss_phase_transition",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Trash-Panda Betrayal",
        mechanic_id: "trash_panda_betrayal",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Preservation Shield",
        mechanic_id: "preservation_shield",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Divergent Equation",
        mechanic_id: "divergent_equation",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Destruction Surge",
        mechanic_id: "destruction_surge",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Erudition Matrix",
        mechanic_id: "erudition_matrix",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Cosmic Fragments",
        mechanic_id: "cosmic_fragments",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Rule-0 Override",
        mechanic_id: "rule_0_override",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Abundance Grace",
        mechanic_id: "abundance_grace",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Path Resonance",
        mechanic_id: "path_resonance",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Weighted Curio",
        mechanic_id: "weighted_curio",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Loyalist Rally",
        mechanic_id: "loyalist_rally",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Hunt Precision",
        mechanic_id: "hunt_precision",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Stellaron Burst",
        mechanic_id: "stellaron_burst",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Nihility Decay",
        mechanic_id: "nihility_decay",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Harmony Chord",
        mechanic_id: "harmony_chord",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Elation Encore",
        mechanic_id: "elation_encore",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Bounty Pool",
        mechanic_id: "bounty_pool",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Trailblaze",
        mechanic_id: "trailblaze",
        ability_word_only: false,
    },
    // Multi-word MTG keywords & ability words
    KeywordDefinition {
        phrase: "Choose a Background",
        mechanic_id: "choose_a_background",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Will of the council",
        mechanic_id: "will_of_the_council",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Fathomless descent",
        mechanic_id: "fathomless_descent",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Council's dilemma",
        mechanic_id: "councils_dilemma",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Manifest Dread",
        mechanic_id: "manifest",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Battle - Siege",
        mechanic_id: "battle_siege",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Tempting offer",
        mechanic_id: "tempting_offer",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Spell mastery",
        mechanic_id: "spell_mastery",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Read Ahead",
        mechanic_id: "read_ahead",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Background",
        mechanic_id: "choose_a_background",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Initiative",
        mechanic_id: "initiative",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Companion",
        mechanic_id: "companion",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Undercity",
        mechanic_id: "initiative",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Monarch",
        mechanic_id: "monarch",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Partner",
        mechanic_id: "partner",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Cloak",
        mechanic_id: "cloak",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Siege",
        mechanic_id: "battle_siege",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Double strike",
        mechanic_id: "double_strike",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Indestructible",
        mechanic_id: "indestructible",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Split second",
        mechanic_id: "split_second",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Pack tactics",
        mechanic_id: "pack_tactics",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "First strike",
        mechanic_id: "first_strike",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Constellation",
        mechanic_id: "constellation",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Join forces",
        mechanic_id: "join_forces",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Multikicker",
        mechanic_id: "multikicker",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Horsemanship",
        mechanic_id: "horsemanship",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Proliferate",
        mechanic_id: "proliferate",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Investigate",
        mechanic_id: "investigate",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Undergrowth",
        mechanic_id: "undergrowth",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Annihilator",
        mechanic_id: "annihilator",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Protection",
        mechanic_id: "protection",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Metalcraft",
        mechanic_id: "metalcraft",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Formidable",
        mechanic_id: "formidable",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Deathtouch",
        mechanic_id: "deathtouch",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Intimidate",
        mechanic_id: "intimidate",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Bloodthirst",
        mechanic_id: "bloodthirst",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Changeling",
        mechanic_id: "changeling",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Lieutenant",
        mechanic_id: "lieutenant",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Nightbound",
        mechanic_id: "nightbound",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Vigilance",
        mechanic_id: "vigilance",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Flashback",
        mechanic_id: "flashback",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Ferocious",
        mechanic_id: "ferocious",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Corrupted",
        mechanic_id: "corrupted",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Magecraft",
        mechanic_id: "magecraft",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Poisonous",
        mechanic_id: "poisonous",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Transmute",
        mechanic_id: "transmute",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Impending",
        mechanic_id: "impending",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Threshold",
        mechanic_id: "threshold",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Adventure",
        mechanic_id: "adventure",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Lifelink",
        mechanic_id: "lifelink",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Defender",
        mechanic_id: "defender",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Hexproof",
        mechanic_id: "hexproof",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Overload",
        mechanic_id: "overload",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Affinity",
        mechanic_id: "affinity",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Landfall",
        mechanic_id: "landfall",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Delirium",
        mechanic_id: "delirium",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Hellbent",
        mechanic_id: "hellbent",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Converge",
        mechanic_id: "converge",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Addendum",
        mechanic_id: "addendum",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Alliance",
        mechanic_id: "alliance",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Ninjutsu",
        mechanic_id: "ninjutsu",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Disguise",
        mechanic_id: "disguise",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Foretell",
        mechanic_id: "foretell",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Scavenge",
        mechanic_id: "scavenge",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Flanking",
        mechanic_id: "flanking",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Sunburst",
        mechanic_id: "sunburst",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Daybound",
        mechanic_id: "daybound",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Training",
        mechanic_id: "training",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Populate",
        mechanic_id: "populate",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Manifest",
        mechanic_id: "manifest",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Prowess",
        mechanic_id: "prowess",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Cascade",
        mechanic_id: "cascade",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Madness",
        mechanic_id: "madness",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Convoke",
        mechanic_id: "convoke",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Cycling",
        mechanic_id: "cycling",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Unearth",
        mechanic_id: "unearth",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Enchant",
        mechanic_id: "enchant",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Phasing",
        mechanic_id: "phasing",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Decayed",
        mechanic_id: "decayed",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Channel",
        mechanic_id: "channel",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Imprint",
        mechanic_id: "imprint",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Kinship",
        mechanic_id: "kinship",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Descend",
        mechanic_id: "descend",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Trample",
        mechanic_id: "trample",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Surveil",
        mechanic_id: "surveil",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Explore",
        mechanic_id: "explore",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Connive",
        mechanic_id: "connive",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Persist",
        mechanic_id: "persist",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Undying",
        mechanic_id: "undying",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Modular",
        mechanic_id: "modular",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Rebound",
        mechanic_id: "rebound",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Retrace",
        mechanic_id: "retrace",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Suspend",
        mechanic_id: "suspend",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Disturb",
        mechanic_id: "disturb",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Bargain",
        mechanic_id: "bargain",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Flying",
        mechanic_id: "flying",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Menace",
        mechanic_id: "menace",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Shroud",
        mechanic_id: "shroud",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Kicker",
        mechanic_id: "kicker",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Dredge",
        mechanic_id: "dredge",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Infect",
        mechanic_id: "infect",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Escape",
        mechanic_id: "escape",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Mutate",
        mechanic_id: "mutate",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Wither",
        mechanic_id: "wither",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Extort",
        mechanic_id: "extort",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Shadow",
        mechanic_id: "shadow",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Domain",
        mechanic_id: "domain",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Morbid",
        mechanic_id: "morbid",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Revolt",
        mechanic_id: "revolt",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Enrage",
        mechanic_id: "enrage",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Ascend",
        mechanic_id: "ascend",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Cohort",
        mechanic_id: "cohort",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Myriad",
        mechanic_id: "myriad",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Encore",
        mechanic_id: "encore",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Cleave",
        mechanic_id: "cleave",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Backup",
        mechanic_id: "backup",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Saddle",
        mechanic_id: "saddle",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Reach",
        mechanic_id: "reach",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Haste",
        mechanic_id: "haste",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Flash",
        mechanic_id: "flash",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Skulk",
        mechanic_id: "skulk",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Equip",
        mechanic_id: "equip",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Toxic",
        mechanic_id: "toxic",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Storm",
        mechanic_id: "storm",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Delve",
        mechanic_id: "delve",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Morph",
        mechanic_id: "morph",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Evoke",
        mechanic_id: "evoke",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Blitz",
        mechanic_id: "blitz",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Surge",
        mechanic_id: "surge",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Coven",
        mechanic_id: "coven",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Rally",
        mechanic_id: "rally",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Melee",
        mechanic_id: "melee",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Boast",
        mechanic_id: "boast",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Spree",
        mechanic_id: "spree",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Amass",
        mechanic_id: "amass",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Adapt",
        mechanic_id: "adapt",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Fight",
        mechanic_id: "fight",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Ward",
        mechanic_id: "ward",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Fear",
        mechanic_id: "fear",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Crew",
        mechanic_id: "crew",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Scry",
        mechanic_id: "scry",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Mill",
        mechanic_id: "mill",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Goad",
        mechanic_id: "goad",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Dash",
        mechanic_id: "dash",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Riot",
        mechanic_id: "riot",
        ability_word_only: false,
    },
    KeywordDefinition {
        phrase: "Raid",
        mechanic_id: "raid",
        ability_word_only: true,
    },
    KeywordDefinition {
        phrase: "Plot",
        mechanic_id: "plot",
        ability_word_only: false,
    },
];

/// Looks up a keyword or ability word (case-insensitive) and returns its canonical mechanic ID.
#[must_use]
pub fn lookup_mechanic_id(phrase: &str) -> Option<&'static str> {
    let normalized = phrase.trim();
    KNOWN_KEYWORDS
        .iter()
        .find(|def| def.phrase.eq_ignore_ascii_case(normalized))
        .map(|def| def.mechanic_id)
}

/// Formats a [`RichTextSpan::LoyaltyBadge`] integer value as `"[+1]"`, `"[0]"`, `"[-3]"`, or `"[-X]"`.
#[must_use]
pub fn format_loyalty_badge(value: i16) -> String {
    match value {
        LOYALTY_MINUS_X => "[-X]".to_string(),
        LOYALTY_PLUS_X => "[+X]".to_string(),
        0 => "[0]".to_string(),
        v if v > 0 => format!("[+{v}]"),
        v => format!("[{v}]"),
    }
}

/// Formats a Saga chapter list (e.g. `[1, 2]`) as `"I, II -"`.
#[must_use]
pub fn format_saga_chapters(chapters: &[u8]) -> String {
    let numerals: Vec<&'static str> = chapters.iter().copied().map(chapter_to_roman).collect();
    format!("{} \u{2014}", numerals.join(", "))
}

/// Tokenizes oracle text into styled [`RichTextSpan`] entries using the specified colorblind palette.
#[must_use]
pub fn tokenize_oracle_text(oracle_text: &str, palette: ColorblindPalette) -> Vec<RichTextSpan> {
    let mut spans = Vec::new();
    let normalized = oracle_text.replace("\r\n", "\n");
    if normalized.is_empty() {
        return spans;
    }

    let paragraphs: Vec<&str> = normalized.split("\n\n").collect();
    for (p_idx, paragraph) in paragraphs.iter().enumerate() {
        if p_idx > 0 {
            spans.push(RichTextSpan::ParagraphBreak);
        }
        let lines: Vec<&str> = paragraph.split('\n').collect();
        for (l_idx, line) in lines.iter().enumerate() {
            if l_idx > 0 {
                spans.push(RichTextSpan::LineBreak);
            }
            tokenize_line(line, palette, &mut spans);
        }
    }
    spans
}

/// Tokenizes oracle text and optional flavor text, appending the flavor text as [`RichTextSpan::ItalicFlavor`].
#[must_use]
pub fn tokenize_oracle_and_flavor(
    oracle_text: &str,
    flavor_text: Option<&str>,
    palette: ColorblindPalette,
) -> Vec<RichTextSpan> {
    let mut spans = tokenize_oracle_text(oracle_text, palette);
    if let Some(flavor) = flavor_text {
        let trimmed = flavor.trim();
        if !trimmed.is_empty() {
            if !spans.is_empty() {
                spans.push(RichTextSpan::ParagraphBreak);
            }
            spans.push(RichTextSpan::ItalicFlavor(trimmed.to_string()));
        }
    }
    spans
}

/// Extracts deduplicated, ordered mechanic IDs from tokenized spans for hover tooltip hand-off.
#[must_use]
pub fn extract_hover_mechanics_from_spans(spans: &[RichTextSpan]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for span in spans {
        if let RichTextSpan::BoldKeyword { mechanic_id, .. } = span
            && !out.iter().any(|id| id == mechanic_id)
        {
            out.push(mechanic_id.clone());
        }
    }
    out
}

/// Extracts deduplicated, ordered mechanic IDs from a card's oracle text and explicit keyword list.
#[must_use]
pub fn extract_hover_mechanics(oracle_text: &str, keywords: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for kw in keywords {
        let trimmed = kw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let id = lookup_mechanic_id(trimmed)
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| slugify_mechanic(trimmed));
        if !out.iter().any(|existing| existing == &id) {
            out.push(id);
        }
    }

    let spans = tokenize_oracle_text(oracle_text, ColorblindPalette::Normal);
    for id in extract_hover_mechanics_from_spans(&spans) {
        if !out.iter().any(|existing| existing == &id) {
            out.push(id);
        }
    }
    out
}

fn tokenize_line(line: &str, palette: ColorblindPalette, out: &mut Vec<RichTextSpan>) {
    let mut rest = line;

    // Optional leading whitespace skipped only for prefix badge matching.
    let leading_ws_len = rest.len() - rest.trim_start().len();
    let trimmed_start = &rest[leading_ws_len..];

    if let Some((badge, after)) = try_parse_loyalty_prefix(trimmed_start) {
        out.push(RichTextSpan::LoyaltyBadge(badge));
        if !after.is_empty() {
            push_plain(out, " ");
        }
        rest = after;
    } else if let Some((chapters, after)) = try_parse_saga_prefix(trimmed_start) {
        out.push(RichTextSpan::SagaChapterBadge(chapters));
        if !after.is_empty() {
            push_plain(out, " ");
        }
        rest = after;
    } else if let Some(after) = try_parse_modal_bullet(trimmed_start) {
        out.push(RichTextSpan::ModalBullet);
        rest = after;
    }

    tokenize_inline(rest, palette, out);
}

fn tokenize_inline(input: &str, palette: ColorblindPalette, out: &mut Vec<RichTextSpan>) {
    let mut idx = 0;
    let mut plain_start = 0;

    while idx < input.len() {
        let slice = &input[idx..];

        // Inline mana/action symbol `{...}`
        if slice.starts_with('{')
            && let Some(rel_close) = slice.find('}')
        {
            if idx > plain_start {
                push_plain(out, &input[plain_start..idx]);
            }
            let raw_braced = &slice[..=rel_close];
            out.push(RichTextSpan::InlineSymbol(Box::new(InlineSymbol::parse(
                raw_braced, palette,
            ))));
            idx += rel_close + 1;
            plain_start = idx;
            continue;
        }

        // Parenthesized reminder text `(...)` supporting nested parentheses.
        if slice.starts_with('(')
            && let Some(rel_close) = find_matching_paren(slice)
        {
            if idx > plain_start {
                push_plain(out, &input[plain_start..idx]);
            }
            let reminder = &slice[..=rel_close];
            out.push(RichTextSpan::ItalicReminder(reminder.to_string()));
            idx += rel_close + 1;
            plain_start = idx;
            continue;
        }

        // Modal bullet appearing mid-line (rare, e.g. collapsed mode text).
        if let Some(after_bullet) = slice.strip_prefix("\u{2022} ") {
            if idx > plain_start {
                push_plain(out, &input[plain_start..idx]);
            }
            out.push(RichTextSpan::ModalBullet);
            idx = input.len() - after_bullet.len();
            plain_start = idx;
            continue;
        }

        // Keyword or ability-word match on word boundary.
        let at_word_start = idx == 0 || !is_word_char(input[..idx].chars().next_back());
        if at_word_start && let Some((matched_len, def)) = match_known_keyword(slice) {
            if idx > plain_start {
                push_plain(out, &input[plain_start..idx]);
            }
            out.push(RichTextSpan::BoldKeyword {
                keyword: slice[..matched_len].to_string(),
                mechanic_id: def.mechanic_id.to_string(),
            });
            idx += matched_len;
            plain_start = idx;
            continue;
        }

        if let Some(ch) = slice.chars().next() {
            idx += ch.len_utf8();
        } else {
            break;
        }
    }

    if plain_start < input.len() {
        push_plain(out, &input[plain_start..]);
    }
}

fn push_plain(out: &mut Vec<RichTextSpan>, text: &str) {
    if text.is_empty() {
        return;
    }
    if let Some(RichTextSpan::Plain(existing)) = out.last_mut() {
        existing.push_str(text);
    } else {
        out.push(RichTextSpan::Plain(text.to_string()));
    }
}

fn find_matching_paren(slice: &str) -> Option<usize> {
    let mut depth = 0_u32;
    for (byte_idx, ch) in slice.char_indices() {
        if ch == '(' {
            depth = depth.saturating_add(1);
        } else if ch == ')' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(byte_idx);
            }
        }
    }
    None
}

fn is_word_char(ch: Option<char>) -> bool {
    matches!(ch, Some(c) if c.is_alphanumeric() || c == '_')
}

fn match_known_keyword(slice: &str) -> Option<(usize, &'static KeywordDefinition)> {
    for def in KNOWN_KEYWORDS {
        let len = def.phrase.len();
        if slice.len() < len || !slice.is_char_boundary(len) {
            continue;
        }
        let candidate = &slice[..len];
        if !candidate.eq_ignore_ascii_case(def.phrase) {
            continue;
        }
        let after = &slice[len..];
        let next_char = after.chars().next();
        if is_word_char(next_char) {
            continue;
        }
        if def.ability_word_only && !starts_with_ability_dash(after) {
            continue;
        }
        return Some((len, def));
    }
    None
}

fn starts_with_ability_dash(after: &str) -> bool {
    let trimmed = after.trim_start();
    trimmed.starts_with('\u{2014}') || trimmed.starts_with('\u{2013}') || trimmed.starts_with("- ")
}

fn try_parse_loyalty_prefix(line: &str) -> Option<(i16, &str)> {
    let rest = line.strip_prefix('[')?;
    let close = rest.find(']')?;
    let inner = rest[..close].trim();
    let value = match inner {
        "0" => 0,
        "-X" | "-x" => LOYALTY_MINUS_X,
        "+X" | "+x" => LOYALTY_PLUS_X,
        s if s.starts_with('+') || s.starts_with('-') || s.starts_with('\u{2212}') => {
            let normalized = s.replace('\u{2212}', "-");
            let parsed = normalized.parse::<i16>().ok()?;
            if parsed == LOYALTY_MINUS_X || parsed == LOYALTY_PLUS_X {
                return None;
            }
            parsed
        }
        _ => return None,
    };

    let mut after = rest[close + 1..].trim_start();
    if let Some(stripped) = after.strip_prefix(':') {
        after = stripped.trim_start();
    }
    Some((value, after))
}

fn try_parse_saga_prefix(line: &str) -> Option<(Vec<u8>, &str)> {
    let dash_pos = line
        .find('\u{2014}')
        .or_else(|| line.find('\u{2013}'))
        .or_else(|| line.find(" - "))?;
    // Guard against matching dashes deep in a normal sentence.
    if dash_pos > 20 {
        return None;
    }
    let header = line[..dash_pos].trim();
    if header.is_empty() {
        return None;
    }

    let mut chapters = Vec::new();
    for part in header.split(',') {
        let numeral = parse_roman_chapter(part.trim())?;
        chapters.push(numeral);
    }
    if chapters.is_empty() {
        return None;
    }

    let dash_str = &line[dash_pos..];
    let dash_len = if dash_str.starts_with(" - ") {
        3
    } else {
        dash_str.chars().next().map_or(1, char::len_utf8)
    };
    let after = line[dash_pos + dash_len..].trim_start();
    Some((chapters, after))
}

fn try_parse_modal_bullet(line: &str) -> Option<&str> {
    line.strip_prefix("\u{2022} ")
        .or_else(|| line.strip_prefix('\u{2022}').map(str::trim_start))
}

fn parse_roman_chapter(token: &str) -> Option<u8> {
    match token.to_ascii_uppercase().as_str() {
        "I" => Some(1),
        "II" => Some(2),
        "III" => Some(3),
        "IV" => Some(4),
        "V" => Some(5),
        "VI" => Some(6),
        "VII" => Some(7),
        "VIII" => Some(8),
        "IX" => Some(9),
        "X" => Some(10),
        _ => None,
    }
}

const fn chapter_to_roman(chapter: u8) -> &'static str {
    match chapter {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        10 => "X",
        _ => "?",
    }
}

fn slugify_mechanic(phrase: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in phrase.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    if out.ends_with('_') {
        out.pop();
    }
    out
}
