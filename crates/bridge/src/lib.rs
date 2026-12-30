//! Puts Kestrel inside the official game. The Java add-on loads this library and
//! hands over a few values each frame. Everything visible is drawn here.
//!
//! The add-on and this library share one block of memory. Both sides write and
//! read plain values in the same order, see [`Block`].
mod accounts;
mod arrange;
mod block;
mod book;
mod card;
mod chat;
mod compare;
mod discord;
mod drops;
mod facts;
mod far;
mod gl;
mod ground;
mod hide;
mod host;
mod media;
mod notes;
mod pad;
mod plain;
mod profiles;
mod replays;
mod says;
mod share;
mod shots;
#[cfg(windows)]
mod shown;
mod speed;
mod stats;
#[cfg(any(test, feature = "record"))]
mod tape;
mod tiles;
mod voice;
mod widgets;
mod world;

mod entry {
    use crate::{block::Block, host::Host};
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

    /// What the game does next. Never answers, since nothing depends on it.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_mark(_: *mut c_void, _: *mut c_void, part: i32) {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            #[cfg(windows)]
            crate::shown::look();
            with(|host| {
                host.mark(part);
                Ok(0)
            })
        }));
    }

    /// How far the mouse moved: right in the upper half, down in the lower.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_nudge(_: *mut c_void, _: *mut c_void) -> i64 {
        crate::drops::moved().map_or(i64::MIN, |[x, y]| {
            (i64::from(x) << 32) | i64::from(y as u32)
        })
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

    /// A frame is finished. See `shown::turn` for the answer. Without a width the window
    /// is left alone, and with -1 it is about to go.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_shown(
        _: *mut c_void,
        _: *mut c_void,
        width: i32,
        height: i32,
    ) -> i32 {
        #[cfg(windows)]
        return catch_unwind(|| {
            if width < 0 {
                crate::shown::close();
                return 0;
            }
            crate::shown::turn((width > 0).then_some([width as u32, height as u32]))
        })
        .unwrap_or(0);
        #[cfg(not(windows))]
        {
            let _ = (width, height);
            0
        }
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
    pub extern "system" fn Java_kestrel_Native_sticks(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| with(|host| host.sticks(block)))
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

    /// What there is beyond the game's own terrain, see `far.rs`.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_far(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |block| {
            under(Part::Terrain, |host| host.far(block))
        })
    }

    /// Answers 1 if the blocks of Minecraft's own picture are drawn in its OpenGL from
    /// here on, and 0 if Kestrel needs the block pictures first, see `atlas`.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_ground(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |_| with(|host| Ok(i32::from(host.ground()))))
    }

    /// Lay the HUD over the picture as it was drawn last. Answers 0 if it can't be.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_laid(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
    ) -> i32 {
        call(at, size, |_| under(Part::Hud, Host::laid))
    }

    /// The game is about to draw its blocks, and later its water. Kestrel does both.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_kestrel_Native_flat(
        _: *mut c_void,
        _: *mut c_void,
        at: i64,
        size: i32,
        water: i32,
    ) -> i32 {
        #[cfg(windows)]
        let _ = catch_unwind(crate::shown::look);
        call(at, size, |block| {
            under(Part::Terrain, |host| host.flat(block, water != 0))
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
