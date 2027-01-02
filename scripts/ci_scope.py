#!/usr/bin/env python3
"""Per-deployable, per-target CI scope classifier and result gate validator."""

from __future__ import annotations

import argparse
from collections import Counter, deque
import json
import os
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Iterable

SCOPE_KEYS: tuple[str, ...] = (
    "docs_only",
    "native",
    "wasm",
    "desktop",
    "mobile",
    "server",
    "client_only",
    "full",
)

ZERO_SHA = "0" * 40

DOCS_EXACT: frozenset[str] = frozenset(
    {
        "README.md",
        "AGENTS.md",
        "LICENSE",
        ".gitignore",
    }
)

DOCS_PREFIXES: tuple[str, ...] = (
    "docs/",
    "book/",
    "specs/",
    ".agents/",
)

ROOT_MANIFEST_PATHS: frozenset[str] = frozenset(
    {
        "Cargo.toml",
        "Cargo.lock",
    }
)

_CRATE_DEP_TABLES: tuple[str, ...] = (
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
)

# Files inside docs/ or root that directly configure CI enforcement or workspace builds.
INFRA_EXACT: frozenset[str] = frozenset(
    {
        "Cargo.toml",
        "Cargo.lock",
        "rust-toolchain.toml",
        "deny.toml",
        "flake.nix",
        "flake.lock",
        "docs/ci/budgets.json",
    }
)

INFRA_PREFIXES: tuple[str, ...] = (
    ".github/workflows/",
    ".github/actions/",
    "nix/",
)

CI_SCRIPT_EXACT: frozenset[str] = frozenset(
    {
        "scripts/ci_scope.py",
        "scripts/ci_timings.py",
        "scripts/ci_dep_audit.py",
        "scripts/dev-check.sh",
    }
)

CLIENT_WEB_PREFIXES: tuple[str, ...] = (
    "web/",
    "assets/web/",
    "crates/client-web/",
    "crates/elysian-web/",
)

CLIENT_UI_CRATES: frozenset[str] = frozenset(
    {
        "ef-ui-catalog",
        "ef-clinic-client",
        "ef-mobile-client",
        "elysian-bevy-probe",
        "m1-accessibility",
        "m1-streaming-perf",
        "m1-text-i18n",
        "m1-web-delivery",
    }
)

DESKTOP_PREFIXES: tuple[str, ...] = (
    "platform/desktop/",
    "crates/client-desktop/",
    "crates/elysian-desktop/",
    "crates/ef-mobile-desktop/",
)

MOBILE_PREFIXES: tuple[str, ...] = (
    "platform/android/",
    "platform/ios/",
    "crates/client-mobile/",
    "crates/elysian-mobile/",
)

MOBILE_CRATES: frozenset[str] = frozenset(
    {
        "m1-mobile-lifecycle",
    }
)

SERVER_PREFIXES: tuple[str, ...] = (
    "infra/",
    "crates/server/",
    "crates/elysian-server/",
)

HEADLESS_SERVER_CRATES: frozenset[str] = frozenset(
    {
        "ef-clinic-server",
        "ef-mobile-server",
        "ef-harness",
        "ef-boundaries",
        "ef-clinic-workflows",
        "ef-mobile-domain",
        "ef-connected-care",
        "ef-clinical-lib",
        "ef-encoder",
        "ef-patient-bank",
        "ef-extension",
        "ef-public-site",
        "ef-migration-rehearsal",
        "ef-pgwire",
    }
)

# Default native shard topology (16 headless shards + dedicated shard 17 for desktop/release).
DEFAULT_NATIVE_SHARD_COUNT = 16
DESKTOP_SHARD_ID = 17
TARGETED_HEADLESS_SPLIT_THRESHOLD = 8
TARGETED_HEADLESS_TRIPLE_THRESHOLD = 16

# Shared foundational crates whose edits must trigger full `--workspace` validation
# on PRs so every downstream consumer is checked.
SHARED_FANOUT_CRATES: frozenset[str] = frozenset(
    {
        "ef-core",
        "ef-ui-catalog",
        "ef-clinic-domain",
        "ef-mobile-domain",
        "elysian-smoke",
    }
)


def _crate_dir(path: str) -> str | None:
    if not path.startswith("crates/"):
        return None
    parts = path.split("/")
    return parts[1] if len(parts) >= 2 and parts[1] else None


def is_infra_path(path: str) -> bool:
    return (
        path in INFRA_EXACT
        or path in CI_SCRIPT_EXACT
        or path.startswith(INFRA_PREFIXES)
    )


def is_docs_only_path(path: str) -> bool:
    if is_infra_path(path):
        return False
    if path in DOCS_EXACT:
        return True
    if path.startswith(DOCS_PREFIXES):
        return True
    if "/" not in path and path.endswith(".md"):
        return True
    return False


def is_client_web_path(path: str) -> bool:
    if path.startswith(CLIENT_WEB_PREFIXES):
        return True
    crate = _crate_dir(path)
    if not crate:
        return False
    if crate in CLIENT_UI_CRATES:
        return True
    return (
        crate.endswith("-web")
        or crate.endswith("-wasm")
        or crate.endswith("-client")
        or crate.endswith("-ui")
        or crate.endswith("-ui-catalog")
    )


def is_desktop_path(path: str) -> bool:
    if path.startswith(DESKTOP_PREFIXES):
        return True
    crate = _crate_dir(path)
    return bool(crate and crate.endswith("-desktop"))


def is_mobile_path(path: str) -> bool:
    if path.startswith(MOBILE_PREFIXES):
        return True
    crate = _crate_dir(path)
    if not crate:
        return False
    return crate in MOBILE_CRATES or crate.endswith("-mobile")


