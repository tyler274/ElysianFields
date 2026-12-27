# Currency Wars Market Order Book and Fee Bounds

Pure-integer, zero-Bevy module in
`crates/ef-currency-wars-market/src/market_order_book_and_fee_bounds.rs`.

## Guarantees

1. **Fee ceiling clamping (`clamp_market_fee_bps_pure`)**:
   - Reuses `BPS_DENOMINATOR` (`10_000`) from `crate::auction`.
   - Clamps raw market trade fees to `0..=2_000` bps (`20.00%`).
2. **Order price/quantity validation (`validate_order_gross_pure`)**:
   - Rejects zero price, zero quantity, prices above `1_000_000_000`,
     quantities above `1_000_000`, and `u64` gross multiplication overflow.
3. **Exact trade fee conservation (`settle_trade_fee_pure`)**:
   - Computes fee in `u128` floor arithmetic and enforces
     `seller_net + fee == gross` unconditionally with zero mint or loss.
4. **Kani harnesses (zero assumption-escape primitives)**:
   - `prove_trade_fee_settlement_conserves_exact_gross`
   - `prove_order_validation_bounds_and_overflow_safe`
