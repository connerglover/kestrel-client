// SPDX-License-Identifier: GPL-3.0-only
#![forbid(unsafe_code)]

use kestrel_core::kss::{Style, cascade, parse, resolve};

#[test]
fn one_resolved_sheet_matches_individual_queries_and_expected_styles() {
    // Exercise all 4^5 combinations. cascade delegates to resolve, so compute
    // the intended winners independently instead of relying on agreement.
    for case in 0..1024 {
        let mut fps = Style::default();
        let mut keys = Style::default();
        let mut other = Style::default();
        let layers = std::array::from_fn(|i| match (case >> (2 * i)) & 3 {
            0 => "/* #missing { x: 7px; } #keys { opacity: 0; } */",
            1 => {
                fps.x = 5.0;
                keys.opacity = 0.5;
                "#fps { x: 1px; x: 5px; } #keys { opacity: .5; }"
            }
            2 => {
                fps.x = 0.0;
                keys.color = [17, 34, 51, 68];
                "#keys { color: #1234; } #fps { x: 0; }"
            }
            _ => {
                other.x = 71.0;
                keys.opacity = 1.0;
                fps.color = [170, 187, 204, 255];
                "#FPS { x: 71px; } #keys { opacity: 1; } #fps { color: #abc; }"
            }
        });
        let sheet = resolve(layers).unwrap();
        for (id, expected) in [
            ("fps", fps),
            ("keys", keys),
            ("FPS", other),
            ("missing", Style::default()),
        ] {
            let actual = sheet.style(id);
            assert_eq!(actual, expected, "case {case}, id {id}");
            assert_eq!(cascade(layers, id).unwrap(), actual, "case {case}, id {id}");
        }
    }
}

#[test]
fn invalid_unrelated_selectors_and_values_fail_both_resolvers_at_the_first_bad_layer() {
    for source in [
        ".ignored { x: 0; }",
        "#unused:hover { color: #abc; }",
        "/* ☀ */\r\n#unused { opacity: 2; }",
        "#unused { y: 7px; } /*",
    ] {
        let standalone = parse(source).unwrap_err();
        for index in 0..5 {
            let mut layers = ["#fps { x: 1px; } #keys { opacity: .5; }"; 5];
            layers[index] = source;
            layers[index + 1..].fill("#fps {");
            let mut expected = standalone.clone();
            expected.layer = Some(index);
            assert_eq!(resolve(layers).unwrap_err(), expected);
            for id in ["fps", "keys", "missing"] {
                assert_eq!(cascade(layers, id).unwrap_err(), expected);
            }
        }
    }
}

#[test]
fn removing_overrides_reveals_each_layer_in_order() {
    // Framework, global theme, plugin, element and explicit user settings.
    let mut layers = [
        "#fps { x: 1px; y: -10px; }",
        "#fps { x: 2px; padding: 2.5px; }",
        "#fps { x: 3px; border-radius: 7px; }",
        "#fps { x: 4px; font-size: 22px; }",
        "#fps { x: 5px; opacity: .75; }",
    ];
    assert_eq!(
        cascade(layers, "fps").unwrap(),
        Style {
            x: 5.0,
            y: -10.0,
            padding: 2.5,
            border_radius: 7.0,
            font_size: 22.0,
            opacity: 0.75,
            ..Style::default()
        }
    );
    for index in (0..layers.len()).rev() {
        layers[index] = "#fps {}";
        assert_eq!(cascade(layers, "fps").unwrap().x, index as f32);
    }
    assert_eq!(cascade(layers, "fps").unwrap(), Style::default());
}

#[test]
fn explicit_defaults_reset_only_the_declared_properties() {
    let base = "#keys { x: 7px; y: -2px; padding: 3px; border-radius: 4px;
                       font-size: 24px; opacity: .25; color: #123; background: #abc8; }";
    let first = "#keys { x: 0; padding: 0px; opacity: 1; color: #fff; }";
    let second = "#keys { y: 0; border-radius: 0; font-size: 16px; background: #0000; }";
    assert_eq!(
        cascade([base, "", first, "", ""], "keys").unwrap(),
        Style {
            y: -2.0,
            border_radius: 4.0,
            font_size: 24.0,
            background: [170, 187, 204, 136],
            ..Style::default()
        }
    );
    assert_eq!(
        cascade([base, "", first, "", second], "keys").unwrap(),
        Style::default()
    );
}

#[test]
fn source_order_breaks_ties_per_property_and_exact_id() {
    let layers = [
        "#fps { color: #111; } #fps { color: #222; }",
        "#keys { x: 4px; }",
        "#fps { color: #333; x: 1px; x: 2px; } #keys { x: 9px; }
         #fps { color: #4567; } #FPS { color: #fff; x: 12px; }",
        "/* #fps { x: 99px; } */",
        "#keys { color: #abc; }",
    ];
    let fps = cascade(layers, "fps").unwrap();
    assert_eq!(fps.color, [68, 85, 102, 119]);
    assert_eq!(fps.x, 2.0);
    assert_eq!(cascade(layers, "keys").unwrap().x, 9.0);
    assert_eq!(cascade(layers, "FPS").unwrap().x, 12.0);
    assert_eq!(cascade(layers, "absent").unwrap(), Style::default());
}

#[test]
fn invalid_overridden_values_report_their_own_layer_and_utf8_range() {
    let bad = "/* 🪶 */\r\n#fps { color: 雲; color: #fff; }";
    let start = bad.find('雲').unwrap();
    for index in 0..5 {
        let mut layers = ["#fps { color: #000; }\n"; 5];
        layers[index] = bad;
        let error = cascade(layers, "fps").unwrap_err();
        assert_eq!(error.layer, Some(index));
        assert_eq!(error.span, start..start + '雲'.len_utf8());
        assert_eq!((error.line, error.column), (2, 15));
    }
}

#[test]
fn nonmatching_rules_must_still_close_in_their_own_layer() {
    let bad = "#keys {\n  x: 1px;\n";
    let error = cascade(["", bad, "}", "", "#fps { x: 2px; }"], "fps").unwrap_err();
    assert_eq!(error.layer, Some(1));
    assert_eq!(error.span, bad.len()..bad.len());
    assert_eq!((error.line, error.column), (3, 1));
}

#[test]
fn trailing_comment_cannot_consume_the_next_layer() {
    let valid = "#fps { x: 2px; }\n";
    let dangling = format!("{valid}/*");
    let error = cascade(["", "", &dangling, "#fps { x: 3px; } */", ""], "fps").unwrap_err();
    assert_eq!(error.layer, Some(2));
    assert_eq!(error.span.start, valid.len());
    assert_eq!((error.line, error.column), (2, 1));
}

#[test]
fn invalid_target_diagnostics_point_to_the_argument_outside_any_sheet() {
    let layers = ["#_hud-2 { x: 5px; }", "", "", "", ""];
    assert_eq!(cascade(layers, "_hud-2").unwrap().x, 5.0);
    for id in ["", "#_hud-2", "1fps", "fps ", "fps/**/", "fps:hover", "雲"] {
        let error = cascade(layers, id).unwrap_err();
        assert_eq!(error.layer, None);
        assert_eq!(error.span, 0..id.len());
    }
}
