//! Authored Change Game State packets applied to a headless play session.
use super::*;
use kestrel_client::sky::Weather;

fn change(reason: u8, value: f32) -> Vec<u8> {
    let mut body = vec![0x2b, reason];
    body.extend(value.to_be_bytes());
    body
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_weather_updates_in_wire_order_independently_of_game_mode() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    assert_eq!(
        play.weather(),
        Weather {
            raining: false,
            rain: 0.0,
            thunder: 0.0
        }
    );
    assert_eq!(one(&mut play, &mut h, &change(3, 2.0)), Event::GameMode);

    // Strengths can arrive before rain starts and outlast its end.
    let updates = [
        (7, 0.625, false, 0.625, 0.0),
        (8, 0.25, false, 0.625, 0.25),
        (1, 0.0, true, 0.625, 0.25),
        (7, 1.0, true, 1.0, 0.25),
        (2, 0.0, false, 1.0, 0.25),
        (8, 0.0, false, 1.0, 0.0),
    ];
    let bytes = updates
        .map(|(reason, value, ..)| zipped(&change(reason, value)))
        .concat();
    let mut input = bytes.as_slice();
    for (reason, _, raining, rain, thunder) in updates {
        assert_eq!(play.receive(&mut h.scene, &mut input), Ok(Event::Weather));
        assert_eq!(
            play.weather(),
            Weather {
                raining,
                rain,
                thunder
            },
            "reason {reason}"
        );
        assert_eq!(play.game_mode(), Some(2));
    }
    assert!(input.is_empty());
    let weather = play.weather();
    assert_eq!(one(&mut play, &mut h, &change(3, 0.0)), Event::GameMode);
    assert_eq!(play.game_mode(), Some(0));
    assert_eq!(play.weather(), weather);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_weather_resets_on_same_and_changed_dimension_respawn() {
    let mut h = Harness::new(true);
    let mut play = Session::new(&mut h.scene, Framing::negotiated(&[0]).unwrap());
    assert!(matches!(one(&mut play, &mut h, JOIN), Event::Join(_)));
    for dimension in [0i32, -1] {
        for (reason, value) in [(1, 0.0), (7, 0.75), (8, 0.5)] {
            assert_eq!(
                one(&mut play, &mut h, &change(reason, value)),
                Event::Weather
            );
        }
        assert_eq!(
            play.weather(),
            Weather {
                raining: true,
                rain: 0.75,
                thunder: 0.5
            }
        );
        let mut respawn = vec![7];
        respawn.extend(dimension.to_be_bytes());
        respawn.extend(b"\x01\0\x04flat");
        assert_eq!(one(&mut play, &mut h, &respawn), Event::Respawn);
        assert_eq!(play.weather(), Weather::default());
    }
}
