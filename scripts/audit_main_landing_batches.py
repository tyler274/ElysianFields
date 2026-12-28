#!/usr/bin/env python3
"""Deterministic audit of unlanded workspace crates against origin/main CI rules.

Compares a protected base ref (default: ``origin/main``) with a candidate head
ref (default: ``HEAD``) using direct tree diffs (plus reporting the merge-base
delta to surface squash-merge history skew). Classifies every added crate and
modified ``Cargo.toml`` against the base ref's ``scripts/ci_scope.py`` rules,
traces brand-new external ``Cargo.lock`` packages back to newly enabled Bevy
features, and emits an ordered PR landing plan.

Stdlib only; read-only (never modifies git state, Cargo manifests, or lockfile).
"""

from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
import json
import subprocess
import sys
import tomllib
import types
from typing import Any

# Bevy features known to pull brand-new external crates or new feature-gated
# subcrate edges absent from the protected base lockfile.
LOCKFILE_EXTERNAL_TRIGGER_FEATURES: frozenset[str] = frozenset(
    {
        "android-game-activity",
        "bevy_animation",
        "bevy_audio",
        "bevy_feathers",
        "bevy_gizmos_render",
        "bevy_gltf",
        "bevy_pbr",
        "bevy_solari",
        "bevy_ui_widgets",
        "gltf_animation",
        "meshlet",
        "wav",
        "webgl2",
        "webgpu",
        "zstd_rust",
    }
)

# Features not explicitly listed on base Cargo.toml files whose subcrates may
# already be present in base Cargo.lock; must be verified with `--locked`.
VERIFY_LOCKED_BEVY_FEATURES: frozenset[str] = frozenset(
    {
        "bevy_gizmos",
        "bevy_image",
        "custom_cursor",
        "picking",
        "touch",
    }
)

# Known grouping for human-readable external lockfile trigger reporting.
BEVY_FEATURE_EXTERNAL_NOTES: dict[str, str] = {
    "android-game-activity": "jni 0.21.1 -> cesu8 (Android target edge)",
    "bevy_animation": "bevy_animation, bevy_animation_macros, bitvec, funty, radium, tap, wyz",
    "bevy_audio": "bevy_audio, rodio, cpal, alsa, alsa-sys, coreaudio-rs, dasp_sample, hound, mach2, num-bigint, num-integer, num-rational, objc2-audio-toolbox, objc2-avf-audio, objc2-core-audio, objc2-core-audio-types",
    "bevy_feathers": "bevy_feathers, bevy_scene, bevy_scene_macros",
    "bevy_gizmos": "subcrate bevy_gizmos already in origin/main Cargo.lock; verify --locked",
    "bevy_gizmos_render": "adds bevy_pbr edge on bevy_gizmos_render in Cargo.lock",
    "bevy_gltf": "bevy_gltf, gltf, gltf-derive, gltf-json, base64, inflections",
    "bevy_image": "subcrate bevy_image already in origin/main Cargo.lock; verify --locked",
    "bevy_pbr": "bevy_pbr, lz4_flex, twox-hash (plus transitive bevy_anti_alias, bevy_post_process, bevy_mikktspace)",
    "bevy_solari": "bevy_solari",
    "bevy_ui_widgets": "bevy_ui_widgets",
    "custom_cursor": "not a new Cargo.lock package name; verify --locked",
    "gltf_animation": "pairs with bevy_animation + bevy_gltf",
    "meshlet": "feature on bevy_pbr (requires bevy_pbr)",
    "picking": "subcrate bevy_picking already in origin/main Cargo.lock; verify --locked",
    "touch": "not a new Cargo.lock package name; verify --locked",
    "wav": "enables wav decoding in bevy_audio/rodio",
    "webgl2": "enables wgpu-core-deps-wasm edge via wgpu-core",
    "webgpu": "enables wgpu-core-deps-wasm edge via wgpu-core",
    "zstd_rust": "ruzstd, twox-hash (on bevy_image)",
}

# Known G98/G99 crate prefix/name marker for grouping in reports.
G98_G99_CRATES: frozenset[str] = frozenset(
    {
        "avian-avbd-cloth",
        "avian-fluid-sim",
        "bevy-wesl-hosiery",
        "ef-asset-prompt-forge",
        "ef-hoyo-import",
        "ef-hoyo-model-catalog",
    }
)

_DEP_SECTIONS: tuple[str, ...] = (
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
)

_CI_SCOPE_REGRESSION_FILES: tuple[str, ...] = (
    "scripts/ci_scope.py",
    "scripts/test_ci_scope.py",
    "scripts/ci_timings.py",
    "scripts/test_ci_timings.py",
)


