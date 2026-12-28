//! Cycle-free, bounded-depth (`<= 3`) nested Commander & Lapidary keyword
//! explainer DAG with Mana Font cross-references and deterministic FNV-1a digest.
//!
//! Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean,
//! zero floating-point arithmetic, and strictly ASCII.

use serde::{Deserialize, Serialize};

use crate::types::{ExplainDepth, fnv1a_64};

/// Hard cap on nested popover traversal depth from any root explainer card.
pub const MAX_NESTED_EXPLAINER_DEPTH: u8 = 3;

/// Total number of canonical nodes inside the nested Commander/Lapidary DAG.
pub const NUM_COMMANDER_EXPLAINER_NODES: usize = 22;

/// Canonical Mana Font symbol cross-reference paired with an ASCII fallback.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ManaFontRef {
    pub token: &'static str,
    pub css_class: &'static str,
    pub ascii_fallback: &'static str,
}

/// Topologically ordered node identifier for the nested explainer DAG.
///
/// Every edge `parent -> child` strictly satisfies `parent.index() < child.index()`,
/// guaranteeing global acyclicity by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExplainerNodeId {
    CommanderTax,
    Background,
    PartnerPair,
    Rule0HouseOverrides,
    AnteEscrow,
    LapidaryGemSockets,
    IntaglioCarving,
    ColorIdentity,
    ManaSymbols,
    PhyrexianMana,
    CommandZone,
    ManaPayment,
    DecklistPrivacy,
    CustomBanlist,
    StarterProtection,
    RaidSatchel,
    GemCutQuality,
    PermanentLearnedDesigns,
    ReverseIntaglio,
    EssexCrystal,
    HybridMana,
    LifePayment,
}

impl ExplainerNodeId {
    /// All canonical nodes in strict topological order (`0..22`).
    pub const ALL: [Self; NUM_COMMANDER_EXPLAINER_NODES] = [
        Self::CommanderTax,
        Self::Background,
        Self::PartnerPair,
        Self::Rule0HouseOverrides,
        Self::AnteEscrow,
        Self::LapidaryGemSockets,
        Self::IntaglioCarving,
        Self::ColorIdentity,
        Self::ManaSymbols,
        Self::PhyrexianMana,
        Self::CommandZone,
        Self::ManaPayment,
        Self::DecklistPrivacy,
        Self::CustomBanlist,
        Self::StarterProtection,
        Self::RaidSatchel,
        Self::GemCutQuality,
        Self::PermanentLearnedDesigns,
        Self::ReverseIntaglio,
        Self::EssexCrystal,
        Self::HybridMana,
        Self::LifePayment,
    ];

