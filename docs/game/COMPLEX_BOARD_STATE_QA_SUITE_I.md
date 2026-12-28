# Complex Board-State QA Torture Suite I

`ef-qa-corpus-extended::complex_board_state_qa` exercises five demanding multiplayer board-state scenarios by reusing existing `ef-mtg-rules`, `ef-mtg-mechanics`, and `ef-pvpve-betrayal-engine` primitives with zero Bevy dependencies, zero floats, zero `unsafe`, and full `wasm32-unknown-unknown` compatibility.

## Scenarios

- **Scenario A (Token Swarm & Board-Wipe SBA Cleanup)**: Spawns 240 tokens (160 creature + 80 treasure) via `TokenStackLedger` and individual `ObjectId` zone sets, wipes all tokens, and verifies exact conservation (`surviving + destroyed == spawned`), zero surviving tokens, and zero dangling token IDs.
- **Scenario B (Deep 12-Item 4-Seat LIFO Stack)**: Pushes 12 interleaved spells, triggers, copies, and counterspells across 4 seats onto `ef_mtg_rules::Stack`, counters spell IDs `9` and `3`, and asserts exact LIFO resolution order `[12, 11, 10, 8, 7, 6, 5, 4, 2, 1]`.
- **Scenario C (Contested Stack Smart Auto-Pass)**: Verifies `decide_autopass_priority` auto-passes only when the active priority holder has `0` legal actions and auto-pass enabled, while seats with instant-speed interaction, non-holders, and disabled holders retain priority.
- **Scenario D (Simultaneous Legend Rule + Saga + DFC)**: Resolves 3 duplicate legends down to exactly 1 survivor (`CR 704.5j`), holds a final-chapter Saga on the stack then sacrifices it once cleared (`CR 704.5s`), and transforms a DFC (`CR 712`) without mutating its `ObjectId`.
- **Scenario E (Monarch + Goad + Ante Starter Immunity)**: Checks Monarch crown transfer on unblocked combat damage, Goad attack-target restriction, non-unanimous Ante blocking, and unconditional preservation of `StarterDeckProtected`, `LearnedDesignProtected`, and `BankedStashProtected` slots under betrayal/elimination.

## Formal Proof Harnesses

- `kani_token_wipe_conservation_and_autopass_safety`: unconditional conservation + auto-pass safety proof.
- `kani_monarch_goad_and_starter_card_immunity`: unconditional Monarch transfer, Goad legality, and protected slot preservation proof across all 5 `SeatExtractionOutcome` variants.
