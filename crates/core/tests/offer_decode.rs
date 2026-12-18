// SPDX-License-Identifier: GPL-3.0-only
//! HOST-04. Synthetic JSON claims only. No provider, account or device access.
#![forbid(unsafe_code)]

use kestrel_core::host::{
    Capability::{OfflineRights, WorldGraph},
    Display::{HudOnly, WorldAndHud},
    DryRun::{CompatibleButUnverified, Incompatible},
    Reason,
};
use kestrel_core::host_offer::inspect;
use serde_json::{Value, json};

const LIMIT: usize = 65_536;
const NAMES: [&str; 9] = [
    "OfflineRights",
    "NativeSession",
    "WorldPersistence",
    "ResourcePacks",
    "TrustedActions",
    "FrameSnapshots",
    "SharedHud",
    "Disconnect",
    "WorldGraph",
];

fn fixture(count: usize) -> Value {
    let capabilities: Vec<_> = NAMES
        .iter()
        .cycle()
        .take(count)
        .map(|name| json!({"name": name, "version": {"major": 1, "minor": 0}}))
        .collect();
    json!({
        "schema": 1,
        "edition": "Java",
        "game_version": "1.8.9",
        "runtime": "NativeRust",
        "abi": {"major": 1, "minor": 0},
        "capabilities": capabilities
    })
}

fn malformed(bytes: &[u8]) {
    for display in [HudOnly, WorldAndHud] {
        assert_eq!(inspect(bytes, display), Err("invalid host offer"));
    }
}

#[test]
fn wire_counts_distinguish_missing_excess_and_decoder_limit() {
    let hud = fixture(8).to_string();
    assert_eq!(
        inspect(hud.as_bytes(), HudOnly),
        Ok(CompatibleButUnverified)
    );
    assert_eq!(
        inspect(hud.as_bytes(), WorldAndHud),
        Ok(Incompatible(Reason::Missing(WorldGraph)))
    );
    for display in [HudOnly, WorldAndHud] {
        for (count, expected) in [
            (0, Incompatible(Reason::Missing(OfflineRights))),
            (9, CompatibleButUnverified),
            (10, Incompatible(Reason::TooManyCapabilities)),
        ] {
            assert_eq!(
                inspect(fixture(count).to_string().as_bytes(), display),
                Ok(expected)
            );
        }
    }
    // A tenth declaration must be decoded before the compatibility decision.
    let mut malformed_tail = fixture(10);
    malformed_tail["capabilities"][9]["version"] = json!(null);
    malformed(malformed_tail.to_string().as_bytes());
    malformed(fixture(11).to_string().as_bytes());
}

#[test]
fn decoding_retains_unknown_and_duplicate_claims_in_order_without_echoing_names() {
    let mut document = fixture(9);
    document["capabilities"][1]["name"] = json!("OfflineRights");
    document["capabilities"][2]["name"] = json!("private-sentinel");
    assert_eq!(
        inspect(document.to_string().as_bytes(), HudOnly),
        Ok(Incompatible(Reason::Duplicate(OfflineRights)))
    );
    document["capabilities"].as_array_mut().unwrap().swap(1, 2);
    assert_eq!(
        inspect(document.to_string().as_bytes(), HudOnly),
        Ok(Incompatible(Reason::UnknownCapability))
    );
    for (key, value, reason) in [
        ("edition", "private-sentinel", Reason::Game),
        ("game_version", "1.8.９", Reason::Game),
        ("runtime", "private-sentinel", Reason::Runtime),
    ] {
        let mut changed = fixture(9);
        changed[key] = json!(value);
        assert_eq!(
            inspect(changed.to_string().as_bytes(), WorldAndHud),
            Ok(Incompatible(reason))
        );
    }
}

