use super::*;

const START: &[u8] = &[4, 0x0b, 66, 0, 0];
const STOP: &[u8] = &[4, 0x0b, 66, 1, 0];

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_blur_stops_after_the_first_ack_even_with_more_corrections_buffered() {
    static CORRECTIONS: [[u8; 35]; 2] = [CORRECTION; 2];
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, START);
    pump.input(&scene, Input::Focus(false)).unwrap();
    stream
        .0
        .borrow_mut()
        .reads
        .push_back(Ok(CORRECTIONS.as_flattened()));

    // Each correction resets the movement budget. A required release must
    // still get a turn after the first acknowledgement, without an idle read.
    let mut ack = CORRECTION;
    ack[1] = 6;
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::Correction))
    );
    expect_flush(&mut pump, &mut scene, &stream, now, &ack);
    assert_eq!(pump.sneaking(&scene), Ok(true));
    expect_flush(&mut pump, &mut scene, &stream, now, STOP);
    assert_eq!(pump.sneaking(&scene), Ok(false));
    assert_eq!(
        pump.poll(&mut scene, now),
        Ok(Step::Event(Event::Correction))
    );
    expect_flush(&mut pump, &mut scene, &stream, now, &ack);
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_start_precedes_a_due_step_across_the_event_budget() {
    static TIMES: [[u8; 18]; 17] = {
        let mut time = [0; 18];
        time[0] = 17;
        time[1] = 3;
        [time; 17]
    };
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::Sneak(true)).unwrap();
    stream
        .0
        .borrow_mut()
        .reads
        .push_back(Ok(TIMES.as_flattened()));

    // At event 16 movement is due, but the final buffered packet still
    // has priority over START. A full-speed step must not slip in here.
    let due = now + Duration::from_millis(50);
    for _ in 0..17 {
        assert_eq!(pump.poll(&mut scene, due), Ok(Step::Event(Event::Time)));
    }
    assert_eq!(pump.sneaking(&scene), Ok(false));
    expect_flush(&mut pump, &mut scene, &stream, due, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));
    expect_idle(&mut pump, &mut scene, &stream, due, Step::Progress);
    let feet = [0.5_f64, 1., 0.53];
    let mut packet = vec![26, 4];
    packet.extend(feet.into_iter().flat_map(f64::to_be_bytes));
    packet.push(1);
    expect_flush(&mut pump, &mut scene, &stream, due, &packet);
    assert_eq!(pump.session(&scene).unwrap().pose().unwrap().feet, feet);
    expect_idle(&mut pump, &mut scene, &stream, due, Step::Pending);
}

const TIME_FRAMES: &[u8] = &{
    let mut frames = [0; 32 * 18];
    let mut i = 0;
    while i < frames.len() {
        frames[i] = 17;
        frames[i + 1] = 3; // Time Update with two zero-valued i64 fields.
        i += 18;
    }
    frames
};

#[test]
#[ignore = "requires wgpu"]
fn gpu_sneak_focus_loss_stops_before_buffered_time_updates_drain() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Sneak(true)).unwrap();
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Progress);
    expect_flush(&mut pump, &mut scene, &stream, now, START);
    assert_eq!(pump.sneaking(&scene), Ok(true));

    pump.input(&scene, Input::Focus(false)).unwrap();
    // One read holds two event budgets. No idle read can trigger the stop.
    stream.0.borrow_mut().reads.push_back(Ok(TIME_FRAMES));
    for _ in 0..16 {
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(Event::Time)));
    }
    assert!(stream.0.borrow().reads.is_empty());
    assert_eq!(pump.sneaking(&scene), Ok(true));
    expect_flush(&mut pump, &mut scene, &stream, now, STOP);
    assert_eq!(pump.sneaking(&scene), Ok(false));

    // Resume the unread half without dropping events or repeating STOP.
    for _ in 0..16 {
        assert_eq!(pump.poll(&mut scene, now), Ok(Step::Event(Event::Time)));
    }
    expect_idle(&mut pump, &mut scene, &stream, now, Step::Pending);
    assert!(stream.0.borrow().sent.is_empty());
}

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_held_forward_cannot_starve_slot_on_misaligned_read_batches() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    let now = Instant::now();
    let (mut pump, stream) = on_floor(&mut scene, now);
    pump.input(&scene, Input::Focus(true)).unwrap();
    pump.input(&scene, Input::Key(Key::Forward, true)).unwrap();
    pump.input(&scene, Input::SelectSlot(4)).unwrap();

    // Every sixteenth event leaves one frame buffered. Keep another full
    // read ready beyond the two batches allowed to service both controls.
    for count in [17, 16, 16] {
        stream
            .0
            .borrow_mut()
            .reads
            .push_back(Ok(&TIME_FRAMES[..count * 18]));
    }
    let first = now + Duration::from_millis(50);
    for _ in 0..16 {
        assert_eq!(pump.poll(&mut scene, first), Ok(Step::Event(Event::Time)));
    }
    let mut step = vec![26, 4];
    step.extend([0.5_f64, 1., 0.6].into_iter().flat_map(f64::to_be_bytes));
    step.push(1);
    expect_flush(&mut pump, &mut scene, &stream, first, &step);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);

    // W is due again, but the waiting selection must get a turn once the
    // buffered frames have had a chance to supersede it.
    let second = first + Duration::from_millis(50);
    stream.0.borrow_mut().writes.push_back(Ok(4));
    stream.0.borrow_mut().flushes.push_back(Ok(()));
    for _ in 0..17 + 2 {
        match pump.poll(&mut scene, second).unwrap() {
            Step::Event(Event::Time) | Step::Progress => {}
            other => panic!("unexpected pump turn: {other:?}"),
        }
        if stream.0.borrow().flushed != 0 {
            break;
        }
    }
    assert!(!stream.0.borrow().reads.is_empty());
    check_flushed(&stream, &[3, 9, 0, 4]);
    assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(4));
}

