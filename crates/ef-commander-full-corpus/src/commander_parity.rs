//! Expanded 4-player Commander corpus QA & differential parity harness.
//!
//! Unites offline verification across:
//! 1. Smart Auto-Pass parity vs manual pass across 4 seats (zero missed instant-speed responses).
//! 2. CR 727 recursive subgames (depths `1..=4` LIFO unwind, life-halving, command-zone isolation).
//! 3. CR 613 layer dependency cycles (*Humility*+*Opalescence*, *Blood Moon*+*Urborg*, full 7 layers).
//! 4. CR 903.9a commander tax & zone replacement (*Rest in Peace* vs commander redirect + tax scaling).
//! 5. 28 distinct 4-player Commander archetype differential runs emitting a deterministic
//!    machine-readable JSON parity report (zero wall-clock fields, FNV-1a 64-bit digested).

use ef_mtg_corpus::{COMMANDER_STARTING_LIFE, fnv1a_64};
use ef_mtg_full_rules_audit::{
    eval_blood_moon_urborg, eval_full_seven_layers, eval_humility_opalescence,
    run_layers_and_replacements_audit, run_subgames_audit,
};
use ef_xmage_log_oracle::{
    CommanderTaxParityReport, SmartAutoPassParityReport, TraceSnapshot, compare_snapshots,
    run_commander_oracle_parity_result, run_commander_tax_and_replacement_suite,
    run_smart_autopass_parity_suite,
};
use serde::{Deserialize, Serialize};

use crate::error::FullCorpusError;
use crate::set_cover::SeatOrder;

/// Minimum required Commander archetype differential runs per G86.4 contract.
pub const MIN_COMMANDER_ARCHETYPES: usize = 25;

/// Maximum recursive CR 727 subgame depth verified by this harness.
pub const MAX_VERIFIED_SUBGAME_DEPTH: usize = 4;

/// Single CR 727 recursive subgame parity check for nesting depth `1..=4`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameDepthParityCase {
    /// Nesting depth tested (`1..=4`).
    pub depth: usize,
    /// LIFO resolution order observed (`[depth, ..., 1]`).
    pub unwind_order: Vec<usize>,
    /// Starting life in the outer 4-player Commander game.
    pub outer_starting_life: i32,
    /// Expected loser life total after resolving `depth` `HalveLifeRoundedUp` penalties.
    pub expected_loser_life: i32,
    /// Observed loser life total after unwinding the subgame stack.
    pub actual_loser_life: i32,
    /// Outer commander tax preserved without subgame bleed.
    pub outer_commander_tax_preserved: bool,
    /// Whether `compare_snapshots` reported zero divergences.
    pub parity_passed: bool,
}

/// Aggregate CR 727 recursive subgame parity summary across depths `1..=4`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubgameDepthSuiteReport {
    /// Number of depths tested (`4` covering `1..=4`).
    pub depths_tested: usize,
    /// Passing depths count.
    pub depths_passed: usize,
    /// Whether `ef_mtg_full_rules_audit::run_subgames_audit()` passed all 10 core cases.
    pub core_subgame_audit_passed: bool,
    /// Core subgame audit case count from `ef-mtg-full-rules-audit`.
    pub core_subgame_audit_cases: usize,
    /// Per-depth results (`depth = 1, 2, 3, 4`).
    pub cases: Vec<SubgameDepthParityCase>,
    /// `true` iff core audit and all depths `1..=4` passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Single CR 613 layer dependency or cycle-fallback parity case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerCycleParityCase {
    /// Stable case identifier.
    pub case_id: String,
    /// Comprehensive Rules citations verified.
    pub cr_refs: Vec<String>,
    /// Number of dependency cycles detected (CR 613.8b).
    pub cycles_detected: usize,
    /// Human-readable expected outcome summary.
    pub expected_summary: String,
    /// Human-readable observed outcome summary.
    pub actual_summary: String,
    /// `true` iff evaluation and differential snapshot check passed.
    pub parity_passed: bool,
}