#[test]
fn reject_missing_unknown_and_duplicate_fields_in_each_object() {
    for path in ["", "/abi", "/capabilities/0", "/capabilities/0/version"] {
        let mut extra = fixture(9);
        extra.pointer_mut(path).unwrap()["private-sentinel"] = json!("private-sentinel");
        malformed(extra.to_string().as_bytes());
        let fields = fixture(9);
        for key in fields.pointer(path).unwrap().as_object().unwrap().keys() {
            let mut missing = fields.clone();
            let removed = missing
                .pointer_mut(path)
                .unwrap()
                .as_object_mut()
                .unwrap()
                .remove(key);
            assert!(removed.is_some());
            malformed(missing.to_string().as_bytes());
        }
    }

    // JSON maps discard duplicate keys, so introduce them directly on the wire.
    let source = fixture(9).to_string();
    for (field, duplicate) in [
        (r#""schema":"#, r#""schema":1,"schema":"#),
        (r#""edition":"#, r#""\u0065dition":"Java","edition":"#),
        (r#""abi":"#, r#""abi":{"major":1,"minor":0},"abi":"#),
        (r#""name":"#, r#""name":"private-sentinel","name":"#),
        (
            r#""version":"#,
            r#""version":{"major":1,"minor":0},"version":"#,
        ),
    ] {
        let bad = source.replacen(field, duplicate, 1);
        assert_ne!(bad, source);
        malformed(bad.as_bytes());
    }
    for path in ["/abi", "/capabilities/0/version"] {
        let mut document = fixture(9);
        *document.pointer_mut(path).unwrap() = json!("REPLACE");
        let bad = document
            .to_string()
            .replace(r#""REPLACE""#, r#"{"major":1,"minor":0,"\u006dinor":0}"#);
        malformed(bad.as_bytes());
    }
}

#[test]
fn positional_struct_arrays_and_non_integer_numbers_are_invalid() {
    let document = fixture(9);
    let array = json!([
        1,
        "Java",
        "1.8.9",
        "NativeRust",
        document["abi"],
        document["capabilities"]
    ]);
    malformed(array.to_string().as_bytes());
    for (path, value) in [
        ("/abi", json!([1, 0])),
        (
            "/capabilities/0",
            json!(["OfflineRights", {"major":1,"minor":0}]),
        ),
        ("/capabilities/0/version", json!([1, 0])),
        ("/capabilities", json!({})),
        ("/schema", json!(2)),
        ("/runtime", json!(null)),
        ("/capabilities/0/name", json!(false)),
    ] {
        let mut bad = document.clone();
        *bad.pointer_mut(path).unwrap() = value;
        malformed(bad.to_string().as_bytes());
    }
    for path in ["/schema", "/abi/major", "/capabilities/0/version/minor"] {
        for value in [json!(-1), json!(65536), json!(1.0), json!("1"), json!(true)] {
            let mut bad = document.clone();
            *bad.pointer_mut(path).unwrap() = value;
            malformed(bad.to_string().as_bytes());
        }
    }
    let mut maximum = document;
    maximum["capabilities"][8]["version"]["minor"] = json!(u16::MAX);
    assert_eq!(
        inspect(maximum.to_string().as_bytes(), HudOnly),
        Ok(Incompatible(Reason::UnsupportedVersion(WorldGraph)))
    );
}

#[test]
fn bytes_include_whitespace_and_exactly_one_complete_utf8_object() {
    let source = fixture(9).to_string();
    let escaped = source
        .replace("Java", r"J\u0061va")
        .replace("OfflineRights", r"Offline\u0052ights");
    assert_eq!(
        inspect(escaped.as_bytes(), WorldAndHud),
        Ok(CompatibleButUnverified)
    );
    let mut bytes = source.as_bytes().to_vec();
    bytes.resize(LIMIT, b' ');
    assert_eq!(inspect(&bytes, WorldAndHud), Ok(CompatibleButUnverified));
    bytes.push(b'\n');
    malformed(&bytes);
    for n in 0..source.len() {
        malformed(&source.as_bytes()[..n]);
    }
    for suffix in ["{}", "\0", " private-sentinel", " /* comment */"] {
        malformed(format!("{source}{suffix}").as_bytes());
    }
    let at = source.find("NativeRust").unwrap();
    for wrong in [
        &b"\xff"[..],
        b"\xc0\x80",
        b"\xed\xa0\x80",
        br"\uD800",
        br"\uDFFF",
    ] {
        let mut bad = source.as_bytes().to_vec();
        drop(bad.splice(at..at, wrong.iter().copied()));
        malformed(&bad);
    }
}
