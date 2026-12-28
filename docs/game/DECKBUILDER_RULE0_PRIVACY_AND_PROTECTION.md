# Deckbuilder Rule-0 Privacy Badges, Starter Protection, and CI Conflict UX

Pure-ASCII specification for
`crates/ef-arena-deckbuilder-ui/src/rule0_privacy_and_protection_badges.rs`.
The crate enforces `#![forbid(unsafe_code)]`, runs with default zero-Bevy
features, reuses `ef_mtg_deckbuilder::DecklistVisibility` and `ef-core` FNV-1a
digests, and compiles cleanly for `wasm32-unknown-unknown`.

## 1. Badge Surfaces

1. **Rule-0 Privacy & Custom Banlist Overrides (`build_rule0_privacy_and_override_badges`)**
   - `Rule0PrivacyBadge`: projects the canonical
     `ef_mtg_deckbuilder::DecklistVisibility` SSOT (`Closed` = Host Validation
     Only / `Green`, `Open` = Open Decklists / `Teal`).
   - `CustomBanlistOverrideBadge`: emits sorted header pills for global toggles
     (`GlobalBanlistDisabled`, `ColorIdentityIgnored`, `FreeCommanderTax`) and
     per-card overrides (`HouseBanned` / `Red`, `HouseRestricted` / `Amber`,
     `HouseUnbanned` / `Teal`).

2. **Starter-Deck Protection Badge (`evaluate_starter_deck_protection_badge`)**
   - Tracks soulbound starter card counts and locks them against Ante wagers and
     extraction loss (`locked_against_ante`, `locked_against_extraction_loss`).
   - `is_starter_protected_at_risk` fails closed (`false`) for
     `CardProvenance::SoulboundStarter` across every `DestructiveCardAction`.

3. **Permanent Learned Design Retention Markers (`build_design_and_material_badges`)**
   - Every `LearnedDesignEntry` renders `is_permanent = true` and
     `at_risk_on_defeat = false` (`Green`).
   - Raw mineral lots render `at_risk_in_raid = true` (`Amber`) strictly when
     stored in `MaterialStorageZone::RaidSatchel`; `SafePocket` and
     `SecuredVault` lots stay protected.

4. **Commander Color-Identity Conflict Diagnostics (`analyze_color_identity_conflicts`)**
   - Reports every card whose 5-bit WUBRG color-identity mask falls outside the
     commander's mask with offending color labels and a remediation suggestion.
   - Emits one-click filter chips (`ci_all` plus per-color `ci_w`/`ci_u`/`ci_b`/`ci_r`/`ci_g`).

5. **Unified Snapshot & Formal Proofs**
   - `build_deckbuilder_badges_snapshot` aggregates all sections with an
     `ef-core` FNV-1a 64-bit digest.
   - Zero-escape `#[cfg(kani)]` harnesses:
     - `verify_starter_deck_always_protected`
     - `verify_learned_gem_designs_never_lost`

## 2. Verification Commands

Run offline with `CARGO_BUILD_JOBS=2` and `-j 2`:

```bash
cargo fmt -p ef-arena-deckbuilder-ui -- --check
cargo clippy --offline -j 2 -p ef-arena-deckbuilder-ui --all-targets -- -D warnings
cargo check --offline -j 2 --target wasm32-unknown-unknown -p ef-arena-deckbuilder-ui
cargo test --offline -j 2 -p ef-arena-deckbuilder-ui
python3 scripts/check_wall.py
```
