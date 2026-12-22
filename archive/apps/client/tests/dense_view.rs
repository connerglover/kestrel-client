//! Authored full-height columns. Only the scene epoch requires a GPU.
use kestrel_client::{Error, View};
use kestrel_protocol::column::decode;
use kestrel_scene::session::Scene;
use kestrel_studio::capture::{self, Offscreen};

fn pending(view: &mut View, scene: &mut Scene) -> usize {
    // Zero budget counts dirty regions without submitting any mesh work.
    view.publish(scene, 0, |_| unreachable!()).unwrap().pending
}

#[test]
#[ignore = "requires a wgpu adapter for the scene epoch"]
fn gpu_dense_view_accepts_six_chunks_and_a_border_then_reuses_capacity() {
    let gpu = Offscreen::new().unwrap();
    let mut scene = Scene::new(gpu.device(), capture::FORMAT, 4096, [[0; 4]; 256]);
    let mut view = View::new(scene.epoch());

    // Ground-up, mask 0xffff, VarInt length 16 * 12288 + 256. Reuse the
    // payload, changing only the coordinates before each borrowed decode.
    let mut packet = vec![0; 14 + 16 * 12288 + 256];
    packet[8..14].copy_from_slice(&[1, 0xff, 0xff, 0x80, 0x82, 0x0c]);
    packet[14..14 + 16 * 8192]
        .as_chunks_mut::<2>()
        .0
        .fill(16u16.to_le_bytes());
    let mut install = |view: &mut View, sequence, x: i32, z: i32| {
        packet[..4].copy_from_slice(&x.to_be_bytes());
        packet[4..8].copy_from_slice(&z.to_be_bytes());
        view.apply(sequence, &decode(&packet, true).unwrap())
    };

    let mut sequence = 0;
    for radius in 0..=7i32 {
        for x in -radius..=radius {
            for z in -radius..=radius {
                if x.abs().max(z.abs()) == radius {
                    sequence += 1;
                    install(&mut view, sequence, x, z).unwrap();
                }
            }
        }
        if radius == 6 {
            assert_eq!(pending(&mut view, &mut scene), 13 * 13 * 16);
        }
    }
    assert_eq!(pending(&mut view, &mut scene), 15 * 15 * 16);

    // Two more edges complete a 16 by 16 square of full-height columns.
    for (x, z) in (-7..=8).map(|x| (x, 8)).chain((-7..=7).map(|z| (8, z))) {
        sequence += 1;
        install(&mut view, sequence, x, z).unwrap();
    }
    assert_eq!(pending(&mut view, &mut scene), 4096);

    // Even one more section must fail without installing a biome, evicting
    // existing sections, touching the dirty queue or consuming the sequence.
    let mut extra = vec![0; 13 + 12288 + 256];
    extra[..4].copy_from_slice(&9i32.to_be_bytes());
    extra[8..13].copy_from_slice(&[1, 0, 1, 0x80, 98]);
    sequence += 1;
    assert_eq!(
        view.apply(sequence, &decode(&extra, true).unwrap()),
        Err(Error::Capacity)
    );
    assert_eq!(view.biome(144, 0), None);
    assert_eq!(view.state([144, 0, 0]), None);
    assert_eq!(view.state([0, 255, 0]), Some(16));
    assert_eq!(pending(&mut view, &mut scene), 4096);

    let mut unload = [0; 12];
    unload[8] = 1;
    view.apply(sequence, &decode(&unload, true).unwrap())
        .unwrap();
    assert_eq!(view.biome(0, 0), None);
    assert_eq!(view.state([0, 255, 0]), None);
    assert_eq!(pending(&mut view, &mut scene), 4096 - 16);
    install(&mut view, sequence + 1, 9, 0).unwrap();
    assert_eq!(view.biome(144, 0), Some(0));
    assert_eq!(view.state([144, 255, 0]), Some(16));
    assert_eq!(pending(&mut view, &mut scene), 4096);
}
