---
name: ef-mtg-rules-and-purple-team
description: Layer 3 authoritative rules engine, bevy_replicon wire redaction, DecklistVisibility fail-closed tracking, Lapidary Extraction, opt-in unanimous Ante escrow, SoulboundStarter floor, tournament-vs-forged split, CR/subgame differential testing, and zero-escape proofs.
---

# MTG Rules Authority, Economy Safety & Purple-Team Playbook (Layer 3)

Security, rules-integrity, and adversarial-testing playbook for authoritative TCG servers, hidden-information replication, extraction/ante economics, and rules-engine proofs. Always pair with `ef-formal-verification` and `elysian-swarm-driver`.

---

## 1. Authoritative Server & `bevy_replicon` Wire Redaction

- **Single authority:** The headless server owns all zones, RNG seeds, shuffle permutations, stack ordering, mana pools, and priority state. Clients transmit typed intents only; never trust client-submitted outcomes, draws, or targets.
- **Zero-trust wire redaction:** Project every outbound `bevy_replicon` snapshot and delta through a per-seat redaction filter *before* serialization:
  - Opponents and spectators receive zero opaque `Library` order bytes, zero hidden `Hand` card IDs, zero face-down identities, and zero covert role state prior to legal reveal.
  - Opaque card counts and public zone contents only; never send full structs and rely on client UI hiding.
- **`DecklistVisibility::{Closed, Open}` fail-closed bot tracker:**
  - Track decklist visibility explicitly via `DecklistVisibility::{Closed, Open}`.
  - Under `Closed`, bots, heuristics, and AI opponents must observe **only** legally revealed cards and public zones (fail closed on any attempt to query unrevealed library or opponent hand state).
  - Under `Open`, bots may read registered public decklists while still remaining strictly blind to current draw order and hidden hand contents.
- **Purple-team serialized-wire proof:** Author independent adversarial tests that deserialize raw outbound `bevy_replicon` wire bytes for every seat and spectator role and assert zero leaked secret `ObjectId`s, card names, RNG seeds, or order-correlated padding bytes across shuffles and hidden actions.

---

## 2. Lapidary Extraction, Opt-In Ante & `SoulboundStarter` Floor

Enforce hard economic safety invariants across persistent, extraction, and casual modes:

1. **Lapidary Extraction:**
   - Permanent grimoire designs unlock durably and survive failed runs.
   - Only explicitly designated run/loot items carry extraction risk; items placed inside the **safe pocket** are exempt from loss on defeat or disconnect.
   - Loss accounting must be atomic: never duplicate an item between world loot and safe pocket, and never destroy an item on an aborted server crash.
2. **Opt-In Unanimous Ante:**
   - Ante wagers are **strictly opt-in** and require **unanimous consent** across every participating entity: player, NPC, and environmental treaties.
   - Lock staked assets into **escrow** before the match begins; perform **atomic settlement** at match end (transferring to winner on valid completion, or rolling back cleanly on draw, rule-0 void, server fault, or treaty revocation prior to lock).
   - Zero partial transfers, zero double-spends, and zero forced ante on non-consenting seats.
3. **Unlosable `SoulboundStarter` Floor:**
   - Every player account retains an unlosable `SoulboundStarter` deck/collection floor that can never be staked in ante, lost during extraction, salvaged, or traded away.
   - Verify via invariant tests that even after arbitrary losing streaks, a player can always enter play with a legal deck.
4. **Tournament-Normalized vs Forged Split:**
   - Separate **tournament-normalized** cards/pools (fixed canonical stat lines and legality, zero pay-to-win or extraction variance) from **forged** progression variants (custom/extracted modifications scoped to explicitly enabled formats).
   - Enforce format eligibility fail-closed at deck registration and matchmaking boundaries.

---

## 3. Comprehensive Rules & Differential Testing

Exercise edge-case rules fidelity continuously against deterministic headless suites:

- **Comprehensive Rules (CR) coverage:** Test layer ordering, replacement effects, state-based actions, priority windows, mana abilities, timestamp ties, and APNAP trigger ordering against canonical CR rulings.
- **1,000+ token stress tests:** Run deterministic scenarios generating 1,000+ simultaneous tokens, mass triggers, and board wipes, asserting bounded memory, finite runtime, and exact zone/object conservation.
- **Recursive subgames:** Verify nested subgame creation (stack preservation, library/hand scoping, ante/extraction isolation, return-to-parent restoration) across multiple recursion depths with explicit depth guards.
- **Multi-format corpus differential testing:** Replay golden game logs across formats (Standard, Commander, Draft/Sealed, Rule-0, Forged) against reference rule evaluators/oracles; fail closed on any divergence in legal action sets, stack resolution, or winner outcomes.

---

## 4. Zero-Escape Formal Proof Obligations

Pair rules and economy changes with zero-escape proofs (see `ef-formal-verification` for pinned tool versions and flags):

- **Kani (zero `kani::assume`):**
  - Bounded CR parser termination and panic freedom.
  - Mana payment overflow/underflow freedom.
  - Serialized-wire redaction non-leakage across seats and `DecklistVisibility::{Closed, Open}`.
  - Ante escrow and `SoulboundStarter` rejection paths (zero panic, zero unauthorized transfer).
- **Verus (unbounded `forall N`):**
  - Global `ObjectId` zone conservation across transitions (no duplicated or vanished cards).
  - Escrow mass conservation across lock, settle, and rollback for arbitrary participant counts.
  - Monotonic Commander damage and lethal `>= 21` invariants.
  - Bounded recursive subgame stack depth and arena conservation.
- **Lean 4 (`4.35.0`, zero `sorry`/ad-hoc `axiom`):**
  - Atomic settlement state-machine safety and liveness properties.
  - Non-interference theorems for closed-visibility information projection.

---

## 5. Sign-Off Checklist

- [ ] Server is sole authority; `bevy_replicon` outbound payloads pass per-seat serialized-wire leak proofs.
- [ ] `DecklistVisibility::{Closed, Open}` enforced fail-closed in bot trackers and observers.
- [ ] Lapidary Extraction preserves permanent grimoire designs and safe pocket items atomically.
- [ ] Opt-in unanimous Ante covers player, NPC, and environmental treaties with atomic escrow/rollback.
- [ ] `SoulboundStarter` floor cannot be staked, lost, or traded; tournament-normalized vs forged split enforced.
- [ ] CR, 1,000+ token, recursive subgame, and multi-format corpus differential suites pass offline.
- [ ] Kani (zero `kani::assume`), Verus (`forall N`), and Lean 4 obligations pass with zero escapes.