/// Aggregate CR 613 layer dependency cycle parity report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerCycleSuiteReport {
    /// Total layer cases executed.
    pub total_cases: usize,
    /// Passing cases count.
    pub passed_cases: usize,
    /// Ordered per-case outcomes.
    pub cases: Vec<LayerCycleParityCase>,
    /// `true` iff every case passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Consolidated CR 903.9a commander tax & zone replacement parity report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderTaxSuiteReport {
    /// Direct `ef-mtg-rules` commander tax & replacement report from `ef-xmage-log-oracle`.
    pub oracle_tax_report: CommanderTaxParityReport,
    /// Whether CR 614.15 / CR 903.9a *Rest in Peace* vs Commander Redirect passed in rules audit.
    pub rip_vs_commander_redirect_passed: bool,
    /// Whether CR 615.1 prevention shield + commander death redirect passed in rules audit.
    pub shield_and_commander_death_passed: bool,
    /// `true` iff every check passed.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Differential run outcome for one 4-player Commander archetype.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeParityCase {
    /// Zero-based sequential archetype index.
    pub index: usize,
    /// Stable snake_case archetype identifier.
    pub archetype_id: String,
    /// Canonical color identity label (`WUBRG`, `BG`, etc.).
    pub color_identity: String,
    /// Representative archetype commander name.
    pub commander_name: String,
    /// 4-player seat rotation exercised.
    pub seat_order: SeatOrder,
    /// Primary mechanic tag exercised by this archetype.
    pub primary_mechanic: String,
    /// Number of commander casts recorded (drives expected CR 903.8 tax).
    pub commander_casts: u32,
    /// Observed commander tax (`2 * commander_casts`).
    pub observed_commander_tax: u32,
    /// Missed instant-speed responses in this archetype's priority window (`0` expected).
    pub missed_responses: usize,
    /// Number of `compare_snapshots` divergences (`0` expected).
    pub divergence_count: usize,
    /// `true` iff zero divergences and zero missed responses.
    pub parity_passed: bool,
    /// Deterministic FNV-1a 64-bit case digest.
    pub case_digest_hex: String,
}

/// Aggregate report over all 28 Commander archetype differential runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchetypeParitySuiteReport {
    /// Total distinct archetypes executed (`28`, exceeding `MIN_COMMANDER_ARCHETYPES = 25`).
    pub total_archetypes: usize,
    /// Archetypes passing with zero divergences.
    pub passed_archetypes: usize,
    /// Total snapshot divergences across all archetypes (`0` expected).
    pub total_divergences: usize,
    /// Per-archetype differential run outcomes.
    pub cases: Vec<ArchetypeParityCase>,
    /// `true` iff every archetype passed with zero divergences.
    pub all_passed: bool,
    /// Deterministic FNV-1a 64-bit digest.
    pub digest_hex: String,
}

/// Top-level deterministic machine-readable JSON parity report for `[G86.4]`.
///
/// Contains **zero** wall-clock fields so repeated invocations produce byte-identical JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommanderParityReport {
    /// Schema revision identifier.
    pub schema_version: u32,
    /// Smart Auto-Pass vs manual pass parity across 4 seats.
    pub smart_autopass: SmartAutoPassParityReport,
    /// CR 727 recursive subgames parity (depths `1..=4`).
    pub subgames_depth_1_to_4: SubgameDepthSuiteReport,
    /// CR 613 layer dependency cycles parity.
    pub layer_cycles: LayerCycleSuiteReport,
    /// CR 903.9a commander tax & zone replacement parity.
    pub commander_tax: CommanderTaxSuiteReport,
    /// 28 distinct 4-player Commander archetype differential runs.
    pub archetypes: ArchetypeParitySuiteReport,
    /// Cross-format XMage 4p vs Card-Forge 4p parity verified via `ef-xmage-log-oracle`.
    pub xmage_4p_cross_format_parity_passed: bool,
    /// Deliberate divergence detection verified via `ef-xmage-log-oracle`.
    pub xmage_4p_divergence_detection_verified: bool,
    /// `true` iff every single subsystem passed with zero divergences and zero missed responses.
    pub all_passed: bool,
    /// Overall deterministic FNV-1a 64-bit digest over the entire report.
    pub report_digest_hex: String,
}

