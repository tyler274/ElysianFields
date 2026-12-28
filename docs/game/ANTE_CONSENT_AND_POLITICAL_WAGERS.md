# Ante Consent, Forged Normalization, and Political Wagers

Pure-ASCII specification for opt-in unanimous ante wagering, forged variant format
normalization, unlosable starter-deck floor protection, and escrow-backed political
treaty enforcement across the ruleset, dedicated-server, politics, and collection crates.

## 1. Format Ruleset Defaults and Rule-0 Hashing

In `ef-format-ruleset-engine`:

- `AnteRulesetMode`:
  - `Disabled` (default): matches never escrow or transfer cards.
  - `EnabledUnanimousOnly`: opt-in wagering requiring explicit consent from every
    human/wagering seat before match start.
- `ForgedVariantPolicy`:
  - `TournamentNormalized` (default): forged power, toughness, and extra ability-slot
    bonuses are zeroed; cosmetic `shimmer_tier` and badge metadata remain preserved.
  - `ForgedEnabled`: full forged ascendancy bonuses apply for roguelike, PvPvE, and
    Rule-0 pods.
- Both fields live on `LobbyRulesetOverride` (optional) and `EffectiveRuleset`
  (fail-closed `#[serde(default)]`), emit `Rule0DiffKind::AnteModeChanged` /
  `Rule0DiffKind::ForgedVariantPolicyChanged` when overridden, and are hashed into
  `compute_ruleset_hash(&effective)` (`|AM:...` and `|FV:...`).
- `DecklistVisibility` (`Closed` default / `Open`) remains untouched and independent.

## 2. Unlosable Soulbound Starter Deck Floor

In `ef-deck-collection-manager`:

- `CollectionCardProvenance`:
  - `SoulboundStarter`: sticky provenance immune to `AnteWager`, `Trade`, `Theft`,
    `BetrayalDrop`, `RaidWipeDrop`, and `Sacrifice`.
  - `EarnedTradable` (default): transferable when the starter-deck floor remains intact.
  - `ForgedVariant`: transferable gem-forged card when the starter-deck floor remains intact.
- `legal_starter_deck_count(collection, starter_decks)` counts how many complete starter
  decks remain covered by owned copies.
- `can_stake_or_trade(collection, card_name, qty, provenance, starter_decks)` fails closed
  if a card is `SoulboundStarter`, if `qty == 0` or `owned < qty`, or if removing `qty`
  copies would leave fewer than `MIN_LEGAL_STARTER_DECK_FLOOR` (`1`) legal starter decks.

## 3. Political, NPC, and Environmental Treaty Wagers

In `ef-mtg-politics`:

- `WagerEnforcementMode`:
  - `PlayerNegotiated`: minimum 2 opted-in parties; breach forfeits to counterparty (`0` fee).
  - `NpcEnforced { broker_id, fee_bps }`: minimum 2 opted-in parties; broker fee clamped to
    `0..=10_000` BPS.
  - `EnvironmentalEnforced { hazard_id, toll_label }`: minimum 1 opted-in party; breach
    forfeits to hazard (`beneficiary: None`, `0` fee).
- `BindingTreatyWager` links a `DealId` on `PoliticsBoard` to `EscrowStakeRef` entries.
- Locking checks active deal status, party membership, unanimous opt-in consent, unique
  card/mineral IDs, and non-empty stakes.
- Breach enforcement synchronizes with `PoliticsBoard::report_breach`, emits a
  `ViolationPenaltyRecord`, and enforces single-shot settlement (`AlreadySettled` on replay).

## 4. Dedicated-Server Consent, Escrow, and Single-Shot Settlement

In `ef-commander-dedicated-server`:

- Wire messages:
  - `DedicatedClientMsg::SetAnteConsent { opted_in }`
  - `DedicatedClientMsg::SubmitAnteStake { cards, legal_starter_deck_count }`
  - `DedicatedServerMsg::AnteStatusUpdated { room_id, ante_mode, forged_variant_policy, escrow_state, seats, settlement_ledger }`
- Changing any seat's stake resets other seats' `opted_in` flags (anti-bait-and-switch).
- Match start under `AnteRulesetMode::EnabledUnanimousOnly` fails closed if any human or
  wagering seat has not opted in, if any card is `SoulboundStarter`, if duplicate card
  instance IDs appear across stakes, or if any wagering seat has `< 1` legal starter deck.
- `AnteStatusUpdated` carries only counts and format-normalized stake stats with zero
  cross-seat disclosure of unplayed decklists.
- On match completion, `RoomAnteState::settle_once` executes atomically at most once,
  transitioning `Locked` to `Settled` (winner claim) or `Refunded` (draw/no winner).
