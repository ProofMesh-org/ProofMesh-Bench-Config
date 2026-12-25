use pm_bench_config::{
    describe, identifier, is_valid_protocol_identifier, lowercase_sha256, ConfigError, Manifest,
    MAX_CAPABILITIES_PER_DELIVERY_KIND, MAX_KINDS, MAX_MANIFEST_BYTES,
};
use serde_json::{json, Value};

const BENCH: &str = include_str!("../examples/bench.json");
const BENCH_ALT: &str = include_str!("../examples/bench-alt.json");
// Pinned workbench-v1 fixtures (Bench-725 86e38ff7, Bench-Lean4 03231ed8).
const BENCH_725: &str = include_str!("fixtures/bench-725.json");
const BENCH_LEAN4: &str = include_str!("fixtures/bench-lean4.json");

fn base() -> Value {
    serde_json::from_str(BENCH).expect("example manifest parses")
}

fn parse_value(value: &Value) -> Result<Manifest, ConfigError> {
    Manifest::parse(&serde_json::to_vec(value).expect("manifest serializes"))
}

type Mutation = fn(&mut Value);

#[test]
fn identifier_and_digest_rules_match_contract() {
    assert!(identifier("demo-parity_725:a.b"));
    assert!(identifier(&"a".repeat(128)));
    assert!(!identifier(""));
    assert!(!identifier(&"a".repeat(129)));
    assert!(!identifier("a b"));
    assert!(!identifier("中文"));
    assert!(lowercase_sha256(&"0a".repeat(32)));
    assert!(!lowercase_sha256(&"0A".repeat(32)));
    assert!(!lowercase_sha256("abc"));
    assert!(!lowercase_sha256(&"g".repeat(64)));
}

#[test]
fn accepts_fixed_contract_manifests() {
    let parity = Manifest::parse(BENCH_725.as_bytes()).expect("725 manifest");
    assert_eq!(parity.bench_id, "parity-725");
    assert_eq!(parity.work_kind_names(), vec!["hypothesis_probe"]);
    assert_eq!(parity.delivery_kind_names(), vec!["probe_report"]);
    assert_eq!(parity.capability_names(), vec!["lab725:holdout-check"]);
    assert_eq!(
        parity.delivery_kinds_for_capability("lab725:holdout-check"),
        vec!["probe_report"]
    );

    let lean = Manifest::parse(BENCH_LEAN4.as_bytes()).expect("Lean 4 manifest");
    assert_eq!(lean.bench_id, "lean4-proof");
    assert_eq!(lean.work_kind_names(), vec!["theorem_node"]);
    assert_eq!(
        lean.delivery_kind_names(),
        vec!["decomposition", "leaf_proof"]
    );
    assert_eq!(lean.capability_names(), vec!["lean4:l1", "lean4:l1-glue"]);
    assert_eq!(
        lean.delivery_kinds_for_capability("lean4:l1"),
        vec!["leaf_proof"]
    );
    assert_eq!(
        lean.delivery_kinds_for_capability("lean4:l1-glue"),
        vec!["decomposition"]
    );
    assert!(lean.delivery_kinds_for_capability("lean4:other").is_empty());
}

#[test]
fn accepts_declarative_work_delivery_and_capability_additions() {
    let mut value = base();
    value["work_kinds"]["config_trial"] = json!({"label": "配置试验"});
    value["delivery_kinds"]["trial_report"] = json!({
        "auto_verify_capability": "config-demo:trial-check",
        "capabilities": ["config-demo:trial-recheck"],
        "auto_accept_on_verify_pass": false
    });
    let manifest = parse_value(&value).expect("extended manifest is valid without code changes");
    assert_eq!(
        manifest.work_kind_names(),
        vec!["config_audit", "config_probe", "config_trial"]
    );
    assert_eq!(
        manifest.delivery_kind_names(),
        vec!["audit_note", "probe_report", "trial_report"]
    );
    assert_eq!(
        manifest.delivery_kinds_for_capability("config-demo:trial-check"),
        vec!["trial_report"]
    );
    assert_eq!(
        manifest.delivery_kinds_for_capability("config-demo:trial-recheck"),
        vec!["trial_report"]
    );
    assert_eq!(
        manifest.capability_names(),
        vec![
            "config-demo:audit-check",
            "config-demo:audit-recheck",
            "config-demo:probe-check",
            "config-demo:trial-check",
            "config-demo:trial-recheck"
        ]
    );
    let summary = manifest.summary();
    let trial = summary
        .delivery_kinds
        .iter()
        .find(|item| item.kind == "trial_report")
        .expect("trial kind in summary");
    assert_eq!(
        trial.capabilities,
        vec!["config-demo:trial-check", "config-demo:trial-recheck"]
    );
    assert!(!summary.auto_accept);
}

