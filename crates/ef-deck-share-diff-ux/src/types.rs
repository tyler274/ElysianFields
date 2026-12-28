//! Core data types for deck snapshots, share codes, diff rows, and diagnostics.

use serde::{Deserialize, Serialize};

/// Number of mana-curve buckets (`MV 0` through `MV 7+`).
pub const MANA_CURVE_BUCKETS: usize = 8;

/// Card flag: card is a land (excluded from spell mana curve).
pub const CARD_FLAG_LAND: u8 = 0b0000_0001;
/// Card flag: card is a basic land (exempt from singleton and 4-copy limits).
pub const CARD_FLAG_BASIC_LAND: u8 = 0b0000_0010;
/// Card flag: card is tracked as a Bracket Game Changer.
pub const CARD_FLAG_GAME_CHANGER: u8 = 0b0000_0100;
/// Card flag: card is banned in the deck's format.
pub const CARD_FLAG_BANNED: u8 = 0b0000_1000;
/// Mask of all valid card flag bits.
pub const CARD_FLAGS_VALID_MASK: u8 =
    CARD_FLAG_LAND | CARD_FLAG_BASIC_LAND | CARD_FLAG_GAME_CHANGER | CARD_FLAG_BANNED;

/// Color identity bitmask: White.
pub const COLOR_IDENTITY_W: u8 = 0b0000_0001;
/// Color identity bitmask: Blue.
pub const COLOR_IDENTITY_U: u8 = 0b0000_0010;
/// Color identity bitmask: Black.
pub const COLOR_IDENTITY_B: u8 = 0b0000_0100;
/// Color identity bitmask: Red.
pub const COLOR_IDENTITY_R: u8 = 0b0000_1000;
/// Color identity bitmask: Green.
pub const COLOR_IDENTITY_G: u8 = 0b0001_0000;
/// Color identity bitmask: Colorless-explicit pip marker.
pub const COLOR_IDENTITY_C: u8 = 0b0010_0000;
/// Mask of all five colored mana bits (`W/U/B/R/G`).
pub const COLOR_IDENTITY_WUBRG_MASK: u8 =
    COLOR_IDENTITY_W | COLOR_IDENTITY_U | COLOR_IDENTITY_B | COLOR_IDENTITY_R | COLOR_IDENTITY_G;
/// Mask of all valid color identity bits (`W/U/B/R/G/C`).
pub const COLOR_IDENTITY_VALID_MASK: u8 = COLOR_IDENTITY_WUBRG_MASK | COLOR_IDENTITY_C;

/// Deck section discriminator in canonical ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DeckSection {
    Commander,
    Main,
    Sideboard,
    Maybeboard,
}

impl DeckSection {
    /// All sections in deterministic canonical order.
    pub const ALL: [DeckSection; 4] = [
        DeckSection::Commander,
        DeckSection::Main,
        DeckSection::Sideboard,
        DeckSection::Maybeboard,
    ];

    /// Compact numeric tag used in the binary share-code wire format.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Commander => 0,
            Self::Main => 1,
            Self::Sideboard => 2,
            Self::Maybeboard => 3,
        }
    }

    /// Decodes a numeric wire tag into a [`DeckSection`].
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Commander),
            1 => Some(Self::Main),
            2 => Some(Self::Sideboard),
            3 => Some(Self::Maybeboard),
            _ => None,
        }
    }

    /// Short display label used in diff rows.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Commander => "Commander",
            Self::Main => "Main",
            Self::Sideboard => "Sideboard",
            Self::Maybeboard => "Maybeboard",
        }
    }

    /// Returns `true` when cards in this section count toward the playable deck.
    #[must_use]
    pub const fn is_playable(self) -> bool {
        matches!(self, Self::Commander | Self::Main)
    }
}

/// Format discriminator for legality and size checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DeckFormat {
    Commander,
    Standard,
    Modern,
    Pioneer,
    Legacy,
    Vintage,
    Pauper,
    Oathbreaker,
    Brawl,
    Limited,
    Casual,
}

