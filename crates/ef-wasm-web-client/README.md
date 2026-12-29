# ef-wasm-web-client

Browser WebAssembly controller and self-contained offline dark-fantasy web client for Elysian Fields.

## Features

- **Playable 4-Player Commander vs AI Bots**: Wraps `ef-commander-live-session` with London Mulligan, hidden-info redaction, land drops, mana tapping, spell/commander casting, combat, priority passing, bot turns, emotes, and rematch flow.
- **13-Format Deckbuilder & Importer/Exporter**: Wraps `ef-decklist-import`, `ef-commander-deck-compiler`, and `ef-format-ruleset-engine` for Moxfield, Archidekt, MTGA, MTGO `.dek`/`.txt`, EDHREC, TappedOut, Cockatrice `.cod`, CSV, and Scryfall JSON with live legality checks and mana-curve analytics.
- **Rule-0 Sandbox**: Toggle format rulesets, disable banlist/color identity, unban cards, or house-ban cards with deterministic FNV-1a ruleset hashes.
- **Zero-Bundler WASM ABI**: Exposes a minimal linear-memory JSON bridge (`ef_wasm_alloc`, `ef_wasm_dealloc`, `ef_wasm_init`, `ef_wasm_snapshot`, `ef_wasm_dispatch`, `ef_wasm_out_ptr`) loaded directly via `WebAssembly.instantiateStreaming()`.

## Build & Run

```bash
chmod +x scripts/build_wasm_web.sh
scripts/build_wasm_web.sh
python3 -m http.server 8080 -d crates/ef-wasm-web-client/web
```

Open `http://localhost:8080` in any modern browser.
