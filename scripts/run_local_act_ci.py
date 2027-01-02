#!/usr/bin/env python3
"""Local GitHub Actions CI runner using act + Docker with RAM/cache guardrails.

Generates a deterministic synthetic pull_request or push event JSON from the
current git worktree state, mounts persistent host Cargo and action caches,
scales CARGO_BUILD_JOBS from /proc/meminfo, and emits a JSON receipt to
dist/local_act_ci_receipt.json.
"""

from __future__ import annotations

import argparse
import dataclasses
import datetime as dt
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time
from typing import Any, Callable


DEFAULT_RUNNER_IMAGE = "catthehacker/ubuntu:act-24.04"
DEFAULT_MEMORY = "16g"
DEFAULT_CPUS = 8
DEFAULT_RECEIPT_REL = "dist/local_act_ci_receipt.json"
DEFAULT_ACTION_CACHE = "~/.cache/ef-act-actions"
DEFAULT_CARGO_REGISTRY_CACHE = "~/.cargo/registry"
DEFAULT_TARGET_CACHE = "~/.cache/ef-act-target"
CONTAINER_TARGET_DIR = "/ef-act-target"


@dataclasses.dataclass(frozen=True)
class JobSpec:
    """Single workflow job target executable via act."""

    workflow: str
    job: str
    event: str = "pull_request"
    needs_shard: bool = False
    max_shard: int = 0
    default_shard: int | None = None


PRESETS: dict[str, tuple[JobSpec, ...]] = {
    "fast": (
        JobSpec(".github/workflows/ci.yml", "scope"),
        JobSpec(".github/workflows/ef-game-ci.yml", "pr-traceability"),
        JobSpec(".github/workflows/formal-verification.yml", "proof-ratchet"),
        JobSpec(".github/workflows/ci.yml", "lightweight"),
    ),
    "scope": (JobSpec(".github/workflows/ci.yml", "scope"),),
    "lightweight": (JobSpec(".github/workflows/ci.yml", "lightweight"),),
    "pr-traceability": (JobSpec(".github/workflows/ef-game-ci.yml", "pr-traceability"),),
    "proof-ratchet": (
        JobSpec(".github/workflows/formal-verification.yml", "proof-ratchet"),
    ),
    "cargo-deny": (JobSpec(".github/workflows/ci.yml", "cargo-deny"),),
    "rust-wasm": (JobSpec(".github/workflows/ci.yml", "rust-wasm"),),
    "rust-native": (
        JobSpec(
            ".github/workflows/ci.yml",
            "rust-native",
            needs_shard=False,
            max_shard=17,
            default_shard=None,
        ),
    ),
    "game-shard": (
        JobSpec(
            ".github/workflows/ef-game-ci.yml",
            "game-engine-shard",
            needs_shard=False,
            max_shard=4,
            default_shard=1,
        ),
    ),
    "loom": (JobSpec(".github/workflows/formal-verification.yml", "loom"),),
    "miri": (JobSpec(".github/workflows/formal-verification.yml", "miri"),),
    "kani": (JobSpec(".github/workflows/formal-verification.yml", "kani"),),
    "verus": (JobSpec(".github/workflows/formal-verification.yml", "verus"),),
    "lean4": (JobSpec(".github/workflows/formal-verification.yml", "lean4"),),
}


def resolve_act_command(
    which_fn: Callable[[str], str | None] = shutil.which,
) -> list[str]:
    """Return the argv prefix used to invoke act."""
    found = which_fn("act")
    if found:
        return [found]
    return ["nix", "shell", "nixpkgs#act", "-c", "act"]


def read_mem_available_kib(meminfo_path: Path = Path("/proc/meminfo")) -> int | None:
    """Read MemAvailable in KiB from /proc/meminfo, returning None if unavailable."""
    try:
        text = meminfo_path.read_text(encoding="ascii", errors="ignore")
    except OSError:
        return None
    for line in text.splitlines():
        if line.startswith("MemAvailable:"):
            parts = line.split()
            if len(parts) >= 2 and parts[1].isdigit():
                return int(parts[1])
    return None