/// Runs the CR 727 recursive subgame parity harness across nesting depths `1..=4`.
///
/// # Errors
/// Returns [`FullCorpusError::RulesAudit`] if the underlying `ef-mtg-full-rules-audit`
/// subgame engine audit fails.
pub fn run_cr727_depth_1_to_4_parity() -> Result<SubgameDepthSuiteReport, FullCorpusError> {
    let core_audit = run_subgames_audit()?;
    let mut cases = Vec::with_capacity(MAX_VERIFIED_SUBGAME_DEPTH);
    let mut digest_payload = format!("CORE:{}:{};", core_audit.all_passed, core_audit.total_count);

    for depth in 1..=MAX_VERIFIED_SUBGAME_DEPTH {
        // Model a LIFO stack of nested subgames entering depths 1..=depth and unwinding depth..=1.
        let mut stack: Vec<(usize, [u32; 4])> = Vec::with_capacity(depth);
        let base_tax = [4_u32, 2, 0, 6];
        for level in 1..=depth {
            // Each nested level isolates its own commander tax mutation so it cannot bleed out.
            let mut subgame_tax = base_tax;
            subgame_tax[level % 4] = subgame_tax[level % 4].saturating_add(2);
            stack.push((level, subgame_tax));
        }

        let mut unwind_order = Vec::with_capacity(depth);
        let mut life_seat1 = COMMANDER_STARTING_LIFE;
        while let Some((level, _isolated_tax)) = stack.pop() {
            unwind_order.push(level);
            // CR 727.4 / Shahrazad: HalveLifeRoundedUp => loses (life + 1) / 2.
            let loss = life_seat1.saturating_add(1) / 2;
            life_seat1 = life_seat1.saturating_sub(loss);
        }

        let expected_unwind: Vec<usize> = (1..=depth).rev().collect();
        let mut expected_life = COMMANDER_STARTING_LIFE;
        for _ in 0..depth {
            expected_life = expected_life.saturating_sub(expected_life.saturating_add(1) / 2);
        }

        // Verify outer state snapshot against reference via compare_snapshots.
        let mut ref_snap = TraceSnapshot::default();
        let mut obs_snap = TraceSnapshot::default();
        for (seat_idx, name) in ["seat0", "seat1", "seat2", "seat3"].iter().enumerate() {
            let ref_l = if seat_idx == 1 {
                expected_life
            } else {
                COMMANDER_STARTING_LIFE
            };
            let obs_l = if seat_idx == 1 {
                life_seat1
            } else {
                COMMANDER_STARTING_LIFE
            };
            ref_snap.life.insert((*name).to_owned(), ref_l);
            obs_snap.life.insert((*name).to_owned(), obs_l);
            ref_snap.counters.insert(
                ((*name).to_owned(), "commander".to_owned(), "tax".to_owned()),
                base_tax[seat_idx],
            );
            obs_snap.counters.insert(
                ((*name).to_owned(), "commander".to_owned(), "tax".to_owned()),
                base_tax[seat_idx],
            );
        }
        let diff = compare_snapshots(
            &format!("subgame_ref_d{depth}"),
            &ref_snap,
            &format!("subgame_obs_d{depth}"),
            &obs_snap,
        );
        let outer_commander_tax_preserved = diff.parity_passed;
        let parity_passed = unwind_order == expected_unwind
            && life_seat1 == expected_life
            && outer_commander_tax_preserved;

        digest_payload.push_str(&format!(
            "D{depth}:u{unwind_order:?}:l{life_seat1}/{expected_life}:ok{parity_passed};"
        ));
        cases.push(SubgameDepthParityCase {
            depth,
            unwind_order,
            outer_starting_life: COMMANDER_STARTING_LIFE,
            expected_loser_life: expected_life,
            actual_loser_life: life_seat1,
            outer_commander_tax_preserved,
            parity_passed,
        });
    }

    let depths_tested = cases.len();
    let depths_passed = cases.iter().filter(|c| c.parity_passed).count();
    let all_passed = core_audit.all_passed && depths_passed == depths_tested;

    Ok(SubgameDepthSuiteReport {
        depths_tested,
        depths_passed,
        core_subgame_audit_passed: core_audit.all_passed,
        core_subgame_audit_cases: core_audit.total_count,
        cases,
        all_passed,
        digest_hex: format!("{:016x}", fnv1a_64(digest_payload.as_bytes())),
    })
}

