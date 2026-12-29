//! End-to-end QA gauntlet integrating:
//! 1. Full 6-planet Story Campaign (18 nodes, 17 boss phases) -> 3D Summon FX choreography
//!    with Path x Element VFX routing, Wildfire Phase 2 cue, deterministic ticks, and
//!    SaveProfileV1 mid-campaign save/load + tamper rejection.
//! 2. 500-token swarm + Storm-40 cascade + 4 Commander summons stress test in a single turn
//!    asserting `frame_cost_us <= 2000` on every tick and monolith clustering active.
//! 3. All 6 G58 planetary 100-card precons exported to Moxfield/MTGA, re-imported through
//!    `ef-decklist-import`, plus a live 4-player loopback TCP match on
//!    `DedicatedCommanderServer` (`127.0.0.1:0`) with custom imported decks submitted on every seat.

use std::collections::BTreeSet;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use ef_card_summon_3d_fx::{
    CardArchetype, FxMode, HsrElement, HsrPath, PowerToughness, SummonChoreographer, SummonRequest,
    TokenClusterKey, Vec3Mm, monolith_scale_for_count, route_hsr_vfx,
};
use ef_commander_deck_compiler::{
    CompilerOptions, UnknownCardPolicy, compile_from_imported_decklist,
};
use ef_commander_dedicated_server::{
    CreateRoomRequest, DedicatedCommanderServer, DedicatedServerClient, DedicatedServerConfig,
    DedicatedServerMsg, verify_efreplay_jsonl,
};
use ef_commander_live_session::{ClientCommand, DeckId, SessionPhase};
use ef_decklist_import::{
    DeckSection, DecklistFormat, ImportedDecklist, export_decklist, import_decklist,
};
use ef_design_workbench::{SpoilerPolicy, fnv1a_64};
use ef_format_ruleset_engine::FormatId;
use ef_hsr_story_mode_campaign::{
    CAMPAIGN_SAVE_SCHEMA_V1, CampaignError, CampaignSaveState, DialogueSpeaker, DuelOutcome,
    PlanetaryChapterId, StoryCampaignSession, StoryNodeKind, all_planetary_packs,
    catalog::WILDFIRE_PHASE2_STEM_CUE,
};
use ef_mtg_deckbuilder::{DeckEntry as MtgbDeckEntry, DeckList};
use serde_json::Value;

const TCP_WAIT_TIMEOUT: Duration = Duration::from_secs(5);

const MOXFIELD_ATRAXA_100: &str = "\
Name: Atraxa Control Pod
ABOUT: Moxfield plain-text 100-card Commander list

COMMANDER:
1 Atraxa, Praetors' Voice

DECK:
1 Sol Ring
1 Arcane Signet
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Ancient Tomb
1 Reliquary Tower
1 Rhystic Study
1 Swords to Plowshares
1 Path to Exile
1 Counterspell
1 Cyclonic Rift
1 Cultivate
1 Kodama's Reach
1 Beast Within
1 Lightning Greaves
1 Swiftfoot Boots
1 Demonic Tutor
1 Vampiric Tutor
1 Wrath of God
1 Farewell
1 Toxic Deluge
1 Damnation
1 Assassin's Trophy
1 Anguished Unmaking
1 Dovin's Veto
1 Swan Song
1 Fierce Guardianship
1 Force of Will
1 Force of Negation
1 Mana Drain
1 Negate
1 Arcane Denial
1 Brainstorm
1 Ponder
1 Mystical Tutor
1 Heroic Intervention
1 Generous Gift
1 Teferi's Protection
1 Skullclamp
1 Sensei's Divining Top
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Chromatic Lantern
1 Hallowed Fountain
1 Watery Grave
1 Temple Garden
1 Godless Shrine
1 Overgrown Tomb
1 Breeding Pool
1 Flooded Strand
1 Polluted Delta
1 Windswept Heath
1 Marsh Flats
1 Verdant Catacombs
1 Misty Rainforest
1 Spara's Headquarters
1 Raffine's Tower
1 Indatha Triome
1 Zagoth Triome
10 Plains
10 Island
9 Swamp
8 Forest
";