#[test]
fn rejects_schema_version_zero_and_other_invalid_versions() {
    let mut value = base();
    value["schema_version"] = json!(0);
    assert!(matches!(
        parse_value(&value),
        Err(ConfigError::SchemaVersion(0))
    ));

    let mut value = base();
    value["schema_version"] = json!(2);
    assert!(matches!(
        parse_value(&value),
        Err(ConfigError::SchemaVersion(2))
    ));

    for version in ["0", "0.0", "0.0.0", "00.00", "0.", ".0", "0..0", "..."] {
        let mut value = base();
        value["version"] = json!(version);
        assert!(
            matches!(parse_value(&value), Err(ConfigError::ZeroVersion)),
            "{version}"
        );
    }

    let mut value = base();
    value["version"] = json!("0.0.1");
    assert!(parse_value(&value).is_ok());

    let too_long = "x".repeat(129);
    for version in [
        "",
        ".",
        "..",
        "0.1 0",
        "版本一",
        "1..0",
        ".1",
        "-1.0",
        "1/0",
        "1.0.0+build",
        "1.0\n",
        too_long.as_str(),
    ] {
        let mut value = base();
        value["version"] = json!(version);
        assert!(
            matches!(parse_value(&value), Err(ConfigError::InvalidIdentifier(_))),
            "{version}"
        );
    }
}

#[test]
fn rejects_unknown_fields_at_every_level() {
    let mut value = base();
    value["auto_accept"] = json!(true);
    assert!(matches!(
        parse_value(&value),
        Err(ConfigError::InvalidJson(_))
    ));

    let mut value = base();
    value["work_kinds"]["config_probe"]["extra"] = json!(true);
    assert!(matches!(
        parse_value(&value),
        Err(ConfigError::InvalidJson(_))
    ));

    let mut value = base();
    value["delivery_kinds"]["probe_report"]["extra"] = json!(true);
    assert!(matches!(
        parse_value(&value),
        Err(ConfigError::InvalidJson(_))
    ));
}

fn many_work_kinds(value: &mut Value) {
    let table = value["work_kinds"].as_object_mut().unwrap();
    table.clear();
    for index in 0..=MAX_KINDS {
        table.insert(format!("kind_{index}"), json!({"label": "x"}));
    }
}

fn many_delivery_kinds(value: &mut Value) {
    let table = value["delivery_kinds"].as_object_mut().unwrap();
    table.clear();
    for index in 0..=MAX_KINDS {
        table.insert(
            format!("delivery_{index}"),
            json!({"auto_verify_capability": format!("cap:{index}")}),
        );
    }
}

fn too_many_capabilities(value: &mut Value) {
    let caps: Vec<String> = (0..=MAX_CAPABILITIES_PER_DELIVERY_KIND)
        .map(|index| format!("extra:{index}"))
        .collect();
    value["delivery_kinds"]["probe_report"]["capabilities"] = json!(caps);
}