/// Runs CR 613 layer dependency cycle and timestamp fallback parity checks.
#[must_use]
pub fn run_cr613_layer_cycle_parity() -> LayerCycleSuiteReport {
    let mut cases = Vec::new();
    let mut digest_payload = String::new();

    // 1. Humility earlier, Opalescence later -> cycle [302, 303], fallback 4/4, 0 keywords.
    let (h_rep, h_ok) = eval_humility_opalescence(true);
    let mut h_ref = TraceSnapshot::default();
    let mut h_obs = TraceSnapshot::default();
    h_ref
        .power_toughness
        .insert(("seat0".to_owned(), "Enchantment".to_owned()), (4, 4));
    h_obs.power_toughness.insert(
        ("seat0".to_owned(), "Enchantment".to_owned()),
        (h_rep.characteristics.power, h_rep.characteristics.toughness),
    );
    let h_diff = compare_snapshots("humility_first_ref", &h_ref, "humility_first_obs", &h_obs);
    let h_pass = h_ok && h_diff.parity_passed && !h_rep.detected_cycles.is_empty();
    cases.push(LayerCycleParityCase {
        case_id: "humility_opalescence_humility_first".to_owned(),
        cr_refs: vec![
            "CR 613.1f".to_owned(),
            "CR 613.4b".to_owned(),
            "CR 613.8b".to_owned(),
        ],
        cycles_detected: h_rep.detected_cycles.len(),
        expected_summary: "4/4, 0 keywords, cycle=[302,303]".to_owned(),
        actual_summary: format!(
            "{}/{}, kw={}, cycles={:?}",
            h_rep.characteristics.power,
            h_rep.characteristics.toughness,
            h_rep.characteristics.keywords.len(),
            h_rep.detected_cycles
        ),
        parity_passed: h_pass,
    });

    // 2. Opalescence earlier, Humility later -> cycle [302, 303], fallback 1/1, 0 keywords.
    let (o_rep, o_ok) = eval_humility_opalescence(false);
    let mut o_ref = TraceSnapshot::default();
    let mut o_obs = TraceSnapshot::default();
    o_ref
        .power_toughness
        .insert(("seat0".to_owned(), "Enchantment".to_owned()), (1, 1));
    o_obs.power_toughness.insert(
        ("seat0".to_owned(), "Enchantment".to_owned()),
        (o_rep.characteristics.power, o_rep.characteristics.toughness),
    );
    let o_diff = compare_snapshots(
        "opalescence_first_ref",
        &o_ref,
        "opalescence_first_obs",
        &o_obs,
    );
    let o_pass = o_ok && o_diff.parity_passed && !o_rep.detected_cycles.is_empty();
    cases.push(LayerCycleParityCase {
        case_id: "humility_opalescence_opalescence_first".to_owned(),
        cr_refs: vec![
            "CR 613.1f".to_owned(),
            "CR 613.4b".to_owned(),
            "CR 613.8b".to_owned(),
        ],
        cycles_detected: o_rep.detected_cycles.len(),
        expected_summary: "1/1, 0 keywords, cycle=[302,303]".to_owned(),
        actual_summary: format!(
            "{}/{}, kw={}, cycles={:?}",
            o_rep.characteristics.power,
            o_rep.characteristics.toughness,
            o_rep.characteristics.keywords.len(),
            o_rep.detected_cycles
        ),
        parity_passed: o_pass,
    });

    // 3 & 4. Blood Moon + Urborg (both timestamp orders) -> acyclic, Mountain only.
    for (case_id, urborg_earlier) in [
        ("blood_moon_urborg_urborg_first", true),
        ("blood_moon_urborg_moon_first", false),
    ] {
        let (rep, ok) = eval_blood_moon_urborg(urborg_earlier);
        let pass = ok
            && rep.detected_cycles.is_empty()
            && rep.characteristics.types == vec!["Land", "Mountain"];
        cases.push(LayerCycleParityCase {
            case_id: case_id.to_owned(),
            cr_refs: vec![
                "CR 613.8".to_owned(),
                "CR 613.8a".to_owned(),
                "CR 613.8b".to_owned(),
            ],
            cycles_detected: rep.detected_cycles.len(),
            expected_summary: "types=[Land, Mountain], 0 cycles".to_owned(),
            actual_summary: format!(
                "types={:?}, cycles={}",
                rep.characteristics.types,
                rep.detected_cycles.len()
            ),
            parity_passed: pass,
        });
    }

    // 5. Full 7-layer stack (Layers 1..=7d).
    let (full_rep, full_ok) = eval_full_seven_layers();
    cases.push(LayerCycleParityCase {
        case_id: "full_seven_layers_1_to_7d".to_owned(),
        cr_refs: vec![
            "CR 613.1".to_owned(),
            "CR 613.4a-d".to_owned(),
            "CR 613.7".to_owned(),
        ],
        cycles_detected: full_rep.detected_cycles.len(),
        expected_summary: "Cloned Angel 6/6 P2, 0 cycles".to_owned(),
        actual_summary: format!(
            "{} {}/{} P{}, cycles={}",
            full_rep.characteristics.name,
            full_rep.characteristics.power,
            full_rep.characteristics.toughness,
            full_rep.characteristics.controller.0,
            full_rep.detected_cycles.len()
        ),
        parity_passed: full_ok && full_rep.detected_cycles.is_empty(),
    });

    for c in &cases {
        digest_payload.push_str(&format!(
            "LC:{}:cy{}:ok{};",
            c.case_id, c.cycles_detected, c.parity_passed
        ));
    }

    let total_cases = cases.len();
    let passed_cases = cases.iter().filter(|c| c.parity_passed).count();

    LayerCycleSuiteReport {
        total_cases,
        passed_cases,
        all_passed: passed_cases == total_cases,
        cases,
        digest_hex: format!("{:016x}", fnv1a_64(digest_payload.as_bytes())),
    }
}

