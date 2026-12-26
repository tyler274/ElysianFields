//! Deterministic showcase runner and JSON report for `ef-replay-theater-format`.

use ef_mtg_corpus::{DEFAULT_CORPUS_SEED, MultiplayerFormat};
use ef_spectator_broadcast_ui::{MomentKind, SpectatorOverlayMode};
use ef_stage3d_theater_player::{CameraShotKind, PlaybackSpeedMode};
use serde::{Deserialize, Serialize};

use crate::commentary::{CommentaryMarker, CommentaryRole, CommentaryTrack};
use crate::error::ReplayTheaterError;
use crate::format::{
    REPLAY_MAGIC, REPLAY_SCHEMA_VERSION, ReplayArchiveBuilder, ReplayArchiveV1, ReplayDelta,
    ReplayDeltaKind, ReplaySeat, ReplayState, SeatState, compute_archive_digest,
};
use crate::redaction::{ReplayViewScope, redact_state, verify_no_hidden_leak};
use crate::scrub::{ReplayScrubber, verify_all_ticks_seek_parity};

/// Structured offline verification summary emitted by [`run_replay_theater_showcase`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct ReplayTheaterReport {
    /// Archive identifier built for the showcase match.
    pub archive_id: String,
    /// Schema version written into the container header.
    pub schema_version: u16,
    /// Multiplayer rules format of the showcase pod.
    pub format: MultiplayerFormat,
    /// Deterministic match seed.
    pub seed: u64,
    /// Number of pod seats recorded.
    pub seat_count: usize,
    /// Total delta frames recorded.
    pub frame_count: usize,
    /// Configured keyframe interval in frames.
    pub keyframe_interval: u32,
    /// Total periodic keyframes persisted.
    pub keyframe_count: usize,
    /// Binary encoded byte length of the archive.
    pub encoded_bytes: usize,
    /// FNV-1a 64-bit integrity digest of the encoded archive.
    pub archive_digest: u64,
    /// True when binary encode -> decode round-tripped identically.
    pub round_trip_verified: bool,
    /// True when flipping a payload byte caused fail-closed rejection.
    pub corruption_rejected: bool,
    /// True when a future schema version (`v99`) was rejected fail-closed.
    pub forward_schema_rejected: bool,
    /// True when an obsolete schema version (`v0`) was rejected fail-closed.
    pub backward_schema_rejected: bool,
    /// True when forward/backward/alternating seeks matched linear replay at every tick.
    pub seek_parity_verified: bool,
    /// Distinct ticks checked for exact seek parity.
    pub ticks_verified: usize,
    /// Worst-case binary search probes observed during seek verification.
    pub max_keyframe_probes: usize,
    /// Mean delta frames replayed per seek.
    pub avg_deltas_replayed_on_seek: f64,
    /// True when `BroadcastSpectator` exposed zero hidden cards.
    pub spectator_redaction_verified: bool,
    /// True when `Seat(0)` exposed only its own hand/face-down exile and zero opponent/library cards.
    pub seat_redaction_verified: bool,
    /// True when `PostGameJudge` was blocked mid-game and permitted post-game.
    pub judge_audit_verified: bool,
    /// Commentary markers embedded inside the archive.
    pub commentary_marker_count: usize,
    /// Non-overlapping highlight bookmarks synthesized via `ef-spectator-broadcast-ui`.
    pub highlight_clip_count: usize,
    /// Byte length of the exported highlight reel JSON.
    pub highlight_reel_json_bytes: usize,
    /// Number of broadcast overlay frames bridged through `ef-spectator-broadcast-ui`.
    pub broadcast_frames_bridged: usize,
    /// Normal 1x scrub duration estimate (ms) across the match.
    pub playback_normal_ms: u64,
    /// Turbo 2x scrub duration estimate (ms) across the match.
    pub playback_turbo_ms: u64,
    /// Instant skip scrub duration estimate (ms) across the match.
    pub playback_skip_ms: u64,
    /// Deterministic FNV-1a digest over core showcase metrics.
    pub deterministic_digest: u64,
}

