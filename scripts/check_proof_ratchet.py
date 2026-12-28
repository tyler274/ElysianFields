#!/usr/bin/env python3
"""Monotonic formal-verification proof and TCB ratchet checker.

Scans:
  - ``crates/**/*.rs`` (skipping ``target/``) for Kani proof harnesses and
    forbidden proof escapes.
  - ``formal/verus/*.rs`` for Verus ``proof fn`` counts and forbidden escapes.
  - ``formal/lean/*.lean`` for Lean 4 ``theorem`` counts and forbidden escapes.
  - ``crates/ef-*/src/lib.rs`` for ``#![forbid(unsafe_code)]`` coverage.

Compares observed counts against ``formal/proof-ratchet.json`` and
``formal/tcb-ratchet.json``. Fails closed on any escape, regression below a
baseline count, or loss of ``#![forbid(unsafe_code)]`` on a protected crate.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any

DEFAULT_PROOF_BASELINE = Path("formal/proof-ratchet.json")
DEFAULT_TCB_BASELINE = Path("formal/tcb-ratchet.json")

KANI_PROOF_RE = re.compile(r"#\s*\[\s*kani\s*::\s*proof\s*\]")
VERUS_PROOF_FN_RE = re.compile(r"\bproof\s+fn\b")
LEAN_THEOREM_RE = re.compile(r"\btheorem\s+[A-Za-z_][A-Za-z0-9_'.]*")
FORBID_UNSAFE_RE = re.compile(r"#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]")

RUST_ESCAPES: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("kani::assume", re.compile(r"\bkani\s*::\s*assume\b")),
    ("kani::any_where", re.compile(r"\bkani\s*::\s*any_where\b")),
    ("kani::stub_verified", re.compile(r"\bkani\s*::\s*stub_verified\b")),
    ("kani::stub", re.compile(r"\bkani\s*::\s*stub\b")),
    (
        "verifier::external_body",
        re.compile(r"#\s*\[\s*verifier\s*::\s*external_body\s*\]"),
    ),
)

VERUS_ESCAPES: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("assume(", re.compile(r"\bassume\s*\(")),
    ("admit(", re.compile(r"\badmit\s*\(")),
    (
        "verifier::external_body",
        re.compile(r"#\s*\[\s*verifier\s*::\s*external_body\s*\]"),
    ),
)

LEAN_ESCAPES: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("sorry", re.compile(r"\bsorry\b")),
    ("axiom", re.compile(r"\baxiom\b")),
)


@dataclass(frozen=True)
class EscapeFinding:
    path: str
    line: int
    rule: str
    snippet: str

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "line": self.line,
            "rule": self.rule,
            "snippet": self.snippet,
        }


def _match_rust_raw_string_start(source: str, i: int) -> tuple[int, int] | None:
    """Return ``(quote_index, hash_count)`` if ``source[i:]`` starts a raw string."""
    n = len(source)
    if i > 0 and (source[i - 1].isalnum() or source[i - 1] == "_"):
        return None
    if source[i] == "r":
        j = i + 1
    elif source[i] in ("b", "c") and i + 1 < n and source[i + 1] == "r":
        j = i + 2
    else:
        return None
    hashes = 0
    while j < n and source[j] == "#":
        hashes += 1
        j += 1
    if j < n and source[j] == '"':
        return j, hashes
    return None


def _match_rust_char_literal_end(source: str, i: int) -> int | None:
    """Return exclusive end index if ``source[i:]`` starts a Rust char/byte literal.

    Lifetimes such as ``'a`` and ``'static`` return ``None`` so they never enter
    literal stripping mode.
    """
    n = len(source)
    if source[i] != "'" or i + 1 >= n:
        return None
    c1 = source[i + 1]
    if c1 == "\n" or c1 == "'":
        return None
    if c1 == "\\":
        if i + 2 >= n:
            return None
        esc = source[i + 2]
        if esc == "x":
            j = i + 5
        elif esc == "u" and i + 3 < n and source[i + 3] == "{":
            close = source.find("}", i + 4)
            if close == -1 or close - (i + 4) > 10:
                return None
            j = close + 1
        else:
            j = i + 3
        if j < n and source[j] == "'":
            return j + 1
        return None
    if i + 2 < n and source[i + 2] == "'":
        return i + 3
    return None


def _strip_rust_comments_and_strings(source: str) -> str:
    """Replace Rust comments, strings, raw strings, and char/byte literals with spaces.

    Preserves newline characters so reported line numbers stay exact.
    """
    out: list[str] = []
    i = 0
    n = len(source)
    block_depth = 0
    in_line_comment = False
    in_string = False

    while i < n:
        ch = source[i]
        nxt = source[i + 1] if i + 1 < n else ""

        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
                out.append("\n")
            else:
                out.append(" ")
            i += 1
            continue

        if block_depth > 0:
            if ch == "/" and nxt == "*":
                block_depth += 1
                out.extend((" ", " "))
                i += 2
            elif ch == "*" and nxt == "/":
                block_depth -= 1
                out.extend((" ", " "))
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
            continue

        if in_string:
            if ch == "\\" and i + 1 < n:
                out.append(" ")
                out.append("\n" if nxt == "\n" else " ")
                i += 2
            elif ch == '"':
                in_string = False
                out.append(" ")
                i += 1
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
            continue

        if ch == "/" and nxt == "/":
            in_line_comment = True
            out.extend((" ", " "))
            i += 2
            continue
        if ch == "/" and nxt == "*":
            block_depth = 1
            out.extend((" ", " "))
            i += 2
            continue
        raw_match = _match_rust_raw_string_start(source, i)
        if raw_match is not None:
            quote_idx, hashes = raw_match
            closing = '"' + ("#" * hashes)
            end_idx = source.find(closing, quote_idx + 1)
            stop = n if end_idx == -1 else end_idx + len(closing)
            for k in range(i, stop):
                out.append("\n" if source[k] == "\n" else " ")
            i = stop
            continue
        char_end = _match_rust_char_literal_end(source, i)
        if char_end is not None:
            for k in range(i, char_end):
                out.append("\n" if source[k] == "\n" else " ")
            i = char_end
            continue
        if ch == '"':
            in_string = True
            out.append(" ")
            i += 1
            continue

        out.append(ch)
        i += 1

    return "".join(out)


def _strip_lean_comments_and_strings(source: str) -> str:
    """Replace Lean 4 comments (``--``, nested ``/- -/``) and strings with spaces."""
    out: list[str] = []
    i = 0
    n = len(source)
    block_depth = 0
    in_line_comment = False
    in_string = False

    while i < n:
        ch = source[i]
        nxt = source[i + 1] if i + 1 < n else ""

        if in_line_comment:
            if ch == "\n":
                in_line_comment = False
                out.append("\n")
            else:
                out.append(" ")
            i += 1
            continue

        if block_depth > 0:
            if ch == "/" and nxt == "-":
                block_depth += 1
                out.extend((" ", " "))
                i += 2
            elif ch == "-" and nxt == "/":
                block_depth -= 1
                out.extend((" ", " "))
                i += 2
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
            continue

        if in_string:
            if ch == "\\" and i + 1 < n:
                out.append(" ")
                out.append("\n" if nxt == "\n" else " ")
                i += 2
            elif ch == '"':
                in_string = False
                out.append(" ")
                i += 1
            elif ch == "\n":
                out.append("\n")
                i += 1
            else:
                out.append(" ")
                i += 1
            continue

        if ch == "-" and nxt == "-":
            in_line_comment = True
            out.extend((" ", " "))
            i += 2
            continue
        if ch == "/" and nxt == "-":
            block_depth = 1
            out.extend((" ", " "))
            i += 2
            continue
        if ch == '"':
            in_string = True
            out.append(" ")
            i += 1
            continue

        out.append(ch)
        i += 1

    return "".join(out)


def _find_escapes(
    rel_path: str,
    raw_text: str,
    stripped_text: str,
    rules: tuple[tuple[str, re.Pattern[str]], ...],
) -> list[EscapeFinding]:
    findings: list[EscapeFinding] = []
    raw_lines = raw_text.splitlines()
    for line_no, stripped_line in enumerate(stripped_text.splitlines(), start=1):
        # Track the first matched rule span so overlapping tokens such as
        # `kani::stub_verified` are not double-reported as `kani::stub`.
        matched_spans: list[tuple[int, int]] = []
        for rule_name, regex in rules:
            for match in regex.finditer(stripped_line):
                span = match.span()
                if any(
                    span[0] < existing[1] and existing[0] < span[1]
                    for existing in matched_spans
                ):
                    continue
                matched_spans.append(span)
                snippet = (
                    raw_lines[line_no - 1].strip()
                    if line_no - 1 < len(raw_lines)
                    else ""
                )
                findings.append(
                    EscapeFinding(
                        path=rel_path,
                        line=line_no,
                        rule=rule_name,
                        snippet=snippet,
                    )
                )
    return findings


def _iter_crate_rs_files(root: Path) -> list[Path]:
    crates_dir = root / "crates"
    if not crates_dir.is_dir():
        return []
    files: list[Path] = []
    for path in sorted(crates_dir.rglob("*.rs")):
        if not path.is_file():
            continue
        rel_parts = path.relative_to(crates_dir).parts
        if "target" in rel_parts:
            continue
        files.append(path)
    return files


def scan_repository(root: Path) -> dict[str, Any]:
    """Scan repository proof artifacts, TCB posture, and forbidden escapes."""
    escapes: list[EscapeFinding] = []
    kani_harnesses = 0
    verus_proof_fns = 0
    lean_theorems = 0
    forbid_unsafe_crates: list[str] = []

    crate_rs_files = _iter_crate_rs_files(root)
    for path in crate_rs_files:
        raw = path.read_text(encoding="utf-8", errors="ignore")
        stripped = _strip_rust_comments_and_strings(raw)
        rel = path.relative_to(root).as_posix()
        kani_harnesses += len(KANI_PROOF_RE.findall(stripped))
        escapes.extend(_find_escapes(rel, raw, stripped, RUST_ESCAPES))

    crates_dir = root / "crates"
    if crates_dir.is_dir():
        for lib_rs in sorted(crates_dir.glob("ef-*/src/lib.rs")):
            if not lib_rs.is_file():
                continue
            raw = lib_rs.read_text(encoding="utf-8", errors="ignore")
            stripped = _strip_rust_comments_and_strings(raw)
            if FORBID_UNSAFE_RE.search(stripped):
                forbid_unsafe_crates.append(lib_rs.parent.parent.name)

    verus_files = (
        sorted(p for p in (root / "formal" / "verus").glob("*.rs") if p.is_file())
        if (root / "formal" / "verus").is_dir()
        else []
    )
    for path in verus_files:
        raw = path.read_text(encoding="utf-8", errors="ignore")
        stripped = _strip_rust_comments_and_strings(raw)
        rel = path.relative_to(root).as_posix()
        verus_proof_fns += len(VERUS_PROOF_FN_RE.findall(stripped))
        escapes.extend(_find_escapes(rel, raw, stripped, VERUS_ESCAPES))

    lean_files = (
        sorted(p for p in (root / "formal" / "lean").glob("*.lean") if p.is_file())
        if (root / "formal" / "lean").is_dir()
        else []
    )
    for path in lean_files:
        raw = path.read_text(encoding="utf-8", errors="ignore")
        stripped = _strip_lean_comments_and_strings(raw)
        rel = path.relative_to(root).as_posix()
        lean_theorems += len(LEAN_THEOREM_RE.findall(stripped))
        escapes.extend(_find_escapes(rel, raw, stripped, LEAN_ESCAPES))

    forbid_unsafe_crates.sort()
    return {
        "counts": {
            "kani_harnesses": kani_harnesses,
            "verus_proof_fns": verus_proof_fns,
            "lean_theorems": lean_theorems,
            "forbid_unsafe_game_crates": len(forbid_unsafe_crates),
        },
        "forbid_unsafe_crates": forbid_unsafe_crates,
        "scanned_files": {
            "crate_rs": len(crate_rs_files),
            "verus_rs": len(verus_files),
            "lean": len(lean_files),
        },
        "escapes": [finding.to_dict() for finding in escapes],
    }


def _load_json(path: Path) -> dict[str, Any]:
    if not path.is_file():
        raise FileNotFoundError(f"Missing baseline file: {path}")
    data = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(data, dict):
        raise ValueError(f"Baseline file must contain a JSON object: {path}")
    return data


def _write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")


def _check_monotonic_count(
    metric: str,
    observed: int,
    baseline: Any,
    regressions: list[str],
) -> None:
    if not isinstance(baseline, int) or isinstance(baseline, bool) or baseline < 0:
        regressions.append(f"{metric}: invalid baseline value {baseline!r}")
        return
    if observed < baseline:
        regressions.append(
            f"{metric}: observed {observed} < baseline {baseline}"
        )


def evaluate(
    root: Path,
    proof_baseline_path: Path,
    tcb_baseline_path: Path,
    update: bool = False,
) -> tuple[bool, dict[str, Any]]:
    scan = scan_repository(root)
    proof_baseline = _load_json(proof_baseline_path)
    tcb_baseline = _load_json(tcb_baseline_path)

    counts = scan["counts"]
    regressions: list[str] = []
    _check_monotonic_count(
        "kani_harnesses",
        counts["kani_harnesses"],
        proof_baseline.get("kani_harnesses"),
        regressions,
    )
    _check_monotonic_count(
        "verus_proof_fns",
        counts["verus_proof_fns"],
        proof_baseline.get("verus_proof_fns"),
        regressions,
    )
    _check_monotonic_count(
        "lean_theorems",
        counts["lean_theorems"],
        proof_baseline.get("lean_theorems"),
        regressions,
    )
    _check_monotonic_count(
        "forbid_unsafe_game_crates",
        counts["forbid_unsafe_game_crates"],
        tcb_baseline.get("forbid_unsafe_game_crates"),
        regressions,
    )

    observed_crates = set(scan["forbid_unsafe_crates"])
    raw_protected = tcb_baseline.get("protected_crates", [])
    missing_protected: list[str] = []
    if not isinstance(raw_protected, list) or not all(
        isinstance(item, str) for item in raw_protected
    ):
        regressions.append("protected_crates: invalid baseline list")
        protected_set: set[str] = set()
    else:
        protected_set = set(raw_protected)
        missing_protected = sorted(protected_set - observed_crates)
        if missing_protected:
            regressions.append(
                "protected_crates: missing #![forbid(unsafe_code)] in "
                + ", ".join(missing_protected)
            )

    escapes = scan["escapes"]
    ok = not escapes and not regressions and not missing_protected
    updated = False

    if update and ok:
        new_proof_baseline = {
            "schema_version": 1,
            "kani_harnesses": max(
                int(proof_baseline["kani_harnesses"]), counts["kani_harnesses"]
            ),
            "verus_proof_fns": max(
                int(proof_baseline["verus_proof_fns"]), counts["verus_proof_fns"]
            ),
            "lean_theorems": max(
                int(proof_baseline["lean_theorems"]), counts["lean_theorems"]
            ),
        }
        new_protected = sorted(protected_set | observed_crates)
        new_tcb_baseline = {
            "schema_version": 1,
            "forbid_unsafe_game_crates": max(
                int(tcb_baseline["forbid_unsafe_game_crates"]),
                counts["forbid_unsafe_game_crates"],
            ),
            "protected_crates": new_protected,
        }
        if new_proof_baseline != proof_baseline:
            _write_json(proof_baseline_path, new_proof_baseline)
            proof_baseline = new_proof_baseline
            updated = True
        if new_tcb_baseline != tcb_baseline:
            _write_json(tcb_baseline_path, new_tcb_baseline)
            tcb_baseline = new_tcb_baseline
            updated = True

    report: dict[str, Any] = {
        "ok": ok,
        "updated": updated,
        "counts": counts,
        "baselines": {
            "proof": proof_baseline,
            "tcb": tcb_baseline,
        },
        "scanned_files": scan["scanned_files"],
        "escapes": escapes,
        "missing_protected_crates": missing_protected,
        "regressions": regressions,
    }
    return ok, report


def _parse_args(argv: list[str] | None) -> argparse.Namespace:
    default_root = Path(__file__).resolve().parent.parent
    parser = argparse.ArgumentParser(
        description="Check monotonic formal-verification proof and TCB ratchets."
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=default_root,
        help="Repository root directory (default: parent of scripts/).",
    )
    parser.add_argument(
        "--proof-baseline",
        type=Path,
        default=None,
        help="Path to proof-ratchet.json (default: <root>/formal/proof-ratchet.json).",
    )
    parser.add_argument(
        "--tcb-baseline",
        type=Path,
        default=None,
        help="Path to tcb-ratchet.json (default: <root>/formal/tcb-ratchet.json).",
    )
    parser.add_argument(
        "--json",
        action="store_true",
        help="Emit machine-readable JSON output.",
    )
    parser.add_argument(
        "--update",
        action="store_true",
        help="Monotonically ratchet baseline counts upward when all checks pass.",
    )
    return parser.parse_args(argv)


def _print_human(report: dict[str, Any]) -> None:
    counts = report["counts"]
    status = "PASS" if report["ok"] else "FAIL"
    print(f"proof-ratchet: {status}")
    print(
        "  counts: "
        f"kani_harnesses={counts['kani_harnesses']}, "
        f"verus_proof_fns={counts['verus_proof_fns']}, "
        f"lean_theorems={counts['lean_theorems']}, "
        f"forbid_unsafe_game_crates={counts['forbid_unsafe_game_crates']}"
    )
    if report["updated"]:
        print("  baselines: updated monotonically")
    if report["escapes"]:
        print(f"  escapes ({len(report['escapes'])}):", file=sys.stderr)
        for item in report["escapes"]:
            print(
                f"    - {item['path']}:{item['line']} [{item['rule']}] {item['snippet']}",
                file=sys.stderr,
            )
    if report["regressions"]:
        print(f"  regressions ({len(report['regressions'])}):", file=sys.stderr)
        for msg in report["regressions"]:
            print(f"    - {msg}", file=sys.stderr)


def main(argv: list[str] | None = None) -> int:
    args = _parse_args(argv)
    root = args.root.resolve()
    proof_baseline_path = (
        args.proof_baseline if args.proof_baseline else root / DEFAULT_PROOF_BASELINE
    )
    tcb_baseline_path = (
        args.tcb_baseline if args.tcb_baseline else root / DEFAULT_TCB_BASELINE
    )

    try:
        ok, report = evaluate(
            root=root,
            proof_baseline_path=proof_baseline_path,
            tcb_baseline_path=tcb_baseline_path,
            update=args.update,
        )
    except (FileNotFoundError, ValueError, json.JSONDecodeError) as exc:
        if args.json:
            print(json.dumps({"ok": False, "error": str(exc)}, indent=2))
        else:
            print(f"proof-ratchet: ERROR: {exc}", file=sys.stderr)
        return 1

    if args.json:
        print(json.dumps(report, indent=2))
    else:
        _print_human(report)

    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
