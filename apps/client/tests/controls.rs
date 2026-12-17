use kestrel_client::controls::{Controls, Key};

#[test]
fn focus_loss_discards_held_keys_and_pending_look() {
    let mut controls = Controls::default();
    controls.key(Key::Backward, true);
    controls.look(15.0, 2.0);
    assert!(controls.sample().is_none());

    controls.focus(true);
    let sample = controls.sample().unwrap();
    assert_eq!((sample.forward, sample.yaw, sample.pitch), (0.0, 0.0, 0.0));

    controls.key(Key::Forward, true);
    controls.look(10.0, 5.0);
    controls.focus(false);
    controls.key(Key::Right, true);
    controls.look(2.0, 3.0);
    assert!(controls.sample().is_none());

    controls.focus(true);
    let sample = controls.sample().unwrap();
    assert_eq!((sample.forward, sample.right), (0.0, 0.0));
    assert_eq!((sample.yaw, sample.pitch), (0.0, 0.0));
}

#[test]
fn diagonal_is_unit_length_and_opposite_keys_cancel() {
    let mut controls = Controls::default();
    controls.focus(true);
    controls.key(Key::Forward, true);
    controls.key(Key::Right, true);
    let sample = controls.sample().unwrap();
    assert!(sample.forward > 0.0 && sample.right > 0.0);
    assert!((sample.forward.hypot(sample.right) - 1.0).abs() <= f64::EPSILON);

    controls.key(Key::Backward, true);
    controls.key(Key::Right, false);
    controls.key(Key::Left, true);
    let sample = controls.sample().unwrap();
    assert_eq!((sample.forward, sample.right), (0.0, -1.0));

    controls.key(Key::Forward, false);
    controls.key(Key::Left, false);
    let sample = controls.sample().unwrap();
    assert_eq!((sample.forward, sample.right), (-1.0, 0.0));
}

#[test]
fn look_accumulates_once_without_draining_held_keys() {
    let mut controls = Controls::default();
    controls.focus(true);
    controls.key(Key::Forward, true);
    controls.look(12.0, 6.0);
    controls.focus(true);
    controls.look(3.0, -7.0);
    controls.look(f32::NAN, 5.0);
    controls.look(2.0, f32::INFINITY);
    let sample = controls.sample().unwrap();
    assert_eq!(
        (sample.forward, sample.yaw, sample.pitch),
        (1.0, 15.0, -1.0)
    );
    let sample = controls.sample().unwrap();
    assert_eq!((sample.forward, sample.yaw, sample.pitch), (1.0, 0.0, 0.0));
}

#[test]
fn extreme_finite_deltas_saturate_and_can_be_reversed() {
    let mut controls = Controls::default();
    controls.focus(true);
    for _ in 0..2 {
        controls.look(f32::MAX, -f32::MAX);
    }
    controls.look(-1.0, 1.0);
    let sample = controls.sample().unwrap();
    assert_eq!((sample.yaw, sample.pitch), (359.0, -179.0));

    controls.look(-f32::MAX, f32::MAX);
    let sample = controls.sample().unwrap();
    assert_eq!((sample.yaw, sample.pitch), (-360.0, 180.0));
}