def is_server_path(path: str) -> bool:
    if path.startswith(SERVER_PREFIXES):
        return True
    crate = _crate_dir(path)
    if not crate:
        return False
    if crate in HEADLESS_SERVER_CRATES:
        return True
    return (
        crate.endswith("-server")
        or crate.endswith("-backend")
        or crate.endswith("-api")
        or crate.endswith("-harness")
        or crate.endswith("-boundaries")
    )


def _full_scope() -> dict[str, bool]:
    return {
        "docs_only": False,
        "native": True,
        "wasm": True,
        "desktop": True,
        "mobile": True,
        "server": True,
        "client_only": False,
        "full": True,
    }


def classify_paths(paths: Iterable[str]) -> dict[str, bool]:
    """Classify changed repository paths into per-deployable, per-target CI flags."""
    path_list = [p.strip() for p in paths if p and p.strip()]
    if not path_list:
        return {
            "docs_only": True,
            "native": False,
            "wasm": False,
            "desktop": False,
            "mobile": False,
            "server": False,
            "client_only": False,
            "full": False,
        }

    native = False
    wasm = False
    desktop = False
    mobile = False
    server = False
    full = False
    all_docs = True

    for path in path_list:
        if is_docs_only_path(path):
            continue

        all_docs = False

        if is_infra_path(path):
            full = True
            native = True
            wasm = True
            desktop = True
            mobile = True
            server = True
            continue

        # Pure script unit tests (e.g. scripts/test_*.py) only require lightweight.
        if path.startswith("scripts/test_") and path.endswith(".py"):
            continue

        if is_server_path(path):
            server = True
            native = True
            continue

        if is_desktop_path(path):
            desktop = True
            native = True
            continue

        if is_mobile_path(path):
            mobile = True
            native = True
            continue

        if is_client_web_path(path):
            wasm = True
            continue

        if path.startswith("crates/"):
            # Shared workspace crates (e.g. elysian-smoke, ef-core, ef-clinic-domain)
            # must build and lint cleanly on both host native and wasm32 targets.
            native = True
            wasm = True
            continue

        # Any other unclassified code/config path fails closed to full validation.
        full = True
        native = True
        wasm = True
        desktop = True
        mobile = True
        server = True

    client_only = (
        wasm
        and not full
        and not native
        and not desktop
        and not mobile
        and not server
    )

    return {
        "docs_only": all_docs,
        "native": native,
        "wasm": wasm,
        "desktop": desktop,
        "mobile": mobile,
        "server": server,
        "client_only": client_only,
        "full": full,
    }


def wasm_build_crates(workspace_root: Path | None = None) -> list[str]:
    """Return workspace package names that target browser/Wasm builds.

    Excludes headless server, harness, boundary, desktop-only, and native-mobile-only
    crates so `cargo build --target wasm32-unknown-unknown` compiles only crates that
    actually participate in Wasm client delivery (while `cargo clippy --workspace
    --target wasm32-unknown-unknown` still checks cross-compilation across the tree).
    """
    root = workspace_root or Path(__file__).resolve().parent.parent
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    members = manifest.get("workspace", {}).get("members", [])

    selected: list[str] = []
    for member in members:
        probe_path = member.rstrip("/") + "/Cargo.toml"
        if is_server_path(probe_path) or is_desktop_path(probe_path) or is_mobile_path(probe_path):
            continue
        crate_toml = root / member / "Cargo.toml"
        if not crate_toml.is_file():
            continue
        pkg = tomllib.loads(crate_toml.read_text(encoding="utf-8")).get("package", {})
        name = pkg.get("name")
        if isinstance(name, str) and name:
            selected.append(name)
    return selected


def native_release_crates(workspace_root: Path | None = None) -> list[str]:
    """Return workspace package names that ship native server binaries.

    Limits `main`-branch native release builds to headless binary crates rather
    than ThinLTO-compiling Bevy client/prototype libraries that are shipped via
    `rust-wasm` or desktop/mobile client packaging.
    """
    root = workspace_root or Path(__file__).resolve().parent.parent
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    members = manifest.get("workspace", {}).get("members", [])

    selected: list[str] = []
    for member in members:
        probe_path = member.rstrip("/") + "/Cargo.toml"
        if not is_server_path(probe_path):
            continue
        crate_dir = root / member
        crate_toml = crate_dir / "Cargo.toml"
        if not crate_toml.is_file():
            continue
        parsed = tomllib.loads(crate_toml.read_text(encoding="utf-8"))
        has_bin = (crate_dir / "src" / "main.rs").is_file() or bool(parsed.get("bin"))
        if not has_bin:
            continue
        pkg = parsed.get("package", {})
        name = pkg.get("name")
        if isinstance(name, str) and name:
            selected.append(name)
    return selected


def desktop_workspace_crates(workspace_root: Path | None = None) -> list[str]:
    """Return workspace package names classified as native desktop GUI crates.

    Splitting native desktop GUI crates from `--workspace` Clippy/test invocations
    prevents Cargo feature unification from pulling desktop GPU/render Bevy
    features (`wgpu`, `naga`, `bevy_render`) into headless workspace crates.
    """
    root = workspace_root or Path(__file__).resolve().parent.parent
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    members = manifest.get("workspace", {}).get("members", [])

    selected: list[str] = []
    for member in members:
        probe_path = member.rstrip("/") + "/Cargo.toml"
        if not is_desktop_path(probe_path):
            continue
        crate_toml = root / member / "Cargo.toml"
        if not crate_toml.is_file():
            continue
        pkg = tomllib.loads(crate_toml.read_text(encoding="utf-8")).get("package", {})
        name = pkg.get("name")
        if isinstance(name, str) and name:
            selected.append(name)
    return selected


