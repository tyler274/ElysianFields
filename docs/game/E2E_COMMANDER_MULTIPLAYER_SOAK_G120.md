# G120 E2E Multi-Client 4-Player Commander Soak Report

Deterministic multi-match end-to-end soak test and raw outbound wire-byte
privacy audit over headless Bevy `0.20.1` + `bevy_replicon 0.45.11`
(`4` authenticated player clients + `1` spectator client per match), located in
[`crates/ef-replicon-commander-sync/tests/g120_e2e_commander_soak.rs`](../../crates/ef-replicon-commander-sync/tests/g120_e2e_commander_soak.rs).

> **Benchmark Scope Disclosure**: All timing measurements below are real
> wall-clock **headless CPU** timings (`std::time::Instant`) collected under
> Rust `dev` profile (`[unoptimized + debuginfo]`) on Linux x86_64. No GPU
> rendering timings are claimed in this report.

---

## 1. Test Coverage Matrix

Across `8` independent 4-player Commander matches (`6` turns per match, `96`
bidirectional server+client+spectator ticks), the soak exercises:

1. **APNAP Priority Rotation and Smart Auto-Pass**:
   - All four `AutoPassPolicy` variants active concurrently:
     `SmartAutoPassNoLegalMoves` (`SEAT_0`), `YieldUntilEndOfTurn` (`SEAT_1`),
     `Disabled` (`SEAT_2`), and `HoldFullControl` (`SEAT_3`).
   - Mid-match stack push interrupts `YieldUntilEndOfTurn` cleanly on Turn 2 of
     every match (`8 / 8` stack interrupts verified).
2. **Live `DecklistPrivacyMode` Transitions and Wire Audits**:
   - Phase 1 (`HostValidationOnly`): unique secret canaries planted in every
     seat's commander, 99-card decklist, and validation diagnostic strings;
     verified `0` leaked bytes to any non-owner or spectator.
   - Phase 4 (`RevealCommandersOnly`): verified commanders replicate to all
     `4` seats + spectator while hidden 99-card decklist contents remain strictly
     owner-only (`0` leaked bytes).
   - Phase 5 (`FullOpenDecklists`): verified open decklist cards replicate to
     all `5` viewers.
3. **Ante Escrow Hidden Deals, Disconnect/Reconnect, Betrayal, and Starter Protection**:
   - `NpcEnforced` escrow (`fee_bps = 250`) with unanimous consent re-affirmation
     after all stakes are pledged (anti-bait-and-switch reset invariant verified).
   - `StarterDeckProtection`: all `32` starter-protected pledge/transfer checks
     failed closed; `100%` of starter-protected cards remained with their
     original owners after atomic settlement.
   - Private treaty (`SEAT_0` & `SEAT_3`) strictly gated via
     `SeatVisibilityFilter::alliance`; `0` bytes leaked to `SEAT_1`, `SEAT_2`,
     or spectator.
   - Mid-match disconnect + fresh reconnect catch-up for `SEAT_2` on Turn 3 of
     every match: verified `0` leaked bytes of non-party treaty terms or
     opponent hidden decklists.
   - Treaty breach reported via `PoliticsBoard::report_breach` (`8 / 8`
     betrayals recorded) and atomic `WinnerTakesPot` settlement conserved exact
     total card count and raw gem units across every match.

---

## 2. Measured Soak Results (Headless CPU, `dev` Profile)

| Metric | Recorded Value |
| --- | ---: |
| Matches Executed | `8` |
| Turns per Match | `6` |
| Total Server/Client Exchange Ticks | `96` |
| Total Wall Time | `182.14 ms` |
| Total Outbound Wire Bytes Scanned | `11718 B` |
| Unauthorized `(viewer, canary)` Pairs Checked | `480` |
| Authorized Canary Deliveries Verified | `120` |
| Leaked Secret Bytes | `0` |
| Mid-Stack Yield Interrupts Verified | `8` |
| Starter-Protection Fail-Closed Checks | `32` |
| Treaty Breaches Tracked | `8` |
| Panics / Desyncs / Hangs | `0 / 0 / 0` |
| Server Tick Latency `p50` | `23.4 us` |
| Server Tick Latency `p95` | `1161.8 us` |
| Server Tick Latency `p99` | `1789.5 us` |
| Server Tick Latency `max` | `2428.7 us` |

`p50` reflects steady-state empty/delta ticks (`23.4 us`), while `p95`/`p99`/`max`
capture burst entity spawn + initial `bevy_replicon` serialization and
disconnect/reconnect catch-up ticks in unoptimized `dev` mode.

---

## 3. Offline Verification

```bash
export CARGO_BUILD_JOBS=2
cargo fmt -p ef-replicon-commander-sync -- --check
cargo clippy --offline -j 2 -p ef-replicon-commander-sync --all-targets -- -D warnings
cargo test --offline -j 2 -p ef-replicon-commander-sync --test g120_e2e_commander_soak -- --nocapture
python3 scripts/check_wall.py
```

Result: **1 passed, 0 failed, 0 ignored** (`0.18s`), `clippy` 0 warnings
(`0.65s`), zero `Cargo.toml`/`Cargo.lock` edits, zero `src/` changes required
(zero new `PT-M*` bugs discovered).
