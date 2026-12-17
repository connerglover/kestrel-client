use kestrel_runtime::{
    Capability, Display, Frame, MAX_MODULE_BYTES, Plugin,
    package::{
        Error, FORMAT_VERSION, FPS_PERMISSION, HOST_VERSION, MAX_MANIFEST_BYTES, MAX_PACKAGE_BYTES,
        Metadata, SDK_VERSION, encode, inspect,
    },
};
use serde_json::{Value, json};

const HEADER_BYTES: usize = 16;
const WASM_HEADER: &[u8] = b"\0asm\x01\0\0\0";

fn metadata() -> Metadata {
    Metadata {
        id: "example.hud-fps".into(),
        name: "Example FPS".into(),
        publisher: "Example Author".into(),
        version: "1.2.3".into(),
        sdk_version: SDK_VERSION.into(),
        host_requirement: format!("={HOST_VERSION}"),
    }
}

fn split(package: &[u8]) -> (&[u8], &[u8]) {
    let manifest_len = u32::from_le_bytes(package[8..12].try_into().unwrap()) as usize;
    package[HEADER_BYTES..].split_at(manifest_len)
}

fn replace_manifest(package: &[u8], manifest: &[u8]) -> Vec<u8> {
    let (_, module) = split(package);
    [
        &package[..8],
        &(manifest.len() as u32).to_le_bytes(),
        &package[12..16],
        manifest,
        module,
    ]
    .concat()
}

#[test]
fn round_trip_and_fps_admission() {
    let module = wat::parse_str(
        r#"(module (func (export "kestrel_fps_v1") (param i32) (result i32) local.get 0))"#,
    )
    .unwrap();
    let metadata = metadata();
    let bytes = encode(&metadata, &module).unwrap();
    assert_eq!(bytes, encode(&metadata, &module).unwrap());
    assert_eq!(&bytes[..7], b"KPLUGIN");
    assert_eq!(bytes[7], FORMAT_VERSION);
    assert_eq!(&split(&bytes).1, &module);
    assert_eq!(inspect(&bytes).unwrap().metadata(), &metadata);
    let inspected = inspect(&bytes).unwrap();
    assert_eq!(inspected.module(), module);
    let manifest: Value = serde_json::from_slice(split(&bytes).0).unwrap();
    assert_eq!(manifest["permissions"], json!([FPS_PERMISSION]));
    assert_eq!(manifest["dependencies"], json!([]));

    let alternate_bytes = encode(
        &Metadata {
            name: "Other FPS".into(),
            ..metadata
        },
        &module,
    )
    .unwrap();
    let alternate = inspect(&alternate_bytes).unwrap();
    assert_eq!(alternate.module_sha256(), inspected.module_sha256());
    assert_ne!(alternate.package_sha256(), inspected.package_sha256());

    let mut runtime = Plugin::load(inspected.module(), Capability::Fps).unwrap();
    assert_eq!(
        runtime.update(Frame {
            fps: 144,
            ..Frame::default()
        }),
        Ok(Display::Fps(144))
    );
}