fn build_showcase_archive() -> ReplayArchiveV1 {
    let seats = vec![
        ReplaySeat {
            seat_id: 0,
            display_name: "Stelle".to_owned(),
            commander_name: Some("Stelle, Trailblazer".to_owned()),
            team_id: None,
        },
        ReplaySeat {
            seat_id: 1,
            display_name: "March 7th".to_owned(),
            commander_name: Some("March 7th, Preservation".to_owned()),
            team_id: None,
        },
        ReplaySeat {
            seat_id: 2,
            display_name: "Dan Heng".to_owned(),
            commander_name: Some("Dan Heng, Hunt".to_owned()),
            team_id: None,
        },
        ReplaySeat {
            seat_id: 3,
            display_name: "Himeko".to_owned(),
            commander_name: Some("Himeko, Erudition".to_owned()),
            team_id: None,
        },
    ];

    let initial_seats = vec![
        SeatState {
            seat_id: 0,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec!["S0SecretHandAlpha".to_owned(), "Sol Ring".to_owned()],
            library: vec!["S0SecretLibTop".to_owned(), "Arcane Signet".to_owned()],
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec!["S0SecretExileDown".to_owned()],
            command_zone: vec!["Stelle, Trailblazer".to_owned()],
            eliminated: false,
        },
        SeatState {
            seat_id: 1,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec!["S1SecretHandBeta".to_owned()],
            library: vec!["S1SecretLibTop".to_owned()],
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec!["S1SecretExileDown".to_owned()],
            command_zone: vec!["March 7th, Preservation".to_owned()],
            eliminated: false,
        },
        SeatState {
            seat_id: 2,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec!["S2SecretHandGamma".to_owned()],
            library: vec!["S2SecretLibTop".to_owned()],
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec![],
            command_zone: vec!["Dan Heng, Hunt".to_owned()],
            eliminated: false,
        },
        SeatState {
            seat_id: 3,
            life: 40,
            commander_damage_taken: 0,
            poison: 0,
            hand: vec!["S3SecretHandDelta".to_owned()],
            library: vec!["S3SecretLibTop".to_owned()],
            battlefield: vec![],
            graveyard: vec![],
            exile_face_up: vec![],
            exile_face_down: vec![],
            command_zone: vec!["Himeko, Erudition".to_owned()],
            eliminated: false,
        },
    ];

    let initial_state = ReplayState {
        tick: 0,
        seq: 0,
        active_seat: 0,
        turn_number: 1,
        phase_label: "opening_hand".to_owned(),
        stack: vec![],
        seats: initial_seats,
        music_state_hint: Some("calm_exploration".to_owned()),
        camera_shot: Some(CameraShotKind::EstablishingWide),
        win_prob_bps: Vec::new(),
    };

    let mut builder = ReplayArchiveBuilder::new(
        "ef-g42-commander-showcase",
        MultiplayerFormat::FreeForAllCommander,
        DEFAULT_CORPUS_SEED,
        4,
        seats,
        initial_state,
    )
    .expect("showcase builder init must succeed")
    .with_metadata("event", "Astral Invitational Pod 01")
    .with_metadata("engine", "ef-replay-theater-format");

    let script = vec![
        (
            10,
            1,
            0,
            vec![
                ReplayDeltaKind::PlayPublicCard {
                    seat_id: 0,
                    card: "Sol Ring".to_owned(),
                    from_hand: true,
                },
                ReplayDeltaKind::TheaterCue {
                    camera_shot: CameraShotKind::SpeakerCloseUp,
                    music_hint: "opening_ramp".to_owned(),
                },
            ],
        ),
        (
            20,
            2,
            0,
            vec![ReplayDeltaKind::DrawCard {
                seat_id: 0,
                card: "Arcane Signet".to_owned(),
            }],
        ),
        (
            30,
            3,
            1,
            vec![
                ReplayDeltaKind::AdvanceTurn {
                    next_seat: 1,
                    turn_number: 1,
                    phase_label: "main_1".to_owned(),
                },
                ReplayDeltaKind::PlayPublicCard {
                    seat_id: 1,
                    card: "Glacial Shield".to_owned(),
                    from_hand: false,
                },
            ],
        ),
        (
            40,
            4,
            2,
            vec![
                ReplayDeltaKind::AdvanceTurn {
                    next_seat: 2,
                    turn_number: 1,
                    phase_label: "combat".to_owned(),
                },
                ReplayDeltaKind::CommanderDamage {
                    seat_id: 3,
                    amount: 6,
                },
            ],
        ),
        (
            50,
            5,
            3,
            vec![
                ReplayDeltaKind::AdvanceTurn {
                    next_seat: 3,
                    turn_number: 1,
                    phase_label: "main_2".to_owned(),
                },
                ReplayDeltaKind::CastToStack {
                    seat_id: 3,
                    card: "Orbital Volley".to_owned(),
                    from_hand: false,
                },
            ],
        ),
        (
            60,
            6,
            1,
            vec![
                ReplayDeltaKind::CastToStack {
                    seat_id: 1,
                    card: "Counterspell".to_owned(),
                    from_hand: false,
                },
                ReplayDeltaKind::TheaterCue {
                    camera_shot: CameraShotKind::TwoShotConversation,
                    music_hint: "stack_tension".to_owned(),
                },
            ],
        ),
        (
            70,
            7,
            0,
            vec![
                ReplayDeltaKind::ResolveTopStack {
                    to_graveyard_seat: Some(1),
                    to_battlefield_seat: None,
                },
                ReplayDeltaKind::ResolveTopStack {
                    to_graveyard_seat: Some(3),
                    to_battlefield_seat: None,
                },
            ],
        ),
        (
            80,
            8,
            0,
            vec![
                ReplayDeltaKind::AdvanceTurn {
                    next_seat: 0,
                    turn_number: 2,
                    phase_label: "combat".to_owned(),
                },
                ReplayDeltaKind::LifeChange {
                    seat_id: 1,
                    delta: -12,
                },
                ReplayDeltaKind::TheaterCue {
                    camera_shot: CameraShotKind::BossPhaseReveal,
                    music_hint: "boss_phase_two".to_owned(),
                },
            ],
        ),
        (
            90,
            9,
            2,
            vec![
                ReplayDeltaKind::ExileFaceDown {
                    seat_id: 2,
                    card: "S2SecretExileDown".to_owned(),
                    from_hand: false,
                },
                ReplayDeltaKind::PoisonAdd {
                    seat_id: 1,
                    amount: 4,
                },
            ],
        ),
        (
            100,
            10,
            0,
            vec![
                ReplayDeltaKind::PlayPublicCard {
                    seat_id: 0,
                    card: "Astral Express".to_owned(),
                    from_hand: false,
                },
                ReplayDeltaKind::LifeChange {
                    seat_id: 3,
                    delta: -18,
                },
            ],
        ),
        (
            110,
            11,
            0,
            vec![
                ReplayDeltaKind::CommanderDamage {
                    seat_id: 1,
                    amount: 21,
                },
                ReplayDeltaKind::MoveToGraveyard {
                    seat_id: 1,
                    card: "Glacial Shield".to_owned(),
                    from_battlefield: true,
                },
            ],
        ),
        (
            120,
            12,
            0,
            vec![
                ReplayDeltaKind::LifeChange {
                    seat_id: 2,
                    delta: -40,
                },
                ReplayDeltaKind::EliminateSeat { seat_id: 3 },
                ReplayDeltaKind::TheaterCue {
                    camera_shot: CameraShotKind::TabletopPullback,
                    music_hint: "victory_coda".to_owned(),
                },
            ],
        ),
    ];

    for (tick, seq, actor_seat, ops) in script {
        builder
            .push_delta(ReplayDelta {
                tick,
                seq,
                actor_seat,
                ops,
            })
            .expect("showcase delta must apply cleanly");
    }

    let mut commentary = CommentaryTrack::new("astral-invitational-desk");
    let markers = vec![
        CommentaryMarker {
            marker_id: "mk-01-sol-ring".to_owned(),
            tick_start: 10,
            tick_end: 18,
            role: CommentaryRole::Caster,
            speaker: "Booth A".to_owned(),
            text: "Stelle opens with a turn-one Sol Ring".to_owned(),
            moment_kind: Some(MomentKind::CommanderCast),
            camera_shot: Some(CameraShotKind::SpeakerCloseUp),
            featured_seats: vec![0],
            spoiler_safe: true,
        },
        CommentaryMarker {
            marker_id: "mk-02-counter-war".to_owned(),
            tick_start: 50,
            tick_end: 70,
            role: CommentaryRole::Director,
            speaker: "Camera Desk".to_owned(),
            text: "Stack exchange over Orbital Volley".to_owned(),
            moment_kind: Some(MomentKind::CounterWar),
            camera_shot: Some(CameraShotKind::TwoShotConversation),
            featured_seats: vec![1, 3],
            spoiler_safe: true,
        },
        CommentaryMarker {
            marker_id: "mk-03-phase-two".to_owned(),
            tick_start: 80,
            tick_end: 88,
            role: CommentaryRole::AutoHighlight,
            speaker: "Director Bot".to_owned(),
            text: "Pod shifts into phase two pace".to_owned(),
            moment_kind: Some(MomentKind::BossPhaseTwo),
            camera_shot: Some(CameraShotKind::BossPhaseReveal),
            featured_seats: vec![0, 1],
            spoiler_safe: true,
        },
        CommentaryMarker {
            marker_id: "mk-04-judge-audit".to_owned(),
            tick_start: 90,
            tick_end: 95,
            role: CommentaryRole::Judge,
            speaker: "Head Judge".to_owned(),
            text: "Verified face-down exile legality post-game".to_owned(),
            moment_kind: None,
            camera_shot: None,
            featured_seats: vec![2],
            spoiler_safe: false,
        },
        CommentaryMarker {
            marker_id: "mk-05-lethal".to_owned(),
            tick_start: 110,
            tick_end: 120,
            role: CommentaryRole::Caster,
            speaker: "Booth A".to_owned(),
            text: "Stelle seals the pod with lethal commander damage".to_owned(),
            moment_kind: Some(MomentKind::LethalSwing),
            camera_shot: Some(CameraShotKind::TabletopPullback),
            featured_seats: vec![0, 1, 2, 3],
            spoiler_safe: true,
        },
    ];
    for marker in markers {
        commentary
            .add_marker(marker)
            .expect("showcase marker must be valid");
    }
    builder
        .set_commentary(commentary)
        .expect("showcase commentary must validate");

    builder
        .build()
        .expect("showcase archive must build cleanly")
}

