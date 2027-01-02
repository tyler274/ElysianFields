# Local GitHub Actions CI with `act` + Docker

Run ElysianFields GitHub Actions workflows locally against Docker using
[`scripts/run_local_act_ci.py`](../../scripts/run_local_act_ci.py) and the repo-root
[`.actrc`](../../.actrc) without modifying `.github/workflows/`.

## Prerequisites

- Docker daemon running (`docker info`)
- `act` on `PATH` (or Nix with `nix shell nixpkgs#act -c act`, used automatically as fallback)

## Quick One-Liners

```bash
# List all available presets
python3 scripts/run_local_act_ci.py --list

# Fast PR bundle (scope, pr-traceability, proof-ratchet, lightweight)
python3 scripts/run_local_act_ci.py --preset fast --pr-body-file path/to/pr_body.md

# Single lightweight checks
python3 scripts/run_local_act_ci.py --preset scope
python3 scripts/run_local_act_ci.py --preset pr-traceability --pr-body-file path/to/pr_body.md
python3 scripts/run_local_act_ci.py --preset proof-ratchet
python3 scripts/run_local_act_ci.py --preset lightweight

# Sharded Rust & game CI jobs
python3 scripts/run_local_act_ci.py --preset game-shard --shard 2
python3 scripts/run_local_act_ci.py --preset rust-native --shard 1
python3 scripts/run_local_act_ci.py --preset rust-wasm
python3 scripts/run_local_act_ci.py --preset cargo-deny

# Formal verification jobs
python3 scripts/run_local_act_ci.py --preset loom
python3 scripts/run_local_act_ci.py --preset miri
python3 scripts/run_local_act_ci.py --preset kani
python3 scripts/run_local_act_ci.py --preset verus
python3 scripts/run_local_act_ci.py --preset lean4

# Custom workflow/job and matrix overrides
python3 scripts/run_local_act_ci.py \
  --workflow .github/workflows/ci.yml \
  --job rust-native \
  --matrix shard:3 \
  --dry-run
```

## Persistent Caches & RAM Guardrails

By default `scripts/run_local_act_ci.py`:

- Maps `ubuntu-24.04` to `catthehacker/ubuntu:act-24.04` (override via `--runner-image`).
- Mounts `~/.cargo/registry` and `~/.cache/ef-act-target` (`CARGO_TARGET_DIR=/ef-act-target`), and caches actions in `~/.cache/ef-act-actions`.
- Limits containers to `--memory=16g --cpus=8` (override as needed, e.g. `--memory=8g --cpus=4` on tight hosts).
- Auto-scales `CARGO_BUILD_JOBS` from `/proc/meminfo` `MemAvailable`:
  - `< 8 GiB`: `1`
  - `8..16 GiB`: `2`
  - `>= 16 GiB`: `4`
  - Override explicitly with `--cargo-build-jobs <n>`.
- Writes a structured JSON receipt to `dist/local_act_ci_receipt.json` (gitignored).
- Supports `--dry-run` to inspect planned `act` commands and synthetic event wiring offline without Docker.
