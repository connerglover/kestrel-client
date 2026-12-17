use kestrel_runtime::package::{HOST_VERSION, Metadata, SDK_VERSION, validate_metadata};
use kestrel_store::{check_new_file, read_selected_file, selected_directory, write_new_file};
use serde::{Deserialize, Serialize};
use std::{error::Error, fs, path::Path};

const METADATA_LIMIT: usize = 4 * 1024;
const SOURCE_LIMIT: usize = 64 * 1024;
const FPS_SOURCE: &[u8] = include_bytes!("../../../../../plugins/fps.rs");
pub(super) const SDK_SOURCE: &[u8] = include_bytes!("../../../../sdk/src/lib.rs");
const PROJECT_CARGO: &[u8] = br#"[package]
name = "kestrel-fps-plugin"
version = "0.1.0"
edition = "2024"
license = "GPL-3.0-only"
publish = false

[lib]
crate-type = ["cdylib"]

[dependencies]
kestrel-sdk = { path = "sdk" }

[profile.dev]
panic = "abort"

[profile.release]
panic = "abort"

[workspace]
members = ["sdk"]
"#;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Project {
    id: String,
    name: String,
    publisher: String,
    version: String,
    sdk_version: String,
}

impl Project {
    fn metadata(self) -> Result<Metadata, Box<dyn Error>> {
        let metadata = Metadata {
            id: self.id,
            name: self.name,
            publisher: self.publisher,
            version: self.version,
            sdk_version: self.sdk_version,
            host_requirement: format!("={HOST_VERSION}"),
        };
        validate_metadata(&metadata)?;
        Ok(metadata)
    }
}

pub(super) fn new(root: &Path, id: &str) -> Result<(), Box<dyn Error>> {
    let project = Project {
        id: id.into(),
        name: "FPS display".into(),
        publisher: "Local author".into(),
        version: "0.1.0".into(),
        sdk_version: SDK_VERSION.into(),
    };
    let mut json = serde_json::to_vec_pretty(&project)?;
    json.push(b'\n');
    project.metadata()?;
    let sdk_cargo = format!(
        "[package]\nname = \"kestrel-sdk\"\nversion = \"{SDK_VERSION}\"\n\
         edition = \"2024\"\nlicense = \"MIT OR Apache-2.0\"\npublish = false\n"
    );
    check_new_file(root)?;
    fs::create_dir(root)?;
    for directory in ["src", "sdk", "sdk/src"] {
        let path = root.join(directory);
        check_new_file(&path)?;
        fs::create_dir(path)?;
    }
    for (path, bytes) in [
        ("src/lib.rs", FPS_SOURCE),
        ("sdk/src/lib.rs", SDK_SOURCE),
        ("Cargo.toml", PROJECT_CARGO),
        ("sdk/Cargo.toml", sdk_cargo.as_bytes()),
        (
            "LICENSE.txt",
            include_bytes!("../../../../../LICENSES/GPL-3.0-only.txt"),
        ),
        (
            "sdk/LICENSE-MIT.txt",
            include_bytes!("../../../../../LICENSES/MIT.txt"),
        ),
        (
            "sdk/LICENSE-APACHE.txt",
            include_bytes!("../../../../../LICENSES/Apache-2.0.txt"),
        ),
        ("kestrel.json", json.as_slice()),
    ] {
        write_new_file(&root.join(path), bytes)?;
    }
    Ok(())
}

pub(super) fn read(root: &Path) -> Result<(Metadata, Vec<u8>), Box<dyn Error>> {
    let root = selected_directory(root)?;
    let json = read_selected_file(&root.join("kestrel.json"), METADATA_LIMIT)?;
    if json
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        != Some(b'{')
    {
        return Err("Invalid plugin project metadata.".into());
    }
    let project: Project =
        serde_json::from_slice(&json).map_err(|_| "Invalid plugin project metadata.")?;
    let metadata = project.metadata()?;
    let source = read_selected_file(&root.join("src/lib.rs"), SOURCE_LIMIT)?;
    if source.is_empty() || std::str::from_utf8(&source).is_err() {
        return Err("Plugin source must contain UTF-8 Rust code.".into());
    }
    Ok((metadata, source))
}
