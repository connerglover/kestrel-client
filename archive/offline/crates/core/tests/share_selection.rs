// SPDX-License-Identifier: GPL-3.0-only
use kestrel_core::share::{
    MAX_BYTES,
    Selection::{Both, Fps, Keys},
    export, export_selected, preview, preview_selected,
};
use serde_json::{Value, json};

const V1: &str = "kestrel.style.v1";
const V2: &str = "kestrel.style.v2";
const SOURCE: &str = "/* PRIVATE */ #private { x: 999px; } #fps { x: 777px; }
    #keys { y: 81px; opacity: .25; background: #1234; }
    #fps { x: -42px; color: #abc; padding: 4px; }";
const FPS: &str = "#fps { x: -42px; y: 0px; padding: 4px; border-radius: 0px; \
    font-size: 16px; opacity: 1; color: #aabbccff; background: #00000000; }\n";
const KEYS: &str = "#keys { x: 0px; y: 81px; padding: 0px; border-radius: 0px; \
    font-size: 16px; opacity: 0.25; color: #ffffffff; background: #11223344; }\n";

#[test]
fn both_keeps_v1_and_preview_can_narrow_without_adding_defaults() {
    let document = export_selected(SOURCE, Both).unwrap();
    let both = format!("{FPS}{KEYS}");
    assert_eq!(document, export(SOURCE).unwrap());
    assert_eq!(
        serde_json::from_str::<Value>(&document).unwrap(),
        json!({"format": V1, "kss": both})
    );
    let bytes = document.as_bytes();
    assert_eq!(preview(bytes).unwrap(), both);
    assert_eq!(preview_selected(bytes, Both).unwrap(), both);
    assert_eq!(preview_selected(bytes, Fps).unwrap(), FPS);
    assert_eq!(preview_selected(bytes, Keys).unwrap(), KEYS);
}

#[test]
fn single_widget_excludes_private_and_unselected_values_and_cannot_be_widened() {
    for (selected, other, id, line) in [(Fps, Keys, "fps", FPS), (Keys, Fps, "keys", KEYS)] {
        let document = export_selected(SOURCE, selected).unwrap();
        assert_eq!(document, export_selected(line, selected).unwrap());
        assert_eq!(
            serde_json::from_str::<Value>(&document).unwrap(),
            json!({"format": V2, "selection": id, "kss": line})
        );
        let bytes = document.as_bytes();
        assert_eq!(preview(bytes).unwrap(), line);
        assert_eq!(preview_selected(bytes, selected).unwrap(), line);
        assert_eq!(preview_selected(bytes, Both).unwrap(), line);
        assert!(preview_selected(bytes, other).is_err());
    }
}

#[test]
fn filtering_cannot_discard_invalid_input_or_repair_an_unselected_rule() {
    let invalid = format!("{FPS}#keys {{ code: PRIVATE; }}");
    for selected in [Fps, Keys, Both] {
        let error = export_selected(&invalid, selected).unwrap_err();
        assert!(!error.to_string().contains("PRIVATE"));
    }
    let partly_canonical = format!("{FPS}#keys {{ y: 81px; }}\n");
    let document = json!({"format": V1, "kss": partly_canonical});
    reject(document.to_string().as_bytes());
}

#[track_caller]
fn reject(bytes: &[u8]) {
    for requested in [Fps, Keys, Both] {
        let error =
            preview_selected(bytes, requested).expect_err("invalid style exchange accepted");
        assert!(!error.to_string().contains("PRIVATE"));
    }
}

#[test]
fn format_selection_and_selectors_must_agree_before_filtering() {
    let both = format!("{FPS}{KEYS}");
    for document in [
        json!({"format": V1, "selection": "fps", "kss": both}),
        json!({"format": V1, "kss": FPS}),
        json!({"format": V1, "kss": format!("{both}#private {{}}\n")}),
        json!({"format": V2, "kss": FPS}),
        json!({"format": V2, "selection": null, "kss": FPS}),
        json!({"format": V2, "selection": "both", "kss": both}),
        json!({"format": V2, "selection": "fps", "kss": both}),
        json!({"format": V2, "selection": "keys", "kss": FPS}),
        json!({"format": V2, "selection": "fps", "kss": KEYS}),
        json!({"format": V2, "selection": "FPS", "kss": FPS}),
        json!({"format": V2, "selection": "fps", "kss": FPS.replace("#fps", "#private")}),
        json!({"format": V2, "selection": "fps", "kss": format!("{FPS}{FPS}")}),
        json!({"format": V2, "selection": "fps", "kss": format!("/* PRIVATE */{FPS}")}),
        json!({"format": V2, "selection": "keys", "kss": "#keys { y: 81px; }"}),
        json!([V2, "fps", FPS]),
    ] {
        reject(document.to_string().as_bytes());
    }
}

#[test]
fn reject_metadata_and_duplicate_selection_even_if_last_value_matches() {
    for field in [
        "code", "grants", "expert", "account", "path", "trust", "extra",
    ] {
        let mut document = json!({"format": V2, "selection": "fps", "kss": FPS});
        document[field] = json!("PRIVATE");
        reject(document.to_string().as_bytes());
    }
    let line = json!(FPS);
    let duplicate =
        format!(r#"{{"format":"{V2}","selection":"keys","selection":"fps","kss":{line}}}"#);
    reject(duplicate.as_bytes());
}

#[test]
fn selected_exchange_enforces_complete_document_size() {
    let mut bytes = export_selected(SOURCE, Keys).unwrap().into_bytes();
    bytes.resize(MAX_BYTES, b' ');
    assert_eq!(preview_selected(&bytes, Keys).unwrap(), KEYS);
    bytes.push(b' ');
    reject(&bytes);
}