#[test]
fn inspection_does_not_instantiate_a_guest() {
    let module =
        wat::parse_str(r#"(module (func $forbidden unreachable) (start $forbidden))"#).unwrap();
    let bytes = encode(&metadata(), &module).unwrap();
    let inspected = inspect(&bytes).unwrap();
    assert_eq!(
        Plugin::load(inspected.module(), Capability::Fps).err(),
        Some(kestrel_runtime::Error::Forbidden)
    );

    let mut malformed = WASM_HEADER.to_vec();
    malformed.extend_from_slice(&[0xff, 0xff]);
    let bytes = encode(&metadata(), &malformed).unwrap();
    assert!(Plugin::load(inspect(&bytes).unwrap().module(), Capability::Fps).is_err());
}

#[test]
fn rejects_every_truncation_and_forged_length() {
    let bytes = encode(&metadata(), WASM_HEADER).unwrap();
    for len in 0..bytes.len() {
        assert!(inspect(&bytes[..len]).is_err(), "accepted {len} bytes");
    }
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(inspect(&trailing).unwrap_err(), Error::Length);
    let mut future = bytes.clone();
    future[7] += 1;
    assert_eq!(inspect(&future).unwrap_err(), Error::UnsupportedFormat);

    for (offset, limit) in [(8, MAX_MANIFEST_BYTES), (12, MAX_MODULE_BYTES)] {
        let mut excessive = bytes.clone();
        excessive[offset..offset + 4].copy_from_slice(&((limit + 1) as u32).to_le_bytes());
        assert_eq!(inspect(&excessive).unwrap_err(), Error::Limit);
    }
    assert_eq!(
        inspect(&vec![0; MAX_PACKAGE_BYTES + 1]).unwrap_err(),
        Error::Limit
    );
    assert_eq!(
        encode(&metadata(), &vec![0; MAX_MODULE_BYTES + 1]).unwrap_err(),
        Error::Limit
    );
}

#[test]
fn rejects_tampered_module() {
    let module = wat::parse_str("(module (func nop))").unwrap();
    let mut bytes = encode(&metadata(), &module).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    assert_eq!(inspect(&bytes).unwrap_err(), Error::ModuleDigest);
    let module_offset = bytes.len() - module.len();
    bytes[module_offset] = b'!';
    assert_eq!(inspect(&bytes).unwrap_err(), Error::ModuleHeader);
}

#[test]
fn rejects_unrecognized_and_ambiguous_manifest_data() {
    let bytes = encode(&metadata(), WASM_HEADER).unwrap();
    let manifest = split(&bytes).0;
    let valid: Value = serde_json::from_slice(manifest).unwrap();

    for (key, invalid) in [
        ("official", json!(true)),
        ("assets", json!(["./image.png"])),
        ("path", json!("../module.wasm")),
        ("permissions", json!([])),
        ("permissions", json!(["read_fps", "read_keys"])),
        ("permissions", json!(["read_keys"])),
        ("permissions", json!([{"read_fps": null}])),
        ("dependencies", json!(["example.dependency"])),
        ("dependencies", Value::Null),
    ] {
        let mut changed = valid.clone();
        changed[key] = invalid;
        let forged = replace_manifest(&bytes, &serde_json::to_vec(&changed).unwrap());
        assert_eq!(inspect(&forged).unwrap_err(), Error::Manifest, "{key}");
    }

    let mut missing = valid;
    missing.as_object_mut().unwrap().remove("permissions");
    let forged = replace_manifest(&bytes, &serde_json::to_vec(&missing).unwrap());
    assert_eq!(inspect(&forged).unwrap_err(), Error::Manifest);

    let duplicate = [&br#"{"id":"example.other","#[..], &manifest[1..]].concat();
    assert_eq!(
        inspect(&replace_manifest(&bytes, &duplicate)).unwrap_err(),
        Error::Manifest
    );
    for invalid_json in [&b"[]"[..], &b"{\"\xff\": 1}"[..]] {
        assert_eq!(
            inspect(&replace_manifest(&bytes, invalid_json)).unwrap_err(),
            Error::Manifest
        );
    }
}

#[test]
fn checks_semver_and_host_compatibility_in_both_directions() {
    let bytes = encode(&metadata(), WASM_HEADER).unwrap();
    let valid: Value = serde_json::from_slice(split(&bytes).0).unwrap();
    for (key, value, error) in [
        ("id", "../example", Error::Metadata),
        ("version", "01.2.3", Error::Version),
        ("sdk_version", "0.0.0", Error::IncompatibleSdk),
        ("host_requirement", "https://example.org", Error::Version),
        ("host_requirement", "=99.0.0", Error::IncompatibleHost),
    ] {
        let mut manifest = valid.clone();
        manifest[key] = json!(value);
        assert_eq!(
            inspect(&replace_manifest(
                &bytes,
                &serde_json::to_vec(&manifest).unwrap(),
            ))
            .unwrap_err(),
            error
        );
        let mut meta = metadata();
        let target = match key {
            "id" => &mut meta.id,
            "version" => &mut meta.version,
            "sdk_version" => &mut meta.sdk_version,
            "host_requirement" => &mut meta.host_requirement,
            _ => unreachable!(),
        };
        *target = value.into();
        assert_eq!(encode(&meta, WASM_HEADER).unwrap_err(), error);
    }
}
