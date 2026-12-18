// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use kestrel_core::kss::{Style, has_declarations, parse, resolve};

#[test]
fn each_removal_exposes_only_the_previous_winner_for_the_exact_id() {
    let mut text = concat!(
        "#fps{x:1px;color:#abc;}",
        "#fps{x:2px;x:3px;}",
        "#keys{x:3px;}#FPS{x:4px;}#fps{y:5px;}",
    )
    .to_owned();
    for previous in [2., 1., 0.] {
        text = parse(&text).unwrap().unset("fps", "x").unwrap();
        let sheet = parse(&text).unwrap();
        assert_eq!(
            sheet.style("fps"),
            Style {
                x: previous,
                y: 5.,
                color: [170, 187, 204, 255],
                ..Style::default()
            }
        );
        assert_eq!(sheet.style("keys").x, 3.);
        assert_eq!(sheet.style("FPS").x, 4.);
    }
    assert!(parse(&text).unwrap().unset("fps", "x").is_err());
}

#[test]
fn removing_an_explicit_default_inherits_instead_of_writing_another_default() {
    let mut layers = [
        "#keys{opacity:.125;}",
        "#keys{opacity:.25;}",
        "#keys{opacity:.5;}",
        "#keys{opacity:.75;}",
        "#keys{opacity:1;}",
    ]
    .map(str::to_owned);
    assert_eq!(
        resolve(layers.each_ref().map(String::as_str))
            .unwrap()
            .style("keys")
            .opacity,
        1.
    );
    for (index, expected) in [(4, 0.75), (3, 0.5), (2, 0.25), (1, 0.125), (0, 1.)] {
        layers[index] = parse(&layers[index])
            .unwrap()
            .unset("keys", "opacity")
            .unwrap();
        assert!(!has_declarations(&layers[index]).unwrap());
        let resolved = resolve(layers.each_ref().map(String::as_str)).unwrap();
        assert_eq!(resolved.style("keys").opacity, expected);
    }
}

#[test]
fn comments_inside_the_removed_declaration_survive_byte_for_byte_in_order() {
    let prefix = "/* 雲 */\r\n#fps {\r\n\tpadding: 4px;\r\n\t";
    let suffix = " /* 終 */\r\n\tbackground:#abc;\r\n}\r\n";
    let after_name = "/* 色: #abc; } *//**/";
    let before_value = "\r\n\t/* 🪶\r\n#fps { color:#999; } */";
    let after_value = "/* τέλος */";
    let text = format!("{prefix}color{after_name}:{before_value}#123456{after_value};{suffix}");
    let result = parse(&text).unwrap().unset("fps", "color").unwrap();
    assert_eq!(
        result,
        format!("{prefix}{after_name}{before_value}{after_value}{suffix}")
    );
    let sheet = parse(&result).unwrap();
    assert_eq!(sheet.style("fps").color, Style::default().color);
    assert_eq!(sheet.style("fps").padding, 4.);
    assert_eq!(sheet.style("fps").background, [170, 187, 204, 255]);
}

#[test]
fn absent_invalid_and_read_only_targets_fail_without_changing_the_sheet() {
    let text = "#fps{color:#123;} #keys{x:4px;} /* #fps{x:0;} */";
    let sheet = parse(text).unwrap();
    for (id, property) in [
        ("fps", "x"),
        ("missing", "color"),
        ("#fps", "color"),
        ("fps", "color;"),
        ("fps", ""),
    ] {
        assert!(sheet.unset(id, property).is_err());
    }
    let resolved = resolve(["", "", "", "", text]).unwrap();
    assert!(resolved.unset("fps", "color").is_err());
    assert_eq!(sheet.style("fps").color, [17, 34, 51, 255]);
    assert_eq!(resolved.style("fps"), sheet.style("fps"));
}
