# G140 Currency Wars Market QA Report

## Scope

- Crate: `ef-currency-wars-market`
- Owned test file: `crates/ef-currency-wars-market/tests/g140_currency_wars_market_qa_tests.rs`
- Owned doc file: `docs/game/G140_CURRENCY_WARS_MARKET_QA.md`
- Source edits: none

## Verified Invariants

1. **Order Quotes, Fee Clamping, and Conservation**
   - Verified `validate_order_gross_pure` accepts exact upper bounds (`MAX_ORDER_UNIT_PRICE`, `MAX_ORDER_QUANTITY`, and their product), rejects zero price/quantity, and round-trips `OrderGrossQuote` via JSON.
   - Verified `clamp_market_fee_bps_pure` clamps at `MAX_MARKET_FEE_BPS` (2,000 bps) and `settle_trade_fee_pure` satisfies exact `seller_net + fee == gross` across `0`, `1`, `5`, `10_000`, and `u64::MAX`.
   - Verified `split_burn_amount` widens via `u128` without overflow at `u64::MAX`.
2. **Blind Auction Validation, Unsold Lots, and Full-Burn Conservation**
   - Verified `BlindAuction::open` rejects `burn_bps > 10_000`, empty lots, whitespace `lot_id`, zero `reserve_price`, and duplicate `lot_id`.
   - Verified lifecycle guards (`AuctionNotOpen`, `AuctionAlreadyOpen`, `SeatNotFound`), unsold lot outcomes (`winner: None`, empty refunds), 100% burn settlement (`burned == 12`, `bank` unchanged), and empty `seat_hp` tie-breaking without panics.
3. **Ledger Bounds, Star-Merge, Equipment, Pool, and Bond Invariants**
   - Verified `GoldLedger::new` rejects 0 seats, 9 seats, duplicate seats, and `u64::MAX` genesis overflow.
   - Verified `ZeroAmount`, `SelfTransfer`, `BankInsufficient`, `EscrowInsufficient`, and `pay_wallet_to_burn` conservation.
   - Verified `StarRank::sell_value` for cost 1 vs cost > 1, `MAX_EQUIPMENT_SLOTS` (3) enforcement, `DeploymentCapReached`, `remove_unit` returning equipped items to stash, `UnitNotFound`, `SharedUnitPool` depletion/return, and `BondTrait::ALL` / `BondTier` threshold scaling.
4. **Deterministic Digest Parity and Sensitivity**
   - Verified `CurrencyWarsMarket::state_digest()` matches across identical seeds, diverges across adjacent seeds, and reacts to `advance_round`, `set_seat_hp`, and `open_auction`.
   - Verified `buy_shop_offer` rejects `InvalidShopSlot` and `OfferAlreadySold`.
   - Verified `run_currency_wars_market_showcase()` produces identical `report_digest` across runs with `all_checks_passed == true`.

## Verification

Gates run offline with `CARGO_BUILD_JOBS=2 -j 2 --offline --locked`:

- `cargo fmt -p ef-currency-wars-market -- --check`
- `cargo clippy -j 2 -p ef-currency-wars-market --all-targets --offline --locked -- -D warnings`
- `cargo check -j 2 --target wasm32-unknown-unknown -p ef-currency-wars-market --offline --locked`
- `cargo test -j 2 -p ef-currency-wars-market --offline --locked`
- `python3 scripts/check_wall.py`
- `python3 scripts/audit_dry_duplication.py --ratchet formal/dry-ratchet.json --fail-on-regression`
- Clean-room scan (pure ASCII, zero forbidden paths/tokens, zero duplicate hash helpers, zero AI attribution)