#[test]
fn rejects_bad_manifests() {
    let cases: Vec<(&str, Mutation)> = vec![
        ("missing schema_version", |v| {
            v.as_object_mut().unwrap().remove("schema_version");
        }),
        ("missing bench_id", |v| {
            v.as_object_mut().unwrap().remove("bench_id");
        }),
        ("missing display_name", |v| {
            v.as_object_mut().unwrap().remove("display_name");
        }),
        ("missing work_kinds", |v| {
            v.as_object_mut().unwrap().remove("work_kinds");
        }),
        ("missing delivery_kinds", |v| {
            v.as_object_mut().unwrap().remove("delivery_kinds");
        }),
        ("bench_id empty", |v| v["bench_id"] = json!("")),
        ("bench_id too long", |v| {
            v["bench_id"] = json!("a".repeat(129))
        }),
        ("bench_id spaces", |v| v["bench_id"] = json!("bad id")),
        ("bench_id non-ascii", |v| v["bench_id"] = json!("研究台")),
        ("display_name empty", |v| v["display_name"] = json!("")),
        ("display_name blank", |v| v["display_name"] = json!("   ")),
        ("display_name control", |v| {
            v["display_name"] = json!("第一行\n第二行")
        }),
        ("work_kinds empty", |v| v["work_kinds"] = json!({})),
        ("work_kinds array", |v| v["work_kinds"] = json!([])),
        ("work_kinds too many", many_work_kinds),
        ("work_kind key invalid", |v| {
            v["work_kinds"]["bad key"] = json!({"label": "x"});
        }),
        ("work_kind label empty", |v| {
            v["work_kinds"]["config_probe"]["label"] = json!("");
        }),
        ("work_kind label control", |v| {
            v["work_kinds"]["config_probe"]["label"] = json!("a\nb");
        }),
        ("work_kind missing label", |v| {
            v["work_kinds"]["config_probe"] = json!({});
        }),
        ("delivery_kinds empty", |v| v["delivery_kinds"] = json!({})),
        ("delivery_kinds array", |v| v["delivery_kinds"] = json!([])),
        ("delivery_kinds too many", many_delivery_kinds),
        ("delivery_kind key invalid", |v| {
            v["delivery_kinds"]["bad key"] = json!({"auto_verify_capability": "cap:x"});
        }),
        ("capability empty", |v| {
            v["delivery_kinds"]["probe_report"]["auto_verify_capability"] = json!("");
        }),
        ("capability invalid", |v| {
            v["delivery_kinds"]["probe_report"]["auto_verify_capability"] = json!("bad cap");
        }),
        ("capability missing", |v| {
            v["delivery_kinds"]["probe_report"] = json!({});
        }),
        ("auto accept true", |v| {
            v["delivery_kinds"]["probe_report"]["auto_accept_on_verify_pass"] = json!(true);
        }),
        ("auto accept string", |v| {
            v["delivery_kinds"]["probe_report"]["auto_accept_on_verify_pass"] = json!("false");
        }),
        ("auto accept null", |v| {
            v["delivery_kinds"]["probe_report"]["auto_accept_on_verify_pass"] = json!(null);
        }),
        ("extra capabilities not array", |v| {
            v["delivery_kinds"]["probe_report"]["capabilities"] = json!("cap:x");
        }),
        ("extra capability invalid", |v| {
            v["delivery_kinds"]["probe_report"]["capabilities"] = json!(["bad cap"]);
        }),
        ("extra capability repeats primary", |v| {
            v["delivery_kinds"]["probe_report"]["capabilities"] =
                json!(["config-demo:probe-check"]);
        }),
        ("extra capability repeats itself", |v| {
            v["delivery_kinds"]["probe_report"]["capabilities"] =
                json!(["config-demo:extra", "config-demo:extra"]);
        }),
        ("extra capabilities too many", too_many_capabilities),
    ];
    for (name, mutate) in cases {
        let mut value = base();
        mutate(&mut value);
        assert!(parse_value(&value).is_err(), "{name}");
    }

    assert!(matches!(
        Manifest::parse(b""),
        Err(ConfigError::InvalidJson(_))
    ));
    assert!(matches!(
        Manifest::parse(b"{"),
        Err(ConfigError::InvalidJson(_))
    ));
    assert!(matches!(
        Manifest::parse(b"[]"),
        Err(ConfigError::InvalidJson(_))
    ));
}

#[test]
fn rejects_oversized_manifest() {
    let oversized = vec![b' '; MAX_MANIFEST_BYTES + 1];
    assert!(matches!(
        Manifest::parse(&oversized),
        Err(ConfigError::TooLarge {
            what: "manifest",
            limit: MAX_MANIFEST_BYTES
        })
    ));
}

#[test]
fn different_manifests_produce_different_allowed_sets() {
    let demo = describe(BENCH.as_bytes()).expect("demo manifest describes");
    assert_eq!(demo["mode"], "offline");
    assert_eq!(demo["bench_id"], "config-demo");
    assert_eq!(demo["version"], "0.1.0");
    assert_eq!(demo["work_kinds"], json!(["config_audit", "config_probe"]));
    assert_eq!(
        demo["delivery_kinds"][0],
        json!({
            "kind": "audit_note",
            "auto_verify_capability": "config-demo:audit-check",
            "capabilities": ["config-demo:audit-check", "config-demo:audit-recheck"],
            "auto_accept_on_verify_pass": false
        })
    );
    assert_eq!(demo["delivery_kinds"][1]["kind"], "probe_report");
    assert_eq!(
        demo["capabilities"],
        json!([
            "config-demo:audit-check",
            "config-demo:audit-recheck",
            "config-demo:probe-check"
        ])
    );
    assert_eq!(demo["auto_accept"], false);

    let alt = describe(BENCH_ALT.as_bytes()).expect("alt manifest describes");
    assert_eq!(alt["bench_id"], "config-alt");
    assert_eq!(alt["work_kinds"], json!(["config_batch"]));
    assert_eq!(alt["capabilities"], json!(["config-alt:batch-check"]));
    assert_eq!(alt["delivery_kinds"][0]["kind"], "batch_summary");
    assert_eq!(alt["auto_accept"], false);
    assert_ne!(demo["work_kinds"], alt["work_kinds"]);
    assert_ne!(demo["delivery_kinds"], alt["delivery_kinds"]);
    assert_ne!(demo["capabilities"], alt["capabilities"]);
}