impl DeckFormat {
    /// Compact numeric tag used in the binary share-code wire format.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Commander => 1,
            Self::Standard => 2,
            Self::Modern => 3,
            Self::Pioneer => 4,
            Self::Legacy => 5,
            Self::Vintage => 6,
            Self::Pauper => 7,
            Self::Oathbreaker => 8,
            Self::Brawl => 9,
            Self::Limited => 10,
            Self::Casual => 11,
        }
    }

    /// Decodes a numeric wire tag into a [`DeckFormat`].
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Commander),
            2 => Some(Self::Standard),
            3 => Some(Self::Modern),
            4 => Some(Self::Pioneer),
            5 => Some(Self::Legacy),
            6 => Some(Self::Vintage),
            7 => Some(Self::Pauper),
            8 => Some(Self::Oathbreaker),
            9 => Some(Self::Brawl),
            10 => Some(Self::Limited),
            11 => Some(Self::Casual),
            _ => None,
        }
    }

    /// Returns `true` for singleton formats with a command zone.
    #[must_use]
    pub const fn is_commander_style(self) -> bool {
        matches!(self, Self::Commander | Self::Oathbreaker | Self::Brawl)
    }

    /// Returns `true` for constructed formats enforcing a 4-copy non-basic limit.
    #[must_use]
    pub const fn is_four_copy_constructed(self) -> bool {
        matches!(
            self,
            Self::Standard
                | Self::Modern
                | Self::Pioneer
                | Self::Legacy
                | Self::Vintage
                | Self::Pauper
        )
    }
}

/// Pure-integer mana pip counts for a card or deck across `W/U/B/R/G/C`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorPips {
    pub w: u32,
    pub u: u32,
    pub b: u32,
    pub r: u32,
    pub g: u32,
    pub c: u32,
}

impl ColorPips {
    /// Constructs a [`ColorPips`] value from individual counts.
    #[must_use]
    pub const fn new(w: u32, u: u32, b: u32, r: u32, g: u32, c: u32) -> Self {
        Self { w, u, b, r, g, c }
    }

    /// Adds `other` multiplied by `quantity` into `self` using saturating arithmetic.
    pub fn add_scaled(&mut self, other: Self, quantity: u32) {
        self.w = self.w.saturating_add(other.w.saturating_mul(quantity));
        self.u = self.u.saturating_add(other.u.saturating_mul(quantity));
        self.b = self.b.saturating_add(other.b.saturating_mul(quantity));
        self.r = self.r.saturating_add(other.r.saturating_mul(quantity));
        self.g = self.g.saturating_add(other.g.saturating_mul(quantity));
        self.c = self.c.saturating_add(other.c.saturating_mul(quantity));
    }

    /// Returns the 6-bit mask of non-zero pip colors.
    #[must_use]
    pub const fn mask(self) -> u8 {
        let mut mask = 0u8;
        if self.w > 0 {
            mask |= COLOR_IDENTITY_W;
        }
        if self.u > 0 {
            mask |= COLOR_IDENTITY_U;
        }
        if self.b > 0 {
            mask |= COLOR_IDENTITY_B;
        }
        if self.r > 0 {
            mask |= COLOR_IDENTITY_R;
        }
        if self.g > 0 {
            mask |= COLOR_IDENTITY_G;
        }
        if self.c > 0 {
            mask |= COLOR_IDENTITY_C;
        }
        mask
    }

    /// Returns the `W/U/B/R/G` color bitmask (excluding colorless `C`).
    #[must_use]
    pub const fn colored_mask(self) -> u8 {
        self.mask() & COLOR_IDENTITY_WUBRG_MASK
    }

    /// Returns the total number of pips across all six symbols.
    #[must_use]
    pub const fn total(self) -> u32 {
        self.w
            .saturating_add(self.u)
            .saturating_add(self.b)
            .saturating_add(self.r)
            .saturating_add(self.g)
            .saturating_add(self.c)
    }

    /// Computes signed `after - before` pip delta.
    #[must_use]
    pub fn delta_from(before: Self, after: Self) -> ColorPipsDelta {
        ColorPipsDelta {
            w: i64::from(after.w) - i64::from(before.w),
            u: i64::from(after.u) - i64::from(before.u),
            b: i64::from(after.b) - i64::from(before.b),
            r: i64::from(after.r) - i64::from(before.r),
            g: i64::from(after.g) - i64::from(before.g),
            c: i64::from(after.c) - i64::from(before.c),
        }
    }
}