const ARCHIDEKT_UR_DRAGON_100: &str = "\
1x The Ur-Dragon (CMM) 361 [Commander{top}] #Dragon
1x Sol Ring (CMM) 410 [Ramp]
1x Arcane Signet (CMM) 366 [Ramp]
1x Fellwar Stone (CMM) 382 [Ramp]
1x Thought Vessel (CMM) 414 [Ramp]
1x Mind Stone (CMM) 397 [Ramp]
1x Chromatic Lantern (CMM) 373 [Ramp]
1x Talisman of Progress (NCC) 380 [Ramp]
1x Talisman of Dominance (NCC) 375 [Ramp]
1x Talisman of Indulgence (NCC) 377 [Ramp]
1x Talisman of Impulse (NCC) 376 [Ramp]
1x Talisman of Unity (NCC) 382 [Ramp]
1x Command Tower (CMM) 417 [Land]
1x Exotic Orchard (CMM) 421 [Land]
1x City of Brass (2X2) 321 [Land]
1x Mana Confluence (JOU) 163 [Land]
1x Ancient Tomb (ZNE) 21 [Land]
1x Reliquary Tower (CMM) 432 [Land]
1x Hallowed Fountain (RNA) 251 [Land]
1x Watery Grave (GRN) 259 [Land]
1x Blood Crypt (RNA) 245 [Land]
1x Stomping Ground (RNA) 259 [Land]
1x Temple Garden (GRN) 258 [Land]
1x Godless Shrine (RNA) 248 [Land]
1x Steam Vents (GRN) 257 [Land]
1x Overgrown Tomb (GRN) 253 [Land]
1x Sacred Foundry (GRN) 254 [Land]
1x Breeding Pool (RNA) 246 [Land]
1x Flooded Strand (MH3) 220 [Land]
1x Polluted Delta (MH3) 224 [Land]
1x Bloodstained Mire (MH3) 216 [Land]
1x Wooded Foothills (MH3) 236 [Land]
1x Windswept Heath (MH3) 235 [Land]
1x Marsh Flats (MH2) 248 [Land]
1x Scalding Tarn (MH2) 254 [Land]
1x Verdant Catacombs (MH2) 260 [Land]
1x Arid Mesa (MH2) 244 [Land]
1x Misty Rainforest (MH2) 250 [Land]
1x Jetmir's Garden (SNC) 250 [Land]
1x Ketria Triome (IKO) 250 [Land]
1x Raugrin Triome (IKO) 251 [Land]
1x Savai Triome (IKO) 253 [Land]
1x Cultivate (CMM) 277 [Ramp]
1x Kodama's Reach (CMM) 295 [Ramp]
1x Nature's Lore (CMM) 307 [Ramp]
1x Three Visits (CMM) 324 [Ramp]
1x Farseek (NCC) 290 [Ramp]
1x Rampant Growth (CMM) 316 [Ramp]
1x Skyshroud Claim (CMM) 321 [Ramp]
1x Swords to Plowshares (CMM) 63 [Removal]
1x Path to Exile (CMM) 49 [Removal]
1x Counterspell (CMM) 81 [Interaction]
1x Blasphemous Act (CMM) 204 [Wipe]
1x Chaos Warp (CMM) 211 [Removal]
1x Deflecting Swat (CMM) 214 [Interaction]
1x Lightning Greaves (CMM) 394 [Protection]
1x Swiftfoot Boots (CMM) 412 [Protection]
1x The Great Henge (CMM) 294 [Draw]
1x Heroic Intervention (CMM) 293 [Protection]
9x Plains (UNF) 235 [Land]
8x Island (UNF) 236 [Land]
8x Swamp (UNF) 237 [Land]
8x Mountain (UNF) 238 [Land]
8x Forest (UNF) 239 [Land]
";

const MTGA_KENRITH_100: &str = "\
About
Name Kenrith Five-Color Goodstuff

Commander
1 Kenrith, the Returned King (ELD) 303

Deck
1 Sol Ring (CMM) 410
1 Arcane Signet (CMM) 366
1 Mana Vault (2X2) 308
1 Chrome Mox (2XM) 240
1 Mox Diamond (STH) 138
1 Lotus Petal (TMP) 294
1 Fellwar Stone (CMM) 382
1 Thought Vessel (CMM) 414
1 Mind Stone (CMM) 397
1 Chromatic Lantern (CMM) 373
1 Talisman of Hierarchy (NCC) 383
1 Talisman of Creativity (NCC) 379
1 Talisman of Resilience (NCC) 381
1 Talisman of Conviction (NCC) 378
1 Talisman of Curiosity (NCC) 374
1 Command Tower (CMM) 417
1 Exotic Orchard (CMM) 421
1 City of Brass (2X2) 321
1 Mana Confluence (JOU) 163
1 Ancient Tomb (ZNE) 21
1 Reliquary Tower (CMM) 432
1 Urborg, Tomb of Yawgmoth (TSR) 287
1 Cabal Coffers (MH2) 301
1 Boseiju, Who Endures (NEO) 266
1 Otawara, Soaring City (NEO) 271
1 Spara's Headquarters (SNC) 257
1 Raffine's Tower (SNC) 254
1 Xander's Lounge (SNC) 260
1 Ziatora's Proving Ground (SNC) 261
1 Jetmir's Garden (SNC) 250
1 Indatha Triome (IKO) 248
1 Ketria Triome (IKO) 250
1 Raugrin Triome (IKO) 251
1 Savai Triome (IKO) 253
1 Zagoth Triome (IKO) 259
1 Rhystic Study (WOT) 25
1 Swords to Plowshares (CMM) 63
1 Counterspell (CMM) 81
1 Cyclonic Rift (CMM) 84
1 Force of Will (DMR) 50
1 Mana Drain (2X2) 57
1 Swan Song (CMM) 124
1 Demonic Tutor (CMM) 150
1 Vampiric Tutor (DMR) 108
1 Deadly Rollick (CMM) 147
1 Dark Ritual (STA) 26
1 Wrath of God (CMM) 70
1 Farewell (NEO) 13
1 Blasphemous Act (CMM) 204
1 Toxic Deluge (CMM) 192
1 Cultivate (CMM) 277
1 Beast Within (CMM) 274
1 Lightning Bolt (CLB) 401
1 Chaos Warp (CMM) 211
1 Lightning Greaves (CMM) 394
1 Swiftfoot Boots (CMM) 412
1 Skullclamp (CMM) 406
1 Sensei's Divining Top (2X2) 314
1 Phyrexian Altar (2X2) 311
1 Ashnod's Altar (CMM) 368
8 Plains (ELD) 250
8 Island (ELD) 254
8 Swamp (ELD) 258
7 Mountain (ELD) 262
8 Forest (ELD) 266
";

const EDHREC_KRENKO_100: &str = "\
Commander
1 Krenko, Mob Boss