def headless_workspace_crates(workspace_root: Path | None = None) -> list[str]:
    """Return sorted workspace package names excluding native desktop GUI crates."""
    root = workspace_root or Path(__file__).resolve().parent.parent
    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    members = manifest.get("workspace", {}).get("members", [])

    selected: list[str] = []
    for member in members:
        probe_path = member.rstrip("/") + "/Cargo.toml"
        if is_desktop_path(probe_path):
            continue
        crate_toml = root / member / "Cargo.toml"
        if not crate_toml.is_file():
            continue
        pkg = tomllib.loads(crate_toml.read_text(encoding="utf-8")).get("package", {})
        name = pkg.get("name")
        if isinstance(name, str) and name:
            selected.append(name)
    return sorted(set(selected))


# Estimated relative CI runtime weights for slow headless crates so deterministic
# Longest-Processing-Time-First (LPT) bin-packing isolates heavy suites instead
# of co-locating them by alphabetical modulo coincidence (e.g. `ef-arena-gui-e2e`
# and `ef-commander-smart-bots` previously both landed in shard 1/16).
HEAVY_HEADLESS_CRATE_WEIGHTS: dict[str, int] = {
    "ef-arena-gui-e2e": 24,
    "ef-commander-smart-bots": 10,
    "ef-xmage-log-oracle": 8,
    "ef-mtg-rules": 6,
    "ef-arena-bevy-gui": 6,
    "ef-bevy-table-3d": 4,
    "ef-bevy-ecs-tabletop": 4,
    "ef-commander-live-session": 3,
}


def workspace_shard_crates(
    shard: int,
    total: int,
    workspace_root: Path | None = None,
) -> list[str]:
    """Return the deterministic LPT weighted headless crate partition for `shard` of `total`.

    Shards are 1-indexed (`1 <= shard <= total`). Across all shards `1..=total`,
    the partitions are pairwise disjoint, sorted, non-empty whenever
    `total <= len(crates)`, and union to 100% of `headless_workspace_crates(workspace_root)`.
    Heavy suites listed in `HEAVY_HEADLESS_CRATE_WEIGHTS` are placed first into
    the lightest bin so `ef-arena-gui-e2e` runs solo when `total >= 8`.
    """
    if total < 1:
        raise ValueError(f"total shards must be >= 1, got {total}")
    if shard < 1 or shard > total:
        raise ValueError(f"shard index must be in 1..={total}, got {shard}")
    crates = headless_workspace_crates(workspace_root)
    ordered = sorted(
        crates,
        key=lambda name: (-HEAVY_HEADLESS_CRATE_WEIGHTS.get(name, 1), name),
    )
    bins: list[list[str]] = [[] for _ in range(total)]
    weights = [0] * total
    for name in ordered:
        target = min(range(total), key=lambda idx: (weights[idx], len(bins[idx]), idx))
        bins[target].append(name)
        weights[target] += HEAVY_HEADLESS_CRATE_WEIGHTS.get(name, 1)
    return sorted(bins[shard - 1])


def shard_crate_flags(flags: str, shard: int, total: int) -> str:
    """Split Cargo `-p <crate>` flags deterministically across `1..=total` shards."""
    if total < 1:
        raise ValueError(f"total shards must be >= 1, got {total}")
    if shard < 1 or shard > total:
        raise ValueError(f"shard index must be in 1..={total}, got {shard}")
    pkgs = sorted({tok for tok in flags.split() if tok and tok != "-p"})
    selected = [name for idx, name in enumerate(pkgs) if (idx % total) + 1 == shard]
    return " ".join(f"-p {name}" for name in selected)


def parse_name_status_z(raw: bytes) -> list[str]:
    """Parse `git diff --name-status -z -M`, preserving old and new paths on renames."""
    if not raw:
        return []
    tokens = raw.split(b"\0")
    if tokens and tokens[-1] == b"":
        tokens.pop()

    paths: list[str] = []
    idx = 0
    while idx < len(tokens):
        status = tokens[idx].decode("utf-8", errors="surrogateescape")
        idx += 1
        if not status:
            continue
        code = status[0]
        if code in ("R", "C"):
            if idx + 1 >= len(tokens):
                raise ValueError(f"truncated rename/copy record: {status!r}")
            paths.append(tokens[idx].decode("utf-8", errors="surrogateescape"))
            paths.append(tokens[idx + 1].decode("utf-8", errors="surrogateescape"))
            idx += 2
        else:
            if idx >= len(tokens):
                raise ValueError(f"truncated path record: {status!r}")
            paths.append(tokens[idx].decode("utf-8", errors="surrogateescape"))
            idx += 1
    return paths


def _git(args: list[str], cwd: Path | None = None) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(
        ["git", *args],
        cwd=str(cwd) if cwd else None,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )


def _git_diff_paths(base: str, head: str, cwd: Path | None = None) -> list[str] | None:
    if not base or not head or base == ZERO_SHA or head == ZERO_SHA:
        return None
    proc = _git(["diff", "--name-status", "-z", "-M", base, head], cwd=cwd)
    if proc.returncode != 0:
        return None
    try:
        return parse_name_status_z(proc.stdout)
    except ValueError:
        return None


def _git_merge_base(base: str, head: str, cwd: Path | None = None) -> str | None:
    if not base or not head or base == ZERO_SHA or head == ZERO_SHA:
        return None
    proc = _git(["merge-base", base, head], cwd=cwd)
    if proc.returncode != 0:
        return None
    result = proc.stdout.decode("utf-8", errors="replace").strip()
    return result or None


def _git_show_text(rev: str, path: str, cwd: Path | None = None) -> str | None:
    if not rev or rev == ZERO_SHA or not path:
        return None
    proc = _git(["show", f"{rev}:{path}"], cwd=cwd)
    if proc.returncode != 0:
        return None
    try:
        return proc.stdout.decode("utf-8")
    except UnicodeDecodeError:
        return None


