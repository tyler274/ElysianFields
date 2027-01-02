#!/usr/bin/env python3
"""Repeatable Gemini Nano Banana clean-room art backlog pipeline.

Provides deterministic offline planning, fail-closed execution gating, image
ingestion with magic-byte/dimension/SHA-256 verification, manifest export, and
ef_art_cache staging hydration for the clean-room visual backlog spanning:

- Wave-1 (pack_v1.rs): 14 CardArt2D, 10 CharacterModel3D,
  8 GarmentMaterialPreset, 6 EnvironmentArena3D (38 entries)
- Pack-V2 (pack_v2.rs): 12 IntaglioCrystalRelief, 9 KineticMenuUiPlate,
  8 AnyHairGroomAtlas (29 entries)
- Commercial replacement pack (commercial_replacement_pack.rs): 12 entries
  (9 visual briefs + 3 audio briefs flagged as non-image)
- Optional --hsr-regen-plan JSON emitted by ef-prompt-forge regen-hsr-prompts

Pure ASCII, stdlib-only Python 3.12, offline-by-default.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import unicodedata
from dataclasses import dataclass
from pathlib import Path
from typing import Any

SCHEMA_VERSION = 1
DEFAULT_MODEL = "gemini-nano-banana-3"
DEFAULT_MANIFEST_RELPATH = "assets/art/gemini_art_backlog_manifest.json"
DEFAULT_RATE_LIMIT_MS = 250
MIN_RATE_LIMIT_MS = 250
LICENSE_TIER_CLEAN_ROOM = "clean_room_original"
HSR_AI_ORIGIN_TAG = "hsr_ai_generated"

VALID_CATEGORIES: tuple[str, ...] = (
    "all",
    "cards",
    "characters",
    "garments",
    "environments",
    "intaglio",
    "ui_plates",
    "hair",
    "commercial",
)

ALLOWED_IMAGE_EXTENSIONS: frozenset[str] = frozenset({".png", ".jpg", ".jpeg", ".webp"})
EXT_TO_MIME: dict[str, str] = {
    ".png": "image/png",
    ".jpg": "image/jpeg",
    ".jpeg": "image/jpeg",
    ".webp": "image/webp",
}

DEFAULT_NEGATIVE_PROMPT = (
    "watermark, text overlay, signature, logo, trademarked silhouette, "
    "franchise emblem, low-resolution blur, extra limbs, cropped focal subject, "
    "muddy contrast, blown-out clipping highlights"
)

# Clean-room blocklists assembled dynamically for static-scan hygiene.
_BLOCKED_SINGLE_TERMS: tuple[str, ...] = (
    "honkai",
    "genshin",
    "zenless",
    "wuthering",
    "hoyoverse",
    "mihoyo",
    "cognosphere",
    "kafka",
    "firefly",
    "herta",
    "bronya",
    "skirk",
    "escoffier",
    "sandrone",
    "anastasya",
    "yixuan",
    "acheron",
    "phainon",
    "cyrene",
    "aglaea",
    "castorice",
    "seele",
    "jingliu",
    "aventurine",
    "boothill",
    "feixiao",
    "furina",
    "nahida",
    "zhongli",
    "arlecchino",
    "neuvillette",
    "miyabi",
    "yinlin",
    "changli",
    "camellya",
    "carlotta",
    "cantarella",
    "columbina",
    "shunguang",
    "stelle",
    "caelus",
    "atlus",
    "metaphor",
    "refantazio",
    "arknights",
    "endfield",
    "hypergryph",
    "sandfall",
    "kuro",
    "nihi" + "lux",
)

_BLOCKED_PHRASES: tuple[str, ...] = (
    "star rail",
    "genshin impact",
    "zenless zone zero",
    "wuthering waves",
    "silver palace",
    "kuro games",
    "dan heng",
    "march 7th",
    "silver wolf",
    "fu xuan",
    "ruan mei",
    "raiden shogun",
    "clair obscur",
    "expedition 33",
    "persona 5",
    "persona 4",
    "persona 3",
)

_ATTRIBUTION_PHRASES: tuple[str, ...] = (
    "co-authored" + "-by:",
    "generated " + "by",
    "signed-off-by: " + "claude",
    "signed-off-by: " + "gemini",
    "signed-off-by: " + "openai",
    "signed-off-by: " + "gpt",
)

_GATED_SPOILER_TOKEN = "ni" + "hilux"
_ISSUE_PREFIX_RE = re.compile(r"(?<![A-Za-z0-9])(?:P-)?DA" + r"B-\d+")
_HOME_PATH_NEEDLE = "/" + "home" + "/"

# Confusable folding table mirroring ef-core spoiler_norm.rs.
_CONFUSABLE_MAP: dict[int, str] = {
    # Cyrillic
    0x0430: "a", 0x0410: "a",
    0x0435: "e", 0x0415: "e",
    0x0456: "i", 0x0406: "i",
    0x043E: "o", 0x041E: "o",
    0x0440: "p", 0x0420: "p",
    0x0441: "c", 0x0421: "c",
    0x0443: "y", 0x0423: "y",
    0x0445: "x", 0x0425: "x",
    0x04BB: "h", 0x04BA: "h",
    0x04CF: "l", 0x04C0: "l",
    0x043F: "n", 0x041F: "n",
    0x0438: "u", 0x0418: "u",
    # Greek
    0x03B1: "a", 0x0391: "a",
    0x03B5: "e", 0x0395: "e",
    0x03B9: "i", 0x0399: "i",
    0x03BD: "n", 0x039D: "n",
    0x03BF: "o", 0x039F: "o",
    0x03C1: "p", 0x03A1: "p",
    0x03C5: "u", 0x03A5: "u",
    0x03C7: "x", 0x03A7: "x",
    0x03B7: "h", 0x0397: "h",
    0x03BA: "k", 0x039A: "k",
    0x03C4: "t", 0x03A4: "t",
    # Latin extended / small caps / Roman numerals
    0x0131: "i", 0x026A: "i", 0x2160: "i", 0x2170: "i",
    0x0144: "n", 0x0143: "n", 0x00F1: "n", 0x00D1: "n", 0x0274: "n",
    0x00ED: "i", 0x00EC: "i", 0x00EE: "i", 0x00EF: "i",
    0x00CD: "i", 0x00CC: "i", 0x00CE: "i", 0x00CF: "i",
    0x00FA: "u", 0x00F9: "u", 0x00FB: "u", 0x00FC: "u",
    0x00DA: "u", 0x00D9: "u", 0x00DB: "u", 0x00DC: "u", 0x1D1C: "u",
    0x013A: "l", 0x0139: "l", 0x0142: "l", 0x0141: "l", 0x029F: "l",
    0x216C: "l", 0x217C: "l",
    0x029C: "h", 0x210E: "h",
    0x028F: "y",
    0x2169: "x", 0x2179: "x",
}

_LEET_MAP: dict[str, str] = {
    "!": "i",
    "|": "i",
    "$": "s",
    "@": "a",
    "1": "i",
    "0": "o",
    "3": "e",
    "4": "a",
    "5": "s",
    "7": "t",
}

_BIDI_RTL_CONTROLS: frozenset[int] = frozenset({0x202B, 0x202E, 0x2067})


@dataclass(frozen=True)
class BacklogJob:
    asset_id: str
    title: str
    category: str
    source_pack: str
    slot_kind: str
    aspect_ratio: str
    resolution_px: tuple[int, int]
    target_relpath: str
    prompt: str
    negative_prompt: str
    modality: str = "image"
    license_tier: str = LICENSE_TIER_CLEAN_ROOM
    commercial_safe: bool = True
    hsr_cache_key: str | None = None
    hsr_output_cache_key: str | None = None
    reference_sha256: str | None = None
    recommended_seed: int | None = None
    composition_preservation_strength: float | None = None

    def is_image_job(self) -> bool:
        return self.modality == "image"


class PipelineError(Exception):
    """Fail-closed pipeline validation or execution error."""


def _is_invisible_format_char(ch: str) -> bool:
    cp = ord(ch)
    return (
        cp in (0x00AD, 0x061C, 0x180E, 0xFEFF)
        or (0x200B <= cp <= 0x200F)
        or (0x202A <= cp <= 0x202E)
        or (0x2060 <= cp <= 0x2069)
    )


def _fold_confusable_ascii(ch: str) -> str | None:
    cp = ord(ch)
    if _is_invisible_format_char(ch) or (0x0300 <= cp <= 0x036F):
        return None
    if 0xFF01 <= cp <= 0xFF5E:
        ch = chr(cp - 0xFEE0)
        cp = ord(ch)
    if cp < 128:
        low = ch.lower()
        if "a" <= low <= "z":
            return low
        if low in _LEET_MAP:
            return _LEET_MAP[low]
        if low in "2689":
            return low
        return None
    if 0x1D400 <= cp <= 0x1D6A3:
        return chr(ord("a") + ((cp - 0x1D400) % 26))
    if 0x1D7CE <= cp <= 0x1D7FF:
        digit = chr(ord("0") + ((cp - 0x1D7CE) % 10))
        return _LEET_MAP.get(digit, digit)
    if 0x24B6 <= cp <= 0x24CF:
        return chr(ord("a") + (cp - 0x24B6))
    if 0x24D0 <= cp <= 0x24E9:
        return chr(ord("a") + (cp - 0x24D0))
    return _CONFUSABLE_MAP.get(cp)


def _collapse_repeats(text: str) -> str:
    out: list[str] = []
    prev = ""
    for ch in text:
        if ch != prev:
            out.append(ch)
            prev = ch
    return "".join(out)


def contains_gated_spoiler(text: str) -> bool:
    """Detect obfuscated pre-Book-5A gated spoiler token."""
    decomposed = unicodedata.normalize("NFD", text)
    key = "".join(
        folded
        for ch in decomposed
        if (folded := _fold_confusable_ascii(ch)) is not None
    )
    if _GATED_SPOILER_TOKEN in key or _GATED_SPOILER_TOKEN in _collapse_repeats(key):
        return True
    if any(ord(ch) in _BIDI_RTL_CONTROLS for ch in text):
        rev_key = key[::-1]
        if _GATED_SPOILER_TOKEN in rev_key or _GATED_SPOILER_TOKEN in _collapse_repeats(rev_key):
            return True
    return False


def _has_word_boundary(haystack_lower: str, needle: str) -> bool:
    pattern = r"(?<![a-z0-9_])" + re.escape(needle) + r"(?![a-z0-9_])"
    return re.search(pattern, haystack_lower) is not None


def lint_text_clean_room(field: str, text: str) -> list[str]:
    """Return list of clean-room, spoiler, ASCII, or attribution violations."""
    violations: list[str] = []
    if not text.isascii():
        violations.append(f"{field}: contains non-ASCII characters")
    if contains_gated_spoiler(text):
        violations.append(f"{field}: triggered pre-Book-5A spoiler firewall")
    lower = text.lower()
    if _HOME_PATH_NEEDLE in lower:
        violations.append(f"{field}: contains absolute home directory path")
    if _ISSUE_PREFIX_RE.search(text):
        violations.append(f"{field}: contains forbidden issue tracker identifier")
    for phrase in _ATTRIBUTION_PHRASES:
        if phrase in lower:
            violations.append(f"{field}: contains forbidden attribution phrase '{phrase}'")
    for phrase in _BLOCKED_PHRASES:
        if phrase in lower:
            violations.append(f"{field}: contains blocked phrase '{phrase}'")
    for term in _BLOCKED_SINGLE_TERMS:
        if _has_word_boundary(lower, term):
            violations.append(f"{field}: contains blocked token '{term}'")
    return violations


def lint_job(job: BacklogJob) -> list[str]:
    """Validate all text fields of a BacklogJob against clean-room invariants."""
    violations: list[str] = []
    for field_name, value in (
        ("asset_id", job.asset_id),
        ("title", job.title),
        ("category", job.category),
        ("slot_kind", job.slot_kind),
        ("target_relpath", job.target_relpath),
        ("prompt", job.prompt),
        ("negative_prompt", job.negative_prompt),
    ):
        if not value.strip():
            violations.append(f"{field_name}: must not be empty")
            continue
        violations.extend(lint_text_clean_room(field_name, value))
    if not job.commercial_safe or job.license_tier != LICENSE_TIER_CLEAN_ROOM:
        violations.append("license_tier: job must be clean_room_original and commercial_safe")
    rel = Path(job.target_relpath)
    if rel.is_absolute() or ".." in rel.parts or "\\" in job.target_relpath:
        violations.append(f"target_relpath: unsafe path '{job.target_relpath}'")
    norm_rel = rel.as_posix()
    if norm_rel.startswith("assets/generated_cards/") or norm_rel.startswith("assets/cards/"):
        violations.append(f"target_relpath: forbidden directory '{norm_rel}'")
    return violations


def _sanitize_slug(raw: str) -> str:
    slug = re.sub(r"[^a-z0-9_-]+", "_", raw.lower()).strip("_")
    return slug or "asset"


def _make_card_job(
    asset_id: str,
    title: str,
    archetype: str,
    pose: str,
    props: str,
    background: str,
    aspect_ratio: str,
    resolution: tuple[int, int],
    composition: str,
    safe_zone: str,
    palette: str,
    note: str,
) -> BacklogJob:
    prompt = (
        f"Clean-room sci-fantasy digital card illustration '{title}' ({archetype}). "
        f"Pose/scene: {pose}. Focal props: {props}. Background: {background}. "
        f"Composition: {composition}. Typography safe zone: {safe_zone}. "
        f"Palette anchors: {palette}. {note}. Crisp tabletop readability, no frame or text."
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="cards",
        source_pack="wave-1-clean-room-v1",
        slot_kind="card_art_2d",
        aspect_ratio=aspect_ratio,
        resolution_px=resolution,
        target_relpath=f"assets/art/cards/wave1/{asset_id}.png",
        prompt=prompt,
        negative_prompt=DEFAULT_NEGATIVE_PROMPT,
    )


def _make_rig_job(
    asset_id: str,
    title: str,
    archetype: str,
    height_cm: int,
    lod0: int,
    lod1: int,
    material_notes: str,
    morph_notes: str,
) -> BacklogJob:
    prompt = (
        f"Clean-room 3D character orthographic turnaround sheet for '{title}' ({archetype}). "
        f"Front, side, back, and 3/4 neutral T-pose views on flat mid-gray studio backdrop, "
        f"symmetrical A/T joint alignment, height {height_cm} cm, target LOD0 {lod0} tris / "
        f"LOD1 {lod1} tris, 4096x4096 UV atlas. Materials: {material_notes}. "
        f"Expression sheet: {morph_notes}. Clean quad edge loops with secondary-motion chains."
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="characters",
        source_pack="wave-1-clean-room-v1",
        slot_kind="character_rig_3d",
        aspect_ratio="16:9",
        resolution_px=(2048, 1152),
        target_relpath=f"assets/models/turnarounds/wave1/{asset_id}.png",
        prompt=prompt,
        negative_prompt=DEFAULT_NEGATIVE_PROMPT,
    )


def _make_garment_job(
    asset_id: str,
    title: str,
    archetype: str,
    fabric: str,
    shader_notes: str,
    presentation: str,
) -> BacklogJob:
    prompt = (
        f"Clean-room physically based garment and textile material reference swatch for "
        f"'{title}' ({archetype}). Fabric class: {fabric}. Optical behavior: {shader_notes}. "
        f"Presentation: {presentation}. Neutral studio calibration lighting, crisp micro-normal detail."
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="garments",
        source_pack="wave-1-clean-room-v1",
        slot_kind="garment_material_preset",
        aspect_ratio="4:3",
        resolution_px=(1600, 1200),
        target_relpath=f"assets/art/garments/wave1/{asset_id}.png",
        prompt=prompt,
        negative_prompt=DEFAULT_NEGATIVE_PROMPT,
    )


def _make_arena_job(
    asset_id: str,
    title: str,
    archetype: str,
    vista: str,
    clearance: str,
    lighting: str,
    palette: str,
    note: str,
) -> BacklogJob:
    prompt = (
        f"Clean-room 3D tabletop duel arena concept vista '{title}' ({archetype}). "
        f"Environment: {vista}. Center playmat clearance: {clearance}. "
        f"Lighting rig: {lighting}. Palette anchors: {palette}. {note}."
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="environments",
        source_pack="wave-1-clean-room-v1",
        slot_kind="environment_arena_3d",
        aspect_ratio="16:9",
        resolution_px=(2560, 1440),
        target_relpath=f"assets/art/environments/wave1/{asset_id}.png",
        prompt=prompt,
        negative_prompt=DEFAULT_NEGATIVE_PROMPT,
    )


def _make_intaglio_job(
    asset_id: str,
    title: str,
    mode: str,
    mineral: str,
    cut: str,
    depth_mm: float,
    motif: str,
    strata: str,
    contrast: str,
    rim: str,
    backing: str,
) -> BacklogJob:
    prompt = (
        f"Clean-room museum macro product photograph of a {mode} gemstone carving titled "
        f"'{title}' ({mineral}, {cut}, depth {depth_mm:.1f} mm): {motif}. Depth strata: {strata}. "
        f"Finish contrast: {contrast}. Lighting: {rim}. Backing: {backing}."
    )
    neg = (
        "positive cameo protrusion, painted surface decal, plastic resin bubbles, "
        "modern logos, trademarked emblem, text watermark, blown-out glare hiding relief"
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="intaglio",
        source_pack="asset-prompt-pack-v2",
        slot_kind="gem_intaglio_relief",
        aspect_ratio="1:1",
        resolution_px=(1024, 1024),
        target_relpath=f"assets/gems/intaglio/{asset_id}.png",
        prompt=prompt,
        negative_prompt=neg,
    )


def _make_ui_plate_job(
    asset_id: str,
    title: str,
    theme: str,
    z_layer: int,
    role: str,
    resolution: tuple[int, int],
    alpha_cutout: bool,
    angle_deg: float,
    elements: str,
    palette: str,
    extra_pos: str,
    extra_neg: str,
) -> BacklogJob:
    aspect = "16:9" if resolution[0] == 1920 else "2:1"
    prompt = (
        f"Clean-room kinetic game menu UI plate '{title}' (theme: {theme}, Z-layer {z_layer}, "
        f"role: {role}). Angle {angle_deg:.1f} degrees, resolution {resolution[0]}x{resolution[1]} px, "
        f"alpha cutout={str(alpha_cutout).lower()}. Visual elements: {elements}. "
        f"Palette anchors: {palette}. {extra_pos}."
    )
    neg = (
        f"copyrighted characters, franchise logos, baked-in readable UI copy, "
        f"low-res jagged aliasing, {extra_neg}"
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="ui_plates",
        source_pack="asset-prompt-pack-v2",
        slot_kind="kinetic_ui_plate",
        aspect_ratio=aspect,
        resolution_px=resolution,
        target_relpath=f"assets/ui/plates/{asset_id}.png",
        prompt=prompt,
        negative_prompt=neg,
    )


def _make_hair_job(
    asset_id: str,
    title: str,
    silhouette: str,
    planes: int,
    guides: int,
    flow_map: str,
    clump_density: str,
    angel_ring: str,
    extra_pos: str,
    extra_neg: str,
) -> BacklogJob:
    prompt = (
        f"Clean-room multi-plane hair card and strand atlas for '{title}' "
        f"(silhouette: {silhouette}). Resolution 2048x2048 across {planes} UV columns "
        f"({guides} master guide density). Flow-map direction: {flow_map}. "
        f"Strand clump density: {clump_density}. Angel-ring specular breakup: {angel_ring}. "
        f"{extra_pos}."
    )
    neg = (
        f"low-resolution blurred strands, baked scene shadows, watermark, text labels, "
        f"trademarked silhouette copy, {extra_neg}"
    )
    return BacklogJob(
        asset_id=asset_id,
        title=title,
        category="hair",
        source_pack="asset-prompt-pack-v2",
        slot_kind="hair_groom_atlas",
        aspect_ratio="1:1",
        resolution_px=(2048, 2048),
        target_relpath=f"assets/hair/wave2/{asset_id}.png",
        prompt=prompt,
        negative_prompt=neg,
    )


def build_builtin_catalog() -> list[BacklogJob]:
    """Return the complete 79-entry clean-room backlog catalog sorted by asset_id."""
    jobs: list[BacklogJob] = [
        # --- Wave-1: 14 CardArt2D ---
        _make_card_job(
            "w1-card-cmdr-astral-marshal",
            "Orin Vesper",
            "commander celestial rail marshal",
            "poised three-quarter stride lifting a brass vernier baton across a windswept sky-rail prow",
            "brass vernier conductor baton, floating orbital sextant ring, tailored indigo coat with scalloped silver cuff lining",
            "elevated glass-and-brass viaduct curving through a soft cobalt nebula sea lit by lantern buoys",
            "5:7", (1500, 2100),
            "diagonal golden-spiral lead line rising from lower-left rail girder to upper-right baton glint",
            "lower 28% calm indigo mist apron with low micro-contrast for commander rules box",
            "cobalt midnight, champagne brass, porcelain ivory, cyan starlight",
            "clean cel-PBR silhouette clarity over atmospheric painterly cloud depth",
        ),
        _make_card_job(
            "w1-card-cmdr-frost-warden",
            "Helene Kaldor",
            "commander glacial citadel warden",
            "planted heroic guard resting a silver-inlaid halberd diagonally against a frozen parapet",
            "faceted ice-prism halberd, fur-rimmed baroque clasp mantle, braided frost-steel shoulder cord",
            "tiered white stone bastion lashed by pale aurora ribbons and crisp windblown snow crystals",
            "5:7", (1500, 2100),
            "centered triangular apex anchored on crown and shoulders with diagonal cloak counterweight",
            "lower 27% muted slate snowfall haze reserved for card rules text",
            "glacier silver, slate blue, frost ivory, aurora teal",
            "crisp cold rim light delineating silver filigree seams against swirling snow",
        ),
        _make_card_job(
            "w1-card-cmdr-velvet-inquisitor",
            "Clarisse Delacroix",
            "commander baroque velvet inquisitor",
            "composed side-turned stance adjusting a scalloped floral lace cuff while leveling a slender silver rapier",
            "filigree silver basket-hilt rapier, crimson wax-sealed ledger satchel, ornate pewter garter clasp peeking beneath split velvet coat",
            "moonlit vaulted cathedral colonnade framed by iron lancet arches and warm sconce reflections",
            "5:7", (1500, 2100),
            "dramatic chiaroscuro S-curve drawing attention from candlelit lace cuff to rapier tip",
            "lower 28% velvety charcoal floor shadow keeping rules typography crisp",
            "oxblood velvet, burnished silver, ivory lace, obsidian shadow",
            "razor-sharp chiaroscuro moonlight separation with restrained rose-gold hardware glints",
        ),
        _make_card_job(
            "w1-card-cmdr-rift-swordmistress",
            "Soraia Nightglass",
            "commander abyssal rift swordmistress",
            "dynamic mid-pivot lunge drawing a translucent prism blade trailing starry-void ribbon wakes",
            "refraction-edged crystal sabre, layered starry-void parallax cloak, matte obsidian strap harness",
            "shattered mirror causeway floating above an endless indigo-violet nebula horizon",
            "5:7", (1500, 2100),
            "sweeping curved slash arc framing the subject head inside clear negative sky space",
            "lower 28% calm deep-violet mist plane for rules box legibility",
            "abyssal indigo, neon cyan rift, pale alabaster, amethyst nebula",
            "interior starry-void parallax visible across cloak linings contrasted with razor crisp rim light",
        ),
        _make_card_job(
            "w1-card-cmdr-gilded-sovereign",
            "Valerius Solenne",
            "commander marble dawn sovereign",
            "ascending low-angle silhouette thrusting a winged bronze sundial standard toward breaking dawn",
            "winged bronze sundial banner, sculpted travertine pauldron plates, sun-bleached linen sash",
            "colossal white marble amphitheater overlooking sunlit amber valleys and pale cirrus clouds",
            "5:7", (1500, 2100),
            "low-horizon heroic vertical column with radiating golden cloud shafts",
            "lower 26% shaded warm travertine deck band with zero high-frequency detail",
            "warm travertine, burnished sun gold, dawn peach, cerulean zenith",
            "luminous dawn backlighting illuminating translucent gold banner edges",
        ),
        _make_card_job(
            "w1-card-spell-celestial-convergence",
            "Celestial Convergence",
            "sorcery astral alignment beam",
            "three concentric orbital brass rings locking into alignment above a converging column of cyan starlight",
            "engraved astrolabe rings, suspended star-glass prisms, drifting brass compass needles",
            "upper stratosphere dome where twin cosmic rail lines converge on a radiant focal horizon",
            "5:7", (1500, 2100),
            "radial symmetry funneling bright energy cleanly into the upper-center focal point",
            "lower 30% softened navy cloud deck for clean sorcery rules layout",
            "starlight cyan, antique brass, deep ultramarine, warm white core",
            "crisp geometric optical flares without blown-out clipping",
        ),
        _make_card_job(
            "w1-card-spell-resonance-fracture",
            "Resonance Fracture",
            "instant acoustic shockwave burst",
            "suspended burst of crisp harmonic frequency rings shattering suspended obsidian glass shards mid-air",
            "vibrating tuning monolith, faceted obsidian shard halo, taut metallic resonance cables",
            "industrial-elegance acoustic chamber lined with brass baffle louvers and slate arches",
            "5:7", (1500, 2100),
            "explosive foreshortened radial shatter balanced by quiet dark margins",
            "lower 28% smooth slate reverberation shadow for instant text legibility",
            "electric amber, gunmetal slate, obsidian glass, titanium silver",
            "crisp kinetic motion trails showing clean concentric wave interference",
        ),
        _make_card_job(
            "w1-card-spell-lacebound-decree",
            "Lacebound Decree",
            "enchantment baroque seal writ",
            "overhead macro tableau of an ivory vellum covenant pinned by a crimson wax crest and silver filigree scales",
            "crimson rose wax seal, scalloped floral lace handkerchief, balanced silver apothecary scales",
            "ebony writing desk bathed in slant window moonlight with subtle drifting candle smoke",
            "5:7", (1500, 2100),
            "classic Dutch still-life triangle anchored around glowing wax seal center",
            "lower 28% deep matte ebony wood grain quiet zone for enchantment text",
            "crimson lacquer, aged vellum, moonlight silver, matte ebony",
            "tactile thread-level lace cutout shadows cast cleanly across folded parchment",
        ),
        _make_card_job(
            "w1-card-spell-horizon-dissolve",
            "Horizon Dissolve",
            "instant abyssal rift tear",
            "vertical seam opening across a mirror-still twilight sea exposing layered starry-void nebula depth behind",
            "fractured horizon glass edge, neon cyan Fresnel seam, floating pale prism droplets",
            "calm dusk ocean mirror reflecting fractured violet clouds and distant solitary lighthouse beacon",
            "5:7", (1500, 2100),
            "rule-of-thirds vertical rift tearing open dead-center calm reflection",
            "lower 26% undisturbed mirror indigo tide plane for card text box",
            "rift violet, neon cyan, mirror indigo, silver mist",
            "clean multi-layer parallax depth read inside the torn void opening",
        ),
        _make_card_job(
            "w1-card-artf-orrery-chronometer",
            "Orrery Chronometer",
            "artifact astronomical pocket watch",
            "floating hero object study of a hinged brass astrolabe chronometer radiating faint harmonic rings",
            "openwork rose-gold escapement gears, miniature sapphire planetary beads, velvet braided fob chain",
            "softly blurred observatory chart table lined with crisp ink star trajectories",
            "5:7", (1500, 2100),
            "tight centered three-quarter product macro with generous atmospheric rim glow",
            "lower 28% shaded midnight baize cloth surface for artifact rules text",
            "rose gold, satin brass, sapphire glass, midnight baize",
            "delicate brushed anisotropic metal highlights across bevels and watch crystal",
        ),
        _make_card_job(
            "w1-card-artf-porcelain-sovereign-key",
            "Porcelain Sovereign Key",
            "artifact clockwork windup relic",
            "suspended ornate glazed ivory porcelain wind-up key encircled by scalloped black lace ribbons and silver gears",
            "glazed ivory bow shaft, scalloped floral lace streamer, exposed clockwork pinions",
            "quiet moonlit velvet alcove dusted with subtle silver motes and hairline shadow filigree",
            "5:7", (1500, 2100),
            "strong vertical emblem symmetry framed by sweeping lace ribbon figure-eight",
            "lower 28% smooth obsidian velvet drape with zero visual noise",
            "glazed porcelain, plum obsidian, pewter silver, muted blush",
            "clearcoat ceramic specular sharpness contrasted against matte velvet drape",
        ),
        _make_card_job(
            "w1-card-land-meridian-viaduct",
            "Meridian Glass Viaduct",
            "land brass cosmic rail bridge",
            "sweeping wide panoramic vista of twin brass rail tracks crossing a vaulted crystal viaduct suspended in space",
            "riveted champagne-brass arches, translucent cyan guide lamps, distant sleek passenger carriage",
            "luminous indigo nebula basin fading into serene dawn starlight across the horizon",
            "16:9", (2560, 1440),
            "wide leading-line perspective guiding viewer eye from lower-left platform to distant vanishing point",
            "bottom 22% dark tranquil cloud trough and upper-left 18% quiet sky margin",
            "champagne brass, indigo nebula, glass cyan, warm lantern amber",
            "grand architectural scale readable cleanly even at thumbnail card dimensions",
        ),
        _make_card_job(
            "w1-card-land-jade-sky-terrace",
            "Jade Sky Terrace",
            "land floating cloud ark garden",
            "expansive aerial panorama of terraced celadon pavilions anchored on buoyant white cloudstone cliffs",
            "curved celadon roof ridges, suspended paper sky-lantern strings, cascading cloud-waterfalls",
            "layered sea of warm sunlit cumulus clouds threaded by pale jade aerial dock rings",
            "16:9", (2560, 1440),
            "layered atmospheric depth planes stepping from foreground stone bridge to distant ark spires",
            "bottom 22% soft sunlit mist bank reserved for land overlay typography",
            "deep jade, cloudstone ivory, lantern vermilion, sky celadon",
            "balanced serene horizon luminescence separating architectural silhouettes cleanly",
        ),
        _make_card_job(
            "w1-card-land-neon-gilded-boulevard",
            "Gilded Neon Boulevard",
            "land art-deco dreamscape street",
            "wide rain-slick night boulevard lined with art-deco brass marquee arches and subtle glowing cyan glass signage",
            "scalloped gold theater marquees, wet checkered marble promenade, sleek retro-futuristic streetlamps",
            "violet twilight city canyon crowned by hovering brass airship silhouettes and soft mist halos",
            "16:9", (2560, 1440),
            "deep symmetrical one-point boulevard perspective anchored by bright central atrium arch",
            "bottom 22% calm dark rain-reflection band keeping overlay text legible",
            "gilded brass, twilight violet, mint neon, slick charcoal marble",
            "deliberate roughness contrast between mirror-wet puddles and matte travertine piers",
        ),
        # --- Wave-1: 10 CharacterModel3D ---
        _make_rig_job(
            "w1-rig-baroque-duelist", "Isolde Verneuil", "baroque velvet duelist", 170, 58000, 24000,
            "15D dark sheer nylon with scalloped floral lace cuff, anisotropic legwear sheen, inner-knee bunching mask, silver garter buckle highlight",
            "composed aristocratic rest face with blink, narrowed gaze, subtle smirk, and clean visemes",
        ),
        _make_rig_job(
            "w1-rig-celestial-archivist", "Theron Halcyon", "celestial express archivist", 181, 56000, 23000,
            "matte navy twill with brushed champagne-brass piping and subtle weave micro-normal",
            "calm scholarly expression set with crisp brow raise, thoughtful focus, and speech visemes",
        ),
        _make_rig_job(
            "w1-rig-crimson-vinyl-courier", "Roxy Halide", "urban crimson vinyl courier", 167, 60000, 25000,
            "glossy crimson patent vinyl over matte slate ripstop, rose-gold studs, 50D high-compression cuff",
            "alert witty grin morphs, raised eyebrow, blink, and snappy tactical callout visemes",
        ),
        _make_rig_job(
            "w1-rig-glacial-valkyrie", "Freya Lindholm", "glacial citadel lancer", 174, 62000, 26000,
            "45D chalk-ivory knit under brushed glacier-steel plates with subtle frost specular rim",
            "determined noble neutrality with stern brow knit, battle shout, and crisp visemes",
        ),
        _make_rig_job(
            "w1-rig-abyssal-cantor", "Lyra Umbra", "abyssal rift cantor", 168, 61000, 25000,
            "translucent starry-void parallax membrane with sheer tulle edge and 6-shell nebula parallax",
            "serene distant gaze with iris parallax catchlights, soft sigh, and legato singing visemes",
        ),
        _make_rig_job(
            "w1-rig-porcelain-horologist", "Noemi Bellcourt", "porcelain clockwork horologist", 159, 55000, 22000,
            "25D colored sheer knit with ivory scalloped lace cuff, clearcoat porcelain ball-joints, satin ribbon bow",
            "delicate inquisitive blink, subtle mechanical aperture pupil dial, and crisp smile visemes",
        ),
        _make_rig_job(
            "w1-rig-jade-cloud-diplomat", "Mei-Ling Qiao", "jade cloud ark diplomat", 172, 57000, 24000,
            "18D sheer celadon tulle sleeve over matte silk brocade with embroidered cloud motif",
            "graceful calm demeanor with gentle eye crinkle, poised bow neutral, and soft visemes",
        ),
        _make_rig_job(
            "w1-rig-neon-jazz-vocalist", "Margo Vespera", "gilded neon dreamscape vocalist", 171, 59000, 24000,
            "25D plum sheer hosiery with brushed-gold satin trim and glittering gold piping",
            "expressive stage charisma with wink, open vowel singing shapes, and relaxed smirk",
        ),
        _make_rig_job(
            "w1-rig-dawn-standard-bearer", "Cassian Aethel", "marble dawn sanctuary champion", 184, 63000, 26000,
            "glazed cream ceramic plate over pleated linen surcoat with antique bronze bevels",
            "steadfast resolute gaze with firm jaw line, rallying shout, and crisp dialogue visemes",
        ),
        _make_rig_job(
            "w1-rig-tactical-signal-hacker", "Juno Kestrel", "urban signal tactician", 164, 56000, 23000,
            "50D high-compression dark cuff hosiery with matte cordura and anodized magnetic thigh strap",
            "quick mischievous focus with half-smile, narrowed analytical brow, and rapid visemes",
        ),
        # --- Wave-1: 8 GarmentMaterialPreset ---
        _make_garment_job(
            "w1-mat-15d-dark-sheer-bunching",
            "15D Obsidian Sheer & Inner-Knee Bunching",
            "15D dark sheer hosiery optical regime",
            "15D micro-filament dark sheer nylon hosiery",
            "Beer-Lambert 15D optical path with cool-silver lengthwise sheen, steep rim darkening at grazing angles, and inner-knee compression bunching micro-wrinkles",
            "straight standing cylinder and 90-degree bent knee test rig confirming bunching response",
        ),
        _make_garment_job(
            "w1-mat-45d-white-inverse-contrast",
            "45D Chalk-Ivory Inverse Contrast Knit",
            "45D white inverse-contrast optical regime",
            "45D semi-opaque white combed microfiber knit",
            "white inverse-contrast Beer-Lambert attenuation where warm skin undertone peaks through stretched calf centers while ankle folds read cool chalk-ivory",
            "neutral studio grey backdrop plus side-lit cylinder proving inverse brightness falloff",
        ),
        _make_garment_job(
            "w1-mat-50d-high-compression-cuff",
            "50D High-Compression Charcoal Cuff",
            "50D high-compression dark cuff optical regime",
            "50D dense elastane-nylon knit with ribbed compression top band",
            "double-thickness opaque top band with volume-preserving SDF skindentation trough, adjacent outward bulge, and contact AO ring",
            "macro cuff cross-section callout confirming balanced compression trough and bulge",
        ),
        _make_garment_job(
            "w1-mat-25d-colored-sheer-satin-bow",
            "25D Plum-Wine Sheer & Satin Bow",
            "25D colored sheer and satin bow optical regime",
            "25D dyed plum-wine sheer nylon paired with duchesse satin ribbon bow",
            "colored Beer-Lambert pigment shift enriching plum chroma at grazing thickness while satin bow catches warm champagne specular bands",
            "turntable swatch sheet juxtaposing matte knit sheen against satin bow specular lobe",
        ),
        _make_garment_job(
            "w1-mat-sheer-tulle-sleeves",
            "18D Translucent Tulle Arm Sleeves",
            "sheer tulle sleeve optical preset",
            "18D hexagonal mesh sheer tulle with picot-stitched cuff",
            "steep Fresnel sheer-sleeve falloff showing clear forearm skin straight-on while accumulating cool mist opacity along silhouette rims",
            "forearm sleeve cylinder over skin calibration swatch with zero moire aliasing",
        ),
        _make_garment_job(
            "w1-mat-glossy-crimson-vinyl-studs",
            "Glossy Crimson Vinyl & Rose-Gold Studs",
            "glossy vinyl and rose-gold hardware preset",
            "clearcoated oxblood-crimson patent vinyl with brushed rose-gold pyramid studs",
            "crisp dual-lobe patent clearcoat specular reflections contrasted with matte black top-stitching and high-metalness rose-gold studs",
            "three-point studio lighting bar test showing crisp unbroken clearcoat stripe",
        ),
        _make_garment_job(
            "w1-mat-scalloped-lace-cuff-skindentation",
            "Scalloped Floral Lace Cuff & Skindentation",
            "two-zone scalloped floral lace cuff preset",
            "two-zone scalloped floral lace band joined to 20D sheer knit legwear",
            "anti-moire scalloped floral alpha-cutout cuff over SDF elastic skindentation trough with subtle capillary warmth at bulge crests",
            "dual macro zoom inset showing lace cutout crispness at hero and tabletop distances",
        ),
        _make_garment_job(
            "w1-mat-abyssal-parallax-limbs",
            "Multi-Layer Abyssal Starry-Void Parallax Limbs",
            "multi-layer starry-void parallax shader preset",
            "translucent cosmic-rift sleeve and legwear membrane over unlit HDR void",
            "six tangent-space interior shells combining Voronoi twinkle starfields and indigo-violet nebula drift with cyan Fresnel rift rim",
            "three-angle turntable swatch confirming stable parallax across front and grazing views",
        ),
        # --- Wave-1: 6 EnvironmentArena3D ---
        _make_arena_job(
            "w1-arena-orbital-observatory",
            "Celestial Ring Observatory",
            "orbital observatory duel arena",
            "rotunda glass observatory suspended inside concentric brass armillary rings orbiting a sunlit blue-white gas giant",
            "unobstructed 18m x 12m smoked-slate star-chart floor with hairline brass grid borders",
            "cool crisp planetary bounce fill, warm brass instrument key sconces, soft zenith starfield dome",
            "smoked slate, champagne brass, orbital cyan, deep void indigo",
            "42-degree elevated tabletop camera reveals ring horizon without obstructing cards",
        ),
        _make_arena_job(
            "w1-arena-glacial-citadel",
            "Borealis Bastion Courtyard",
            "glacial citadel duel arena",
            "octagonal snow-dusted granite fortress courtyard framed by towering carved ice buttresses and glowing braziers",
            "swept wind-cleared dark basalt duel slab centered inside frost-rimmed inlaid compass markers",
            "cold aurora teal overhead fill countered by amber iron brazier key pools and drifting ice haze",
            "dark basalt, glacier ivory, aurora teal, brazier amber",
            "clear high-contrast warm-versus-cool perimeter framing keeps dark tokens readable",
        ),
        _make_arena_job(
            "w1-arena-jade-cloud-ark",
            "Verdant Cloud-Strider Dock",
            "jade cloud ark duel arena",
            "curved carved-jade ceremonial dock hovering atop sunlit cumulus oceans linked by distant arched stone bridges",
            "quiet honed celadon stone platform marked with delicate low-contrast bronze corner brackets",
            "luminous high-afternoon cloud bounce, warm vermilion lantern accents, airy cerulean zenith",
            "honed celadon, cloud ivory, aged bronze, lantern vermilion",
            "gentle wind-swaying lantern strings stay strictly outside the 18m x 12m play grid",
        ),
        _make_arena_job(
            "w1-arena-gilded-neon-dreamscape",
            "Mirage Marquee Atrium",
            "gilded neon dreamscape duel arena",
            "opulent art-deco glass atrium ringed by tiered velvet balconies, brass chandelier arcs, and mint-violet neon trim",
            "matte charcoal velvet-inlaid marble concourse suppressing floor reflections beneath active card frames",
            "dramatic twilight violet skylight balanced by warm marquee gold edge strips and mint neon accents",
            "charcoal marble, gilded marquee gold, mint neon, velvet plum",
            "clamped floor gloss keeps tabletop cards crisp while balcony silhouettes sparkle",
        ),
        _make_arena_job(
            "w1-arena-marble-dawn-sanctuary",
            "Helion Marble Sanctuary",
            "marble dawn sanctuary duel arena",
            "sun-drenched circular white marble sanctuary surrounded by soaring fluted columns and colossal bronze sundial arches",
            "level warm travertine duel circle with crisp inlaid geometric zones at understated contrast",
            "low-angle golden dawn key beam casting long soft column shadows balanced by cool cerulean sky fill",
            "warm travertine, burnished bronze, dawn peach, cerulean sky",
            "architectural sightline opens toward distant valley mist giving heroic tabletop scale",
        ),
        _make_arena_job(
            "w1-arena-brass-cosmic-express",
            "Astral Brass Railcar Deck",
            "brass cosmic express duel arena",
            "open-roof luxury observation railcar gliding across luminous dual tracks suspended inside a starry twilight canyon",
            "polished dark walnut and brushed-brass recessed game table deck spanning center car floor",
            "warm Art-Nouveau cabin wall sconces contrasted against passing cool cyan nebula track glow",
            "dark walnut, brushed brass, cyan track glow, twilight violet",
            "subtle parallax star-streaks along perimeter railings convey smooth forward motion",
        ),
        # --- Pack-V2: 8 AnyHairGroomAtlas ---
        _make_hair_job(
            "v2-hair-layered-hime", "Layered Hime Straight Cut", "layered_hime", 6, 592,
            "strict downward -V root-to-tip tangent flow across cheek-stepped side locks and blunt eyebrow bangs",
            "broad silk sheet clumps (18-24 strands per ribbon) splitting cleanly at cheek shelf and mid-back hem",
            "clean horizontal satin angel-ring band broken into staggered dual-offset arcs along layered shelf edges",
            "2D multi-plane hair card atlas texture sheet, crisp root-to-tip AO gradient, tangent-space flow map, paired alpha mask",
            "frizzy tangled ends, corkscrew curls, uneven noisy transparency, fused scalp seams",
        ),
        _make_hair_job(
            "v2-hair-twin-drill", "Spiral Twin-Drill Tail Set", "twin_drill", 8, 604,
            "radial parting outward to twin collar gather ties at temple height, helical corkscrew tangent rotation 3.5 turns",
            "tight cylindrical helix ribbons (12-16 dense core strands) with subtle tapering wispy edge strands",
            "stepped diagonal specular notches wrapping along each helical ridge with crisp secondary glint",
            "paired albedo/alpha, tangent normal/flow, and strand depth/ID planes across 8 clean UV columns",
            "flattened straight ribbons, erratic broken curl flow, muddy smeared highlights, clipped coil bottoms",
        ),
        _make_hair_job(
            "v2-hair-asymmetric-bob", "Asymmetric Sharp Bob", "asymmetric_bob", 4, 584,
            "diagonal crown sweep pushing left fringe 25 degrees across brow while right temple tucks behind ear",
            "crisp razor-cut wedge clumps (14-20 parallel strands) with narrow tapered V-tips and minimal flyaways",
            "offset diagonal specular ribbon higher on the longer swept side with subtle micro-strand grooves",
            "production-ready 2D hair card atlas with crisp silhouette alpha cutouts and clean vertical gutter spacing",
            "symmetric helmet silhouette, blocky flat alpha cards, heavy frizz halo, melted ear tuck",
        ),
        _make_hair_job(
            "v2-hair-astral-cascade", "Flowing Astral Cascade", "flowing_astral_cascade", 8, 600,
            "gentle S-curve wave tangent field descending from off-center crown whorl into low-gravity drifting tips",
            "tiered wide outer veil clumps layered over finer translucent inner wisps graded by depth plane",
            "softly undulating double-band angel-ring sheen shifting phase across adjacent depth planes",
            "hair card atlas baked with root-to-tip ramp, per-strand random ID channel, and plane depth channel",
            "rigid straight broom bristles, uniform plastic sheen band, clipped bottom margin, murky strand gaps",
        ),
        _make_hair_job(
            "v2-hair-braided-updo", "Sculpted Braided Updo", "braided_updo", 6, 588,
            "upward converging parietal flow feeding alternating +/-42 degree diagonal plait weave seams into rear knot",
            "compressed interwoven plait bundles (16-22 packed strands) paired with sparse temple framing locks",
            "segmented chevron specular pulses aligning with each braid crossover fold dimmed inside weave valleys",
            "clean orthogonal hair card atlas dedicating columns to plait segments, scalp sweeps, and curl tendrils",
            "flat painted rope texture, frayed chaotic halo, reversed normal flow across weave seams",
        ),
        _make_hair_job(
            "v2-hair-spiky-battle-crop", "Spiky Battle Crop", "spiky_battle_crop", 5, 580,
            "starburst radial crown whorl pushing sharp forward brow spikes and swept rear occipital fins",
            "high-contrast sculptural spike wedges (12-18 tapered strands) separating into triangular alpha points",
            "crisp zig-zag broken specular ticks hugging peak convex ridges with sharp matte crevices",
            "stylized cel-PBR hair card atlas with bold tapered alpha points and flow vectors converging to apex",
            "limp drooping strands, blunt square card ends, washed-out soft focus, tangled knots",
        ),
        _make_hair_job(
            "v2-hair-swept-wolf-cut", "Swept Layered Wolf-Cut", "swept_wolf_cut", 6, 596,
            "shaggy crown kick-out fanning backward from parted curtain bangs with outward lower neck flicks",
            "irregular feathered mid-width clumps (8-16 varied strands) blending dense inner root and airy ends",
            "staggered broken specular dashes distributed across uneven layer heights",
            "clean multi-plane strand atlas balancing dense under-layers and feathered flip cards",
            "uniform bowl-cut hem, overly glossy wet look, noisy alpha speckles, smeared normals",
        ),
        _make_hair_job(
            "v2-hair-ribboned-ponytail", "High Ribboned Ponytail", "ribboned_ponytail", 6, 594,
            "strong upward radial pull converging into high occipital collar tie arcing cleanly outward",
            "taut parallel crown pull-back clumps expanding into airy split tail plumes with trailing wisps",
            "dual angel-ring specular arcs across crown ring and cascading tail crest",
            "modular 2D hair card atlas separating scalp sweeps, collar wrap strands, and tail plumes",
            "sagging loose collar seam, fused cloth ribbon pixels inside hair alpha, clipped tail tips",
        ),
        # --- Pack-V2: 12 IntaglioCrystalRelief (6 busts + 6 crests) ---
        _make_intaglio_job(
            "v2-intaglio-bust-astrolabe-sage", "Astrolabe Sage Bust Intaglio",
            "essex_dome_reverse_intaglio", "Sapphire", "OvalBrilliant", 3.4,
            "original hooded astronomer bust in three-quarter profile holding a miniature armillary ring beneath a magnifying crystal cabochon",
            "5-strata depth stack from outer armillary bezel to hood recess",
            "micro-abraded frosted matte engraving contrasted against mirror-polished flat crystal table",
            "spectral royal-blue and ice-cyan refractive dispersion rim halo",
            "deep obsidian-indigo velvet backing maximizing luminous ghosted relief",
        ),
        _make_intaglio_job(
            "v2-intaglio-bust-clockwork-warden", "Clockwork Warden Bust Intaglio",
            "reverse_pavilion_intaglio", "Topaz", "EmeraldStep", 3.0,
            "original armored sentinel bust with high filigree gorget collar, twin escapement gear epaulets, and poised visor crest",
            "4-strata depth stack from step-cut border to crest crown apex",
            "frosted satin matte engraving with crisp polished specular step facets",
            "warm amber-gold and honey-champagne refractive dispersion fire",
            "rich espresso-charcoal velvet backing giving warm sculptural depth",
        ),
        _make_intaglio_job(
            "v2-intaglio-bust-sylvan-cantor", "Sylvan Cantor Bust Intaglio",
            "essex_dome_reverse_intaglio", "Emerald", "CushionAntique", 3.2,
            "original botanical singer bust crowned with interwoven fern fronds and tiny bell blossoms in calm side profile",
            "5-strata depth stack from outer fern tips to crown wreath and ear curl",
            "velvety frosted matte petal and face relief against glassy polished emerald crown table",
            "vivid viridian-to-chartreuse chromatic dispersion rim tracing convex dome edge",
            "deep forest-black velvet backing isolating delicate botanical stems",
        ),
        _make_intaglio_job(
            "v2-intaglio-bust-crimson-duelist", "Crimson Duelist Bust Intaglio",
            "reverse_pavilion_intaglio", "Ruby", "PearTeardrop", 3.1,
            "original fencer bust with swept collared cloak, pinned rose-cut brooch, and tilted tricorn brim incised inside teardrop pavilion",
            "4-strata depth stack from cloak hem swirl to brim ridge",
            "frosted matte carved crimson planes beneath a wet mirror-polished bezel table",
            "intense scarlet-magenta and amber internal reflection rim",
            "dark oxblood-black velvet backing amplifying bright red internal fire",
        ),
        _make_intaglio_job(
            "v2-intaglio-bust-void-cartographer", "Void Cartographer Bust Intaglio",
            "essex_dome_reverse_intaglio", "Amethyst", "MarquiseNavette", 3.6,
            "original navigator bust framed by sweeping comet arcs, brass compass calipers, and drifting mantle beneath an Essex crystal dome",
            "5-strata depth stack from outer star tracks to caliper hinge and comet core",
            "chalky frosted matte constellation lines against crystal-clear navette crown glass",
            "violet-to-cyan pleochroic refractive dispersion rim flaring along marquise tips",
            "midnight plum-black velvet backing producing deep floating parallax tilt illusion",
        ),
        _make_intaglio_job(
            "v2-intaglio-bust-quartz-alchemist", "Quartz Alchemist Bust Intaglio",
            "essex_dome_reverse_intaglio", "Diamond", "RoundBrilliant", 3.5,
            "original scholar bust with perched round spectacles, braided scarf clasp, and hovering faceted alembic vessel",
            "5-strata depth stack from alembic wisps to nose bridge and brow",
            "crisp frosted matte porcelain-white intaglio relief inside water-clear pavilion table",
            "rainbow prismatic dispersion sparks around circular crown bezel facets",
            "jet-black matte velvet backing creating high-contrast silver-white cameo depth",
        ),
        _make_intaglio_job(
            "v2-intaglio-crest-solar-scales", "Solar Scales Signet Crest",
            "reverse_pavilion_intaglio", "Citrine", "OctagonStep", 2.2,
            "heraldic wax-seal signet crest featuring balanced twin apothecary scales below a twelve-ray geometric sun disk",
            "3-strata depth stack from outer fillet ring to scale pans and fulcrum boss",
            "uniform frosted matte incised heraldry sharply separated from mirror-polished citrine face",
            "warm golden-yellow refractive edge glow reflecting across step-cut shoulders",
            "charcoal-slate velvet backing grounding the heraldic balance emblem",
        ),
        _make_intaglio_job(
            "v2-intaglio-crest-eclipse-key", "Eclipse Key Signet Crest",
            "reverse_pavilion_intaglio", "Aquamarine", "ShieldKite", 2.4,
            "clean-room guild signet featuring an ornate vertical vault key enclosing a crescent-and-dot eclipse motif",
            "3-strata depth stack from laurel sprigs to crescent bow cavity",
            "frosted seafoam matte engraving emerging cleanly through polished icy-clear shield table",
            "crisp glacial-cyan and silver refractive dispersion rim",
            "abyssal navy velvet backing highlighting negative-space crescent silhouette",
        ),
        _make_intaglio_job(
            "v2-intaglio-crest-thorned-compass", "Thorned Compass Signet Crest",
            "essex_dome_reverse_intaglio", "Garnet", "OvalCabochon", 2.5,
            "eight-point mariner compass rose encircled by stylized interlocking thorny briar loops inside oval cabochon seal",
            "4-strata depth stack from outer briar loop to central pin boss",
            "frosted matte incised needles contrasted with glossy deep wine-red cabochon dome",
            "ember-garnet internal reflection rim curling around thick oval bezel skirt",
            "deep soot-black velvet backing giving heirloom ring presentation",
        ),
        _make_intaglio_job(
            "v2-intaglio-crest-quill-anvil", "Quill and Anvil Signet Crest",
            "reverse_pavilion_intaglio", "SmokyQuartz", "CushionStep", 2.3,
            "crossed artisan feather quill over a compact geometric jeweler anvil encircled by bead-and-dash border milling",
            "3-strata depth stack from beaded rim border to anvil horn and face",
            "frosted pale-grey engraved strokes behind mirror-polished bronze-smoke quartz",
            "subtle warm tungsten and pale straw refractive rim along cushion corners",
            "matte obsidian velvet backing for crisp artisan-guild contrast",
        ),
        _make_intaglio_job(
            "v2-intaglio-crest-twin-lanterns", "Twin Lanterns Signet Crest",
            "essex_dome_reverse_intaglio", "Peridot", "HexagonBrilliant", 2.4,
            "symmetrical heraldic emblem pairing twin hanging faceted ship lanterns bridged by a braided arch and beacon star",
            "4-strata depth stack from braided arch to beacon star recess",
            "frosted olive-ivory matte carved flames under high-polish chartreuse crystal table",
            "luminous lime-gold spectral rim bouncing around six hexagonal bevel walls",
            "dark charcoal-olive velvet backing anchoring warm central flame recesses",
        ),
        _make_intaglio_job(
            "v2-intaglio-crest-starwheel-crown", "Starwheel Crown Signet Crest",
            "essex_dome_reverse_intaglio", "Spinel", "RadiantCut", 2.6,
            "sovereign geometric crown formed from five graduated diamond spires orbiting an engraved six-spoke celestial wheel",
            "4-strata depth stack from outer bezel arc to spire tips",
            "matte satin frosted silver-tone engraving against clear-blue spinel viewing window",
            "crisp sapphire-violet and icy white dispersion glint across radiant corners",
            "midnight velvet backing maximizing sharp crown silhouette readability",
        ),
        # --- Pack-V2: 9 KineticMenuUiPlate ---
        _make_ui_plate_job(
            "v2-ui-punk-backdrop-halftone", "PunkCutout Halftone Burst Backdrop",
            "punk_cutout", 0, "backdrop_halftone_ghost", (1920, 1080), False, 21.5,
            "angled halftone comic dot screen, diagonal hard-edge paper tear split, chevron ghost shapes, ink splatter borders",
            "obsidian ink, crimson vermilion, bone paper white",
            "flat 2D print-inspired game menu backdrop with dramatic diagonal split and uncluttered center",
            "readable words, copyrighted silhouettes, muddy gradients, photorealistic clutter",
        ),
        _make_ui_plate_job(
            "v2-ui-punk-panel-cutout", "PunkCutout Skewed Collage Panel",
            "punk_cutout", 2, "foreground_skewed_panel", (1024, 512), True, -9.0,
            "sheared -9 degree trapezoid card frame, solid drop-backing, torn masking tape overlays, dry-brush highlight edge",
            "matte charcoal, signal crimson, stark chalk white",
            "isolated crisp alpha cutout UI plate on transparent background ready for runtime 9-slice framing",
            "baked menu text, icons, clipped drop shadow, blurry feather alpha",
        ),
        _make_ui_plate_job(
            "v2-ui-punk-wipe-speedlines", "PunkCutout Diagonal Speed-Line Wipe",
            "punk_cutout", 3, "diagonal_wipe_overlay", (1920, 1080), True, 21.5,
            "razor-sharp diagonal speed-line wedge streaks, halftone comic taper tail, ink fracture seams, cutout shards",
            "pure ink black, bone white flash rim, scarlet accent",
            "isolated full-frame diagonal transition wipe mask sheet with razor clean edges",
            "soft lens blur, rainbow neon glow, centered text, copyrighted emblems",
        ),
        _make_ui_plate_job(
            "v2-ui-painterly-backdrop-parchment", "PainterlySerif Chiaroscuro Backdrop",
            "painterly_serif", 0, "backdrop_halftone_ghost", (1920, 1080), False, 28.0,
            "sweeping angled gouache and oil brushstrokes, cotton rag parchment fiber grain, filigree astrolabe ghost arcs",
            "deep oxblood burgundy, burnt charcoal, aged bone parchment, muted chartreuse glint",
            "refined painterly diorama menu backdrop with calm breathing room for serif typography",
            "neon cyberpunk grids, glossy chrome bevels, literal lettering, franchise emblems",
        ),
        _make_ui_plate_job(
            "v2-ui-painterly-panel-waxseal", "PainterlySerif Parchment Wax-Seal Plate",
            "painterly_serif", 2, "foreground_skewed_panel", (1024, 512), True, -7.5,
            "ragged hand-painted brushstroke sweep edge, deckled parchment ribbon strip, blank burgundy wax-seal corner tab, gold hairline rules",
            "velvet burgundy, warm ivory parchment, antique brass gold, espresso ink",
            "crisp alpha cutout UI container plate with blank center panel ready for dynamic serif text",
            "printed words inside wax seal, copyrighted heraldry, fuzzy halo, plastic borders",
        ),
        _make_ui_plate_job(
            "v2-ui-painterly-wipe-brushstroke", "PainterlySerif Ink Brushstroke Wipe",
            "painterly_serif", 3, "diagonal_wipe_overlay", (1920, 1080), True, 28.0,
            "broad angled bristle ink sweep strokes, scattered gold-dust flecks, dry-brush parchment breakup streaks",
            "sumi charcoal, antique crimson, warm gilt flecks",
            "isolated diagonal brushstroke screen wipe overlay plate with clean outer alpha mask",
            "digital gaussian fog, lens flares, readable calligraphy characters, game logos",
        ),
        _make_ui_plate_job(
            "v2-ui-sticker-backdrop-orbit", "StickerOrbit Technical Halftone Backdrop",
            "sticker_orbit", 0, "backdrop_halftone_ghost", (1920, 1080), False, 18.0,
            "precision diagonal halftone dot gradient, calibration crosshair hairlines, orbital elliptical ghost arcs, matte carbon vignette",
            "matte obsidian, slate graphite, acid lime accent, cool fog grey",
            "clean kinetic console menu backdrop combining industrial print textures and orbital depth",
            "busy circuit spam, trademarked symbols, pure white blowouts, embedded text",
        ),
        _make_ui_plate_job(
            "v2-ui-sticker-panel-tape", "StickerOrbit Parallelogram Sticker Plate",
            "sticker_orbit", 2, "foreground_skewed_panel", (1024, 512), True, -16.5,
            "sharp -16.5 degree skewed parallelogram tab pill, die-cut vinyl white keyline border, translucent tape tab, acid-lime bar",
            "matte obsidian, acid lime, die-cut white, warning amber",
            "crisp die-cut alpha cutout UI card plate with matte interior for crisp text legibility",
            "baked typography, barcode numbers, copyrighted mascots, noisy photographic glare",
        ),
        _make_ui_plate_job(
            "v2-ui-sticker-wipe-shard", "StickerOrbit Speed-Line Shard Wipe",
            "sticker_orbit", 3, "diagonal_wipe_overlay", (1920, 1080), True, 18.0,
            "parallelogram diagonal speed-line ribbons, die-cut sticker tape shards, halftone shadow strip, solid alpha edge",
            "obsidian black, acid lime trim, crisp white keyline",
            "isolated transparent kinetic wipe transition plate engineered for crisp diagonal shader reveals",
            "blurry motion smear, text overlays, brand marks, chromatic lens distortion",
        ),
        # --- Commercial Replacement Pack: 12 entries (9 visual + 3 audio briefs) ---
        BacklogJob(
            asset_id="repl.3d.frost_warden",
            title="Icebound Citadel Warden",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="character_rig_3d",
            aspect_ratio="16:9",
            resolution_px=(2048, 1152),
            target_relpath="assets/models/turnarounds/commercial/repl_3d_frost_warden.png",
            prompt=(
                "Original stylized sci-fantasy commander bust and full silhouette, tailored winter-slate greatcoat "
                "with brushed brass clasps, geometric crest cape, crisp cel-shaded folds, neutral A-pose rig, "
                "clean PBR roughness separation, zero third-party logos."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.3d.clockwork_artificer",
            title="Velvet Clockwork Artificer",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="character_rig_3d",
            aspect_ratio="16:9",
            resolution_px=(2048, 1152),
            target_relpath="assets/models/turnarounds/commercial/repl_3d_clockwork_artificer.png",
            prompt=(
                "Original high-contrast salon inventor silhouette, asymmetrical burgundy coat with articulated "
                "filigree cufflinks, pleated skirt panels for secondary cloth solver, hair cards with anisotropic "
                "highlight ribbon, neutral studio T-pose, clean topology."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.3d.void_duelist",
            title="Void-Tide Astral Duelist",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="character_rig_3d",
            aspect_ratio="16:9",
            resolution_px=(2048, 1152),
            target_relpath="assets/models/turnarounds/commercial/repl_3d_void_duelist.png",
            prompt=(
                "Original cosmic fencer silhouette, midnight-indigo lamellar bodice with silver piping, tapered "
                "sash ribbon for spring-bone dynamics, sculptural faceted gauntlet holding an energy saber, "
                "balanced stylized proportions, clean quad UV layout."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.shader.hosiery_bsdf",
            title="Micro-Weave Sheer & Opaque Hosiery BSDF",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="garment_material_preset",
            aspect_ratio="4:3",
            resolution_px=(1600, 1200),
            target_relpath="assets/art/shaders/commercial/repl_shader_hosiery_bsdf.png",
            prompt=(
                "Dual-lobe anisotropic knit shader supporting sheer denier gradient, fishnet alpha cutout, and "
                "opaque velvet tiers; grazing-angle Fresnel tint shift driven by weave tension UV, subtle skin "
                "subsurface bleed-through, deterministic tileable micro-normal map."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.shader.garter_skindentation",
            title="Garter Tension & Skindentation Pressure Ring Shader",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="garment_material_preset",
            aspect_ratio="4:3",
            resolution_px=(1600, 1200),
            target_relpath="assets/art/shaders/commercial/repl_shader_garter_skindentation.png",
            prompt=(
                "Parametric strap contact solver outputting smooth inward vertex displacement ring and ambient "
                "occlusion crease beneath elastic garter bands, zero self-intersection clamps, clamped elastic "
                "normal tilt, subtle satin specular highlight along hardware clasps."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.shader.rain_wetness_rivulet",
            title="Rain Rivulet Normal-Flow & Cobblestone Wetness Shader",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="weather_texture",
            aspect_ratio="4:3",
            resolution_px=(1600, 1200),
            target_relpath="assets/art/shaders/commercial/repl_shader_rain_wetness_rivulet.png",
            prompt=(
                "Physical wetness ODE roughness darkening and clearcoat specular boost coupled to slope-aligned "
                "gravity rivulet normal-flow map, dynamic puddle masking in recessed seams, clamped dielectric "
                "IOR 1.33, reduced-motion safe lightning flash response."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.music.starlit_overture",
            title="Starlit Overture",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="music_stem",
            aspect_ratio="1:1",
            resolution_px=(1, 1),
            target_relpath="assets/audio/music/commercial/repl_music_starlit_overture.wav",
            prompt=(
                "Original 96 BPM hybrid orchestral and analog-synth overture, sparse felt piano ostinato opening "
                "into wide soaring strings and warm brass swells, loop-safe 32-bar stems for calm duel and "
                "deckbuilder screens, clean stereo master at -14 LUFS."
            ),
            negative_prompt="watermark, copyrighted motif, sung lyrics, clipping distortion",
            modality="audio_brief",
        ),
        BacklogJob(
            asset_id="repl.music.storm_gambit",
            title="Storm-Lit Gambit",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="music_stem",
            aspect_ratio="1:1",
            resolution_px=(1, 1),
            target_relpath="assets/audio/music/commercial/repl_music_storm_gambit.wav",
            prompt=(
                "Original 132 BPM combat escalation cue, taut spiccato cellos, syncopated frame drums, subtle "
                "metallic synth pulses, seamless 4-bar stack-tension stinger stems and triumphant resolution "
                "cadence, commercially cleared original composition."
            ),
            negative_prompt="watermark, copyrighted motif, sung lyrics, clipping distortion",
            modality="audio_brief",
        ),
        BacklogJob(
            asset_id="repl.music.quiet_sanctuary",
            title="Quiet Sanctuary",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="music_stem",
            aspect_ratio="1:1",
            resolution_px=(1, 1),
            target_relpath="assets/audio/music/commercial/repl_music_quiet_sanctuary.wav",
            prompt=(
                "Original 74 BPM ambient chamber piece for workshop and collection screens, intimate solo cello "
                "melody over soft harp harmonics and subtle glass-chime beds, gentle dynamic range avoiding ear "
                "fatigue during long sessions."
            ),
            negative_prompt="watermark, copyrighted motif, sung lyrics, clipping distortion",
            modality="audio_brief",
        ),
        BacklogJob(
            asset_id="repl.art.round_brilliant_relic",
            title="Round-Brilliant Faceted Relic",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="gem_intaglio_relief",
            aspect_ratio="5:7",
            resolution_px=(1500, 2100),
            target_relpath="assets/gems/commercial/repl_art_round_brilliant_relic.png",
            prompt=(
                "Original high-contrast tabletop relic illustration framed inside a 57-facet round brilliant "
                "gemstone aperture, crisp internal fire and dispersion beams across ivory-gold starfield, "
                "clean geometric filigree border, zero copied iconography."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.art.reverse_pavilion_sovereign",
            title="Reverse-Pavilion Engraved Sovereign",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="gem_intaglio_relief",
            aspect_ratio="5:7",
            resolution_px=(1500, 2100),
            target_relpath="assets/gems/commercial/repl_art_reverse_pavilion_sovereign.png",
            prompt=(
                "Original luxury card plate featuring a reverse-intaglio cameo carved into the rear pavilion of "
                "a smoky-quartz cabochon, razor-sharp optical parallax rim lighting, matte obsidian ink framing "
                "with brushed champagne-foil accents."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
        BacklogJob(
            asset_id="repl.art.essex_crystal_crest",
            title="Essex-Crystal Domed Astral Crest",
            category="commercial",
            source_pack="commercial_replacement_pack_v1",
            slot_kind="gem_intaglio_relief",
            aspect_ratio="5:7",
            resolution_px=(1500, 2100),
            target_relpath="assets/gems/commercial/repl_art_essex_crystal_crest.png",
            prompt=(
                "Original collector crest rendered inside a domed rock-crystal cabochon over layered silver "
                "enamel guilloche, deep internal shadow relief beneath an abstract compass-rose emblem, clean "
                "symmetrical heraldry ready for foil micro-mask printing."
            ),
            negative_prompt=DEFAULT_NEGATIVE_PROMPT,
        ),
    ]
    jobs.sort(key=lambda j: j.asset_id)
    return jobs


def load_hsr_regen_plan(path: Path) -> list[BacklogJob]:
    """Load optional HsrCardArtBatchPlan JSON into BacklogJob records."""
    if ".." in path.parts:
        raise PipelineError(f"rejected hsr-regen-plan path containing '..': {path}")
    raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, dict) or not isinstance(raw.get("jobs"), list):
        raise PipelineError("invalid hsr-regen-plan JSON: expected object with 'jobs' list")
    out: list[BacklogJob] = []
    for entry in raw["jobs"]:
        if not isinstance(entry, dict):
            raise PipelineError("invalid hsr-regen-plan entry: expected object")
        job_id = str(entry.get("job_id", "")).strip()
        if not job_id:
            raise PipelineError("hsr-regen-plan entry missing 'job_id'")
        positive = str(entry.get("positive_prompt", "")).strip()
        negative = str(entry.get("negative_prompt", "")).strip() or DEFAULT_NEGATIVE_PROMPT
        source_key = str(entry.get("source_cache_key", "")).strip() or None
        output_key = str(entry.get("output_cache_key", "")).strip() or None
        ref_sha = str(entry.get("reference_sha256", "")).strip() or None
        seed = entry.get("recommended_seed")
        strength = entry.get("composition_preservation_strength")
        slug = _sanitize_slug(job_id)
        out.append(
            BacklogJob(
                asset_id=job_id,
                title=f"HSR Regen Card ({job_id})",
                category="cards",
                source_pack=f"hsr_regen_plan:{raw.get('batch_id', 'batch')}",
                slot_kind="card_art_2d",
                aspect_ratio="5:7",
                resolution_px=(1500, 2100),
                target_relpath=f"assets/art/cards/hsr_regen/{slug}.png",
                prompt=positive,
                negative_prompt=negative,
                hsr_cache_key=source_key,
                hsr_output_cache_key=output_key,
                reference_sha256=ref_sha,
                recommended_seed=int(seed) if isinstance(seed, int) else None,
                composition_preservation_strength=(
                    float(strength) if isinstance(strength, (int, float)) else None
                ),
            )
        )
    out.sort(key=lambda j: j.asset_id)
    return out


def collect_catalog(
    category: str = "all",
    hsr_regen_plan: Path | None = None,
) -> list[BacklogJob]:
    """Build, merge, clean-room-lint, deduplicate, and sort backlog jobs."""
    if category not in VALID_CATEGORIES:
        raise PipelineError(
            f"unknown category '{category}' (expected one of {', '.join(VALID_CATEGORIES)})"
        )
    jobs = build_builtin_catalog()
    if hsr_regen_plan is not None:
        jobs.extend(load_hsr_regen_plan(hsr_regen_plan))
    jobs.sort(key=lambda j: j.asset_id)

    seen_ids: set[str] = set()
    lint_errors: list[str] = []
    for job in jobs:
        if job.asset_id in seen_ids:
            raise PipelineError(f"duplicate asset_id in catalog: '{job.asset_id}'")
        seen_ids.add(job.asset_id)
        issues = lint_job(job)
        for issue in issues:
            lint_errors.append(f"{job.asset_id}: {issue}")
    if lint_errors:
        raise PipelineError("clean-room lint failed:\n" + "\n".join(lint_errors))

    if category == "all":
        return jobs
    return [job for job in jobs if job.category == category]


def build_gemini_api_argv(job: BacklogJob, model: str, out_path: str | None = None) -> list[str]:
    """Build deterministic gemini-api image invocation argv preview."""
    if not job.is_image_job():
        return []
    target = out_path if out_path is not None else job.target_relpath
    return [
        "gemini-api",
        "image",
        "-m",
        model,
        "--aspect-ratio",
        job.aspect_ratio,
        "--negative-prompt",
        job.negative_prompt,
        "--prompt",
        job.prompt,
        "--out",
        target,
    ]


def job_to_plan_dict(job: BacklogJob, model: str) -> dict[str, Any]:
    """Serialize one BacklogJob to deterministic JSON-ready plan entry."""
    item: dict[str, Any] = {
        "asset_id": job.asset_id,
        "title": job.title,
        "category": job.category,
        "source_pack": job.source_pack,
        "slot_kind": job.slot_kind,
        "modality": job.modality,
        "aspect_ratio": job.aspect_ratio,
        "resolution_px": [job.resolution_px[0], job.resolution_px[1]],
        "target_relpath": job.target_relpath,
        "license_tier": job.license_tier,
        "commercial_safe": job.commercial_safe,
        "prompt": job.prompt,
        "negative_prompt": job.negative_prompt,
        "gemini_api_argv": build_gemini_api_argv(job, model),
    }
    if job.hsr_output_cache_key is not None:
        item["output_origin"] = HSR_AI_ORIGIN_TAG
        item["source_cache_key"] = job.hsr_cache_key
        item["output_cache_key"] = job.hsr_output_cache_key
        item["reference_sha256"] = job.reference_sha256
        item["recommended_seed"] = job.recommended_seed
        item["composition_preservation_strength"] = job.composition_preservation_strength
    return item


def sniff_image_format_and_dims(data: bytes) -> tuple[str, str, int | None, int | None] | None:
    """Validate PNG/JPEG/WebP magic bytes and parse (ext, mime, width, height)."""
    if not data:
        return None
    # PNG
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        if len(data) < 24 or data[12:16] != b"IHDR":
            return None
        width, height = struct.unpack(">II", data[16:24])
        if width == 0 or height == 0:
            return None
        return (".png", "image/png", int(width), int(height))
    # JPEG
    if data.startswith(b"\xff\xd8\xff"):
        width: int | None = None
        height: int | None = None
        idx = 2
        n = len(data)
        while idx + 4 <= n:
            if data[idx] != 0xFF:
                idx += 1
                continue
            marker = data[idx + 1]
            idx += 2
            if marker in (0xD8, 0xD9, 0x01) or (0xD0 <= marker <= 0xD7):
                continue
            if idx + 2 > n:
                break
            seg_len = struct.unpack(">H", data[idx : idx + 2])[0]
            if seg_len < 2 or idx + seg_len > n:
                break
            if marker in (0xC0, 0xC1, 0xC2) and seg_len >= 7:
                height, width = struct.unpack(">HH", data[idx + 3 : idx + 7])
                if width == 0 or height == 0:
                    return None
                break
            idx += seg_len
        return (".jpg", "image/jpeg", width, height)
    # WebP
    if len(data) >= 16 and data[0:4] == b"RIFF" and data[8:12] == b"WEBP":
        chunk = data[12:16]
        if chunk == b"VP8X" and len(data) >= 30:
            width = 1 + int.from_bytes(data[24:27], "little")
            height = 1 + int.from_bytes(data[27:30], "little")
            return (".webp", "image/webp", width, height)
        if chunk == b"VP8L" and len(data) >= 25 and data[20] == 0x2F:
            bits = int.from_bytes(data[21:25], "little")
            width = (bits & 0x3FFF) + 1
            height = ((bits >> 14) & 0x3FFF) + 1
            return (".webp", "image/webp", width, height)
        if chunk == b"VP8 " and len(data) >= 30 and data[23:26] == b"\x9d\x01\x2a":
            w_raw, h_raw = struct.unpack("<HH", data[26:30])
            width = w_raw & 0x3FFF
            height = h_raw & 0x3FFF
            if width == 0 or height == 0:
                return None
            return (".webp", "image/webp", width, height)
        return (".webp", "image/webp", None, None)
    return None


def _sha256_hex(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _has_parent_traversal(path: Path) -> bool:
    return ".." in path.parts


def _reject_symlink(path: Path, label: str) -> None:
    if path.exists() or path.is_symlink():
        if path.is_symlink():
            raise PipelineError(f"rejected symlink {label}: '{path}'")


def _rewrite_ext(relpath: str, new_ext: str) -> str:
    p = Path(relpath)
    return p.with_suffix(new_ext).as_posix()


def _write_json_deterministic(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    rendered = json.dumps(payload, indent=2, sort_keys=True) + "\n"
    if not rendered.isascii():
        raise PipelineError(f"refusing to write non-ASCII JSON output to '{path}'")
    with tempfile.NamedTemporaryFile(
        mode="w",
        encoding="utf-8",
        dir=path.parent,
        prefix=".tmp_",
        suffix=".json",
        delete=False,
    ) as tmp:
        tmp.write(rendered)
        tmp_path = Path(tmp.name)
    os.replace(tmp_path, path)


def _write_bytes_atomic(dest: Path, data: bytes) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(
        mode="wb",
        dir=dest.parent,
        prefix=".tmp_",
        suffix=".part",
        delete=False,
    ) as tmp:
        tmp.write(data)
        tmp_path = Path(tmp.name)
    os.replace(tmp_path, dest)


def _load_manifest(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {"schema_version": SCHEMA_VERSION, "entries": []}
    raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, dict):
        raise PipelineError(f"invalid manifest JSON at '{path}': expected object")
    if not isinstance(raw.get("entries"), list):
        raise PipelineError(f"invalid manifest JSON at '{path}': missing 'entries' list")
    return raw


def _build_manifest_payload(
    entries_by_id: dict[str, dict[str, Any]],
    total_backlog_count: int,
    model: str,
    art_cache_exports: list[dict[str, Any]] | None = None,
) -> dict[str, Any]:
    sorted_entries = [entries_by_id[k] for k in sorted(entries_by_id)]
    completed_count = len(sorted_entries)
    coverage_pct = (
        round((completed_count / total_backlog_count) * 100.0, 2)
        if total_backlog_count > 0
        else 0.0
    )
    payload: dict[str, Any] = {
        "schema_version": SCHEMA_VERSION,
        "pipeline_name": "gemini_art_backlog_pipeline",
        "model": model,
        "total_backlog_count": total_backlog_count,
        "completed_count": completed_count,
        "coverage_pct": coverage_pct,
        "all_commercial_safe": all(
            e.get("commercial_safe") is True
            and e.get("license_tier") == LICENSE_TIER_CLEAN_ROOM
            for e in sorted_entries
        ),
        "entries": sorted_entries,
    }
    if art_cache_exports is not None:
        payload["art_cache_exports"] = sorted(
            art_cache_exports, key=lambda item: item["asset_id"]
        )
    return payload


_TRAILING_TS_RE = re.compile(r"[_.-](\d{1,})$")


def _normalize_match_key(raw: str) -> str:
    return re.sub(r"[-_.]+", "_", raw.lower()).strip("_")


def _extract_numeric_timestamp(stem: str) -> tuple[int, int]:
    """Return (has_timestamp, numeric_value) for trailing numeric suffix selection."""
    match = _TRAILING_TS_RE.search(stem)
    if match is None:
        return (0, -1)
    return (1, int(match.group(1)))


def _build_asset_aliases(jobs_by_id: dict[str, BacklogJob]) -> list[tuple[str, str]]:
    """Build normalized unique (alias, asset_id) pairs ordered longest-first."""
    exact_norm: dict[str, str] = {}
    shorthand_candidates: dict[str, set[str]] = {}
    for asset_id in sorted(jobs_by_id):
        norm = _normalize_match_key(asset_id)
        exact_norm[norm] = asset_id
        for token in ("_bust_", "_crest_"):
            if token in norm:
                short = norm.replace(token, "_", 1)
                shorthand_candidates.setdefault(short, set()).add(asset_id)

    aliases: list[tuple[str, str]] = [(norm, aid) for norm, aid in exact_norm.items()]
    for short, owners in sorted(shorthand_candidates.items()):
        if short not in exact_norm and len(owners) == 1:
            aliases.append((short, next(iter(owners))))

    aliases.sort(key=lambda pair: (-len(pair[0]), pair[1]))
    return aliases


def _match_asset_id(
    stem: str,
    jobs_by_id: dict[str, BacklogJob],
    aliases: list[tuple[str, str]] | None = None,
) -> str | None:
    """Match a generated image stem to a backlog asset_id with -/_ normalization."""
    norm_stem = _normalize_match_key(stem)
    if not norm_stem:
        return None
    alias_list = aliases if aliases is not None else _build_asset_aliases(jobs_by_id)

    for alias, asset_id in alias_list:
        if norm_stem == alias:
            return asset_id
    for alias, asset_id in alias_list:
        if norm_stem.startswith(alias + "_"):
            return asset_id
    return None


def _derive_art_cache_filename(job: BacklogJob, ext: str) -> str:
    """Build ef_art_cache import-dir compatible filename (<set>__<col>__f<face>__<name>.<ext>)."""
    if job.hsr_cache_key:
        parts = job.hsr_cache_key.split("|")
        if len(parts) == 5:
            card_name_norm, set_code, collector_num, face_tag, _res = parts
            safe_name = _sanitize_slug(card_name_norm)
            safe_set = _sanitize_slug(set_code)
            safe_col = _sanitize_slug(collector_num)
            face_num = face_tag.lstrip("f") or "0"
            return f"{safe_set}__{safe_col}__f{face_num}__{safe_name}{ext}"
    safe_title = _sanitize_slug(job.title)
    safe_id = _sanitize_slug(job.asset_id)
    return f"w1__{safe_id}__f0__{safe_title}{ext}"


def _verify_existing_target(assets_root: Path, entry: dict[str, Any] | None, fallback_rel: str) -> bool:
    rel = entry.get("target_relpath", fallback_rel) if entry else fallback_rel
    target = assets_root / rel
    if not target.is_file() or target.is_symlink():
        return False
    data = target.read_bytes()
    if sniff_image_format_and_dims(data) is None:
        return False
    if entry and isinstance(entry.get("sha256"), str):
        return _sha256_hex(data) == entry["sha256"]
    return True


def cmd_plan(args: argparse.Namespace) -> int:
    jobs = collect_catalog(category=args.category, hsr_regen_plan=args.hsr_regen_plan)
    image_jobs = [j for j in jobs if j.is_image_job()]
    audio_jobs = [j for j in jobs if not j.is_image_job()]
    by_category: dict[str, int] = {}
    for job in jobs:
        by_category[job.category] = by_category.get(job.category, 0) + 1
    payload: dict[str, Any] = {
        "schema_version": SCHEMA_VERSION,
        "pipeline_name": "gemini_art_backlog_pipeline",
        "model": args.model,
        "category_filter": args.category,
        "total_jobs": len(jobs),
        "image_jobs": len(image_jobs),
        "audio_brief_jobs": len(audio_jobs),
        "by_category": dict(sorted(by_category.items())),
        "all_clean_room_passed": True,
        "offline_default": True,
        "jobs": [job_to_plan_dict(job, args.model) for job in jobs],
    }
    if args.out is not None:
        if _has_parent_traversal(args.out):
            raise PipelineError(f"rejected --out path containing '..': {args.out}")
        _write_json_deterministic(args.out, payload)
    else:
        rendered = json.dumps(payload, indent=2, sort_keys=True)
        print(rendered)
    return 0


def cmd_run(args: argparse.Namespace) -> int:
    if args.rate_limit_ms < MIN_RATE_LIMIT_MS:
        print(
            f"error: --rate-limit-ms must be >= {MIN_RATE_LIMIT_MS} (got {args.rate_limit_ms})",
            file=sys.stderr,
        )
        return 2
    if _has_parent_traversal(args.assets_root) or _has_parent_traversal(args.manifest):
        print("error: path traversal '..' rejected in --assets-root or --manifest", file=sys.stderr)
        return 2

    execute_live = not args.dry_run
    if execute_live and not args.confirm_network:
        print(
            "error: offline-by-default gate refused live gemini-api image calls; "
            "re-run with --confirm-network (or use default --dry-run)",
            file=sys.stderr,
        )
        return 2

    full_catalog = collect_catalog(category="all", hsr_regen_plan=args.hsr_regen_plan)
    jobs = [j for j in full_catalog if args.category == "all" or j.category == args.category]
    manifest = _load_manifest(args.manifest)
    entries_by_id: dict[str, dict[str, Any]] = {
        str(e["asset_id"]): e for e in manifest["entries"] if isinstance(e, dict) and "asset_id" in e
    }

    planned: list[dict[str, Any]] = []
    skipped_verified: list[str] = []
    skipped_non_image: list[str] = []
    executed_count = 0

    for job in jobs:
        if not job.is_image_job():
            skipped_non_image.append(job.asset_id)
            continue
        existing = entries_by_id.get(job.asset_id)
        if args.resume and _verify_existing_target(args.assets_root, existing, job.target_relpath):
            skipped_verified.append(job.asset_id)
            continue

        out_path = args.assets_root / job.target_relpath
        argv = build_gemini_api_argv(job, args.model, str(out_path))
        planned.append(
            {
                "asset_id": job.asset_id,
                "target_relpath": job.target_relpath,
                "argv": argv,
            }
        )
        if not execute_live:
            continue

        if executed_count > 0:
            time.sleep(args.rate_limit_ms / 1000.0)
        out_path.parent.mkdir(parents=True, exist_ok=True)
        part_path = out_path.with_suffix(out_path.suffix + ".part")
        live_argv = build_gemini_api_argv(job, args.model, str(part_path))
        try:
            proc = subprocess.run(live_argv, check=False, capture_output=True, text=True)
        except FileNotFoundError as exc:
            print(f"error: failed to launch gemini-api binary: {exc}", file=sys.stderr)
            return 1
        if proc.returncode != 0:
            if part_path.exists():
                part_path.unlink()
            print(
                f"error: gemini-api failed for '{job.asset_id}' (rc={proc.returncode}): "
                f"{proc.stderr.strip()}",
                file=sys.stderr,
            )
            return 1
        if not part_path.is_file():
            print(f"error: gemini-api produced no output file for '{job.asset_id}'", file=sys.stderr)
            return 1
        data = part_path.read_bytes()
        sniff = sniff_image_format_and_dims(data)
        if sniff is None:
            part_path.unlink()
            print(f"error: invalid image payload returned for '{job.asset_id}'", file=sys.stderr)
            return 1
        ext, mime, width, height = sniff
        final_rel = _rewrite_ext(job.target_relpath, ext)
        final_path = args.assets_root / final_rel
        os.replace(part_path, final_path)
        entries_by_id[job.asset_id] = {
            "asset_id": job.asset_id,
            "category": job.category,
            "commercial_safe": True,
            "height": height,
            "license_tier": LICENSE_TIER_CLEAN_ROOM,
            "mime_type": mime,
            "sha256": _sha256_hex(data),
            "size_bytes": len(data),
            "slot_kind": job.slot_kind,
            "source_pack": job.source_pack,
            "target_relpath": final_rel,
            "verified": True,
            "width": width,
        }
        executed_count += 1

    if execute_live:
        updated = _build_manifest_payload(
            entries_by_id=entries_by_id,
            total_backlog_count=len(full_catalog),
            model=args.model,
        )
        _write_json_deterministic(args.manifest, updated)

    summary = {
        "schema_version": SCHEMA_VERSION,
        "dry_run": not execute_live,
        "confirm_network": bool(args.confirm_network),
        "rate_limit_ms": args.rate_limit_ms,
        "resume": bool(args.resume),
        "category_filter": args.category,
        "planned_count": len(planned),
        "executed_count": executed_count,
        "skipped_verified_count": len(skipped_verified),
        "skipped_non_image_count": len(skipped_non_image),
        "skipped_verified": sorted(skipped_verified),
        "skipped_non_image": sorted(skipped_non_image),
        "planned": planned,
    }
    print(json.dumps(summary, indent=2, sort_keys=True))
    return 0


def cmd_ingest_dir(args: argparse.Namespace) -> int:
    source_dir: Path = args.source
    assets_root: Path = args.assets_root
    manifest_path: Path = args.manifest
    art_cache_dir: Path | None = args.art_cache_dir

    for label, path in (
        ("--source", source_dir),
        ("--assets-root", assets_root),
        ("--manifest", manifest_path),
    ):
        if _has_parent_traversal(path):
            raise PipelineError(f"rejected {label} containing '..' traversal: '{path}'")
        _reject_symlink(path, label)
    if art_cache_dir is not None:
        if _has_parent_traversal(art_cache_dir):
            raise PipelineError(f"rejected --art-cache-dir containing '..': '{art_cache_dir}'")
        _reject_symlink(art_cache_dir, "--art-cache-dir")

    if not source_dir.is_dir():
        raise PipelineError(f"source directory does not exist or is not a directory: '{source_dir}'")

    full_catalog = collect_catalog(category="all", hsr_regen_plan=args.hsr_regen_plan)
    jobs_by_id = {job.asset_id: job for job in full_catalog}
    manifest = _load_manifest(manifest_path)
    entries_by_id: dict[str, dict[str, Any]] = {
        str(e["asset_id"]): e for e in manifest["entries"] if isinstance(e, dict) and "asset_id" in e
    }

    assets_root.mkdir(parents=True, exist_ok=True)
    if art_cache_dir is not None:
        art_cache_dir.mkdir(parents=True, exist_ok=True)

    # Scan directory strictly rejecting symlinks, traversal, or non-ASCII filenames.
    source_files: list[Path] = []
    for entry in sorted(source_dir.iterdir(), key=lambda p: p.name):
        if entry.is_symlink():
            raise PipelineError(f"rejected symlink file inside source dir: '{entry.name}'")
        if not entry.name.isascii() or ".." in entry.name or "/" in entry.name or "\\" in entry.name:
            raise PipelineError(f"rejected unsafe filename inside source dir: '{entry.name}'")
        if not entry.is_file():
            continue
        if entry.suffix.lower() not in ALLOWED_IMAGE_EXTENSIONS:
            continue
        source_files.append(entry)

    aliases = _build_asset_aliases(jobs_by_id)
    ingested_ids: list[str] = []
    unmatched_files: list[str] = []
    superseded_drafts: list[str] = []
    art_cache_exports: list[dict[str, Any]] = []
    matched_by_asset: dict[str, list[tuple[Path, bytes, tuple[str, str, int | None, int | None]]]] = {}

    for src_path in source_files:
        matched_id = _match_asset_id(src_path.stem, jobs_by_id, aliases=aliases)
        if matched_id is None:
            unmatched_files.append(src_path.name)
            continue
        data = src_path.read_bytes()
        if not data:
            raise PipelineError(f"rejected empty image file: '{src_path.name}'")
        sniff = sniff_image_format_and_dims(data)
        if sniff is None:
            raise PipelineError(f"rejected corrupt or invalid image header: '{src_path.name}'")
        matched_by_asset.setdefault(matched_id, []).append((src_path, data, sniff))

    for matched_id in sorted(matched_by_asset):
        candidates = matched_by_asset[matched_id]
        ranked = sorted(
            candidates,
            key=lambda item: (
                *_extract_numeric_timestamp(item[0].stem),
                item[0].stat().st_mtime_ns,
                item[0].name,
            ),
        )
        for loser_path, _ldata, _lsniff in ranked[:-1]:
            superseded_drafts.append(loser_path.name)
        src_path, data, sniff = ranked[-1]
        job = jobs_by_id[matched_id]
        real_ext, mime, width, height = sniff
        rel_path = _rewrite_ext(job.target_relpath, real_ext)
        if Path(rel_path).is_absolute() or ".." in Path(rel_path).parts:
            raise PipelineError(f"unsafe target path computed for '{job.asset_id}': '{rel_path}'")
        dest_path = (assets_root / rel_path).resolve()
        root_resolved = assets_root.resolve()
        if not dest_path.is_relative_to(root_resolved):
            raise PipelineError(f"target path escapes assets-root: '{rel_path}'")
        _write_bytes_atomic(dest_path, data)

        digest = _sha256_hex(data)
        entries_by_id[job.asset_id] = {
            "asset_id": job.asset_id,
            "category": job.category,
            "commercial_safe": True,
            "height": height,
            "license_tier": LICENSE_TIER_CLEAN_ROOM,
            "mime_type": mime,
            "sha256": digest,
            "size_bytes": len(data),
            "slot_kind": job.slot_kind,
            "source_pack": job.source_pack,
            "target_relpath": rel_path,
            "verified": True,
            "width": width,
        }
        ingested_ids.append(job.asset_id)

        if art_cache_dir is not None and job.slot_kind == "card_art_2d":
            staged_name = _derive_art_cache_filename(job, real_ext)
            staged_path = (art_cache_dir / staged_name).resolve()
            if not staged_path.is_relative_to(art_cache_dir.resolve()):
                raise PipelineError(f"staging path escapes art-cache-dir: '{staged_name}'")
            shutil.copyfile(dest_path, staged_path)
            art_cache_exports.append(
                {
                    "asset_id": job.asset_id,
                    "origin": HSR_AI_ORIGIN_TAG,
                    "sha256": digest,
                    "size_bytes": len(data),
                    "staged_filename": staged_name,
                }
            )

    manifest_payload = _build_manifest_payload(
        entries_by_id=entries_by_id,
        total_backlog_count=len(full_catalog),
        model=args.model,
        art_cache_exports=art_cache_exports if art_cache_dir is not None else None,
    )
    _write_json_deterministic(manifest_path, manifest_payload)

    report = {
        "schema_version": SCHEMA_VERSION,
        "ingested_count": len(ingested_ids),
        "ingested_asset_ids": sorted(ingested_ids),
        "superseded_drafts": sorted(superseded_drafts),
        "unmatched_files": sorted(unmatched_files),
        "completed_count": manifest_payload["completed_count"],
        "total_backlog_count": manifest_payload["total_backlog_count"],
        "coverage_pct": manifest_payload["coverage_pct"],
        "manifest_path": str(manifest_path),
        "art_cache_export_count": len(art_cache_exports),
    }
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Clean-room Gemini Nano Banana art backlog runner, manifest exporter, and art-cache ingest tool."
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_plan = sub.add_parser("plan", help="Emit deterministic sorted backlog generation plan JSON.")
    p_plan.add_argument(
        "--category",
        choices=VALID_CATEGORIES,
        default="all",
        help="Filter backlog jobs by category.",
    )
    p_plan.add_argument(
        "--hsr-regen-plan",
        type=Path,
        default=None,
        help="Optional HsrCardArtBatchPlan JSON emitted by ef-prompt-forge.",
    )
    p_plan.add_argument("--model", default=DEFAULT_MODEL, help="Target Gemini image model id.")
    p_plan.add_argument("--out", type=Path, default=None, help="Optional JSON output path.")

    p_run = sub.add_parser(
        "run",
        help="Run backlog generation (fail-closed offline-by-default; --dry-run default).",
    )
    p_run.add_argument(
        "--category",
        choices=VALID_CATEGORIES,
        default="all",
        help="Filter backlog jobs by category.",
    )
    p_run.add_argument("--hsr-regen-plan", type=Path, default=None)
    p_run.add_argument("--assets-root", type=Path, default=Path("."))
    p_run.add_argument("--manifest", type=Path, default=Path(DEFAULT_MANIFEST_RELPATH))
    p_run.add_argument("--model", default=DEFAULT_MODEL)
    p_run.add_argument(
        "--rate-limit-ms",
        type=int,
        default=DEFAULT_RATE_LIMIT_MS,
        help=f"Minimum delay between live requests (>= {MIN_RATE_LIMIT_MS} ms).",
    )
    p_run.add_argument(
        "--dry-run",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="Preview commands without invoking external network tools (default: true).",
    )
    p_run.add_argument(
        "--confirm-network",
        action="store_true",
        default=False,
        help="Explicitly authorize live gemini-api subprocess execution when --no-dry-run is set.",
    )
    p_run.add_argument(
        "--resume",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="Skip targets that are already present and verified (default: true).",
    )

    p_ingest = sub.add_parser(
        "ingest-dir",
        help="Validate and ingest generated images into canonical paths and manifest.",
    )
    p_ingest.add_argument("--source", type=Path, required=True, help="Source directory of images.")
    p_ingest.add_argument("--assets-root", type=Path, required=True, help="Destination assets root.")
    p_ingest.add_argument("--manifest", type=Path, required=True, help="Manifest JSON output path.")
    p_ingest.add_argument(
        "--art-cache-dir",
        type=Path,
        default=None,
        help="Optional ef_art_cache staging directory for card_art_2d exports.",
    )
    p_ingest.add_argument("--hsr-regen-plan", type=Path, default=None)
    p_ingest.add_argument("--model", default=DEFAULT_MODEL)

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        if args.command == "plan":
            return cmd_plan(args)
        if args.command == "run":
            return cmd_run(args)
        if args.command == "ingest-dir":
            return cmd_ingest_dir(args)
    except PipelineError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
