use std::io::Write;
use std::process::{Command, Output, Stdio};

use serde_json::{json, Value};

const BENCH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/bench.json");
const BENCH_ALT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/examples/bench-alt.json");

fn run(args: &[&str], stdin: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pm-bench-config"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary starts");
    child
        .stdin
        .take()
        .expect("stdin is piped")
        .write_all(stdin)
        .expect("stdin accepts input");
    child.wait_with_output().expect("binary exits")
}

fn stdout_json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "stdout is not JSON ({error}): {}",
            String::from_utf8_lossy(&output.stdout)
        )
    })
}

#[test]
fn default_mode_echoes_request_and_status() {
    let manifest: Value = serde_json::from_str(include_str!("../examples/bench.json")).unwrap();
    let request: Value = serde_json::from_str(include_str!("../examples/request.json")).unwrap();
    let envelope = serde_json::to_vec(&json!({
        "manifest": &manifest,
        "request": &request,
    }))
    .unwrap();
    let output = run(&[], &envelope);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed = stdout_json(&output);
    assert_eq!(parsed["request"], request);
    assert_eq!(parsed["mode"], "offline");
    assert_eq!(parsed["execution"], "not_run");
    assert_eq!(parsed["verdict"], Value::Null);
    assert_eq!(parsed["bench_id"], "config-demo");
    assert_eq!(parsed["manifest_version"], "0.1.0");
    assert_eq!(parsed["matched_delivery_kinds"], json!(["probe_report"]));
    assert_eq!(
        parsed["allowed_work_kinds"],
        json!(["config_audit", "config_probe"])
    );
}

#[test]
fn preview_command_reads_manifest_and_matches_alt_config() {
    let output = run(
        &["preview", "--manifest", BENCH],
        include_bytes!("../examples/request.json"),
    );
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed = stdout_json(&output);
    assert_eq!(parsed["matched_delivery_kinds"], json!(["probe_report"]));
    assert_eq!(
        parsed["allowed_work_kinds"],
        json!(["config_audit", "config_probe"])
    );
    assert_eq!(parsed["execution"], "not_run");
    assert_eq!(parsed["verdict"], Value::Null);

    let flag = format!("--manifest={BENCH_ALT}");
    let output = run(
        &["preview", &flag],
        include_bytes!("../examples/request-alt.json"),
    );
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed = stdout_json(&output);
    assert_eq!(parsed["bench_id"], "config-alt");
    assert_eq!(parsed["matched_delivery_kinds"], json!(["batch_summary"]));
    assert_eq!(parsed["allowed_work_kinds"], json!(["config_batch"]));
    assert_eq!(
        parsed["allowed_capabilities"],
        json!(["config-alt:batch-check"])
    );
    assert_eq!(parsed["execution"], "not_run");
    assert_eq!(parsed["verdict"], Value::Null);
}

#[test]
fn describe_command_lists_allowed_sets() {
    let output = run(&["describe", "--manifest", BENCH], b"");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let parsed = stdout_json(&output);
    assert_eq!(parsed["mode"], "offline");
    assert_eq!(parsed["bench_id"], "config-demo");
    assert_eq!(parsed["display_name"], "配置研究台示例");
    assert_eq!(parsed["version"], "0.1.0");
    assert_eq!(
        parsed["work_kinds"],
        json!(["config_audit", "config_probe"])
    );
    assert_eq!(parsed["delivery_kinds"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["delivery_kinds"][0]["kind"], "audit_note");
    assert_eq!(
        parsed["delivery_kinds"][0]["capabilities"],
        json!(["config-demo:audit-check", "config-demo:audit-recheck"])
    );
    assert_eq!(
        parsed["capabilities"],
        json!([
            "config-demo:audit-check",
            "config-demo:audit-recheck",
            "config-demo:probe-check"
        ])
    );
    assert_eq!(parsed["auto_accept"], false);
}

#[test]
fn command_failures_emit_json_errors() {
    let mut request: Value =
        serde_json::from_str(include_str!("../examples/request.json")).unwrap();
    request["capability"] = json!("config-demo:unknown");
    let output = run(
        &["preview", "--manifest", BENCH],
        &serde_json::to_vec(&request).unwrap(),
    );
    assert_eq!(output.status.code(), Some(1));
    let parsed = stdout_json(&output);
    assert_eq!(parsed["schema_version"], 1);
    assert!(parsed["error"]
        .as_str()
        .unwrap()
        .contains("unsupported capability config-demo:unknown"));

    let output = run(&["preview"], b"");
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("--manifest is required"));

    let output = run(&["describe", "--manifest", "/nonexistent/bench.json"], b"");
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("cannot open manifest"));

    let output = run(&["frobnicate"], b"");
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("unknown command frobnicate"));

    let output = run(&["preview", "--manifest", BENCH, "extra"], b"");
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("unexpected argument extra"));

    let output = run(&["preview", "--manifest"], b"");
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("--manifest requires a value"));
}

#[test]
fn default_mode_rejects_invalid_and_oversized_input() {
    let output = run(&[], b"{}");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("invalid input"));

    let output = run(&[], &vec![b' '; 16385]);
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("input exceeds 16384 bytes"));
    assert!(output.stdout.is_empty());

    let output = run(&["preview", "--manifest", BENCH], &vec![b' '; 16385]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("request exceeds 16384 bytes"));

    let mut request = include_bytes!("../examples/request.json").to_vec();
    request.resize(16385, b' ');
    let output = run(&["preview", "--manifest", BENCH], &request);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout_json(&output)["error"]
        .as_str()
        .unwrap()
        .contains("request exceeds 16384 bytes"));
}

#[test]
fn preview_rejects_bad_manifest_file() {
    let path =
        std::env::temp_dir().join(format!("pm-bench-config-bad-{}.json", std::process::id()));
    std::fs::write(
        &path,
        r#"{"schema_version":0,"bench_id":"bad","display_name":"Bad","version":"0.1.0","work_kinds":{"a":{"label":"a"}},"delivery_kinds":{"b":{"auto_verify_capability":"cap:x"}}}"#,
    )
    .expect("temp manifest is written");
    let manifest = path.to_str().expect("temp path is UTF-8").to_owned();
    let output = run(
        &["preview", "--manifest", &manifest],
        include_bytes!("../examples/request.json"),
    );
    let _ = std::fs::remove_file(&path);
    assert_eq!(output.status.code(), Some(1));
    let parsed = stdout_json(&output);
    assert_eq!(parsed["schema_version"], 1);
    assert_eq!(parsed["error"], "unsupported schema_version 0");
}

#[test]
fn help_prints_usage() {
    for flag in ["help", "--help", "-h"] {
        let output = run(&[flag], b"");
        assert!(output.status.success());
        assert!(String::from_utf8_lossy(&output.stdout).contains("USAGE:"));
    }
}
