//! Card visual rendering, rich inline-symbol oracle typesetting, layered mechanic tooltips,
//! pre-cast auto-tap previews, and plain-English rejection coaching for the Browser WASM client.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_card_renderer_core::{
    CardFrameStyle, CardRarity, CardRenderLod, CardRenderModel, CounterBadge, CounterKind,
    DecklistLegality, HsrPathAccent, ManaColor as RenderManaColor, PlayableAura,
    PowerToughnessState, Rgba8, fnv1a_64, render_card_svg,
};
use ef_commander_live_session::{CardView, RedactedTableSnapshot, SessionPhase};
use ef_crossplatform_perf_hud::ColorblindPalette;
use ef_mechanic_explainer::{
    CardTooltipStack, ExplainDepth, MechanicExplainer, RejectionCode, RejectionExplanation,
};
use ef_mtg_rules::{
    AbilityEffectKind, CardKind, Color, CommanderStatus, KeywordAbility, ManaCost, ManaSymbol,
    ObjectId, Phase, PlayerId, SpellTiming, SummoningSickness, TargetRequirement,
};
use ef_rich_card_text::{render_rich_text_html_svg, tokenize_oracle_text};
use ef_tabletop_hand_layout::{
    AutoTapPreview, CardKind as LayoutCardKind, CardRole, CastTiming, HandCardInput,
    HandOrCommandZone, ManaColor as LayoutManaColor, ManaCost as LayoutManaCost, ManaSource,
    ManaSourceKind, ManaSourceStatus, PlayabilityGlow, SourceUtilityFlag, TargetingRequirement,
    TimingWindow, TurnContext, UnplayableReason, classify_card_playability,
};
use serde::{Deserialize, Serialize};

/// Exact number of core MTG/Commander keywords tracked by the browser keyword inspector.
pub const CORE_KEYWORD_COUNT: usize = 20;

/// Canonical identifier for each of the 20 core MTG/Commander keywords (Desktop parity).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserCoreKeywordId {
    /// Can only be blocked by creatures with flying or reach.
    Flying,
    /// Excess combat damage carries over to the defending player or planeswalker.
    Trample,
    /// Can attack and tap the turn it enters the battlefield.
    Haste,
    /// Attacking does not cause this creature to tap.
    Vigilance,
    /// Damage dealt also causes its controller to gain that much life.
    Lifelink,
    /// Any amount of damage it deals to a creature is lethal.
    Deathtouch,
    /// May be cast any time you could cast an instant.
    Flash,
    /// Counter spells or abilities targeting it unless an opponent pays the ward cost.
    Ward,
    /// Cannot be targeted by spells or abilities opponents control.
    Hexproof,
    /// Cannot be destroyed by damage or destroy effects.
    Indestructible,
    /// Cannot be blocked except by two or more creatures.
    Menace,
    /// Deals combat damage before creatures without first strike.
    FirstStrike,
    /// Deals both first-strike and regular combat damage.
    DoubleStrike,
    /// Can block creatures with flying.
    Reach,
    /// Cannot attack.
    Defender,
    /// Look at top cards, placing any on bottom and the rest on top in any order.
    Scry,
    /// Look at top cards, placing any into graveyard and the rest on top in any order.
    Surveil,
    /// Put cards from the top of a library into its graveyard.
    Mill,
    /// Forces a creature to attack another opponent if able.
    Goad,
    /// Exclusive crown granting an end-step card draw to its single holder.
    Monarch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BrowserKeywordSpec {
    id: BrowserCoreKeywordId,
    name: &'static str,
    pattern: &'static str,
    summary: &'static str,
}

const BROWSER_CORE_KEYWORDS: [BrowserKeywordSpec; CORE_KEYWORD_COUNT] = [
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Flying,
        name: "Flying",
        pattern: "flying",
        summary: "Blocked only by creatures with flying or reach.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Trample,
        name: "Trample",
        pattern: "trample",
        summary: "Excess combat damage carries over to the defender.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Haste,
        name: "Haste",
        pattern: "haste",
        summary: "Can attack and tap the turn it enters play.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Vigilance,
        name: "Vigilance",
        pattern: "vigilance",
        summary: "Attacking does not cause this creature to tap.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Lifelink,
        name: "Lifelink",
        pattern: "lifelink",
        summary: "Damage dealt also gains its controller that much life.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Deathtouch,
        name: "Deathtouch",
        pattern: "deathtouch",
        summary: "Any nonzero damage to a creature is lethal.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Flash,
        name: "Flash",
        pattern: "flash",
        summary: "Cast any time you could cast an instant.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Ward,
        name: "Ward",
        pattern: "ward",
        summary: "Counter opponent target unless its ward cost is paid.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Hexproof,
        name: "Hexproof",
        pattern: "hexproof",
        summary: "Cannot be targeted by opponents' spells or abilities.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Indestructible,
        name: "Indestructible",
        pattern: "indestructible",
        summary: "Cannot be destroyed by damage or destroy effects.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Menace,
        name: "Menace",
        pattern: "menace",
        summary: "Must be blocked by two or more creatures.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::FirstStrike,
        name: "First Strike",
        pattern: "first strike",
        summary: "Deals combat damage in the first damage step.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::DoubleStrike,
        name: "Double Strike",
        pattern: "double strike",
        summary: "Deals both first-strike and regular combat damage.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Reach,
        name: "Reach",
        pattern: "reach",
        summary: "Can block creatures with flying.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Defender,
        name: "Defender",
        pattern: "defender",
        summary: "This creature cannot attack.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Scry,
        name: "Scry",
        pattern: "scry",
        summary: "Look at top cards; move any to bottom, rest on top.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Surveil,
        name: "Surveil",
        pattern: "surveil",
        summary: "Look at top cards; move any to graveyard, rest on top.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Mill,
        name: "Mill",
        pattern: "mill",
        summary: "Put top cards of a library into its graveyard.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Goad,
        name: "Goad",
        pattern: "goad",
        summary: "Must attack another opponent on its next turn if able.",
    },
    BrowserKeywordSpec {
        id: BrowserCoreKeywordId::Monarch,
        name: "Monarch",
        pattern: "monarch",
        summary: "Single crown holder draws a card at end step.",
    },
];

