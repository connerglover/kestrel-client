//! Shows finished pictures from a thread of its own.
//!
//! The usual way, `SwapBuffers`, keeps the game waiting while the system takes a
//! picture, which is more than half of a frame when there are thousands a second.
//! Here the game draws into pictures it shares with Vulkan instead of into its window.
//! The card marks a picture when it is done, and the thread puts it on a window of
//! its own that covers the inside of the game's. That one can't be clicked, so the
//! game's window still gets everything.
//!
//! A semaphore would be the documented way to say that a picture is done, but giving
//! one from OpenGL takes the game as long as `SwapBuffers`. The mark is a time that the
//! card only knows once everything before it is finished.
use crate::gl::{Gl, Kind, Picture, at_least, find};
use ash::{khr, vk};
use std::{
    cell::RefCell,
    ffi::c_void,
    ptr::null_mut,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::*},
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::{Gdi::WindowFromDC, OpenGL::wglGetCurrentDC},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, HTTRANSPARENT, RegisterClassW, SW_SHOWNA,
        ShowWindowAsync, WM_NCHITTEST, WNDCLASSW, WS_CHILD, WS_DISABLED,
    },
};

/// Pictures that are drawn, on their way, or free. The game is at most eleven ahead,
/// about a millisecond. Fewer make it wait whenever another program has the card.
const MANY: usize = 14;
const AHEAD: u64 = 12;
/// How often it may fail before it stays off.
const TRIES: u32 = 3;
/// The answer when the picture was taken, but the next goes to the window.
const TAKEN: i32 = i32::MIN;

const FRAME: u32 = 0x8D40;
const BUFFER: u32 = 0x8D41;
const DEPTH: u32 = 0x8D00;
const DEPTH_24: u32 = 0x81A6;
const COMPLETE: u32 = 0x8CD5;
const ANSWERS: u32 = 0x9192;
const RESULT: u32 = 0x8866;
const TIMESTAMP: u32 = 0x8E28;
/// Read and write, and stay in place with both sides seeing the same.
const MAPPED: u32 = 0x1 | 0x2 | 0x40 | 0x80;

macro_rules! calls {
    ($($name:ident $gl:literal ($($t:ty),*) $(-> $r:ty)?;)*) => {
        #[derive(Clone, Copy)]
        struct Calls { $($name: unsafe extern "system" fn($($t),*) $(-> $r)?,)* }
        impl Calls {
            fn load() -> Result<Self, String> {
                // SAFETY: the types are the ones OpenGL 4.4 documents.
                Ok(unsafe { Self { $($name: std::mem::transmute::<
                    *const c_void, unsafe extern "system" fn($($t),*) $(-> $r)?,
                >(find($gl)?),)* } })
            }
        }
    };
}
calls! {
    bind_frame c"glBindFramebuffer" (u32, u32);
    check_frame c"glCheckFramebufferStatus" (u32) -> u32;
    gen_stores c"glGenRenderbuffers" (i32, *mut u32);
    drop_stores c"glDeleteRenderbuffers" (i32, *const u32);
    bind_store c"glBindRenderbuffer" (u32, u32);
    store c"glRenderbufferStorage" (u32, u32, i32, i32);
    attach_store c"glFramebufferRenderbuffer" (u32, u32, u32, u32);
    gen_buffers c"glGenBuffers" (i32, *mut u32);
    drop_buffers c"glDeleteBuffers" (i32, *const u32);
    bind_buffer c"glBindBuffer" (u32, u32);
    fill_buffer c"glBufferStorage" (u32, isize, *const c_void, u32);
    map_buffer c"glMapBufferRange" (u32, isize, isize, u32) -> *mut c_void;
    gen_queries c"glGenQueries" (i32, *mut u32);
    drop_queries c"glDeleteQueries" (i32, *const u32);
    stamp c"glQueryCounter" (u32, u32);
    answer c"glGetQueryObjectui64v" (u32, u32, *mut u64);
}
#[link(name = "opengl32")]
unsafe extern "system" {
    fn glFlush();
    fn glFinish();
    fn glGetError() -> u32;
}