Artifacts (16)
1 Sol Ring
1 Arcane Signet
1 Mana Vault
1 Chrome Mox
1 Mox Diamond
1 Lotus Petal
1 Fellwar Stone
1 Thought Vessel
1 Mind Stone
1 Chromatic Lantern
1 Lightning Greaves
1 Swiftfoot Boots
1 Skullclamp
1 Sensei's Divining Top
1 Phyrexian Altar
1 Ashnod's Altar

Instants (3)
1 Deflecting Swat
1 Chaos Warp
1 Lightning Bolt

Sorceries (1)
1 Blasphemous Act

Lands (79)
1 Command Tower
1 Exotic Orchard
1 City of Brass
1 Mana Confluence
1 Ancient Tomb
1 Reliquary Tower
1 Arid Mesa
1 Bloodstained Mire
1 Wooded Foothills
1 Scalding Tarn
69 Mountain
";

fn chapter_path_element(chapter_id: PlanetaryChapterId) -> (HsrPath, HsrElement) {
    match chapter_id {
        PlanetaryChapterId::HertaSpaceStation => (HsrPath::Destruction, HsrElement::Quantum),
        PlanetaryChapterId::JariloBelobog => (HsrPath::Preservation, HsrElement::Ice),
        PlanetaryChapterId::XianzhouLuofu => (HsrPath::Abundance, HsrElement::Lightning),
        PlanetaryChapterId::Penacony => (HsrPath::Harmony, HsrElement::Imaginary),
        PlanetaryChapterId::Amphoreus => (HsrPath::Hunt, HsrElement::Fire),
        PlanetaryChapterId::CosmicPaths => (HsrPath::Nihility, HsrElement::Wind),
    }
}

fn boss_summon_request(
    card_id: u64,
    name: &str,
    path: HsrPath,
    element: HsrElement,
    phase: u8,
    voice_cue: Option<String>,
    ost_stinger: Option<String>,
) -> SummonRequest {
    SummonRequest {
        card_id,
        card_name: name.to_owned(),
        owner_seat: 1,
        archetype: CardArchetype::Commander,
        path,
        element,
        origin_mm: Vec3Mm::new(0, 400, -1800),
        target_mm: Vec3Mm::new(0, 0, -400),
        stats: Some(PowerToughness::new(
            4 + i32::from(phase),
            5 + i32::from(phase),
        )),
        loyalty_or_counters: None,
        keywords: vec![format!("Phase {phase}")],
        voice_cue_id: voice_cue,
        ost_stinger_id: ost_stinger,
    }
}

fn play_chapter_with_choreographer(
    session: &mut StoryCampaignSession,
    choreo: &mut SummonChoreographer,
    chapter_id: PlanetaryChapterId,
    next_card_id: &mut u64,
) -> (Vec<u8>, Vec<String>, Vec<String>, Vec<u64>) {
    let slug = chapter_id.slug();
    let (path, element) = chapter_path_element(chapter_id);
    let mut phases_triggered = vec![1_u8];
    let mut stems = Vec::new();
    let mut fired_cues = Vec::new();
    let mut tick_digests = Vec::new();

    // 1. Briefing node
    let brief_beats = session
        .start_node(&format!("node-{slug}-01-briefing"))
        .expect("briefing starts");
    assert!(
        brief_beats
            .iter()
            .any(|b| b.speaker == DialogueSpeaker::NarratorAha)
    );
    assert!(
        brief_beats
            .iter()
            .any(|b| b.speaker == DialogueSpeaker::Stelle)
    );
    let brief_summary = session
        .complete_current_non_boss_node()
        .expect("briefing completes");
    assert_eq!(brief_summary.kind, StoryNodeKind::Briefing);

    // 2. Skirmish node
    let _ = session
        .start_node(&format!("node-{slug}-02-skirmish"))
        .expect("skirmish starts");
    let skirmish_summary = session
        .complete_current_non_boss_node()
        .expect("skirmish completes");
    assert_eq!(skirmish_summary.kind, StoryNodeKind::Skirmish);

    // 3. Boss encounter node + 3D hologram boss summon
    let boss_beats = session
        .start_node(&format!("node-{slug}-03-boss"))
        .expect("boss starts");
    let view = session.active_encounter_view().expect("boss active");
    stems.push(view.active_music_stem_cue.clone());

    choreo.begin_turn(u32::from(chapter_id.chapter_number()) * 10);
    let intro_req = boss_summon_request(
        *next_card_id,
        &view.boss_name,
        path,
        element,
        1,
        boss_beats.first().map(|b| b.voice_cue.clone()),
        Some(view.active_music_stem_cue.clone()),
    );
    *next_card_id += 1;
    let intro_outcome = choreo
        .submit_summon(&intro_req)
        .expect("boss intro summon submits");
    assert_eq!(intro_outcome.assigned_mode, FxMode::FullCinematic);
    for _ in 0..8 {
        let snap = choreo.tick_ms(250);
        assert!(snap.within_budget, "chapter {slug} intro exceeded budget");
        assert!(snap.frame_cost_us <= 2000);
        tick_digests.push(snap.digest_fnv1a64);
        fired_cues.extend(snap.triggered_audio_cues.into_iter().map(|c| c.cue_id));
    }

    // Step boss HP down cleanly so every phase threshold fires individually.
    let step = (chapter_id.default_boss_max_hp() / 10).max(1);
    while session.active_encounter_view().is_some_and(|v| !v.defeated) {
        if let Some(boss) = session.active_boss_mut() {
            boss.advance_turn();
        }
        let transitions = session
            .deal_boss_damage(step)
            .expect("boss damage succeeds");
        for evt in transitions {
            phases_triggered.push(evt.to_phase);
            stems.push(evt.new_music_stem_cue.clone());

            choreo
                .begin_turn(u32::from(chapter_id.chapter_number()) * 10 + u32::from(evt.to_phase));
            let phase_req = boss_summon_request(
                *next_card_id,
                &format!("{} - {}", view.boss_name, evt.phase_title),
                path,
                element,
                evt.to_phase,
                Some(evt.dialogue_beat.voice_cue.clone()),
                Some(evt.new_music_stem_cue.clone()),
            );
            *next_card_id += 1;
            let phase_outcome = choreo
                .submit_summon(&phase_req)
                .expect("boss phase transition summon submits");
            assert_eq!(phase_outcome.assigned_mode, FxMode::FullCinematic);
            for _ in 0..8 {
                let snap = choreo.tick_ms(250);
                assert!(
                    snap.within_budget,
                    "chapter {slug} phase {} exceeded budget",
                    evt.to_phase
                );
                assert!(snap.frame_cost_us <= 2000);
                tick_digests.push(snap.digest_fnv1a64);
                fired_cues.extend(snap.triggered_audio_cues.into_iter().map(|c| c.cue_id));
            }
        }
    }

    let summary = session
        .resolve_boss_duel(DuelOutcome::Victory)
        .expect("boss victory resolves");
    assert_eq!(summary.outcome, Some(DuelOutcome::Victory));
    assert!(summary.newly_cleared);
    assert!(summary.reward_granted.is_some());
    assert_eq!(summary.chapter_unlocked, chapter_id.next());

    (phases_triggered, stems, fired_cues, tick_digests)
}

