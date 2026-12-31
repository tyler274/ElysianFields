//! Wave G189.2 integration tests for:
//! 1. General CR 111.10 token creation parser on spells (`Lingering Souls`,
//!    `Spectral Procession`, tapped creature tokens, multi-token `"and"`
//!    clauses, predefined artifact tokens `Clue`/`Food`/`Blood`/`Treasure`/
//!    `Map`/`Powerstone`, keyword grants `flying`/`vigilance`/`lifelink`).
//! 2. ETB and activated-ability token creation (respecting `{T}` and CR 602.2
//!    mana costs).
//! 3. CR 614.1c `"enters tapped"` for both lands (`Bojuka Bog`) and self-only
//!    non-land permanents (while rejecting global opponent-only modifiers).
//! 4. Honest count/tapped mismatches and unhydrated `heliod, sun-crowned`
//!    sentinel.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_xmage_log_oracle::build_oracle_hydration_map;
use ef_xmage_log_oracle::live_batch_executor::{
    LiveExecBucket, OracleHydration, execute_single_java_test,
    execute_single_java_test_with_hydration,
};

fn hydration_with(entries: &[(&str, &str)]) -> BTreeMap<String, OracleHydration> {
    let mut map = BTreeMap::new();
    for &(name, oracle) in entries {
        let _ = map.insert(
            name.to_ascii_lowercase(),
            OracleHydration {
                oracle_text: oracle.to_owned(),
                keywords: Vec::new(),
                subtypes: Vec::new(),
            },
        );
    }
    map
}