/// Signed color-pip delta (`after - before`) across `W/U/B/R/G/C`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ColorPipsDelta {
    pub w: i64,
    pub u: i64,
    pub b: i64,
    pub r: i64,
    pub g: i64,
    pub c: i64,
}

impl ColorPipsDelta {
    /// Returns `true` when all six pip deltas are zero.
    #[must_use]
    pub const fn is_zero(self) -> bool {
        self.w == 0 && self.u == 0 && self.b == 0 && self.r == 0 && self.g == 0 && self.c == 0
    }
}

/// Single entry inside a [`DeckSnapshot`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckCard {
    pub section: DeckSection,
    pub name: String,
    pub quantity: u16,
    pub mana_value: u8,
    pub pips: ColorPips,
    /// Bitmask of `CARD_FLAG_*` constants.
    pub flags: u8,
}

impl DeckCard {
    /// Creates a new non-land card entry with default zero mana value and pips.
    #[must_use]
    pub fn new(section: DeckSection, name: impl Into<String>, quantity: u16) -> Self {
        Self {
            section,
            name: name.into(),
            quantity,
            mana_value: 0,
            pips: ColorPips::default(),
            flags: 0,
        }
    }

    /// Sets the integer mana value.
    #[must_use]
    pub const fn with_mana_value(mut self, mana_value: u8) -> Self {
        self.mana_value = mana_value;
        self
    }

    /// Sets the mana pip breakdown.
    #[must_use]
    pub const fn with_pips(mut self, pips: ColorPips) -> Self {
        self.pips = pips;
        self
    }

    /// Marks the card as a land (excluded from spell mana curve).
    #[must_use]
    pub const fn with_land(mut self) -> Self {
        self.flags |= CARD_FLAG_LAND;
        self
    }

    /// Marks the card as a basic land (also sets the land flag).
    #[must_use]
    pub const fn with_basic_land(mut self) -> Self {
        self.flags |= CARD_FLAG_LAND | CARD_FLAG_BASIC_LAND;
        self
    }

    /// Marks the card as a Bracket Game Changer.
    #[must_use]
    pub const fn with_game_changer(mut self) -> Self {
        self.flags |= CARD_FLAG_GAME_CHANGER;
        self
    }

    /// Marks the card as banned in the target format.
    #[must_use]
    pub const fn with_banned(mut self) -> Self {
        self.flags |= CARD_FLAG_BANNED;
        self
    }

    /// Returns `true` when the card is a land.
    #[must_use]
    pub const fn is_land(&self) -> bool {
        (self.flags & CARD_FLAG_LAND) != 0
    }

    /// Returns `true` when the card is a basic land.
    #[must_use]
    pub const fn is_basic_land(&self) -> bool {
        (self.flags & CARD_FLAG_BASIC_LAND) != 0
    }

    /// Returns `true` when the card is a Bracket Game Changer.
    #[must_use]
    pub const fn is_game_changer(&self) -> bool {
        (self.flags & CARD_FLAG_GAME_CHANGER) != 0
    }

    /// Returns `true` when the card is banned.
    #[must_use]
    pub const fn is_banned(&self) -> bool {
        (self.flags & CARD_FLAG_BANNED) != 0
    }
}

/// Complete serializable deck snapshot suitable for share codes and diffing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckSnapshot {
    pub name: String,
    pub format: DeckFormat,
    /// Optional declared Commander Bracket (`1..=5`).
    pub declared_bracket: Option<u8>,
    /// Optional 6-bit commander color identity mask (`COLOR_IDENTITY_*`).
    pub commander_color_identity: u8,
    pub cards: Vec<DeckCard>,
}

impl DeckSnapshot {
    /// Creates an empty [`DeckSnapshot`] with the given name and format.
    #[must_use]
    pub fn new(name: impl Into<String>, format: DeckFormat) -> Self {
        Self {
            name: name.into(),
            format,
            declared_bracket: None,
            commander_color_identity: 0,
            cards: Vec::new(),
        }
    }