fn patch_header_version_with_valid_digest(encoded: &[u8], version: u16) -> Vec<u8> {
    let mut patched = encoded.to_vec();
    patched[4..6].copy_from_slice(&version.to_le_bytes());
    let mut prefix = [0u8; 32];
    prefix.copy_from_slice(&patched[0..32]);
    let digest = compute_archive_digest(&prefix, &patched[40..]);
    patched[32..40].copy_from_slice(&digest.to_le_bytes());
    debug_assert_eq!(&patched[0..4], &REPLAY_MAGIC);
    patched
}

/// Runs the deterministic G42.3 replay theater showcase verifying archive round-trip, corruption
/// rejection, forward/backward schema rejection, `O(log K)` keyframe seek parity, view-scoped
/// redaction, commentary highlight reels, and broadcast overlay bridging.
#[must_use]
pub fn run_replay_theater_showcase() -> ReplayTheaterReport {
    let archive = build_showcase_archive();
    let encoded = archive
        .encode_binary()
        .expect("showcase archive must encode");
    let decoded =
        ReplayArchiveV1::decode_binary(&encoded).expect("showcase archive must round-trip");
    let round_trip_verified = decoded == archive;
    let archive_digest = decoded
        .archive_digest()
        .expect("showcase digest must compute");

    let mut corrupted = encoded.clone();
    let flip_idx = corrupted.len() - 5;
    corrupted[flip_idx] ^= 0xAA;
    let corruption_rejected = matches!(
        ReplayArchiveV1::decode_binary(&corrupted),
        Err(ReplayTheaterError::DigestMismatch { .. })
    );

    let future_bytes = patch_header_version_with_valid_digest(&encoded, 99);
    let forward_schema_rejected = matches!(
        ReplayArchiveV1::decode_binary(&future_bytes),
        Err(ReplayTheaterError::SchemaTooNew { .. })
    );

    let old_bytes = patch_header_version_with_valid_digest(&encoded, 0);
    let backward_schema_rejected = matches!(
        ReplayArchiveV1::decode_binary(&old_bytes),
        Err(ReplayTheaterError::SchemaTooOld { .. })
    );

    let parity = verify_all_ticks_seek_parity(&decoded).expect("seek parity must succeed");

    let mut scrubber = ReplayScrubber::new(&decoded).expect("scrubber init");
    let mid_seek = scrubber.seek_tick(90).expect("seek tick 90");
    let spectator_frame = redact_state(
        &mid_seek.state,
        &decoded.seats,
        ReplayViewScope::BroadcastSpectator,
        false,
    )
    .expect("spectator frame");
    let spectator_redaction_verified = verify_no_hidden_leak(&spectator_frame, &mid_seek.state)
        .is_ok()
        && !spectator_frame.exposes_in_private_zone("S0SecretHandAlpha")
        && !spectator_frame.exposes_in_private_zone("S0SecretLibTop")
        && !spectator_frame.exposes_in_private_zone("S1SecretExileDown");

    let seat0_frame = redact_state(
        &mid_seek.state,
        &decoded.seats,
        ReplayViewScope::Seat(0),
        false,
    )
    .expect("seat 0 frame");
    let seat_redaction_verified = verify_no_hidden_leak(&seat0_frame, &mid_seek.state).is_ok()
        && seat0_frame.exposes_in_private_zone("S0SecretHandAlpha")
        && seat0_frame.exposes_in_private_zone("S0SecretExileDown")
        && !seat0_frame.exposes_in_private_zone("S0SecretLibTop")
        && !seat0_frame.exposes_in_private_zone("S1SecretHandBeta")
        && !seat0_frame.exposes_in_private_zone("S2SecretExileDown");

    let judge_blocked_live = matches!(
        redact_state(
            &mid_seek.state,
            &decoded.seats,
            ReplayViewScope::PostGameJudge,
            false,
        ),
        Err(ReplayTheaterError::ForbiddenRedactionLeak { .. })
    );
    let judge_frame = redact_state(
        &mid_seek.state,
        &decoded.seats,
        ReplayViewScope::PostGameJudge,
        true,
    )
    .expect("post-game judge frame");
    let judge_audit_verified = judge_blocked_live
        && judge_frame.has_any_revealed_library()
        && judge_frame.exposes_in_private_zone("S0SecretLibTop")
        && judge_frame.exposes_in_private_zone("S2SecretExileDown");

    let reel = decoded
        .commentary
        .build_highlight_reel("ef-g42-highlight-reel", true)
        .expect("highlight reel must build");
    let reel_json = reel
        .export_json()
        .expect("highlight reel JSON must serialize");

    let public_overlay = spectator_frame
        .to_broadcast_frame(
            &decoded.seats,
            2,
            SpectatorOverlayMode::DelayRedacted,
            reel.active_at(85),
        )
        .expect("public overlay");
    let caster_overlay = judge_frame
        .to_broadcast_frame(
            &decoded.seats,
            2,
            SpectatorOverlayMode::CasterHandRevealDelayed,
            reel.active_at(85),
        )
        .expect("caster overlay");
    let broadcast_frames_bridged = usize::from(!public_overlay.has_revealed_hands())
        + usize::from(caster_overlay.has_revealed_hands());

    scrubber.set_speed_mode(PlaybackSpeedMode::Normal1x);
    let playback_normal_ms = scrubber.scaled_scrub_duration_ms(0, 120, 100);
    scrubber.set_speed_mode(PlaybackSpeedMode::Turbo2x);
    let playback_turbo_ms = scrubber.scaled_scrub_duration_ms(0, 120, 100);
    scrubber.set_speed_mode(PlaybackSpeedMode::SkipInstant);
    let playback_skip_ms = scrubber.scaled_scrub_duration_ms(0, 120, 100);

    let digest_input = serde_json::json!({
        "archive_digest": archive_digest,
        "frame_count": decoded.deltas.len(),
        "keyframe_count": decoded.keyframes.len(),
        "ticks_verified": parity.ticks_verified,
        "highlight_clip_count": reel.len(),
    });
    let deterministic_digest =
        ef_mtg_corpus::fnv1a_64(&serde_json::to_vec(&digest_input).unwrap_or_default());

    ReplayTheaterReport {
        archive_id: decoded.archive_id,
        schema_version: REPLAY_SCHEMA_VERSION,
        format: decoded.format,
        seed: decoded.seed,
        seat_count: decoded.seats.len(),
        frame_count: decoded.deltas.len(),
        keyframe_interval: decoded.keyframe_interval,
        keyframe_count: decoded.keyframes.len(),
        encoded_bytes: encoded.len(),
        archive_digest,
        round_trip_verified,
        corruption_rejected,
        forward_schema_rejected,
        backward_schema_rejected,
        seek_parity_verified: parity.all_exact_matches,
        ticks_verified: parity.ticks_verified,
        max_keyframe_probes: parity.max_keyframe_probes,
        avg_deltas_replayed_on_seek: parity.avg_deltas_replayed,
        spectator_redaction_verified,
        seat_redaction_verified,
        judge_audit_verified,
        commentary_marker_count: decoded.commentary.len(),
        highlight_clip_count: reel.len(),
        highlight_reel_json_bytes: reel_json.len(),
        broadcast_frames_bridged,
        playback_normal_ms,
        playback_turbo_ms,
        playback_skip_ms,
        deterministic_digest,
    }
}

/// Returns pretty-printed deterministic JSON output from [`run_replay_theater_showcase`].
#[must_use]
pub fn run_replay_theater_showcase_json() -> String {
    serde_json::to_string_pretty(&run_replay_theater_showcase())
        .expect("ReplayTheaterReport must always serialize cleanly")
}
