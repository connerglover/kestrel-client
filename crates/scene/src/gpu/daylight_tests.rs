use super::{Daylight, Lighting, World};
use crate::shader::Fog;

fn assert_clear(light: Lighting, linear: bool, expected: [f32; 3]) {
    let clear = light.clear;
    assert_eq!(clear.a, 1.);
    for (channel, target) in [clear.r, clear.g, clear.b].into_iter().zip(expected) {
        // Decode the display value independently of the renderer's encoder.
        let radiance = if linear {
            channel
        } else if channel <= 0.04045 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        };
        assert!((radiance - f64::from(target)).abs() < 1e-7);
    }
}

#[test]
fn daylight_preserves_fog_range_and_matches_the_distant_clear() {
    let fog = Fog {
        start: 24.,
        span: 64.,
        color: [0.004, 0.5, 1.],
    };
    let world = World {
        fog: Some(fog),
        ..World::default()
    };
    for linear in [true, false] {
        let base = Lighting::new(world, linear);
        for strength in [0.5, 0., 1.] {
            let sky = Daylight {
                strength,
                color: [1., 0., 0.],
            };
            let light = base.with_daylight(sky, linear);
            let [r, g, b] = fog.color.map(|v| v * strength);
            let env = light.environment;
            assert_eq!(env.sun, base.environment.sun);
            assert_eq!(env.params, [world.strength, 24., strength, 0.]);
            assert_eq!(env.fog, [r, g, b, 1. / 64.]);
            assert_clear(light, linear, [r, g, b]);
        }
    }
}

#[test]
fn clear_sky_uses_supplied_radiance_without_dimming_it_twice() {
    let sky = Daylight {
        strength: 0.25,
        color: [0.002, 0.25, 0.8],
    };
    for linear in [true, false] {
        let base = Lighting::new(World::default(), linear);
        let light = base.with_daylight(sky, linear);
        let mut expected = base.environment;
        expected.params[2] = sky.strength;
        assert_eq!(light.environment, expected);
        assert_clear(light, linear, sky.color);
        assert_clear(base, linear, [0.018, 0.032, 0.057]);
    }
}
