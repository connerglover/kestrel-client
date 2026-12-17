//! In-memory v1 .kplugin inspection and encoding for the FPS display ABI.
//!
//! On disk, the seven ASCII bytes KPLUGIN and one format version byte precede
//! the little-endian u32 JSON and Wasm lengths, in that order. The two payloads
//! follow immediately. The manifest is a strict UTF-8 JSON object. Digests
//! establish byte identity. Publishers and other metadata are self-declared.

use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::MAX_MODULE_BYTES;

const MAGIC: &[u8; 7] = b"KPLUGIN";
const HEADER_BYTES: usize = 16;
const WASM_HEADER: &[u8] = b"\0asm\x01\0\0\0";
pub const FORMAT_VERSION: u8 = 1;
pub const MAX_MANIFEST_BYTES: usize = 4 * 1024;
pub const MAX_PACKAGE_BYTES: usize = HEADER_BYTES + MAX_MANIFEST_BYTES + MAX_MODULE_BYTES;
pub const HOST_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Exact version of the SDK accepted by this host's v1 package ABI.
pub const SDK_VERSION: &str = "0.1.0-dev.1";
pub const FPS_PERMISSION: &str = "read_fps";

/// Unverified, display-only metadata. IDs are lowercase, dotted identifiers.
/// Labels and IDs must always be treated as data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Metadata {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub sdk_version: String,
    pub host_requirement: String,
}

/// The bounded envelope and its digests have been inspected. Host admission
/// and a trusted, explicit FPS grant are still required before activation.
#[derive(Debug)]
pub struct Package<'a> {
    metadata: Metadata,
    module: &'a [u8],
    package_sha256: [u8; 32],
    module_sha256: [u8; 32],
}

impl<'a> Package<'a> {
    pub fn metadata(&self) -> &Metadata {
        &self.metadata
    }

    pub fn module(&self) -> &'a [u8] {
        self.module
    }

    /// SHA-256 of all package bytes, including the exact manifest.
    pub fn package_sha256(&self) -> [u8; 32] {
        self.package_sha256
    }

    pub fn module_sha256(&self) -> [u8; 32] {
        self.module_sha256
    }
}

/// Stable diagnostics that never echo untrusted package strings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Header,
    UnsupportedFormat,
    Limit,
    Length,
    Manifest,
    Metadata,
    Version,
    IncompatibleSdk,
    IncompatibleHost,
    ModuleHeader,
    ModuleDigest,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Header => "invalid .kplugin header",
            Self::UnsupportedFormat => "unsupported .kplugin format version",
            Self::Limit => ".kplugin exceeds a size limit",
            Self::Length => ".kplugin payload lengths do not match the file",
            Self::Manifest => "invalid or unsupported .kplugin manifest",
            Self::Metadata => "invalid .kplugin identity or label",
            Self::Version => "invalid .kplugin semantic version or host requirement",
            Self::IncompatibleSdk => ".kplugin SDK version is incompatible",
            Self::IncompatibleHost => ".kplugin host requirement is incompatible",
            Self::ModuleHeader => ".kplugin payload lacks a core WebAssembly v1 header",
            Self::ModuleDigest => ".kplugin module SHA-256 does not match the manifest",
        })
    }
}

impl std::error::Error for Error {}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    id: String,
    name: String,
    publisher: String,
    version: String,
    sdk_version: String,
    host_requirement: String,
    permissions: [String; 1],
    dependencies: [String; 0],
    module_sha256: String,
}