#[test]
fn spectral_procession_creates_three_flying_spirit_tokens() {
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 3);
        addCard(Zone.HAND, playerA, "Spectral Procession");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Spectral Procession");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Spirit Token", 3);
        assertPowerToughness(playerA, "Spirit Token", 1, 1);
        assertAbility(playerA, "Spirit Token", FlyingAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test(
        "Wave189SpectralProcessionTest.java",
        "testThreeFlyingSpirits",
        "CardTestPlayerBase",
        body,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn spell_creates_tapped_zombie_and_multi_keyword_tokens() {
    let hydration = hydration_with(&[(
        "shock",
        "Create two tapped 2/2 black Zombie creature tokens with vigilance and lifelink.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 1);
        addCard(Zone.HAND, playerA, "Shock");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Zombie Token", 2);
        assertPowerToughness(playerA, "Zombie Token", 2, 2);
        assertTapped(playerA, "Zombie Token", true);
        assertAbility(playerA, "Zombie Token", VigilanceAbility.getInstance(), true);
        assertAbility(playerA, "Zombie Token", LifelinkAbility.getInstance(), true);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave189TappedZombieTest.java",
        "testTappedZombiesWithKeywords",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn predefined_artifact_tokens_food_clue_blood_treasure_map_powerstone() {
    let hydration = hydration_with(&[
        ("shock", "Create a Food token and a Blood token."),
        (
            "lightning bolt",
            "Create a Map token and a Powerstone token.",
        ),
        ("giant growth", "Create a Treasure token and investigate."),
    ]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Mountain", 2);
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 1);
        addCard(Zone.HAND, playerA, "Shock");
        addCard(Zone.HAND, playerA, "Lightning Bolt");
        addCard(Zone.HAND, playerA, "Giant Growth");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Shock");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Lightning Bolt");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Giant Growth");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Food Token", 1);
        assertPermanentCount(playerA, "Blood Token", 1);
        assertPermanentCount(playerA, "Map Token", 1);
        assertPermanentCount(playerA, "Powerstone Token", 1);
        assertPermanentCount(playerA, "Treasure Token", 1);
        assertPermanentCount(playerA, "Clue Token", 1);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave189ArtifactTokensTest.java",
        "testPredefinedArtifactTokens",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn etb_and_activated_ability_create_tokens_respecting_tap_and_mana_cost() {
    let hydration = hydration_with(&[(
        "grizzly bears",
        "When Grizzly Bears enters, create a 1/1 colorless Thopter artifact creature token with flying. {1}, {T}: Create a 1/1 colorless Servo artifact creature token.",
    )]);
    let body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        activateAbility(1, PhaseStep.PRECOMBAT_MAIN, playerA, "{1}, {T}: Create a 1/1 colorless Servo artifact creature token.");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Thopter Token", 1);
        assertAbility(playerA, "Thopter Token", FlyingAbility.getInstance(), true);
        assertPermanentCount(playerA, "Servo Token", 1);
        assertTapped(playerA, "Grizzly Bears", true);
        assertTappedCount("Forest", true, 3);
    "#;
    let res = execute_single_java_test_with_hydration(
        "Wave189EtbActivatedTokensTest.java",
        "testEtbAndActivatedTokens",
        "CardTestPlayerBase",
        body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(res.bucket, LiveExecBucket::Pass, "got {res:?}");
}

#[test]
fn cr_614_1c_enters_tapped_applies_to_lands_and_self_only_nonlands() {
    let land_body = r#"
        addCard(Zone.HAND, playerA, "Bojuka Bog");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bojuka Bog");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Bojuka Bog", true);
    "#;
    let r_land = execute_single_java_test(
        "Wave189BojukaBogTappedTest.java",
        "testLandEntersTapped",
        "CardTestPlayerBase",
        land_body,
    );
    assert_eq!(r_land.bucket, LiveExecBucket::Pass, "got {r_land:?}");

    let hydration = hydration_with(&[
        ("sol ring", "Sol Ring enters tapped."),
        (
            "grizzly bears",
            "Creatures your opponents control enter tapped.",
        ),
    ]);
    let nonland_body = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Forest", 3);
        addCard(Zone.HAND, playerA, "Sol Ring");
        addCard(Zone.HAND, playerA, "Grizzly Bears");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Sol Ring");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Grizzly Bears");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Sol Ring", true);
        assertTapped(playerA, "Grizzly Bears", false);
    "#;
    let r_nonland = execute_single_java_test_with_hydration(
        "Wave189NonLandTappedTest.java",
        "testSelfOnlyNonLandEntersTapped",
        "CardTestPlayerBase",
        nonland_body,
        &BTreeMap::new(),
        &hydration,
    );
    assert_eq!(r_nonland.bucket, LiveExecBucket::Pass, "got {r_nonland:?}");
}

#[test]
fn wave31_honest_mismatches_and_unhydrated_sentinel() {
    let bad_count = r#"
        addCard(Zone.BATTLEFIELD, playerA, "Plains", 3);
        addCard(Zone.HAND, playerA, "Spectral Procession");
        castSpell(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Spectral Procession");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertPermanentCount(playerA, "Spirit Token", 5);
    "#;
    let r1 = execute_single_java_test(
        "Wave189TokenMismatchTest.java",
        "testWrongTokenCount",
        "CardTestPlayerBase",
        bad_count,
    );
    assert_eq!(r1.bucket, LiveExecBucket::EngineMismatch, "got {r1:?}");
    assert_eq!(r1.primary_reason, "assertPermanentCount:exp=5:act=3");

    let bad_tap = r#"
        addCard(Zone.HAND, playerA, "Bojuka Bog");
        playLand(1, PhaseStep.PRECOMBAT_MAIN, playerA, "Bojuka Bog");
        setStopAt(1, PhaseStep.END_TURN);
        execute();
        assertTapped(playerA, "Bojuka Bog", false);
    "#;
    let r2 = execute_single_java_test(
        "Wave189TapMismatchTest.java",
        "testWrongTapState",
        "CardTestPlayerBase",
        bad_tap,
    );
    assert_eq!(r2.bucket, LiveExecBucket::EngineMismatch, "got {r2:?}");
    assert_eq!(r2.primary_reason, "assertTapped:exp=false:act=Some(true)");

    let map = build_oracle_hydration_map(&[]);
    assert!(
        !map.contains_key("heliod, sun-crowned"),
        "sentinel card must remain unhydrated"
    );
}
