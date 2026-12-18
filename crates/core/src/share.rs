// SPDX-License-Identifier: GPL-3.0-only
//! Style exchange carries only resolved HUD styles. Preview never writes a profile.

use std::io::{self, ErrorKind};

use serde::{Deserialize, Serialize};

use crate::kss;

/// Limit on the complete UTF-8 exchange document, including JSON escaping.
pub const MAX_BYTES: usize = 8192;

/// Both exports both displays, or previews every display in the document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Both,
    Fps,
    Keys,
}

impl Selection {
    fn id(self) -> Option<&'static str> {
        match self {
            Self::Both => None,
            Self::Fps => Some("fps"),
            Self::Keys => Some("keys"),
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "format", deny_unknown_fields)]
enum Exchange {
    #[serde(rename = "kestrel.style.v1")]
    Both { kss: String },
    #[serde(rename = "kestrel.style.v2")]
    Single { selection: String, kss: String },
}

fn invalid() -> io::Error {
    io::Error::new(ErrorKind::InvalidData, "invalid style exchange")
}

/// Rebuild from typed styles so comments, custom IDs and profile data stay local.
pub fn export(source: &str) -> io::Result<String> {
    export_selected(source, Selection::Both)
}

/// Keep v1 for the complete pair. A v2 document carries exactly one display.
pub fn export_selected(source: &str, selection: Selection) -> io::Result<String> {
    let sheet = kss::parse(source).map_err(|_| invalid())?;
    let document = match selection.id() {
        None => Exchange::Both {
            kss: sheet.portable(),
        },
        Some(id) => Exchange::Single {
            selection: id.to_owned(),
            kss: sheet.portable_for(id).ok_or_else(invalid)?,
        },
    };
    let json = serde_json::to_string_pretty(&document).map_err(|_| invalid())?;
    if json.len() > MAX_BYTES {
        return Err(invalid());
    }
    Ok(json)
}

/// Return all included displays, without synthesizing a missing one.
pub fn preview(bytes: &[u8]) -> io::Result<String> {
    preview_selected(bytes, Selection::Both)
}