def compute_cargo_build_jobs(mem_available_kib: int | None) -> int:
    """Scale CARGO_BUILD_JOBS strictly from available host memory."""
    if mem_available_kib is None:
        return 1
    gib = mem_available_kib / (1024 * 1024)
    if gib < 8.0:
        return 1
    if gib < 16.0:
        return 2
    return 4


def _git_output(repo_root: Path, args: list[str], fallback: str = "") -> str:
    try:
        proc = subprocess.run(
            ["git", *args],
            cwd=repo_root,
            capture_output=True,
            text=True,
            check=False,
        )
    except OSError:
        return fallback
    if proc.returncode != 0:
        return fallback
    return proc.stdout.strip()


def build_event_payload(
    *,
    event: str,
    repo_full_name: str,
    base_ref: str,
    base_sha: str,
    head_ref: str,
    head_sha: str,
    pr_number: int,
    pr_title: str,
    pr_body: str,
) -> dict[str, Any]:
    """Construct a deterministic synthetic GitHub event JSON object."""
    if event == "push":
        return {
            "ref": f"refs/heads/{head_ref}",
            "before": base_sha,
            "after": head_sha,
            "repository": {
                "full_name": repo_full_name,
                "name": repo_full_name.split("/")[-1],
                "default_branch": base_ref,
            },
        }
    if event != "pull_request":
        raise ValueError(f"Unsupported event type: {event!r}")
    return {
        "action": "synchronize",
        "number": pr_number,
        "pull_request": {
            "number": pr_number,
            "title": pr_title,
            "body": pr_body,
            "state": "open",
            "draft": False,
            "base": {
                "ref": base_ref,
                "sha": base_sha,
                "repo": {"full_name": repo_full_name},
            },
            "head": {
                "ref": head_ref,
                "sha": head_sha,
                "repo": {"full_name": repo_full_name},
            },
        },
        "repository": {
            "full_name": repo_full_name,
            "name": repo_full_name.split("/")[-1],
            "default_branch": base_ref,
        },
    }


def collect_git_state(
    repo_root: Path, base_ref: str = "main"
) -> tuple[str, str, str, str, str]:
    """Collect (repo_full_name, base_sha, head_ref, head_sha, head_subject)."""
    head_sha = _git_output(repo_root, ["rev-parse", "HEAD"], fallback="0" * 40)
    head_ref = _git_output(
        repo_root, ["rev-parse", "--abbrev-ref", "HEAD"], fallback="local"
    )
    if head_ref == "HEAD":
        head_ref = "detached"
    base_sha = _git_output(
        repo_root, ["rev-parse", f"origin/{base_ref}"], fallback=""
    )
    if not base_sha:
        base_sha = _git_output(repo_root, ["rev-parse", "HEAD~1"], fallback=head_sha)
    head_subject = _git_output(
        repo_root, ["log", "-1", "--format=%s"], fallback="local act CI run"
    )
    remote = _git_output(repo_root, ["remote", "get-url", "origin"], fallback="")
    repo_full_name = _parse_repo_slug(remote) or "local/ElysianFields"
    return repo_full_name, base_sha, head_ref, head_sha, head_subject


def _parse_repo_slug(remote_url: str) -> str:
    url = remote_url.strip().rstrip("/")
    if url.endswith(".git"):
        url = url[:-4]
    if "github.com:" in url:
        return url.split("github.com:", 1)[1].lstrip("/")
    if "github.com/" in url:
        return url.split("github.com/", 1)[1].lstrip("/")
    return ""