#[test]
fn qa_full_six_planet_campaign_with_3d_summon_fx_and_save_tamper_gauntlet() {
    // Run the full 6-planet campaign with 3D Summon FX choreography twice to assert determinism.
    let run_campaign = || {
        let mut session = StoryCampaignSession::new("stelle-g59-qa").expect("session init");
        assert_eq!(session.chapters().len(), 6);
        assert!(
            session
                .lint_campaign_text(&SpoilerPolicy::default())
                .is_empty(),
            "campaign text must remain clean-room and spoiler-safe"
        );

        let mut choreo = SummonChoreographer::with_defaults();
        let mut next_card_id = 10_000_u64;
        let mut total_phases = 0usize;
        let mut all_stems = Vec::new();
        let mut all_cues = Vec::new();
        let mut all_digests = Vec::new();
        let mut routed_shaders = BTreeSet::new();

        // Chapters 1..=3
        for chapter_id in &PlanetaryChapterId::ALL[..3] {
            let (path, elem) = chapter_path_element(*chapter_id);
            let profile = route_hsr_vfx(path, elem);
            assert!(routed_shaders.insert(profile.hologram_shader_id));

            let (phases, stems, cues, digests) = play_chapter_with_choreographer(
                &mut session,
                &mut choreo,
                *chapter_id,
                &mut next_card_id,
            );
            total_phases += phases.len();
            all_stems.extend(stems);
            all_cues.extend(cues);
            all_digests.extend(digests);
        }

        // Mid-campaign save/load via SaveProfileV1 JSON + tamper rejection suite.
        assert_eq!(session.save_state().cleared_chapter_count(), 3);
        assert_eq!(session.save_state().cleared_node_ids.len(), 9);
        let save_json = session
            .save_state()
            .to_json_pretty()
            .expect("mid-campaign save serializes");

        // Tamper 1: mutate cosmic_fragments
        let mut tampered_frag: Value = serde_json::from_str(&save_json).expect("parse save");
        tampered_frag["cosmic_fragments"] = Value::from(99_999_u32);
        assert!(matches!(
            CampaignSaveState::from_json_verified(&tampered_frag.to_string()),
            Err(CampaignError::ChecksumMismatch { .. })
        ));

        // Tamper 2: flip a future chapter clear bit
        let mut tampered_bits: Value = serde_json::from_str(&save_json).expect("parse save");
        tampered_bits["campaign_clear_bitset"] = Value::from(0b11_1111_u32);
        assert!(matches!(
            CampaignSaveState::from_json_verified(&tampered_bits.to_string()),
            Err(CampaignError::ChecksumMismatch { .. })
        ));

        // Tamper 3: forge unlocked_decks
        let mut tampered_deck: Value = serde_json::from_str(&save_json).expect("parse save");
        tampered_deck["unlocked_decks"]
            .as_array_mut()
            .expect("array")
            .push(Value::String("precon-cos-paths".to_owned()));
        assert!(matches!(
            CampaignSaveState::from_json_verified(&tampered_deck.to_string()),
            Err(CampaignError::ChecksumMismatch { .. })
        ));

        // Tamper 4: invalid schema_version even if resealed
        let mut bad_schema = session.save_state().clone();
        bad_schema.schema_version = CAMPAIGN_SAVE_SCHEMA_V1 + 7;
        let _ = bad_schema.reseal().expect("reseal");
        assert!(matches!(
            bad_schema.verify(),
            Err(CampaignError::InvalidSave(_))
        ));

        // SaveProfileV1 merge + import verification
        let base_profile = serde_json::json!({
            "schema_version": 1,
            "player_id": "stelle-g59-qa",
            "campaign_clear_bitset": 0,
            "unlocked_decks": ["starter-astral-express"],
            "unlocked_cosmetics": ["cosmetic.express.ticket"],
            "revision": 1,
            "checksum_fnv1a64": 0
        })
        .to_string();
        let merged_profile = session
            .save_state()
            .merge_into_save_profile_json(&base_profile)
            .expect("merge SaveProfileV1");
        let mut merged_val: Value = serde_json::from_str(&merged_profile).expect("parse profile");
        assert_eq!(
            merged_val["campaign_clear_bitset"].as_u64(),
            Some(0b00_0111)
        );
        let stored_sum = merged_val["checksum_fnv1a64"].as_u64().expect("checksum");
        merged_val["checksum_fnv1a64"] = Value::from(0_u64);
        assert_eq!(
            stored_sum,
            fnv1a_64(&serde_json::to_vec(&merged_val).expect("canonical bytes"))
        );

        let imported_profile =
            CampaignSaveState::import_from_save_profile_json(&merged_profile).expect("import ok");
        assert_eq!(imported_profile.cleared_chapter_count(), 3);
        assert!(
            imported_profile
                .unlocked_cosmetics
                .contains("cosmetic.express.ticket")
        );

        // Reload exact verified mid-campaign save into a brand-new session.
        let reloaded_save =
            CampaignSaveState::from_json_verified(&save_json).expect("verified reload");
        assert_eq!(&reloaded_save, session.save_state());
        let mut session =
            StoryCampaignSession::with_save_state(reloaded_save).expect("hydrate session");
        assert!(session.is_chapter_unlocked(PlanetaryChapterId::Penacony));
        assert!(!session.is_chapter_unlocked(PlanetaryChapterId::Amphoreus));

        // Chapters 4..=6
        for chapter_id in &PlanetaryChapterId::ALL[3..] {
            let (path, elem) = chapter_path_element(*chapter_id);
            let profile = route_hsr_vfx(path, elem);
            assert!(routed_shaders.insert(profile.hologram_shader_id));

            let (phases, stems, cues, digests) = play_chapter_with_choreographer(
                &mut session,
                &mut choreo,
                *chapter_id,
                &mut next_card_id,
            );
            total_phases += phases.len();
            all_stems.extend(stems);
            all_cues.extend(cues);
            all_digests.extend(digests);
        }

        assert_eq!(routed_shaders.len(), 6);
        assert_eq!(total_phases, 17);
        assert!(all_stems.iter().any(|s| s == WILDFIRE_PHASE2_STEM_CUE));
        assert!(all_cues.iter().any(|c| c == WILDFIRE_PHASE2_STEM_CUE));
        assert_eq!(session.save_state().cleared_chapter_count(), 6);
        assert_eq!(session.save_state().cleared_node_ids.len(), 18);
        assert_eq!(session.save_state().unlocked_decks.len(), 7);
        assert_eq!(session.save_state().unlocked_card_ids.len(), 18);
        assert_eq!(session.save_state().unlocked_relic_ids.len(), 6);
        assert_eq!(session.save_state().unlocked_cosmetics.len(), 6);
        assert!(choreo.telemetry().peak_frame_cost_us <= 2000);

        (
            all_digests,
            choreo.digest_fnv1a64(),
            session.determinism_digest(),
        )
    };

    let (d1, c1, s1) = run_campaign();
    let (d2, c2, s2) = run_campaign();
    assert_eq!(
        d1, d2,
        "every 3D summon FX tick digest must be deterministic"
    );
    assert_eq!(c1, c2, "final choreographer digest must be deterministic");
    assert_eq!(s1, s2, "final campaign digest must be deterministic");
}