    /// Sets the declared Commander Bracket (`1..=5`).
    #[must_use]
    pub const fn with_declared_bracket(mut self, bracket: u8) -> Self {
        self.declared_bracket = Some(bracket);
        self
    }

    /// Sets the commander color identity bitmask (`COLOR_IDENTITY_*`).
    #[must_use]
    pub const fn with_commander_color_identity(mut self, mask: u8) -> Self {
        self.commander_color_identity = mask;
        self
    }

    /// Appends a card entry to the deck snapshot.
    #[must_use]
    pub fn with_card(mut self, card: DeckCard) -> Self {
        self.cards.push(card);
        self
    }

    /// Appends multiple card entries to the deck snapshot.
    #[must_use]
    pub fn with_cards(mut self, cards: impl IntoIterator<Item = DeckCard>) -> Self {
        self.cards.extend(cards);
        self
    }
}

/// Per-section total card counts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionCounts {
    pub commander: u32,
    pub main: u32,
    pub sideboard: u32,
    pub maybeboard: u32,
}

impl SectionCounts {
    /// Returns the count for `section`.
    #[must_use]
    pub const fn get(self, section: DeckSection) -> u32 {
        match section {
            DeckSection::Commander => self.commander,
            DeckSection::Main => self.main,
            DeckSection::Sideboard => self.sideboard,
            DeckSection::Maybeboard => self.maybeboard,
        }
    }

    /// Adds `amount` to `section`.
    pub fn add(&mut self, section: DeckSection, amount: u32) {
        match section {
            DeckSection::Commander => self.commander = self.commander.saturating_add(amount),
            DeckSection::Main => self.main = self.main.saturating_add(amount),
            DeckSection::Sideboard => self.sideboard = self.sideboard.saturating_add(amount),
            DeckSection::Maybeboard => self.maybeboard = self.maybeboard.saturating_add(amount),
        }
    }

    /// Returns `commander + main`.
    #[must_use]
    pub const fn playable_total(self) -> u32 {
        self.commander.saturating_add(self.main)
    }

    /// Returns total across all four sections.
    #[must_use]
    pub const fn all_total(self) -> u32 {
        self.commander
            .saturating_add(self.main)
            .saturating_add(self.sideboard)
            .saturating_add(self.maybeboard)
    }

    /// Computes signed `after - before` deltas per section.
    #[must_use]
    pub fn delta_from(before: Self, after: Self) -> SectionDeltas {
        SectionDeltas {
            commander: i64::from(after.commander) - i64::from(before.commander),
            main: i64::from(after.main) - i64::from(before.main),
            sideboard: i64::from(after.sideboard) - i64::from(before.sideboard),
            maybeboard: i64::from(after.maybeboard) - i64::from(before.maybeboard),
        }
    }
}

/// Signed per-section card count deltas (`after - before`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SectionDeltas {
    pub commander: i64,
    pub main: i64,
    pub sideboard: i64,
    pub maybeboard: i64,
}

/// Classification of a single decklist diff row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum DiffKind {
    MovedSection,
    Added,
    Removed,
    QuantityChanged,
}

impl DiffKind {
    /// Single-character ASCII marker for terminal and UI rendering.
    #[must_use]
    pub const fn marker(self) -> char {
        match self {
            Self::Added => '+',
            Self::Removed => '-',
            Self::QuantityChanged => '~',
            Self::MovedSection => '>',
        }
    }
}

/// Structured line-by-line diff row ready for desktop and browser WASM UI rendering.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffRow {
    pub line_number: u32,
    pub kind: DiffKind,
    pub marker: char,
    pub card_name: String,
    pub normalized_name: String,
    pub section: DeckSection,
    pub from_section: Option<DeckSection>,
    pub to_section: Option<DeckSection>,
    pub before_qty: u16,
    pub after_qty: u16,
    /// Net deck-wide card count delta contributed by this row (`0` for `MovedSection`).
    pub delta: i32,
    /// Number of copies moved for `MovedSection` rows (`0` otherwise).
    pub moved_qty: u16,
    pub mana_value: u8,
    pub pips: ColorPips,
    pub is_land: bool,
    pub display_line: String,
}