/// What both threads look at.
#[derive(Default)]
struct Both {
    /// Pictures the game has finished, and those it may draw into again.
    sent: AtomicU64,
    free: AtomicU64,
    /// Marks from the card, in memory that OpenGL mapped. 0 before it is there.
    marks: AtomicU64,
    stop: AtomicBool,
    sleeps: AtomicBool,
    over: AtomicBool,
}
/// Pictures for OpenGL to import: a handle and a number of bytes each.
struct Offer([(usize, u64); MANY]);

struct Worker {
    both: Arc<Both>,
    offer: Receiver<Result<Offer, String>>,
    thread: Option<JoinHandle<()>>,
    window: HWND,
    size: [u32; 2],
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.both.stop.store(true, Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
        // SAFETY: this thread made the window, and nothing draws there any more.
        unsafe { DestroyWindow(self.window) };
    }
}
/// What OpenGL has while the thread shows pictures.
struct Side {
    pictures: Vec<Picture>,
    depth: u32,
    buffer: u32,
    queries: [u32; MANY],
}
#[derive(Default)]
struct Shown {
    gl: Option<(Gl, Calls)>,
    worker: Option<Worker>,
    side: Option<Side>,
    /// The thread's window goes once the game's has a new picture.
    leaves: bool,
    failed: u32,
    after: Option<Instant>,
}
thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
}

/// A frame is finished. Answers where the next one goes: 0 for the window, or the name
/// of a picture. The one just finished still has to be shown the usual way if that is
/// 0 or below 0. `size` is that of the window, and nothing if it should be left alone.
pub fn turn(size: Option<[u32; 2]>) -> i32 {
    SHOWN.with(|s| {
        let mut s = s.borrow_mut();
        s.turn(size).unwrap_or_else(|problem| {
            println!("[Kestrel] Pictures are shown the usual way. {problem}");
            s.failed += 1;
            s.after = Some(Instant::now() + Duration::from_secs(2));
            let drew = s.side.is_some();
            s.leaves = true;
            if drew { TAKEN } else { 0 }
        })
    })
}
/// Let go of the window at once, because it is about to be made again.
pub fn close() {
    SHOWN.with(|s| s.borrow_mut().close());
}

impl Shown {
    fn turn(&mut self, size: Option<[u32; 2]>) -> Result<i32, String> {
        if self.leaves {
            // The game's window has a new picture by now, or gets one next.
            if self.side.is_some() {
                self.release();
                return Ok(0);
            }
            self.close();
            return Ok(0);
        }
        let Some(worker) = &self.worker else {
            if let Some(size) = size
                && self.failed < TRIES
                && self.after.is_none_or(|a| Instant::now() >= a)
            {
                self.worker = Some(Worker::start(size)?);
            }
            return Ok(0);
        };
        let fits = size == Some(worker.size);
        let Some(side) = &self.side else {
            if !fits {
                self.close();
                return Ok(0);
            }
            return match worker.offer.try_recv() {
                Ok(offer) => {
                    let offer = offer?;
                    let both = worker.both.clone();
                    let size = worker.size;
                    self.import(&offer, &both, size)?;
                    Ok(-self.next())
                }
                Err(TryRecvError::Empty) => Ok(0),
                Err(TryRecvError::Disconnected) => Err("The thread for it ended.".into()),
            };
        };
        let both = &worker.both;
        let (_, calls) = self.gl.as_ref().ok_or("OpenGL is gone.")?;
        let sent = both.sent.load(Relaxed);
        let at = sent as usize % MANY;
        // SAFETY: names made by `import`, and a place inside of the buffer.
        unsafe {
            (calls.stamp)(side.queries[at], TIMESTAMP);
            (calls.bind_buffer)(ANSWERS, side.buffer);
            (calls.answer)(side.queries[at], RESULT, (at * 8) as *mut u64);
            (calls.bind_buffer)(ANSWERS, 0);
            glFlush();
        }
        both.sent.store(sent + 1, SeqCst);
        if both.sleeps.load(SeqCst)
            && let Some(thread) = &worker.thread
        {
            thread.thread().unpark();
        }
        let mut since = None;
        let mut turns = 0u32;
        while sent + 1 - both.free.load(Acquire) >= AHEAD {
            if both.over.load(Acquire) {
                return Err("The thread for it stopped.".into());
            }
            pause(&mut turns);
            if turns.is_multiple_of(1024)
                && since.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(3)
            {
                return Err("The graphics card took too long.".into());
            }
        }
        if !fits || both.over.load(Acquire) {
            self.leaves = true;
            return Ok(TAKEN);
        }
        Ok(self.next())
    }
    /// The picture to draw into next.
    fn next(&self) -> i32 {
        let sent = { self.worker.as_ref() }.map_or(0, |w| w.both.sent.load(Relaxed));
        let side = self.side.as_ref();
        side.map_or(0, |s| s.pictures[sent as usize % MANY].frame() as i32)
    }

