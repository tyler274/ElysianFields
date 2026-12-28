# Card Rendering, Rich Oracle Text & Mechanic Explainer in Browser WASM

This document describes how the standalone Browser WASM client (`crates/ef-wasm-web-client`) mounts four reusable pure-Rust UI/rules crates inside `wasm32-unknown-unknown` with zero external network dependencies, zero bundlers, and zero external CDN URLs.

## Mounted Crates

| Crate | Responsibility in Browser WASM |
| --- | --- |
| `ef-card-renderer-core` | Converts live session `CardView` items into reusable `CardRenderModel` metadata and renders self-contained XML-escaped inline SVGs at `HandCard`, `BattlefieldPermanent`, and `FullInspect` LODs. |
| `ef-rich-card-text` | Tokenizes oracle/flavor text into rich spans and renders XML-escaped HTML + inline SVG mana/tap pips (`render_rich_text_html_svg`). |
| `ef-mechanic-explainer` | Powers layered hover/inspector mechanic reminder cards, synergy interaction tips, the searchable 99-mechanic offline glossary, three verbosity depths (`Beginner`, `Standard`, `ComprehensiveRules`), and plain-English rejection coaching with CR citations. |
| `ef-tabletop-hand-layout` | Classifies hand and command-zone cards into neon playability glow states (`PlayLand`, `CastSorceryMain`, `CastInstantPriority`, `CastCommander`, `Unplayable`) and computes deterministic pre-cast `AutoTapPreview` land highlights. |

## Snapshot Extensions

Every `WasmSnapshot` emitted by `WasmArenaController` remains backwards-compatible (`#[serde(default)]` on all added fields) while surfacing:

- `tabletop.hand_cards`: ordered `Vec<RenderedCardView>` containing `render_model`, `CardRenderLod::HandCard` inline `svg`, `rich_oracle_html`, `explain` (`CardTooltipStack`), and `playability_glow`.
- `tabletop.commander_cards`: `Vec<RenderedCardView>` for the human seat's Command Zone.
- `tabletop.battlefield_cards`: `BTreeMap<String, RenderedCardView>` keyed by `object_id` with `CardRenderLod::BattlefieldPermanent` inline SVGs.
- `tabletop.hover_preview`: optional `HandHoverPreview` containing `auto_tap_preview`, `auto_tap_object_ids` (for golden land highlight rings before clicking), and `rejection` (`RejectionExplanation`) when unplayable.
- `inspected_card`: optional `InspectedCardView` rendered at `CardRenderLod::FullInspect` for any visible card across hand, command zone, battlefield, graveyard, or exile.
- `explain_depth`: active `ExplainDepth` (`beginner`, `standard`, or `comprehensive_rules`).
- `glossary_query`, `glossary_total_count`, `glossary_results`: ranked offline search results across all 99 MTG/HSR mechanics.
- `toasts[*].coach_tip`: optional `RejectionExplanation` attached whenever an illegal action fails (e.g., CR 305.2 extra land drop, CR 307.1 sorcery-speed timing, CR 601.2f insufficient mana, CR 903.4 color identity).

## New JSON Commands

| Command | Payload | Effect |
| --- | --- | --- |
| `InspectCard` | `{ "card_id": <u64>, "depth": <optional ExplainDepth> }` | Opens the zoomed `FullInspect` Card Inspector drawer with rich oracle HTML/SVG, stacked mechanic reminder cards, synergy tips, and optional auto-tap/rejection preview. |
| `CloseInspector` | *(none)* | Closes the Card Inspector drawer. |
| `SetExplainDepth` | `"beginner"` \| `"standard"` \| `"comprehensive_rules"` | Updates explanation verbosity across tooltips and the active inspector. |
| `SearchGlossary` | `{ "query": "<string>" }` | Ranks all 99 offline MTG/HSR mechanics via `MechanicExplainer::search_mechanics`. Empty query returns the complete sorted catalog. |
| `HoverHandCard` | `{ "card_id": <u64 or null> }` | Computes `preview_auto_tap` and playability glow on hover (`null` clears the preview). |

## Browser Frontend (`crates/ef-wasm-web-client/web/`)

- **Inline SVG Hand Fan & Command Zone**: Renders real `HandCard` SVGs directly from Rust with hover-lift fan transforms, neon glow borders (emerald for lands, gold for sorcery-speed, cyan for instant-speed, amber-violet for castable commanders), and an `Info` button (plus right-click shortcut) to open the Card Inspector.
- **Battlefield Permanent Tiles & Golden Auto-Tap Highlights**: Renders permanents as compact `BattlefieldPermanent` SVG tiles showing power/toughness and tapped state. Hovering a card in hand sends a quiet `HoverHandCard` call that toggles `.auto-tap-target` golden highlight rings directly on the battlefield lands that will tap—without re-rendering the hand DOM or interrupting clicks.
- **Card Inspector & Mechanic Explainer Drawer**: Fixed right-hand drawer showing the zoomed `FullInspect` SVG, rich inline-symbol oracle text, stacked reminder cards, synergy/interaction callouts, and a live `Beginner / Standard / CR` depth toggle.
- **Glossary (99 Mechanics) Modal**: Top-bar button opening a live-searchable offline modal over the full 99-mechanic catalog (dismissible with the close button, backdrop click, or `Escape`).
- **Coaching Toasts**: Rejected actions render inline plain-English coaching blocks with CR citation badge, summary, and actionable next step.
- **Preserved QA Flows**: Land drops (`PlayLand`), `Advance Bot Turns` auto-pass for Seat 0, `Sample Moxfield` textarea sync, 13-format decklist import/export, and Rule-0 overrides remain intact.

## Build & Verification

Run from the repository root with Rust `1.99.1` offline toolchain:

```bash
export PATH="$HOME/.rustup/toolchains/1.99.1-x86_64-unknown-linux-gnu/bin:$PATH"
export CARGO_NET_OFFLINE=true

cargo test --offline -p ef-wasm-web-client
cargo clippy --offline -p ef-wasm-web-client --all-targets -- -D warnings
cargo fmt --check -p ef-wasm-web-client
./scripts/build_wasm_web.sh
```

`scripts/build_wasm_web.sh` emits `crates/ef-wasm-web-client/web/pkg/ef_wasm_web_client.wasm`, loaded directly via `WebAssembly.instantiateStreaming()` with zero JS bundler or CDN dependencies.

## Related Documentation

- [ARCHITECTURE.md](ARCHITECTURE.md)
- [ARENA_DECKBUILDER_AND_RULE0_LOBBY.md](ARENA_DECKBUILDER_AND_RULE0_LOBBY.md)
- [QA_PLAYTEST_REPORT_G53.md](QA_PLAYTEST_REPORT_G53.md)