/// Display entry for a matched core keyword in the browser HUD inspector.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrowserKeywordEntry {
    /// Canonical keyword identifier.
    pub id: BrowserCoreKeywordId,
    /// Pure-ASCII keyword display name.
    pub name: String,
    /// Concise pure-ASCII reminder summary.
    pub summary: String,
}

/// Pure-ASCII keyword and rules-text inspector view-model for the browser HUD.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BrowserKeywordInspectorView {
    /// True when at least one core keyword matched the inspected card's rules text.
    pub visible: bool,
    /// Scrubbed pure-ASCII card name (present when `visible` and non-empty).
    pub card_name: Option<String>,
    /// Scrubbed pure-ASCII oracle/rules text associated with the inspected or hovered card.
    pub rules_text: String,
    /// Matched core keywords in canonical order.
    pub matched_keywords: Vec<BrowserKeywordEntry>,
}

impl BrowserKeywordInspectorView {
    /// Builds a keyword inspector view-model from a card name and rules text.
    #[must_use]
    pub fn from_card_text(card_name: &str, rules_text: &str) -> Self {
        let clean_name = scrub_inspector_ascii(card_name);
        let clean_rules = scrub_inspector_ascii(rules_text);
        let matched_keywords = extract_browser_core_keywords(&clean_rules);
        let visible = !matched_keywords.is_empty();
        let card_name = (visible && !clean_name.is_empty()).then_some(clean_name);
        Self {
            visible,
            card_name,
            rules_text: clean_rules,
            matched_keywords,
        }
    }

    /// Clears the active keyword inspection and hides the strip.
    pub fn clear(&mut self) {
        self.visible = false;
        self.card_name = None;
        self.rules_text.clear();
        self.matched_keywords.clear();
    }
}

fn contains_ascii_word(lower_haystack: &[u8], pattern: &[u8]) -> bool {
    if pattern.is_empty() || pattern.len() > lower_haystack.len() {
        return false;
    }
    let last_start = lower_haystack.len() - pattern.len();
    for start in 0..=last_start {
        if &lower_haystack[start..start + pattern.len()] != pattern {
            continue;
        }
        let left_ok = start == 0 || !lower_haystack[start - 1].is_ascii_alphanumeric();
        let end = start + pattern.len();
        let right_ok = end == lower_haystack.len() || !lower_haystack[end].is_ascii_alphanumeric();
        if left_ok && right_ok {
            return true;
        }
    }
    false
}

