use super::{
    BackgroundSize, Diagnostic, FontFamily, Layer, MAX_DECLARATIONS, MAX_RULES, MAX_SOURCE_BYTES,
    Property, Sheet, Style, parser,
};
use std::{collections::BTreeSet, fmt::Write as _};

impl Sheet {
    /// Export resolved normal and pressed styles for the supplied bare IDs.
    ///
    /// Append the snapshot in the same layer as existing rules to replace the
    /// listed elements' styles, subject to the combined stylesheet limits.
    pub fn snapshot(&self, ids: &[&str]) -> Result<String, Diagnostic> {
        let invalid = |message| Diagnostic::new("", Layer::User, 0..0, message);
        if ids.len() > MAX_RULES / 2 || ids.len() > MAX_DECLARATIONS / (2 * Property::COUNT) {
            return Err(invalid(
                "stylesheet snapshot rule or declaration limit exceeded",
            ));
        }
        let mut sorted = BTreeSet::new();
        for &id in ids {
            if !parser::valid_id(id) {
                return Err(invalid(
                    "expected an ASCII element identifier of 1-128 bytes",
                ));
            }
            if !sorted.insert(id) {
                return Err(invalid(
                    "duplicate element identifier in stylesheet snapshot",
                ));
            }
        }

        let mut out = String::new();
        for id in sorted {
            if !out.is_empty() {
                out.push('\n');
            }
            writeln!(out, "#{id} {{").unwrap();
            declarations(&mut out, self.resolve(id, false), "    ");
            out.push_str("\n    &:pressed {\n");
            declarations(&mut out, self.resolve(id, true), "        ");
            out.push_str("    }\n}\n");
            if out.len() > MAX_SOURCE_BYTES {
                return Err(invalid("stylesheet snapshot byte limit exceeded"));
            }
        }
        Ok(out)
    }
}

fn color([r, g, b, a]: [u8; 4]) -> String {
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn declarations(out: &mut String, style: Style, indent: &str) {
    let mut write =
        |property, value: String| writeln!(out, "{indent}{property}: {value};").unwrap();
    let px = |value: f32| format!("{value}px");
    write("x", px(style.x));
    write("y", px(style.y));
    write("offset-x", px(style.offset_x));
    write("offset-y", px(style.offset_y));
    write("font-size", px(style.font_size));
    let family = match style.font_family {
        FontFamily::Resource => "resource",
        FontFamily::Interface => "interface",
    };
    write("font-family", family.into());
    write("padding", px(style.padding));
    let radius = match style.corner_radii {
        Some([tl, tr, br, bl]) => format!("{tl}px {tr}px {br}px {bl}px"),
        None => px(style.border_radius),
    };
    write("border-radius", radius);
    write("opacity", style.opacity.to_string());
    write("scale", style.scale.to_string());
    write("color", color(style.color));
    let background = match style.gradient {
        Some(gradient) => format!(
            "linear-gradient({}deg, {}, {})",
            gradient.angle,
            color(gradient.start),
            color(gradient.end)
        ),
        None => color(style.background),
    };
    write("background", background);
    let image = if style.background_image {
        "asset(self)"
    } else {
        "none"
    };
    write("background-image", image.into());
    let size = match style.background_size {
        BackgroundSize::Cover => "cover",
        BackgroundSize::Contain => "contain",
        BackgroundSize::Stretch => "stretch",
        BackgroundSize::Tile => "tile",
    };
    write("background-size", size.into());
    let border = match style.border {
        Some(border) => format!("{}px solid {}", border.width, color(border.color)),
        None => "none".into(),
    };
    write("border", border);
    let shadow = match style.shadow {
        Some(shadow) => format!(
            "{}px {}px {}px {}",
            shadow.x,
            shadow.y,
            shadow.blur,
            color(shadow.color)
        ),
        None => "none".into(),
    };
    write("box-shadow", shadow);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_every_resolved_property_without_private_source() {
        let source = Sheet::parse(
            "/* private note */ * { --ink: #12345678; --unit: 2px; color: var(--ink); }
             #private { y: 7px; }
             #target {
                x: calc(var(--unit) * -3); y: 32px; offset-x: -1.5px; offset-y: 2.25px;
                font-size: 0.000000000000000000000000000000000000000000001px;
                font-family: interface; padding: 4px; border-radius: 1px 2px 3px 4px;
                opacity: .125; scale: calc(4 / 3);
                background: linear-gradient(-22.5deg, #a1b2c3d4, #fff0);
                border: 2.5px solid #7779; box-shadow: -2.75px 1px 5.125px #ef47;
                &:pressed { --ink: #fff7; background: #abc7; border: none; box-shadow: none; }
             }",
        )
        .unwrap();
        let ids = ["target", "fresh"];
        let snapshot = source.snapshot(&ids).unwrap();
        assert!(snapshot.starts_with("#fresh {"));
        assert_eq!(snapshot, source.snapshot(&["fresh", "target"]).unwrap());
        for private in ["private", "var(", "calc(", "--ink", "/*"] {
            assert!(!snapshot.contains(private), "{snapshot}");
        }
        let standalone = Sheet::parse(&snapshot).unwrap();
        for id in ids {
            for pressed in [false, true] {
                assert_eq!(standalone.resolve(id, pressed), source.resolve(id, pressed));
            }
        }
        assert_eq!(standalone.resolve("private", false), Style::default());
    }

    #[test]
    fn appending_snapshot_overrides_old_normal_and_pressed_styles_in_scope() {
        let old = "* { x: 200px; color: #f00; }
            #target {
                background: linear-gradient(1deg, #000, #abc); scale: 2;
                &:pressed {
                    font-family: interface; scale: 3; box-shadow: 1px 1px #222;
                    border-radius: 8px 2px; border: 2px solid #345; offset-x: 10px;
                }
            }
            #untouched:pressed { opacity: .5; }";
        let desired = Sheet::parse("#target { y: 91px; }").unwrap();
        let snapshot = desired.snapshot(&["target"]).unwrap();
        let combined = Sheet::parse(&format!("{old}\n{snapshot}")).unwrap();
        let original = Sheet::parse(old).unwrap();
        for pressed in [false, true] {
            assert_eq!(
                combined.resolve("target", pressed),
                desired.resolve("target", pressed)
            );
            assert_eq!(
                combined.resolve("untouched", pressed),
                original.resolve("untouched", pressed)
            );
        }
    }

    #[test]
    fn rejects_invalid_ids_duplicates_and_oversized_output() {
        let sheet = Sheet::default();
        for ids in &[
            &[""] as &[_],
            &["#fps"],
            &["fps:pressed"],
            &["a", "a"],
            &["é"],
            &["1fps"],
        ] {
            assert!(sheet.snapshot(ids).is_err(), "{ids:?}");
        }
        assert_eq!(sheet.snapshot(&[]).unwrap(), "");
        let names: Vec<_> = (0..MAX_DECLARATIONS / (2 * Property::COUNT))
            .map(|i| format!("{}_{}", "long".repeat(30), i))
            .collect();
        let ids: Vec<_> = names.iter().map(String::as_str).collect();
        assert!(sheet.snapshot(&ids).is_err());
    }
}
