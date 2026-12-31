#!/usr/bin/env python3
"""Unit tests for scripts/check_fixture_parity.py."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

SCRIPTS_DIR = Path(__file__).resolve().parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import check_fixture_parity as parity  # noqa: E402


class FixtureParityTests(unittest.TestCase):
    def test_self_test_passes(self) -> None:
        self.assertEqual(parity.run_self_test(), [])

    def test_repo_parity_passes_standalone(self) -> None:
        self.assertEqual(parity.check_repo_parity(parity.REPO_ROOT), [])

    def test_manifest_validation_rejects_traversal_and_zero_versions(self) -> None:
        base = json.loads((parity.REPO_ROOT / "examples/bench.json").read_text(encoding="utf-8"))
        self.assertEqual(parity.validate_manifest_dict(base, "base"), [])

        for bad_id in [".", "..", "a..b", "../escape", "a/b", "a\\b", ".dot", "-dash", "_under", "abc\n"]:
            mutated = json.loads(json.dumps(base))
            mutated["bench_id"] = bad_id
            errs = parity.validate_manifest_dict(mutated, "bad_id")
            self.assertTrue(errs, f"expected bench_id {bad_id!r} to be rejected")

        for zero_ver in ["0", "0.0", "0.0.0", "00.00", "0.", ".0", "0..0", "..."]:
            mutated = json.loads(json.dumps(base))
            mutated["version"] = zero_ver
            errs = parity.validate_manifest_dict(mutated, "zero_ver")
            self.assertTrue(any("must not be zero" in e for e in errs), f"{zero_ver!r}: {errs}")

        for bad_ver in ["", ".", "..", "1..0", ".1", "-1.0", "1/0"]:
            mutated = json.loads(json.dumps(base))
            mutated["version"] = bad_ver
            errs = parity.validate_manifest_dict(mutated, "bad_ver")
            self.assertTrue(any("invalid version" in e for e in errs), f"{bad_ver!r}: {errs}")

    def test_request_work_version_fits_rust_u64(self) -> None:
        manifest = json.loads((parity.REPO_ROOT / "examples/bench.json").read_text(encoding="utf-8"))
        request = json.loads((parity.REPO_ROOT / "examples/request.json").read_text(encoding="utf-8"))
        for value in (1, (1 << 64) - 1):
            with self.subTest(value=value):
                req = {**request, "work_version": value}
                self.assertEqual(parity.validate_request_against_manifest(req, manifest, "req"), [])
        for value in (True, 0, -1, 1.0, "1", 1 << 64):
            with self.subTest(value=value):
                req = {**request, "work_version": value}
                errors = parity.validate_request_against_manifest(req, manifest, "req")
                self.assertTrue(any("work_version" in e for e in errors), errors)

    def test_request_capability_checks_type_before_membership(self) -> None:
        manifest = json.loads((parity.REPO_ROOT / "examples/bench.json").read_text(encoding="utf-8"))
        request = json.loads((parity.REPO_ROOT / "examples/request.json").read_text(encoding="utf-8"))
        for value in ([], {}, None, True, 1, "bad id"):
            with self.subTest(value=value):
                req = {**request, "capability": value}
                errors = parity.validate_request_against_manifest(req, manifest, "req")
                self.assertEqual(errors, [f"req: invalid capability {value!r}"])
        request["capability"] = "config-demo:unknown"
        errors = parity.validate_request_against_manifest(request, manifest, "req")
        self.assertTrue(any("not in" in e for e in errors), errors)

    def test_fixture_parse_errors_are_reported_by_path(self) -> None:
        root = parity.REPO_ROOT
        request = json.loads((root / "examples/request.json").read_text(encoding="utf-8"))
        request["work_version"] = "LONG_INTEGER"
        oversized = json.dumps(request).encode().replace(b'"LONG_INTEGER"', b"9" * 5000)
        fixtures = {
            root / "examples/request.json": oversized,
            root / "examples/request-audit-recheck.json": b"{",
            root / "examples/bench-alt.json": b"\xff",
        }
        read_bytes = Path.read_bytes

        def read_fixture(path: Path) -> bytes:
            return fixtures[path] if path in fixtures else read_bytes(path)

        with patch.object(Path, "read_bytes", read_fixture):
            errors = parity.check_repo_parity(root)
        self.assertEqual(len(errors), 3, errors)
        for path in fixtures:
            label = path.relative_to(root).as_posix()
            self.assertTrue(any(err.startswith(label + ":") for err in errors), errors)
        # Python builds without a digit limit reach the u64 check instead.
        self.assertTrue(any("invalid request JSON" in e or "work_version" in e
                            for e in errors if e.startswith("examples/request.json:")), errors)

    def test_cross_repo_workbenches_v1_parity_and_drift_detection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            wb_path = Path(tmp) / "workbenches-v1.json"
            wb = {
                "bench_725": {
                    "bench_id": "parity-725",
                    "manifest_version": "0.1.0",
                    "manifest_sha256": parity.PINNED_FIXTURES["bench_725"]["manifest_sha256"],
                },
                "bench_lean4": {
                    "bench_id": "lean4-proof",
                    "manifest_version": "0.1.0",
                    "manifest_sha256": parity.PINNED_FIXTURES["bench_lean4"]["manifest_sha256"],
                },
            }
            wb_path.write_text(json.dumps(wb), encoding="utf-8")
            self.assertEqual(
                parity.check_repo_parity(parity.REPO_ROOT, workbenches_v1_path=wb_path),
                [],
            )

            # Mutate digest -> must detect drift
            wb["bench_725"]["manifest_sha256"] = "0" * 64
            wb_path.write_text(json.dumps(wb), encoding="utf-8")
            errs = parity.check_repo_parity(parity.REPO_ROOT, workbenches_v1_path=wb_path)
            self.assertTrue(any("cross-repo drift (bench_725)" in e for e in errs), errs)

    def test_cross_repo_verifier_lanes_parity_and_drift_detection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            lanes_path = Path(tmp) / "verifier-lanes-v1.json"
            lanes = {
                "schema_version": 1,
                "lean_lanes": [
                    {"lane": "L1", "capability": "lean4:l1", "delivery_kind": "leaf_proof"},
                    {"lane": "L1_GLUE", "capability": "lean4:l1-glue", "delivery_kind": "decomposition"},
                ],
                "parity_capabilities": sorted(parity.CANONICAL_VERIFIER_LANE_CAPABILITIES),
            }
            lanes_path.write_text(json.dumps(lanes), encoding="utf-8")
            self.assertEqual(
                parity.check_repo_parity(parity.REPO_ROOT, verifier_lanes_path=lanes_path),
                [],
            )

            # Drop lean4:l1-glue -> must detect drift
            lanes["parity_capabilities"] = [
                c for c in lanes["parity_capabilities"] if c != "lean4:l1-glue"
            ]
            lanes_path.write_text(json.dumps(lanes), encoding="utf-8")
            errs = parity.check_repo_parity(parity.REPO_ROOT, verifier_lanes_path=lanes_path)
            self.assertTrue(any("lean4:l1-glue" in e for e in errs), errs)

    def test_cli_main_succeeds_with_self_test(self) -> None:
        self.assertEqual(parity.main(["--self-test"]), 0)


if __name__ == "__main__":
    unittest.main()