def _is_safe_crates_member_path(path: str) -> bool:
    if not isinstance(path, str) or not path.startswith("crates/"):
        return False
    if any(ch in path for ch in ("*", "?", "[", "]", "\\")):
        return False
    if path.endswith("/"):
        return False
    parts = path.split("/")
    return (
        len(parts) == 2
        and parts[0] == "crates"
        and bool(parts[1])
        and parts[1] not in (".", "..")
    )


def analyze_cargo_toml_change(base_text: str, head_text: str) -> tuple[bool, set[str]]:
    """Verify a root `Cargo.toml` edit only adds/removes path-local workspace entries.

    Permits strictly:
    - adding/removing `crates/<dir>` entries under `[workspace].members`, and
    - adding/removing `{ path = "crates/<dir>" }` entries under `[workspace.dependencies]`.

    Any change to `[workspace.package]`, `[profile.*]`, `[workspace.lints]`,
    external dependency versions, features, existing entries, or any other section
    fails closed and returns `(False, set())`.
    """
    try:
        base = tomllib.loads(base_text)
        head = tomllib.loads(head_text)
    except (tomllib.TOMLDecodeError, TypeError):
        return False, set()

    if not isinstance(base, dict) or not isinstance(head, dict):
        return False, set()
    if set(base.keys()) != set(head.keys()):
        return False, set()
    for key in base:
        if key != "workspace" and base[key] != head[key]:
            return False, set()

    base_ws = base.get("workspace")
    head_ws = head.get("workspace")
    if not isinstance(base_ws, dict) or not isinstance(head_ws, dict):
        return False, set()
    if set(base_ws.keys()) != set(head_ws.keys()):
        return False, set()
    for key in base_ws:
        if key not in ("members", "dependencies") and base_ws[key] != head_ws[key]:
            return False, set()

    affected_dirs: set[str] = set()

    if "members" in base_ws or "members" in head_ws:
        base_members = base_ws.get("members")
        head_members = head_ws.get("members")
        if not isinstance(base_members, list) or not isinstance(head_members, list):
            return False, set()
        if not all(isinstance(m, str) for m in base_members):
            return False, set()
        if not all(isinstance(m, str) for m in head_members):
            return False, set()
        if len(set(base_members)) != len(base_members) or len(set(head_members)) != len(head_members):
            return False, set()
        for member in set(base_members) ^ set(head_members):
            if not _is_safe_crates_member_path(member):
                return False, set()
            affected_dirs.add(member.split("/", 1)[1])

    if "dependencies" in base_ws or "dependencies" in head_ws:
        base_deps = base_ws.get("dependencies")
        head_deps = head_ws.get("dependencies")
        if not isinstance(base_deps, dict) or not isinstance(head_deps, dict):
            return False, set()
        for dep_key in set(base_deps.keys()) | set(head_deps.keys()):
            in_base = dep_key in base_deps
            in_head = dep_key in head_deps
            if in_base and in_head:
                if base_deps[dep_key] != head_deps[dep_key]:
                    return False, set()
                continue
            entry = head_deps[dep_key] if in_head else base_deps[dep_key]
            if not isinstance(entry, dict) or set(entry.keys()) != {"path"}:
                return False, set()
            dep_path = entry["path"]
            if not _is_safe_crates_member_path(dep_path):
                return False, set()
            if dep_key in SHARED_FANOUT_CRATES:
                return False, set()
            affected_dirs.add(dep_path.split("/", 1)[1])

    if any(crate_dir in SHARED_FANOUT_CRATES for crate_dir in affected_dirs):
        return False, set()

    return True, affected_dirs


def _canonical_toml_obj(obj: dict) -> str:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"))


def analyze_cargo_lock_change(base_text: str, head_text: str) -> tuple[bool, set[str]]:
    """Verify a `Cargo.lock` edit only changes path-local `[[package]]` entries.

    Fails closed if any non-`package` top-level key changes, if any package with
    `source` or `checksum` is added, removed, or modified, if any local package
    changes `version` or gains `source`/`checksum`/`replace`, or if any changed
    local package belongs to `SHARED_FANOUT_CRATES`.
    """
    try:
        base = tomllib.loads(base_text)
        head = tomllib.loads(head_text)
    except (tomllib.TOMLDecodeError, TypeError):
        return False, set()

    if not isinstance(base, dict) or not isinstance(head, dict):
        return False, set()
    if set(base.keys()) != set(head.keys()):
        return False, set()
    for key in base:
        if key != "package" and base[key] != head[key]:
            return False, set()

    base_pkgs = base.get("package")
    head_pkgs = head.get("package")
    if not isinstance(base_pkgs, list) or not isinstance(head_pkgs, list):
        return False, set()

    def partition(pkgs: list) -> tuple[list[str], Counter[str], dict[str, str], dict[str, set[str]]] | None:
        external: list[str] = []
        local_counts: Counter[str] = Counter()
        local_by_canon: dict[str, str] = {}
        local_versions: dict[str, set[str]] = {}
        for pkg in pkgs:
            if not isinstance(pkg, dict):
                return None
            name = pkg.get("name")
            version = pkg.get("version")
            if not isinstance(name, str) or not name or not isinstance(version, str) or not version:
                return None
            canon = _canonical_toml_obj(pkg)
            if "source" in pkg or "checksum" in pkg:
                external.append(canon)
            else:
                if "replace" in pkg:
                    return None
                deps = pkg.get("dependencies")
                if deps is not None and (
                    not isinstance(deps, list) or not all(isinstance(d, str) for d in deps)
                ):
                    return None
                local_counts[canon] += 1
                local_by_canon[canon] = name
                local_versions.setdefault(name, set()).add(version)
        external.sort()
        return external, local_counts, local_by_canon, local_versions

    base_part = partition(base_pkgs)
    head_part = partition(head_pkgs)
    if base_part is None or head_part is None:
        return False, set()

    base_ext, base_local, base_by_canon, base_versions = base_part
    head_ext, head_local, head_by_canon, head_versions = head_part

    if base_ext != head_ext:
        return False, set()

    for shared_name in set(base_versions.keys()) & set(head_versions.keys()):
        if base_versions[shared_name] != head_versions[shared_name]:
            return False, set()

    changed_names: set[str] = set()
    for canon in set(base_local.keys()) | set(head_local.keys()):
        if base_local[canon] != head_local[canon]:
            name = head_by_canon.get(canon) or base_by_canon.get(canon)
            if not name:
                return False, set()
            changed_names.add(name)

    if any(name in SHARED_FANOUT_CRATES for name in changed_names):
        return False, set()

    return True, changed_names


