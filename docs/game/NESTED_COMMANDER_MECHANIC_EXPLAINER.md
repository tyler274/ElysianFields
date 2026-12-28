# Nested Commander & Lapidary Keyword Explainer DAG

Module: `crates/ef-mechanic-explainer/src/nested_commander_explainer.rs`

Pure-Rust, `#![forbid(unsafe_code)]`, `wasm32-unknown-unknown`-clean, pure-integer, and strictly ASCII. Zero new crate dependencies added.

## 1. Acyclic DAG Design

`ExplainerNodeId` enumerates 22 canonical rules cards in strict topological order (`0..22`). Every outgoing edge `parent -> child` strictly satisfies `parent.index() < child.index()`, guaranteeing acyclicity by construction (`is_dag_strictly_acyclic() == true`).

Covered domains:
- **Commander Core**: `CommanderTax`, `CommandZone`, `ColorIdentity`, `PartnerPair`, `Background`, `ManaPayment`.
- **Mana Font Cross-References**: `ManaSymbols`, `HybridMana`, `PhyrexianMana`, `LifePayment` (each node carries `ManaFontRef` entries pairing glyph token, CSS class, and ASCII fallback).
- **Ante & Vault Protection**: `AnteEscrow`, `StarterProtection`, `RaidSatchel`, `PermanentLearnedDesigns`.
- **Lapidary Gem System**: `LapidaryGemSockets`, `GemCutQuality`, `IntaglioCarving`, `ReverseIntaglio`, `EssexCrystal`.
- **Rule-0 & Lobby Policy**: `Rule0HouseOverrides`, `DecklistPrivacy`, `CustomBanlist`.

## 2. Bounded Popover Expansion & Deterministic Digest

`expand_explainer_tree(root, explain_depth, requested_depth)` clamps `requested_depth` to `MAX_NESTED_EXPLAINER_DEPTH` (`3`), expands deterministically in breadth-first order, supports all three `ExplainDepth` tiers (`Beginner`, `Standard`, `ComprehensiveRules`), and seals `digest_fnv1a64` using `ef_core::digest::fnv1a_64`.

## 3. Formal Kani Harnesses (Zero Escape)

Located in `kani_proofs` inside `nested_commander_explainer.rs` (no assumption escapes):

1. `kani_acyclic_bounded_traversal_depth`: proves bounded traversal depth is always `<= MAX_NESTED_EXPLAINER_DEPTH` (`3`) and every edge strictly increases topological index.
2. `kani_valid_rule_card_lookup_never_panics`: proves bounds-checked and enum-keyed rule-card lookups never panic for any `u8` index and preserve exact node identity.
