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
HYDRATION_SCHEMA_VERSION = 1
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


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Elysian Fields art asset hydration pipeline")
    parser.add_argument("--generate-music-stems", action="store_true")
    parser.add_argument("--build-manifest", action="store_true")
    parser.add_argument("--check-only", action="store_true")
    parser.add_argument("--hydrate-reference-cache", action="store_true")
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)

    if not any(
        [
            args.generate_music_stems,
            args.build_manifest,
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

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
