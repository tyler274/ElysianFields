# Mana Glyph & Keyword Reminder Explainer

Module: `crates/ef-card-assets/src/mana_glyph_and_keyword_explainer.rs`

Deterministic, pure-integer, zero-float, zero-`unsafe`, `wasm32`-clean mana
glyph descriptors and bounded keyword reminder lookups.

## Deliverables

1. **Accessible Mana-Font Mapping**: Covers `{W}`, `{U}`, `{B}`, `{R}`, `{G}`,
   `{C}`, `{X}`, `{T}`, `{Q}`, `{S}`, `{P}`, and generic `{0}`..`{20}` with
   unique PUA codepoints, ARIA labels, and colorblind-safe shape labels.
2. **Bounded Keyword Glossary (`16` entries)**: Covers core MTG (`Flying`,
   `Vigilance`, `Lifelink`, `Deathtouch`, `Trample`, `Haste`, `Hexproof`,
   `Ward`, `Flash`, `First Strike`), Commander (`Commander Tax`, `Goad`,
   `Monarch`), and HSR set mechanics (`Break`, `Follow-Up`, `Elation`), strictly
   capped at `MAX_EXPLAINED_KEYWORDS = 8`.
3. **Deterministic Digest**: Reuses `crate::fnv1a_64` for both mana strips and
   combined explainer bundles.

## Formal Proof Harnesses

- `proof_generic_mana_glyph_bounded_and_exact_pua` (zero escape primitives)
- `proof_bounded_keyword_cap_never_exceeds_max` (zero escape primitives)