#[test]
fn qa_500_token_storm_40_and_four_commanders_3d_summon_stress_gauntlet() {
    let run_stress = || {
        let mut choreo = SummonChoreographer::with_defaults();
        let mut digests = Vec::new();

        // Turn 1: 4 Commanders -> 500 identical tokens -> 40 Storm triggers in a SINGLE turn!
        for i in 0..4_u64 {
            let cmd = SummonRequest {
                card_id: 200 + i,
                card_name: format!("Express Commander #{i}"),
                owner_seat: (i % 4) as u8,
                archetype: CardArchetype::Commander,
                path: HsrPath::ALL[i as usize],
                element: HsrElement::ALL[i as usize],
                origin_mm: Vec3Mm::new((i as i32) * 300 - 450, 0, 1800),
                target_mm: Vec3Mm::new((i as i32) * 300 - 450, 0, 400),
                stats: Some(PowerToughness::new(4, 5)),
                loyalty_or_counters: None,
                keywords: vec!["Vigilance".to_owned()],
                voice_cue_id: Some(format!("vo.cmd.{i}")),
                ost_stinger_id: Some(format!("ost.cmd.{i}")),
            };
            let _ = choreo.submit_summon(&cmd).expect("commander submits");
        }

        let token = SummonRequest {
            card_id: 5000,
            card_name: "Swarm Juvenile".to_owned(),
            owner_seat: 0,
            archetype: CardArchetype::TokenCreature,
            path: HsrPath::Nihility,
            element: HsrElement::Quantum,
            origin_mm: Vec3Mm::new(-800, 0, 400),
            target_mm: Vec3Mm::new(-800, 0, 400),
            stats: Some(PowerToughness::new(1, 1)),
            loyalty_or_counters: None,
            keywords: vec!["Haste".to_owned()],
            voice_cue_id: None,
            ost_stinger_id: None,
        };
        let t1 = choreo.submit_token_batch(&token, 1).expect("1 token");
        let t2 = choreo.submit_token_batch(&token, 49).expect("49 tokens");
        let t3 = choreo.submit_token_batch(&token, 450).expect("450 tokens");
        assert_eq!(t1.cluster_badge.as_deref(), Some("x1"));
        assert_eq!(t2.cluster_badge.as_deref(), Some("x50"));
        assert_eq!(t3.cluster_badge.as_deref(), Some("x500"));
        assert!(t2.clustered_into_existing);
        assert!(t3.clustered_into_existing);
        assert_eq!(choreo.cluster_count(), 1);
        let key = TokenClusterKey::from_request(&token);
        let cluster = choreo.token_cluster(&key).expect("cluster exists");
        assert_eq!(cluster.count, 500);
        assert_eq!(cluster.visual_scale_permille, monolith_scale_for_count(500));
        assert_eq!(cluster.visual_scale_permille, 1360);

        let storm = SummonRequest {
            card_id: 7000,
            card_name: "Propagation Volley".to_owned(),
            owner_seat: 0,
            archetype: CardArchetype::Instant,
            path: HsrPath::Destruction,
            element: HsrElement::Fire,
            origin_mm: Vec3Mm::new(0, 600, 0),
            target_mm: Vec3Mm::new(0, 0, -1400),
            stats: None,
            loyalty_or_counters: None,
            keywords: vec!["Storm".to_owned()],
            voice_cue_id: None,
            ost_stinger_id: None,
        };
        let storm_outcomes = choreo.submit_storm_spell(&storm, 40).expect("storm 40");
        assert_eq!(storm_outcomes.len(), 40);
        let batched_count = storm_outcomes
            .iter()
            .filter(|o| o.assigned_mode == FxMode::BatchedBanner)
            .count();
        assert!(batched_count >= 36);

        // Tick Turn 1 until every active timeline retires.
        let mut ticks = 0usize;
        while choreo.active_count() > 0 && ticks < 200 {
            let snap = choreo.tick_ms(50);
            assert!(
                snap.within_budget,
                "turn 1 tick {ticks} exceeded budget: cost={}us emitters={}",
                snap.frame_cost_us, snap.active_emitters
            );
            assert!(snap.frame_cost_us <= 2000);
            assert!(snap.active_emitters <= choreo.policy().max_active_particle_emitters);
            digests.push(snap.digest_fnv1a64);
            ticks += 1;
        }
        assert_eq!(choreo.active_count(), 0, "turn 1 timelines must drain");

        // Turn 2: reverse order (500 tokens FIRST -> 40 storm triggers -> 4 Commanders).
        choreo.begin_turn(2);
        let _ = choreo
            .submit_token_batch(&token, 500)
            .expect("turn 2 tokens");
        let _ = choreo.submit_storm_spell(&storm, 40).expect("turn 2 storm");
        for i in 0..4_u64 {
            let cmd = SummonRequest {
                card_id: 300 + i,
                card_name: format!("Late Commander #{i}"),
                owner_seat: (i % 4) as u8,
                archetype: CardArchetype::Commander,
                path: HsrPath::Erudition,
                element: HsrElement::Imaginary,
                origin_mm: Vec3Mm::new(0, 0, 1800),
                target_mm: Vec3Mm::new(0, 0, 400),
                stats: Some(PowerToughness::new(6, 6)),
                loyalty_or_counters: None,
                keywords: vec![],
                voice_cue_id: None,
                ost_stinger_id: None,
            };
            let _ = choreo.submit_summon(&cmd).expect("late commander");
        }
        while choreo.active_count() > 0 && ticks < 400 {
            let snap = choreo.tick_ms(50);
            assert!(snap.within_budget, "turn 2 tick {ticks} exceeded budget");
            assert!(snap.frame_cost_us <= 2000);
            assert!(snap.active_emitters <= choreo.policy().max_active_particle_emitters);
            digests.push(snap.digest_fnv1a64);
            ticks += 1;
        }
        assert_eq!(choreo.active_count(), 0, "turn 2 timelines must drain");
        assert_eq!(choreo.cluster_count(), 1);
        assert_eq!(choreo.telemetry().total_tokens_submitted, 1000);
        assert_eq!(choreo.telemetry().peak_storm_count, 40);
        assert!(choreo.telemetry().peak_frame_cost_us <= 2000);
        assert!(choreo.telemetry().peak_active_emitters <= 256);

        (digests, choreo.digest_fnv1a64())
    };

    let (d1, f1) = run_stress();
    let (d2, f2) = run_stress();
    assert_eq!(d1, d2);
    assert_eq!(f1, f2);
}

