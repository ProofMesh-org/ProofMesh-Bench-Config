use pm_bench_config::{
    preview, preview_envelope, preview_with_manifest, ConfigError, Manifest, MAX_MANIFEST_BYTES,
    MAX_REQUEST_BYTES,
};
use serde_json::{json, Value};

const BENCH: &[u8] = include_bytes!("../examples/bench.json");
const REQUEST: &[u8] = include_bytes!("../examples/request.json");
const REQUEST_AUDIT: &[u8] = include_bytes!("../examples/request-audit-recheck.json");
const BENCH_ALT: &[u8] = include_bytes!("../examples/bench-alt.json");
const REQUEST_ALT: &[u8] = include_bytes!("../examples/request-alt.json");
// Pinned workbench-v1 fixtures (Bench-725 86e38ff7, Bench-Lean4 03231ed8).
const BENCH_725: &[u8] = include_bytes!("fixtures/bench-725.json");
const REQUEST_725: &[u8] = include_bytes!("fixtures/request-725.json");
const BENCH_LEAN4: &[u8] = include_bytes!("fixtures/bench-lean4.json");
const REQUEST_LEAN4: &[u8] = include_bytes!("fixtures/request-lean4.json");

fn value(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes).expect("fixture is JSON")
}

fn bytes(value: &Value) -> Vec<u8> {
    serde_json::to_vec(value).expect("value serializes")
}

type Mutation = fn(&mut Value);

fn padded(bytes: &[u8], len: usize) -> Vec<u8> {
    let mut padded = bytes.to_vec();
    padded.resize(len, b' ');
    padded
}

#[test]
fn previews_sample_request_without_execution() {
    let out = preview(BENCH, REQUEST).expect("sample request previews");
    assert_eq!(out["request"], value(REQUEST));
    assert_eq!(out["mode"], "offline");
    assert_eq!(out["execution"], "not_run");
    assert!(out.get("verdict").is_some());
    assert_eq!(out["verdict"], Value::Null);
    assert_eq!(out["bench_id"], "config-demo");
    assert_eq!(out["manifest_version"], "0.1.0");
    assert_eq!(out["matched_delivery_kinds"], json!(["probe_report"]));
    assert_eq!(
        out["allowed_work_kinds"],
        json!(["config_audit", "config_probe"])
    );
    assert_eq!(
        out["allowed_delivery_kinds"],
        json!(["audit_note", "probe_report"])
    );
    assert_eq!(
        out["allowed_capabilities"],
        json!([
            "config-demo:audit-check",
            "config-demo:audit-recheck",
            "config-demo:probe-check"
        ])
    );
    assert_eq!(preview(BENCH, REQUEST).unwrap(), out);
}

#[test]
fn matches_extra_capability_declared_in_manifest() {
    let out = preview(BENCH, REQUEST_AUDIT).expect("extra capability previews");
    assert_eq!(out["request"], value(REQUEST_AUDIT));
    assert_eq!(out["matched_delivery_kinds"], json!(["audit_note"]));

    let manifest = Manifest::parse(BENCH).unwrap();
    let mut request = value(REQUEST);
    request["capability"] = json!("config-demo:audit-check");
    let out = preview_with_manifest(&manifest, &bytes(&request)).unwrap();
    assert_eq!(out["matched_delivery_kinds"], json!(["audit_note"]));

    request["capability"] = json!("config-demo:probe-check");
    let out = preview_with_manifest(&manifest, &bytes(&request)).unwrap();
    assert_eq!(out["matched_delivery_kinds"], json!(["probe_report"]));

    request["capability"] = json!("config-demo:missing");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::UnsupportedCapability(capability)) if capability == "config-demo:missing"
    ));
}

#[test]
fn matches_fixed_contract_requests() {
    let parity = preview(BENCH_725, REQUEST_725).expect("725 request previews");
    assert_eq!(parity["request"], value(REQUEST_725));
    assert_eq!(parity["mode"], "offline");
    assert_eq!(parity["execution"], "not_run");
    assert_eq!(parity["verdict"], Value::Null);
    assert_eq!(parity["matched_delivery_kinds"], json!(["probe_report"]));
    assert_eq!(parity["allowed_work_kinds"], json!(["hypothesis_probe"]));
    assert_eq!(
        parity["allowed_capabilities"],
        json!(["lab725:holdout-check"])
    );

    let lean = preview(BENCH_LEAN4, REQUEST_LEAN4).expect("Lean 4 request previews");
    assert_eq!(lean["request"], value(REQUEST_LEAN4));
    assert_eq!(lean["matched_delivery_kinds"], json!(["leaf_proof"]));
    assert_eq!(
        lean["allowed_delivery_kinds"],
        json!(["decomposition", "leaf_proof"])
    );
    assert_eq!(
        lean["allowed_capabilities"],
        json!(["lean4:l1", "lean4:l1-glue"])
    );

    let manifest = Manifest::parse(BENCH_LEAN4).unwrap();
    let mut request = value(REQUEST_LEAN4);
    request["capability"] = json!("lean4:l1-glue");
    let glue = preview_with_manifest(&manifest, &bytes(&request)).unwrap();
    assert_eq!(glue["matched_delivery_kinds"], json!(["decomposition"]));
    request["capability"] = json!("lean4:l1-other");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::UnsupportedCapability(capability)) if capability == "lean4:l1-other"
    ));
}