fn scrub_inspector_ascii(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.chars() {
        let mapped =
            match ch {
                '\u{2014}' | '\u{2013}' => '-',
                '\u{2018}' | '\u{2019}' => '\'',
                '\u{201C}' | '\u{201D}' => '"',
                '\n' => {
                    out.push('\n');
                    prev_space = false;
                    continue;
                }
                c if c.is_ascii() && (c == ' ' || c == '\t' || c.is_ascii_graphic()) => {
                    if c == '\t' { ' ' } else { c }
                }
                _ => continue,
            };
        if mapped == ' ' {
            if !prev_space && !out.is_empty() && !out.ends_with('\n') {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(mapped);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

/// Extracts all matching core MTG/Commander keywords from `rules_text` in canonical order,
/// using case-insensitive ASCII word-boundary matching.
#[must_use]
pub fn extract_browser_core_keywords(rules_text: &str) -> Vec<BrowserKeywordEntry> {
    let lower = rules_text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    BROWSER_CORE_KEYWORDS
        .iter()
        .filter(|spec| contains_ascii_word(bytes, spec.pattern.as_bytes()))
        .map(|spec| BrowserKeywordEntry {
            id: spec.id,
            name: spec.name.to_owned(),
            summary: spec.summary.to_owned(),
        })
        .collect()
}

/// Type alias matching the unified card explanation payload surface.
pub type ExplainCardResult = CardTooltipStack;

/// Complete renderable card payload attached to every hand card, commander, and battlefield permanent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedCardView {
    /// Backing game object ID.
    pub object_id: ObjectId,
    /// Platform-neutral card render model metadata.
    pub render_model: CardRenderModel,
    /// LOD used to produce `svg`.
    pub lod: CardRenderLod,
    /// Self-contained XML-escaped inline SVG rendered by `ef-card-renderer-core`.
    pub svg: String,
    /// Rich inline-symbol oracle HTML/SVG rendered by `ef-rich-card-text`.
    pub rich_oracle_html: String,
    /// Layered mechanic reminder cards and synergy interaction tips from `ef-mechanic-explainer`.
    pub explain: ExplainCardResult,
    /// Playability neon glow classification (populated for hand and command-zone cards).
    #[serde(default)]
    pub playability_glow: Option<PlayabilityGlow>,
}

/// Zoomed full-inspect payload returned by `InspectCard`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectedCardView {
    /// Backing game object ID.
    pub object_id: ObjectId,
    /// Zone label where the inspected card currently resides.
    pub zone: String,
    /// Platform-neutral card render model metadata.
    pub render_model: CardRenderModel,
    /// Zoomed `FullInspect` inline SVG rendered by `ef-card-renderer-core`.
    pub svg_inspect: String,
    /// Rich inline-symbol oracle HTML/SVG rendered by `ef-rich-card-text`.
    pub rich_oracle_html: String,
    /// Layered mechanic reminder cards and synergy interaction tips at the active depth.
    pub explain: ExplainCardResult,
    /// Optional auto-tap & playability preview when inspecting a hand or command-zone card.
    #[serde(default)]
    pub hover_preview: Option<HandHoverPreview>,
    /// Extracted core keyword chips and scrubbed rules text matching Desktop parity.
    #[serde(default)]
    pub keyword_inspector: BrowserKeywordInspectorView,
}

/// Pre-cast hover preview computed by `ef-tabletop-hand-layout` for a hand or command-zone card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandHoverPreview {
    /// Hovered card object ID.
    pub card_id: ObjectId,
    /// Hovered card display name.
    pub card_name: String,
    /// Arena-style playability glow classification.
    pub glow: PlayabilityGlow,
    /// Deterministic pre-cast auto-tap mana assignment preview (when applicable).
    #[serde(default)]
    pub auto_tap_preview: Option<AutoTapPreview>,
    /// Battlefield permanent IDs that will auto-tap if this card is cast right now.
    #[serde(default)]
    pub auto_tap_object_ids: Vec<ObjectId>,
    /// Plain-English coach tip + CR citation when the card cannot currently be played.
    #[serde(default)]
    pub rejection: Option<RejectionExplanation>,
    /// Extracted core keyword chips and scrubbed rules text for the hovered card.
    #[serde(default)]
    pub keyword_inspector: BrowserKeywordInspectorView,
}

/// Converts an engine [`ManaCost`] into canonical brace-delimited notation (e.g. `{2}{W}{U}`).
#[must_use]
pub fn format_mana_cost(cost: &ManaCost) -> String {
    let mut out = String::new();
    for sym in &cost.symbols {
        match *sym {
            ManaSymbol::Generic(n) => {
                out.push('{');
                out.push_str(&n.to_string());
                out.push('}');
            }
            ManaSymbol::Colorless => out.push_str("{C}"),
            ManaSymbol::Colored(c) => {
                out.push('{');
                out.push(c.code());
                out.push('}');
            }
            ManaSymbol::Hybrid(a, b) => {
                out.push('{');
                out.push(a.code());
                out.push('/');
                out.push(b.code());
                out.push('}');
            }
            ManaSymbol::Phyrexian(c) => {
                out.push('{');
                out.push(c.code());
                out.push_str("/P}");
            }
            ManaSymbol::VariableX => out.push_str("{X}"),
        }
    }
    out
}

/// Converts an engine [`ManaCost`] into an [`ef_tabletop_hand_layout::ManaCost`].
#[must_use]
pub fn to_layout_mana_cost(cost: &ManaCost) -> LayoutManaCost {
    let mut out = LayoutManaCost::zero();
    for sym in &cost.symbols {
        match *sym {
            ManaSymbol::Generic(n) => {
                out.generic = out
                    .generic
                    .saturating_add(u16::try_from(n).unwrap_or(u16::MAX));
            }
            ManaSymbol::Colorless => out.colorless = out.colorless.saturating_add(1),
            ManaSymbol::Colored(c) => add_color_pip(&mut out, to_layout_color(c)),
            ManaSymbol::Hybrid(a, _) => add_color_pip(&mut out, to_layout_color(a)),
            ManaSymbol::Phyrexian(c) => out.phyrexian.push(to_layout_color(c)),
            ManaSymbol::VariableX => {}
        }
    }
    out
}

fn add_color_pip(cost: &mut LayoutManaCost, color: LayoutManaColor) {
    match color {
        LayoutManaColor::White => cost.white = cost.white.saturating_add(1),
        LayoutManaColor::Blue => cost.blue = cost.blue.saturating_add(1),
        LayoutManaColor::Black => cost.black = cost.black.saturating_add(1),
        LayoutManaColor::Red => cost.red = cost.red.saturating_add(1),
        LayoutManaColor::Green => cost.green = cost.green.saturating_add(1),
        LayoutManaColor::Colorless => cost.colorless = cost.colorless.saturating_add(1),
    }
}

const fn to_layout_color(color: Color) -> LayoutManaColor {
    match color {
        Color::White => LayoutManaColor::White,
        Color::Blue => LayoutManaColor::Blue,
        Color::Black => LayoutManaColor::Black,
        Color::Red => LayoutManaColor::Red,
        Color::Green => LayoutManaColor::Green,
    }
}

const fn to_render_color(color: Color) -> RenderManaColor {
    match color {
        Color::White => RenderManaColor::White,
        Color::Blue => RenderManaColor::Blue,
        Color::Black => RenderManaColor::Black,
        Color::Red => RenderManaColor::Red,
        Color::Green => RenderManaColor::Green,
    }
}

const fn to_layout_kind(kind: CardKind) -> LayoutCardKind {
    match kind {
        CardKind::Land => LayoutCardKind::Land,
        CardKind::Creature => LayoutCardKind::Creature,
        CardKind::Sorcery => LayoutCardKind::Sorcery,
        CardKind::Instant => LayoutCardKind::Instant,
        CardKind::Artifact => LayoutCardKind::Artifact,
        CardKind::Enchantment => LayoutCardKind::Enchantment,
        CardKind::Planeswalker => LayoutCardKind::Planeswalker,
    }
}

fn keyword_display_name(kw: KeywordAbility) -> &'static str {
    match kw {
        KeywordAbility::Flying => "Flying",
        KeywordAbility::Reach => "Reach",
        KeywordAbility::FirstStrike => "First Strike",
        KeywordAbility::Trample => "Trample",
        KeywordAbility::Deathtouch => "Deathtouch",
        KeywordAbility::Lifelink => "Lifelink",
        KeywordAbility::Vigilance => "Vigilance",
        KeywordAbility::Haste => "Haste",
        KeywordAbility::Defender => "Defender",
        KeywordAbility::Menace => "Menace",
    }
}