/// Encode an FPS package. This checks the envelope inputs without loading Wasm.
pub fn encode(metadata: &Metadata, module: &[u8]) -> Result<Vec<u8>, Error> {
    validate_metadata(metadata)?;
    check_module_header(module)?;
    let Metadata {
        id,
        name,
        publisher,
        version,
        sdk_version,
        host_requirement,
    } = metadata.clone();
    let manifest = serde_json::to_vec(&Manifest {
        id,
        name,
        publisher,
        version,
        sdk_version,
        host_requirement,
        permissions: [FPS_PERMISSION.into()],
        dependencies: [],
        module_sha256: digest_hex(&Sha256::digest(module).into()),
    })
    .map_err(|_| Error::Manifest)?;
    if manifest.len() > MAX_MANIFEST_BYTES {
        return Err(Error::Limit);
    }

    let mut bytes = Vec::with_capacity(HEADER_BYTES + manifest.len() + module.len());
    bytes.extend_from_slice(MAGIC);
    bytes.push(FORMAT_VERSION);
    bytes.extend_from_slice(&(manifest.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&(module.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&manifest);
    bytes.extend_from_slice(module);
    Ok(bytes)
}

/// Inspect an already bounded read. This performs no filesystem access,
/// extraction, Wasm compilation, or execution.
pub fn inspect(bytes: &[u8]) -> Result<Package<'_>, Error> {
    if bytes.len() > MAX_PACKAGE_BYTES {
        return Err(Error::Limit);
    }
    let (header, payload) = bytes.split_at_checked(HEADER_BYTES).ok_or(Error::Header)?;
    if &header[..7] != MAGIC {
        return Err(Error::Header);
    }
    if header[7] != FORMAT_VERSION {
        return Err(Error::UnsupportedFormat);
    }
    let manifest_len = read_length(&header[8..12]);
    let module_len = read_length(&header[12..16]);
    if manifest_len > MAX_MANIFEST_BYTES || module_len > MAX_MODULE_BYTES {
        return Err(Error::Limit);
    }
    if payload.len() != manifest_len + module_len {
        return Err(Error::Length);
    }
    let (manifest_bytes, module) = payload.split_at(manifest_len);
    // Serde's struct visitors also accept positional sequences. This format
    // requires named fields, including their duplicate and unknown-key checks.
    let first = manifest_bytes
        .iter()
        .find(|byte| !byte.is_ascii_whitespace());
    if first != Some(&b'{') {
        return Err(Error::Manifest);
    }
    let Manifest {
        id,
        name,
        publisher,
        version,
        sdk_version,
        host_requirement,
        module_sha256: claimed_digest,
        permissions,
        ..
    } = serde_json::from_slice(manifest_bytes).map_err(|_| Error::Manifest)?;

    if permissions[0] != FPS_PERMISSION {
        return Err(Error::Manifest);
    }
    let metadata = Metadata {
        id,
        name,
        publisher,
        version,
        sdk_version,
        host_requirement,
    };
    validate_metadata(&metadata)?;
    check_module_header(module)?;
    let module_sha256 = Sha256::digest(module).into();
    if claimed_digest != digest_hex(&module_sha256) {
        return Err(Error::ModuleDigest);
    }
    Ok(Package {
        metadata,
        module,
        package_sha256: Sha256::digest(bytes).into(),
        module_sha256,
    })
}

fn read_length(field: &[u8]) -> usize {
    u32::from_le_bytes(field.try_into().expect("four-byte length field")) as usize
}

fn check_module_header(module: &[u8]) -> Result<(), Error> {
    if module.len() > MAX_MODULE_BYTES {
        return Err(Error::Limit);
    }
    if !module.starts_with(WASM_HEADER) {
        return Err(Error::ModuleHeader);
    }
    Ok(())
}

/// Validate author-supplied identity and compatibility before invoking tools.
pub fn validate_metadata(metadata: &Metadata) -> Result<(), Error> {
    let id = &metadata.id;
    if !valid_id(id) || !valid_label(&metadata.name) || !valid_label(&metadata.publisher) {
        return Err(Error::Metadata);
    }
    let bounded_version = |text: &str| text.len() <= 128;
    if !bounded_version(&metadata.version)
        || !bounded_version(&metadata.sdk_version)
        || !bounded_version(&metadata.host_requirement)
    {
        return Err(Error::Version);
    }
    semver::Version::parse(&metadata.version).map_err(|_| Error::Version)?;
    semver::Version::parse(&metadata.sdk_version).map_err(|_| Error::Version)?;
    let requirement =
        semver::VersionReq::parse(&metadata.host_requirement).map_err(|_| Error::Version)?;
    if metadata.sdk_version != SDK_VERSION {
        return Err(Error::IncompatibleSdk);
    }
    let host = semver::Version::parse(HOST_VERSION).expect("Cargo package version is SemVer");
    if !requirement.matches(&host) {
        return Err(Error::IncompatibleHost);
    }
    Ok(())
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() <= 96 && id.contains('.') && id.split('.').all(valid_id_component)
}

fn valid_id_component(component: &str) -> bool {
    let alphanumeric = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    let bytes = component.as_bytes();
    bytes.first().copied().is_some_and(alphanumeric)
        && bytes.last().copied().is_some_and(alphanumeric)
        && component
            .bytes()
            .all(|byte| alphanumeric(byte) || byte == b'-')
}

pub(crate) fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 128
        && label.trim() == label
        && !label.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
                )
        })
}

/// Identify locally built and inspected artifacts by their exact bytes.
pub fn sha256_hex(bytes: &[u8]) -> String {
    digest_hex(&Sha256::digest(bytes).into())
}

fn digest_hex(digest: &[u8; 32]) -> String {
    use fmt::Write;
    let mut hex = String::with_capacity(64);
    for byte in digest {
        write!(hex, "{byte:02x}").expect("writing to a String cannot fail");
    }
    hex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printable_labels_and_canonical_id_parts() {
        for label in ["FPS", "Pulsación", "毎秒フレーム数", "قياس الأداء"] {
            assert!(valid_label(label));
        }
        for label in [
            "",
            " line",
            "two\nlines",
            "fake\u{202e}author",
            "fake\u{2029}line",
        ] {
            assert!(!valid_label(label));
        }
        assert!(valid_label(&"é".repeat(64)));
        assert!(!valid_label(&"é".repeat(65)));

        assert!(valid_id_component("another-3"));
        for component in ["", "-start", "end-", "..", "UPPER", "a/b", "c:d", "a_b"] {
            assert!(!valid_id_component(component));
        }
    }

    #[test]
    fn module_digest_uses_canonical_lowercase_hex() {
        assert_eq!(
            digest_hex(&Sha256::digest(b"abc").into()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