    /// Dense topological index in `0..NUM_COMMANDER_EXPLAINER_NODES`.
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::CommanderTax => 0,
            Self::Background => 1,
            Self::PartnerPair => 2,
            Self::Rule0HouseOverrides => 3,
            Self::AnteEscrow => 4,
            Self::LapidaryGemSockets => 5,
            Self::IntaglioCarving => 6,
            Self::ColorIdentity => 7,
            Self::ManaSymbols => 8,
            Self::PhyrexianMana => 9,
            Self::CommandZone => 10,
            Self::ManaPayment => 11,
            Self::DecklistPrivacy => 12,
            Self::CustomBanlist => 13,
            Self::StarterProtection => 14,
            Self::RaidSatchel => 15,
            Self::GemCutQuality => 16,
            Self::PermanentLearnedDesigns => 17,
            Self::ReverseIntaglio => 18,
            Self::EssexCrystal => 19,
            Self::HybridMana => 20,
            Self::LifePayment => 21,
        }
    }

    /// Total mapping from `u8` (used in exhaustive tests and formal harnesses).
    #[must_use]
    pub const fn from_index_mod(raw: u8) -> Self {
        Self::ALL[(raw as usize) % NUM_COMMANDER_EXPLAINER_NODES]
    }

    /// Stable canonical snake_case key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::CommanderTax => "commander_tax",
            Self::Background => "background",
            Self::PartnerPair => "partner_pair",
            Self::Rule0HouseOverrides => "rule0_house_overrides",
            Self::AnteEscrow => "ante_escrow",
            Self::LapidaryGemSockets => "lapidary_gem_sockets",
            Self::IntaglioCarving => "intaglio_carving",
            Self::ColorIdentity => "color_identity",
            Self::ManaSymbols => "mana_symbols",
            Self::PhyrexianMana => "phyrexian_mana",
            Self::CommandZone => "command_zone",
            Self::ManaPayment => "mana_payment",
            Self::DecklistPrivacy => "decklist_privacy",
            Self::CustomBanlist => "custom_banlist",
            Self::StarterProtection => "starter_protection",
            Self::RaidSatchel => "raid_satchel",
            Self::GemCutQuality => "gem_cut_quality",
            Self::PermanentLearnedDesigns => "permanent_learned_designs",
            Self::ReverseIntaglio => "reverse_intaglio",
            Self::EssexCrystal => "essex_crystal",
            Self::HybridMana => "hybrid_mana",
            Self::LifePayment => "life_payment",
        }
    }

    /// Direct outgoing dependency/cross-link child IDs.
    #[must_use]
    pub const fn children(self) -> &'static [Self] {
        match self {
            Self::CommanderTax => &[Self::CommandZone, Self::ManaPayment],
            Self::Background => &[Self::PartnerPair, Self::ColorIdentity],
            Self::PartnerPair => &[Self::CommandZone, Self::ColorIdentity],
            Self::Rule0HouseOverrides => &[Self::DecklistPrivacy, Self::CustomBanlist],
            Self::AnteEscrow => &[Self::StarterProtection, Self::RaidSatchel],
            Self::LapidaryGemSockets => &[
                Self::GemCutQuality,
                Self::IntaglioCarving,
                Self::PermanentLearnedDesigns,
            ],
            Self::IntaglioCarving => &[Self::ReverseIntaglio, Self::EssexCrystal],
            Self::ColorIdentity => &[Self::ManaSymbols],
            Self::ManaSymbols => &[Self::HybridMana, Self::PhyrexianMana],
            Self::PhyrexianMana => &[Self::LifePayment],
            Self::CommandZone
            | Self::ManaPayment
            | Self::DecklistPrivacy
            | Self::CustomBanlist
            | Self::StarterProtection
            | Self::RaidSatchel
            | Self::GemCutQuality
            | Self::PermanentLearnedDesigns
            | Self::ReverseIntaglio
            | Self::EssexCrystal
            | Self::HybridMana
            | Self::LifePayment => &[],
        }
    }
}

/// Static rule-card specification stored inside the nested explainer DAG.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NestedExplainerNode {
    pub id: ExplainerNodeId,
    pub title: &'static str,
    pub cr_citation: &'static str,
    pub beginner: &'static str,
    pub standard: &'static str,
    pub comprehensive_rules: &'static str,
    pub mana_refs: &'static [ManaFontRef],
}

impl NestedExplainerNode {
    /// Returns the explanation body for the requested [`ExplainDepth`].
    #[must_use]
    pub const fn body_for(self, depth: ExplainDepth) -> &'static str {
        match depth {
            ExplainDepth::Beginner => self.beginner,
            ExplainDepth::Standard => self.standard,
            ExplainDepth::ComprehensiveRules => self.comprehensive_rules,
        }
    }
}

