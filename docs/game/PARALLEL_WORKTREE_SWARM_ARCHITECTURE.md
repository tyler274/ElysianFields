# Parallel Worktree Swarm Architecture & Operations Playbook

Operational guide for running **8–20 concurrent game-development agents** across isolated git worktrees using [`ef-worktree`](../../crates/ef-swarm-worktree/src/main.rs) (library crate [`ef-swarm-worktree`](../../crates/ef-swarm-worktree/Cargo.toml)) alongside `ef-design-workbench`.

Related architecture docs: [ARCHITECTURE.md](ARCHITECTURE.md) · [FORMAL_VERIFICATION_STANDARDS.md](FORMAL_VERIFICATION_STANDARDS.md) · [MULTIPLAYER_POD_AUDIO_AND_REPLAY.md](MULTIPLAYER_POD_AUDIO_AND_REPLAY.md).

---

## 1. Architecture Overview

Every wave of parallel agents executes outside the primary repository checkout inside dedicated git worktrees with isolated Cargo build directories, non-overlapping `owned_paths`, additive diff3 `Cargo.toml` merging, clean-room hygiene scanning, and dry-run-by-default garbage collection.

```mermaid
flowchart LR
    Spec["WaveSpec JSON"] --> Spawn["ef-worktree spawn"]
    Spawn --> WT1["Worktree lane-01 + target-lane-01"]
    Spawn --> WT2["Worktree lane-02 + target-lane-02"]
    Spawn --> WTN["Worktree lane-N + target-lane-N"]
    WB["ef-design-workbench"] --> WT1
    WB --> WT2
    WT1 --> Status["ef-worktree status --strict"]
    WT2 --> Status
    WTN --> Status
    Status --> Integrate["ef-worktree integrate (diff3 + hygiene)"]
    Integrate --> Verify["Workspace tests, clippy, fmt"]
    Verify --> Gc["ef-worktree gc (dry-run -> --apply)"]
```

Core invariants enforced by [`crates/ef-swarm-worktree/src/lib.rs`](../../crates/ef-swarm-worktree/src/lib.rs):

1. **Zero overlapping `owned_paths`** validated before touching git or creating any directory.
2. **Isolated per-lane `CARGO_TARGET_DIR`** roots (`<target_dir_root>/target-<lane>`), eliminating Cargo lock contention across concurrent compilers.
3. **Primary checkout protection**: `worktree_root` and `target_dir_root` may never equal or sit inside the primary repository checkout.
4. **Forbidden path guard**: `assets/rules/` is forbidden by default (`DEFAULT_FORBIDDEN_PREFIXES`); lanes may neither claim nor modify it.
5. **Diff3-safe `Cargo.toml` union resolver**: parallel lanes adding workspace crates merge sequentially without manual conflict resolution while preserving deletions recorded against the diff3 base.
6. **Clean-room hygiene gate**: added lines in every lane merge are scanned against a configurable `CleanRoomPolicy` with automatic `git reset --hard <pre_merge>` rollback on failure.
7. **Dry-run-by-default GC**: `ef-worktree gc` reports exact reclaimable bytes without deleting anything until `--apply` is explicitly supplied.

---

## 2. Wave Sizing & Capacity Planning

Choose wave size based on host CPU cores, RAM, disk headroom, and merge-surface independence.

| Wave Tier | Concurrent Lanes | Typical Workload | Per-Lane Disk Reserve | Notes |
| --- | --- | --- | --- | --- |
| **Standard** | 8 | Feature crates, ruleset modules, card packs, QA suites | 2–6 GB (`target-<lane>`) | Baseline verified by [`qa_parallel_worktree_swarm.rs`](../../crates/ef-swarm-worktree/tests/qa_parallel_worktree_swarm.rs) |
| **Heavy** | 12–16 | Multi-set content expansions + tooling + docs | 3–8 GB (`target-<lane>`) | Run `gc --apply` between consecutive waves |
| **Max Burst** | 16–20 | Independent pure-Rust data/test/doc lanes | 2–4 GB (`target-<lane>`) | Avoid > 4 simultaneous Bevy/wgpu link-heavy lanes on one host |

Sizing rules of thumb:

- **One crate or bounded module per lane**: keep each lane focused so its `owned_paths` remain disjoint and its compile graph stays small.
- **Separate compile-heavy lanes**: if a wave includes full GUI/GPU crates alongside lightweight data crates, cap heavy lanes at 2–4 per wave and fill the remaining slots with pure-Rust/docs/data lanes.
- **Use `ef-design-workbench` upstream**: finalize card blueprints, balance curves, format legality specs, and encounter tables via `ef-design-workbench` before fanning out implementation lanes so multiple agents do not drift on shared contracts.
- **Batch integration windows**: integrate completed lanes in deterministic waves rather than letting 20 branches diverge indefinitely from the base commit.

---

## 3. `owned_paths` Partitioning & `WaveSpec`

Before spawning, define a `WaveSpec` JSON file outside the primary checkout. `validate_wave_spec` checks every rule strictly before any git mutation occurs:

- `wave_id` and `base_ref` must be non-empty.
- `lanes` must be non-empty; each lane needs a safe single-segment `name`, unique `branch`, and non-empty `owned_paths` with zero `..` traversal.
- `worktree_root` and `target_dir_root` must sit outside the primary checkout.
- No lane's `owned_paths` may overlap `forbidden_paths` (default `["assets/rules/"]`).
- No two lanes' `owned_paths` may overlap (exact match, directory prefix, or wildcard `*` prefix collision), except paths explicitly listed in `shared_additive_paths`.

Example `wave-spec.json`:

```json
{
  "wave_id": "wave-08",
  "base_ref": "main",
  "worktree_root": "/tmp/ef-waves/wave-08/worktrees",
  "target_dir_root": "/tmp/ef-waves/wave-08/targets",
  "shared_additive_paths": ["Cargo.toml", "Cargo.lock"],
  "forbidden_paths": ["assets/rules/"],
  "lanes": [
    {
      "name": "lane-01",
      "branch": "feat/wave-08-lane-01",
      "owned_paths": ["crates/ef-subsystem-a/"],
      "cargo_package": "ef-subsystem-a",
      "description": "Implement subsystem A"
    },
    {
      "name": "lane-02",
      "branch": "feat/wave-08-lane-02",
      "owned_paths": ["crates/ef-subsystem-b/"],
      "cargo_package": "ef-subsystem-b",
      "description": "Implement subsystem B"
    }
  ]
}
```

Partitioning guidelines:

1. **Always include trailing slashes on directory prefixes** (`"crates/ef-foo/"`) so sibling crates like `crates/ef-foo-extra/` are cleanly disjoint.
2. **List `"Cargo.toml"` and `"Cargo.lock"` in `shared_additive_paths`** whenever lanes add workspace crates; otherwise `status` flags concurrent edits as `CrossLaneCollision`.
3. **Never share source files across lanes in the same wave.** If two tasks must edit the same module, serialize them into consecutive waves or assign one owner lane.

---

## 4. `CARGO_TARGET_DIR` Isolation & Offline Compilation

`ef-worktree spawn` provisions `<target_dir_root>/target-<lane>` for every lane and writes the exact path into `.swarm-wave-manifest.json` under `lanes[].cargo_target_dir`.

Each agent sets its own isolated build environment:

```bash
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="<manifest.lanes[i].cargo_target_dir>"
cargo test --offline -p <cargo_package>
cargo clippy --offline -p <cargo_package> --all-targets -- -D warnings
cargo fmt --check -p <cargo_package>
```

Why isolated target directories matter:

- Cargo acquires an exclusive lock per target directory; sharing one `target/` across 8–20 agents serializes every build and test run.
- Incremental caches never overwrite or invalidate another lane's artifacts across divergent branches.
- Orphaned `target-<lane>` directories are tracked and reclaimed by `ef-worktree gc` once their matching worktree is merged and removed.

---

## 5. Live Audits & `ef-design-workbench` Coordination

Run `ef-worktree status` continuously during a wave (and with `--strict` before integration):

```bash
ef-worktree status \
  --repo /path/to/repo \
  --manifest /tmp/ef-waves/wave-08/worktrees/.swarm-wave-manifest.json \
  --strict
```

Pass `--json` when feeding status snapshots into coordinator scripts or dashboards.

| Finding Kind | Meaning | Remediation |
| --- | --- | --- |
| `out_of_bounds_edit` | Lane touched a non-shared path outside its `owned_paths` | Revert the stray edit in that lane or re-scope in the next wave |
| `cross_lane_collision` | Two or more lanes modified the same non-shared path | Stop the offending lane(s), restore the file, and serialize the change |
| `forbidden_path_touched` | Lane modified a path matching `forbidden_paths` (e.g. `assets/rules/`) | Immediately revert/unstage the forbidden file before commit |
| `missing_worktree` | Manifest worktree directory is missing or unregistered | Inspect `git worktree list`, re-spawn or run `gc` if obsolete |

When pairing with `ef-design-workbench`:

- Keep design artifacts, validation checklists, and generated schemas exported from `ef-design-workbench` either read-only during a code wave or owned by a single dedicated design lane.
- Require every content/ruleset lane to validate against the agreed schemas inside its own isolated `owned_paths` before marking ready for integration.

---

## 6. Diff3 `Cargo.toml` Union Integration

Merge completed lane branches sequentially into a fresh integration branch using `ef-worktree integrate`:

```bash
ef-worktree integrate \
  --repo /path/to/repo \
  --target integration/wave-08 \
  --lane feat/wave-08-lane-01 \
  --lane feat/wave-08-lane-02 \
  --policy-file /path/to/clean-room-policy.json \
  --json
```

How [`cargo_union.rs`](../../crates/ef-swarm-worktree/src/cargo_union.rs) and [`integrate.rs`](../../crates/ef-swarm-worktree/src/integrate.rs) handle parallel crate additions:

1. Each lane merges with `git -c merge.conflictStyle=diff3 merge --no-ff --no-edit`.
2. If only `Cargo.toml` conflicts, `resolve_cargo_toml_conflicts` parses each diff3 block inside `[workspace] members = [ ... ]`.
3. Entries are unioned in deterministic order with deduplication; if a diff3 base section is present, entries explicitly deleted by either side are respected instead of resurrected.
4. Any conflict **outside** `[workspace] members`, containing non-literal entries, or touching any other file causes the merge to abort cleanly (`ConflictAborted`) so no conflict markers ever land on the integration branch.
5. By default `fail_fast` is enabled; pass `--continue-on-conflict` only when collecting a full conflict report across independent lanes.

---

## 7. Clean-Room Hygiene Gates

Every merge executed by `ef-worktree integrate` scans **only newly added lines** (`git diff --unified=0 <pre_merge>..<merge_commit>`) against a `CleanRoomPolicy` JSON file or repeated `--ban` flags.

Example `clean-room-policy.json`:

```json
{
  "rules": [
    {
      "id": "no-legacy-ref",
      "pattern": "EXAMPLE_BANNED_TOKEN",
      "case_sensitive": false,
      "description": "Block prohibited reference token from entering new commits"
    }
  ],
  "allowlist_paths": ["docs/allowlisted/"],
  "scan_extensions": ["rs", "toml", "md", "txt", "json", "yaml", "yml"]
}
```

Standalone diff check (staged diff when `--head` is omitted):

```bash
ef-worktree hygiene \
  --repo /path/to/repo \
  --base main \
  --head integration/wave-08 \
  --policy-file /path/to/clean-room-policy.json \
  --json
```

On any violation during `integrate`:

- With default rollback enabled, the integration branch is reset via `git reset --hard <pre_merge>`, rolling back both the offending files and any auto-resolved `Cargo.toml` entry from that lane (`HygieneRolledBack`).
- The lane owner fixes the violation in its isolated worktree and re-submits for integration.
- Pass `--no-rollback-on-hygiene` only for diagnostic dry runs where a human inspects the failing merge commit on a disposable branch.

---

## 8. Safe Garbage Collection (`ef-worktree gc`)

After verifying and landing an integration branch, reclaim disk space from merged worktrees and orphaned `target-*` directories:

```bash
# 1. Dry-run (default): inspect exact reclaimable bytes without deleting anything.
ef-worktree gc \
  --repo /path/to/repo \
  --base main \
  --target-root /tmp/ef-waves/wave-08/targets \
  --json

# 2. Apply removals once dry-run report looks right.
ef-worktree gc \
  --repo /path/to/repo \
  --base main \
  --target-root /tmp/ef-waves/wave-08/targets \
  --apply \
  --json
```

Safety guarantees enforced by [`gc.rs`](../../crates/ef-swarm-worktree/src/gc.rs):

- **Primary checkout is never removed** (index 0 and canonical repo top-level are unconditionally skipped).
- **Unmerged/active lanes are preserved**, along with their matching `target-<lane>` directories.
- **Dirty or locked merged worktrees are skipped** unless `--force` is explicitly provided.
- **Exact byte accounting**: `dir_size_bytes` walks files recursively without following symlinks so `total_reclaimable_bytes` matches `total_reclaimed_bytes`.

---

## 9. End-to-End Wave Runbook

1. **Discover & partition**: run `ef-worktree showcase --json` if tooling automation needs capability discovery; confirm disjoint `owned_paths` and finalize shared contracts in `ef-design-workbench`.
2. **Spawn**: write `wave-spec.json` and run `ef-worktree spawn --repo <repo> --spec wave-spec.json --json`.
3. **Dispatch agents**: assign each worker its `worktree_path`, `branch`, `cargo_target_dir`, `owned_paths`, and offline verification commands.
4. **Monitor**: run `ef-worktree status --repo <repo> --manifest <manifest> --strict` at checkpoints; halt any lane with ownership or forbidden-path findings.
5. **Integrate**: create `integration/<wave-id>` from the wave base commit and run `ef-worktree integrate` with the repository `CleanRoomPolicy`.
6. **Verify**: run full workspace tests, clippy (`-D warnings`), formatting checks, and clean-room scans on the integration branch.
7. **Reclaim**: run `ef-worktree gc` (dry-run), confirm exact candidate list and byte count, then re-run with `--apply`.

---

## 10. CLI Exit Codes & Error Matrix

| Exit Code | Meaning |
| --- | --- |
| `0` | Command succeeded (`status --strict` clean, `integrate` passed, `hygiene` passed, or `spawn`/`gc`/`showcase` succeeded) |
| `1` | Policy gate failed (`status --strict` found violations, `integrate` aborted/rolled back a lane, or `hygiene` found banned tokens) |
| `2` | Operational error (`WorktreeError::Validation`, `OwnershipOverlap`, `ForbiddenPath`, `Git`, `Io`, `Json`, `CargoMerge`, or `HygieneFailed`) |

All subcommands emit machine-readable JSON with `--json` for direct integration into coordinator pipelines and automated QA suites.