fn collect_color_identity(card: &CardView) -> Vec<RenderManaColor> {
    let mut colors: Vec<RenderManaColor> = Vec::new();
    for sym in &card.mana_cost.symbols {
        let mut push_unique = |c: Color| {
            let rc = to_render_color(c);
            if !colors.contains(&rc) {
                colors.push(rc);
            }
        };
        match *sym {
            ManaSymbol::Colored(c) | ManaSymbol::Phyrexian(c) => push_unique(c),
            ManaSymbol::Hybrid(a, b) => {
                push_unique(a);
                push_unique(b);
            }
            ManaSymbol::Generic(_) | ManaSymbol::Colorless | ManaSymbol::VariableX => {}
        }
    }
    for &c in &card.mana_production {
        let rc = to_render_color(c);
        if !colors.contains(&rc) {
            colors.push(rc);
        }
    }
    colors
}

fn pick_frame_style(card: &CardView, colors: &[RenderManaColor]) -> CardFrameStyle {
    match card.kind {
        CardKind::Land => CardFrameStyle::LandPinline,
        CardKind::Artifact => CardFrameStyle::ArtifactSilver,
        CardKind::Planeswalker => CardFrameStyle::PlaneswalkerTall,
        _ => match colors {
            [] => CardFrameStyle::ColorlessTranslucent,
            [single] => match single {
                RenderManaColor::White => CardFrameStyle::MonoW,
                RenderManaColor::Blue => CardFrameStyle::MonoU,
                RenderManaColor::Black => CardFrameStyle::MonoB,
                RenderManaColor::Red => CardFrameStyle::MonoR,
                RenderManaColor::Green => CardFrameStyle::MonoG,
                RenderManaColor::Colorless => CardFrameStyle::ColorlessTranslucent,
            },
            [a, b]
                if card
                    .mana_cost
                    .symbols
                    .iter()
                    .any(|s| matches!(s, ManaSymbol::Hybrid(_, _))) =>
            {
                CardFrameStyle::HybridSplit(*a, *b)
            }
            _ => CardFrameStyle::MulticolorGold,
        },
    }
}

fn infer_path_accent(name: &str) -> Option<HsrPathAccent> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("astral")
        || lower.contains("trailblazer")
        || lower.contains("belobog")
        || lower.contains("gepard")
    {
        Some(HsrPathAccent::Preservation)
    } else if lower.contains("xianzhou")
        || lower.contains("yanqing")
        || lower.contains("dan heng")
        || lower.contains("feixiao")
    {
        Some(HsrPathAccent::Hunt)
    } else if lower.contains("herta")
        || lower.contains("screwllum")
        || lower.contains("ratio")
        || lower.contains("ruan mei")
    {
        Some(HsrPathAccent::Erudition)
    } else if lower.contains("penacony")
        || lower.contains("robin")
        || lower.contains("sunday")
        || lower.contains("harmony")
    {
        Some(HsrPathAccent::Harmony)
    } else if lower.contains("kafka")
        || lower.contains("acheron")
        || lower.contains("welt")
        || lower.contains("nihility")
    {
        Some(HsrPathAccent::Nihility)
    } else if lower.contains("luocha") || lower.contains("bailu") || lower.contains("abundance") {
        Some(HsrPathAccent::Abundance)
    } else if lower.contains("march") || lower.contains("swan") || lower.contains("remembrance") {
        Some(HsrPathAccent::Remembrance)
    } else if lower.contains("firefly")
        || lower.contains("blade")
        || lower.contains("jingliu")
        || lower.contains("destruction")
    {
        Some(HsrPathAccent::Destruction)
    } else {
        None
    }
}

fn format_typeline(card: &CardView) -> String {
    let is_legendary = card.commander_status == CommanderStatus::Commander;
    let base = match card.kind {
        CardKind::Land => {
            if card.mana_production.len() > 1 {
                "Land - Dual"
            } else {
                "Basic Land"
            }
        }
        CardKind::Creature => "Creature",
        CardKind::Instant => "Instant",
        CardKind::Sorcery => "Sorcery",
        CardKind::Artifact => "Artifact",
        CardKind::Enchantment => "Enchantment",
        CardKind::Planeswalker => "Planeswalker",
    };
    if is_legendary {
        format!("Legendary {base} - Commander")
    } else {
        base.to_owned()
    }
}

