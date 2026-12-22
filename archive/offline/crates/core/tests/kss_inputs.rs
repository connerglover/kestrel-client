#![forbid(unsafe_code)]

use kestrel_core::kss::parse;

#[test]
fn unicode_insertions_only_survive_inside_comments() {
    // Every scalar boundary, including both edges of a comment and end of input.
    let source = "#fps{\r\n/*🪶 e\u{301}*/color:#abc;\nopacity:.5;}";
    let comment = source.find("/*").unwrap() + 2..=source.find("*/").unwrap();
    let expected = parse(source).unwrap().style("fps");
    for at in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
        for token in ["\0", "\u{202e}", "\u{200b}", "；", "🦅", "é"] {
            let mut candidate = source.to_owned();
            candidate.insert_str(at, token);
            if comment.contains(&at) {
                assert_eq!(parse(&candidate).unwrap().style("fps"), expected);
            } else {
                let error = parse(&candidate).expect_err("unexpected non-grammar character");
                assert!(candidate.get(error.span.clone()).is_some());
                let prefix = &candidate[..error.span.start];
                let mut line = 1;
                let mut column = 1;
                for c in prefix.chars() {
                    if c == '\n' {
                        line += 1;
                        column = 1;
                    } else {
                        column += 1;
                    }
                }
                assert_eq!((error.line, error.column), (line, column), "{candidate:?}");
            }
        }
    }
}

#[test]
fn extreme_decimals_cannot_become_zero_or_infinity() {
    let sheet = parse("#fps{x:7px;}").unwrap();
    for digits in [64, 512, 4096] {
        for value in [
            format!("{}px", "9".repeat(digits)),
            format!(".{}1px", "0".repeat(digits)),
            format!("-.{}1", "0".repeat(digits)),
        ] {
            assert!(parse(&format!("#fps{{x:{value};}}")).is_err());
            assert!(sheet.edit("fps", "x", &value).is_err());
        }
    }
    // A long decimal with an exact value still works.
    let zero = format!("-0.{}", "0".repeat(4096));
    let edited = sheet.edit("fps", "x", &zero).unwrap();
    assert_eq!(parse(&edited).unwrap().style("fps").x, 0.0);
}

#[test]
fn reversing_edits_after_reparse_restores_exact_source_and_styles() {
    let source = concat!(
        "/* 🪶 #fps { x:0; } */\r\n",
        "#fps{x:0;color:#abc;}\r\n",
        "#FPS { x:0; color:#abc; }\r\n",
        "#fps { x:/* 位置 */0; color:#abc; }\r\n",
        "#fps { opacity:.5; /* end */ }",
    );
    let initial = parse(source).unwrap();
    let edits = [
        ("x", "0", "-16384px"),
        ("opacity", ".5", "1"),
        ("color", "#abc", "#12345678"),
        ("x", "-16384px", "+.25px"),
    ];
    let mut text = source.to_owned();
    for (property, _, value) in edits {
        let sheet = parse(&text).unwrap();
        assert!(sheet.edit("fps", property, &format!("{value}\0")).is_err());
        text = sheet.edit("fps", property, value).unwrap();
        let reopened = parse(&text).unwrap();
        assert_eq!(reopened.style("FPS"), initial.style("FPS"));
        assert_eq!(reopened.edit("fps", property, value).unwrap(), text);
    }
    let result = parse(&text).unwrap().style("fps");
    assert_eq!(result.x, 0.25);
    assert_eq!(result.color, [0x12, 0x34, 0x56, 0x78]);
    assert_eq!(result.opacity, 1.0);
    for (property, old, _) in edits.into_iter().rev() {
        text = parse(&text).unwrap().edit("fps", property, old).unwrap();
    }
    assert_eq!(text, source);
    assert_eq!(parse(&text).unwrap().style("fps"), initial.style("fps"));
}