#[test]
fn rejects_invalid_requests() {
    let manifest = Manifest::parse(BENCH).unwrap();
    let cases: Vec<(&str, Mutation)> = vec![
        ("schema_version 0", |v| v["schema_version"] = json!(0)),
        ("schema_version 2", |v| v["schema_version"] = json!(2)),
        ("schema_version string", |v| {
            v["schema_version"] = json!("1")
        }),
        ("work_version 0", |v| v["work_version"] = json!(0)),
        ("work_version negative", |v| v["work_version"] = json!(-1)),
        ("work_version string", |v| v["work_version"] = json!("1")),
        ("request_id empty", |v| v["request_id"] = json!("")),
        ("request_id too long", |v| {
            v["request_id"] = json!("a".repeat(129))
        }),
        ("request_id spaces", |v| v["request_id"] = json!("bad id")),
        ("project_id empty", |v| v["project_id"] = json!("")),
        ("bench_id empty", |v| v["bench_id"] = json!("")),
        ("manifest_version empty", |v| {
            v["manifest_version"] = json!("")
        }),
        ("work_id empty", |v| v["work_id"] = json!("")),
        ("delivery_id empty", |v| v["delivery_id"] = json!("")),
        ("capability empty", |v| v["capability"] = json!("")),
        ("capability spaces", |v| v["capability"] = json!("bad cap")),
        ("environment_id empty", |v| v["environment_id"] = json!("")),
        ("environment_id null", |v| v["environment_id"] = json!(null)),
        ("content_sha256 uppercase", |v| {
            v["content_sha256"] = json!("A".repeat(64))
        }),
        ("content_sha256 short", |v| {
            v["content_sha256"] = json!("abc")
        }),
        ("content_sha256 non-hex", |v| {
            v["content_sha256"] = json!("g".repeat(64))
        }),
        ("content_sha256 too long", |v| {
            v["content_sha256"] = json!("a".repeat(65))
        }),
        ("unknown verdict field", |v| v["verdict"] = json!("passed")),
        ("unknown accepted field", |v| v["accepted"] = json!(true)),
        ("missing request_id", |v| {
            v.as_object_mut().unwrap().remove("request_id");
        }),
    ];
    for (name, mutate) in cases {
        let mut request = value(REQUEST);
        mutate(&mut request);
        assert!(
            preview_with_manifest(&manifest, &bytes(&request)).is_err(),
            "{name}"
        );
    }

    let mut request = value(REQUEST);
    request["schema_version"] = json!(0);
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::SchemaVersion(0))
    ));
    request = value(REQUEST);
    request["work_version"] = json!(0);
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::ZeroWorkVersion)
    ));
    request = value(REQUEST);
    request["request_id"] = json!("");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::InvalidIdentifier(field)) if field == "request_id"
    ));
    request = value(REQUEST);
    request["content_sha256"] = json!("A".repeat(64));
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::InvalidDigest)
    ));
    request = value(REQUEST);
    request["verdict"] = json!("passed");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::InvalidJson(_))
    ));
    assert!(matches!(
        preview_with_manifest(&manifest, b"{"),
        Err(ConfigError::InvalidJson(_))
    ));
}

#[test]
fn rejects_requests_not_matching_manifest() {
    let manifest = Manifest::parse(BENCH).unwrap();

    let mut request = value(REQUEST);
    request["bench_id"] = json!("config-alt");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::BenchMismatch { expected, actual })
            if expected == "config-demo" && actual == "config-alt"
    ));

    let mut request = value(REQUEST);
    request["manifest_version"] = json!("0.2.0");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::ManifestVersionMismatch { expected, actual })
            if expected == "0.1.0" && actual == "0.2.0"
    ));

    let mut request = value(REQUEST);
    request["capability"] = json!("config-alt:batch-check");
    assert!(matches!(
        preview_with_manifest(&manifest, &bytes(&request)),
        Err(ConfigError::UnsupportedCapability(capability))
            if capability == "config-alt:batch-check"
    ));

    let alt = Manifest::parse(BENCH_ALT).unwrap();
    assert!(matches!(
        preview_with_manifest(&alt, REQUEST),
        Err(ConfigError::BenchMismatch { .. })
    ));
    assert!(preview(BENCH_ALT, REQUEST_ALT).is_ok());
    let mut request = value(REQUEST_ALT);
    request["capability"] = json!("config-demo:probe-check");
    assert!(matches!(
        preview_with_manifest(&alt, &bytes(&request)),
        Err(ConfigError::UnsupportedCapability(capability))
            if capability == "config-demo:probe-check"
    ));
}

