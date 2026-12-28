#!/usr/bin/env python3
"""Unit tests for scripts/check_proof_ratchet.py."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parent
SCRIPT_PATH = SCRIPTS_DIR / "check_proof_ratchet.py"
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import check_proof_ratchet as ratchet  # noqa: E402


def _write(root: Path, rel: str, content: str) -> Path:
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding="utf-8")
    return path


def _make_clean_repo(root: Path) -> None:
    _write(
        root,
        "crates/ef-alpha/src/lib.rs",
        "#![forbid(unsafe_code)]\n"
        "#[cfg(kani)]\n"
        "#[kani::proof]\n"
        "fn verify_alpha() {}\n",
    )
    _write(
        root,
        "crates/ef-beta/src/lib.rs",
        "#![forbid(unsafe_code)]\n"
        "pub fn add(a: u32, b: u32) -> u32 { a + b }\n",
    )
    _write(
        root,
        "formal/verus/sample.rs",
        "verus! {\n"
        "proof fn lemma_a() {}\n"
        "proof fn lemma_b() {}\n"
        "}\n",
    )
    _write(
        root,
        "formal/lean/Sample.lean",
        "theorem sample_one : True := trivial\n"
        "theorem sample_two (n : Nat) : n = n := rfl\n",
    )
    _write(
        root,
        "formal/proof-ratchet.json",
        json.dumps(
            {
                "schema_version": 1,
                "kani_harnesses": 1,
                "verus_proof_fns": 2,
                "lean_theorems": 2,
            },
            indent=2,
        )
        + "\n",
    )
    _write(
        root,
        "formal/tcb-ratchet.json",
        json.dumps(
            {
                "schema_version": 1,
                "forbid_unsafe_game_crates": 2,
                "protected_crates": ["ef-alpha", "ef-beta"],
            },
            indent=2,
        )
        + "\n",
    )


class TestCheckProofRatchet(unittest.TestCase):
    def test_clean_repo_passes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertTrue(ok)
            self.assertEqual(
                report["counts"],
                {
                    "kani_harnesses": 1,
                    "verus_proof_fns": 2,
                    "lean_theorems": 2,
                    "forbid_unsafe_game_crates": 2,
                },
            )
            self.assertEqual(report["escapes"], [])
            self.assertEqual(report["regressions"], [])

    def test_rejects_kani_assume(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "crates/ef-alpha/src/bad.rs",
                "fn h() { kani::assume(true); }\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            self.assertEqual(len(report["escapes"]), 1)
            self.assertEqual(report["escapes"][0]["rule"], "kani::assume")

    def test_rejects_kani_any_where_and_stubs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "crates/ef-alpha/src/stubs.rs",
                "#[kani::stub(foo, bar)]\n"
                "#[kani::stub_verified(baz)]\n"
                "fn h() { let _x: u8 = kani::any_where(|v| *v > 0); }\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            rules = {item["rule"] for item in report["escapes"]}
            self.assertEqual(
                rules, {"kani::stub", "kani::stub_verified", "kani::any_where"}
            )
            self.assertEqual(len(report["escapes"]), 3)

    def test_rejects_verus_admit_assume_external_body(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "formal/verus/bad.rs",
                "#[verifier::external_body]\n"
                "proof fn bad() {\n"
                "    assume(false);\n"
                "    admit();\n"
                "}\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            rules = {item["rule"] for item in report["escapes"]}
            self.assertEqual(
                rules, {"verifier::external_body", "assume(", "admit("}
            )

    def test_rejects_lean_sorry_and_axiom(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "formal/lean/Bad.lean",
                "axiom magic : False\n"
                "theorem broken : False := sorry\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            rules = {item["rule"] for item in report["escapes"]}
            self.assertEqual(rules, {"axiom", "sorry"})

    def test_ignores_escapes_in_comments_and_strings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "crates/ef-alpha/src/docs.rs",
                "//! Forbids kani::assume and kani::stub_verified.\n"
                "/* nested /* kani::any_where */ comment */\n"
                "pub const MSG: &str = \"no kani::assume\";\n",
            )
            _write(
                root,
                "formal/lean/Notes.lean",
                "-- Never use sorry or axiom in proofs.\n"
                "/- nested /- sorry -/ note -/\n"
                "def note : String := \"axiom free\"\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertTrue(ok)
            self.assertEqual(report["escapes"], [])

    def test_skips_target_directory(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "crates/ef-alpha/target/debug/gen.rs",
                "#[kani::proof]\nfn bad() { kani::assume(false); }\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertTrue(ok)
            self.assertEqual(report["counts"]["kani_harnesses"], 1)
            self.assertEqual(report["escapes"], [])

    def test_rejects_kani_count_drop(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "crates/ef-alpha/src/lib.rs",
                "#![forbid(unsafe_code)]\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            self.assertTrue(
                any("kani_harnesses" in msg for msg in report["regressions"])
            )

    def test_rejects_verus_and_lean_count_drops(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(root, "formal/verus/sample.rs", "verus! { proof fn only_one() {} }\n")
            _write(root, "formal/lean/Sample.lean", "theorem only_one : True := trivial\n")
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            self.assertTrue(
                any("verus_proof_fns" in msg for msg in report["regressions"])
            )
            self.assertTrue(
                any("lean_theorems" in msg for msg in report["regressions"])
            )

    def test_rejects_missing_forbid_unsafe_even_if_replaced(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            # Remove forbid(unsafe_code) from ef-beta, add a new crate ef-gamma so
            # the raw count stays at 2. Must still fail closed!
            _write(root, "crates/ef-beta/src/lib.rs", "pub fn add(a: u32, b: u32) -> u32 { a + b }\n")
            _write(root, "crates/ef-gamma/src/lib.rs", "#![forbid(unsafe_code)]\n")
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
            )
            self.assertFalse(ok)
            self.assertEqual(report["missing_protected_crates"], ["ef-beta"])

    def test_update_ratchets_up_monotonically(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(
                root,
                "crates/ef-gamma/src/lib.rs",
                "#![forbid(unsafe_code)]\n"
                "#[kani::proof]\n"
                "fn verify_gamma() {}\n",
            )
            _write(
                root,
                "formal/verus/extra.rs",
                "verus! { proof fn lemma_c() {} }\n",
            )
            _write(
                root,
                "formal/lean/Extra.lean",
                "theorem extra_thm : True := trivial\n",
            )
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
                update=True,
            )
            self.assertTrue(ok)
            self.assertTrue(report["updated"])

            proof_json = json.loads(
                (root / "formal/proof-ratchet.json").read_text(encoding="utf-8")
            )
            tcb_json = json.loads(
                (root / "formal/tcb-ratchet.json").read_text(encoding="utf-8")
            )
            self.assertEqual(proof_json["kani_harnesses"], 2)
            self.assertEqual(proof_json["verus_proof_fns"], 3)
            self.assertEqual(proof_json["lean_theorems"], 3)
            self.assertEqual(tcb_json["forbid_unsafe_game_crates"], 3)
            self.assertEqual(
                tcb_json["protected_crates"], ["ef-alpha", "ef-beta", "ef-gamma"]
            )

    def test_update_refuses_to_lower_baseline_or_mask_escape(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            _write(root, "formal/lean/Bad.lean", "theorem bad : False := sorry\n")
            ok, report = ratchet.evaluate(
                root,
                root / "formal/proof-ratchet.json",
                root / "formal/tcb-ratchet.json",
                update=True,
            )
            self.assertFalse(ok)
            self.assertFalse(report["updated"])
            proof_json = json.loads(
                (root / "formal/proof-ratchet.json").read_text(encoding="utf-8")
            )
            self.assertEqual(proof_json["lean_theorems"], 2)

    def test_cli_json_output_exit_codes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _make_clean_repo(root)
            proc = subprocess.run(
                [sys.executable, str(SCRIPT_PATH), "--root", str(root), "--json"],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 0, msg=proc.stderr)
            payload = json.loads(proc.stdout)
            self.assertTrue(payload["ok"])
            self.assertEqual(payload["counts"]["kani_harnesses"], 1)

            _write(root, "formal/lean/Fail.lean", "theorem f : False := sorry\n")
            proc_fail = subprocess.run(
                [sys.executable, str(SCRIPT_PATH), "--root", str(root), "--json"],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc_fail.returncode, 1)
            fail_payload = json.loads(proc_fail.stdout)
            self.assertFalse(fail_payload["ok"])
            self.assertEqual(len(fail_payload["escapes"]), 1)

    def test_missing_baseline_fails_closed_with_json(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            proc = subprocess.run(
                [sys.executable, str(SCRIPT_PATH), "--root", str(root), "--json"],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(proc.returncode, 1)
            payload = json.loads(proc.stdout)
            self.assertFalse(payload["ok"])
            self.assertIn("Missing baseline file", payload["error"])

    def test_rust_char_byte_literals_lifetimes_raw_strings_and_comments(self) -> None:
        src = (
            "pub fn parse<'a, 'static_like>(s: &'a str, b: u8) -> bool {\n"
            "    let _q1 = '\"';\n"
            "    let _q2 = b'\"';\n"
            "    let _esc = '\\'';\n"
            "    let _hex = '\\x22';\n"
            "    let _uni = '\\u{22}';\n"
            '    let _raw = r#"#[kani::proof] kani::assume(false)"#;\n'
            '    let _braw = br##"quote " inside"##;\n'
            "    // #[kani::proof] kani::assume(true)\n"
            "    /* nested /* block */ #[kani::proof] */\n"
            "    let _ = (s, b);\n"
            "    true\n"
            "}\n"
            "#[cfg(kani)]\n"
            "mod k {\n"
            "    #[kani::proof]\n"
            "    fn real_harness() {}\n"
            "}\n"
        )
        stripped = ratchet._strip_rust_comments_and_strings(src)
        self.assertIn("<'a, 'static_like>", stripped)
        self.assertIn("&'a str", stripped)
        self.assertEqual(stripped.count("\n"), src.count("\n"))
        self.assertEqual(len(ratchet.KANI_PROOF_RE.findall(stripped)), 1)
        for _rule, pat in ratchet.RUST_ESCAPES:
            self.assertIsNone(pat.search(stripped))

    def test_rust_quote_char_literal_does_not_mask_escape_in_harness(self) -> None:
        src = (
            "fn helper(c: char) -> bool { c == '\"' }\n"
            "#[kani::proof]\n"
            "fn bad_harness() {\n"
            "    kani::assume(helper('a'));\n"
            "}\n"
        )
        stripped = ratchet._strip_rust_comments_and_strings(src)
        self.assertEqual(len(ratchet.KANI_PROOF_RE.findall(stripped)), 1)
        escape_rules = [
            rule for rule, pat in ratchet.RUST_ESCAPES if pat.search(stripped)
        ]
        self.assertEqual(escape_rules, ["kani::assume"])

    def test_rust_raw_string_identifier_prefix_not_mistaken(self) -> None:
        src = 'fn bar_r() {} let x = "hi"; #[kani::proof] fn h() {}\n'
        stripped = ratchet._strip_rust_comments_and_strings(src)
        self.assertIn("fn bar_r()", stripped)
        self.assertEqual(len(ratchet.KANI_PROOF_RE.findall(stripped)), 1)


if __name__ == "__main__":
    unittest.main()