fn synthesize_oracle_text(card: &CardView, commander_tax: u32) -> String {
    let mut lines: Vec<String> = Vec::new();

    if card.commander_status == CommanderStatus::Commander {
        if commander_tax > 0 {
            lines.push(format!(
                "Commander (Commander tax: +{{{commander_tax}}} extra generic mana)."
            ));
        } else {
            lines.push(
                "Commander (May be cast from the command zone with Commander tax).".to_owned(),
            );
        }
    }

    if !card.keywords.is_empty() {
        let kw_list: Vec<&str> = card
            .keywords
            .iter()
            .copied()
            .map(keyword_display_name)
            .collect();
        lines.push(kw_list.join(", "));
    }

    if card.timing == SpellTiming::Instant
        && card.kind.is_permanent()
        && card.kind != CardKind::Land
    {
        lines
            .push("Flash (You may cast this spell any time you could cast an instant.)".to_owned());
    }

    if !card.mana_production.is_empty() {
        let pips: Vec<String> = card
            .mana_production
            .iter()
            .map(|c| format!("{{{}}}", c.code()))
            .collect();
        let verb = if pips.len() == 1 {
            format!("{{T}}: Add {}.", pips[0])
        } else {
            format!("{{T}}: Add {}.", pips.join(" or "))
        };
        lines.push(verb);
    }

    if let Some(effect) = &card.spell_effect {
        let target_phrase = match card.target_requirement {
            TargetRequirement::None => "",
            TargetRequirement::AnyPlayer => " to target player",
            TargetRequirement::AnyPermanent => " to target permanent",
            TargetRequirement::Opponent => " to target opponent",
            TargetRequirement::Creature => " to target creature",
            TargetRequirement::StackItem => " targeting a spell on the stack",
        };
        let eff_line = match effect {
            AbilityEffectKind::DrawCards(n) => format!("Draw {n} card(s){target_phrase}."),
            AbilityEffectKind::DealDamage(n) => {
                format!("{} deals {n} damage{target_phrase}.", card.name)
            }
            AbilityEffectKind::GainLife(n) => format!("You gain {n} life."),
            AbilityEffectKind::DestroyTarget => "Destroy target permanent.".to_owned(),
            AbilityEffectKind::AddPlusOneCounter => {
                "Put a +1/+1 counter on target permanent.".to_owned()
            }
            AbilityEffectKind::Custom(label) => label.clone(),
        };
        lines.push(eff_line);
    }

    if card.plus_one_counters > 0 {
        lines.push(format!(
            "Enters or carries {} +1/+1 counter(s).",
            card.plus_one_counters
        ));
    }

    if lines.is_empty() {
        if card.kind == CardKind::Creature {
            lines.push("A stalwart permanent ready to battle across the pod.".to_owned());
        } else {
            lines.push("Follows standard Comprehensive Rules resolution.".to_owned());
        }
    }

    lines.join("\n\n")
}

fn seat_accent_color(seat_id: u32) -> Rgba8 {
    match seat_id % 4 {
        0 => Rgba8::rgb(96, 186, 252),
        1 => Rgba8::rgb(240, 164, 77),
        2 => Rgba8::rgb(82, 201, 122),
        _ => Rgba8::rgb(224, 93, 111),
    }
}

fn commander_tax_for(
    snapshot: &RedactedTableSnapshot,
    owner: PlayerId,
    object_id: ObjectId,
) -> u32 {
    snapshot
        .seats
        .iter()
        .find(|s| s.player == owner)
        .and_then(|s| s.commander_tax.get(&object_id.0.to_string()).copied())
        .unwrap_or(0)
}

/// Converts a live session [`CardView`] into a reusable [`CardRenderModel`].
#[must_use]
pub fn to_render_model(
    card: &CardView,
    snapshot: &RedactedTableSnapshot,
    playable_aura: PlayableAura,
    in_command_zone: bool,
) -> CardRenderModel {
    let colors = collect_color_identity(card);
    let frame_style = pick_frame_style(card, &colors);
    let commander_tax = commander_tax_for(snapshot, card.owner, card.object_id);
    let keywords: Vec<String> = card
        .keywords
        .iter()
        .copied()
        .map(keyword_display_name)
        .map(str::to_owned)
        .collect();
    let oracle_text = synthesize_oracle_text(card, commander_tax);
    let mana_cost = if in_command_zone && commander_tax > 0 {
        format_mana_cost(&card.mana_cost.with_additional_generic(commander_tax))
    } else {
        format_mana_cost(&card.mana_cost)
    };
    let rarity = if card.commander_status == CommanderStatus::Commander {
        CardRarity::Mythic
    } else if card.kind == CardKind::Land {
        CardRarity::Common
    } else if card.mana_cost.mana_value() >= 4 {
        CardRarity::Rare
    } else {
        CardRarity::Uncommon
    };

    let counters = if card.plus_one_counters > 0 {
        vec![CounterBadge {
            kind: CounterKind::PlusOnePlusOne,
            count: card.plus_one_counters,
        }]
    } else {
        Vec::new()
    };

    let power_toughness = card.power_toughness.map(|(p, t)| {
        let base_p = p.saturating_sub(card.plus_one_counters as i32);
        let base_t = t.saturating_sub(card.plus_one_counters as i32);
        PowerToughnessState {
            base_power: base_p,
            base_toughness: base_t,
            current_power: p,
            current_toughness: t,
            damage_marked: card.marked_damage,
        }
    });

    let def_hash = fnv1a_64(card.card_def_id.0.as_bytes());
    let art_seed = fnv1a_64(card.name.as_bytes())
        ^ def_hash
        ^ card.object_id.0.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    let flavor_text = if card.commander_status == CommanderStatus::Commander {
        Some("Champion of the Astral Pod.".to_owned())
    } else {
        None
    };

    CardRenderModel {
        title: card.name.clone(),
        mana_cost,
        color_identity: colors,
        frame_style,
        hsr_path_accent: infer_path_accent(&card.name),
        typeline: format_typeline(card),
        rarity,
        set_code: "EFX".to_owned(),
        collector_number: format!("{:03}", (def_hash % 999).max(1)),
        oracle_text,
        flavor_text,
        power_toughness,
        planeswalker: None,
        saga_chapters: Vec::new(),
        keywords,
        counters,
        tapped: card.tapped,
        summoning_sick: card.summoning_sickness == SummoningSickness::Sick,
        playable_aura,
        foil_sheen: card.commander_status == CommanderStatus::Commander,
        token_cluster_count: 1,
        attachment_stack_count: 0,
        art_seed,
        target_tag: (card.commander_status == CommanderStatus::Commander)
            .then(|| "CMDR".to_owned()),
        seat_color: Some(seat_accent_color(card.controller.0)),
        copy_count: 1,
        legality: DecklistLegality::Legal,
    }
}