@dataclass(frozen=True)
class CrateClassification:
    name: str
    path: str
    cohort: str  # "g98_g99" | "original_14"
    classification: str  # fast_lane_leaf | fast_lane_chained | fast_lane_verify_locked | external_lockfile_trigger | blocked_by_unlanded_trigger
    new_non_bevy_external_deps: tuple[str, ...]
    new_bevy_features_uncond: tuple[str, ...]
    new_bevy_features_optional: tuple[str, ...]
    new_bevy_features_dev: tuple[str, ...]
    unlanded_internal_runtime_deps: tuple[str, ...]
    unlanded_internal_dev_deps: tuple[str, ...]
    dev_dep_external_features: tuple[str, ...]
    forbid_unsafe: bool
    batch_id: str
    notes: str


@dataclass(frozen=True)
class LandingBatch:
    batch_id: str
    pr_label: str
    lane: str  # "fast_lane" | "verify_locked" | "external_lockfile"
    title: str
    crates: tuple[str, ...]
    bevy_feature_triggers: tuple[str, ...]
    expected_ci: str
    notes: str


def _git_output(args: list[str]) -> str:
    proc = subprocess.run(
        ["git", *args],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=True,
    )
    return proc.stdout


def _git_show(ref: str, path: str) -> str:
    return _git_output(["show", f"{ref}:{path}"])


