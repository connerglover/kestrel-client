//! Puts Kestrel inside the official game. The Java add-on loads this library and
//! hands over a few values each frame. Everything visible is drawn here.
//!
//! The add-on and this library share one block of memory. Both sides write and
//! read plain values in the same order, see [`Block`].
#[cfg(windows)]
mod arrange;
mod block;
mod book;
mod card;
mod chat;
#[cfg(windows)]
mod drops;
mod gl;
mod hide;
#[cfg(windows)]
mod host;
#[cfg(windows)]
mod media;
mod notes;
#[cfg(windows)]
mod profiles;
#[cfg(windows)]
mod share;
mod shots;
#[cfg(windows)]
mod speed;
mod stats;
#[cfg(all(windows, any(test, feature = "record")))]
mod tape;
#[cfg(windows)]
mod tiles;
#[cfg(windows)]
mod widgets;
#[cfg(windows)]
mod world;

#[cfg(windows)]
mod entry {
    use crate::{block::Block, host::Host};
    use kestrel_interface::flight::{self, Moment, Start};
    use kestrel_render::Part;
    use std::{
        cell::RefCell,
        ffi::c_void,
        mem::ManuallyDrop,
        panic::{AssertUnwindSafe, catch_unwind},
    };

    thread_local! {
        // The game draws on one thread. Drivers are gone by the time that thread
        // ends, so the graphics objects are left to the closing process.
        static HOST: RefCell<Option<ManuallyDrop<Host>>> = const { RefCell::new(None) };
    }

    /// Run one call from the game. A problem is written to the block and answers
    /// -1, after which Kestrel stays off and the plain game carries on.
    fn call(at: i64, size: i32, work: impl FnOnce(&mut Block) -> Result<i32, String>) -> i32 {
        if at == 0 || size <= 0 {
            return -1;
        }
        // SAFETY: the add-on passes a direct buffer it keeps for good and only
        // touches between calls.
        let bytes = unsafe { std::slice::from_raw_parts_mut(at as *mut u8, size as usize) };
        let mut block = Block::new(bytes);
        let result = catch_unwind(AssertUnwindSafe(|| work(&mut block)))
            .unwrap_or_else(|_| Err("Kestrel ran into an unexpected problem.".into()));
        result.unwrap_or_else(|problem| {
            HOST.with(|h| {
                if let Ok(mut h) = h.try_borrow_mut() {
                    *h = None;
                }
            });
            block.rewind();
            block.put_text(&problem);
            -1
        })
    }
    fn with(work: impl FnOnce(&mut Host) -> Result<i32, String>) -> Result<i32, String> {
        HOST.with(|h| match &mut *h.borrow_mut() {
            Some(host) => work(host),
            None => Err("Kestrel isn't running.".into()),
        })
    }
    /// The same, and the time counts as this part of the frame.
    fn under(
        part: Part,
        work: impl FnOnce(&mut Host) -> Result<i32, String>,
    ) -> Result<i32, String> {
        with(|host| host.under(part, work))
    }

    /// Draw the start screen into `w` by `h` cells at `at`. It works before there is
    /// a host, and on another thread.
    #[unsafe(no_mangle)]
    #[allow(clippy::too_many_arguments)]
    pub extern "system" fn Java_kestrel_Native_paint(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        w: i32,
        h: i32,
        time: f32,
        load: f32,
        end: f32,
        how: i32,
        note: i32,
    ) {
        if at == 0 {
            return;
        }
        let _ = catch_unwind(|| {
            let size = [w, h].map(|n| n.max(1) as u32);
            let start = Start {
                time: time.into(),
                clock: Moment::now().clock(),
                load: load.into(),
                end: end.into(),
                to: [1.12, -0.25],
                joins: false,
                still: how == 1,
                fades: how == 2,
            };
            let notes = [
                "",
                "Opening the game",
                "Loading textures",
                "Loading sounds",
                "Starting your plugins",
            ];
            let note = notes.get(note as usize).unwrap_or(&"");
            let picture = flight::start(size, start, note);
            // SAFETY: Java keeps a buffer of w * h * 4 bytes there during the call.
            let to = unsafe { std::slice::from_raw_parts_mut(at as *mut u8, picture.rgba.len()) };
            to.copy_from_slice(&picture.rgba);
        });
    }

    /// Whether the player wants less motion, before there is a host.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_calm(_: *mut c_void, _: *mut c_void) -> u8 {
        catch_unwind(super::host::calm).unwrap_or(false).into()
    }

    /// What the game does next. Never answers, since nothing depends on it.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_mark(_: *mut c_void, _: *mut c_void, part: i32) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            with(|host| {
                host.mark(part);
                Ok(0)
            })
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_target(_: *mut c_void, _: *mut c_void, frame: i32) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            with(|host| {
                host.target(frame);
                Ok(0)
            })
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_open(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| {
            let host = Host::open(block)?;
            let answer = host.wants();
            block.rewind();
            block.put_text(&host.change_names());
            HOST.with(|h| *h.borrow_mut() = Some(ManuallyDrop::new(host)));
            Ok(answer)
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_frame(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| under(Part::Hud, |host| host.frame(block)))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_hud(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| under(Part::Hud, |host| host.hud(block)))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_above(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| under(Part::Hud, |host| host.above(block)))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_input(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| under(Part::Hud, |host| host.input(block)))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_tell(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
        from: i64,
        bytes: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Hud, |host| host.tell(block, data(from, bytes)))
        })
    }

    /// Pictures and meshes stay in the game's own memory during the call.
    fn data<'a>(from: i64, bytes: i32) -> &'a [u8] {
        if from == 0 || bytes <= 0 {
            return &[];
        }
        // SAFETY: the add-on passes a direct buffer with this many bytes, and
        // nothing keeps the slice after the call.
        unsafe { std::slice::from_raw_parts(from as *const u8, bytes as usize) }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_atlas(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
        from: i64,
        bytes: i32,
    ) -> i32 {
        call(at, size, |block| {
            with(|host| host.atlas(block, data(from, bytes)))
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_mesh(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
        from: i64,
        bytes: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Terrain, |host| host.mesh(block, data(from, bytes)))
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_feed(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Terrain, |host| host.feed(block))
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_world(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Terrain, |host| host.world(block))
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_lens(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Terrain, |host| host.lens(block))
        })
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_keep(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Light, |host| host.keep(block))
        })
    }

    /// 1 before the game draws what its hand is made of and 0 after that. In
    /// between, 2 and 3 are around the shimmer of enchanted things.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_hand(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
        step: i32,
    ) -> i32 {
        call(at, size, |_| under(Part::Game, |host| host.hand(step)))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_leave(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |_| with(|host| host.leave_sun()))
    }
}