/// Renders rich inline-symbol oracle HTML/SVG for a [`CardRenderModel`].
#[must_use]
pub fn render_rich_oracle_html(model: &CardRenderModel) -> String {
    let palette = ColorblindPalette::Normal;
    let spans = tokenize_oracle_text(&model.oracle_text, palette);
    render_rich_text_html_svg(&spans, model.flavor_text.as_deref(), palette)
}

fn aura_from_glow(glow: Option<PlayabilityGlow>, _is_commander: bool) -> PlayableAura {
    match glow {
        Some(PlayabilityGlow::PlayLand) => PlayableAura::PlayLand,
        Some(PlayabilityGlow::CastSorceryMain) => PlayableAura::CastSorcery,
        Some(PlayabilityGlow::CastInstantPriority) => PlayableAura::CastInstant,
        Some(PlayabilityGlow::CastCommander) => PlayableAura::CommandZone,
        Some(PlayabilityGlow::Unplayable { .. }) | None => PlayableAura::None,
    }
}

fn build_turn_context(snapshot: &RedactedTableSnapshot) -> TurnContext {
    let human = snapshot.viewer;
    let human_seat = snapshot.seats.iter().find(|s| s.player == human);
    let land_drops_remaining = human_seat.map_or(0, |s| {
        u8::try_from(s.max_land_drops.saturating_sub(s.land_drops_used)).unwrap_or(0)
    });
    let available_life = human_seat.map_or(0, |s| u16::try_from(s.life.max(0)).unwrap_or(0));

    let is_main = matches!(snapshot.phase, Phase::PrecombatMain | Phase::PostcombatMain);
    let stack_empty = snapshot.stack_top_to_bottom.is_empty();
    let has_priority = snapshot.priority_player == Some(human);
    let timing_window = if snapshot.session_phase != SessionPhase::ActiveGame || !has_priority {
        TimingWindow::Locked
    } else if snapshot.active_player == human && is_main && stack_empty {
        TimingWindow::SorceryMainEmptyStack
    } else {
        TimingWindow::InstantPriority
    };

    let mana_sources = human_seat
        .map(|seat| {
            seat.battlefield
                .iter()
                .filter(|perm| !perm.mana_production.is_empty())
                .map(|perm| {
                    let kind = match (perm.kind, perm.mana_production.len()) {
                        (CardKind::Land, 1) => ManaSourceKind::BasicLand,
                        (CardKind::Land, 2) => ManaSourceKind::DualLand,
                        (CardKind::Land, _) => ManaSourceKind::TriOrRainbowLand,
                        (CardKind::Creature, _) => ManaSourceKind::CreatureDork,
                        _ => ManaSourceKind::ManaRock,
                    };
                    let status = if perm.tapped {
                        ManaSourceStatus::Tapped
                    } else if perm.kind == CardKind::Creature
                        && perm.summoning_sickness == SummoningSickness::Sick
                        && !perm.keywords.contains(&KeywordAbility::Haste)
                    {
                        ManaSourceStatus::SummoningSick
                    } else {
                        ManaSourceStatus::Ready
                    };
                    ManaSource {
                        source_id: perm.object_id.0.to_string(),
                        name: perm.name.clone(),
                        kind,
                        produced_colors: perm
                            .mana_production
                            .iter()
                            .copied()
                            .map(to_layout_color)
                            .collect(),
                        amount_per_tap: 1,
                        status,
                        utility: SourceUtilityFlag::ManaOnly,
                        life_cost_per_tap: 0,
                        tap_priority_override: None,
                    }
                })
                .collect()
        })
        .unwrap_or_default();

    TurnContext {
        timing_window,
        land_drops_remaining,
        available_life,
        mana_sources,
    }
}

fn to_hand_card_input(
    card: &CardView,
    snapshot: &RedactedTableSnapshot,
    in_command_zone: bool,
) -> HandCardInput {
    let timing = if card.kind == CardKind::Land {
        CastTiming::LandDrop
    } else if card.timing == SpellTiming::Instant || card.kind == CardKind::Instant {
        CastTiming::InstantSpeed
    } else {
        CastTiming::SorcerySpeed
    };

    let targeting = if card.target_requirement == TargetRequirement::None {
        TargetingRequirement::None
    } else {
        TargetingRequirement::RequiresTarget {
            has_legal_targets: true,
        }
    };

    let role = if in_command_zone || card.commander_status == CommanderStatus::Commander {
        let tax = commander_tax_for(snapshot, card.owner, card.object_id);
        CardRole::Commander {
            previous_casts: u8::try_from(tax / 2).unwrap_or(u8::MAX),
        }
    } else {
        CardRole::Regular
    };

    HandCardInput {
        card_id: card.object_id.0.to_string(),
        name: card.name.clone(),
        card_kind: to_layout_kind(card.kind),
        mana_cost: to_layout_mana_cost(&card.mana_cost),
        zone: if in_command_zone {
            HandOrCommandZone::CommandZone
        } else {
            HandOrCommandZone::Hand
        },
        timing,
        targeting,
        role,
    }
}