/// Severity of a legality or Bracket warning produced during diff analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WarningSeverity {
    Info,
    Warning,
    Error,
}

/// Machine-readable warning classification code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WarningCode {
    FormatChanged,
    DeckSizeInvalid,
    MissingCommander,
    TooManyCommanders,
    SideboardSizeExceeded,
    DuplicateSingletonViolation,
    CopyLimitExceeded,
    ColorIdentityViolation,
    BannedCardPresent,
    BracketEscalation,
    GameChangersChanged,
}

/// Single legality or Bracket warning emitted on the resulting deck.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckWarning {
    pub severity: WarningSeverity,
    pub code: WarningCode,
    pub card_name: Option<String>,
    pub message: String,
}

/// Summary statistics and pure-integer deltas for a deck diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffSummary {
    pub added_rows: u32,
    pub removed_rows: u32,
    pub quantity_changed_rows: u32,
    pub moved_section_rows: u32,
    pub unchanged_entries: u32,
    pub section_counts_before: SectionCounts,
    pub section_counts_after: SectionCounts,
    pub section_deltas: SectionDeltas,
    pub total_card_count_before: u32,
    pub total_card_count_after: u32,
    pub total_card_count_delta: i64,
    pub playable_count_before: u32,
    pub playable_count_after: u32,
    pub playable_count_delta: i64,
    pub land_count_before: u32,
    pub land_count_after: u32,
    pub land_count_delta: i64,
    pub nonland_count_before: u32,
    pub nonland_count_after: u32,
    pub nonland_count_delta: i64,
    /// Non-land spell curve for `MV 0..=7+` before the change.
    pub mana_curve_before: [u32; MANA_CURVE_BUCKETS],
    /// Non-land spell curve for `MV 0..=7+` after the change.
    pub mana_curve_after: [u32; MANA_CURVE_BUCKETS],
    /// Signed spell curve delta (`after - before`) for `MV 0..=7+`.
    pub mana_curve_delta: [i64; MANA_CURVE_BUCKETS],
    pub color_pips_before: ColorPips,
    pub color_pips_after: ColorPips,
    pub color_pips_delta: ColorPipsDelta,
    /// Average non-land mana value scaled by `100` (integer, half-up rounded).
    pub avg_mv_x100_before: u32,
    /// Average non-land mana value scaled by `100` (integer, half-up rounded).
    pub avg_mv_x100_after: u32,
    /// Signed average non-land mana value delta scaled by `100`.
    pub avg_mv_x100_delta: i64,
    pub game_changers_before: u32,
    pub game_changers_after: u32,
    pub game_changers_delta: i64,
    /// Estimated minimum Bracket (`1..=5`) implied by `before` Game Changers.
    pub implied_bracket_before: u8,
    /// Estimated minimum Bracket (`1..=5`) implied by `after` Game Changers.
    pub implied_bracket_after: u8,
}

/// Complete deterministic diff report between two [`DeckSnapshot`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeckDiffReport {
    pub before_name: String,
    pub after_name: String,
    pub before_format: DeckFormat,
    pub after_format: DeckFormat,
    pub rows: Vec<DiffRow>,
    pub summary: DiffSummary,
    pub warnings: Vec<DeckWarning>,
    pub before_digest: u64,
    pub after_digest: u64,
    pub diff_digest: u64,
}

/// Normalizes a card name for canonical sorting and cross-list matching.
///
/// Trims outer whitespace, collapses internal ASCII whitespace runs to a single
/// space, and lowercases ASCII characters.
#[must_use]
pub fn normalize_card_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_space = false;
    for ch in name.trim().chars() {
        if ef_core::spoiler_norm::is_control_or_invisible_char(ch) {
            continue;
        }
        if ch.is_ascii_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch.to_ascii_lowercase());
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Trims outer whitespace, strips control/invisible/bidi chars, and collapses
/// internal ASCII whitespace runs.
#[must_use]
pub(crate) fn collapse_whitespace(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut prev_space = false;
    for ch in name.trim().chars() {
        if ef_core::spoiler_norm::is_control_or_invisible_char(ch) {
            continue;
        }
        if ch.is_ascii_whitespace() {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}