def _extract_dep_names(manifest: dict) -> set[str]:
    deps: set[str] = set()
    tables: list[dict] = []
    for table_name in _CRATE_DEP_TABLES:
        table = manifest.get(table_name)
        if isinstance(table, dict):
            tables.append(table)
    targets = manifest.get("target")
    if isinstance(targets, dict):
        for target_cfg in targets.values():
            if not isinstance(target_cfg, dict):
                continue
            for table_name in _CRATE_DEP_TABLES:
                table = target_cfg.get(table_name)
                if isinstance(table, dict):
                    tables.append(table)
    for table in tables:
        for key, spec in table.items():
            if isinstance(spec, dict) and isinstance(spec.get("package"), str):
                deps.add(spec["package"])
            else:
                deps.add(key)
    return deps


def reverse_workspace_dependents(
    seeds: Iterable[str],
    workspace_root: Path,
) -> set[str] | None:
    """Return `seeds` union all direct and transitive workspace reverse dependents.

    Scans `crates/*/Cargo.toml` under `workspace_root`. Returns `None` if any
    manifest cannot be read/parsed or if any seed package is not present in the
    workspace (fail closed).
    """
    crates_dir = workspace_root / "crates"
    if not crates_dir.is_dir():
        return None

    try:
        root_manifest = tomllib.loads((workspace_root / "Cargo.toml").read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError):
        return None

    members = root_manifest.get("workspace", {}).get("members", [])
    if not isinstance(members, list):
        return None

    pkg_deps: dict[str, set[str]] = {}
    for member in members:
        if not isinstance(member, str):
            return None
        crate_toml = workspace_root / member / "Cargo.toml"
        if not crate_toml.is_file():
            continue
        try:
            parsed = tomllib.loads(crate_toml.read_text(encoding="utf-8"))
        except (OSError, tomllib.TOMLDecodeError):
            return None
        pkg_name = parsed.get("package", {}).get("name")
        if not isinstance(pkg_name, str) or not pkg_name:
            return None
        pkg_deps[pkg_name] = _extract_dep_names(parsed)

    seed_set = set(seeds)
    if not seed_set.issubset(pkg_deps.keys()):
        return None

    reverse_graph: dict[str, set[str]] = {name: set() for name in pkg_deps}
    for pkg_name, deps in pkg_deps.items():
        for dep in deps:
            if dep in reverse_graph:
                reverse_graph[dep].add(pkg_name)

    visited: set[str] = set(seed_set)
    queue: deque[str] = deque(seed_set)
    while queue:
        current = queue.popleft()
        for dependent in reverse_graph.get(current, ()):
            if dependent not in visited:
                visited.add(dependent)
                queue.append(dependent)
    return visited


def _resolve_crate_package_name(
    crate_dir: str,
    workspace_root: Path | None,
) -> str | None:
    if workspace_root is None:
        return crate_dir
    crate_toml = workspace_root / "crates" / crate_dir / "Cargo.toml"
    if not crate_toml.is_file():
        return None
    try:
        pkg = tomllib.loads(crate_toml.read_text(encoding="utf-8")).get("package", {})
    except (OSError, tomllib.TOMLDecodeError):
        return None
    name = pkg.get("name")
    return name if isinstance(name, str) and name else None