fn imported_to_deck_list(name: &str, imported: &ImportedDecklist) -> DeckList {
    let mut deck = DeckList::new();
    deck.name = Some(
        imported
            .deck_name
            .clone()
            .unwrap_or_else(|| name.to_owned()),
    );
    for entry in &imported.commanders {
        deck.commander.push(MtgbDeckEntry::with_printing(
            entry.quantity,
            entry.export_name(),
            entry.set_code.clone(),
            entry.collector_number.clone(),
        ));
    }
    for entry in &imported.companions {
        deck.companion.push(MtgbDeckEntry::with_printing(
            entry.quantity,
            entry.export_name(),
            entry.set_code.clone(),
            entry.collector_number.clone(),
        ));
    }
    for entry in &imported.mainboard {
        deck.deck.push(MtgbDeckEntry::with_printing(
            entry.quantity,
            entry.export_name(),
            entry.set_code.clone(),
            entry.collector_number.clone(),
        ));
    }
    for entry in &imported.sideboard {
        deck.sideboard.push(MtgbDeckEntry::with_printing(
            entry.quantity,
            entry.export_name(),
            entry.set_code.clone(),
            entry.collector_number.clone(),
        ));
    }
    deck
}

fn loopback() -> SocketAddr {
    SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0)
}

fn wait_for<F, T>(client: &mut DedicatedServerClient, pred: F) -> T
where
    F: Fn(DedicatedServerMsg) -> Option<T>,
{
    let deadline = Instant::now() + TCP_WAIT_TIMEOUT;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        if let Some(msg) = client.recv_timeout(Duration::from_millis(40)) {
            if let Some(val) = pred(msg.clone()) {
                return val;
            }
            seen.push(format!("{msg:?}"));
        }
    }
    panic!("timed out waiting for server message; seen: {seen:?}");
}