def _git_show_optional(ref: str, path: str) -> str | None:
    proc = subprocess.run(
        ["git", "show", f"{ref}:{path}"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return None
    return proc.stdout


def collect_bevy_features_from_manifests(manifests: list[dict[str, Any]]) -> set[str]:
    """Return every Bevy feature flag referenced across the provided manifests."""
    features: set[str] = set()
    for manifest in manifests:
        for sec in _DEP_SECTIONS:
            spec = manifest.get(sec, {}).get("bevy")
            if isinstance(spec, dict):
                features.update(spec.get("features", []))
        for target_cfg in manifest.get("target", {}).values():
            if not isinstance(target_cfg, dict):
                continue
            for sec in _DEP_SECTIONS:
                spec = target_cfg.get(sec, {}).get("bevy")
                if isinstance(spec, dict):
                    features.update(spec.get("features", []))
        for feat_vals in manifest.get("features", {}).values():
            if not isinstance(feat_vals, list):
                continue
            for entry in feat_vals:
                if isinstance(entry, str) and entry.startswith("bevy/"):
                    features.add(entry[5:])
    return features


def extract_manifest_deps(
    manifest: dict[str, Any],
) -> tuple[dict[str, tuple[str, bool, list[str]]], dict[str, list[str]], list[tuple[str, str]]]:
    """Extract normalized dependencies from a parsed Cargo.toml manifest.

    Returns:
      - deps: mapping ``pkg_name -> (section, optional, bevy_features_if_bevy)``
        (if a dep appears in multiple sections, prefers ``dependencies`` over
        ``build-dependencies`` over ``dev-dependencies`` and ORs non-optionality).
      - feat_bevy: mapping ``feature_name -> list[bevy_feature]`` from ``[features]``.
      - dev_feat_refs: list of ``(dep_pkg_name, feat_name)`` declared in ``dev-dependencies``.
    """
    rank = {"dependencies": 0, "build-dependencies": 1, "dev-dependencies": 2}
    deps: dict[str, tuple[str, bool, list[str]]] = {}
    dev_feat_refs: list[tuple[str, str]] = []

    def record(table: dict[str, Any], sec: str) -> None:
        for key, spec in table.items():
            if not isinstance(key, str):
                continue
            if isinstance(spec, dict):
                pkg_name = spec.get("package", key)
                optional = bool(spec.get("optional", False))
                feats = list(spec.get("features", []))
            else:
                pkg_name = key
                optional = False
                feats = []
            if sec == "dev-dependencies":
                for feat in feats:
                    dev_feat_refs.append((pkg_name, feat))
            prev = deps.get(pkg_name)
            if prev is None:
                deps[pkg_name] = (sec, optional, feats)
            else:
                prev_sec, prev_opt, prev_feats = prev
                chosen_sec = sec if rank[sec] < rank[prev_sec] else prev_sec
                merged_opt = optional if rank[sec] < rank[prev_sec] else (
                    prev_opt and optional if sec == prev_sec else prev_opt
                )
                merged_feats = sorted(set(prev_feats) | set(feats))
                deps[pkg_name] = (chosen_sec, merged_opt, merged_feats)

    for sec in _DEP_SECTIONS:
        table = manifest.get(sec)
        if isinstance(table, dict):
            record(table, sec)
    targets = manifest.get("target")
    if isinstance(targets, dict):
        for target_cfg in targets.values():
            if not isinstance(target_cfg, dict):
                continue
            for sec in _DEP_SECTIONS:
                table = target_cfg.get(sec)
                if isinstance(table, dict):
                    record(table, sec)

    feat_bevy: dict[str, list[str]] = {}
    features_table = manifest.get("features")
    if isinstance(features_table, dict):
        for feat_name, entries in features_table.items():
            if not isinstance(entries, list):
                continue
            b_feats = [e[5:] for e in entries if isinstance(e, str) and e.startswith("bevy/")]
            if b_feats:
                feat_bevy[feat_name] = sorted(set(b_feats))

    return deps, feat_bevy, dev_feat_refs


def diff_cargo_lock_external(
    base_lock: dict[str, Any],
    head_lock: dict[str, Any],
) -> dict[str, Any]:
    """Partition external Cargo.lock deltas into added, removed, and version-changed names."""
    base_by_name: dict[str, set[str]] = {}
    head_by_name: dict[str, set[str]] = {}
    for pkg in base_lock.get("package", []):
        if pkg.get("source"):
            base_by_name.setdefault(pkg["name"], set()).add(pkg["version"])
    for pkg in head_lock.get("package", []):
        if pkg.get("source"):
            head_by_name.setdefault(pkg["name"], set()).add(pkg["version"])

    added = {n: sorted(head_by_name[n]) for n in sorted(set(head_by_name) - set(base_by_name))}
    removed = {n: sorted(base_by_name[n]) for n in sorted(set(base_by_name) - set(head_by_name))}
    version_changed = {
        n: {"base": sorted(base_by_name[n]), "head": sorted(head_by_name[n])}
        for n in sorted(set(base_by_name) & set(head_by_name))
        if base_by_name[n] != head_by_name[n]
    }
    return {
        "base_external_names": len(base_by_name),
        "head_external_names": len(head_by_name),
        "added_names": added,
        "removed_names": removed,
        "version_changed_names": version_changed,
    }


def classify_new_crates(
    *,
    added_manifests: dict[str, tuple[str, dict[str, Any]]],
    existing_manifests: dict[str, dict[str, Any]],
    base_bevy_features: set[str],
    base_external_names: set[str],
    all_local_names: set[str],
    forbid_unsafe_map: dict[str, bool],
) -> list[CrateClassification]:
    """Classify every unlanded crate against origin/main external lockfile rules."""
    added_names = set(added_manifests.keys())

    # First pass: direct triggers per crate.
    raw_info: dict[str, dict[str, Any]] = {}
    direct_trigger_crates: set[str] = set()
    for name in sorted(added_names):
        path, manifest = added_manifests[name]
        deps, feat_bevy, dev_feat_refs = extract_manifest_deps(manifest)
        default_feats = set(manifest.get("features", {}).get("default", []))

        new_non_bevy_ext: list[str] = []
        new_bevy_uncond: set[str] = set()
        new_bevy_opt: set[str] = set()
        new_bevy_dev: set[str] = set()
        unlanded_int_runtime: list[str] = []
        unlanded_int_dev: list[str] = []
        dev_dep_ext_feats: list[str] = []

        for dep_name, (sec, optional, feats) in sorted(deps.items()):
            if dep_name == "bevy":
                new_f = set(feats) - base_bevy_features
                if sec == "dev-dependencies":
                    new_bevy_dev |= new_f
                elif optional:
                    new_bevy_opt |= new_f
                else:
                    new_bevy_uncond |= new_f
                continue

            if dep_name in all_local_names:
                if dep_name in added_names:
                    if sec == "dev-dependencies":
                        unlanded_int_dev.append(dep_name)
                    else:
                        unlanded_int_runtime.append(dep_name)
                continue

            if dep_name not in base_external_names:
                new_non_bevy_ext.append(dep_name)

        for feat_name, b_feats in sorted(feat_bevy.items()):
            new_f = set(b_feats) - base_bevy_features
            if not new_f:
                continue
            if feat_name in default_feats:
                new_bevy_uncond |= new_f
            else:
                new_bevy_opt |= new_f

        # Check dev-dependencies referencing existing crates with feature flags
        # that introduce new Bevy features on HEAD (e.g., `3d-pbr`).
        for dep_name, feat_name in sorted(set(dev_feat_refs)):
            target_manifest = existing_manifests.get(dep_name)
            if not target_manifest:
                continue
            fvals = target_manifest.get("features", {}).get(feat_name, [])
            if not isinstance(fvals, list):
                continue
            for fv in fvals:
                if isinstance(fv, str) and fv.startswith("bevy/"):
                    bf = fv[5:]
                    if bf not in base_bevy_features:
                        dev_dep_ext_feats.append(f"{dep_name}/{feat_name}->bevy/{bf}")

        all_new_bevy = new_bevy_uncond | new_bevy_opt | new_bevy_dev
        is_direct_ext_trigger = bool(new_non_bevy_ext) or bool(
            all_new_bevy & LOCKFILE_EXTERNAL_TRIGGER_FEATURES
        ) or bool(
            # Any unknown future Bevy feature fails closed to external trigger.
            all_new_bevy - VERIFY_LOCKED_BEVY_FEATURES
        )
        if is_direct_ext_trigger:
            direct_trigger_crates.add(name)

        raw_info[name] = {
            "path": path,
            "deps": deps,
            "new_non_bevy_ext": tuple(sorted(new_non_bevy_ext)),
            "new_bevy_uncond": tuple(sorted(new_bevy_uncond)),
            "new_bevy_opt": tuple(sorted(new_bevy_opt)),
            "new_bevy_dev": tuple(sorted(new_bevy_dev)),
            "unlanded_int_runtime": tuple(sorted(unlanded_int_runtime)),
            "unlanded_int_dev": tuple(sorted(unlanded_int_dev)),
            "dev_dep_ext_feats": tuple(sorted(set(dev_dep_ext_feats))),
            "all_new_bevy": all_new_bevy,
            "is_direct_ext_trigger": is_direct_ext_trigger,
        }

    def has_transitive_trigger_runtime(start: str) -> bool:
        visited: set[str] = set()
        stack = list(raw_info[start]["unlanded_int_runtime"])
        while stack:
            cur = stack.pop()
            if cur in visited:
                continue
            visited.add(cur)
            if cur in direct_trigger_crates:
                return True
            if cur in raw_info:
                stack.extend(raw_info[cur]["unlanded_int_runtime"])
        return False

    results: list[CrateClassification] = []
    for name in sorted(added_names):
        info = raw_info[name]
        cohort = "g98_g99" if name in G98_G99_CRATES else "original_14"
        all_new_bevy: set[str] = info["all_new_bevy"]
        notes_parts: list[str] = []

        if info["is_direct_ext_trigger"]:
            cls = "external_lockfile_trigger"
            triggers = sorted(all_new_bevy - VERIFY_LOCKED_BEVY_FEATURES)
            if info["new_non_bevy_ext"]:
                notes_parts.append(f"new external deps: {', '.join(info['new_non_bevy_ext'])}")
            if triggers:
                notes_parts.append(f"new Bevy lockfile features: {', '.join(triggers)}")
            if info["new_bevy_opt"] and not info["new_bevy_uncond"]:
                notes_parts.append("optional feature still resolved in workspace Cargo.lock")
        elif has_transitive_trigger_runtime(name):
            cls = "blocked_by_unlanded_trigger"
            notes_parts.append(
                "clean manifest directly, but runtime-depends on unlanded trigger crate(s): "
                + ", ".join(info["unlanded_int_runtime"])
            )
            if info["dev_dep_ext_feats"]:
                notes_parts.append(
                    "dev-dep feature gate required: " + ", ".join(info["dev_dep_ext_feats"])
                )
        elif all_new_bevy:
            cls = "fast_lane_verify_locked"
            notes_parts.append(
                "no brand-new external package names; verify --locked for: "
                + ", ".join(sorted(all_new_bevy))
            )
        elif info["unlanded_int_runtime"] or info["unlanded_int_dev"]:
            cls = "fast_lane_chained"
            if info["unlanded_int_runtime"]:
                notes_parts.append(
                    "depends on unlanded fast-lane crate(s): "
                    + ", ".join(info["unlanded_int_runtime"])
                )
            if info["unlanded_int_dev"]:
                notes_parts.append(
                    "dev-dep on unlanded crate(s) (gate/omit for fast-lane): "
                    + ", ".join(info["unlanded_int_dev"])
                )
        else:
            cls = "fast_lane_leaf"
            notes_parts.append("zero new external deps, zero new Bevy features, leaf crate")

        batch_id = assign_batch_id(name, info, cls)
        results.append(
            CrateClassification(
                name=name,
                path=info["path"],
                cohort=cohort,
                classification=cls,
                new_non_bevy_external_deps=info["new_non_bevy_ext"],
                new_bevy_features_uncond=info["new_bevy_uncond"],
                new_bevy_features_optional=info["new_bevy_opt"],
                new_bevy_features_dev=info["new_bevy_dev"],
                unlanded_internal_runtime_deps=info["unlanded_int_runtime"],
                unlanded_internal_dev_deps=info["unlanded_int_dev"],
                dev_dep_external_features=info["dev_dep_ext_feats"],
                forbid_unsafe=forbid_unsafe_map.get(name, False),
                batch_id=batch_id,
                notes="; ".join(notes_parts),
            )
        )
    return results


def assign_batch_id(name: str, info: dict[str, Any], cls: str) -> str:
    """Assign each crate to its ordered PR #144..#152 landing batch."""
    if cls == "fast_lane_leaf":
        return "PR-144"
    if cls == "fast_lane_chained":
        if name in G98_G99_CRATES:
            return "PR-144"
        return "PR-145"
    if cls == "fast_lane_verify_locked":
        return "PR-147"
    if cls == "blocked_by_unlanded_trigger":
        if name == "ef-wasm-web-client":
            return "PR-150"
        return "PR-149"

    feats: set[str] = info["all_new_bevy"]
    if "bevy_feathers" in feats or "bevy_ui_widgets" in feats:
        return "PR-148"
    if "bevy_audio" in feats or "wav" in feats:
        return "PR-150"
    if "bevy_pbr" in feats or "bevy_solari" in feats or "zstd_rust" in feats or "bevy_gltf" in feats or "bevy_animation" in feats:
        return "PR-151"
    if "webgpu" in feats or "webgl2" in feats or "android-game-activity" in feats:
        return "PR-152"
    return "PR-152"


def build_landing_batches(classifications: list[CrateClassification]) -> list[LandingBatch]:
    """Assemble ordered PR #144..#152 landing batches from classified crates."""
    by_batch: dict[str, list[CrateClassification]] = {}
    for item in classifications:
        by_batch.setdefault(item.batch_id, []).append(item)

    batch_specs: list[tuple[str, str, str, str, str, str]] = [
        (
            "PR-144",
            "PR #144",
            "fast_lane",
            "G98/G99 zero-churn leaf and chained crates",
            "targeted -p <crates> -p ef-boundaries (zero external Cargo.lock churn)",
            "Land ef-hoyo-model-catalog before ef-hoyo-import (or together). All 5 crates have #![forbid(unsafe_code)].",
        ),
        (
            "PR-145",
            "PR #145",
            "fast_lane",
            "Headless G61-G62 smart-bots and oracle synthesizer",
            "targeted -p <crates> -p ef-boundaries (zero external Cargo.lock churn)",
            "Omit or gate dev-deps on ef-interactive-tutorial-flow (PR #147) and ef-card-art-audio-pipeline (PR #150) until those batches land.",
        ),
        (
            "PR-146",
            "PR #146",
            "fast_lane",
            "Formal ratchets, non-ci_scope tooling, and pure-ASCII docs",
            "lightweight + docs_only (keep origin/main scripts/ci_scope.py intact!)",
            "DO NOT overwrite origin/main scripts/ci_scope.py, test_ci_scope.py, ci_timings.py, or test_ci_timings.py with stale HEAD copies.",
        ),
        (
            "PR-147",
            "PR #147",
            "verify_locked",
            "bevy_gizmos UX overlays (tutorial flow & targeting arrows)",
            "targeted -p if cargo metadata --offline --locked keeps external Cargo.lock unchanged",
            "Subcrate bevy_gizmos is already in origin/main Cargo.lock; confirm zero external lockfile diff on a clean origin/main branch.",
        ),
        (
            "PR-148",
            "PR #148",
            "external_lockfile",
            "External-lockfile batch A: bevy_feathers + bevy_ui_widgets UI wave",
            "full --workspace (external Cargo.lock churn expected)",
            "Adds bevy_feathers, bevy_scene, bevy_scene_macros, bevy_ui_widgets. Also enables feathers/ui_widgets on existing HUD crates.",
        ),
        (
            "PR-149",
            "PR #149",
            "fast_lane",
            "Replicon commander sync, ECS rules plugin, and WS gateway",
            "targeted -p (no additional external Cargo.lock churn post-PR #148)",
            "Gate or defer ef-bevy-rules-ecs dev-dep ef-bevy-table-3d/3d-pbr until PR #151.",
        ),
        (
            "PR-150",
            "PR #150",
            "external_lockfile",
            "External-lockfile batch B: bevy_audio + wav & ef-wasm-web-client",
            "full --workspace (external Cargo.lock churn expected)",
            "Adds 16 audio external crates (rodio, cpal, alsa, coreaudio-rs, etc.) and lands ef-wasm-web-client once all 4 deps are present.",
        ),
        (
            "PR-151",
            "PR #151",
            "external_lockfile",
            "External-lockfile batch C: 3D PBR, GLTF, animation, Solari, and zstd_rust",
            "full --workspace (external Cargo.lock churn expected)",
            "Lands bevy-wesl-hosiery plus existing bevy_pbr/bevy_gltf/bevy_animation/bevy_solari/zstd_rust/meshlet crates including ef-vrm-summon-rig-bridge.",
        ),
        (
            "PR-152",
            "PR #152",
            "external_lockfile",
            "External-lockfile batch D: Web/mobile runner & unified desktop/MCP shell",
            "full --workspace (external Cargo.lock churn expected)",
            "Lands ef-bevy-web-app (webgpu, webgl2, android-game-activity, custom_cursor) and unified wiring in ef-arena-bevy-gui, ef-game-app, ef-engine-mcp.",
        ),
    ]

    batches: list[LandingBatch] = []
    for bid, pr_label, lane, title, expected_ci, notes in batch_specs:
        items = by_batch.get(bid, [])
        crates = tuple(sorted(item.name for item in items))
        triggers = tuple(
            sorted(
                {
                    f
                    for item in items
                    for f in (
                        *item.new_bevy_features_uncond,
                        *item.new_bevy_features_optional,
                        *item.new_bevy_features_dev,
                    )
                }
            )
        )
        batches.append(
            LandingBatch(
                batch_id=bid,
                pr_label=pr_label,
                lane=lane,
                title=title,
                crates=crates,
                bevy_feature_triggers=triggers,
                expected_ci=expected_ci,
                notes=notes,
            )
        )
    return batches


def _run_base_ci_scope_analyzers(
    base_ref: str,
    head_ref: str,
) -> dict[str, Any]:
    base_script = _git_show_optional(base_ref, "scripts/ci_scope.py")
    head_script = _git_show_optional(head_ref, "scripts/ci_scope.py")
    if base_script is None:
        return {"available": False, "error": f"missing scripts/ci_scope.py at {base_ref}"}

    has_base_toml = "def analyze_cargo_toml_change(" in base_script
    has_base_lock = "def analyze_cargo_lock_change(" in base_script
    has_head_toml = bool(head_script and "def analyze_cargo_toml_change(" in head_script)
    has_head_lock = bool(head_script and "def analyze_cargo_lock_change(" in head_script)

    result: dict[str, Any] = {
        "available": True,
        "base_has_lockfile_fast_lane": has_base_toml and has_base_lock,
        "head_has_lockfile_fast_lane": has_head_toml and has_head_lock,
        "head_regression_risk": (has_base_toml and has_base_lock) and not (has_head_toml and has_head_lock),
        "protected_ci_files_differing": [],
    }

    for rel in _CI_SCOPE_REGRESSION_FILES:
        b = _git_show_optional(base_ref, rel)
        h = _git_show_optional(head_ref, rel)
        if b != h:
            result["protected_ci_files_differing"].append(rel)

    if has_base_toml and has_base_lock:
        mod = types.ModuleType("base_ci_scope")
        exec(compile(base_script, f"{base_ref}:scripts/ci_scope.py", "exec"), mod.__dict__)
        ok_toml, dirs_toml = mod.analyze_cargo_toml_change(
            _git_show(base_ref, "Cargo.toml"),
            _git_show(head_ref, "Cargo.toml"),
        )
        ok_lock, pkgs_lock = mod.analyze_cargo_lock_change(
            _git_show(base_ref, "Cargo.lock"),
            _git_show(head_ref, "Cargo.lock"),
        )
        result["analyze_cargo_toml_change"] = {
            "ok": ok_toml,
            "affected_dir_count": len(dirs_toml),
            "affected_dirs": sorted(dirs_toml),
        }
        result["analyze_cargo_lock_change"] = {
            "ok": ok_lock,
            "changed_local_pkg_count": len(pkgs_lock),
            "changed_local_pkgs": sorted(pkgs_lock),
        }
    return result


def audit_refs(base_ref: str, head_ref: str) -> dict[str, Any]:
    """Run the complete deterministic audit comparing ``base_ref`` and ``head_ref``."""
    base_sha = _git_output(["rev-parse", "--short=7", base_ref]).strip()
    head_sha = _git_output(["rev-parse", "--short=7", head_ref]).strip()
    merge_base_sha = _git_output(["merge-base", base_ref, head_ref]).strip()[:7]

    two_dot_files = [
        line for line in _git_output(["diff", "--name-only", f"{base_ref}..{head_ref}"]).splitlines() if line
    ]
    three_dot_files = [
        line for line in _git_output(["diff", "--name-only", f"{base_ref}...{head_ref}"]).splitlines() if line
    ]

    base_root_toml = tomllib.loads(_git_show(base_ref, "Cargo.toml"))
    head_root_toml = tomllib.loads(_git_show(head_ref, "Cargo.toml"))
    base_members = set(base_root_toml.get("workspace", {}).get("members", []))
    head_members = set(head_root_toml.get("workspace", {}).get("members", []))
    added_members = sorted(head_members - base_members)
    removed_members = sorted(base_members - head_members)

    base_lock = tomllib.loads(_git_show(base_ref, "Cargo.lock"))
    head_lock = tomllib.loads(_git_show(head_ref, "Cargo.lock"))
    base_external_names = {p["name"] for p in base_lock.get("package", []) if p.get("source")}
    head_local_names = {p["name"] for p in head_lock.get("package", []) if not p.get("source")}
    lock_diff = diff_cargo_lock_external(base_lock, head_lock)

    # Collect base Bevy features from all base crate manifests.
    base_crate_tomls = [
        f
        for f in _git_output(["ls-tree", "-r", "--name-only", base_ref, "crates"]).splitlines()
        if f.count("/") == 2 and f.endswith("/Cargo.toml")
    ]
    base_manifests = [tomllib.loads(_git_show(base_ref, f)) for f in base_crate_tomls]
    base_bevy_features = collect_bevy_features_from_manifests(base_manifests)

    # Collect head manifests for added and existing crates.
    added_manifests: dict[str, tuple[str, dict[str, Any]]] = {}
    forbid_unsafe_map: dict[str, bool] = {}
    for member in added_members:
        m = tomllib.loads(_git_show(head_ref, f"{member}/Cargo.toml"))
        pkg_name = m["package"]["name"]
        added_manifests[pkg_name] = (member, m)
        lib_src = _git_show_optional(head_ref, f"{member}/src/lib.rs")
        forbid_unsafe_map[pkg_name] = bool(lib_src and "#![forbid(unsafe_code)]" in lib_src)

    head_crate_tomls = [
        f
        for f in _git_output(["ls-tree", "-r", "--name-only", head_ref, "crates"]).splitlines()
        if f.count("/") == 2 and f.endswith("/Cargo.toml")
    ]
    existing_manifests: dict[str, dict[str, Any]] = {}
    added_member_set = set(added_members)
    for f in head_crate_tomls:
        member = "/".join(f.split("/")[:2])
        if member in added_member_set:
            continue
        m = tomllib.loads(_git_show(head_ref, f))
        existing_manifests[m["package"]["name"]] = m

    # Audit modified existing crates and their Cargo.toml deltas.
    raw_crate_diff = _git_output(["diff", "--name-status", f"{base_ref}..{head_ref}", "--", "crates/"]).splitlines()
    added_dirs = {m.split("/", 1)[1] for m in added_members}
    modified_existing_crates: set[str] = set()
    for line in raw_crate_diff:
        if "\t" not in line:
            continue
        _, path = line.split("\t", 1)
        parts = path.split("/")
        if len(parts) >= 2 and parts[1] not in added_dirs:
            modified_existing_crates.add(parts[1])

    raw_ct_diff = _git_output(["diff", "--name-status", f"{base_ref}..{head_ref}", "--", "crates/*/Cargo.toml"]).splitlines()
    modified_cargo_tomls: list[str] = []
    modified_with_new_bevy: list[dict[str, Any]] = []
    modified_with_new_non_bevy_ext: list[dict[str, Any]] = []
    for line in sorted(raw_ct_diff):
        if not line.startswith("M\t"):
            continue
        path = line.split("\t", 1)[1]
        modified_cargo_tomls.append(path)
        manifest = tomllib.loads(_git_show(head_ref, path))
        pkg_name = manifest["package"]["name"]
        deps, feat_bevy, _ = extract_manifest_deps(manifest)
        new_bevy: set[str] = set()
        new_ext: list[str] = []
        for dep_name, (_, _, feats) in deps.items():
            if dep_name == "bevy":
                new_bevy |= set(feats) - base_bevy_features
            elif dep_name not in head_local_names and dep_name not in base_external_names:
                new_ext.append(dep_name)
        for b_feats in feat_bevy.values():
            new_bevy |= set(b_feats) - base_bevy_features
        if new_bevy:
            modified_with_new_bevy.append({"crate": pkg_name, "new_bevy_features": sorted(new_bevy)})
        if new_ext:
            modified_with_new_non_bevy_ext.append({"crate": pkg_name, "new_external_deps": sorted(new_ext)})

    classifications = classify_new_crates(
        added_manifests=added_manifests,
        existing_manifests=existing_manifests,
        base_bevy_features=base_bevy_features,
        base_external_names=base_external_names,
        all_local_names=head_local_names,
        forbid_unsafe_map=forbid_unsafe_map,
    )
    batches = build_landing_batches(classifications)

    class_counts: dict[str, int] = {}
    cohort_counts: dict[str, int] = {}
    for item in classifications:
        class_counts[item.classification] = class_counts.get(item.classification, 0) + 1
        cohort_counts[item.cohort] = cohort_counts.get(item.cohort, 0) + 1

    zero_churn_direct = (
        class_counts.get("fast_lane_leaf", 0)
        + class_counts.get("fast_lane_chained", 0)
    )
    verify_locked = class_counts.get("fast_lane_verify_locked", 0)
    external_trigger = class_counts.get("external_lockfile_trigger", 0)
    blocked_by_trigger = class_counts.get("blocked_by_unlanded_trigger", 0)

    ci_scope_status = _run_base_ci_scope_analyzers(base_ref, head_ref)

    return {
        "base_ref": base_ref,
        "base_sha": base_sha,
        "head_ref": head_ref,
        "head_sha": head_sha,
        "merge_base_sha": merge_base_sha,
        "diff_file_counts": {
            "two_dot_direct_tree": len(two_dot_files),
            "three_dot_merge_base": len(three_dot_files),
        },
        "workspace_members": {
            "base": len(base_members),
            "head": len(head_members),
            "added": len(added_members),
            "removed": len(removed_members),
        },
        "base_bevy_feature_count": len(base_bevy_features),
        "base_bevy_features": sorted(base_bevy_features),
        "cargo_lock_external": {
            "base_external_names": lock_diff["base_external_names"],
            "head_external_names": lock_diff["head_external_names"],
            "added_count": len(lock_diff["added_names"]),
            "removed_count": len(lock_diff["removed_names"]),
            "version_changed_count": len(lock_diff["version_changed_names"]),
            "added_names": lock_diff["added_names"],
            "removed_names": lock_diff["removed_names"],
            "version_changed_names": lock_diff["version_changed_names"],
        },
        "ci_scope_audit": ci_scope_status,
        "added_crate_counts": {
            "total": len(classifications),
            "cohorts": cohort_counts,
            "by_classification": class_counts,
            "zero_churn_fast_lane": zero_churn_direct,
            "verify_locked_bevy_gizmos": verify_locked,
            "external_lockfile_trigger": external_trigger,
            "blocked_by_unlanded_trigger": blocked_by_trigger,
        },
        "modified_existing_crates": {
            "total_modified_crate_dirs": len(modified_existing_crates),
            "modified_cargo_toml_count": len(modified_cargo_tomls),
            "modified_with_new_bevy_features_count": len(modified_with_new_bevy),
            "modified_with_new_non_bevy_ext_count": len(modified_with_new_non_bevy_ext),
            "modified_with_new_bevy_features": modified_with_new_bevy,
            "modified_with_new_non_bevy_ext": modified_with_new_non_bevy_ext,
        },
        "added_crates": [asdict(c) for c in classifications],
        "landing_batches": [asdict(b) for b in batches],
    }


def _print_human_report(report: dict[str, Any]) -> None:
    print(
        f"Main landing audit: {report['base_ref']} ({report['base_sha']}) "
        f".. {report['head_ref']} ({report['head_sha']}) "
        f"[merge-base {report['merge_base_sha']}]"
    )
    dfc = report["diff_file_counts"]
    print(
        f"Diff files: two-dot={dfc['two_dot_direct_tree']}, "
        f"three-dot={dfc['three_dot_merge_base']}"
    )
    wm = report["workspace_members"]
    print(
        f"Workspace members: base={wm['base']}, head={wm['head']}, "
        f"added={wm['added']}, removed={wm['removed']}"
    )
    cl = report["cargo_lock_external"]
    print(
        f"Cargo.lock external names: base={cl['base_external_names']}, "
        f"head={cl['head_external_names']}, +{cl['added_count']} added, "
        f"-{cl['removed_count']} removed, ~{cl['version_changed_count']} version-changed"
    )
    cs = report["ci_scope_audit"]
    if cs.get("available"):
        t_ok = cs.get("analyze_cargo_toml_change", {}).get("ok")
        l_ok = cs.get("analyze_cargo_lock_change", {}).get("ok")
        print(
            f"ci_scope.py (base): toml_fast_lane={t_ok}, lock_fast_lane={l_ok}, "
            f"head_regression_risk={cs['head_regression_risk']}"
        )
    ac = report["added_crate_counts"]
    print(
        f"Added crates ({ac['total']}): "
        f"zero_churn_fast_lane={ac['zero_churn_fast_lane']}, "
        f"verify_locked={ac['verify_locked_bevy_gizmos']}, "
        f"external_lockfile_trigger={ac['external_lockfile_trigger']}, "
        f"blocked_by_unlanded_trigger={ac['blocked_by_unlanded_trigger']}"
    )
    mc = report["modified_existing_crates"]
    print(
        f"Modified existing crates: {mc['total_modified_crate_dirs']} dirs, "
        f"{mc['modified_cargo_toml_count']} Cargo.toml edits, "
        f"{mc['modified_with_new_bevy_features_count']} add new Bevy features, "
        f"{mc['modified_with_new_non_bevy_ext_count']} add new non-Bevy external deps"
    )
    print("\nAdded crate classification:")
    for item in report["added_crates"]:
        print(
            f"  - [{item['batch_id']}] {item['name']:32s} "
            f"({item['cohort']:11s}) {item['classification']}"
        )
    print("\nOrdered landing batches:")
    for b in report["landing_batches"]:
        trig = ", ".join(b["bevy_feature_triggers"]) or "none"
        crates = ", ".join(b["crates"]) or "(docs/formal/tooling)"
        print(f"  - {b['pr_label']} [{b['lane']}] {b['title']}")
        print(f"      crates: {crates}")
        print(f"      triggers: {trig}")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="audit_main_landing_batches.py",
        description="Classify unlanded crates against origin/main ci_scope.py external Cargo.lock rules.",
    )
    parser.add_argument(
        "--base",
        default="origin/main",
        help="Protected base git ref (default: origin/main).",
    )
    parser.add_argument(
        "--head",
        default="HEAD",
        help="Candidate head git ref (default: HEAD).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON output.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    report = audit_refs(args.base, args.head)
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True))
    else:
        _print_human_report(report)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