#[test]
fn envelope_mode_validates_manifest_and_request() {
    let envelope = json!({
        "manifest": value(BENCH),
        "request": value(REQUEST),
    });
    let out = preview_envelope(&bytes(&envelope)).unwrap();
    assert_eq!(out["request"], value(REQUEST));
    assert_eq!(out["mode"], "offline");
    assert_eq!(out["execution"], "not_run");
    assert_eq!(out["verdict"], Value::Null);
    assert_eq!(out["matched_delivery_kinds"], json!(["probe_report"]));

    let mut extra = envelope.clone();
    extra["extra"] = json!(true);
    assert!(matches!(
        preview_envelope(&bytes(&extra)),
        Err(ConfigError::InvalidJson(_))
    ));

    let mut missing = envelope.clone();
    missing.as_object_mut().unwrap().remove("request");
    assert!(matches!(
        preview_envelope(&bytes(&missing)),
        Err(ConfigError::InvalidJson(_))
    ));

    let mut bad_schema = envelope.clone();
    bad_schema["manifest"]["schema_version"] = json!(0);
    assert!(matches!(
        preview_envelope(&bytes(&bad_schema)),
        Err(ConfigError::SchemaVersion(0))
    ));

    let mut unknown_manifest_field = envelope.clone();
    unknown_manifest_field["manifest"]["extra"] = json!(true);
    assert!(matches!(
        preview_envelope(&bytes(&unknown_manifest_field)),
        Err(ConfigError::InvalidJson(_))
    ));

    let mut auto_accept = envelope.clone();
    auto_accept["manifest"]["delivery_kinds"]["probe_report"]["auto_accept_on_verify_pass"] =
        json!(true);
    assert!(matches!(
        preview_envelope(&bytes(&auto_accept)),
        Err(ConfigError::AutoAcceptNotAllowed)
    ));

    let mut unsupported = envelope.clone();
    unsupported["request"]["capability"] = json!("unknown:capability");
    assert!(matches!(
        preview_envelope(&bytes(&unsupported)),
        Err(ConfigError::UnsupportedCapability(capability)) if capability == "unknown:capability"
    ));

    assert!(matches!(
        preview_envelope(b"[]"),
        Err(ConfigError::InvalidJson(_))
    ));
}

#[test]
fn enforces_input_size_limits() {
    let manifest = Manifest::parse(BENCH).unwrap();

    let request = padded(REQUEST, MAX_REQUEST_BYTES + 1);
    assert!(matches!(
        preview_with_manifest(&manifest, &request),
        Err(ConfigError::TooLarge {
            what: "request",
            limit: MAX_REQUEST_BYTES
        })
    ));
    assert!(matches!(
        preview(BENCH, &request),
        Err(ConfigError::TooLarge {
            what: "request",
            ..
        })
    ));
    assert!(matches!(
        preview_envelope(&vec![b' '; MAX_REQUEST_BYTES + 1]),
        Err(ConfigError::TooLarge {
            what: "input",
            limit: MAX_REQUEST_BYTES
        })
    ));

    let manifest_too_large = padded(BENCH, MAX_MANIFEST_BYTES + 1);
    assert!(matches!(
        preview(&manifest_too_large, REQUEST),
        Err(ConfigError::TooLarge {
            what: "manifest",
            limit: MAX_MANIFEST_BYTES
        })
    ));

    // Exactly at the bound, trailing JSON whitespace is still accepted.
    let exact = padded(REQUEST, MAX_REQUEST_BYTES);
    assert!(exact.len() == MAX_REQUEST_BYTES);
    assert!(preview_with_manifest(&manifest, &exact).is_ok());
}

#[test]
fn preview_never_claims_execution_or_verdict() {
    for (bench, request) in [
        (BENCH, REQUEST),
        (BENCH, REQUEST_AUDIT),
        (BENCH_ALT, REQUEST_ALT),
        (BENCH_725, REQUEST_725),
        (BENCH_LEAN4, REQUEST_LEAN4),
    ] {
        let out = preview(bench, request).expect("valid pair previews");
        assert_eq!(out["request"], value(request));
        assert_eq!(out["mode"], "offline");
        assert_eq!(out["execution"], "not_run");
        assert!(out.get("verdict").is_some());
        assert_eq!(out["verdict"], Value::Null);
        assert!(out.get("passed").is_none());
    }
}

#[test]
fn rejects_path_traversal_and_invalid_protocol_identifiers_in_requests() {
    let manifest = Manifest::parse(BENCH).unwrap();
    let fields = [
        "request_id",
        "project_id",
        "bench_id",
        "manifest_version",
        "work_id",
        "delivery_id",
        "capability",
        "environment_id",
    ];
    for field in fields {
        for bad in [
            ".",
            "..",
            "a..b",
            "../escape",
            "a/b",
            "a\\b",
            ".dot",
            "-dash",
            "_under",
            ":colon",
            "abc\n",
        ] {
            let mut request = value(REQUEST);
            request[field] = json!(bad);
            assert!(
                matches!(
                    preview_with_manifest(&manifest, &bytes(&request)),
                    Err(ConfigError::InvalidIdentifier(actual)) if actual == field
                ),
                "{field} accepted {bad:?}"
            );
        }
    }
}