#[test]
fn qa_hsr_planetary_precons_export_reimport_and_live_4p_custom_deck_server_match() {
    // Part A: Export all 6 G58 planetary 100-card precons to Moxfield & MTGA, re-import cleanly.
    let packs = all_planetary_packs();
    assert_eq!(packs.len(), 6);

    let mut precon_count = 0usize;
    for pack in &packs {
        for precon in &pack.precons {
            precon_count += 1;
            assert_eq!(precon.total_cards(), 100, "{} != 100", precon.precon_id);

            let moxfield_text = precon.export_moxfield();
            let re_mox = import_decklist(&moxfield_text, None).unwrap_or_else(|e| {
                panic!("failed re-importing Moxfield for {}: {e}", precon.precon_id)
            });
            assert_eq!(re_mox.source_format, DecklistFormat::MoxfieldText);
            assert!(
                re_mox.warnings.is_empty(),
                "unexpected Moxfield warnings for {}: {:?}",
                precon.precon_id,
                re_mox.warnings
            );
            assert_eq!(re_mox.commanders.len(), 1, "{}", precon.precon_id);
            assert_eq!(re_mox.commanders[0].raw_name, precon.commanders[0]);
            assert_eq!(re_mox.section_count(DeckSection::Mainboard), 99);
            assert_eq!(re_mox.commander_deck_size(), 100);

            let mtga_text = precon.export_mtga();
            let re_mtga = import_decklist(&mtga_text, None).unwrap_or_else(|e| {
                panic!("failed re-importing MTGA for {}: {e}", precon.precon_id)
            });
            assert_eq!(re_mtga.source_format, DecklistFormat::MtgaText);
            assert!(
                re_mtga.warnings.is_empty(),
                "unexpected MTGA warnings for {}: {:?}",
                precon.precon_id,
                re_mtga.warnings
            );
            assert_eq!(re_mtga.commanders.len(), 1, "{}", precon.precon_id);
            assert_eq!(re_mtga.commanders[0].raw_name, precon.commanders[0]);
            assert_eq!(re_mtga.section_count(DeckSection::Mainboard), 99);
            assert_eq!(re_mtga.commander_deck_size(), 100);

            // Cross-format round-trip via ef-decklist-import's own exporter.
            let round_mox = export_decklist(&re_mtga, DecklistFormat::MoxfieldText);
            let round_parsed =
                import_decklist(&round_mox, None).expect("cross-format Moxfield re-import");
            assert_eq!(round_parsed.commanders.len(), 1);
            assert_eq!(round_parsed.commander_deck_size(), 100);
        }
    }
    assert_eq!(precon_count, 6);

    // Part B: Import 4 distinct 100-card decks across Moxfield, Archidekt, MTGA, and EDHREC,
    // verify strict offline compilation, and submit ALL 4 as live custom decks on
    // DedicatedCommanderServer (`127.0.0.1:0`).
    let opts = CompilerOptions {
        unknown_card_policy: UnknownCardPolicy::Strict,
        ..CompilerOptions::default()
    };
    let deck_specs = [
        (
            "Stelle",
            MOXFIELD_ATRAXA_100,
            DecklistFormat::MoxfieldText,
            "Atraxa, Praetors' Voice",
        ),
        (
            "March 7th",
            ARCHIDEKT_UR_DRAGON_100,
            DecklistFormat::ArchidektText,
            "The Ur-Dragon",
        ),
        (
            "Dan Heng",
            MTGA_KENRITH_100,
            DecklistFormat::MtgaText,
            "Kenrith, the Returned King",
        ),
        (
            "Himeko",
            EDHREC_KRENKO_100,
            DecklistFormat::EdhrecText,
            "Krenko, Mob Boss",
        ),
    ];

    let mut custom_decks = Vec::new();
    for (player, raw, expected_fmt, expected_cmdr) in deck_specs {
        let imported = import_decklist(raw, None)
            .unwrap_or_else(|e| panic!("failed importing custom deck for {player}: {e}"));
        assert_eq!(imported.source_format, expected_fmt);
        assert_eq!(imported.commanders.len(), 1);
        assert_eq!(imported.commanders[0].raw_name, expected_cmdr);
        assert_eq!(imported.commander_deck_size(), 100);

        let compiled = compile_from_imported_decklist(&imported, &opts)
            .unwrap_or_else(|e| panic!("failed compiling custom deck for {player}: {e:?}"));
        assert!(compiled.legality.is_legal);

        let deck_list = imported_to_deck_list(expected_cmdr, &imported);
        custom_decks.push((player, expected_cmdr, deck_list));
    }

    let cfg = DedicatedServerConfig {
        poll_interval: Duration::from_millis(2),
        clock_tick_interval: Duration::from_millis(40),
        ..DedicatedServerConfig::default()
    };
    let mut server =
        DedicatedCommanderServer::bind_with_config(loopback(), cfg).expect("bind server");
    let addr = server.local_addr();

    let mut p0 = DedicatedServerClient::connect(addr).expect("connect p0");
    let mut p1 = DedicatedServerClient::connect(addr).expect("connect p1");
    let mut p2 = DedicatedServerClient::connect(addr).expect("connect p2");
    let mut p3 = DedicatedServerClient::connect(addr).expect("connect p3");

    // Seat 0 creates room with custom imported Moxfield deck.
    p0.create_room(CreateRoomRequest {
        name: "G59 Custom-Deck Pod".to_owned(),
        format: FormatId::Commander,
        max_seats: 4,
        password: None,
        allow_spectators: true,
        chess_clock_secs: 120,
        creator_name: custom_decks[0].0.to_owned(),
        deck_id: DeckId::AstralExpress,
        submitted_deck: Some(custom_decks[0].2.clone()),
        seed: Some(59_004),
    })
    .expect("create room");

    let room_id = wait_for(&mut p0, |m| match m {
        DedicatedServerMsg::RoomCreated { room_id, seat, .. } => {
            assert_eq!(seat, 0);
            Some(room_id)
        }
        _ => None,
    });

    // Seats 1..=3 join with their custom imported Archidekt, MTGA, and EDHREC decks.
    for (idx, client) in [&mut p1, &mut p2, &mut p3].into_iter().enumerate() {
        let seat_idx = idx + 1;
        client
            .join_room(
                room_id.clone(),
                custom_decks[seat_idx].0,
                None,
                DeckId::ALL[seat_idx],
                Some(custom_decks[seat_idx].2.clone()),
            )
            .expect("join room with custom deck");
        let joined_seat = wait_for(client, |m| match m {
            DedicatedServerMsg::JoinedRoom { seat, lobby, .. } => {
                let seat_view = lobby
                    .seats
                    .iter()
                    .find(|s| s.seat == seat)
                    .expect("seat in lobby");
                assert!(
                    seat_view.custom_deck_name.is_some(),
                    "seat {seat} missing custom_deck_name"
                );
                Some(seat)
            }
            _ => None,
        });
        assert_eq!(joined_seat, seat_idx as u8);
    }

    // Start the live 4-player match with all 4 custom decks compiled and instantiated.
    p0.start_match().expect("start match");
    let mut clients = [&mut p0, &mut p1, &mut p2, &mut p3];
    for (seat_idx, client) in clients.iter_mut().enumerate() {
        let snap = wait_for(client, |m| match m {
            DedicatedServerMsg::MatchStarted { snapshot, .. } => Some(snapshot),
            _ => None,
        });
        assert_eq!(snap.viewer_hand.len(), 7, "seat {seat_idx} hand == 7");
        assert_eq!(
            snap.seats[seat_idx].command_zone.len(),
            1,
            "seat {seat_idx} commander in command zone"
        );
        assert_eq!(
            snap.seats[seat_idx].command_zone[0].name, custom_decks[seat_idx].1,
            "seat {seat_idx} should pilot its custom imported commander"
        );
        assert_eq!(snap.seats[seat_idx].life, 40);
    }

    // Keep opening hands for all 4 players (London Mulligan phase).
    for client in clients.iter_mut() {
        client
            .submit_command(ClientCommand::KeepHand {
                bottom_card_ids: Vec::new(),
            })
            .expect("keep hand");
    }

    // Wait until seat 0 exits mulligan phase.
    let mut turn_started = false;
    for _ in 0..40 {
        let snap = wait_for(clients[0], |m| match m {
            DedicatedServerMsg::PlayerSnapshot { snapshot, .. } => Some(snapshot),
            _ => None,
        });
        if snap.session_phase != SessionPhase::Mulligan {
            turn_started = true;
            break;
        }
    }
    assert!(turn_started, "match should exit mulligan phase");

    // Advance priority cleanly across all 4 seats so live commands are recorded on-server.
    let mut seen_turn_two = false;
    for _ in 0..24 {
        let active_holder = clients.iter_mut().enumerate().find_map(|(i, c)| {
            c.drain_events().into_iter().rev().find_map(|m| match m {
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    if snapshot.turn_number >= 2 =>
                {
                    Some((i, true))
                }
                DedicatedServerMsg::PlayerSnapshot { snapshot, .. }
                    if snapshot.priority_player.map(|p| p.0) == Some(i as u32) =>
                {
                    Some((i, false))
                }
                _ => None,
            })
        });

        if let Some((idx, is_t2)) = active_holder {
            if is_t2 {
                seen_turn_two = true;
                break;
            }
            let _ = clients[idx].submit_command(ClientCommand::PassPriority);
        } else {
            for c in clients.iter_mut() {
                let _ = c.submit_command(ClientCommand::PassPriority);
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }

    // Verify .efreplay JSONL export & deterministic checksum verification on the live match.
    let _ = seen_turn_two;
    clients[0].request_replay().expect("request replay");
    let replay_jsonl = wait_for(clients[0], |m| match m {
        DedicatedServerMsg::ReplayExport { jsonl, .. } => Some(jsonl),
        _ => None,
    });
    let report = verify_efreplay_jsonl(&replay_jsonl).expect("verify custom-deck .efreplay");
    assert_eq!(report.room_id, room_id.0);
    assert!(report.verified, "replay failed verification: {report:?}");

    server.shutdown();
}
