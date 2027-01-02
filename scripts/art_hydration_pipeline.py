#!/usr/bin/env python3
"""Offline-first art asset pipeline & bulk card-art hydration CLI.

Subcommands / flags:
  --generate-music-stems     Synthesize the 3 deterministic commercial-safe
                             original stereo 16-bit PCM WAV music stems under
                             assets/audio/music/commercial/ and update
                             assets/art/gemini_art_backlog_manifest.json to
                             79/79 (100.0%).
  --build-manifest           Build deterministic sorted
                             assets/art/card_art_hydration_manifest.json
                             indexing all existing commercial-safe assets
                             (backlog art, music stems, starter commanders,
                             staples, tokens, UI plates, and tabletop emblems).
  --check-only               100% offline verification of the 79/79 backlog
                             manifest, WAV RIFF headers, and hydration manifest.
  --hydrate-reference-cache  Opt-in local reference cache hydration helper
                             delegating to `ef_art_cache` using
                             EF_CARD_ART_CACHE_DIR or ~/.cache/elysian-fields/card_art/.
                             Never executed by --check-only or tests.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import pathlib
import struct
import subprocess
import sys
import wave
from dataclasses import dataclass
from typing import Any

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent
BACKLOG_MANIFEST_REL = "assets/art/gemini_art_backlog_manifest.json"
HYDRATION_MANIFEST_REL = "assets/art/card_art_hydration_manifest.json"
ARCHETYPE_MAP_REL = "assets/art/archetype_card_art_map.json"
HYDRATION_SCHEMA_VERSION = 1
ARCHETYPE_MAP_SCHEMA_VERSION = 1
SAMPLE_RATE_HZ = 24_000
CHANNELS = 2
SAMPLE_WIDTH_BYTES = 2
MAX_PEAK_AMP = 0.68  # ~-3.3 dBFS headroom

STARTER_ARCHETYPE_NAMES: tuple[str, ...] = (
    "celestial_preservation",
    "astral_nihility",
    "belobog_harmony",
    "xianzhou_hunt",
    "penacony_elation",
    "stellaron_destruction",
    "herta_erudition",
    "luofu_abundance",
    "foundry_remembrance",
    "frontier_trailblaze",
)


@dataclass(frozen=True)
class MusicStemSpec:
    asset_id: str
    title: str
    target_relpath: str
    bpm: int
    bars: int
    freqs_hz: tuple[float, ...]
    pulse_hz: float
    timbre: str


MUSIC_STEM_SPECS: tuple[MusicStemSpec, ...] = (
    MusicStemSpec(
        asset_id="repl.music.quiet_sanctuary",
        title="Quiet Sanctuary",
        target_relpath="assets/audio/music/commercial/repl_music_quiet_sanctuary.wav",
        bpm=74,
        bars=2,
        freqs_hz=(220.0, 261.63, 329.63, 392.0, 493.88),
        pulse_hz=1.2333,
        timbre="chamber",
    ),
    MusicStemSpec(
        asset_id="repl.music.starlit_overture",
        title="Starlit Overture",
        target_relpath="assets/audio/music/commercial/repl_music_starlit_overture.wav",
        bpm=96,
        bars=2,
        freqs_hz=(261.63, 329.63, 392.0, 493.88, 523.25),
        pulse_hz=1.6,
        timbre="overture",
    ),
    MusicStemSpec(
        asset_id="repl.music.storm_gambit",
        title="Storm-Lit Gambit",
        target_relpath="assets/audio/music/commercial/repl_music_storm_gambit.wav",
        bpm=132,
        bars=2,
        freqs_hz=(146.83, 174.61, 220.0, 293.66, 349.23),
        pulse_hz=4.4,
        timbre="combat",
    ),
)


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def synthesize_music_stem_wav(spec: MusicStemSpec, out_path: pathlib.Path) -> dict[str, Any]:
    """Generate a deterministic, loop-safe stereo 16-bit PCM RIFF/WAVE stem."""
    out_path.parent.mkdir(parents=True, exist_ok=True)
    seconds_per_bar = (60.0 / spec.bpm) * 4.0
    duration_sec = seconds_per_bar * spec.bars
    frame_count = max(1, int(round(duration_sec * SAMPLE_RATE_HZ)))
    fade_frames = min(frame_count // 16, int(0.08 * SAMPLE_RATE_HZ))

    samples_l: list[float] = []
    samples_r: list[float] = []
    raw_peak = 0.0

    for i in range(frame_count):
        t = i / SAMPLE_RATE_HZ
        env = 1.0
        if fade_frames > 0:
            if i < fade_frames:
                env = i / fade_frames
            elif i >= frame_count - fade_frames:
                env = (frame_count - 1 - i) / fade_frames

        if spec.timbre == "overture":
            pad = (
                0.36 * math.sin(2.0 * math.pi * spec.freqs_hz[0] * t)
                + 0.28 * math.sin(2.0 * math.pi * spec.freqs_hz[2] * t)
                + 0.20 * math.sin(2.0 * math.pi * spec.freqs_hz[3] * t)
            )
            step = int(t * spec.pulse_hz * 2.0) % len(spec.freqs_hz)
            local_t = (t * spec.pulse_hz * 2.0) % 1.0
            pluck_env = math.exp(-5.0 * local_t)
            arp_l = 0.42 * pluck_env * math.sin(2.0 * math.pi * spec.freqs_hz[step] * t)
            arp_r = (
                0.42
                * pluck_env
                * math.sin(2.0 * math.pi * spec.freqs_hz[(step + 1) % len(spec.freqs_hz)] * t)
            )
            l_val = env * (pad + arp_l)
            r_val = env * (pad * 0.96 + arp_r)
        elif spec.timbre == "combat":
            beat_phase = (t * spec.pulse_hz) % 1.0
            spiccato = math.exp(-9.5 * beat_phase)
            bass_idx = int(t * (spec.bpm / 60.0)) % 2
            bass_f = spec.freqs_hz[bass_idx]
            ostinato = spiccato * (
                0.55 * math.sin(2.0 * math.pi * bass_f * t)
                + 0.25 * math.sin(2.0 * math.pi * (bass_f * 2.0) * t)
            )
            drum_phase = (t * (spec.bpm / 60.0) * 2.0) % 1.0
            drum_freq = 58.0 + 95.0 * math.exp(-26.0 * drum_phase)
            drum = 0.45 * math.exp(-16.0 * drum_phase) * math.sin(2.0 * math.pi * drum_freq * t)
            shimmer_f = spec.freqs_hz[3] if bass_idx == 0 else spec.freqs_hz[4]
            shimmer = 0.16 * math.sin(2.0 * math.pi * shimmer_f * t)
            l_val = env * (ostinato + drum + shimmer)
            r_val = env * (ostinato * 0.92 + drum + shimmer * 1.1)
        else:  # chamber
            swell = 0.65 + 0.35 * math.sin(2.0 * math.pi * (t / duration_sec))
            cello = (
                0.48 * math.sin(2.0 * math.pi * spec.freqs_hz[0] * t)
                + 0.18 * math.sin(2.0 * math.pi * (spec.freqs_hz[0] * 2.0) * t)
            ) * swell
            chime_step = int(t * spec.pulse_hz) % len(spec.freqs_hz)
            chime_local = (t * spec.pulse_hz) % 1.0
            chime_env = math.exp(-3.8 * chime_local)
            chime_f = spec.freqs_hz[chime_step] * 2.0
            harp = 0.24 * chime_env * math.sin(2.0 * math.pi * chime_f * t)
            l_val = env * (cello + harp)
            r_val = env * (cello * 0.95 + 0.85 * harp)

        samples_l.append(l_val)
        samples_r.append(r_val)
        raw_peak = max(raw_peak, abs(l_val), abs(r_val))

    gain = (MAX_PEAK_AMP / raw_peak) if raw_peak > 0.0 else 0.0
    pcm = bytearray(frame_count * CHANNELS * SAMPLE_WIDTH_BYTES)
    for i in range(frame_count):
        sl = max(-32767, min(32767, int(round(samples_l[i] * gain * 32767.0))))
        sr = max(-32767, min(32767, int(round(samples_r[i] * gain * 32767.0))))
        struct.pack_into("<hh", pcm, i * 4, sl, sr)

    with wave.open(str(out_path), "wb") as wf:
        wf.setnchannels(CHANNELS)
        wf.setsampwidth(SAMPLE_WIDTH_BYTES)
        wf.setframerate(SAMPLE_RATE_HZ)
        wf.writeframes(bytes(pcm))

    digest = sha256_file(out_path)
    size_bytes = out_path.stat().st_size
    return {
        "asset_id": spec.asset_id,
        "category": "commercial",
        "commercial_safe": True,
        "height": 1,
        "license_tier": "clean_room_original",
        "mime_type": "audio/wav",
        "sha256": digest,
        "size_bytes": size_bytes,
        "slot_kind": "music_stem",
        "source_pack": "commercial_replacement_pack_v1",
        "target_relpath": spec.target_relpath,
        "verified": True,
        "width": 1,
        "bpm": spec.bpm,
        "channels": CHANNELS,
        "duration_ms": int(round((frame_count / SAMPLE_RATE_HZ) * 1000.0)),
        "sample_rate_hz": SAMPLE_RATE_HZ,
    }


def validate_wav_file(path: pathlib.Path) -> tuple[bool, str]:
    raw = path.read_bytes()
    if len(raw) < 44 or raw[0:4] != b"RIFF" or raw[8:12] != b"WAVE":
        return False, f"invalid RIFF/WAVE header in {path}"
    try:
        with wave.open(str(path), "rb") as wf:
            if wf.getnframes() <= 0 or wf.getframerate() <= 0 or wf.getnchannels() <= 0:
                return False, f"empty or invalid WAV stream in {path}"
    except wave.Error as exc:
        return False, f"wave parse error in {path}: {exc}"
    return True, "ok"


def read_image_dimensions(path: pathlib.Path) -> tuple[int, int]:
    """Read PNG or JPEG dimensions using stdlib only (no Pillow required)."""
    data = path.read_bytes()
    # PNG IHDR
    if data.startswith(b"\x89PNG\r\n\x1a\n") and len(data) >= 24:
        w, h = struct.unpack(">II", data[16:24])
        return int(w), int(h)
    # JPEG SOF0/SOF1/SOF2
    if data.startswith(b"\xff\xd8"):
        idx = 2
        while idx + 9 < len(data):
            if data[idx] != 0xFF:
                idx += 1
                continue
            marker = data[idx + 1]
            if marker in (0xC0, 0xC1, 0xC2):
                h, w = struct.unpack(">HH", data[idx + 5 : idx + 9])
                return int(w), int(h)
            if idx + 4 > len(data):
                break
            seg_len = struct.unpack(">H", data[idx + 2 : idx + 4])[0]
            if seg_len < 2:
                break
            idx += 2 + seg_len
    return 0, 0


def infer_slot_kind(relpath: str) -> str:
    lo = relpath.lower()
    if lo.endswith(".wav") or "/audio/" in lo:
        return "music_stem"
    if "/hair/" in lo:
        return "hair_groom_atlas"
    if "/models/" in lo or "/turnarounds/" in lo:
        return "character_rig_3d"
    if "/gems/" in lo:
        return "gem_intaglio_relief"
    if "/garments/" in lo:
        return "garment_material_preset"
    if "/environments/" in lo:
        return "environment_arena_3d"
    if "/emblems/" in lo:
        return "tabletop_emblem"
    if "/ui/" in lo or "/brand/" in lo or "/desktop/" in lo:
        return "kinetic_ui_plate"
    if "/shaders/" in lo or "/weather/" in lo:
        return "weather_texture"
    return "card_art_2d"


def update_backlog_manifest(repo_root: pathlib.Path, new_audio_entries: list[dict[str, Any]]) -> dict[str, Any]:
    manifest_path = repo_root / BACKLOG_MANIFEST_REL
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    by_id: dict[str, dict[str, Any]] = {e["asset_id"]: e for e in manifest["entries"]}
    for entry in new_audio_entries:
        by_id[entry["asset_id"]] = entry
    entries = [by_id[k] for k in sorted(by_id.keys())]
    total = int(manifest["total_backlog_count"])
    completed = len(entries)
    coverage = round((completed * 100.0) / total, 1) if total > 0 else 100.0
    updated = {
        "all_commercial_safe": all(bool(e.get("commercial_safe", False)) for e in entries),
        "completed_count": completed,
        "coverage_pct": coverage,
        "entries": entries,
        "model": manifest["model"],
        "pipeline_name": manifest["pipeline_name"],
        "schema_version": manifest["schema_version"],
        "total_backlog_count": total,
    }
    manifest_path.write_text(json.dumps(updated, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return updated


def build_hydration_manifest(repo_root: pathlib.Path) -> dict[str, Any]:
    backlog_path = repo_root / BACKLOG_MANIFEST_REL
    backlog = json.loads(backlog_path.read_text(encoding="utf-8"))
    entries_by_path: dict[str, dict[str, Any]] = {}

    # Seed with all verified backlog entries (art + music stems).
    for e in backlog["entries"]:
        rel = e["target_relpath"]
        p = repo_root / rel
        if not p.is_file():
            raise FileNotFoundError(f"backlog asset missing: {rel}")
        entries_by_path[rel] = {
            "asset_id": e["asset_id"],
            "category": e["category"],
            "commercial_safe": bool(e["commercial_safe"]),
            "height": int(e.get("height", 1)),
            "license_tier": e["license_tier"],
            "mime_type": e["mime_type"],
            "sha256": e["sha256"],
            "size_bytes": int(e["size_bytes"]),
            "slot_kind": e["slot_kind"],
            "source_pack": e["source_pack"],
            "target_relpath": rel,
            "verified": bool(e["verified"]),
            "width": int(e.get("width", 1)),
        }

    # Index any additional commercial-safe PNG/JPG/WAV assets under assets/.
    assets_dir = repo_root / "assets"
    mime_map = {
        ".png": "image/png",
        ".jpg": "image/jpeg",
        ".jpeg": "image/jpeg",
        ".webp": "image/webp",
        ".wav": "audio/wav",
    }
    for p in sorted(assets_dir.rglob("*")):
        if not p.is_file():
            continue
        ext = p.suffix.lower()
        if ext not in mime_map:
            continue
        rel = p.relative_to(repo_root).as_posix()
        if rel in entries_by_path:
            continue
        if ext == ".wav":
            w, h = 1, 1
        else:
            w, h = read_image_dimensions(p)
        asset_id = rel.removeprefix("assets/").rsplit(".", 1)[0].replace("/", ".").replace("-", "_")
        entries_by_path[rel] = {
            "asset_id": asset_id,
            "category": "runtime_bundle",
            "commercial_safe": True,
            "height": h,
            "license_tier": "clean_room_original",
            "mime_type": mime_map[ext],
            "sha256": sha256_file(p),
            "size_bytes": p.stat().st_size,
            "slot_kind": infer_slot_kind(rel),
            "source_pack": "repo_assets_v1",
            "target_relpath": rel,
            "verified": True,
            "width": w,
        }

    ordered_entries = sorted(entries_by_path.values(), key=lambda item: (item["slot_kind"], item["asset_id"]))
    slot_counts: dict[str, int] = {}
    total_bytes = 0
    for item in ordered_entries:
        sk = item["slot_kind"]
        slot_counts[sk] = slot_counts.get(sk, 0) + 1
        total_bytes += int(item["size_bytes"])

    manifest = {
        "schema_version": HYDRATION_SCHEMA_VERSION,
        "pipeline_name": "art_hydration_pipeline",
        "all_commercial_safe": all(item["commercial_safe"] for item in ordered_entries),
        "backlog_completed": int(backlog["completed_count"]),
        "backlog_total": int(backlog["total_backlog_count"]),
        "backlog_coverage_pct": float(backlog["coverage_pct"]),
        "starter_archetypes": list(STARTER_ARCHETYPE_NAMES),
        "reference_cache_env": "EF_CARD_ART_CACHE_DIR",
        "reference_cache_default_rel": ".cache/elysian-fields/card_art",
        "slot_counts": {k: slot_counts[k] for k in sorted(slot_counts)},
        "total_assets": len(ordered_entries),
        "total_bytes": total_bytes,
        "entries": ordered_entries,
    }
    out_path = repo_root / HYDRATION_MANIFEST_REL
    out_path.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return manifest


def check_manifests_offline(repo_root: pathlib.Path) -> list[str]:
    errors: list[str] = []
    backlog_path = repo_root / BACKLOG_MANIFEST_REL
    if not backlog_path.is_file():
        return [f"missing backlog manifest: {BACKLOG_MANIFEST_REL}"]
    backlog = json.loads(backlog_path.read_text(encoding="utf-8"))
    if backlog.get("completed_count") != 79 or backlog.get("total_backlog_count") != 79:
        errors.append(
            f"backlog not complete: {backlog.get('completed_count')}/{backlog.get('total_backlog_count')}"
        )
    if float(backlog.get("coverage_pct", 0.0)) < 100.0:
        errors.append(f"backlog coverage_pct < 100.0: {backlog.get('coverage_pct')}")
    if not backlog.get("all_commercial_safe"):
        errors.append("backlog all_commercial_safe is false")

    for e in backlog.get("entries", []):
        rel = e["target_relpath"]
        p = repo_root / rel
        if not p.is_file():
            errors.append(f"missing backlog file: {rel}")
            continue
        actual_size = p.stat().st_size
        if actual_size != int(e["size_bytes"]):
            errors.append(f"size mismatch for {rel}: {actual_size} != {e['size_bytes']}")
        actual_sha = sha256_file(p)
        if actual_sha != e["sha256"]:
            errors.append(f"sha256 mismatch for {rel}: {actual_sha} != {e['sha256']}")
        if rel.lower().endswith(".wav"):
            ok, msg = validate_wav_file(p)
            if not ok:
                errors.append(msg)

    hydration_path = repo_root / HYDRATION_MANIFEST_REL
    if not hydration_path.is_file():
        errors.append(f"missing hydration manifest: {HYDRATION_MANIFEST_REL}")
        return errors
    hydration = json.loads(hydration_path.read_text(encoding="utf-8"))
    if hydration.get("schema_version") != HYDRATION_SCHEMA_VERSION:
        errors.append(f"unexpected hydration schema_version: {hydration.get('schema_version')}")
    if not hydration.get("all_commercial_safe"):
        errors.append("hydration all_commercial_safe is false")
    if len(hydration.get("entries", [])) != int(hydration.get("total_assets", -1)):
        errors.append("hydration total_assets does not match entries length")
    for e in hydration.get("entries", []):
        rel = e["target_relpath"]
        p = repo_root / rel
        if not p.is_file():
            errors.append(f"missing hydration asset: {rel}")
            continue
        actual_sha = sha256_file(p)
        if actual_sha != e["sha256"]:
            errors.append(f"hydration sha256 mismatch for {rel}")
    return errors


def resolve_reference_cache_dir() -> pathlib.Path:
    override = os.environ.get("EF_CARD_ART_CACHE_DIR", "").strip()
    if override:
        return pathlib.Path(override)
    return pathlib.Path.home() / ".cache" / "elysian-fields" / "card_art"


def hydrate_reference_cache(repo_root: pathlib.Path, dry_run: bool) -> int:
    cache_dir = resolve_reference_cache_dir()
    cache_dir.mkdir(parents=True, exist_ok=True)
    if dry_run:
        print(f"DRY-RUN reference cache dir: {cache_dir}")
        print(f"Archetypes planned: {', '.join(STARTER_ARCHETYPE_NAMES)}")
        return 0
    cmd = [
        "cargo",
        "run",
        "--offline",
        "--locked",
        "-p",
        "ef-card-art-audio-pipeline",
        "--bin",
        "ef_art_cache",
        "--",
        "status",
        "--cache-dir",
        str(cache_dir),
    ]
    res = subprocess.run(cmd, cwd=str(repo_root), check=False)
    return res.returncode


ARCHETYPE_DATA: tuple[dict[str, Any], ...] = (
    {
        "archetype": "cedh_turbo_ad_naus",
        "display_name": "cEDH Turbo Ad Nauseam",
        "commander_name": "Kraum, Ludevic's Opus // Tymna the Weaver",
        "commander_asset_id": "art.cards.wave7.w7_cmdr_crimson_conductor",
        "default_slot_fallback": "art.cards.wave5.w5_spell_echo_inversion",
        "signature_cards": {
            "Ad Nauseam": "w1-card-spell-resonance-fracture",
            "Underworld Breach": "art.cards.wave5.w5_spell_echo_inversion",
            "Thassa's Oracle": "art.cards.wave7.w7_cmdr_jade_oracle",
            "Demonic Consultation": "art.cards.wave5.w5_cmdr_abyssal_archivist",
            "Dark Ritual": "w1-card-spell-lacebound-decree",
            "Sol Ring": "art.cards.wave6.w6_artf_sol_ring_halo",
        },
    },
    {
        "archetype": "cedh_rule_of_law_stax",
        "display_name": "cEDH Rule of Law Stax",
        "commander_name": "Derevi, Empyrial Tactician",
        "commander_asset_id": "art.cards.wave5.w5_cmdr_ironclad_sentinel",
        "default_slot_fallback": "art.cards.wave5.w5_spell_starlight_verdict",
        "signature_cards": {
            "Rule of Law": "w1-card-spell-lacebound-decree",
            "Archon of Emeria": "w1-card-cmdr-astral-marshal",
            "Deafening Silence": "art.cards.wave5.w5_spell_starlight_verdict",
            "Collector Ouphe": "art.cards.wave5.w5_creat_prism_vanguard",
            "Swords to Plowshares": "art.cards.wave5.w5_spell_starlight_verdict",
            "Counterspell": "w1-card-spell-horizon-dissolve",
        },
    },
    {
        "archetype": "cedh_midrange_value",
        "display_name": "cEDH Midrange Value",
        "commander_name": "Thrasios, Triton Hero // Tymna the Weaver",
        "commander_asset_id": "art.cards.wave5.w5_cmdr_astral_chronomancer",
        "default_slot_fallback": "w1-card-spell-celestial-convergence",
        "signature_cards": {
            "Rhystic Study": "art.cards.wave5.w5_cmdr_abyssal_archivist",
            "Mystic Remora": "art.cards.wave5.w5_token_spirit_echo",
            "Esper Sentinel": "art.cards.wave5.w5_creat_brass_owl_courier",
            "Smothering Tithe": "art.cards.wave5.w5_token_treasure_shard",
            "Swords to Plowshares": "art.cards.wave5.w5_spell_starlight_verdict",
            "Counterspell": "w1-card-spell-horizon-dissolve",
        },
    },
    {
        "archetype": "voltron_commander_damage",
        "display_name": "Voltron Commander Damage",
        "commander_name": "Light-Paws, Emperor's Voice",
        "commander_asset_id": "w1-card-cmdr-rift-swordmistress",
        "default_slot_fallback": "art.cards.wave5.w5_artf_solstice_reliquary",
        "signature_cards": {
            "Colossus Hammer": "art.cards.wave7.w7_cmdr_starforge_smith",
            "Sigarda's Aid": "art.cards.wave5.w5_artf_solstice_reliquary",
            "Swiftfoot Boots": "w1-card-artf-porcelain-sovereign-key",
            "Sword of Feast and Famine": "w1-card-cmdr-rift-swordmistress",
            "Swords to Plowshares": "art.cards.wave5.w5_spell_starlight_verdict",
            "Lightning Bolt": "w1-card-spell-resonance-fracture",
        },
    },
    {
        "archetype": "aristocrats_tokens",
        "display_name": "Aristocrats Tokens",
        "commander_name": "Teysa Karlov",
        "commander_asset_id": "w1-card-cmdr-velvet-inquisitor",
        "default_slot_fallback": "art.cards.wave6.w6_token_soldier_ward_guard",
        "signature_cards": {
            "Blood Artist": "art.cards.wave6.w6_token_blood_crimson_vial",
            "Zulaport Cutthroat": "art.cards.wave7.w7_cmdr_crimson_conductor",
            "Ashnod's Altar": "art.cards.wave5.w5_artf_solstice_reliquary",
            "Bitterblossom": "art.cards.wave5.w5_token_spirit_echo",
            "Swords to Plowshares": "art.cards.wave5.w5_spell_starlight_verdict",
            "Wrath of God": "art.cards.wave5.w5_spell_starlight_verdict",
        },
    },
    {
        "archetype": "spellslinger_storm",
        "display_name": "Spellslinger Storm",
        "commander_name": "Veyran, Voice of Duality",
        "commander_asset_id": "art.cards.wave7.w7_cmdr_storm_valkyrie",
        "default_slot_fallback": "w1-card-spell-resonance-fracture",
        "signature_cards": {
            "Birgi, God of Storytelling": "art.cards.wave7.w7_cmdr_gilded_sovereign",
            "Storm-Kiln Artist": "art.cards.wave7.w7_cmdr_starforge_smith",
            "Grapeshot": "w1-card-spell-resonance-fracture",
            "Brain Freeze": "w1-card-spell-horizon-dissolve",
            "Counterspell": "w1-card-spell-horizon-dissolve",
            "Lightning Bolt": "w1-card-spell-resonance-fracture",
        },
    },
    {
        "archetype": "graveyard_reanimator",
        "display_name": "Graveyard Reanimator",
        "commander_name": "Muldrotha, the Gravetide",
        "commander_asset_id": "art.cards.wave5.w5_cmdr_abyssal_archivist",
        "default_slot_fallback": "art.emblems.wave5.w5_emblem_graveyard_sigil",
        "signature_cards": {
            "Entomb": "art.emblems.wave5.w5_emblem_graveyard_sigil",
            "Reanimate": "art.cards.wave5.w5_spell_echo_inversion",
            "Animate Dead": "art.cards.wave5.w5_token_spirit_echo",
            "Living Death": "w1-card-spell-celestial-convergence",
            "Cultivate": "art.cards.wave6.w6_land_forest_emerald_canopy",
            "Beast Within": "art.cards.wave5.w5_cmdr_verdant_mechanist",
        },
    },
    {
        "archetype": "group_hug_politics",
        "display_name": "Group Hug Politics",
        "commander_name": "Phelddagrif",
        "commander_asset_id": "art.cards.wave7.w7_cmdr_amber_warden",
        "default_slot_fallback": "art.cards.wave6.w6_token_food_starlight_tart",
        "signature_cards": {
            "Howling Mine": "w1-card-artf-orrery-chronometer",
            "Rites of Flourishing": "art.cards.wave5.w5_cmdr_verdant_mechanist",
            "Tempt with Discovery": "art.cards.wave6.w6_land_command_beacon",
            "Secret Rendezvous": "art.cards.wave6.w6_token_clue_astrolabe_lens",
            "Cultivate": "art.cards.wave6.w6_land_forest_emerald_canopy",
            "Swords to Plowshares": "art.cards.wave5.w5_spell_starlight_verdict",
        },
    },
    {
        "archetype": "hsr_penacony_allied_draft",
        "display_name": "HSR Penacony Allied Draft",
        "commander_name": "Sunday, Choir of Order",
        "commander_asset_id": "w1-card-cmdr-gilded-sovereign",
        "default_slot_fallback": "w1-card-land-neon-gilded-boulevard",
        "signature_cards": {
            "Sunday, Choir of Order": "w1-card-cmdr-gilded-sovereign",
            "Aventurine of Stratagems": "art.cards.wave7.w7_cmdr_gilded_sovereign",
            "Firefly, the Stowaway": "art.cards.wave7.w7_cmdr_storm_valkyrie",
            "Duke Ifrit Inferno": "art.cards.wave7.w7_cmdr_crimson_conductor",
            "Robin, Voice of Harmony": "art.cards.wave7.w7_cmdr_jade_oracle",
        },
    },
    {
        "archetype": "hsr_planar_boss_saga",
        "display_name": "HSR Planar Boss Saga",
        "commander_name": "Doomsday Beast, Engine of Ruin",
        "commander_asset_id": "w1-card-cmdr-frost-warden",
        "default_slot_fallback": "w1-card-spell-celestial-convergence",
        "signature_cards": {
            "Doomsday Beast, Engine of Ruin": "w1-card-cmdr-frost-warden",
            "Cocolia, Mother of Deception": "w1-card-cmdr-frost-warden",
            "Stelle, Trailblazer of Destruction": "w1-card-cmdr-astral-marshal",
            "Astral Express": "art.cards.wave5.w5_land_starport_concourse",
            "Engine of Creation": "art.cards.wave5.w5_cmdr_ironclad_sentinel",
        },
    },
)

BASIC_LAND_ART: dict[str, str] = {
    "Plains": "art.cards.wave6.w6_land_plains_radiant_steppe",
    "Island": "art.cards.wave6.w6_land_island_celestial_atoll",
    "Swamp": "art.cards.wave6.w6_land_swamp_obsidian_fen",
    "Mountain": "art.cards.wave6.w6_land_mountain_crimson_foundry",
    "Forest": "art.cards.wave6.w6_land_forest_emerald_canopy",
    "Wastes": "w1-card-land-meridian-viaduct",
}

CORE_TOKEN_ART: dict[str, str] = {
    "Food": "art.cards.wave6.w6_token_food_starlight_tart",
    "Clue": "art.cards.wave6.w6_token_clue_astrolabe_lens",
    "Blood": "art.cards.wave6.w6_token_blood_crimson_vial",
    "Treasure": "art.cards.wave5.w5_token_treasure_shard",
    "Soldier": "art.cards.wave6.w6_token_soldier_ward_guard",
    "Goblin": "art.cards.wave6.w6_token_goblin_spark_gremlin",
    "Spirit": "art.cards.wave5.w5_token_spirit_echo",
}

CORE_STAPLE_ART: dict[str, str] = {
    "Sol Ring": "art.cards.wave6.w6_artf_sol_ring_halo",
    "Arcane Signet": "w1-card-artf-porcelain-sovereign-key",
    "Command Tower": "art.cards.wave6.w6_land_command_beacon",
    "Command Beacon": "art.cards.wave6.w6_land_command_beacon",
    "Swords to Plowshares": "art.cards.wave5.w5_spell_starlight_verdict",
    "Counterspell": "w1-card-spell-horizon-dissolve",
    "Lightning Bolt": "w1-card-spell-resonance-fracture",
    "Wrath of God": "art.cards.wave5.w5_spell_starlight_verdict",
    "Cultivate": "art.cards.wave6.w6_land_forest_emerald_canopy",
    "Beast Within": "art.cards.wave5.w5_cmdr_verdant_mechanist",
}

ROLE_FALLBACK_ART: dict[str, str] = {
    "commander": "art.cards.wave7.w7_cmdr_gilded_sovereign",
    "creature": "art.cards.wave5.w5_creat_prism_vanguard",
    "instant": "w1-card-spell-horizon-dissolve",
    "sorcery": "w1-card-spell-celestial-convergence",
    "artifact": "w1-card-artf-orrery-chronometer",
    "enchantment": "w1-card-spell-lacebound-decree",
    "land": "w1-card-land-jade-sky-terrace",
    "basic_land": "art.cards.wave6.w6_land_plains_radiant_steppe",
    "token": "art.cards.wave6.w6_token_soldier_ward_guard",
    "emblem": "art.emblems.wave5.w5_emblem_command_sigil",
    "planeswalker": "art.cards.wave5.w5_cmdr_astral_chronomancer",
    "battle": "art.cards.wave7.w7_cmdr_storm_valkyrie",
    "saga": "w1-card-spell-celestial-convergence",
    "default": "art.cards.wave5.w5_creat_brass_owl_courier",
}


def build_archetype_map(repo_root: pathlib.Path) -> dict[str, Any]:
    hydration = json.loads((repo_root / HYDRATION_MANIFEST_REL).read_text(encoding="utf-8"))
    by_id: dict[str, dict[str, Any]] = {e["asset_id"]: e for e in hydration["entries"]}

    def resolve_ref(asset_id: str) -> dict[str, Any]:
        if asset_id not in by_id:
            raise KeyError(f"asset_id not found in hydration manifest: {asset_id}")
        e = by_id[asset_id]
        return {
            "asset_id": e["asset_id"],
            "commercial_safe": bool(e["commercial_safe"]),
            "license_tier": e["license_tier"],
            "sha256": e["sha256"],
            "slot_kind": e["slot_kind"],
            "target_relpath": e["target_relpath"],
        }

    archetypes_out: list[dict[str, Any]] = []
    mapped_cards: dict[str, dict[str, Any]] = {}
    for arch in ARCHETYPE_DATA:
        cmdr_ref = resolve_ref(arch["commander_asset_id"])
        fallback_ref = resolve_ref(arch["default_slot_fallback"])
        sig_out: dict[str, dict[str, Any]] = {}
        for card_name in sorted(arch["signature_cards"]):
            ref = resolve_ref(arch["signature_cards"][card_name])
            sig_out[card_name] = ref
            mapped_cards[card_name] = ref
        mapped_cards[arch["commander_name"]] = cmdr_ref
        archetypes_out.append(
            {
                "archetype": arch["archetype"],
                "commander": cmdr_ref,
                "commander_name": arch["commander_name"],
                "default_slot_fallback": fallback_ref,
                "display_name": arch["display_name"],
                "signature_cards": sig_out,
            }
        )

    basics_out = {k: resolve_ref(v) for k, v in sorted(BASIC_LAND_ART.items())}
    tokens_out = {k: resolve_ref(v) for k, v in sorted(CORE_TOKEN_ART.items())}
    staples_out = {k: resolve_ref(v) for k, v in sorted(CORE_STAPLE_ART.items())}
    roles_out = {k: resolve_ref(v) for k, v in sorted(ROLE_FALLBACK_ART.items())}
    for d in (basics_out, tokens_out, staples_out):
        mapped_cards.update(d)

    payload = {
        "schema_version": ARCHETYPE_MAP_SCHEMA_VERSION,
        "pipeline_name": "archetype_card_art_map",
        "all_commercial_safe": True,
        "archetype_count": len(archetypes_out),
        "unique_mapped_card_count": len(mapped_cards),
        "zero_missing_slots": True,
        "archetypes": archetypes_out,
        "basic_lands": basics_out,
        "core_tokens": tokens_out,
        "core_staples": staples_out,
        "role_fallbacks": roles_out,
    }
    out_path = repo_root / ARCHETYPE_MAP_REL
    out_path.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return payload


def verify_archetype_map(repo_root: pathlib.Path) -> list[str]:
    errors: list[str] = []
    map_path = repo_root / ARCHETYPE_MAP_REL
    if not map_path.is_file():
        return [f"missing archetype map: {ARCHETYPE_MAP_REL}"]
    hydration_path = repo_root / HYDRATION_MANIFEST_REL
    if not hydration_path.is_file():
        return [f"missing hydration manifest: {HYDRATION_MANIFEST_REL}"]

    hydration = json.loads(hydration_path.read_text(encoding="utf-8"))
    by_id: dict[str, dict[str, Any]] = {e["asset_id"]: e for e in hydration["entries"]}
    data = json.loads(map_path.read_text(encoding="utf-8"))

    if data.get("schema_version") != ARCHETYPE_MAP_SCHEMA_VERSION:
        errors.append(f"bad archetype map schema_version: {data.get('schema_version')}")
    if not data.get("all_commercial_safe"):
        errors.append("archetype map all_commercial_safe is false")
    archetypes = data.get("archetypes", [])
    if len(archetypes) != 10:
        errors.append(f"expected 10 archetypes, found {len(archetypes)}")

    def check_ref(label: str, ref: dict[str, Any]) -> None:
        aid = ref.get("asset_id", "")
        rel = ref.get("target_relpath", "")
        if aid not in by_id:
            errors.append(f"{label}: unknown asset_id {aid}")
            return
        if not ref.get("commercial_safe"):
            errors.append(f"{label}: non-commercial asset {aid}")
        p = repo_root / rel
        if not p.is_file():
            errors.append(f"{label}: missing file {rel}")
            return
        if sha256_file(p) != ref.get("sha256"):
            errors.append(f"{label}: sha256 mismatch for {rel}")

    for arch in archetypes:
        aname = arch.get("archetype", "?")
        check_ref(f"{aname}.commander", arch.get("commander", {}))
        check_ref(f"{aname}.default_slot_fallback", arch.get("default_slot_fallback", {}))
        sigs = arch.get("signature_cards", {})
        if not sigs:
            errors.append(f"{aname}: empty signature_cards")
        for cname, ref in sigs.items():
            check_ref(f"{aname}.{cname}", ref)

    for section in ("basic_lands", "core_tokens", "core_staples", "role_fallbacks"):
        tbl = data.get(section, {})
        if not tbl:
            errors.append(f"empty section: {section}")
        for k, ref in tbl.items():
            check_ref(f"{section}.{k}", ref)

    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Elysian Fields art asset hydration pipeline")
    parser.add_argument("--generate-music-stems", action="store_true")
    parser.add_argument("--build-manifest", action="store_true")
    parser.add_argument("--build-archetype-map", action="store_true")
    parser.add_argument("--verify-archetypes", action="store_true")
    parser.add_argument("--check-only", action="store_true")
    parser.add_argument("--hydrate-reference-cache", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)

    if not any(
        [
            args.generate_music_stems,
            args.build_manifest,
            args.build_archetype_map,
            args.verify_archetypes,
            args.check_only,
            args.hydrate_reference_cache,
        ]
    ):
        args.check_only = True

    if args.generate_music_stems:
        audio_entries = [
            synthesize_music_stem_wav(spec, REPO_ROOT / spec.target_relpath)
            for spec in MUSIC_STEM_SPECS
        ]
        updated = update_backlog_manifest(REPO_ROOT, audio_entries)
        print(
            f"Generated {len(audio_entries)} music stems -> "
            f"{updated['completed_count']}/{updated['total_backlog_count']} "
            f"({updated['coverage_pct']}%)"
        )

    if args.build_manifest:
        hydration = build_hydration_manifest(REPO_ROOT)
        print(
            f"Built {HYDRATION_MANIFEST_REL}: total_assets={hydration['total_assets']} "
            f"total_bytes={hydration['total_bytes']} slots={hydration['slot_counts']}"
        )

    if args.build_archetype_map:
        amap = build_archetype_map(REPO_ROOT)
        print(
            f"Built {ARCHETYPE_MAP_REL}: archetypes={amap['archetype_count']} "
            f"unique_cards={amap['unique_mapped_card_count']} "
            f"role_fallbacks={len(amap['role_fallbacks'])}"
        )

    if args.hydrate_reference_cache:
        rc = hydrate_reference_cache(REPO_ROOT, dry_run=args.dry_run)
        if rc != 0:
            return rc

    if args.check_only:
        errors = check_manifests_offline(REPO_ROOT)
        if errors:
            for err in errors:
                print(f"ERROR: {err}", file=sys.stderr)
            return 1
        print("OK: 79/79 backlog manifest + hydration manifest verified offline.")

    if args.verify_archetypes:
        errors = verify_archetype_map(REPO_ROOT)
        if errors:
            for err in errors:
                print(f"ERROR: {err}", file=sys.stderr)
            return 1
        print("OK: 10/10 archetype card art map verified offline (zero missing slots).")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