#[test]
fn protocol_identifier_matches_canonical_rules() {
    let max_len = "A".repeat(128);
    for valid in [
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
        "demo-parity_725:a.b",
        max_len.as_str(),
    ] {
        assert!(is_valid_protocol_identifier(valid), "valid id: {valid:?}");
        assert!(identifier(valid), "valid id: {valid:?}");
    }

    let too_long = "A".repeat(129);
    for invalid in [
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
        too_long.as_str(),
    ] {
        assert!(
            !is_valid_protocol_identifier(invalid),
            "expected invalid protocol identifier to be rejected: {invalid:?}"
        );
        assert!(!identifier(invalid), "invalid id: {invalid:?}");
    }
}

#[test]
fn rejects_traversal_and_invalid_identifiers_across_manifest_fields() {
    for bad in [
        ".",
        "..",
        "a..b",
        "../escape",
        "a/b",
        "a\\b",
        ".hidden",
        "-flag",
        "_lead",
        ":colon",
        "abc\n",
    ] {
        let mut value = base();
        value["bench_id"] = json!(bad);
        assert!(
            matches!(parse_value(&value), Err(ConfigError::InvalidIdentifier(_))),
            "bench_id accepted {bad:?}"
        );

        let mut value = base();
        value["work_kinds"][bad] = json!({"label": "x"});
        assert!(
            matches!(parse_value(&value), Err(ConfigError::InvalidIdentifier(_))),
            "work_kinds key accepted {bad:?}"
        );

        let mut value = base();
        value["delivery_kinds"][bad] = json!({"auto_verify_capability": "cap:x"});
        assert!(
            matches!(parse_value(&value), Err(ConfigError::InvalidIdentifier(_))),
            "delivery_kinds key accepted {bad:?}"
        );

        let mut value = base();
        value["delivery_kinds"]["probe_report"]["auto_verify_capability"] = json!(bad);
        assert!(
            matches!(parse_value(&value), Err(ConfigError::InvalidIdentifier(_))),
            "auto_verify_capability accepted {bad:?}"
        );

        let mut value = base();
        value["delivery_kinds"]["probe_report"]["capabilities"] = json!([bad]);
        assert!(
            matches!(parse_value(&value), Err(ConfigError::InvalidIdentifier(_))),
            "capabilities entry accepted {bad:?}"
        );
    }
}

#[test]
fn accepts_canonical_verifier_lanes_capabilities() {
    let mut value = base();
    value["delivery_kinds"] = json!({
        "leaf_proof": {
            "auto_verify_capability": "lean4:l1",
            "capabilities": [
                "lean4:l1-draft",
                "lean4:axioms",
                "lean4:l2",
                "lean4:certificate"
            ],
            "auto_accept_on_verify_pass": false
        },
        "decomposition": {
            "auto_verify_capability": "lean4:l1-glue",
            "auto_accept_on_verify_pass": false
        },
        "module_build": {
            "auto_verify_capability": "lean4:module-build",
            "auto_accept_on_verify_pass": false
        },
        "probe_report": {
            "auto_verify_capability": "lab725:holdout-check",
            "auto_accept_on_verify_pass": false
        }
    });
    let manifest = parse_value(&value).expect("canonical verifier-lanes-v1 capabilities parse");
    assert_eq!(
        manifest.capability_names(),
        vec![
            "lab725:holdout-check",
            "lean4:axioms",
            "lean4:certificate",
            "lean4:l1",
            "lean4:l1-draft",
            "lean4:l1-glue",
            "lean4:l2",
            "lean4:module-build"
        ]
    );
}
