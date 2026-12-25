//! Standalone starter/reference template for an offline, configuration-driven
//! ProofMesh research bench component (`workbench-v1`).
//!
//! A bench manifest (`bench.json`) declares work kinds, delivery kinds and the
//! verification capabilities attached to them. Requests are checked against
//! the manifest; nothing is executed and no verdict is produced.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Schema version shared with the workbench-v1 contract.
pub const SCHEMA_VERSION: u8 = 1;
/// Upper bound for one request read by the CLI.
pub const MAX_REQUEST_BYTES: usize = 16 * 1024;
/// Upper bound for a manifest file.
pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
/// Contract limit on each kind table.
pub const MAX_KINDS: usize = 64;
/// Limit on the extra capabilities declared by one delivery kind.
pub const MAX_CAPABILITIES_PER_DELIVERY_KIND: usize = 64;

/// Canonical protocol identifier rule shared across ProofMesh contracts:
/// 1..=128 ASCII bytes, starting with an ASCII letter or digit, remaining
/// bytes in `[A-Za-z0-9_.:-]`, and never containing `..`.
pub fn is_valid_protocol_identifier(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=128).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && !value.contains("..")
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_:.".contains(&c))
}

/// Identifier rule shared with the workbench contract; delegates to
/// [`is_valid_protocol_identifier`].
pub fn identifier(value: &str) -> bool {
    is_valid_protocol_identifier(value)
}

/// `content_sha256` must be 64 lowercase hexadecimal characters.
pub fn lowercase_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

fn text_ok(value: &str) -> bool {
    let chars = value.chars().count();
    (1..=128).contains(&chars) && !value.trim().is_empty() && !value.chars().any(char::is_control)
}