    fn import(&mut self, offer: &Offer, both: &Both, size: [u32; 2]) -> Result<(), String> {
        if self.gl.is_none() {
            if !at_least(4, 4) {
                return Err("This graphics driver is too old for another way.".into());
            }
            self.gl = Some((Gl::load()?, Calls::load()?));
        }
        let (gl, calls) = self.gl.as_ref().ok_or("OpenGL is gone.")?;
        gl.forget_errors();
        let mut side = Side {
            pictures: Vec::new(),
            depth: 0,
            buffer: 0,
            queries: [0; MANY],
        };
        // SAFETY: everything is made here, with sizes that belong together. The buffer
        // stays mapped until `release`, after the thread has ended.
        let made = unsafe {
            (calls.gen_stores)(1, &mut side.depth);
            (calls.bind_store)(BUFFER, side.depth);
            (calls.store)(BUFFER, DEPTH_24, size[0] as i32, size[1] as i32);
            (calls.bind_store)(BUFFER, 0);
            (calls.gen_queries)(MANY as i32, side.queries.as_mut_ptr());
            (calls.gen_buffers)(1, &mut side.buffer);
            (calls.bind_buffer)(ANSWERS, side.buffer);
            let bytes = MANY * 8;
            (calls.fill_buffer)(
                ANSWERS,
                bytes as isize,
                [0u64; MANY].as_ptr().cast(),
                MAPPED,
            );
            let marks = (calls.map_buffer)(ANSWERS, 0, bytes as isize, MAPPED);
            (calls.bind_buffer)(ANSWERS, 0);
            both.marks.store(marks as u64, Release);
            let mut made = if marks.is_null() {
                Err("OpenGL refused memory for marks.".into())
            } else {
                Ok(())
            };
            for (handle, bytes) in offer.0 {
                let picture = gl.picture(handle as *mut c_void, bytes, size, Kind::Color);
                CloseHandle(handle as *mut c_void);
                match picture {
                    Ok(p) if made.is_ok() => {
                        (calls.bind_frame)(FRAME, p.frame());
                        (calls.attach_store)(FRAME, DEPTH, BUFFER, side.depth);
                        if (calls.check_frame)(FRAME) != COMPLETE {
                            made = Err("OpenGL refused a picture with depth.".into());
                        }
                        side.pictures.push(p);
                    }
                    Ok(p) => side.pictures.push(p),
                    Err(e) => made = Err(e),
                }
            }
            (calls.bind_frame)(FRAME, 0);
            made
        };
        self.side = Some(side);
        // SAFETY: no conditions.
        let error = unsafe { glGetError() };
        if let Err(problem) = made.and_then(|()| match error {
            0 => Ok(()),
            code => Err(format!(
                "OpenGL could not share pictures (error {code:#x})."
            )),
        }) {
            // Nothing was drawn into these yet.
            self.release();
            return Err(problem);
        }
        Ok(())
    }
    /// End the thread's work and let go of what OpenGL has. Its window stays.
    fn release(&mut self) {
        if let Some(worker) = &mut self.worker {
            worker.both.stop.store(true, Release);
            if let Some(thread) = worker.thread.take() {
                thread.thread().unpark();
                let _ = thread.join();
            }
        }
        if let (Some(side), Some((gl, calls))) = (self.side.take(), &self.gl) {
            // SAFETY: names made by `import`. Deleting the buffer also ends its mapping.
            unsafe {
                glFinish();
                for p in &side.pictures {
                    gl.delete(p);
                }
                (calls.drop_stores)(1, &side.depth);
                (calls.drop_queries)(MANY as i32, side.queries.as_ptr());
                (calls.drop_buffers)(1, &side.buffer);
            }
        }
    }
    fn close(&mut self) {
        self.release();
        self.worker = None;
        self.leaves = false;
    }
}