def compute_touched_crates(
    paths: Iterable[str] | None,
    *,
    event_name: str,
    workspace_root: Path | None = None,
    base_cargo_toml: str | None = None,
    head_cargo_toml: str | None = None,
    base_cargo_lock: str | None = None,
    head_cargo_lock: str | None = None,
) -> str:
    """Return Cargo `-p <crate>` flags for PRs touching isolated leaf crates.

    When a `pull_request` modifies root `Cargo.toml` and/or `Cargo.lock`, only
    strictly path-local `[workspace].members` / `[workspace.dependencies]`
    additions/removals paired with local-only `Cargo.lock` `[[package]]` changes
    are eligible for targeting; in that case `touched_crates` expands to include
    direct and transitive reverse workspace dependents plus `ef-boundaries`.

    Returns an empty string (signaling full `--workspace` validation) on non-PR
    events (`main` pushes, `merge_group`, `workflow_dispatch`, `schedule`),
    unreadable/unsafe root manifest/lock or infra changes, shared-crate fanout
    changes when `workspace_root` is unavailable, or deleted crates.
    When `workspace_root` is provided on a PR, shared-crate fanout touches
    expand via `reverse_workspace_dependents` so every direct and transitive
    consumer is checked without triggering unrelated workspace crates.
    Always includes `-p ef-boundaries` when any crate is targeted.
    """
    if event_name != "pull_request" or paths is None:
        return ""

    touched: set[str] = set()
    root_manifests_changed: set[str] = set()
    needs_reverse_closure = False
    ci_python_script_changed = False
    ci_python_scripts = frozenset(
        {
            "scripts/ci_scope.py",
            "scripts/ci_timings.py",
            "scripts/ci_dep_audit.py",
        }
    )
    for raw_path in paths:
        path = raw_path.strip()
        if not path:
            continue
        if is_docs_only_path(path):
            continue
        if path.startswith("formal/"):
            continue
        if path.startswith("scripts/test_") and path.endswith(".py"):
            continue
        if path in ci_python_scripts:
            ci_python_script_changed = True
            continue
        if path in ROOT_MANIFEST_PATHS:
            root_manifests_changed.add(path)
            continue
        if is_infra_path(path):
            return ""
        crate_dir = _crate_dir(path)
        if crate_dir is None:
            return ""
        if crate_dir in SHARED_FANOUT_CRATES:
            if workspace_root is None:
                return ""
            needs_reverse_closure = True
        pkg_name = _resolve_crate_package_name(crate_dir, workspace_root)
        if pkg_name is None:
            return ""
        touched.add(pkg_name)

    if root_manifests_changed:
        if "Cargo.toml" in root_manifests_changed:
            if base_cargo_toml is None or head_cargo_toml is None:
                return ""
            safe_toml, affected_dirs = analyze_cargo_toml_change(base_cargo_toml, head_cargo_toml)
            if not safe_toml:
                return ""
            for crate_dir in affected_dirs:
                if crate_dir in SHARED_FANOUT_CRATES:
                    return ""
                pkg_name = _resolve_crate_package_name(crate_dir, workspace_root)
                if pkg_name is None:
                    return ""
                touched.add(pkg_name)

        if "Cargo.lock" in root_manifests_changed:
            if base_cargo_lock is None or head_cargo_lock is None:
                return ""
            safe_lock, changed_lock_pkgs = analyze_cargo_lock_change(base_cargo_lock, head_cargo_lock)
            if not safe_lock:
                return ""
            for pkg_name in changed_lock_pkgs:
                if pkg_name in SHARED_FANOUT_CRATES:
                    return ""
                touched.add(pkg_name)

        if not touched:
            return ""

        if workspace_root is not None:
            expanded = reverse_workspace_dependents(touched, workspace_root)
            if expanded is None:
                return ""
            touched = expanded
    elif needs_reverse_closure:
        if workspace_root is None:
            return ""
        expanded = reverse_workspace_dependents(touched, workspace_root)
        if expanded is None:
            return ""
        touched = expanded

    if not touched:
        if ci_python_script_changed and (
            workspace_root is None
            or (workspace_root / "crates" / "ef-boundaries" / "Cargo.toml").is_file()
        ):
            return "-p ef-boundaries"
        return ""

    if workspace_root is None or (workspace_root / "crates" / "ef-boundaries" / "Cargo.toml").is_file():
        touched.add("ef-boundaries")

    return " ".join(f"-p {name}" for name in sorted(touched))


def _event_diff_range(
    event_name: str,
    event_payload: dict | None,
    *,
    github_sha: str = "",
    cwd: Path | None = None,
) -> tuple[str | None, str | None, str]:
    payload = event_payload or {}
    if event_name == "pull_request":
        pr = payload.get("pull_request") or {}
        base_sha = ((pr.get("base") or {}).get("sha") or "").strip()
        head_sha = ((pr.get("head") or {}).get("sha") or github_sha or "").strip()
        merge_base = _git_merge_base(base_sha, head_sha, cwd=cwd)
        if merge_base:
            return (
                merge_base,
                head_sha,
                f"pull_request diff {merge_base[:12]}..{head_sha[:12]}",
            )
    elif event_name == "merge_group":
        mg = payload.get("merge_group") or {}
        base_sha = (mg.get("base_sha") or "").strip()
        head_sha = (mg.get("head_sha") or github_sha or "").strip()
        return (
            base_sha,
            head_sha,
            f"merge_group diff {base_sha[:12]}..{head_sha[:12]}",
        )
    elif event_name == "push":
        before = (payload.get("before") or "").strip()
        after = (payload.get("after") or github_sha or "").strip()
        if before == ZERO_SHA or not before:
            return None, None, "push has initial/empty base SHA; failing closed to full validation"
        return (
            before,
            after,
            f"push diff {before[:12]}..{after[:12]}",
        )
    return None, None, f"uncertain comparison for event {event_name!r}; failing closed to full validation"


def _event_diff_paths(
    event_name: str,
    event_payload: dict | None,
    *,
    github_sha: str = "",
    cwd: Path | None = None,
) -> tuple[list[str] | None, str]:
    base_sha, head_sha, reason = _event_diff_range(
        event_name,
        event_payload,
        github_sha=github_sha,
        cwd=cwd,
    )
    if base_sha is None or head_sha is None:
        return None, reason
    return _git_diff_paths(base_sha, head_sha, cwd=cwd), reason


def select_scope(
    event_name: str,
    event_payload: dict | None,
    *,
    github_sha: str = "",
    cwd: Path | None = None,
) -> tuple[dict[str, bool], str]:
    """Select CI scope flags from GitHub event metadata and Git history."""
    if event_name == "workflow_dispatch":
        return _full_scope(), "manual workflow_dispatch runs full validation"

    if event_name == "schedule":
        return _full_scope(), "scheduled run runs full validation"

    paths, reason = _event_diff_paths(
        event_name,
        event_payload,
        github_sha=github_sha,
        cwd=cwd,
    )
    if paths is None:
        return _full_scope(), reason

    scope = classify_paths(paths)
    return scope, f"{reason} ({len(paths)} changed path entries)"


def _bool_str(value: bool) -> str:
    return "true" if value else "false"


def select_targeted_headless_shards(
    event_name: str,
    touched_crates: str,
    workspace_root: Path | None = None,
) -> int:
    """Return the shard count (`1`, `2`, or `3`) for targeted headless PR runs."""
    if event_name != "pull_request" or not touched_crates.strip():
        return 1
    pkgs = sorted({tok for tok in touched_crates.split() if tok and tok != "-p"})
    if not pkgs:
        return 1
    desktop = set(desktop_workspace_crates(workspace_root))
    headless_count = sum(1 for pkg in pkgs if pkg not in desktop)
    if headless_count > TARGETED_HEADLESS_TRIPLE_THRESHOLD:
        return 3
    if headless_count > TARGETED_HEADLESS_SPLIT_THRESHOLD:
        return 2
    return 1


