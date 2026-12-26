# Formal Verification Standards

Authoritative architecture and CI enforcement contract for formal verification across the GPU arena, rules engine, network session sync, and UI state layers.

## 1. Verification Stack & Architecture

```mermaid
flowchart LR
    subgraph Targets["Verified Subsystems"]
        GPU["GPU Arena & Rendering\nef-gpu-arena-verifier\nef-viewport-wgpu-bridge\nBeer-Lambert & ReSTIR bounds"]
        ENG["Rules & Engine Core\nZone conservation\nCommander damage >= 21\nCR 104.4b loop guard"]
        NET["Network & Redaction\nef-net-session-sync\nPer-seat non-interference\nBounded client queues"]
        UI["Client Loop & UI FSM\nef-live-client-loop\nef-arena-telemetry-hud\nBounded history stack"]
    end

    subgraph Methods["Verification Engines"]
        KANI["Kani\nBounded Model Checking\n(#[kani::proof])"]
        VERUS["Verus\nInductive Proof Specs\n(formal/verus/*.rs)"]
        LEAN["Lean 4 (core Init)\nOptical & Numerical Bounds\n(formal/lean/*.lean)"]
        MIRI["Miri (nightly)\nTree Borrows, Strict Provenance,\nLeak Detection ON"]
        LOOM["Loom\nConcurrency Interleaving\nChecks"]
    end

    subgraph Gate["Monotonic CI Gate"]
        RATCHET["scripts/check_proof_ratchet.py\nformal/proof-ratchet.json\nformal/tcb-ratchet.json"]
        CI[".github/workflows/\nformal-verification.yml"]
    end

    GPU --> KANI
    GPU --> VERUS
    GPU --> LEAN
    GPU --> MIRI
    ENG --> KANI
    ENG --> VERUS
    NET --> VERUS
    NET --> MIRI
    NET --> LOOM
    UI --> VERUS
    UI --> MIRI

    KANI --> RATCHET
    VERUS --> RATCHET
    LEAN --> RATCHET
    RATCHET --> CI
    MIRI --> CI
```

## 2. Artifact Layout

| Path | Role |
| --- | --- |
| `formal/proof-ratchet.json` | Monotonic baseline counts for `kani_harnesses`, `verus_proof_fns`, and `lean_theorems`. |
| `formal/tcb-ratchet.json` | Monotonic baseline count and explicit `protected_crates` list enforcing `#![forbid(unsafe_code)]`. |
| `formal/verus/gpu_arena_conservation.rs` | Slab/ring byte conservation (`live + free == capacity`), generation handle monotonicity, and zero transient leak at frame boundary. |
| `formal/verus/mtg_zone_and_commander_invariants.rs` | Single-zone `ObjectId` conservation, Commander damage monotonicity and lethal threshold (`>= 21`), and CR 104.4b loop guard termination. |
| `formal/verus/net_redaction_and_ui_fsm.rs` | Per-seat non-interference redaction, bounded client command queues, and bounded valid UI history transitions. |
| `formal/lean/HosieryAndRestirBounds.lean` | Core-Init-only Lean 4 proofs for Beer–Lambert optical path/transmittance bounds, ReSTIR MIS weight normalization, GPU arena conservation, and bounded queues. |
| `scripts/check_proof_ratchet.py` | Pure stdlib Python gate enforcing zero proof escapes, monotonic proof counts, and `#![forbid(unsafe_code)]` retention. |
| `scripts/test_check_proof_ratchet.py` | Unit test suite covering escape detection, comment/string immunity, regression rejection, and monotonic `--update`. |
| `.github/workflows/formal-verification.yml` | Dedicated CI workflow with `proof-ratchet`, `miri`, and `kani` jobs. |

## 3. Zero-Escape & Zero-Regression Rules

Every commit touching verified crates or `formal/` specs must satisfy:

1. **Zero unapproved proof escapes** (fail closed in code; comments and string literals are ignored):
   - Rust / Kani (`crates/**/*.rs`, skipping `target/`): `kani::assume`, `kani::any_where`, `kani::stub`, `kani::stub_verified`, `#[verifier::external_body]`.
   - Verus (`formal/verus/*.rs`): `assume(`, `admit(`, `#[verifier::external_body]`.
   - Lean 4 (`formal/lean/*.lean`): `sorry`, `axiom`.
2. **Monotonic proof ratchet**: observed counts for `kani_harnesses`, `verus_proof_fns`, and `lean_theorems` may never drop below `formal/proof-ratchet.json`.
3. **Monotonic TCB ratchet**: `forbid_unsafe_game_crates` may never drop below `formal/tcb-ratchet.json`, and every crate listed in `protected_crates` must retain `#![forbid(unsafe_code)]` in `src/lib.rs` (preventing silent swap-outs).
4. **Miri strict memory model**: nightly Miri executes with `-Zmiri-tree-borrows -Zmiri-strict-provenance` and default-enabled leak checking across:
   - `ef-gpu-arena-verifier`
   - `ef-formal-proofs`
   - `ef-viewport-wgpu-bridge`
   - `ef-net-session-sync`
   - `ef-live-client-loop`
   - `ef-arena-telemetry-hud`
5. **Lean 4 self-contained proofs**: Lean modules under `formal/lean/` depend only on Lean 4 core `Init` (no external package graph required for fast CI and offline verification).

## 4. Ratchet Update Discipline

When new Kani harnesses, Verus proof functions, Lean theorems, or `#![forbid(unsafe_code)]` crates land:

1. Run the ratchet check to confirm zero escapes and no regressions.
2. Run `--update` to ratchet `formal/proof-ratchet.json` and `formal/tcb-ratchet.json` strictly upward (`max(baseline, observed)` and set-union on `protected_crates`).
3. Commit the updated baseline JSON alongside the new proofs so future PRs cannot silently delete verification coverage.

## 5. Local Verification Commands

```bash
# 1. Proof ratchet unit tests
python3 -m unittest discover -s scripts -p 'test_check_proof_ratchet.py' -v

# 2. Check baselines and escape rules
python3 scripts/check_proof_ratchet.py --json

# 3. Monotonically ratchet baselines upward after adding verified proofs
python3 scripts/check_proof_ratchet.py --update --json

# 4. Type-check Lean 4 proofs (core Init only)
lean formal/lean/HosieryAndRestirBounds.lean

# 5. Run Miri with Tree Borrows, Strict Provenance, and leak detection enabled
MIRIFLAGS="-Zmiri-tree-borrows -Zmiri-strict-provenance" \
  cargo +nightly miri test --locked \
  -p ef-gpu-arena-verifier \
  -p ef-formal-proofs \
  -p ef-viewport-wgpu-bridge \
  -p ef-net-session-sync \
  -p ef-live-client-loop \
  -p ef-arena-telemetry-hud

# 6. Run Kani bounded model checking harnesses
cargo kani -p ef-gpu-arena-verifier
cargo kani -p ef-formal-proofs
```
