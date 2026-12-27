# G140 Roguelike Core QA Report

## Scope

- Crate: `ef-roguelike-core`
- Owned test file: `crates/ef-roguelike-core/tests/g140_roguelike_core_qa_tests.rs`
- Owned doc file: `docs/game/G140_ROGUELIKE_CORE_QA.md`
- Source edits: none

## Verified Invariants

1. **Generated 3-Plane Map DAG Reachability and Acyclicity**
   - Bridged 16 deterministic `PlaneMap::generate` seeds (39 nodes each, well within `MAX_DAG_NODES = 64`) into `DagNodeSpec` slices and verified `validate_roguelike_map_dag` reports `acyclic == true`, `boss_reachable == true`, and all 39 nodes reachable from plane 1 entry to plane 3 boss.
   - Verified inter-plane boss links connect exclusively to the next plane's row-0 entry node, plane 3's boss has no outgoing edges, `plane_reaches_boss` holds on every plane, and `DagAuditReport` round-trips cleanly through JSON.
2. **Malformed DAG Rejections and Disconnected Cycles**
   - Verified `EmptyDag`, exact `MAX_DAG_NODES` acceptance, `TooManyNodes` at `MAX_DAG_NODES + 1`, `DuplicateNodeId`, `UnknownNodeId` (start, boss, dangling edge target), self-loop `CycleDetected`, and disconnected-island `CycleDetected`.
3. **Boss-Gate Key Invariants**
   - Exhaustively verified `can_enter_boss_gate_pure` and `check_boss_gate` across `0..=5 x 0..=5`, plus `u8::MAX` and `u8::MAX - 1` boundaries (fails closed when `held_keys < required_keys`).
4. **Relic Slot, Stack, and Synergy Bonus Caps**
   - Filled all `MAX_TOTAL_RELIC_SLOTS` (16) slots to `MAX_RELIC_STACKS_PER_TYPE` (5) for 80 total stacks.
   - Verified zero-stack adds do not allocate a new slot, adding a 17th distinct relic with non-zero count returns `RelicSlotCapExceeded`, `can_add_relic_stack_pure` rejects `u8` wraparound, `add_relic_stack(42, u8::MAX)` fails closed without mutating inventory, `compute_synergy_bonus_bps` computes exact uncapped values below ceiling and clamps to `MAX_RELIC_SYNERGY_BONUS_BPS` (5,000 bps) even at `u16::MAX`, and `BoundedRelicInventory` round-trips through JSON.
5. **HP Conservation**
   - Verified `apply_hp_delta_pure` clamps out-of-range starting HP to `max_hp` and stays inside `0..=max_hp` for `max_hp = 0`, `max_hp = u32::MAX`, `i32::MIN`, and `i32::MAX`.
   - Verified `RunHpState` preserves `0..=max_hp` and `is_alive() == (current_hp > 0)` across zero-delta and repeated interleaved damage/heal steps.
   - Verified `SquadHp` accepts `max = 1`, saturates damage at `0`, marks `is_defeated()`, caps healing at `max`, and clears `is_defeated()` when healed above `0`.
6. **Same-Path Equation Thresholds and Deterministic Snapshot/Save Parity**
   - Verified same-path `DivergentEquation` (`primary_path == secondary_path`, required `2 + 1 = 3`) transitions `Dormant` (weight 2) -> `Active` (weights 3, 4) -> `Expanded` (weight 5).
   - Verified repeated seeded co-op runs produce byte-identical `to_snapshot_json()`, identical `RunSaveFile`, and identical post-reload `RunRng::next_u64()` continuation, while adjacent seeds diverge cleanly.

## Findings (No Source Edits Applied)

- **Large `max_hp > i32::MAX` delta truncation in `RunHpState::apply_damage` / `apply_heal`**: `crates/ef-roguelike-core/src/map_dag_and_relic_synergy_bounds.rs` converts `amount: u32` via `i32::try_from(amount).unwrap_or(i32::MAX)` before delegating to `apply_hp_delta_pure(..., delta: i32)`. When `max_hp == u32::MAX`, a single `apply_damage(u32::MAX)` call reduces HP by `i32::MAX` rather than clamping directly to `0`. Conservation (`0..=max_hp`) still holds; changing `apply_hp_delta_pure` to take `i64` would remove the single-call clamp if `max_hp > i32::MAX` is ever expected.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-roguelike-core -- --check`
- `cargo clippy -j 2 -p ef-roguelike-core --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-roguelike-core --offline --locked`
- `cargo test -j 2 -p ef-roguelike-core --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero AI attribution)
