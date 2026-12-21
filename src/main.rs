use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

use pm_bench_config::{
    describe, preview, preview_envelope, MAX_MANIFEST_BYTES, MAX_REQUEST_BYTES, SCHEMA_VERSION,
};
use serde_json::json;

const USAGE: &str = "\
pm-bench-config — offline, configuration-driven research bench preview

USAGE:
  pm-bench-config
      Read one JSON envelope {\"manifest\": ..., \"request\": ...} of at most 16384 bytes from stdin.
  pm-bench-config preview --manifest <bench.json>
      Read one request of at most 16384 bytes from stdin and validate it against the manifest.
  pm-bench-config describe --manifest <bench.json>
      Validate a manifest and print its declared work kinds, delivery kinds and capabilities.
  pm-bench-config help
      Print this help.

Offline only: no execution, network or write. A successful preview echoes the request with
\"mode\": \"offline\", \"execution\": \"not_run\" and \"verdict\": null.
Preview failures print \"invalid input: ...\" to stderr; command failures print a JSON error.";

fn read_bounded(reader: impl Read, limit: usize, what: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    reader
        .take((limit as u64) + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("{what} read error: {error}"))?;
    if bytes.len() > limit {
        return Err(format!("{what} exceeds {limit} bytes"));
    }
    Ok(bytes)
}

fn read_manifest_file(path: &str) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|error| format!("cannot open manifest {path}: {error}"))?;
    read_bounded(file, MAX_MANIFEST_BYTES, "manifest")
}

fn manifest_flag(args: &[String]) -> Result<String, String> {
    let mut index = 0;
    let mut value = None;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--manifest" {
            let next = args
                .get(index + 1)
                .ok_or_else(|| "--manifest requires a value".to_owned())?;
            value = Some(next.clone());
            index += 2;
        } else if let Some(rest) = arg.strip_prefix("--manifest=") {
            if rest.is_empty() {
                return Err("--manifest requires a value".to_owned());
            }
            value = Some(rest.to_owned());
            index += 1;
        } else {
            return Err(format!("unexpected argument {arg}"));
        }
    }
    value.ok_or_else(|| "--manifest is required".to_owned())
}

fn fail_command(message: &str) -> ExitCode {
    println!(
        "{}",
        json!({"error": message, "schema_version": SCHEMA_VERSION})
    );
    ExitCode::FAILURE
}

fn default_preview() -> ExitCode {
    let outcome = read_bounded(io::stdin(), MAX_REQUEST_BYTES, "input")
        .and_then(|bytes| preview_envelope(&bytes).map_err(|error| error.to_string()));
    match outcome {
        Ok(value) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("invalid input: {message}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_preview(args: &[String]) -> ExitCode {
    let manifest_path = match manifest_flag(args) {
        Ok(path) => path,
        Err(message) => return fail_command(&message),
    };
    let manifest = match read_manifest_file(&manifest_path) {
        Ok(bytes) => bytes,
        Err(message) => return fail_command(&message),
    };
    let request = match read_bounded(io::stdin(), MAX_REQUEST_BYTES, "request") {
        Ok(bytes) => bytes,
        Err(message) => return fail_command(&message),
    };
    match preview(&manifest, &request) {
        Ok(value) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Err(error) => fail_command(&error.to_string()),
    }
}

fn cmd_describe(args: &[String]) -> ExitCode {
    let manifest_path = match manifest_flag(args) {
        Ok(path) => path,
        Err(message) => return fail_command(&message),
    };
    let manifest = match read_manifest_file(&manifest_path) {
        Ok(bytes) => bytes,
        Err(message) => return fail_command(&message),
    };
    match describe(&manifest) {
        Ok(value) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Err(error) => fail_command(&error.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => default_preview(),
        Some("help" | "--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some("preview") => cmd_preview(&args[1..]),
        Some("describe") => cmd_describe(&args[1..]),
        Some(other) => fail_command(&format!("unknown command {other}")),
    }
}