/// Wait a moment, shorter at first.
fn pause(turns: &mut u32) {
    *turns = turns.wrapping_add(1);
    if *turns < 4096 {
        std::hint::spin_loop();
    } else {
        thread::yield_now();
    }
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CloseHandle(handle: *mut c_void) -> i32;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn GetCurrentThread() -> *mut c_void;
    fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
}

/// Clicks go through to the game's window.
unsafe extern "system" fn through(w: HWND, message: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    if message == WM_NCHITTEST {
        return HTTRANSPARENT as LRESULT;
    }
    // SAFETY: passed on as it came.
    unsafe { DefWindowProcW(w, message, a, b) }
}

impl Worker {
    fn start(size: [u32; 2]) -> Result<Self, String> {
        let class: Vec<u16> = "kestrel-shown\0".encode_utf16().collect();
        // SAFETY: the class and its name live long enough, and registering it again
        // changes nothing. The game's context is current on this thread.
        let window = unsafe {
            let parent = WindowFromDC(wglGetCurrentDC());
            let own = GetModuleHandleW(std::ptr::null());
            let kind = WNDCLASSW {
                lpfnWndProc: Some(through),
                hInstance: own,
                lpszClassName: class.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&kind);
            if parent.is_null() {
                return Err("The game's window wasn't found.".into());
            }
            let [w, h] = size.map(|n| n as i32);
            let style = WS_CHILD | WS_DISABLED;
            let name = class.as_ptr();
            CreateWindowExW(
                0,
                name,
                name,
                style,
                0,
                0,
                w,
                h,
                parent,
                null_mut(),
                own,
                null_mut(),
            )
        };
        if window.is_null() {
            return Err("Windows made no window for it.".into());
        }
        let (both, (send, offer)) = (Arc::new(Both::default()), channel());
        let (its, place) = (both.clone(), window as usize);
        let thread = thread::Builder::new()
            .name("kestrel-shown".into())
            .spawn(move || {
                // SAFETY: the window stays until this thread has ended.
                if let Err(problem) = unsafe { show(place, size, &its, &send) } {
                    if !its.over.load(Relaxed) && its.marks.load(Relaxed) != 0 {
                        println!("[Kestrel] {problem}");
                    }
                    let _ = send.send(Err(problem));
                }
                its.over.store(true, Release);
            });
        let mut worker = Self {
            both,
            offer,
            thread: None,
            window,
            size,
        };
        worker.thread = Some(thread.map_err(|e| e.to_string())?);
        Ok(worker)
    }
}

fn text(e: vk::Result) -> String {
    format!("Vulkan couldn't show a picture ({e}).")
}
/// Destroys what the thread made, also when it ends early.
struct Undo(Vec<Box<dyn FnOnce()>>);
impl Undo {
    fn later(&mut self, what: impl FnOnce() + 'static) {
        self.0.push(Box::new(what));
    }
}
impl Drop for Undo {
    fn drop(&mut self) {
        while let Some(what) = self.0.pop() {
            what();
        }
    }
}

