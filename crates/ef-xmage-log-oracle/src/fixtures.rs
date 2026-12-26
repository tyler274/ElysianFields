//! Bundled offline fixtures for XMage 1v1, XMage 4p Commander, Card-Forge, MTGO/MORT, and Cockatrice.

/// Representative XMage `CardTestPlayerBase` 1v1 test exercising Lightning Bolt, combat, and assertions.
pub const XMAGE_1V1_BOLT_COMBAT_TEST: &str = r#"
package org.mage.test.cards.single;

public class LightningBoltCombatTest extends CardTestPlayerBase {
    @Test
    public void testBoltAndBearCombat() {
        // Setup battlefield and hands
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.HAND, playerA, "Lightning Bolt", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Grizzly Bears", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Wall of Wood", 1);
        addCard(Zone.HAND, playerB, "Forest", 1);

        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt", playerB);
        setChoice(playerA, "Yes");
        addTarget(playerA, playerB);
        attack(1, playerA, "Grizzly Bears", playerB);
        block(1, playerB, "Wall of Wood", "Grizzly Bears");

        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertLife(playerA, 20);
        assertLife(playerB, 17);
        assertPermanentCount(playerA, "Mountain", 2);
        assertPermanentCount(playerA, "Grizzly Bears", 1);
        assertGraveyardCount(playerA, 1);
        assertHandCount(playerB, 1);
        assertPowerToughness(playerA, "Grizzly Bears", 2, 2);
    }
}
"#;

/// Representative XMage `CardTestMultiPlayerBase` 4-player Commander test.
pub const XMAGE_4P_COMMANDER_TEST: &str = r#"
package org.mage.test.cards.commander;

public class CommanderPodParityTest extends CardTestMultiPlayerBase {
    @Test
    public void testFourPlayerSolRingPod() {
        addCard(Zone.BATTLEFIELD, playerA, "Command Tower", 1);
        addCard(Zone.BATTLEFIELD, playerA, "Sol Ring", 1);
        addCard(Zone.COMMAND, playerA, "Atraxa, Praetors' Voice", 1);
        addCard(Zone.BATTLEFIELD, playerB, "Island", 2);
        addCard(Zone.BATTLEFIELD, playerC, "Forest", 2);
        addCard(Zone.BATTLEFIELD, playerD, "Mountain", 2);

        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sol Ring", "Add {C}{C}");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Atraxa, Praetors' Voice");
        setLife(playerB, 34);
        setStopAt(1, PhaseStep.END_TURN);
        execute();

        assertLife(playerA, 40);
        assertLife(playerB, 34);
        assertLife(playerC, 40);
        assertLife(playerD, 40);
        assertPermanentCount(playerA, "Sol Ring", 1);
        assertWon(playerA);
    }
}
"#;

/// Representative Card-Forge 1v1 text game log.
pub const CARD_FORGE_1V1_LOG: &str = r#"
# Card-Forge transcript fixture
Turn: 1 (PlayerA)
Phase: Precombat Main
PlayerA plays Mountain.
PlayerA casts Lightning Bolt targeting PlayerB.
PlayerB loses 3 life (now 17).
PlayerA puts Lightning Bolt from Stack into Graveyard.
Phase: Declare Attackers
PlayerA attacks with Grizzly Bears against PlayerB.
Phase: Declare Blockers
PlayerB blocks Grizzly Bears with Wall of Wood.
PlayerA draws 1 card.
PlayerA puts +1/+1 counter on Grizzly Bears.
PlayerA wins the game.
"#;

/// Representative Card-Forge 4-player Commander game log.
pub const CARD_FORGE_4P_COMMANDER_LOG: &str = r#"
# Card-Forge 4p Commander transcript fixture
Turn: 1 (PlayerA)
Phase: Precombat Main
PlayerA plays Sol Ring.
PlayerA activates Sol Ring.
Turn: 1 (PlayerB)
PlayerB draws 1 card.
PlayerB loses 4 life (now 36).
Turn: 1 (PlayerC)
PlayerC draws 1 card.
Turn: 1 (PlayerD)
PlayerD has lost the game.
PlayerA wins the game.
"#;

/// Representative MTGO / MORT 1v1 text game log.
pub const MTGO_MORT_1V1_LOG: &str = r#"
[Turn 1 - PlayerA]
PlayerA plays Mountain.
PlayerA casts Lightning Bolt targeting PlayerB.
PlayerB loses 3 life (Life: 17).
PlayerA puts Lightning Bolt from Stack into Graveyard.
PlayerA attacks PlayerB with Grizzly Bears.
PlayerB blocks Grizzly Bears with Wall of Wood.
PlayerA puts +1/+1 counter on Grizzly Bears.
PlayerA draws a card.
PlayerA wins the game.
"#;

/// Representative Cockatrice 1v1 text game log.
pub const COCKATRICE_1V1_LOG: &str = r#"
[T1] [Main1] PlayerA: plays Mountain
[T1] [Main1] PlayerA: casts Lightning Bolt targeting PlayerB
[T1] [Main1] PlayerB: changes life by -3 (17)
[T1] [Main1] PlayerA: moves Lightning Bolt from stack to graveyard
[T1] [Combat] PlayerA: attacks with Grizzly Bears
[T1] [Blockers] PlayerB: blocks Grizzly Bears with Wall of Wood
[T1] [End] PlayerA: puts +1/+1 counter on Grizzly Bears
[T1] [End] PlayerA: draws 1 card
[T1] [End] PlayerA: wins
"#;

/// Representative divergent MTGO log (PlayerB ends at 16 life instead of 17).
pub const MTGO_MORT_DIVERGENT_LOG: &str = r#"
[Turn 1 - PlayerA]
PlayerA plays Mountain.
PlayerA casts Lightning Bolt targeting PlayerB.
PlayerB loses 4 life (Life: 16).
PlayerA puts Lightning Bolt from Stack into Graveyard.
PlayerA wins the game.
"#;