const BATCH: usize = 16 * 18;
const REMOVE: usize = 130;
const BURST: &[u8] = &{
    // Two batches of Time Updates around a 128-byte Destroy Entities
    // payload. The 63 unrelated IDs (128..=190) each need two bytes.
    let mut wire = [0; BATCH + REMOVE + BATCH];
    let mut offset = 0;
    while offset < BATCH {
        wire[offset] = 17;
        wire[offset + 1] = 3;
        wire[BATCH + REMOVE + offset] = 17;
        wire[BATCH + REMOVE + offset + 1] = 3;
        offset += 18;
    }
    wire[BATCH] = 0x80;
    wire[BATCH + 1] = 1;
    wire[BATCH + 2] = 0x13;
    wire[BATCH + 3] = 63;
    let mut id = 0;
    while id < 63 {
        wire[BATCH + 4 + 2 * id] = 0x80 + id as u8;
        wire[BATCH + 5 + 2 * id] = 1;
        id += 1;
    }
    wire
};

#[test]
#[ignore = "requires wgpu"]
fn gpu_pump_slot_gets_a_turn_after_a_split_length_or_payload_under_load() {
    let gpu = Offscreen::rgba8(true).unwrap();
    let mut scene = Scene::new(gpu.device(), FORMAT, 32, [[0; 4]; 256]);
    for split in [1, 65, REMOVE - 1] {
        let now = Instant::now();
        let (mut pump, stream) = on_floor(&mut scene, now);
        pump.input(&scene, Input::Focus(true)).unwrap();
        pump.input(&scene, Input::SelectSlot(4)).unwrap();
        let (first, rest) = BURST.split_at(BATCH + split);
        stream.0.borrow_mut().reads.extend([Ok(first), Ok(rest)]);

        // A due movement uses the first event budget. A partial server
        // packet still precedes our selection and has to finish first.
        let tick = now + Duration::from_millis(50);
        for _ in 0..16 {
            assert_eq!(pump.poll(&mut scene, tick), Ok(Step::Event(Event::Time)));
        }
        expect_flush(&mut pump, &mut scene, &stream, tick, &[2, 3, 1]);
        let tick = tick + Duration::from_millis(50);
        assert_eq!(next(&mut pump, &mut scene, tick), Event::Object);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), None);

        // More events are immediately readable and movement is due again.
        // The waiting slot must flush before the next batch is consumed.
        expect_flush(&mut pump, &mut scene, &stream, tick, &[3, 9, 0, 4]);
        assert_eq!(pump.session(&scene).unwrap().selected_slot(), Some(4));
        for _ in 0..16 {
            assert_eq!(pump.poll(&mut scene, tick), Ok(Step::Event(Event::Time)));
        }
        expect_flush(&mut pump, &mut scene, &stream, tick, &[2, 3, 1]);
        assert!(stream.0.borrow().reads.is_empty());
        pump.close(&mut scene).unwrap();
    }
}