fn unplayable_to_rejection_code(reason: UnplayableReason) -> RejectionCode {
    match reason {
        UnplayableReason::NoPriority => RejectionCode::NotYourPriority,
        UnplayableReason::WrongTiming => RejectionCode::SorcerySpeedOnly,
        UnplayableReason::LandDropAlreadyUsed => RejectionCode::LandDropUsed,
        UnplayableReason::NotEnoughMana | UnplayableReason::CommanderTaxTooHigh => {
            RejectionCode::InsufficientMana
        }
        UnplayableReason::NoLegalTargets => RejectionCode::InvalidTargetHexproof,
    }
}

/// Computes the hover preview (playability glow + golden auto-tap land IDs + rejection tip)
/// for a card in hand or the command zone.
#[must_use]
pub fn compute_hover_preview(
    card: &CardView,
    snapshot: &RedactedTableSnapshot,
    in_command_zone: bool,
    explainer: &MechanicExplainer,
) -> HandHoverPreview {
    let ctx = build_turn_context(snapshot);
    let input = to_hand_card_input(card, snapshot, in_command_zone);
    let (glow, auto_tap_preview) = classify_card_playability(&input, &ctx);

    let auto_tap_object_ids = auto_tap_preview
        .as_ref()
        .map(|p| {
            p.sources_to_tap
                .iter()
                .filter_map(|s| s.source_id.parse::<u64>().ok().map(ObjectId))
                .collect()
        })
        .unwrap_or_default();

    let rejection = match glow {
        PlayabilityGlow::Unplayable { reason } => Some(explainer.explain_rejection(
            unplayable_to_rejection_code(reason),
            Some(reason.explanation()),
        )),
        _ => None,
    };

    let commander_tax = commander_tax_for(snapshot, card.owner, card.object_id);
    let oracle_text = synthesize_oracle_text(card, commander_tax);
    let keyword_inspector = BrowserKeywordInspectorView::from_card_text(&card.name, &oracle_text);

    HandHoverPreview {
        card_id: card.object_id,
        card_name: card.name.clone(),
        glow,
        auto_tap_preview,
        auto_tap_object_ids,
        rejection,
        keyword_inspector,
    }
}

/// Builds a [`RenderedCardView`] for any card at the specified LOD.
#[must_use]
pub fn build_rendered_card_view(
    card: &CardView,
    snapshot: &RedactedTableSnapshot,
    lod: CardRenderLod,
    in_command_zone: bool,
    explainer: &MechanicExplainer,
    depth: ExplainDepth,
    glow: Option<PlayabilityGlow>,
) -> RenderedCardView {
    let aura = aura_from_glow(glow, in_command_zone);
    let render_model = to_render_model(card, snapshot, aura, in_command_zone);
    let svg = render_card_svg(&render_model, lod);
    let rich_oracle_html = render_rich_oracle_html(&render_model);
    let kw_refs: Vec<&str> = render_model.keywords.iter().map(String::as_str).collect();
    let explain = explainer.explain_card_keywords(
        &render_model.title,
        &kw_refs,
        &render_model.oracle_text,
        depth,
    );

    RenderedCardView {
        object_id: card.object_id,
        render_model,
        lod,
        svg,
        rich_oracle_html,
        explain,
        playability_glow: glow,
    }
}

/// Builds the full tabletop visual collections for hand, command zone, battlefield, and active hover preview.
#[must_use]
pub fn build_tabletop_visuals(
    snapshot: &RedactedTableSnapshot,
    explainer: &MechanicExplainer,
    depth: ExplainDepth,
    hovered_card_id: Option<ObjectId>,
) -> (
    Vec<RenderedCardView>,
    Vec<RenderedCardView>,
    BTreeMap<String, RenderedCardView>,
    Option<HandHoverPreview>,
) {
    let ctx = build_turn_context(snapshot);
    let human_seat = snapshot.seats.iter().find(|s| s.player == snapshot.viewer);

    let mut hand_cards = Vec::with_capacity(snapshot.viewer_hand.len());
    let mut hover_preview: Option<HandHoverPreview> = None;

    for card in &snapshot.viewer_hand {
        let input = to_hand_card_input(card, snapshot, false);
        let (glow, _) = classify_card_playability(&input, &ctx);
        if hovered_card_id == Some(card.object_id) {
            hover_preview = Some(compute_hover_preview(card, snapshot, false, explainer));
        }
        hand_cards.push(build_rendered_card_view(
            card,
            snapshot,
            CardRenderLod::HandCard,
            false,
            explainer,
            depth,
            Some(glow),
        ));
    }

    let mut commander_cards = Vec::new();
    if let Some(seat) = human_seat {
        for card in &seat.command_zone {
            let input = to_hand_card_input(card, snapshot, true);
            let (glow, _) = classify_card_playability(&input, &ctx);
            if hovered_card_id == Some(card.object_id) {
                hover_preview = Some(compute_hover_preview(card, snapshot, true, explainer));
            }
            commander_cards.push(build_rendered_card_view(
                card,
                snapshot,
                CardRenderLod::HandCard,
                true,
                explainer,
                depth,
                Some(glow),
            ));
        }
    }

    let mut battlefield_cards = BTreeMap::new();
    for seat in &snapshot.seats {
        for perm in &seat.battlefield {
            let view = build_rendered_card_view(
                perm,
                snapshot,
                CardRenderLod::BattlefieldPermanent,
                false,
                explainer,
                depth,
                None,
            );
            battlefield_cards.insert(perm.object_id.0.to_string(), view);
        }
    }

    (
        hand_cards,
        commander_cards,
        battlefield_cards,
        hover_preview,
    )
}