/// `0`, `0.0`, `0.0.0` and dot/zero-only strings are not usable manifest versions.
fn zero_version(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b == b'0' || b == b'.')
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    TooLarge { what: &'static str, limit: usize },
    InvalidJson(String),
    SchemaVersion(u8),
    ZeroVersion,
    InvalidIdentifier(String),
    InvalidDisplayName,
    InvalidLabel(String),
    EmptyKindSet(&'static str),
    TooManyKinds(&'static str),
    TooManyCapabilities(String),
    DuplicateCapability(String),
    AutoAcceptNotAllowed,
    ZeroWorkVersion,
    InvalidDigest,
    BenchMismatch { expected: String, actual: String },
    ManifestVersionMismatch { expected: String, actual: String },
    UnsupportedCapability(String),
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge { what, limit } => write!(f, "{what} exceeds {limit} bytes"),
            Self::InvalidJson(message) => write!(f, "invalid json: {message}"),
            Self::SchemaVersion(version) => write!(f, "unsupported schema_version {version}"),
            Self::ZeroVersion => write!(f, "version must not be zero"),
            Self::InvalidIdentifier(field) => write!(f, "invalid identifier in {field}"),
            Self::InvalidDisplayName => {
                write!(f, "display_name must be 1..=128 non-control characters")
            }
            Self::InvalidLabel(field) => {
                write!(f, "{field} must be 1..=128 non-control characters")
            }
            Self::EmptyKindSet(field) => write!(f, "{field} must not be empty"),
            Self::TooManyKinds(field) => write!(f, "{field} has too many entries"),
            Self::TooManyCapabilities(field) => write!(f, "{field} has too many capabilities"),
            Self::DuplicateCapability(field) => write!(f, "duplicate capability in {field}"),
            Self::AutoAcceptNotAllowed => {
                write!(f, "auto_accept_on_verify_pass must be false or omitted")
            }
            Self::ZeroWorkVersion => write!(f, "work_version must be positive"),
            Self::InvalidDigest => {
                write!(f, "content_sha256 must be 64 lowercase hex characters")
            }
            Self::BenchMismatch { expected, actual } => {
                write!(
                    f,
                    "bench_id mismatch: manifest is {expected}, request is {actual}"
                )
            }
            Self::ManifestVersionMismatch { expected, actual } => {
                write!(
                    f,
                    "manifest_version mismatch: manifest is {expected}, request is {actual}"
                )
            }
            Self::UnsupportedCapability(capability) => {
                write!(f, "unsupported capability {capability}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// One workbench manifest. Unknown fields are rejected at every level.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u8,
    pub bench_id: String,
    pub display_name: String,
    pub version: String,
    pub work_kinds: std::collections::BTreeMap<String, WorkKind>,
    pub delivery_kinds: std::collections::BTreeMap<String, DeliveryKind>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct WorkKind {
    pub label: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DeliveryKind {
    /// Primary capability matched against a request.
    pub auto_verify_capability: String,
    /// Optional extra capabilities accepted for this delivery kind.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// The offline contract only allows omitting this field or setting `false`.
    #[serde(default)]
    pub auto_accept_on_verify_pass: bool,
}

impl DeliveryKind {
    /// Primary capability followed by any extra declared capabilities.
    pub fn all_capabilities(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.auto_verify_capability.as_str())
            .chain(self.capabilities.iter().map(String::as_str))
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct DeliveryKindSummary {
    pub kind: String,
    pub auto_verify_capability: String,
    /// Sorted, de-duplicated union of the primary and extra capabilities.
    pub capabilities: Vec<String>,
    pub auto_accept_on_verify_pass: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ManifestSummary {
    pub bench_id: String,
    pub display_name: String,
    pub version: String,
    pub work_kinds: Vec<String>,
    pub delivery_kinds: Vec<DeliveryKindSummary>,
    pub capabilities: Vec<String>,
    pub auto_accept: bool,
}

impl Manifest {
    /// Parse and validate a manifest. Inputs above [`MAX_MANIFEST_BYTES`] are
    /// rejected before parsing.
    pub fn parse(bytes: &[u8]) -> Result<Self, ConfigError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(ConfigError::TooLarge {
                what: "manifest",
                limit: MAX_MANIFEST_BYTES,
            });
        }
        let manifest: Self =
            serde_json::from_slice(bytes).map_err(|e| ConfigError::InvalidJson(e.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ConfigError::SchemaVersion(self.schema_version));
        }
        if !identifier(&self.bench_id) {
            return Err(ConfigError::InvalidIdentifier("bench_id".to_owned()));
        }
        if !text_ok(&self.display_name) {
            return Err(ConfigError::InvalidDisplayName);
        }
        if matches!(self.version.as_str(), "" | "." | "..") {
            return Err(ConfigError::InvalidIdentifier("version".to_owned()));
        }
        if zero_version(&self.version) {
            return Err(ConfigError::ZeroVersion);
        }
        if !identifier(&self.version) {
            return Err(ConfigError::InvalidIdentifier("version".to_owned()));
        }
        if self.work_kinds.is_empty() {
            return Err(ConfigError::EmptyKindSet("work_kinds"));
        }
        if self.work_kinds.len() > MAX_KINDS {
            return Err(ConfigError::TooManyKinds("work_kinds"));
        }
        if self.delivery_kinds.is_empty() {
            return Err(ConfigError::EmptyKindSet("delivery_kinds"));
        }
        if self.delivery_kinds.len() > MAX_KINDS {
            return Err(ConfigError::TooManyKinds("delivery_kinds"));
        }
        for (name, kind) in &self.work_kinds {
            if !identifier(name) {
                return Err(ConfigError::InvalidIdentifier(format!(
                    "work_kinds key {name}"
                )));
            }
            if !text_ok(&kind.label) {
                return Err(ConfigError::InvalidLabel(format!(
                    "work_kinds.{name}.label"
                )));
            }
        }
        for (name, kind) in &self.delivery_kinds {
            if !identifier(name) {
                return Err(ConfigError::InvalidIdentifier(format!(
                    "delivery_kinds key {name}"
                )));
            }
            if !identifier(&kind.auto_verify_capability) {
                return Err(ConfigError::InvalidIdentifier(format!(
                    "delivery_kinds.{name}.auto_verify_capability"
                )));
            }
            if kind.auto_accept_on_verify_pass {
                return Err(ConfigError::AutoAcceptNotAllowed);
            }
            if kind.capabilities.len() > MAX_CAPABILITIES_PER_DELIVERY_KIND {
                return Err(ConfigError::TooManyCapabilities(format!(
                    "delivery_kinds.{name}.capabilities"
                )));
            }
            let mut seen = BTreeSet::new();
            for capability in &kind.capabilities {
                if !identifier(capability) {
                    return Err(ConfigError::InvalidIdentifier(format!(
                        "delivery_kinds.{name}.capabilities"
                    )));
                }
                if !seen.insert(capability.as_str()) || capability == &kind.auto_verify_capability {
                    return Err(ConfigError::DuplicateCapability(format!(
                        "delivery_kinds.{name}.capabilities"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Declared work kinds in sorted order.
    pub fn work_kind_names(&self) -> Vec<String> {
        self.work_kinds.keys().cloned().collect()
    }

    /// Declared delivery kinds in sorted order.
    pub fn delivery_kind_names(&self) -> Vec<String> {
        self.delivery_kinds.keys().cloned().collect()
    }

    /// Union of every declared capability, sorted and de-duplicated.
    pub fn capability_names(&self) -> Vec<String> {
        let mut names = BTreeSet::new();
        for kind in self.delivery_kinds.values() {
            for capability in kind.all_capabilities() {
                names.insert(capability.to_owned());
            }
        }
        names.into_iter().collect()
    }

    /// Delivery kinds that accept `capability`, in sorted order. Empty means
    /// the manifest does not allow the capability.
    pub fn delivery_kinds_for_capability(&self, capability: &str) -> Vec<String> {
        self.delivery_kinds
            .iter()
            .filter(|(_, kind)| kind.all_capabilities().any(|item| item == capability))
            .map(|(name, _)| name.clone())
            .collect()
    }

    pub fn summary(&self) -> ManifestSummary {
        let delivery_kinds = self
            .delivery_kinds
            .iter()
            .map(|(name, kind)| DeliveryKindSummary {
                kind: name.clone(),
                auto_verify_capability: kind.auto_verify_capability.clone(),
                capabilities: kind
                    .all_capabilities()
                    .map(str::to_owned)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                auto_accept_on_verify_pass: kind.auto_accept_on_verify_pass,
            })
            .collect();
        ManifestSummary {
            bench_id: self.bench_id.clone(),
            display_name: self.display_name.clone(),
            version: self.version.clone(),
            work_kinds: self.work_kind_names(),
            delivery_kinds,
            capabilities: self.capability_names(),
            auto_accept: self
                .delivery_kinds
                .values()
                .any(|kind| kind.auto_accept_on_verify_pass),
        }
    }
}

/// One request bound to a manifest version. The field set matches the
/// workbench-v1 contract; unknown fields are rejected.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub schema_version: u8,
    pub request_id: String,
    pub project_id: String,
    pub bench_id: String,
    pub manifest_version: String,
    pub work_id: String,
    pub work_version: u64,
    pub delivery_id: String,
    pub capability: String,
    pub environment_id: String,
    pub content_sha256: String,
}

impl Request {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(ConfigError::SchemaVersion(self.schema_version));
        }
        if self.work_version == 0 {
            return Err(ConfigError::ZeroWorkVersion);
        }
        for (name, value) in [
            ("request_id", &self.request_id),
            ("project_id", &self.project_id),
            ("bench_id", &self.bench_id),
            ("manifest_version", &self.manifest_version),
            ("work_id", &self.work_id),
            ("delivery_id", &self.delivery_id),
            ("capability", &self.capability),
            ("environment_id", &self.environment_id),
        ] {
            if !identifier(value) {
                return Err(ConfigError::InvalidIdentifier(name.to_owned()));
            }
        }
        if !lowercase_sha256(&self.content_sha256) {
            return Err(ConfigError::InvalidDigest);
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    manifest: Manifest,
    request: Request,
}

fn checked_preview(manifest: &Manifest, request: &Request) -> Result<Value, ConfigError> {
    manifest.validate()?;
    request.validate()?;
    if request.bench_id != manifest.bench_id {
        return Err(ConfigError::BenchMismatch {
            expected: manifest.bench_id.clone(),
            actual: request.bench_id.clone(),
        });
    }
    if request.manifest_version != manifest.version {
        return Err(ConfigError::ManifestVersionMismatch {
            expected: manifest.version.clone(),
            actual: request.manifest_version.clone(),
        });
    }
    let matched_delivery_kinds = manifest.delivery_kinds_for_capability(&request.capability);
    if matched_delivery_kinds.is_empty() {
        return Err(ConfigError::UnsupportedCapability(
            request.capability.clone(),
        ));
    }
    Ok(json!({
        "request": request,
        "mode": "offline",
        "execution": "not_run",
        "verdict": null,
        "bench_id": manifest.bench_id,
        "manifest_version": manifest.version,
        "matched_delivery_kinds": matched_delivery_kinds,
        "allowed_work_kinds": manifest.work_kind_names(),
        "allowed_delivery_kinds": manifest.delivery_kind_names(),
        "allowed_capabilities": manifest.capability_names(),
    }))
}

/// Validate one request against one manifest and echo the request with an
/// offline, no-verdict status. No execution, network or write occurs.
pub fn preview(manifest_bytes: &[u8], request_bytes: &[u8]) -> Result<Value, ConfigError> {
    let manifest = Manifest::parse(manifest_bytes)?;
    preview_with_manifest(&manifest, request_bytes)
}

/// Same as [`preview`] with an already parsed manifest.
pub fn preview_with_manifest(
    manifest: &Manifest,
    request_bytes: &[u8],
) -> Result<Value, ConfigError> {
    if request_bytes.len() > MAX_REQUEST_BYTES {
        return Err(ConfigError::TooLarge {
            what: "request",
            limit: MAX_REQUEST_BYTES,
        });
    }
    let request: Request = serde_json::from_slice(request_bytes)
        .map_err(|e| ConfigError::InvalidJson(e.to_string()))?;
    checked_preview(manifest, &request)
}

/// Default CLI mode: stdin holds one JSON object
/// `{"manifest": ..., "request": ...}` of at most [`MAX_REQUEST_BYTES`].
pub fn preview_envelope(bytes: &[u8]) -> Result<Value, ConfigError> {
    if bytes.len() > MAX_REQUEST_BYTES {
        return Err(ConfigError::TooLarge {
            what: "input",
            limit: MAX_REQUEST_BYTES,
        });
    }
    let envelope: Envelope =
        serde_json::from_slice(bytes).map_err(|e| ConfigError::InvalidJson(e.to_string()))?;
    checked_preview(&envelope.manifest, &envelope.request)
}

/// Validate a manifest and list the work kinds, delivery kinds, capabilities
/// and matched sets it declares.
pub fn describe(manifest_bytes: &[u8]) -> Result<Value, ConfigError> {
    let manifest = Manifest::parse(manifest_bytes)?;
    let summary = manifest.summary();
    Ok(json!({
        "mode": "offline",
        "bench_id": summary.bench_id,
        "display_name": summary.display_name,
        "version": summary.version,
        "work_kinds": summary.work_kinds,
        "delivery_kinds": summary.delivery_kinds,
        "capabilities": summary.capabilities,
        "auto_accept": summary.auto_accept,
    }))
}