def select_native_shards(
    event_name: str,
    touched_crates: str,
    workspace_root: Path | None = None,
) -> str:
    """Return the JSON shard matrix for `Rust native`.

    - Full-workspace runs (`push`, `merge_group`, or empty `touched_crates`): `[1..17]`.
    - Targeted PR touching desktop-only crates (`headless == 0`): `[17]`.
    - Targeted PR touching `1..=8` headless crates: `[0]` (plus `17` if desktop touched).
    - Targeted PR touching `9..=16` headless crates: `[1,2]` (plus `17` if desktop touched).
    - Targeted PR touching `> 16` headless crates: `[1,2,3]` (plus `17` if desktop touched).
    """
    full_matrix = json.dumps(list(range(1, DESKTOP_SHARD_ID + 1)), separators=(",", ":"))
    if event_name != "pull_request" or not touched_crates.strip():
        return full_matrix

    pkgs = sorted({tok for tok in touched_crates.split() if tok and tok != "-p"})
    if not pkgs:
        return full_matrix

    desktop = set(desktop_workspace_crates(workspace_root))
    desktop_count = sum(1 for pkg in pkgs if pkg in desktop)
    headless_count = len(pkgs) - desktop_count

    shards: list[int] = []
    if headless_count > TARGETED_HEADLESS_TRIPLE_THRESHOLD:
        shards.extend((1, 2, 3))
    elif headless_count > TARGETED_HEADLESS_SPLIT_THRESHOLD:
        shards.extend((1, 2))
    elif headless_count > 0:
        shards.append(0)
    if desktop_count > 0:
        shards.append(DESKTOP_SHARD_ID)
    return json.dumps(shards, separators=(",", ":"))


