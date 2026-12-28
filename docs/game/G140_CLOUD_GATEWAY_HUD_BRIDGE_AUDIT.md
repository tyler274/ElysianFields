# G140.293 Audit and Fix: `g128_cloud_gateway_hud_bridge`

Pure-ASCII audit of `crates/ef-arena-bevy-gui/src/g128_cloud_gateway_hud_bridge.rs` covering pure-ASCII text, offline-by-default invariants, status/UUID/spoiler bounds, `B0004` hierarchy hygiene, and clean disconnect resets.

## Findings

1. **Pure-ASCII & clean-room hygiene (PASS)**: All 404 original lines are 100% pure ASCII with zero `unsafe`, zero em dashes, zero local paths, zero gated tokens, and zero duplicate FNV-1a helpers (reuses `ef_arena_deckbuilder_ui::fnv1a_64`).
2. **Offline-by-default (PASS)**: Zero live HTTP or socket networking calls (`TcpStream`, `UdpSocket`, `reqwest`, `ureq`, `hyper`, `http://`, `https://` absent). Defaults to `CloudAiBackendKind::Offline` with `upstream_ai_configured: false`, and fails closed to `Offline` whenever `upstream_ai_configured` is `false`.
3. **Numeric/UUID/spoiler bounds & `B0004` hygiene (PASS)**: Uses only integer/boolean/string fields (zero `f32`/`f64`), enforces strict `8-4-4-4-12` hex UUID validation and Commercial narrator UUID fallback, enforces `spoiler_firewall_active = current_chapter < 5`, and spawns zero UI hierarchy nodes (`with_children`/`ChildOf` absent).
4. **Clean disconnect reset (FIXED)**: Previously `G128CloudGatewayHudState` had no helper to clear live gateway probe and cloud backend state on disconnect, leaving stale `healthz_ok`/`readyz_ok`/`active_pods` and cloud backend selections visible.
   - Added `G128CloudGatewayHudState::reset_on_disconnect(&mut self)` clearing `probe` to `GatewayProbeStatus::default()`, setting `active_ai_backend = CloudAiBackendKind::Offline` and `upstream_ai_configured = false`, enforcing invariants, and recomputing `snapshot_digest` while preserving `downloads`, `current_chapter`, `policy.spoiler_firewall_active`, and `policy.commercial_profile`.

## Files Changed

- `crates/ef-arena-bevy-gui/src/g128_cloud_gateway_hud_bridge.rs`: added `reset_on_disconnect(&mut self)`.
- `crates/ef-arena-bevy-gui/tests/g140_cloud_gateway_hud_bridge_audit_tests.rs`: 3 integration tests verifying pure-ASCII / offline / float-free / `B0004`-free invariants, slug/UUID/spoiler boundaries, and disconnect resets matching clean default state.
- `docs/game/G140_CLOUD_GATEWAY_HUD_BRIDGE_AUDIT.md`: this report.

## Gate Results (Offline, Locked, `CARGO_BUILD_JOBS=2`)

- `cargo fmt -p ef-arena-bevy-gui -- --check`: PASS
- `cargo clippy -j 2 -p ef-arena-bevy-gui --lib --tests --offline --locked -- -D warnings`: PASS (0 warnings, 20.51s)
- `cargo test -j 2 -p ef-arena-bevy-gui --test g140_cloud_gateway_hud_bridge_audit_tests --test g128_cloud_gateway_hud_bridge_tests --offline --locked`: PASS (6/6: 3/3 `g128_cloud_gateway_hud_bridge_tests`, 3/3 `g140_cloud_gateway_hud_bridge_audit_tests`)
- `python3 scripts/check_wall.py`: PASS (0 violations)
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`: PASS (0 merge candidates, 0 direct external deps, baseline unchanged)
- Clean-room diff scan: PASS
