# G146 Desktop Stack/Combat Counts, Lobby Privacy Caption & Deckbuilder Clear Kind

## Scope

Desktop Bevy GUI polish strictly inside `crates/ef-arena-bevy-gui` with zero new Bevy system parameters, zero `Cargo.toml` / `Cargo.lock` edits, and pure-ASCII, `B0004`-safe layouts:

1. **Tabletop Live `Stack / Atk / Blk` Count Pill** (`src/ui.rs`):
   - Added `TabletopStackCombatCountsPillMarker` and `format_tabletop_stack_combat_counts` inside the Tabletop phase footer bar backed directly by `table.stack.len()`, `table.legal_attacker_ids.len()`, and `table.legal_blocker_ids.len()`.
2. **Lobby `Closed` vs `Open` Privacy Rule Caption** (`src/ui.rs`):
   - Added `LobbyPrivacyCaptionMarker` and `format_lobby_privacy_caption` explaining `Host Validation Only` vs `Open Decklists` anti-peek enforcement directly beneath `LobbyReadinessReadoutMarker`.
3. **Deckbuilder `Clear Kind` & `Reset Filters` Controls** (`src/ui.rs`):
   - Added `DeckbuilderClearKindButtonMarker` (shown while `Lands` or `Nonlands` is active, clearing back to `All` in 1 click) and `DeckbuilderResetFiltersButtonMarker` (always visible).

## Verification

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 --offline --locked -p ef-arena-bevy-gui --all-targets -- -D warnings`: PASS (0 warnings, `7.78s`)
- `cargo test -j 2 --offline --locked -p ef-arena-bevy-gui --test g146_desktop_stack_privacy_polish_qa --test g146_desktop_thunder_filter_hints_qa --test g144_desktop_deck_lobby_shortcuts_qa --test g94_responsive_hud_tests --test g96_arena_shell_parity_tests`: PASS (`17/17`: `3 + 3 + 3 + 4 + 4`)
- `python3 scripts/check_wall.py`: PASS (`4322 file(s) scanned, 0 violations`)