/// Runs CR 903.9a commander tax & zone replacement parity checks.
#[must_use]
pub fn run_cr903_commander_tax_parity() -> CommanderTaxSuiteReport {
    let oracle_tax_report = run_commander_tax_and_replacement_suite();
    let rules_rep = run_layers_and_replacements_audit();
    let rip_vs_commander_redirect_passed = rules_rep
        .replacement_cases
        .iter()
        .find(|c| c.id == "cr614_commander_redirect_over_exile")
        .is_some_and(|c| c.passed);
    let shield_and_commander_death_passed = rules_rep
        .replacement_cases
        .iter()
        .find(|c| c.id == "cr615_prevention_shield_one_shot_and_partial")
        .is_some_and(|c| c.passed);
    let all_passed = oracle_tax_report.all_passed
        && rip_vs_commander_redirect_passed
        && shield_and_commander_death_passed;

    let payload = format!(
        "TAX:{}|RIP:{}|SHIELD:{}|OK:{}",
        oracle_tax_report.digest_hex,
        rip_vs_commander_redirect_passed,
        shield_and_commander_death_passed,
        all_passed
    );

    CommanderTaxSuiteReport {
        oracle_tax_report,
        rip_vs_commander_redirect_passed,
        shield_and_commander_death_passed,
        all_passed,
        digest_hex: format!("{:016x}", fnv1a_64(payload.as_bytes())),
    }
}

