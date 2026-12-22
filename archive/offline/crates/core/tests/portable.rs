// SPDX-License-Identifier: GPL-3.0-only
use kestrel_core::kss::{Sheet, parse};

fn round_trip(source: &str) -> Sheet {
    let sheet = parse(source).unwrap();
    let export = sheet.portable();
    let imported = parse(&export).unwrap();
    for id in ["fps", "keys"] {
        assert_eq!(imported.style(id), sheet.style(id), "{id}: {export}");
    }
    assert_eq!(imported.portable(), export);
    imported
}

#[test]
fn equivalent_styles_exclude_comments_unknown_ids_and_overridden_values() {
    let private = "/* local-only 🐦 \u{200b}\u{202e} #fps { color: #bad; } */\r\n\
        #keys { background: #fE10; opacity: .50; }\r\n\
        #fps-private { color: #badbad; } #Keys { x: 678px; }\r\n\
        #fps { x: 12345px; color: #badbad; }\r\n\
        #fps/**/ { color /* C:\\private\\profile */ : #AbC; x: +000.250px; }";
    let clean = "#fps { x: .25px; color: #aabbccff; }
                 #keys { opacity: 0.5; background: #ffee1100; }";
    let output = round_trip(private).portable();
    assert_eq!(output, round_trip(clean).portable());
    assert_eq!(output.lines().count(), 2);
    assert!(output.starts_with("#fps {"));
    assert!(output.contains("\n#keys {"));
    assert!(output.is_ascii());
    assert!(!output.contains("/*"));
}

#[test]
fn neighboring_float_values_survive_the_decimal_only_grammar() {
    let just_below = |n: f32| f64::from(f32::from_bits(n.to_bits() - 1));
    for tiny in [1, 2, 0x007f_ffff, 0x0080_0000, 0x0080_0001] {
        let small = f64::from(f32::from_bits(tiny));
        let source = format!(
            "#fps {{ x: -{small}px; y: {}px; font-size: {}px; opacity: {small}; }}
             #keys {{ x: -16384px; y: +16384px; font-size: {}px; opacity: {};
                      padding: {small}px; border-radius: 16383.999px; }}",
            just_below(16384.0),
            f64::from(f32::MIN_POSITIVE),
            just_below(256.0),
            just_below(1.0),
        );
        let restored = round_trip(&source);
        assert_eq!(restored.style("fps").opacity.to_bits(), tiny);
        assert_eq!(restored.style("keys").padding.to_bits(), tiny);
    }
}

#[test]
fn foreground_and_background_keep_straight_alpha_independent_of_opacity() {
    for alpha in 0..=u8::MAX {
        let inverse = u8::MAX - alpha;
        let source = format!(
            "#fps {{ color: #fE1103{alpha:02X}; background: #0001a0{inverse:02x}; opacity: 0; }}
             #keys {{ color: #0001a0{inverse:02x}; background: #fe1103{alpha:02x}; opacity: .375; }}"
        );
        let imported = round_trip(&source);
        let fps = imported.style("fps");
        let keys = imported.style("keys");
        assert_eq!(fps.color, [254, 17, 3, alpha]);
        assert_eq!(fps.background, [0, 1, 160, inverse]);
        assert_eq!(keys.color, fps.background);
        assert_eq!(keys.background, fps.color);
        assert_eq!(fps.opacity, 0.0);
        assert_eq!(keys.opacity, 0.375);
    }
}