/// Searches all visible zones in `snapshot` for `card_id`, returning the card and its zone label.
#[must_use]
pub fn find_visible_card(
    snapshot: &RedactedTableSnapshot,
    card_id: ObjectId,
) -> Option<(&CardView, &'static str)> {
    if let Some(card) = snapshot.viewer_hand.iter().find(|c| c.object_id == card_id) {
        return Some((card, "hand"));
    }
    for seat in &snapshot.seats {
        if let Some(card) = seat.command_zone.iter().find(|c| c.object_id == card_id) {
            return Some((card, "command_zone"));
        }
        if let Some(card) = seat.battlefield.iter().find(|c| c.object_id == card_id) {
            return Some((card, "battlefield"));
        }
        if let Some(card) = seat.graveyard.iter().find(|c| c.object_id == card_id) {
            return Some((card, "graveyard"));
        }
    }
    if let Some(card) = snapshot.exile_zone.iter().find(|c| c.object_id == card_id) {
        return Some((card, "exile"));
    }
    None
}

/// Builds a zoomed [`InspectedCardView`] at [`CardRenderLod::FullInspect`] for a visible card.
#[must_use]
pub fn build_inspected_card_view(
    snapshot: &RedactedTableSnapshot,
    card_id: ObjectId,
    explainer: &MechanicExplainer,
    depth: ExplainDepth,
) -> Option<InspectedCardView> {
    let (card, zone) = find_visible_card(snapshot, card_id)?;
    let in_cmd = zone == "command_zone";
    let in_hand_or_cmd = zone == "hand" || in_cmd;
    let hover_preview =
        in_hand_or_cmd.then(|| compute_hover_preview(card, snapshot, in_cmd, explainer));
    let aura = aura_from_glow(hover_preview.as_ref().map(|p| p.glow), in_cmd);
    let mut render_model = to_render_model(card, snapshot, aura, in_cmd);
    render_model.art_seed ^= 0x0f0f_a5a5_5a5a_f0f0;
    let svg_inspect = render_card_svg(&render_model, CardRenderLod::FullInspect);
    let rich_oracle_html = render_rich_oracle_html(&render_model);
    let kw_refs: Vec<&str> = render_model.keywords.iter().map(String::as_str).collect();
    let explain = explainer.explain_card_keywords(
        &render_model.title,
        &kw_refs,
        &render_model.oracle_text,
        depth,
    );

    let keyword_inspector =
        BrowserKeywordInspectorView::from_card_text(&render_model.title, &render_model.oracle_text);

    Some(InspectedCardView {
        object_id: card.object_id,
        zone: zone.to_owned(),
        render_model,
        svg_inspect,
        rich_oracle_html,
        explain,
        hover_preview,
        keyword_inspector,
    })
}

/// Maps a rules engine or validation error message into a canonical [`RejectionCode`].
#[must_use]
pub fn classify_rejection_from_error(message: &str) -> Option<RejectionCode> {
    let lower = message.to_ascii_lowercase();
    if lower.contains("land drop")
        || lower.contains("already played a land")
        || lower.contains("305.2")
    {
        Some(RejectionCode::LandDropUsed)
    } else if lower.contains("sorcery speed")
        || lower.contains("main phase")
        || lower.contains("stack is not empty")
        || lower.contains("empty stack")
        || lower.contains("307.1")
    {
        Some(RejectionCode::SorcerySpeedOnly)
    } else if lower.contains("priority")
        || lower.contains("not your turn")
        || lower.contains("117.1")
    {
        Some(RejectionCode::NotYourPriority)
    } else if lower.contains("insufficient mana")
        || lower.contains("not enough mana")
        || lower.contains("cannot pay")
        || lower.contains("commander tax")
        || lower.contains("601.2f")
    {
        Some(RejectionCode::InsufficientMana)
    } else if lower.contains("summoning sick") || lower.contains("302.6") {
        Some(RejectionCode::SummoningSickness)
    } else if lower.contains("color identity") || lower.contains("903.4") {
        Some(RejectionCode::ColorIdentityViolation)
    } else if lower.contains("banned") || lower.contains("ban list") {
        Some(RejectionCode::BannedInFormat)
    } else if lower.contains("duplicate") || lower.contains("singleton") || lower.contains("903.5")
    {
        Some(RejectionCode::DuplicateCopyViolation)
    } else if lower.contains("hexproof") || lower.contains("shroud") {
        Some(RejectionCode::InvalidTargetHexproof)
    } else if lower.contains("ward") {
        Some(RejectionCode::WardCostUnpaid)
    } else if lower.contains("menace") {
        Some(RejectionCode::MenaceNeedsTwoBlockers)
    } else if lower.contains("flying") || lower.contains("reach") {
        Some(RejectionCode::CantBlockFlying)
    } else if lower.contains("rule-0") || lower.contains("admin") {
        Some(RejectionCode::Rule0AdminRequired)
    } else if lower.contains("betrayal") {
        Some(RejectionCode::Turn1BetrayalBlocked)
    } else {
        None
    }
}

/// Returns a plain-English [`RejectionExplanation`] coach tip with CR citation for any rejected action.
#[must_use]
pub fn explain_error_message(
    explainer: &MechanicExplainer,
    message: &str,
) -> Option<RejectionExplanation> {
    let code = classify_rejection_from_error(message)?;
    Some(explainer.explain_rejection(code, Some(message)))
}