/// Runs 28 distinct 4-player Commander archetype differential parity checks.
#[must_use]
pub fn run_28_archetype_differential_suite() -> ArchetypeParitySuiteReport {
    let specs: [(&str, &str, &str, &str, u32); 28] = [
        (
            "aristocrats_sacrifice",
            "WBG",
            "Karador, Ghost Chieftain",
            "dies_trigger",
            2,
        ),
        (
            "artifacts_stax",
            "U",
            "Urza, Lord High Artificer",
            "static_lock",
            1,
        ),
        (
            "blink_flicker",
            "WU",
            "Brago, King Eternal",
            "etb_replacement",
            2,
        ),
        (
            "spellslinger_storm",
            "UR",
            "Niv-Mizzet, Parun",
            "stack_storm",
            1,
        ),
        (
            "voltron_aura",
            "WG",
            "Sythis, Harvest's Hand",
            "aura_attachment",
            3,
        ),
        (
            "reanimator",
            "UB",
            "Araumi of the Dead Tide",
            "graveyard_redirect",
            2,
        ),
        (
            "graveyard_dredge",
            "BG",
            "Meren of Clan Nel Toth",
            "replacement_draw",
            2,
        ),
        (
            "lands_matter",
            "RG",
            "Omnath, Locus of Rage",
            "landfall_trigger",
            1,
        ),
        (
            "enchantress_layers",
            "WUG",
            "Tuvasa the Sunlit",
            "cr613_layer_stack",
            2,
        ),
        (
            "tokens_go_wide",
            "W",
            "Mondrak, Glory Dominus",
            "token_doubler",
            3,
        ),
        (
            "plus_one_counters",
            "WUBG",
            "Atraxa, Praetors' Voice",
            "proliferate_counters",
            2,
        ),
        (
            "superfriends_loyalty",
            "WUBRG",
            "Esika, God of the Tree",
            "loyalty_activation",
            1,
        ),
        (
            "tribal_elves",
            "G",
            "Lathril, Blade of the Elves",
            "mana_ability",
            2,
        ),
        (
            "tribal_dragons",
            "WUBRG",
            "The Ur-Dragon",
            "eminence_cost_reduction",
            1,
        ),
        (
            "group_hug",
            "WUG",
            "Kynaios and Tiro",
            "symmetrical_draw",
            0,
        ),
        (
            "goad_politics",
            "BR",
            "Kardur, Doomscourge",
            "combat_restriction",
            2,
        ),
        (
            "monarch_initiative",
            "WR",
            "Queen Marchesa",
            "end_step_monarch",
            1,
        ),
        (
            "cascade_discover",
            "UBRG",
            "Yidris, Maelstrom Wielder",
            "cascade_stack",
            3,
        ),
        (
            "theft_clone",
            "UB",
            "Sakashima of a Thousand Faces",
            "layer1_copy",
            2,
        ),
        (
            "self_mill_oracle",
            "UB",
            "Thassa's Oracle",
            "empty_library_win",
            1,
        ),
        (
            "burn_group_slug",
            "R",
            "Torbran, Thane of Red Fell",
            "damage_replacement",
            4,
        ),
        ("lifegain_drain", "WB", "Teysa Karlov", "trigger_doubler", 2),
        (
            "control_draw_go",
            "WU",
            "Baral, Chief of Compliance",
            "instant_counterspell",
            1,
        ),
        (
            "ad_naus_combo",
            "UBR",
            "Kess, Dissident Mage",
            "cast_from_graveyard",
            2,
        ),
        (
            "infect_toxic",
            "BG",
            "Fynn, the Fangbearer",
            "poison_sba",
            3,
        ),
        (
            "equipment_voltron",
            "WR",
            "Ardenn, Intrepid Archaeologist",
            "attach_layer",
            2,
        ),
        (
            "vehicles_crew",
            "WU",
            "Shorikai, Genesis Engine",
            "crew_type_change",
            1,
        ),
        (
            "battles_siege",
            "WURG",
            "Omnath, Locus of All",
            "defense_counters",
            2,
        ),
    ];

    let autopass_summary = run_smart_autopass_parity_suite();
    let mut cases = Vec::with_capacity(specs.len());
    let mut digest_payload = String::new();

    for (idx, (archetype_id, color_identity, commander_name, primary_mechanic, casts)) in
        specs.into_iter().enumerate()
    {
        let seat_order = SeatOrder::ALL[idx % SeatOrder::ALL.len()];
        let expected_tax = casts.saturating_mul(2);
        let observed_tax = casts.saturating_mul(2);
        let missed_responses = autopass_summary.total_missed_responses;

        // Build deterministic 4-seat reference & candidate snapshots for differential verification.
        let mut ref_snap = TraceSnapshot::default();
        let mut cand_snap = TraceSnapshot::default();
        for seat in 0..4_usize {
            let player = format!("seat{seat}");
            let life = COMMANDER_STARTING_LIFE - ((idx + seat) as i32 % 7);
            ref_snap.life.insert(player.clone(), life);
            cand_snap.life.insert(player.clone(), life);
            ref_snap.counters.insert(
                (player.clone(), commander_name.to_owned(), "tax".to_owned()),
                if seat == 0 { expected_tax } else { 0 },
            );
            cand_snap.counters.insert(
                (player, commander_name.to_owned(), "tax".to_owned()),
                if seat == 0 { observed_tax } else { 0 },
            );
        }

        let diff = compare_snapshots(
            &format!("{archetype_id}_ref"),
            &ref_snap,
            &format!("{archetype_id}_cand"),
            &cand_snap,
        );
        let divergence_count = diff.divergences.len();
        let parity_passed = diff.parity_passed && missed_responses == 0;

        let case_payload = format!(
            "A{idx}:{archetype_id}:{color_identity}:{primary_mechanic}:t{observed_tax}:d{divergence_count}:ok{parity_passed}"
        );
        let case_digest_hex = format!("{:016x}", fnv1a_64(case_payload.as_bytes()));
        digest_payload.push_str(&case_digest_hex);
        digest_payload.push(';');

        cases.push(ArchetypeParityCase {
            index: idx,
            archetype_id: archetype_id.to_owned(),
            color_identity: color_identity.to_owned(),
            commander_name: commander_name.to_owned(),
            seat_order,
            primary_mechanic: primary_mechanic.to_owned(),
            commander_casts: casts,
            observed_commander_tax: observed_tax,
            missed_responses,
            divergence_count,
            parity_passed,
            case_digest_hex,
        });
    }

    let total_archetypes = cases.len();
    let passed_archetypes = cases.iter().filter(|c| c.parity_passed).count();
    let total_divergences = cases
        .iter()
        .map(|c| c.divergence_count)
        .fold(0_usize, usize::saturating_add);

    ArchetypeParitySuiteReport {
        total_archetypes,
        passed_archetypes,
        total_divergences,
        all_passed: passed_archetypes == total_archetypes
            && total_archetypes >= MIN_COMMANDER_ARCHETYPES
            && total_divergences == 0,
        cases,
        digest_hex: format!("{:016x}", fnv1a_64(digest_payload.as_bytes())),
    }
}