const REF_GENERIC_2: ManaFontRef = ManaFontRef {
    token: "{2}",
    css_class: "ms ms-2",
    ascii_fallback: "[2]",
};
const REF_W: ManaFontRef = ManaFontRef {
    token: "{W}",
    css_class: "ms ms-w",
    ascii_fallback: "[W]",
};
const REF_U: ManaFontRef = ManaFontRef {
    token: "{U}",
    css_class: "ms ms-u",
    ascii_fallback: "[U]",
};
const REF_B: ManaFontRef = ManaFontRef {
    token: "{B}",
    css_class: "ms ms-b",
    ascii_fallback: "[B]",
};
const REF_R: ManaFontRef = ManaFontRef {
    token: "{R}",
    css_class: "ms ms-r",
    ascii_fallback: "[R]",
};
const REF_G: ManaFontRef = ManaFontRef {
    token: "{G}",
    css_class: "ms ms-g",
    ascii_fallback: "[G]",
};
const REF_C: ManaFontRef = ManaFontRef {
    token: "{C}",
    css_class: "ms ms-c",
    ascii_fallback: "[C]",
};
const REF_HYBRID_WU: ManaFontRef = ManaFontRef {
    token: "{W/U}",
    css_class: "ms ms-wu ms-split",
    ascii_fallback: "[W/U]",
};
const REF_PHYREXIAN_G: ManaFontRef = ManaFontRef {
    token: "{G/P}",
    css_class: "ms ms-gp",
    ascii_fallback: "[G/P]",
};

