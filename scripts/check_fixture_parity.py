#!/usr/bin/env python3
"""Offline and cross-repo parity checker for ProofMesh-Bench-Config.

Validates:
1. Canonical protocol identifier (`is_valid_protocol_identifier`) and `zero_version`
   rules across all example/fixture manifests and requests.
2. Pinned fixture parity with `ProofMesh/tests/cross_repo/workbenches-v1.json`
   (and live parity when `--workbenches-v1` is supplied).
3. Canonical capability alignment with `verifier-lanes-v1.json` (and live parity
   when `--verifier-lanes` is supplied).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Any

REPO_ROOT = Path(__file__).resolve().parent.parent

PROTOCOL_ID_RE = re.compile(r"\A[A-Za-z0-9][A-Za-z0-9_.:-]{0,127}\Z")
SHA256_LOWER_RE = re.compile(r"\A[0-9a-f]{64}\Z")

MAX_MANIFEST_BYTES = 64 * 1024
MAX_REQUEST_BYTES = 16 * 1024
MAX_WORK_VERSION = (1 << 64) - 1  # Request.work_version is a u64 in src/lib.rs.
MAX_KINDS = 64
MAX_CAPABILITIES_PER_DELIVERY_KIND = 64

MANIFEST_FIELDS = frozenset(
    {
        "schema_version",
        "bench_id",
        "display_name",
        "version",
        "work_kinds",
        "delivery_kinds",
    }
)
WORK_KIND_FIELDS = frozenset({"label"})
DELIVERY_KIND_FIELDS = frozenset(
    {
        "auto_verify_capability",
        "capabilities",
        "auto_accept_on_verify_pass",
    }
)
REQUEST_FIELDS = frozenset(
    {
        "schema_version",
        "request_id",
        "project_id",
        "bench_id",
        "manifest_version",
        "work_id",
        "work_version",
        "delivery_id",
        "capability",
        "environment_id",
        "content_sha256",
    }
)

# Pinned values matching ProofMesh/tests/cross_repo/workbenches-v1.json
PINNED_FIXTURES: dict[str, dict[str, Any]] = {
    "bench_725": {
        "manifest_file": "tests/fixtures/bench-725.json",
        "request_file": "tests/fixtures/request-725.json",
        "bench_id": "parity-725",
        "manifest_version": "0.1.0",
        "manifest_sha256": "83a88e4efb9beff87cf95e81f02116edd6c0e79c30c6b7c9b9293247d71c3a05",
        "capabilities": ["lab725:holdout-check"],
    },
    "bench_lean4": {
        "manifest_file": "tests/fixtures/bench-lean4.json",
        "request_file": "tests/fixtures/request-lean4.json",
        "bench_id": "lean4-proof",
        "manifest_version": "0.1.0",
        "manifest_sha256": "121a585cdb378a2e12ceca8f25d62edcf9e48e889b6b3518299f67572c65de27",
        "capabilities": ["lean4:l1", "lean4:l1-glue"],
    },
}

# Canonical capability set aligned with ProofMesh/contracts/verifier-lanes-v1.json
CANONICAL_VERIFIER_LANE_CAPABILITIES = frozenset(
    {
        "lean4:l1",
        "lean4:l1-glue",
        "lean4:l1-draft",
        "lean4:axioms",
        "lean4:module-build",
        "lean4:l2",
        "lean4:certificate",
        "lab725:holdout-check",
    }
)

CANONICAL_LEAN4_DELIVERY_CAPABILITIES: dict[str, str] = {
    "leaf_proof": "lean4:l1",
    "decomposition": "lean4:l1-glue",
}


def is_valid_protocol_identifier(value: Any) -> bool:
    if not isinstance(value, str):
        return False
    return bool(PROTOCOL_ID_RE.match(value)) and ".." not in value


def is_zero_version(value: Any) -> bool:
    if not isinstance(value, str) or not value:
        return False
    return all(ch in ("0", ".") for ch in value)


def is_valid_sha256_lower(value: Any) -> bool:
    return isinstance(value, str) and bool(SHA256_LOWER_RE.match(value))


def is_valid_text(value: Any) -> bool:
    if not isinstance(value, str):
        return False
    if not (1 <= len(value) <= 128) or not value.strip():
        return False
    return not any(ord(ch) < 0x20 or ord(ch) == 0x7F or (0x80 <= ord(ch) <= 0x9F) for ch in value)


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_manifest_dict(data: Any, label: str) -> list[str]:
    errors: list[str] = []
    if not isinstance(data, dict):
        return [f"{label}: manifest must be a JSON object"]
    unknown = set(data.keys()) - MANIFEST_FIELDS
    missing = MANIFEST_FIELDS - set(data.keys())
    if unknown:
        errors.append(f"{label}: unknown top-level fields {sorted(unknown)}")
    if missing:
        errors.append(f"{label}: missing top-level fields {sorted(missing)}")
    if errors:
        return errors

    sv = data["schema_version"]
    if type(sv) is not int or sv != 1:
        errors.append(f"{label}: schema_version must be integer 1, got {sv!r}")
    if not is_valid_protocol_identifier(data["bench_id"]):
        errors.append(f"{label}: invalid bench_id {data['bench_id']!r}")
    if not is_valid_text(data["display_name"]):
        errors.append(f"{label}: invalid display_name")

    version = data["version"]
    if version in ("", ".", ".."):
        errors.append(f"{label}: invalid version {version!r}")
    elif is_zero_version(version):
        errors.append(f"{label}: version must not be zero ({version!r})")
    elif not is_valid_protocol_identifier(version):
        errors.append(f"{label}: invalid version {version!r}")

    work_kinds = data["work_kinds"]
    if not isinstance(work_kinds, dict) or not (1 <= len(work_kinds) <= MAX_KINDS):
        errors.append(f"{label}: work_kinds must be an object with 1..={MAX_KINDS} entries")
    else:
        for k, v in work_kinds.items():
            if not is_valid_protocol_identifier(k):
                errors.append(f"{label}: invalid work_kinds key {k!r}")
            if not isinstance(v, dict) or set(v.keys()) != WORK_KIND_FIELDS:
                errors.append(f"{label}: work_kinds.{k} must have exact field 'label'")
            elif not is_valid_text(v["label"]):
                errors.append(f"{label}: invalid work_kinds.{k}.label")

    delivery_kinds = data["delivery_kinds"]
    if not isinstance(delivery_kinds, dict) or not (1 <= len(delivery_kinds) <= MAX_KINDS):
        errors.append(f"{label}: delivery_kinds must be an object with 1..={MAX_KINDS} entries")
    else:
        for k, v in delivery_kinds.items():
            if not is_valid_protocol_identifier(k):
                errors.append(f"{label}: invalid delivery_kinds key {k!r}")
            if not isinstance(v, dict):
                errors.append(f"{label}: delivery_kinds.{k} must be an object")
                continue
            extra_keys = set(v.keys()) - DELIVERY_KIND_FIELDS
            if extra_keys:
                errors.append(f"{label}: delivery_kinds.{k} unknown fields {sorted(extra_keys)}")
            primary = v.get("auto_verify_capability")
            if not is_valid_protocol_identifier(primary):
                errors.append(f"{label}: invalid delivery_kinds.{k}.auto_verify_capability {primary!r}")
            auto_accept = v.get("auto_accept_on_verify_pass", False)
            if type(auto_accept) is not bool or auto_accept is not False:
                errors.append(f"{label}: delivery_kinds.{k}.auto_accept_on_verify_pass must be false or omitted")
            caps = v.get("capabilities", [])
            if not isinstance(caps, list) or len(caps) > MAX_CAPABILITIES_PER_DELIVERY_KIND:
                errors.append(f"{label}: invalid delivery_kinds.{k}.capabilities")
            else:
                seen: set[str] = set()
                for cap in caps:
                    if not is_valid_protocol_identifier(cap):
                        errors.append(f"{label}: invalid capability {cap!r} in delivery_kinds.{k}")
                    elif cap in seen or cap == primary:
                        errors.append(f"{label}: duplicate capability {cap!r} in delivery_kinds.{k}")
                    else:
                        seen.add(cap)
    return errors


def manifest_capabilities(manifest: dict[str, Any]) -> list[str]:
    caps: set[str] = set()
    for dk in manifest["delivery_kinds"].values():
        caps.add(dk["auto_verify_capability"])
        for c in dk.get("capabilities", []):
            caps.add(c)
    return sorted(caps)


def validate_request_against_manifest(
    req: Any, manifest: dict[str, Any], label: str
) -> list[str]:
    errors: list[str] = []
    if not isinstance(req, dict):
        return [f"{label}: request must be a JSON object"]
    unknown = set(req.keys()) - REQUEST_FIELDS
    missing = REQUEST_FIELDS - set(req.keys())
    if unknown:
        errors.append(f"{label}: unknown request fields {sorted(unknown)}")
    if missing:
        errors.append(f"{label}: missing request fields {sorted(missing)}")
    if errors:
        return errors

    sv = req["schema_version"]
    if type(sv) is not int or sv != 1:
        errors.append(f"{label}: schema_version must be integer 1")
    wv = req["work_version"]
    if type(wv) is not int or not 1 <= wv <= MAX_WORK_VERSION:
        errors.append(f"{label}: work_version must be an integer in 1..={MAX_WORK_VERSION}")

    for field in (
        "request_id",
        "project_id",
        "bench_id",
        "manifest_version",
        "work_id",
        "delivery_id",
        "capability",
        "environment_id",
    ):
        if not is_valid_protocol_identifier(req[field]):
            errors.append(f"{label}: invalid {field} {req[field]!r}")

    if not is_valid_sha256_lower(req["content_sha256"]):
        errors.append(f"{label}: invalid content_sha256")

    if req["bench_id"] != manifest["bench_id"]:
        errors.append(f"{label}: bench_id {req['bench_id']!r} != {manifest['bench_id']!r}")
    if req["manifest_version"] != manifest["version"]:
        errors.append(
            f"{label}: manifest_version {req['manifest_version']!r} != {manifest['version']!r}"
        )
    capability = req["capability"]
    if is_valid_protocol_identifier(capability):
        allowed_caps = manifest_capabilities(manifest)
        if capability not in allowed_caps:
            errors.append(f"{label}: capability {capability!r} not in {allowed_caps}")
    return errors


def check_repo_parity(
    repo_root: Path,
    workbenches_v1_path: Path | None = None,
    verifier_lanes_path: Path | None = None,
) -> list[str]:
    errors: list[str] = []

    example_pairs = [
        ("examples/bench.json", ["examples/request.json", "examples/request-audit-recheck.json"]),
        ("examples/bench-alt.json", ["examples/request-alt.json"]),
        ("tests/fixtures/bench-725.json", ["tests/fixtures/request-725.json"]),
        ("tests/fixtures/bench-lean4.json", ["tests/fixtures/request-lean4.json"]),
    ]

    parsed_manifests: dict[str, dict[str, Any]] = {}
    parsed_requests: dict[str, dict[str, Any]] = {}

    for m_rel, r_rels in example_pairs:
        m_path = repo_root / m_rel
        m_bytes = m_path.read_bytes()
        if len(m_bytes) > MAX_MANIFEST_BYTES:
            errors.append(f"{m_rel}: exceeds {MAX_MANIFEST_BYTES} bytes")
            continue
        try:
            manifest = json.loads(m_bytes.decode("utf-8"))
        except ValueError as exc:
            errors.append(f"{m_rel}: invalid manifest JSON: {exc}")
            continue
        m_errs = validate_manifest_dict(manifest, m_rel)
        errors.extend(m_errs)
        if m_errs:
            continue
        parsed_manifests[m_rel] = manifest

        for r_rel in r_rels:
            r_path = repo_root / r_rel
            r_bytes = r_path.read_bytes()
            if len(r_bytes) > MAX_REQUEST_BYTES:
                errors.append(f"{r_rel}: exceeds {MAX_REQUEST_BYTES} bytes")
                continue
            try:
                req = json.loads(r_bytes.decode("utf-8"))
            except ValueError as exc:
                # Python can reject long integers before work_version validation.
                errors.append(f"{r_rel}: invalid request JSON: {exc}")
                continue
            r_errs = validate_request_against_manifest(req, manifest, r_rel)
            errors.extend(r_errs)
            if not r_errs:
                parsed_requests[r_rel] = req

    # Pinned fixture parity + canonical verifier-lanes capability alignment
    for key, spec in PINNED_FIXTURES.items():
        m_rel = spec["manifest_file"]
        r_rel = spec["request_file"]
        m_path = repo_root / m_rel
        actual_sha = sha256_file(m_path)
        if actual_sha != spec["manifest_sha256"]:
            errors.append(
                f"{m_rel}: sha256 {actual_sha} != pinned {spec['manifest_sha256']} ({key})"
            )
        manifest = parsed_manifests.get(m_rel)
        if manifest is not None:
            if manifest["bench_id"] != spec["bench_id"]:
                errors.append(f"{m_rel}: bench_id {manifest['bench_id']!r} != {spec['bench_id']!r}")
            if manifest["version"] != spec["manifest_version"]:
                errors.append(
                    f"{m_rel}: version {manifest['version']!r} != {spec['manifest_version']!r}"
                )
            caps = manifest_capabilities(manifest)
            if caps != spec["capabilities"]:
                errors.append(f"{m_rel}: capabilities {caps} != expected {spec['capabilities']}")
            for cap in caps:
                if cap not in CANONICAL_VERIFIER_LANE_CAPABILITIES:
                    errors.append(f"{m_rel}: capability {cap!r} not in canonical verifier lanes")
        req = parsed_requests.get(r_rel)
        if req is not None:
            expected_demo_sha = hashlib.sha256(spec["bench_id"].encode("utf-8")).hexdigest()
            if req["content_sha256"] != expected_demo_sha:
                errors.append(
                    f"{r_rel}: content_sha256 {req['content_sha256']} != sha256({spec['bench_id']!r})"
                )

    lean4_manifest = parsed_manifests.get("tests/fixtures/bench-lean4.json")
    if lean4_manifest is not None:
        for dk, expected_cap in CANONICAL_LEAN4_DELIVERY_CAPABILITIES.items():
            actual_cap = lean4_manifest["delivery_kinds"].get(dk, {}).get("auto_verify_capability")
            if actual_cap != expected_cap:
                errors.append(
                    f"tests/fixtures/bench-lean4.json: delivery_kinds.{dk} capability {actual_cap!r} != {expected_cap!r}"
                )

    # Live cross-repo parity against ProofMesh/tests/cross_repo/workbenches-v1.json
    if workbenches_v1_path is not None:
        wb = json.loads(workbenches_v1_path.read_text(encoding="utf-8"))
        for key, spec in PINNED_FIXTURES.items():
            if key not in wb:
                errors.append(f"{workbenches_v1_path}: missing key {key!r}")
                continue
            entry = wb[key]
            m_rel = spec["manifest_file"]
            actual_sha = sha256_file(repo_root / m_rel)
            if entry.get("manifest_sha256") != actual_sha:
                errors.append(
                    f"cross-repo drift ({key}): {m_rel} sha256 {actual_sha} != workbenches-v1.json {entry.get('manifest_sha256')}"
                )
            manifest = parsed_manifests.get(m_rel)
            if manifest is not None:
                if entry.get("bench_id") != manifest["bench_id"]:
                    errors.append(
                        f"cross-repo drift ({key}): bench_id {manifest['bench_id']!r} != {entry.get('bench_id')!r}"
                    )
                if entry.get("manifest_version") != manifest["version"]:
                    errors.append(
                        f"cross-repo drift ({key}): version {manifest['version']!r} != {entry.get('manifest_version')!r}"
                    )

    # Live cross-repo parity against ProofMesh/contracts/verifier-lanes-v1.json
    if verifier_lanes_path is not None:
        lanes_doc = json.loads(verifier_lanes_path.read_text(encoding="utf-8"))
        parity_caps = lanes_doc.get("parity_capabilities")
        if not isinstance(parity_caps, list) or not all(
            is_valid_protocol_identifier(c) for c in parity_caps
        ):
            errors.append(f"{verifier_lanes_path}: invalid or missing parity_capabilities list")
        else:
            parity_set = set(parity_caps)
            for key, spec in PINNED_FIXTURES.items():
                manifest = parsed_manifests.get(spec["manifest_file"])
                if manifest is None:
                    continue
                for cap in manifest_capabilities(manifest):
                    if cap not in parity_set:
                        errors.append(
                            f"cross-repo drift ({key}): capability {cap!r} missing from {verifier_lanes_path}"
                        )
            lane_entries = lanes_doc.get("lean_lanes") or lanes_doc.get("lanes") or []
            if isinstance(lane_entries, list) and lean4_manifest is not None:
                by_delivery_kind: dict[str, set[str]] = {}
                for lane in lane_entries:
                    if isinstance(lane, dict) and isinstance(lane.get("delivery_kind"), str):
                        cap = lane.get("capability")
                        if isinstance(cap, str):
                            by_delivery_kind.setdefault(lane["delivery_kind"], set()).add(cap)
                for dk, expected_cap in CANONICAL_LEAN4_DELIVERY_CAPABILITIES.items():
                    if dk in by_delivery_kind and expected_cap not in by_delivery_kind[dk]:
                        errors.append(
                            f"cross-repo drift (bench_lean4): delivery_kind {dk!r} expects {expected_cap!r}, "
                            f"verifier-lanes has {sorted(by_delivery_kind[dk])}"
                        )

    return errors


def run_self_test() -> list[str]:
    errors: list[str] = []
    valid_ids = [
        "alpha",
        "0",
        "lab725:holdout-check",
        "lean4:l1",
        "lean4:l1-glue",
        "lean4:l1-draft",
        "lean4:axioms",
        "lean4:module-build",
        "lean4:l2",
        "lean4:certificate",
        "v0.1.0",
        "proj:2026",
        "proj:2026_1",
        "A" * 128,
    ]
    invalid_ids = [
        "",
        ".",
        "..",
        "a..b",
        "../escape",
        "..\\escape",
        ".dot",
        ".hidden",
        "-dash",
        "-flag",
        "_under",
        "_lead",
        ":colon",
        "abc\n",
        "a\rb",
        "a\0b",
        "a/b",
        "a\\b",
        "a b",
        "中文",
        "A" * 129,
    ]
    for v in valid_ids:
        if not is_valid_protocol_identifier(v):
            errors.append(f"self-test failed: expected valid ID {v!r}")
    for v in invalid_ids:
        if is_valid_protocol_identifier(v):
            errors.append(f"self-test failed: expected invalid ID {v!r}")
    for v in ["0", "0.0", "0.0.0", "00.00", "0.", ".0", "0..0", "..."]:
        if not is_zero_version(v):
            errors.append(f"self-test failed: expected zero_version {v!r}")
    for v in ["", "0.0.1", "0.1.0", "v1"]:
        if is_zero_version(v):
            errors.append(f"self-test failed: expected non-zero version {v!r}")
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Verify ProofMesh-Bench-Config fixture parity and canonical identifier/lane rules."
    )
    parser.add_argument(
        "--repo-root",
        type=Path,
        default=REPO_ROOT,
        help="Path to ProofMesh-Bench-Config repository root.",
    )
    parser.add_argument(
        "--workbenches-v1",
        type=Path,
        default=None,
        help="Optional path to ProofMesh/tests/cross_repo/workbenches-v1.json.",
    )
    parser.add_argument(
        "--verifier-lanes",
        type=Path,
        default=None,
        help="Optional path to ProofMesh/contracts/verifier-lanes-v1.json.",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Also run canonical identifier and zero_version self-tests.",
    )
    args = parser.parse_args(argv)

    errors: list[str] = []
    if args.self_test:
        errors.extend(run_self_test())
    errors.extend(
        check_repo_parity(
            args.repo_root,
            workbenches_v1_path=args.workbenches_v1,
            verifier_lanes_path=args.verifier_lanes,
        )
    )
    if errors:
        for err in errors:
            print(f"ERROR: {err}", file=sys.stderr)
        return 1

    checked = ["examples", "tests/fixtures", "canonical-verifier-lanes"]
    if args.self_test:
        checked.append("self-test")
    if args.workbenches_v1 is not None:
        checked.append(f"workbenches-v1({args.workbenches_v1})")
    if args.verifier_lanes is not None:
        checked.append(f"verifier-lanes({args.verifier_lanes})")
    print(f"OK: fixture and lane parity verified ({', '.join(checked)})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