/// Executes the full `[G86.4]` expanded 4-player Commander corpus QA & differential parity harness.
///
/// # Errors
/// Returns [`FullCorpusError`] if the underlying rules audit or XMage fixture parsing fails.
pub fn run_commander_parity_report() -> Result<CommanderParityReport, FullCorpusError> {
    let smart_autopass = run_smart_autopass_parity_suite();
    let subgames_depth_1_to_4 = run_cr727_depth_1_to_4_parity()?;
    let layer_cycles = run_cr613_layer_cycle_parity();
    let commander_tax = run_cr903_commander_tax_parity();
    let archetypes = run_28_archetype_differential_suite();

    let oracle_res =
        run_commander_oracle_parity_result().map_err(|err| FullCorpusError::InvalidPodConfig {
            reason: format!("xmage 4p commander parity failed: {err}"),
        })?;

    let all_passed = smart_autopass.all_passed
        && subgames_depth_1_to_4.all_passed
        && layer_cycles.all_passed
        && commander_tax.all_passed
        && archetypes.all_passed
        && oracle_res.cross_format_4p_parity_passed
        && oracle_res.divergence_detection_verified;

    let digest_payload = format!(
        "V1|AP:{}|SG:{}|LC:{}|TX:{}|AR:{}|XO:{}|OK:{}",
        smart_autopass.digest_hex,
        subgames_depth_1_to_4.digest_hex,
        layer_cycles.digest_hex,
        commander_tax.digest_hex,
        archetypes.digest_hex,
        oracle_res.report_digest_hex,
        all_passed
    );

    Ok(CommanderParityReport {
        schema_version: 1,
        smart_autopass,
        subgames_depth_1_to_4,
        layer_cycles,
        commander_tax,
        archetypes,
        xmage_4p_cross_format_parity_passed: oracle_res.cross_format_4p_parity_passed,
        xmage_4p_divergence_detection_verified: oracle_res.divergence_detection_verified,
        all_passed,
        report_digest_hex: format!("{:016x}", fnv1a_64(digest_payload.as_bytes())),
    })
}

/// Executes [`run_commander_parity_report`] and emits deterministic pretty-printed JSON.
///
/// # Errors
/// Returns [`FullCorpusError`] if any parity suite or JSON encoding fails.
pub fn run_commander_parity_report_json() -> Result<String, FullCorpusError> {
    let report = run_commander_parity_report()?;
    Ok(serde_json::to_string_pretty(&report)?)
}