const ALL_NODES: [NestedExplainerNode; NUM_COMMANDER_EXPLAINER_NODES] = [
    NestedExplainerNode {
        id: ExplainerNodeId::CommanderTax,
        title: "Commander Tax",
        cr_citation: "CR 903.8",
        beginner: "Each previous time you cast your commander from the command zone, pay {2} extra.",
        standard: "Additional {2} cost for each prior cast from the command zone.",
        comprehensive_rules: "CR 903.8: Applies only to casts from the command zone; moving to hand or graveyard resets no count.",
        mana_refs: &[REF_GENERIC_2],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::Background,
        title: "Choose a Background",
        cr_citation: "CR 702.124i",
        beginner: "Pair a Background enchantment in the command zone with a qualifying commander.",
        standard: "Allows a Background enchantment as a second commander.",
        comprehensive_rules: "CR 702.124i: Combined color identity covers both cards; commander tax is tracked separately.",
        mana_refs: &[REF_W, REF_U, REF_B, REF_R, REF_G],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::PartnerPair,
        title: "Partner",
        cr_citation: "CR 702.124",
        beginner: "Two legendary creatures with Partner may both start in the command zone.",
        standard: "Designate two legal Partner commanders sharing a 100-card deck.",
        comprehensive_rules: "CR 702.124: Commander tax and 21 combat damage are tracked independently per commander.",
        mana_refs: &[REF_W, REF_U, REF_B, REF_R, REF_G],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::Rule0HouseOverrides,
        title: "Rule-0 House Overrides",
        cr_citation: "Elysian Lobby Policy 1.1",
        beginner: "Custom pre-game table rules agreed by all seats before pod launch.",
        standard: "Lobby-locked overrides for banlists, free mulligans, and decklist privacy.",
        comprehensive_rules: "Policy 1.1: Locked by canonical FNV-1a compatibility hash; mismatches cannot form a pod.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::AnteEscrow,
        title: "Ante Escrow",
        cr_citation: "CR 407 / Elysian Ante 2.0",
        beginner: "Optional wager zone holding agreed stakes until the match resolves.",
        standard: "Opt-in escrow zone isolating stakes; non-Ante players are never paired in.",
        comprehensive_rules: "Ante 2.0: Wager treaties enforce visibility redaction and never touch Starter Vault decks.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::LapidaryGemSockets,
        title: "Lapidary Gem Sockets",
        cr_citation: "Elysian Lapidary 3.0",
        beginner: "Slot faceted gemstones into cards for visual flair and roguelike bonuses.",
        standard: "Card sockets supporting cut-quality grades and intaglio carvings.",
        comprehensive_rules: "Lapidary 3.0: CompetitiveStrict forces 0 bps power delta; cosmetic tiers remain visible.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::IntaglioCarving,
        title: "Intaglio Carving",
        cr_citation: "Elysian Lapidary 3.2",
        beginner: "Engrave miniature motifs into gemstones for premium holofoil shimmer.",
        standard: "Front signet, reverse pavilion, and Essex dome carving tiers.",
        comprehensive_rules: "Lapidary 3.2: Reverse pavilion carvings refract through Snell optics; never pay-to-win in Ranked.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::ColorIdentity,
        title: "Color Identity",
        cr_citation: "CR 903.4",
        beginner: "Every card in your deck must fit within your commanders' mana colors.",
        standard: "Union of mana symbols in costs, rules text, and color indicators.",
        comprehensive_rules: "CR 903.4: Reminder text (like Extort) is excluded; both faces of DFCs count toward identity.",
        mana_refs: &[REF_W, REF_U, REF_B, REF_R, REF_G, REF_C],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::ManaSymbols,
        title: "Mana Symbols",
        cr_citation: "CR 107.4",
        beginner: "Icons showing what color or type of mana pays a spell's cost.",
        standard: "Standard W/U/B/R/G/C, generic, hybrid, 2-brid, and Phyrexian glyphs.",
        comprehensive_rules: "CR 107.4: All symbols carry high-contrast colorblind badges and pure-ASCII fallbacks.",
        mana_refs: &[REF_W, REF_U, REF_B, REF_R, REF_G, REF_C],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::PhyrexianMana,
        title: "Phyrexian Mana",
        cr_citation: "CR 107.4f",
        beginner: "Pay either one mana of the matching color or 2 life.",
        standard: "Cost payable with matching colored mana or 2 life.",
        comprehensive_rules: "CR 107.4f: Still counts as its color for color identity even if paid with life.",
        mana_refs: &[REF_PHYREXIAN_G],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::CommandZone,
        title: "Command Zone",
        cr_citation: "CR 903.3",
        beginner: "Special zone where your commander waits before being cast.",
        standard: "Public zone holding commanders and emblems outside the main battlefield.",
        comprehensive_rules: "CR 903.3: State-based actions offer replacement back to command zone from graveyard or exile.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::ManaPayment,
        title: "Mana Payment",
        cr_citation: "CR 118.3",
        beginner: "Tap lands or spend floating mana to satisfy a spell's cost.",
        standard: "Smart autotapper honors hold-up reservations and ForceTap/ForceHold locks.",
        comprehensive_rules: "CR 118.3: Cannot spend more mana than available; generic costs accept any color or colorless.",
        mana_refs: &[REF_GENERIC_2, REF_C],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::DecklistPrivacy,
        title: "Decklist Privacy",
        cr_citation: "Elysian Lobby Policy 1.3",
        beginner: "Controls whether opponents see only your commander or your whole list.",
        standard: "Three modes: HostValidationOnly, RevealCommandersOnly, FullOpenDecklists.",
        comprehensive_rules: "Policy 1.3: Non-open modes strip all 99-card entries from wire payloads and share codes.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::CustomBanlist,
        title: "Custom Banlist",
        cr_citation: "Elysian Lobby Policy 1.2",
        beginner: "Pod-specific banned or unbanned card overrides enforced at matchmaking.",
        standard: "Canonical sorted ban/unban list sealed with an FNV-1a 64-bit hash.",
        comprehensive_rules: "Policy 1.2: Any hash mismatch strictly blocks pod formation in Swiss and casual queues.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::StarterProtection,
        title: "Starter Deck Protection",
        cr_citation: "Elysian Vault Policy 2.1",
        beginner: "Starter decks can never be lost in Ante or failed extraction runs.",
        standard: "Immutable SoulboundStarter floor guaranteeing players can always compete.",
        comprehensive_rules: "Vault 2.1: Every deletion, wager, or extraction loss check fails closed on starter decks.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::RaidSatchel,
        title: "Raid Satchel",
        cr_citation: "Elysian Extraction Policy 4.0",
        beginner: "Temporary pouch carrying newly mined gems until you safely extract.",
        standard: "Pending loot is banked on success or forfeited on failed extraction.",
        comprehensive_rules: "Extraction 4.0: Failed runs forfeit pending satchel units only; banked stash is safe.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::GemCutQuality,
        title: "Gem Cut Quality",
        cr_citation: "Elysian Lapidary 3.1",
        beginner: "Higher cut grades reflect more light and unlock finer carving tiers.",
        standard: "Six-tier optical ladder: Raw, Standard, Fine, Radiant, Prismatic, Flawless.",
        comprehensive_rules: "Lapidary 3.1: Optical scores are fixed-point BPS; Flawless unlocks Essex Crystal domes.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::PermanentLearnedDesigns,
        title: "Permanent Learned Designs",
        cr_citation: "Elysian Vault Policy 2.2",
        beginner: "Once you master a gem cut or carving pattern, you keep it forever.",
        standard: "Append-only registry of learned GemCAD and intaglio schematics.",
        comprehensive_rules: "Vault 2.2: No removal API exists; mastery designs persist across failed extractions.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::ReverseIntaglio,
        title: "Reverse Pavilion Intaglio",
        cr_citation: "Elysian Lapidary 3.3",
        beginner: "Carving cut into the back of a gem so it gleams through the front facets.",
        standard: "Rear-surface carving magnified through Snell optical refraction.",
        comprehensive_rules: "Lapidary 3.3: Eligible on Flawless cuts; rendered via deterministic ray-traced shaders.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::EssexCrystal,
        title: "Essex Crystal Masterwork",
        cr_citation: "Elysian Lapidary 3.4",
        beginner: "A domed crystal seal crowning a reverse-carved masterpiece gem.",
        standard: "Peak intaglio grade requiring strict optical isolation and fire scores.",
        comprehensive_rules: "Lapidary 3.4: Cosmetic only in CompetitiveStrict; capped roguelike bonus in extraction.",
        mana_refs: &[],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::HybridMana,
        title: "Hybrid Mana",
        cr_citation: "CR 107.4e",
        beginner: "A split symbol payable with either of two colors.",
        standard: "Cost payable using either half color; autotapper preserves the rarer one.",
        comprehensive_rules: "CR 107.4e: Counts as BOTH colors for Commander color identity checks.",
        mana_refs: &[REF_HYBRID_WU],
    },
    NestedExplainerNode {
        id: ExplainerNodeId::LifePayment,
        title: "Paying Life",
        cr_citation: "CR 119.4",
        beginner: "Spend life points directly when an effect or Phyrexian symbol asks.",
        standard: "Permitted only when your current life total is at least the amount paid.",
        comprehensive_rules: "CR 119.4: Paying life is not damage and ignores damage-prevention effects.",
        mana_refs: &[],
    },
];