/// Everything the thread does.
///
/// # Safety
/// The window has this size and outlives the call.
unsafe fn show(
    window: usize,
    size: [u32; 2],
    both: &Both,
    offer: &Sender<Result<Offer, String>>,
) -> Result<(), String> {
    use vk::{AccessFlags as A, ImageLayout as L, PipelineStageFlags as S};
    let mut undo = Undo(Vec::new());
    // SAFETY: calls as Vulkan documents them, on objects made here. They are destroyed in
    // the opposite order, after the card is done.
    unsafe {
        let entry = ash::Entry::load().map_err(|_| "There is no Vulkan driver.")?;
        let app = vk::ApplicationInfo::default().api_version(vk::API_VERSION_1_1);
        let names = [
            khr::surface::NAME.as_ptr(),
            khr::win32_surface::NAME.as_ptr(),
        ];
        let info = vk::InstanceCreateInfo::default()
            .application_info(&app)
            .enabled_extension_names(&names);
        let instance = entry.create_instance(&info, None).map_err(text)?;
        let i = instance.clone();
        undo.later(move || i.destroy_instance(None));

        let surfaces = khr::surface::Instance::new(&entry, &instance);
        let info = vk::Win32SurfaceCreateInfoKHR::default()
            .hwnd(window as isize)
            .hinstance(GetModuleHandleW(std::ptr::null()) as isize);
        let surface = khr::win32_surface::Instance::new(&entry, &instance)
            .create_win32_surface(&info, None)
            .map_err(text)?;
        let s = surfaces.clone();
        undo.later(move || s.destroy_surface(surface, None));

        // Only a card with memory of its own is this fast, and then it is the one that
        // the game's window uses too. OpenGL refuses the pictures if it isn't.
        let cards = instance.enumerate_physical_devices().map_err(text)?;
        let card = { cards.into_iter() }
            .find(|c| {
                let kind = instance.get_physical_device_properties(*c).device_type;
                kind == vk::PhysicalDeviceType::DISCRETE_GPU
            })
            .ok_or("This graphics card isn't one of its own.")?;
        let families = instance.get_physical_device_queue_family_properties(card);
        let family = (0..families.len() as u32)
            .find(|f| {
                let draws = families[*f as usize].queue_flags;
                draws.contains(vk::QueueFlags::GRAPHICS)
                    && surfaces
                        .get_physical_device_surface_support(card, *f, surface)
                        .unwrap_or(false)
            })
            .ok_or("This graphics card can't show pictures with Vulkan.")?;
        let modes = surfaces
            .get_physical_device_surface_present_modes(card, surface)
            .map_err(text)?;
        if !modes.contains(&vk::PresentModeKHR::IMMEDIATE) {
            return Err("Vulkan would wait for the screen.".into());
        }
        let can = surfaces
            .get_physical_device_surface_capabilities(card, surface)
            .map_err(text)?;
        let extent = vk::Extent2D {
            width: size[0],
            height: size[1],
        };
        if can.current_extent != extent {
            return Err("The window has another size by now.".into());
        }
        let formats = surfaces
            .get_physical_device_surface_formats(card, surface)
            .map_err(text)?;
        let format = { formats.iter() }
            .find(|f| {
                let plain = [vk::Format::B8G8R8A8_UNORM, vk::Format::R8G8B8A8_UNORM];
                plain.contains(&f.format) && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
            })
            .ok_or("Vulkan has other colors than the game.")?;

        let names = [
            khr::swapchain::NAME.as_ptr(),
            khr::external_memory_win32::NAME.as_ptr(),
        ];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.])];
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&names);
        let d = instance.create_device(card, &info, None).map_err(text)?;
        let device = d.clone();
        undo.later(move || device.destroy_device(None));
        let queue = d.get_device_queue(family, 0);

        // The pictures that the game draws into.
        let memories = instance.get_physical_device_memory_properties(card);
        let handles = khr::external_memory_win32::Device::new(&instance, &d);
        let shared = vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32;
        let mut pictures = [vk::Image::null(); MANY];
        let mut offered = Offer([(0, 0); MANY]);
        for (picture, offered) in pictures.iter_mut().zip(&mut offered.0) {
            let mut outside = vk::ExternalMemoryImageCreateInfo::default().handle_types(shared);
            let info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk::Format::R8G8B8A8_UNORM)
                .extent(extent.into())
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
                .push_next(&mut outside);
            let image = d.create_image(&info, None).map_err(text)?;
            let device = d.clone();
            undo.later(move || device.destroy_image(image, None));
            let needs = d.get_image_memory_requirements(image);
            let kind = (0..memories.memory_type_count)
                .find(|i| {
                    let own = vk::MemoryPropertyFlags::DEVICE_LOCAL;
                    let flags = memories.memory_types[*i as usize].property_flags;
                    needs.memory_type_bits & (1 << i) != 0 && flags.contains(own)
                })
                .ok_or("The graphics card has no memory for it.")?;
            let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(shared);
            let mut only = vk::MemoryDedicatedAllocateInfo::default().image(image);
            let info = vk::MemoryAllocateInfo::default()
                .allocation_size(needs.size)
                .memory_type_index(kind)
                .push_next(&mut export)
                .push_next(&mut only);
            let memory = d.allocate_memory(&info, None).map_err(text)?;
            let device = d.clone();
            undo.later(move || device.free_memory(memory, None));
            d.bind_image_memory(image, memory, 0).map_err(text)?;
            let info = vk::MemoryGetWin32HandleInfoKHR::default()
                .memory(memory)
                .handle_type(shared);
            let handle = handles.get_memory_win32_handle(&info).map_err(text)?;
            *picture = image;
            *offered = (handle as usize, needs.size);
        }

        let swaps = khr::swapchain::Device::new(&instance, &d);
        let most = if can.max_image_count == 0 {
            u32::MAX
        } else {
            can.max_image_count
        };
        let info = vk::SwapchainCreateInfoKHR::default()
            .surface(surface)
            .min_image_count(can.min_image_count.max(4).min(most))
            .image_format(format.format)
            .image_color_space(format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
            .pre_transform(can.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::IMMEDIATE)
            .clipped(true);
        let chain = swaps.create_swapchain(&info, None).map_err(text)?;
        let s = swaps.clone();
        undo.later(move || s.destroy_swapchain(chain, None));
        let screens = swaps.get_swapchain_images(chain).map_err(text)?;

        // The same few copies again and again, so they are written down once.
        let info = vk::CommandPoolCreateInfo::default().queue_family_index(family);
        let pool = d.create_command_pool(&info, None).map_err(text)?;
        let device = d.clone();
        undo.later(move || device.destroy_command_pool(pool, None));
        let info = vk::CommandBufferAllocateInfo::default()
            .command_pool(pool)
            .command_buffer_count((1 + MANY * screens.len()) as u32);
        let lists = d.allocate_command_buffers(&info).map_err(text)?;
        let whole = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        let change = |image, from: (L, A), to: (L, A)| {
            vk::ImageMemoryBarrier::default()
                .image(image)
                .old_layout(from.0)
                .src_access_mask(from.1)
                .new_layout(to.0)
                .dst_access_mask(to.1)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .subresource_range(whole)
        };
        let none = vk::DependencyFlags::empty();
        let again = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::SIMULTANEOUS_USE);
        // OpenGL writes and Vulkan reads them in the one arrangement that allows both.
        d.begin_command_buffer(lists[0], &again).map_err(text)?;
        let first =
            pictures.map(|p| change(p, (L::UNDEFINED, A::empty()), (L::GENERAL, A::MEMORY_WRITE)));
        let all = S::ALL_COMMANDS;
        d.cmd_pipeline_barrier(lists[0], all, all, none, &[], &[], &first);
        d.end_command_buffer(lists[0]).map_err(text)?;
        let layer = vk::ImageSubresourceLayers::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .layer_count(1);
        let corner = |x: u32, y: u32, z| vk::Offset3D {
            x: x as i32,
            y: y as i32,
            z,
        };
        for (n, from) in pictures.iter().enumerate() {
            for (m, to) in screens.iter().enumerate() {
                let c = lists[1 + n * screens.len() + m];
                d.begin_command_buffer(c, &again).map_err(text)?;
                let before = [
                    change(
                        *to,
                        (L::UNDEFINED, A::empty()),
                        (L::TRANSFER_DST_OPTIMAL, A::TRANSFER_WRITE),
                    ),
                    change(
                        *from,
                        (L::GENERAL, A::MEMORY_WRITE),
                        (L::GENERAL, A::TRANSFER_READ),
                    ),
                ];
                d.cmd_pipeline_barrier(c, all, S::TRANSFER, none, &[], &[], &before);
                // OpenGL counts rows from the bottom.
                let part = vk::ImageBlit {
                    src_subresource: layer,
                    src_offsets: [corner(0, size[1], 0), corner(size[0], 0, 1)],
                    dst_subresource: layer,
                    dst_offsets: [corner(0, 0, 0), corner(size[0], size[1], 1)],
                };
                let (a, b) = (L::GENERAL, L::TRANSFER_DST_OPTIMAL);
                d.cmd_blit_image(c, *from, a, *to, b, &[part], vk::Filter::NEAREST);
                let after = [change(
                    *to,
                    (b, A::TRANSFER_WRITE),
                    (L::PRESENT_SRC_KHR, A::empty()),
                )];
                d.cmd_pipeline_barrier(c, S::TRANSFER, S::BOTTOM_OF_PIPE, none, &[], &[], &after);
                d.end_command_buffer(c).map_err(text)?;
            }
        }
        let signal = |undo: &mut Undo| {
            let made = d
                .create_semaphore(&Default::default(), None)
                .map_err(text)?;
            let device = d.clone();
            undo.later(move || device.destroy_semaphore(made, None));
            Ok::<_, String>(made)
        };
        let mut got = Vec::new();
        let mut done = Vec::new();
        let mut fences = Vec::new();
        for _ in 0..MANY {
            got.push(signal(&mut undo)?);
            let fence = d.create_fence(&Default::default(), None).map_err(text)?;
            let device = d.clone();
            undo.later(move || device.destroy_fence(fence, None));
            fences.push(fence);
        }
        for _ in &screens {
            done.push(signal(&mut undo)?);
        }
        let device = d.clone();
        undo.later(move || {
            let _ = device.device_wait_idle();
        });
        let info = [vk::SubmitInfo::default().command_buffers(&lists[..1])];
        { d.queue_submit(queue, &info, vk::Fence::null()) }.map_err(text)?;
        d.queue_wait_idle(queue).map_err(text)?;
        if offer.send(Ok(offered)).is_err() {
            return Ok(());
        }

        // Above normal: the game waits for this thread, and never the other way around.
        SetThreadPriority(GetCurrentThread(), 1);
        let (mut at, mut back) = (0u64, 0u64);
        let mut turns = 0;
        let mut idle: Option<Instant> = None;
        while !both.stop.load(Acquire) {
            // The card is done with these copies, so the game may draw there again.
            while back < at
                && d.get_fence_status(fences[back as usize % MANY])
                    .map_err(text)?
            {
                d.reset_fences(&[fences[back as usize % MANY]])
                    .map_err(text)?;
                back += 1;
                both.free.store(back, Release);
            }
            let n = at as usize % MANY;
            if both.sent.load(Acquire) <= at {
                // Nothing to do. After a while that costs too much to watch closely.
                pause(&mut turns);
                if back < at || !turns.is_multiple_of(64) {
                    continue;
                }
                if idle.get_or_insert_with(Instant::now).elapsed() > Duration::from_micros(500) {
                    both.sleeps.store(true, SeqCst);
                    if both.sent.load(SeqCst) <= at && !both.stop.load(SeqCst) {
                        thread::park_timeout(Duration::from_millis(100));
                    }
                    both.sleeps.store(false, SeqCst);
                    idle = None;
                }
                continue;
            }
            idle = None;
            // SAFETY: OpenGL keeps this mapped until the thread has ended.
            let mark = &*(both.marks.load(Acquire) as *const AtomicU64).add(n);
            if mark.load(Acquire) == 0 {
                pause(&mut turns);
                continue;
            }
            mark.store(0, Release);
            turns = 0;
            let next = swaps.acquire_next_image(chain, 1_000_000_000, got[n], vk::Fence::null());
            let (screen, _) = next.map_err(text)?;
            let m = screen as usize;
            let (waits, stages) = ([got[n]], [S::TRANSFER]);
            let (copies, ready) = ([lists[1 + n * screens.len() + m]], [done[m]]);
            let info = vk::SubmitInfo::default()
                .wait_semaphores(&waits)
                .wait_dst_stage_mask(&stages)
                .command_buffers(&copies)
                .signal_semaphores(&ready);
            d.queue_submit(queue, &[info], fences[n]).map_err(text)?;
            let (chains, screens) = ([chain], [screen]);
            let info = vk::PresentInfoKHR::default()
                .wait_semaphores(&ready)
                .swapchains(&chains)
                .image_indices(&screens);
            swaps.queue_present(queue, &info).map_err(text)?;
            at += 1;
            if at == 1 {
                ShowWindowAsync(window as HWND, SW_SHOWNA);
            }
        }
        Ok(())
    }
}
