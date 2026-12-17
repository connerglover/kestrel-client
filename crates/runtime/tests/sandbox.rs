use kestrel_runtime::{
    Action,
    Capability::{self, Fps, Keys},
    Display, Element, Error, Frame, MAX_MODULE_BYTES, Plugin, Worker,
};
use std::{
    thread,
    time::{Duration, Instant},
};

const FPS: &str = r#"(func (export "kestrel_fps_v1") (param i32) (result i32) local.get 0)"#;
const KEYS: &str = r#"(func (export "kestrel_keys_v1") (param i32) (result i32) local.get 0)"#;

fn load(wat: &str, capability: Capability) -> Result<Plugin, Error> {
    let bytes = wat::parse_str(format!("(module {wat})")).expect("fixture assembles");
    Plugin::load(&bytes, capability)
}

fn frame() -> Frame {
    Frame {
        fps: 144,
        actions: 0b1111_0001,
        focused: true,
    }
}

#[test]
fn only_the_granted_scalar_crosses_the_boundary() {
    let mut fps = load(FPS, Fps).unwrap();
    let mut keys = load(KEYS, Keys).unwrap();
    assert_eq!(fps.update(frame()), Ok(Display::Fps(144)));
    let reply = keys.update(frame()).unwrap();
    assert_eq!(reply, Display::Keys(17));
    assert_eq!(reply.elements().count(), 5);
    let active: Vec<_> = reply
        .elements()
        .filter_map(|e| match e {
            Element::Key {
                style_id: "keystrokes",
                action,
                pressed: true,
            } => Some(action),
            _ => None,
        })
        .collect();
    assert_eq!(active, [Action::Forward, Action::Jump]);
    assert_eq!(
        keys.update(Frame {
            focused: false,
            ..frame()
        }),
        Ok(Display::Keys(0))
    );
    assert_eq!(
        fps.update(Frame { fps: 0, ..frame() })
            .unwrap()
            .elements()
            .collect::<Vec<_>>(),
        [Element::Text {
            style_id: "fps",
            value: 0
        }]
    );
}

#[test]
fn allow_rust_linker_metadata_and_bounded_nonexported_resources() {
    let metadata = r#"(memory (export "memory") 17 128)
         (table 1 1 funcref)
         (global (export "__data_end") i32 (i32.const 1048576))
         (global (export "__heap_base") i32 (i32.const 1048576))"#;
    let mut plugin = load(&format!("{metadata} {FPS}"), Fps).unwrap();
    assert_eq!(plugin.update(frame()), Ok(Display::Fps(144)));
}

#[test]
fn reject_text_oversize_truncation_and_malformed_code() {
    assert_eq!(
        Plugin::load(b"(module)", Fps).err(),
        Some(Error::InvalidModule)
    );
    assert_eq!(
        Plugin::load(&vec![0; MAX_MODULE_BYTES + 1], Fps).err(),
        Some(Error::Limit)
    );
    let bytes = wat::parse_str(format!("(module {FPS})")).unwrap();
    for prefix in 0..bytes.len() {
        assert!(Plugin::load(&bytes[..prefix], Fps).is_err());
    }
    assert_eq!(
        load("(func (result i32))", Fps).err(),
        Some(Error::InvalidModule)
    );
}