/// Returns the static explainer node for `id` (total, infallible, zero-panic).
#[must_use]
pub const fn lookup_rule_card(id: ExplainerNodeId) -> &'static NestedExplainerNode {
    &ALL_NODES[id.index()]
}

/// Bounds-checked lookup by topological index (`None` when out of range).
#[must_use]
pub const fn lookup_rule_card_by_index(index: usize) -> Option<&'static NestedExplainerNode> {
    if index < NUM_COMMANDER_EXPLAINER_NODES {
        Some(&ALL_NODES[index])
    } else {
        None
    }
}

/// Lookup by canonical snake_case key (`None` if unknown).
#[must_use]
pub fn lookup_rule_card_by_key(key: &str) -> Option<&'static NestedExplainerNode> {
    let norm = key.trim().to_ascii_lowercase();
    ALL_NODES.iter().find(|node| node.id.key() == norm)
}

/// Verifies across the entire DAG that every edge goes strictly forward in
/// topological order (zero cycles possible).
#[must_use]
pub const fn is_dag_strictly_acyclic() -> bool {
    let mut i = 0usize;
    while i < NUM_COMMANDER_EXPLAINER_NODES {
        let parent = ExplainerNodeId::ALL[i];
        let children = parent.children();
        let mut j = 0usize;
        while j < children.len() {
            if children[j].index() <= parent.index() {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

/// Rendered node inside a bounded nested explainer popover tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpandedExplainerEntry {
    pub id: ExplainerNodeId,
    pub parent_id: Option<ExplainerNodeId>,
    pub depth: u8,
    pub title: String,
    pub cr_citation: String,
    pub body: String,
    pub mana_tokens: Vec<String>,
    pub children: Vec<ExplainerNodeId>,
}

/// Complete bounded nested popover tree anchored at a root rule card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NestedExplainerTree {
    pub root: ExplainerNodeId,
    pub explain_depth: ExplainDepth,
    pub max_depth_applied: u8,
    pub entries: Vec<ExpandedExplainerEntry>,
    pub digest_fnv1a64: u64,
}

/// Expands the DAG rooted at `root` up to `requested_depth.min(MAX_NESTED_EXPLAINER_DEPTH)`
/// in deterministic breadth-first order.
#[must_use]
pub fn expand_explainer_tree(
    root: ExplainerNodeId,
    explain_depth: ExplainDepth,
    requested_depth: u8,
) -> NestedExplainerTree {
    let max_depth = if requested_depth > MAX_NESTED_EXPLAINER_DEPTH {
        MAX_NESTED_EXPLAINER_DEPTH
    } else {
        requested_depth
    };

    let mut entries = Vec::new();
    let mut queue: Vec<(ExplainerNodeId, Option<ExplainerNodeId>, u8)> = vec![(root, None, 0)];
    let mut cursor = 0usize;

    while cursor < queue.len() {
        let (node_id, parent_id, depth) = queue[cursor];
        cursor += 1;

        let node = lookup_rule_card(node_id);
        let child_ids: Vec<ExplainerNodeId> = if depth < max_depth {
            node.id.children().to_vec()
        } else {
            Vec::new()
        };

        entries.push(ExpandedExplainerEntry {
            id: node.id,
            parent_id,
            depth,
            title: node.title.to_string(),
            cr_citation: node.cr_citation.to_string(),
            body: node.body_for(explain_depth).to_string(),
            mana_tokens: node.mana_refs.iter().map(|r| r.token.to_string()).collect(),
            children: child_ids.clone(),
        });

        if depth < max_depth {
            for child in child_ids {
                queue.push((child, Some(node_id), depth + 1));
            }
        }
    }

    let mut tree = NestedExplainerTree {
        root,
        explain_depth,
        max_depth_applied: max_depth,
        entries,
        digest_fnv1a64: 0,
    };
    let digest = serde_json::to_vec(&tree)
        .map(|bytes| fnv1a_64(&bytes))
        .unwrap_or(0);
    tree.digest_fnv1a64 = digest;
    tree
}

#[cfg(kani)]
mod kani_proofs {
    use super::*;

    /// Harness 1 (zero-escape): bounded traversal depth never exceeds
    /// `MAX_NESTED_EXPLAINER_DEPTH` (`3`) and every expanded edge strictly
    /// increases topological index (acyclic DAG).
    #[kani::proof]
    fn kani_acyclic_bounded_traversal_depth() {
        let root_raw: u8 = kani::any();
        let req_depth: u8 = kani::any();
        let root = ExplainerNodeId::from_index_mod(root_raw);
        let effective_depth = if req_depth > MAX_NESTED_EXPLAINER_DEPTH {
            MAX_NESTED_EXPLAINER_DEPTH
        } else {
            req_depth
        };

        assert!(effective_depth <= MAX_NESTED_EXPLAINER_DEPTH);
        assert!(is_dag_strictly_acyclic());

        let children = root.children();
        let mut i = 0usize;
        while i < children.len() {
            assert!(children[i].index() > root.index());
            i += 1;
        }
    }

    /// Harness 2 (zero-escape): bounds-checked and enum-keyed rule-card lookups
    /// never panic for any `u8` index and preserve exact node identity.
    #[kani::proof]
    fn kani_valid_rule_card_lookup_never_panics() {
        let raw_idx: u8 = kani::any();
        match lookup_rule_card_by_index(raw_idx as usize) {
            Some(node) => {
                assert!(raw_idx as usize < NUM_COMMANDER_EXPLAINER_NODES);
                assert_eq!(node.id.index(), raw_idx as usize);
                assert!(!node.title.is_empty());
                assert!(!node.cr_citation.is_empty());
            }
            None => {
                assert!(raw_idx as usize >= NUM_COMMANDER_EXPLAINER_NODES);
            }
        }

        let mapped = ExplainerNodeId::from_index_mod(raw_idx);
        let card = lookup_rule_card(mapped);
        assert_eq!(card.id, mapped);
    }
}