/// Validate the complete envelope and decoded KSS before filtering a v1 pair.
pub fn preview_selected(bytes: &[u8], selection: Selection) -> io::Result<String> {
    // Serde's derived struct visitor also accepts positional arrays.
    if bytes.len() > MAX_BYTES || !bytes.trim_ascii_start().starts_with(b"{") {
        return Err(invalid());
    }
    let document: Exchange = serde_json::from_slice(bytes).map_err(|_| invalid())?;
    let (included, source) = match document {
        Exchange::Both { kss } => (None, kss),
        Exchange::Single { selection, kss } => (Some(selection), kss),
    };
    let sheet = kss::parse(&source).map_err(|_| invalid())?;
    let canonical = match included.as_deref() {
        None => sheet.portable(),
        Some(id) => sheet.portable_for(id).ok_or_else(invalid)?,
    };
    if source != canonical {
        return Err(invalid());
    }
    match (included.as_deref(), selection.id()) {
        (Some(included), Some(requested)) if included != requested => Err(invalid()),
        (None, Some(requested)) => sheet.portable_for(requested).ok_or_else(invalid),
        _ => Ok(source),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORMAT: &str = "kestrel.style.v1";

    #[test]
    fn selected_exports_and_filtered_previews_agree() -> io::Result<()> {
        let source = "/* secret */ #local { x: 7px; } #fps { color: #abc; } #keys { x: 23px; }";
        let both = export(source)?;
        let sheet = kss::parse(source).unwrap();
        let encoded = serde_json::to_string(&sheet.portable())?;
        assert_eq!(
            both,
            format!("{{\n  \"format\": \"{FORMAT}\",\n  \"kss\": {encoded}\n}}")
        );
        assert_eq!(both, export_selected(source, Selection::Both)?);
        for (selection, other, id) in [
            (Selection::Fps, Selection::Keys, "fps"),
            (Selection::Keys, Selection::Fps, "keys"),
        ] {
            let json = export_selected(source, selection)?;
            let expected = sheet.portable_for(id).unwrap();
            let value: serde_json::Value = serde_json::from_str(&json)?;
            assert_eq!(
                value,
                serde_json::json!({
                    "format": "kestrel.style.v2", "selection": id, "kss": expected
                })
            );
            assert_eq!(preview(json.as_bytes())?, expected);
            assert_eq!(preview_selected(json.as_bytes(), selection)?, expected);
            assert_eq!(preview_selected(both.as_bytes(), selection)?, expected);
            assert!(preview_selected(json.as_bytes(), other).is_err());
            assert_eq!(export_selected(&expected, selection)?, json);
        }
        Ok(())
    }

    #[test]
    fn selection_cannot_hide_extra_data_or_fabricate_absent_displays() -> io::Result<()> {
        let single = export_selected("", Selection::Fps)?;
        let pair = export("")?;
        let prefix = r#""selection": "fps""#;
        for bad in [
            single.replace(prefix, r#""selection": "keys""#),
            single.replace(prefix, r#""selection": "other""#),
            single.replace(prefix, r#""selection": {"fps":null}"#),
            single.replace(r#""kestrel.style.v2""#, "1"),
            pair.replace(r#""kestrel.style.v1""#, "0"),
            pair.replace(
                "\"format\":",
                "\"format\": \"kestrel.style.v1\", \"format\":",
            ),
            single.replace(prefix, r#""selection": "fps", "selection": "fps""#),
            single.replace(prefix, r#""selection": "fps", "extra": "secret""#),
            single.replace("kestrel.style.v2", FORMAT),
            single.replace("#fps", "/*secret*/ #fps"),
            pair.replace("#keys", "/*secret*/ #keys"),
            pair.replace("\"kss\":", "\"selection\": null, \"kss\":"),
            pair.replace(FORMAT, "kestrel.style.v2")
                .replace("\"kss\":", "\"selection\": \"fps\", \"kss\":"),
        ] {
            for selection in [Selection::Both, Selection::Fps, Selection::Keys] {
                let error = preview_selected(bad.as_bytes(), selection).unwrap_err();
                assert_eq!(error.to_string(), "invalid style exchange");
            }
        }
        Ok(())
    }
    #[test]
    fn round_trip_exposes_only_resolved_hud_styles() -> io::Result<()> {
        let source = "/* private-secret */ #private { x: 1px; }
            #fps { color: #acf; } #keys { padding: 5px; opacity: .25; }";
        let json = export(source)?;
        assert!(!json.contains("private"));
        let clean = preview(json.as_bytes())?;
        assert_eq!(export(&clean)?, json);
        let original = kss::parse(source).unwrap();
        let shared = kss::parse(&clean).unwrap();
        for id in ["fps", "keys"] {
            assert_eq!(shared.style(id), original.style(id));
        }
        Ok(())
    }

    #[test]
    fn reject_noncanonical_styles_and_redact_errors() -> io::Result<()> {
        let clean = preview(export("")?.as_bytes())?;
        for extra in [
            " /* private-secret */",
            "#private {}",
            " ",
            "@import 'secret';",
        ] {
            let json = serde_json::json!({"format": FORMAT, "kss": format!("{clean}{extra}")});
            let error = preview(json.to_string().as_bytes()).unwrap_err();
            assert_eq!(error.to_string(), "invalid style exchange");
        }
        assert_eq!(
            export("secret").unwrap_err().to_string(),
            "invalid style exchange"
        );
        Ok(())
    }

    #[test]
    fn envelope_must_be_one_exact_object() -> io::Result<()> {
        let clean = preview(export("")?.as_bytes())?;
        let encoded = serde_json::to_string(&clean).unwrap();
        for bad in [
            format!(r#"["{FORMAT}",{encoded}]"#),
            format!(r#"{{"format":"{FORMAT}","kss":{encoded},"grants":["secret"]}}"#),
            format!(r#"{{"format":"{FORMAT}","kss":{encoded},"kss":{encoded}}}"#),
            format!(r#"{{"format":"kestrel.style.v2","kss":{encoded}}}"#),
            format!(r#"{{"format":"{FORMAT}"}}"#),
            format!(r#"{{"format":"{FORMAT}","kss":false}}"#),
            format!("{} {{}}", export("")?),
        ] {
            assert_eq!(
                preview(bad.as_bytes()).unwrap_err().to_string(),
                "invalid style exchange"
            );
        }
        assert!(preview(b"{\xff}").is_err());
        Ok(())
    }

    #[test]
    fn size_includes_whitespace_and_escaping() -> io::Result<()> {
        let mut bytes = export("#fps { font-size: 21px; }")?.into_bytes();
        bytes.resize(MAX_BYTES, b' ');
        assert!(preview(&bytes).is_ok());
        bytes.push(b' ');
        assert!(preview(&bytes).is_err());
        assert!(export(&" ".repeat(kss::MAX_BYTES + 1)).is_err());
        Ok(())
    }
}