def cmd_select(_args: argparse.Namespace) -> int:
    event_name = os.environ.get("GITHUB_EVENT_NAME", "").strip()
    event_path = os.environ.get("GITHUB_EVENT_PATH", "").strip()
    github_sha = os.environ.get("GITHUB_SHA", "").strip()

    payload: dict | None = None
    if event_path:
        path = Path(event_path)
        if path.is_file():
            try:
                payload = json.loads(path.read_text(encoding="utf-8"))
            except (OSError, json.JSONDecodeError):
                payload = None

    scope, reason = select_scope(event_name, payload, github_sha=github_sha)
    base_sha, head_sha, _ = _event_diff_range(event_name, payload, github_sha=github_sha)
    diff_paths = (
        _git_diff_paths(base_sha, head_sha)
        if base_sha is not None and head_sha is not None
        else None
    )
    repo_root = Path(__file__).resolve().parent.parent
    base_cargo_toml: str | None = None
    head_cargo_toml: str | None = None
    base_cargo_lock: str | None = None
    head_cargo_lock: str | None = None
    if (
        event_name == "pull_request"
        and diff_paths is not None
        and base_sha is not None
        and head_sha is not None
    ):
        stripped_paths = {p.strip() for p in diff_paths if p and p.strip()}
        if "Cargo.toml" in stripped_paths:
            base_cargo_toml = _git_show_text(base_sha, "Cargo.toml", cwd=repo_root)
            head_cargo_toml = _git_show_text(head_sha, "Cargo.toml", cwd=repo_root)
        if "Cargo.lock" in stripped_paths:
            base_cargo_lock = _git_show_text(base_sha, "Cargo.lock", cwd=repo_root)
            head_cargo_lock = _git_show_text(head_sha, "Cargo.lock", cwd=repo_root)
    touched_crates = compute_touched_crates(
        diff_paths,
        event_name=event_name,
        workspace_root=repo_root,
        base_cargo_toml=base_cargo_toml,
        head_cargo_toml=head_cargo_toml,
        base_cargo_lock=base_cargo_lock,
        head_cargo_lock=head_cargo_lock,
    )
    native_shards = select_native_shards(event_name, touched_crates, workspace_root=repo_root)
    targeted_headless_shards = select_targeted_headless_shards(
        event_name, touched_crates, workspace_root=repo_root
    )

    lines = [f"{key}={_bool_str(scope[key])}" for key in SCOPE_KEYS]
    lines.append(f"touched_crates={touched_crates}")
    lines.append(f"native_shards={native_shards}")
    lines.append(f"targeted_headless_shards={targeted_headless_shards}")
    output_path = os.environ.get("GITHUB_OUTPUT", "").strip()
    if output_path:
        with Path(output_path).open("a", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")

    summary_path = os.environ.get("GITHUB_STEP_SUMMARY", "").strip()
    if summary_path:
        with Path(summary_path).open("a", encoding="utf-8") as handle:
            handle.write(
                f"## CI scope\n\n- Reason: {reason}\n"
                + "".join(f"- `{k}`: `{_bool_str(scope[k])}`\n" for k in SCOPE_KEYS)
                + f"- `touched_crates`: `{touched_crates or '--workspace'}`\n"
                + f"- `targeted_headless_shards`: `{targeted_headless_shards}`\n"
            )

    for line in lines:
        print(line)
    return 0


def verify_result(
    needs: dict,
    *,
    event_name: str = "",
    ref_name: str = "",
) -> list[str]:
    """Return failure descriptions for any required job that did not succeed."""
    failures: list[str] = []

    def require_success(job: str) -> None:
        entry = needs.get(job)
        actual = entry.get("result") if isinstance(entry, dict) else None
        if actual != "success":
            failures.append(f"{job}: expected success, got {actual or 'missing'}")

    require_success("scope")
    require_success("lightweight")

    scope_entry = needs.get("scope") if isinstance(needs.get("scope"), dict) else {}
    outputs = (
        scope_entry.get("outputs")
        if isinstance(scope_entry.get("outputs"), dict)
        else {}
    )

    is_full = outputs.get("full") == "true"
    is_native = outputs.get("native") == "true"
    is_wasm = outputs.get("wasm") == "true"
    is_client_only = outputs.get("client_only") == "true"

    # PRs editing client/UI crates still run native unit tests; `main` client-only
    # merges skip `rust-native` to deploy static `/elysianfields/` assets without
    # rebuilding server binaries.
    if is_full or is_native or (event_name == "pull_request" and is_client_only):
        require_success("rust-native")

    if is_full or is_wasm or is_client_only:
        require_success("rust-wasm")

    if is_full or is_native or is_wasm or is_client_only:
        require_success("cargo-deny")

    if (
        event_name == "push"
        and ref_name == "refs/heads/main"
        and (is_full or is_wasm or is_client_only)
    ):
        require_success("deploy-client")

    return failures


def cmd_result(_args: argparse.Namespace) -> int:
    raw = os.environ.get("CI_NEEDS", "")
    if not raw.strip():
        print("CI result failed: CI_NEEDS is empty or unset", file=sys.stderr)
        return 1
    try:
        needs = json.loads(raw)
    except json.JSONDecodeError as exc:
        print(f"CI result failed: invalid CI_NEEDS JSON: {exc}", file=sys.stderr)
        return 1
    if not isinstance(needs, dict):
        print("CI result failed: CI_NEEDS must be a JSON object", file=sys.stderr)
        return 1

    event_name = os.environ.get("GITHUB_EVENT_NAME", "").strip()
    ref_name = os.environ.get("GITHUB_REF", "").strip()
    failures = verify_result(needs, event_name=event_name, ref_name=ref_name)
    if failures:
        for failure in failures:
            print(f"CI result failed: {failure}", file=sys.stderr)
        return 1

    print("All checks selected for this change passed.")
    return 0


def cmd_wasm_crates(_args: argparse.Namespace) -> int:
    crates = wasm_build_crates()
    if not crates:
        print("No wasm-targeted workspace crates found.", file=sys.stderr)
        return 1
    print(" ".join(f"-p {name}" for name in crates))
    return 0


def cmd_native_release_crates(_args: argparse.Namespace) -> int:
    crates = native_release_crates()
    if not crates:
        print("No native release binary crates found.", file=sys.stderr)
        return 1
    print(" ".join(f"-p {name}" for name in crates))
    return 0


def cmd_headless_workspace_excludes(_args: argparse.Namespace) -> int:
    crates = desktop_workspace_crates()
    if crates:
        print(" ".join(f"--exclude {name}" for name in crates))
    return 0


def cmd_desktop_crates(_args: argparse.Namespace) -> int:
    crates = desktop_workspace_crates()
    if crates:
        print(" ".join(f"-p {name}" for name in crates))
    return 0


def cmd_workspace_shard(args: argparse.Namespace) -> int:
    try:
        crates = workspace_shard_crates(args.shard, args.total)
    except ValueError as exc:
        print(f"ci_scope: {exc}", file=sys.stderr)
        return 2
    if crates:
        print(" ".join(f"-p {name}" for name in crates))
    return 0


def cmd_shard_flags(args: argparse.Namespace) -> int:
    try:
        out = shard_crate_flags(args.flags, args.shard, args.total)
    except ValueError as exc:
        print(f"ci_scope: {exc}", file=sys.stderr)
        return 2
    if out:
        print(out)
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="ci_scope.py",
        description="Classify changed files into CI scope flags and verify selected job results.",
    )
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("select", help="Classify changed files and write CI scope outputs.")
    sub.add_parser("result", help="Verify every selected CI job succeeded from CI_NEEDS.")
    sub.add_parser(
        "wasm-crates",
        help="Emit Cargo `-p <crate>` arguments for Wasm-targeted workspace crates.",
    )
    sub.add_parser(
        "native-release-crates",
        help="Emit Cargo `-p <crate>` arguments for headless native release binaries.",
    )
    sub.add_parser(
        "headless-workspace-excludes",
        help="Emit Cargo `--exclude <crate>` arguments for native desktop GUI crates.",
    )
    sub.add_parser(
        "desktop-crates",
        help="Emit Cargo `-p <crate>` arguments for native desktop GUI crates.",
    )
    shard_parser = sub.add_parser(
        "workspace-shard",
        help="Emit Cargo `-p <crate>` arguments for one deterministic headless workspace shard.",
    )
    shard_parser.add_argument("--shard", type=int, required=True, help="1-based shard index.")
    shard_parser.add_argument("--total", type=int, required=True, help="Total number of shards.")
    shard_flags_parser = sub.add_parser(
        "shard-flags",
        help="Split Cargo `-p <crate>` flags deterministically across `1..=total` shards.",
    )
    shard_flags_parser.add_argument(
        "--flags",
        type=str,
        required=True,
        help="Space-separated Cargo `-p <crate>` flags.",
    )
    shard_flags_parser.add_argument("--shard", type=int, required=True, help="1-based shard index.")
    shard_flags_parser.add_argument("--total", type=int, required=True, help="Total number of shards.")
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.command == "select":
        return cmd_select(args)
    if args.command == "result":
        return cmd_result(args)
    if args.command == "wasm-crates":
        return cmd_wasm_crates(args)
    if args.command == "native-release-crates":
        return cmd_native_release_crates(args)
    if args.command == "headless-workspace-excludes":
        return cmd_headless_workspace_excludes(args)
    if args.command == "desktop-crates":
        return cmd_desktop_crates(args)
    if args.command == "workspace-shard":
        return cmd_workspace_shard(args)
    if args.command == "shard-flags":
        return cmd_shard_flags(args)
    parser.error(f"unknown command: {args.command}")
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