def resolve_jobs(
    *,
    preset: str | None,
    workflow: str | None,
    job: str | None,
    shard: int | None,
    extra_matrix: list[str],
    event: str,
) -> list[tuple[JobSpec, list[str]]]:
    """Resolve requested preset or custom workflow/job into (JobSpec, matrix_flags)."""
    if workflow or job:
        if not (workflow and job):
            raise ValueError("Both --workflow and --job are required together.")
        if preset is not None:
            raise ValueError("Do not combine --preset with --workflow/--job.")
        matrix_flags = list(extra_matrix)
        if shard is not None:
            if shard < 1:
                raise ValueError("--shard must be >= 1.")
            matrix_flags.append(f"shard:{shard}")
        return [(JobSpec(workflow=workflow, job=job, event=event), matrix_flags)]

    chosen = preset or "fast"
    if chosen not in PRESETS:
        valid = ", ".join(sorted(PRESETS))
        raise ValueError(f"Unknown preset {chosen!r}. Valid presets: {valid}")

    specs = PRESETS[chosen]
    resolved: list[tuple[JobSpec, list[str]]] = []
    for spec in specs:
        matrix_flags = list(extra_matrix)
        if shard is not None:
            if spec.max_shard == 0:
                raise ValueError(f"Preset {chosen!r} does not accept --shard.")
            if shard < 1 or shard > spec.max_shard:
                raise ValueError(
                    f"--shard for preset {chosen!r} must be in 1..={spec.max_shard}, got {shard}."
                )
            matrix_flags.append(f"shard:{shard}")
        elif spec.default_shard is not None and not any(
            m.startswith("shard:") for m in matrix_flags
        ):
            matrix_flags.append(f"shard:{spec.default_shard}")
        resolved.append((spec, matrix_flags))
    return resolved


def detect_git_common_dir(repo_root: Path) -> Path | None:
    """Return the shared .git dir when repo_root is a linked git worktree."""
    dot_git = repo_root / ".git"
    if not dot_git.is_file():
        return None
    common = _git_output(repo_root, ["rev-parse", "--git-common-dir"], fallback="")
    if not common:
        return None
    common_path = Path(common)
    if not common_path.is_absolute():
        common_path = (repo_root / common_path).resolve()
    else:
        common_path = common_path.resolve()
    if not common_path.is_dir():
        return None
    return common_path


def build_act_argv(
    *,
    act_cmd: list[str],
    spec: JobSpec,
    event_file: Path,
    runner_image: str,
    memory: str,
    cpus: int,
    cargo_build_jobs: int,
    action_cache: Path,
    cargo_registry_cache: Path,
    target_cache: Path,
    matrix_flags: list[str],
    env_pairs: list[str],
    git_common_dir: Path | None = None,
) -> list[str]:
    """Build the full act subprocess argv with caches and RAM/CPU guardrails."""
    mount_parts = [
        f"--memory={memory}",
        f"--cpus={cpus}",
        f"-v {cargo_registry_cache}:/root/.cargo/registry",
        f"-v {target_cache}:{CONTAINER_TARGET_DIR}",
    ]
    if git_common_dir is not None:
        mount_parts.append(f"-v {git_common_dir}:{git_common_dir}:ro")
    container_opts = " ".join(mount_parts)
    argv = [
        *act_cmd,
        spec.event,
        "-W",
        spec.workflow,
        "-j",
        spec.job,
        "-e",
        str(event_file),
        "-P",
        f"ubuntu-24.04={runner_image}",
        "--action-cache-path",
        str(action_cache),
        "--container-options",
        container_opts,
        "--env",
        f"CARGO_TARGET_DIR={CONTAINER_TARGET_DIR}",
        "--env",
        f"CARGO_BUILD_JOBS={cargo_build_jobs}",
        "--env",
        "CI=true",
    ]
    for item in matrix_flags:
        argv.extend(["--matrix", item])
    for pair in env_pairs:
        argv.extend(["--env", pair])
    return argv


def _expand_path(raw: str) -> Path:
    return Path(os.path.expanduser(raw)).resolve()


