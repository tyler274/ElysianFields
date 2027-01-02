#!/usr/bin/env python3
"""Read-only workspace DRY and subcrate architecture audit for Elysian Fields.

Scans `Cargo.toml` and `crates/` using only the Python standard library.
Reports:
- Total workspace crate count and domain-prefix grouping with LOC/file totals.
- Merge-candidate crates (< 400 Rust LOC or single-file with <= 1 internal dependent).
- Exact duplicate pattern occurrences across Rust sources (hand-rolled math structs,
  fnv1a, sha256, SplitMix64/XorShift, encode_wav, DecklistVisibility).
- External dependencies declared directly in subcrate manifests instead of
  `{ workspace = true }`.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tomllib
from collections import defaultdict
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

SKIP_DIRS = frozenset({"target", ".git", "__pycache__", "node_modules"})

DOMAIN_RULES: tuple[tuple[str, tuple[str, ...]], ...] = (
    ("bevy-*", ("bevy-",)),
    ("avian-*", ("avian-",)),
    ("m1-*", ("m1-",)),
    ("elysian-*", ("elysian-",)),
    ("ef-mtg", ("ef-mtg-",)),
    ("ef-commander", ("ef-commander-",)),
    ("ef-arena", ("ef-arena-",)),
    ("ef-hsr", ("ef-hsr-", "ef-hsrmd-", "ef-hoyo-")),
    ("ef-gpu", ("ef-gpu-", "ef-render-", "ef-shader-", "ef-neural-", "ef-virtual-", "ef-solari-")),
    (
        "ef-audio-voice",
        ("ef-audio-", "ef-spatial-audio-", "ef-voice-", "ef-stem-mixer-", "ef-wiki-voice-", "ef-audiobook-"),
    ),
    (
        "ef-card-deck",
        ("ef-card-", "ef-deck", "ef-scryfall-", "ef-oracle-", "ef-rich-card-", "ef-mechanic-", "ef-mulligan-", "ef-sideboard-", "ef-procedural-card-"),
    ),
    (
        "ef-tabletop-ux",
        ("ef-tabletop-", "ef-table-", "ef-combat-", "ef-turn-phase-", "ef-draft-sealed-", "ef-stack-trigger-", "ef-targeting-", "ef-mana-autotapper-", "ef-cosmetics-", "ef-live-match-", "ef-match-stats-", "ef-quests-"),
    ),
    (
        "ef-roguelike-story",
        ("ef-roguelike-", "ef-currency-wars", "ef-divergent-", "ef-pvpve-", "ef-raccoon-", "ef-story-", "ef-campaign-", "ef-meta-progression", "ef-tutorial-", "ef-interactive-"),
    ),
    (
        "ef-net-server",
        ("ef-net-", "ef-ws-", "ef-multiplayer-", "ef-replicon-", "ef-live-"),
    ),
    (
        "ef-asset-3d-vfx",
        ("ef-asset-", "ef-vfx-", "ef-vrm-", "ef-stage3d-", "ef-rig-", "ef-cloth-", "ef-holo-", "ef-lapidary-", "ef-gemology-", "ef-scene-", "ef-lfs-"),
    ),
    (
        "ef-verify-qa-diff",
        ("ef-diff-", "ef-qa-", "ef-formal-", "ef-loom-", "ef-ecs-verifier", "ef-purple-team-", "ef-perf-bench-", "ef-crossplatform-perf-", "ef-board-clarity-", "ef-harness", "ef-boundaries"),
    ),
    (
        "ef-clinic-platform",
        (
            "ef-clinic-",
            "ef-clinical-",
            "ef-connected-care",
            "ef-encoder",
            "ef-patient-",
            "ef-mobile-",
            "ef-extension",
            "ef-public-site",
            "ef-migration-",
            "ef-pgwire",
            "ef-ui-catalog",
            "ef-core",
        ),
    ),
)

DUPLICATE_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("math_struct", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?struct\s+(?:Vec2|Vec3|Vec4|Mat3|Mat4|Quat)\b")),
    ("fnv1a_fn", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?fn\s+fnv1a\w*")),
    ("sha256_fn", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?(?:const\s+)?fn\s+sha256\w*")),
    ("splitmix64_struct", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?struct\s+SplitMix64\b")),
    ("xorshift_struct", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?struct\s+XorShift\w*")),
    ("encode_wav_fn", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?fn\s+encode_wav\w*")),
    ("decklist_visibility_enum", re.compile(r"\b(?:pub(?:\([^)]*\))?\s+)?enum\s+DecklistVisibility\w*")),
)

TINY_LOC_THRESHOLD = 400


@dataclass(frozen=True)
class CrateInfo:
    name: str
    path: str
    domain: str
    rs_files: int
    rs_loc: int
    internal_deps: int
    internal_dependents: int
    merge_candidate: bool
    merge_reasons: list[str]


@dataclass(frozen=True)
class PatternHit:
    pattern: str
    file: str
    line: int
    snippet: str


@dataclass(frozen=True)
class DirectExternalDep:
    crate: str
    manifest: str
    section: str
    dep_name: str
    spec: str
    in_workspace_deps: bool


def classify_domain(name: str) -> str:
    for domain, prefixes in DOMAIN_RULES:
        if any(name.startswith(prefix) for prefix in prefixes):
            return domain
    return "ef-other"


def extract_dep_entries(manifest: dict[str, Any]) -> list[tuple[str, str, Any]]:
    entries: list[tuple[str, str, Any]] = []
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        table = manifest.get(section)
        if isinstance(table, dict):
            for dep_name, spec in table.items():
                entries.append((section, dep_name, spec))
    target_table = manifest.get("target")
    if isinstance(target_table, dict):
        for target_cfg, sections in target_table.items():
            if not isinstance(sections, dict):
                continue
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                table = sections.get(section)
                if isinstance(table, dict):
                    for dep_name, spec in table.items():
                        entries.append((f"target.{target_cfg}.{section}", dep_name, spec))
    return entries


def format_dep_spec(spec: Any) -> str:
    if isinstance(spec, str):
        return spec
    if isinstance(spec, dict):
        parts = []
        for k in sorted(spec.keys()):
            parts.append(f"{k}={spec[k]!r}")
        return "{" + ", ".join(parts) + "}"
    return str(spec)


CANONICAL_OWNER_CRATES = frozenset({"ef-core"})
TEST_ATTR_RE = re.compile(r"#\[(?:tokio::)?test(?:\([^)]*\))?\]")
CFG_TEST_RE = re.compile(r"#\[cfg\(\s*test\s*\)\]")


def _compute_cfg_test_lines(lines: list[str]) -> set[int]:
    """Returns 1-based line numbers inside `#[cfg(test)] mod ... { ... }` blocks."""
    excluded: set[int] = set()
    i = 0
    while i < len(lines):
        if CFG_TEST_RE.search(lines[i]):
            # Look ahead past attributes/blank lines for `mod <name> {`.
            j = i + 1
            while j < len(lines) and (
                not lines[j].strip() or lines[j].strip().startswith("#[")
            ):
                j += 1
            if j < len(lines) and re.search(r"\bmod\s+\w+", lines[j]):
                depth = 0
                started = False
                k = j
                while k < len(lines):
                    line = lines[k]
                    if "{" in line:
                        depth += line.count("{")
                        started = True
                    if "}" in line:
                        depth -= line.count("}")
                    excluded.add(k + 1)
                    if started and depth <= 0:
                        i = k
                        break
                    k += 1
        i += 1
    return excluded


def _has_preceding_test_attr(lines: list[str], line_no: int) -> bool:
    """Returns True when a `#[test]` / `#[tokio::test]` attribute immediately precedes `line_no`."""
    idx = line_no - 2
    while idx >= 0:
        stripped = lines[idx].strip()
        if not stripped:
            idx -= 1
            continue
        if stripped.startswith("#["):
            if TEST_ATTR_RE.search(stripped):
                return True
            idx -= 1
            continue
        if stripped.startswith("//"):
            idx -= 1
            continue
        break
    return False


def scan_workspace(repo_root: Path) -> dict[str, Any]:
    root_manifest = tomllib.loads((repo_root / "Cargo.toml").read_text(encoding="utf-8"))
    members: list[str] = list(root_manifest.get("workspace", {}).get("members", []))
    ws_deps: dict[str, Any] = dict(root_manifest.get("workspace", {}).get("dependencies", {}))

    member_manifests: dict[str, tuple[str, dict[str, Any]]] = {}
    for rel_path in members:
        manifest_path = repo_root / rel_path / "Cargo.toml"
        data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        pkg_name = str(data["package"]["name"])
        member_manifests[pkg_name] = (rel_path, data)

    workspace_names = set(member_manifests.keys())
    internal_deps_map: dict[str, set[str]] = defaultdict(set)
    internal_dependents_map: dict[str, set[str]] = defaultdict(set)
    direct_external_deps: list[DirectExternalDep] = []

    for pkg_name, (rel_path, data) in sorted(member_manifests.items()):
        for section, dep_name, spec in extract_dep_entries(data):
            real_name = spec.get("package", dep_name) if isinstance(spec, dict) else dep_name
            is_path = isinstance(spec, dict) and "path" in spec
            is_ws = isinstance(spec, dict) and spec.get("workspace") is True
            if real_name in workspace_names:
                if real_name != pkg_name:
                    internal_deps_map[pkg_name].add(real_name)
                    internal_dependents_map[real_name].add(pkg_name)
            elif not is_ws and not is_path:
                direct_external_deps.append(
                    DirectExternalDep(
                        crate=pkg_name,
                        manifest=f"{rel_path}/Cargo.toml",
                        section=section,
                        dep_name=dep_name,
                        spec=format_dep_spec(spec),
                        in_workspace_deps=(real_name in ws_deps or dep_name in ws_deps),
                    )
                )

    crates: list[CrateInfo] = []
    pattern_hits: dict[str, list[PatternHit]] = {name: [] for name, _ in DUPLICATE_PATTERNS}

    for pkg_name, (rel_path, _data) in sorted(member_manifests.items()):
        crate_dir = repo_root / rel_path
        rs_files = 0
        rs_loc = 0
        for rs_path in sorted(crate_dir.rglob("*.rs")):
            if any(part in SKIP_DIRS for part in rs_path.relative_to(crate_dir).parts):
                continue
            rs_files += 1
            text = rs_path.read_text(encoding="utf-8", errors="ignore")
            rs_loc += text.count("\n") + (1 if text and not text.endswith("\n") else 0)
            rel_in_crate = rs_path.relative_to(crate_dir)
            if pkg_name in CANONICAL_OWNER_CRATES:
                continue
            if "tests" in rel_in_crate.parts or rs_path.name == "tests.rs":
                continue
            lines = text.splitlines()
            cfg_test_lines = _compute_cfg_test_lines(lines)
            rel_file = rs_path.relative_to(repo_root).as_posix()
            for pat_name, pat in DUPLICATE_PATTERNS:
                for match in pat.finditer(text):
                    line_no = text.count("\n", 0, match.start()) + 1
                    if line_no in cfg_test_lines or _has_preceding_test_attr(lines, line_no):
                        continue
                    snippet = match.group(0).strip()
                    pattern_hits[pat_name].append(
                        PatternHit(pattern=pat_name, file=rel_file, line=line_no, snippet=snippet)
                    )

        n_deps = len(internal_deps_map[pkg_name])
        n_dependents = len(internal_dependents_map[pkg_name])
        reasons: list[str] = []
        if rs_loc < TINY_LOC_THRESHOLD:
            reasons.append(f"loc<{TINY_LOC_THRESHOLD}")
        if rs_files == 1 and n_dependents <= 1:
            reasons.append("single-file-low-fanin")
        crates.append(
            CrateInfo(
                name=pkg_name,
                path=rel_path,
                domain=classify_domain(pkg_name),
                rs_files=rs_files,
                rs_loc=rs_loc,
                internal_deps=n_deps,
                internal_dependents=n_dependents,
                merge_candidate=bool(reasons),
                merge_reasons=reasons,
            )
        )

    domain_summary: dict[str, dict[str, Any]] = {}
    for c in crates:
        bucket = domain_summary.setdefault(
            c.domain,
            {"crates": 0, "rs_files": 0, "rs_loc": 0, "merge_candidates": 0},
        )
        bucket["crates"] += 1
        bucket["rs_files"] += c.rs_files
        bucket["rs_loc"] += c.rs_loc
        if c.merge_candidate:
            bucket["merge_candidates"] += 1

    ext_by_name: dict[str, dict[str, Any]] = {}
    for d in direct_external_deps:
        bucket = ext_by_name.setdefault(
            d.dep_name,
            {"count": 0, "in_workspace_deps": d.in_workspace_deps, "crates": []},
        )
        bucket["count"] += 1
        bucket["crates"].append(d.crate)

    return {
        "total_crates": len(crates),
        "total_rs_files": sum(c.rs_files for c in crates),
        "total_rs_loc": sum(c.rs_loc for c in crates),
        "merge_candidate_count": sum(1 for c in crates if c.merge_candidate),
        "tiny_loc_threshold": TINY_LOC_THRESHOLD,
        "domain_summary": dict(sorted(domain_summary.items(), key=lambda kv: (-kv[1]["crates"], kv[0]))),
        "duplicate_patterns": {
            name: {
                "count": len(hits),
                "unique_files": len({h.file for h in hits}),
                "hits": [asdict(h) for h in hits],
            }
            for name, hits in pattern_hits.items()
        },
        "direct_external_deps_count": len(direct_external_deps),
        "direct_external_deps_in_workspace_count": sum(
            1 for d in direct_external_deps if d.in_workspace_deps
        ),
        "direct_external_deps_by_name": dict(
            sorted(ext_by_name.items(), key=lambda kv: (-kv[1]["count"], kv[0]))
        ),
        "direct_external_deps": [asdict(d) for d in direct_external_deps],
        "crates": [asdict(c) for c in crates],
    }


def render_text(report: dict[str, Any]) -> str:
    lines: list[str] = []
    lines.append("=== Elysian Fields DRY & Subcrate Architecture Audit ===")
    lines.append(f"Total workspace crates : {report['total_crates']}")
    lines.append(f"Total Rust files       : {report['total_rs_files']}")
    lines.append(f"Total Rust LOC         : {report['total_rs_loc']}")
    lines.append(
        f"Merge candidates       : {report['merge_candidate_count']} "
        f"(loc < {report['tiny_loc_threshold']} or single-file with <= 1 internal dependent)"
    )
    lines.append("")
    lines.append("--- Domain Groups ---")
    lines.append(f"{'Domain':<22} {'Crates':>6} {'Files':>7} {'LOC':>10} {'MergeCand':>10}")
    for domain, stats in report["domain_summary"].items():
        lines.append(
            f"{domain:<22} {stats['crates']:>6} {stats['rs_files']:>7} "
            f"{stats['rs_loc']:>10} {stats['merge_candidates']:>10}"
        )

    lines.append("")
    lines.append("--- Duplicate Patterns ---")
    for name, info in report["duplicate_patterns"].items():
        lines.append(f"{name:<28} hits={info['count']:>4}  unique_files={info['unique_files']:>4}")
        for hit in info["hits"][:12]:
            lines.append(f"  - {hit['file']}:{hit['line']} ({hit['snippet']})")
        if info["count"] > 12:
            lines.append(f"  ... ({info['count'] - 12} more; use --json for full list)")

    lines.append("")
    lines.append(
        f"--- Direct External Deps (bypassing workspace=true): {report['direct_external_deps_count']} "
        f"({report['direct_external_deps_in_workspace_count']} already in [workspace.dependencies]) ---"
    )
    for dep_name, info in report["direct_external_deps_by_name"].items():
        flag = "[HOISTED]" if info["in_workspace_deps"] else "[NOT-HOISTED]"
        sample = ", ".join(sorted(set(info["crates"]))[:5])
        extra = "" if len(set(info["crates"])) <= 5 else f", +{len(set(info['crates'])) - 5} more"
        lines.append(f"  {dep_name:<22} x{info['count']:<3} {flag:<14} ({sample}{extra})")

    merge_candidates = [c for c in report["crates"] if c["merge_candidate"]]
    lines.append("")
    lines.append(f"--- Merge Candidates ({len(merge_candidates)}) ---")
    for c in sorted(merge_candidates, key=lambda item: (item["rs_loc"], item["name"]))[:30]:
        reasons = ",".join(c["merge_reasons"])
        lines.append(
            f"  {c['name']:<38} loc={c['rs_loc']:>4} files={c['rs_files']:>2} "
            f"deps={c['internal_deps']:>2} depby={c['internal_dependents']:>2} [{reasons}]"
        )
    if len(merge_candidates) > 30:
        lines.append(f"  ... ({len(merge_candidates) - 30} more; use --json for full list)")

    return "\n".join(lines)


def build_ratchet_payload(report: dict[str, Any]) -> dict[str, Any]:
    return {
        "schema_version": 1,
        "merge_candidate_count": int(report["merge_candidate_count"]),
        "direct_external_deps_count": int(report["direct_external_deps_count"]),
        "duplicate_patterns": {
            name: int(info["count"])
            for name, info in sorted(report["duplicate_patterns"].items())
        },
    }


def check_ratchet(report: dict[str, Any], baseline_path: Path) -> list[str]:
    errors: list[str] = []
    if not baseline_path.is_file():
        return [f"ratchet baseline missing: {baseline_path}"]
    try:
        baseline = json.loads(baseline_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return [f"failed to parse ratchet baseline {baseline_path}: {exc}"]
    if not isinstance(baseline, dict) or baseline.get("schema_version") != 1:
        return [f"invalid ratchet baseline schema in {baseline_path} (expected schema_version == 1)"]

    for key in ("merge_candidate_count", "direct_external_deps_count"):
        if key not in baseline or not isinstance(baseline[key], int):
            errors.append(f"ratchet baseline missing integer field: {key}")
            continue
        actual = int(report[key])
        limit = int(baseline[key])
        if actual > limit:
            errors.append(f"regression: {key}={actual} exceeds baseline={limit}")

    base_patterns = baseline.get("duplicate_patterns")
    if not isinstance(base_patterns, dict):
        errors.append("ratchet baseline missing object field: duplicate_patterns")
    else:
        for name, info in sorted(report["duplicate_patterns"].items()):
            if name not in base_patterns or not isinstance(base_patterns[name], int):
                errors.append(f"ratchet baseline missing integer pattern: {name}")
                continue
            actual = int(info["count"])
            limit = int(base_patterns[name])
            if actual > limit:
                errors.append(
                    f"regression: duplicate_patterns.{name}={actual} exceeds baseline={limit}"
                )
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description="Audit workspace crate structure and DRY duplication.")
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parents[1],
        help="Workspace root directory (defaults to repository root).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit full report as JSON to stdout.",
    )
    parser.add_argument(
        "--ratchet",
        type=Path,
        default=None,
        help="Path to JSON ratchet baseline (e.g. formal/dry-ratchet.json).",
    )
    parser.add_argument(
        "--fail-on-regression",
        action="store_true",
        help="Exit non-zero if any audited duplication or direct-dep count exceeds the ratchet baseline.",
    )
    parser.add_argument(
        "--write-ratchet",
        type=Path,
        default=None,
        help="Write the current audit counts as a schema_version=1 JSON ratchet baseline.",
    )
    args = parser.parse_args()

    report = scan_workspace(args.root.resolve())

    if args.write_ratchet is not None:
        payload = build_ratchet_payload(report)
        args.write_ratchet.parent.mkdir(parents=True, exist_ok=True)
        args.write_ratchet.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")

    ratchet_errors: list[str] = []
    if args.ratchet is not None:
        ratchet_errors = check_ratchet(report, args.ratchet)
    elif args.fail_on_regression:
        default_ratchet = args.root.resolve() / "formal" / "dry-ratchet.json"
        ratchet_errors = check_ratchet(report, default_ratchet)

    if args.json:
        output = dict(report)
        if args.ratchet is not None or args.fail_on_regression:
            output["ratchet_errors"] = ratchet_errors
        print(json.dumps(output, indent=2))
    else:
        print(render_text(report))
        if args.ratchet is not None or args.fail_on_regression:
            if ratchet_errors:
                print("")
                print("--- DRY Ratchet: FAIL ---")
                for err in ratchet_errors:
                    print(f"  ERROR: {err}")
            else:
                print("")
                print("--- DRY Ratchet: PASS ---")

    if args.fail_on_regression and ratchet_errors:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
