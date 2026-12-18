//! Synthetic scene readback. The three bands share one resident white mesh.
use kestrel_scene::{
    gpu::{Camera, Daylight},
    lighting::{Light, Section},
    readback::Target,
    session::{Budget, Error, Frame, Scene},
};
use kestrel_studio::capture::{FORMAT, Offscreen};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires wgpu"]
fn gpu_daylight_only_dims_sky_samples_without_remeshing() {
    let gpu = Offscreen::new().unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 1, [[255; 4]; 256]);
    let night = Daylight {
        strength: 0.,
        color: [0.; 3],
    };
    let stale = scene.epoch();
    scene.set_daylight(&stale, Some(night)).unwrap();
    let epoch = scene.reset();
    assert_eq!(
        scene.set_daylight(&stale, Some(night)),
        Err(Error::WrongSession)
    );

    // The camera sees the +Z face. Supply its outside samples in the halo.
    let light = Section::from_samples(|[x, _, z]| match (x, z) {
        (0..=4, 16) => Light { sky: 15, block: 0 },
        (5..=10, 16) => Light { sky: 0, block: 15 },
        _ => Light::default(),
    })
    .unwrap();
    scene
        .update_lit(
            &epoch,
            1,
            [0; 3],
            Some(Arc::new([1; 4096])),
            Some(Arc::new(light)),
        )
        .unwrap();
    let camera = Camera {
        eye: [8., 8., 28.],
        yaw: 0.,
        pitch: 0.,
        fov_y: std::f32::consts::FRAC_PI_2,
        near: 0.05,
        far: 128.,
    };
    let mut number = 0;
    let mut draw = |scene: &mut Scene, budget| {
        number += 1;
        let target = Target::new(gpu.device(), FORMAT, [96; 2]).unwrap();
        let mut encoder = gpu.device().create_command_encoder(&Default::default());
        let frame = Frame {
            epoch: &epoch,
            number,
            target: target.view(),
            camera,
            budget,
        };
        let stats = scene.render(gpu.queue(), &mut encoder, frame).unwrap();
        (target.read(gpu.queue(), encoder).unwrap(), stats)
    };
    let deadline = Instant::now() + Duration::from_secs(5);
    let day = loop {
        let (pixels, stats) = draw(&mut scene, Budget::default());
        if stats.pending == 0 {
            assert_eq!(stats.completed, 1);
            assert!(stats.uploaded > 0);
            break pixels;
        }
        assert!(Instant::now() < deadline, "mesh did not arrive");
    };
    let mut resident = |scene: &mut Scene, uniform_bytes| {
        let (pixels, stats) = draw(
            scene,
            Budget {
                regions: 0,
                bytes: 0,
            },
        );
        assert_eq!((stats.completed, stats.uploaded, stats.pending), (0, 0, 0));
        assert_eq!(stats.geometry.uniform_bytes, uniform_bytes);
        pixels
    };

    scene.set_daylight(&epoch, Some(night)).unwrap();
    let dim = resident(&mut scene, 48);
    // Four pixels per block at the front face. Stay well inside each band.
    let sample = |pixels: &[u8], x: usize| pixels.as_chunks::<4>().0[48 * 96 + x];
    let sky = sample(&day, 24);
    let block = sample(&day, 48);
    let dark = sample(&day, 72);
    assert!(sky[0] > 150 && sky[0] == sky[1] && sky[1] == sky[2]);
    assert!(block[0] > block[1] && block[1] > block[2]);
    assert!((1..80).contains(&dark[0]));
    assert_eq!(sample(&dim, 24), dark);
    assert_eq!(sample(&dim, 48), block);
    assert_eq!(sample(&dim, 72), dark);

    for invalid in [-0.01, 1.01, f32::NAN, f32::INFINITY] {
        for channel in 0..4 {
            let mut value = night;
            if channel == 3 {
                value.strength = invalid;
            } else {
                value.color[channel] = invalid;
            }
            assert_eq!(
                scene.set_daylight(&epoch, Some(value)),
                Err(Error::InvalidDaylight)
            );
        }
    }
    assert_eq!(resident(&mut scene, 0), dim);
    scene.set_daylight(&epoch, None).unwrap();
    assert_eq!(resident(&mut scene, 48), day);
}