def _parse_args(argv: list[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Run GitHub Actions CI workflows locally with act + Docker."
    )
    parser.add_argument(
        "--preset",
        default=None,
        help="Preset to run (default: fast). Use --list to inspect all presets.",
    )
    parser.add_argument(
        "--workflow",
        default=None,
        help="Custom workflow path (e.g. .github/workflows/ci.yml).",
    )
    parser.add_argument(
        "--job",
        default=None,
        help="Custom job ID within --workflow.",
    )
    parser.add_argument(
        "--event",
        choices=("pull_request", "push"),
        default="pull_request",
        help="Synthetic GitHub event type (default: pull_request).",
    )
    parser.add_argument(
        "--shard",
        type=int,
        default=None,
        help="Matrix shard index for rust-native (1..=17) or game-shard (1..=4).",
    )
    parser.add_argument(
        "--matrix",
        action="append",
        default=[],
        help="Extra act --matrix key:value pair (repeatable).",
    )
    parser.add_argument(
        "--env",
        action="append",
        default=[],
        help="Extra container env KEY=VALUE pair (repeatable).",
    )
    parser.add_argument(
        "--base-ref",
        default="main",
        help="Base branch name for synthetic pull_request event (default: main).",
    )
    parser.add_argument(
        "--pr-body-file",
        default=None,
        help="Optional PR body markdown file injected into pull_request.body.",
    )
    parser.add_argument(
        "--pr-number",
        type=int,
        default=9999,
        help="Synthetic pull_request number (default: 9999).",
    )
    parser.add_argument(
        "--pr-title",
        default=None,
        help="Override synthetic pull_request title (defaults to HEAD subject).",
    )
    parser.add_argument(
        "--runner-image",
        default=DEFAULT_RUNNER_IMAGE,
        help=f"Runner container image (default: {DEFAULT_RUNNER_IMAGE}).",
    )
    parser.add_argument(
        "--memory",
        default=DEFAULT_MEMORY,
        help=f"Docker container memory limit (default: {DEFAULT_MEMORY}).",
    )
    parser.add_argument(
        "--cpus",
        type=int,
        default=DEFAULT_CPUS,
        help=f"Docker container CPU limit (default: {DEFAULT_CPUS}).",
    )
    parser.add_argument(
        "--cargo-build-jobs",
        type=int,
        default=None,
        help="Override auto-scaled CARGO_BUILD_JOBS.",
    )
    parser.add_argument(
        "--action-cache-path",
        default=DEFAULT_ACTION_CACHE,
        help=f"Persistent act action cache path (default: {DEFAULT_ACTION_CACHE}).",
    )
    parser.add_argument(
        "--cargo-registry-cache",
        default=DEFAULT_CARGO_REGISTRY_CACHE,
        help=f"Host Cargo registry cache path (default: {DEFAULT_CARGO_REGISTRY_CACHE}).",
    )
    parser.add_argument(
        "--target-cache",
        default=DEFAULT_TARGET_CACHE,
        help=f"Host Cargo target cache path (default: {DEFAULT_TARGET_CACHE}).",
    )
    parser.add_argument(
        "--receipt",
        default=DEFAULT_RECEIPT_REL,
        help=f"Output JSON receipt path (default: {DEFAULT_RECEIPT_REL}).",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print planned act commands and write receipt without running Docker.",
    )
    parser.add_argument(
        "--list",
        action="store_true",
        help="List available presets and exit.",
    )
    return parser.parse_args(argv)


def _format_preset_list() -> str:
    lines = ["Available presets:"]
    for name in sorted(PRESETS):
        items = ", ".join(f"{Path(s.workflow).name}:{s.job}" for s in PRESETS[name])
        lines.append(f"  {name:<16} -> {items}")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    args = _parse_args(argv)
    if args.list:
        print(_format_preset_list())
        return 0
    if args.cpus < 1:
        print("ERROR: --cpus must be >= 1", file=sys.stderr)
        return 2

    repo_root = Path.cwd().resolve()
    try:
        jobs = resolve_jobs(
            preset=args.preset,
            workflow=args.workflow,
            job=args.job,
            shard=args.shard,
            extra_matrix=args.matrix,
            event=args.event,
        )
    except ValueError as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2

    pr_body = ""
    if args.pr_body_file:
        body_path = Path(args.pr_body_file)
        try:
            pr_body = body_path.read_text(encoding="utf-8")
        except OSError as exc:
            print(f"ERROR: failed to read --pr-body-file: {exc}", file=sys.stderr)
            return 2

    mem_kib = read_mem_available_kib()
    build_jobs = (
        args.cargo_build_jobs
        if args.cargo_build_jobs is not None
        else compute_cargo_build_jobs(mem_kib)
    )
    if build_jobs < 1:
        print("ERROR: --cargo-build-jobs must be >= 1", file=sys.stderr)
        return 2

    act_cmd = resolve_act_command()
    repo_full_name, base_sha, head_ref, head_sha, head_subject = collect_git_state(
        repo_root, base_ref=args.base_ref
    )
    payload = build_event_payload(
        event=args.event,
        repo_full_name=repo_full_name,
        base_ref=args.base_ref,
        base_sha=base_sha,
        head_ref=head_ref,
        head_sha=head_sha,
        pr_number=args.pr_number,
        pr_title=args.pr_title or head_subject,
        pr_body=pr_body,
    )

    action_cache = _expand_path(args.action_cache_path)
    cargo_registry_cache = _expand_path(args.cargo_registry_cache)
    target_cache = _expand_path(args.target_cache)
    git_common_dir = detect_git_common_dir(repo_root)
    if not args.dry_run:
        action_cache.mkdir(parents=True, exist_ok=True)
        cargo_registry_cache.mkdir(parents=True, exist_ok=True)
        target_cache.mkdir(parents=True, exist_ok=True)

    receipt_path = Path(args.receipt)
    if not receipt_path.is_absolute():
        receipt_path = repo_root / receipt_path
    receipt_path.parent.mkdir(parents=True, exist_ok=True)

    results: list[dict[str, Any]] = []
    overall_rc = 0
    started_at = dt.datetime.now(dt.timezone.utc).isoformat()

    with tempfile.TemporaryDirectory(prefix="ef-act-event-") as tmp_dir:
        event_file = Path(tmp_dir) / f"{args.event}.json"
        event_file.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")

        for spec, matrix_flags in jobs:
            job_spec = dataclasses.replace(spec, event=args.event)
            cmd = build_act_argv(
                act_cmd=act_cmd,
                spec=job_spec,
                event_file=event_file,
                runner_image=args.runner_image,
                memory=args.memory,
                cpus=args.cpus,
                cargo_build_jobs=build_jobs,
                action_cache=action_cache,
                cargo_registry_cache=cargo_registry_cache,
                target_cache=target_cache,
                matrix_flags=matrix_flags,
                env_pairs=args.env,
                git_common_dir=git_common_dir,
            )
            entry: dict[str, Any] = {
                "workflow": job_spec.workflow,
                "job": job_spec.job,
                "matrix": matrix_flags,
                "command": cmd,
                "dry_run": bool(args.dry_run),
            }
            if args.dry_run:
                print(f"[dry-run] {job_spec.workflow}:{job_spec.job}")
                print("  " + " ".join(cmd))
                entry["returncode"] = 0
                entry["duration_s"] = 0.0
                results.append(entry)
                continue

            print(f"[run] {job_spec.workflow}:{job_spec.job}")
            t0 = time.monotonic()
            proc = subprocess.run(cmd, cwd=repo_root, check=False)
            elapsed = round(time.monotonic() - t0, 3)
            entry["returncode"] = proc.returncode
            entry["duration_s"] = elapsed
            results.append(entry)
            print(
                f"[done] {job_spec.workflow}:{job_spec.job} "
                f"rc={proc.returncode} elapsed={elapsed:.3f}s"
            )
            if proc.returncode != 0:
                overall_rc = proc.returncode
                break

    receipt = {
        "schema_version": 1,
        "started_at": started_at,
        "preset": args.preset or ("custom" if args.workflow else "fast"),
        "event": args.event,
        "repo_full_name": repo_full_name,
        "base_ref": args.base_ref,
        "base_sha": base_sha,
        "head_ref": head_ref,
        "head_sha": head_sha,
        "runner_image": args.runner_image,
        "memory": args.memory,
        "cpus": args.cpus,
        "mem_available_kib": mem_kib,
        "cargo_build_jobs": build_jobs,
        "dry_run": bool(args.dry_run),
        "returncode": overall_rc,
        "jobs": results,
    }
    receipt_path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
    return overall_rc


if __name__ == "__main__":
    raise SystemExit(main())