#[test]
fn refuse_ambient_authority_start_and_mismatched_exports() {
    for declaration in [
        r#"(import "wasi_snapshot_preview1" "fd_read" (func))"#,
        r#"(import "host" "send" (func))"#,
        r#"(import "env" "memory" (memory 1 1))"#,
        "(func $boot unreachable) (start $boot)",
    ] {
        assert_eq!(
            load(&format!("{declaration} {FPS}"), Fps).err(),
            Some(Error::Forbidden)
        );
    }
    for declaration in [
        KEYS,
        &format!("{FPS} {KEYS}"),
        &format!(r#"{FPS} (global (export "__heap_base") (mut i32) (i32.const 0))"#),
        &format!(r#"{FPS} (memory (export "hidden") 1 1)"#),
        r#"(func (export "kestrel_fps_v1") (param i32))"#,
        r#"(func (export "kestrel_fps_v2") (param i32) (result i32) local.get 0)"#,
    ] {
        assert_eq!(load(declaration, Fps).err(), Some(Error::Abi));
    }
    assert_eq!(load(FPS, Keys).err(), Some(Error::Abi));
}

#[test]
fn refuse_unbounded_or_oversized_resources() {
    for declaration in [
        "(memory 0)",
        "(memory 0 129)",
        "(memory 0 128 shared)",
        "(memory i64 1 2)",
        "(memory 0 1) (memory 0 1)",
        "(table 0 funcref)",
        "(table 1 1025 funcref)",
        "(table 1 1 funcref) (table 1 1 funcref)",
    ] {
        assert_eq!(
            load(&format!("{declaration} {FPS}"), Fps).err(),
            Some(Error::Limit)
        );
    }
}

#[test]
fn guest_failures_suspend_only_the_offender() {
    let mut healthy = load(KEYS, Keys).unwrap();
    for (body, expected) in [
        ("(loop br 0) unreachable", Error::Fuel),
        ("unreachable", Error::Trap),
        ("local.get 0 call 0", Error::Trap),
        ("i32.const -1", Error::InvalidOutput),
        ("i32.const 65536", Error::InvalidOutput),
        ("i32.const 1 memory.grow", Error::Trap),
    ] {
        let source = format!(
            r#"(memory 1 1) (func (export "kestrel_fps_v1") (param i32) (result i32) {body})"#
        );
        let mut plugin = load(&source, Fps).unwrap();
        assert_eq!(plugin.update(frame()), Err(expected), "{body}");
        assert_eq!(plugin.update(frame()), Err(Error::Suspended));
        assert_eq!(healthy.update(frame()), Ok(Display::Keys(17)));
    }
}

#[test]
fn output_cannot_add_pressed_actions_or_smuggle_extra_bits() {
    let mut plugin = load(&KEYS.replace("local.get 0", "i32.const 31"), Keys).unwrap();
    assert_eq!(plugin.update(frame()), Ok(Display::Keys(17)));
    assert_eq!(plugin.update(Frame::default()), Ok(Display::Keys(0)));
    let mut bad = load(&KEYS.replace("local.get 0", "i32.const 32"), Keys).unwrap();
    assert_eq!(bad.update(frame()), Err(Error::InvalidOutput));
}

fn next(worker: &mut Worker) -> Result<Display, Error> {
    let timeout = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(reply) = worker.poll()? {
            return Ok(reply);
        }
        assert!(Instant::now() < timeout, "worker did not respond");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn workers_coalesce_pending_inputs_and_report_traps() {
    let mut healthy = Worker::spawn(load(FPS, Fps).unwrap()).unwrap();
    let mut faulty =
        Worker::spawn(load(&KEYS.replace("local.get 0", "unreachable"), Keys).unwrap()).unwrap();
    faulty.submit(frame()).unwrap();
    healthy.submit(frame()).unwrap();
    assert_eq!(next(&mut faulty), Err(Error::Trap));
    assert_eq!(faulty.submit(frame()), Err(Error::Trap));
    assert_eq!(next(&mut healthy), Ok(Display::Fps(144)));
    for fps in 0..=1000 {
        healthy.submit(Frame { fps, ..frame() }).unwrap();
    }
    assert_eq!(next(&mut healthy), Ok(Display::Fps(1000)));
}

#[test]
fn blur_clears_even_with_guest_work_pending() {
    let mut worker = Worker::spawn(load(KEYS, Keys).unwrap()).unwrap();
    worker.submit(frame()).unwrap();
    worker
        .submit(Frame {
            focused: false,
            ..frame()
        })
        .unwrap();
    assert_eq!(worker.poll(), Ok(Some(Display::Keys(0))));
    worker
        .submit(Frame {
            actions: 2,
            ..frame()
        })
        .unwrap();
    assert_eq!(next(&mut worker), Ok(Display::Keys(2)));
}

#[test]
fn releasing_all_keys_invalidates_earlier_replies_without_loss_of_focus() {
    let mut worker = Worker::spawn(load(KEYS, Keys).unwrap()).unwrap();
    worker.submit(frame()).unwrap();
    assert_eq!(next(&mut worker), Ok(Display::Keys(17)));
    worker.submit(frame()).unwrap();
    worker
        .submit(Frame {
            actions: 0,
            ..frame()
        })
        .unwrap();
    assert_eq!(worker.poll(), Ok(Some(Display::Keys(0))));
    worker
        .submit(Frame {
            actions: 8,
            ..frame()
        })
        .unwrap();
    assert_eq!(next(&mut worker), Ok(Display::Keys(8)));
}

#[test]
fn discard_samples_rejects_prior_fps_outputs() {
    let mut w = Worker::spawn(load(FPS, Fps).unwrap()).unwrap();
    for n in 1..=20 {
        w.submit(Frame { fps: n, ..frame() }).unwrap();
        thread::yield_now();
        w.discard_samples();
        assert_eq!(w.poll().unwrap(), None);
    }
    w.submit(Frame { fps: 88, ..frame() }).unwrap();
    assert_eq!(next(&mut w), Ok(Display::Fps(88)));
}
