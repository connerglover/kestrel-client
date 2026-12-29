//! What the system says about the graphics card: how busy, how warm and how full
//! it is. Asked once a second on its own thread, and only while a plugin wants it.
use kestrel_plugins::live::{Card, Text};
use std::{
    sync::{Arc, Mutex, Weak},
    thread,
    time::Duration,
};

/// The card the game draws with.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Which {
    pub name: String,
    /// Windows' own number for it, low part first.
    pub luid: [u32; 2],
    /// Where Linux finds it, such as 0000:01:00.0.
    pub pci: String,
    /// In gigabytes.
    pub whole: f32,
}
impl Which {
    /// Without the words that every card of a brand has.
    fn short(&self) -> String {
        let mut name = self.name.clone();
        for word in ["NVIDIA ", "GeForce ", "AMD ", "Intel(R) ", "(TM)"] {
            name = name.replace(word, "");
        }
        name.trim().into()
    }
}

/// Which card this is, for asking the system about it.
#[cfg(not(target_os = "macos"))]
pub fn which(device: &wgpu::Device) -> Option<Which> {
    use ash::vk;
    // SAFETY: only reads what the card is, into complete descriptions.
    unsafe {
        let hal = device.as_hal::<wgpu::hal::vulkan::Api>()?;
        let raw = hal.shared_instance().raw_instance();
        let card = hal.raw_physical_device();
        let known = raw.enumerate_device_extension_properties(card).ok()?;
        let bus = ash::ext::pci_bus_info::NAME;
        let on_bus = { known.iter() }.any(|e| e.extension_name_as_c_str() == Ok(bus));
        let mut id = vk::PhysicalDeviceIDProperties::default();
        let mut place = vk::PhysicalDevicePCIBusInfoPropertiesEXT::default();
        let mut all = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        if on_bus {
            all = all.push_next(&mut place);
        }
        raw.get_physical_device_properties2(card, &mut all);
        let name = all.properties.device_name_as_c_str().ok()?;
        let name = name.to_string_lossy().into_owned();
        if cfg!(windows) && id.device_luid_valid == 0 {
            return None;
        }
        let pci = if on_bus {
            let (domain, bus) = (place.pci_domain, place.pci_bus);
            let (device, function) = (place.pci_device, place.pci_function);
            format!("{domain:04x}:{bus:02x}:{device:02x}.{function}")
        } else {
            String::new()
        };
        let part = |i: usize| u32::from_le_bytes(std::array::from_fn(|n| id.device_luid[i + n]));
        let memory = raw.get_physical_device_memory_properties(card);
        let own = |h: &&vk::MemoryHeap| h.flags.contains(vk::MemoryHeapFlags::DEVICE_LOCAL);
        let whole = memory.memory_heaps_as_slice().iter().filter(own);
        let whole = whole.map(|h| h.size).max().unwrap_or(0);
        Some(Which {
            name,
            luid: [part(0), part(4)],
            pci,
            whole: whole as f32 / (1u32 << 30) as f32,
        })
    }
}

/// Which card this is. A Mac doesn't say how busy it is.
#[cfg(target_os = "macos")]
pub fn which(device: &wgpu::Device) -> Option<Which> {
    Some(Which {
        name: device.adapter_info().name,
        ..Default::default()
    })
}

#[derive(Default)]
pub struct Watch {
    /// The thread ends once nobody holds this.
    now: Option<Arc<Mutex<Card>>>,
}

fn unknown(which: &Which) -> Card {
    Card {
        load: -1.,
        heat: -1.,
        used: -1.,
        whole: which.whole,
        name: Text::new(&which.short()),
    }
}

impl Watch {
    /// Start or stop looking.
    pub fn want(&mut self, wanted: bool, which: impl FnOnce() -> Option<Which>) {
        if wanted == self.now.is_some() {
            return;
        }
        self.now = None;
        let Some(which) = wanted.then(which).flatten() else {
            return;
        };
        let card = Arc::new(Mutex::new(unknown(&which)));
        let to = Arc::downgrade(&card);
        let started = thread::Builder::new()
            .name("kestrel-card".into())
            .spawn(move || look(&which, &to));
        if started.is_ok() {
            self.now = Some(card);
        }
    }
    pub fn now(&self) -> Option<Card> {
        self.now.as_ref()?.lock().ok().map(|c| *c)
    }
}

fn look(which: &Which, to: &Weak<Mutex<Card>>) {
    let mut asked = ask::Asked::new(which);
    loop {
        // The first answer about load needs two looks.
        thread::sleep(Duration::from_secs(1));
        let mut card = unknown(which);
        if let Some(asked) = &mut asked {
            (card.load, card.used) = asked.counters();
            card.heat = asked.heat();
        }
        let Some(to) = to.upgrade() else { return };
        if let Ok(mut now) = to.lock() {
            *now = card;
        }
    }
}

#[cfg(windows)]
mod ask {
    use std::{mem::size_of, ptr::null};
    use windows_sys::{
        Wdk::Graphics::Direct3D::{
            D3DKMT_ADAPTER_PERFDATA, D3DKMT_CLOSEADAPTER, D3DKMT_OPENADAPTERFROMLUID,
            D3DKMT_QUERYADAPTERINFO, D3DKMTCloseAdapter, D3DKMTOpenAdapterFromLuid,
            D3DKMTQueryAdapterInfo, KMTQAITYPE_ADAPTERPERFDATA,
        },
        Win32::{Foundation::LUID, System::Performance::*},
    };

    pub struct Asked {
        query: PDH_HQUERY,
        load: PDH_HCOUNTER,
        used: PDH_HCOUNTER,
        /// How Windows writes the card's number in the names of its counters.
        name: String,
        adapter: Option<u32>,
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Add up a counter over everything that belongs to this card.
    fn sum(counter: PDH_HCOUNTER, card: &str) -> Option<f64> {
        let (mut bytes, mut count) = (0, 0);
        // SAFETY: the first call only asks for the size. The second gets a
        // buffer of that size, aligned for its items, which hold names inside it.
        unsafe {
            let more = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                std::ptr::null_mut(),
            );
            if more != PDH_MORE_DATA {
                return None;
            }
            let room = bytes as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1;
            let mut all = Vec::<PDH_FMT_COUNTERVALUE_ITEM_W>::with_capacity(room);
            let done = PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                all.as_mut_ptr(),
            );
            if done != 0 || count as usize > room {
                return None;
            }
            all.set_len(count as usize);
            let mut total = 0.;
            for one in &all {
                let long = (0..256).take_while(|i| *one.szName.add(*i) != 0).count();
                let name = std::slice::from_raw_parts(one.szName, long);
                let name = String::from_utf16_lossy(name).to_lowercase();
                if one.FmtValue.CStatus <= 1 && name.contains(card) {
                    total += one.FmtValue.Anonymous.doubleValue;
                }
            }
            Some(total)
        }
    }

    impl Asked {
        pub fn new(which: &super::Which) -> Option<Self> {
            let [low, high] = which.luid;
            let mut query = std::ptr::null_mut();
            let (mut load, mut used) = (query, query);
            // SAFETY: the names end with 0 and the handles are used only while
            // the query is open.
            let ok = unsafe {
                let ok = PdhOpenQueryW(null(), 0, &mut query) == 0;
                let add = |path: &str, to: &mut PDH_HCOUNTER| {
                    PdhAddEnglishCounterW(query, wide(path).as_ptr(), 0, to) == 0
                };
                ok && {
                    let a = add(
                        r"\GPU Engine(*engtype_3D)\Utilization Percentage",
                        &mut load,
                    );
                    let b = add(r"\GPU Adapter Memory(*)\Dedicated Usage", &mut used);
                    PdhCollectQueryData(query);
                    a || b
                }
            };
            let mut open = D3DKMT_OPENADAPTERFROMLUID {
                AdapterLuid: LUID {
                    LowPart: low,
                    HighPart: high as i32,
                },
                hAdapter: 0,
            };
            // SAFETY: the description is complete.
            let adapter = unsafe { D3DKMTOpenAdapterFromLuid(&mut open) } == 0;
            let adapter = adapter.then_some(open.hAdapter);
            let asked = Self {
                query,
                load,
                used,
                name: format!("luid_0x{high:08x}_0x{low:08x}"),
                adapter,
            };
            (ok || adapter.is_some()).then_some(asked)
        }
        /// Its load from 0 to 100 and the memory in use in gigabytes, or -1.
        pub fn counters(&mut self) -> (f32, f32) {
            // SAFETY: the query stays open as long as this does.
            if unsafe { PdhCollectQueryData(self.query) } != 0 {
                return (-1., -1.);
            }
            let get = |counter: PDH_HCOUNTER| {
                let some = !counter.is_null();
                some.then(|| sum(counter, &self.name)).flatten()
            };
            let load = get(self.load).map_or(-1., |n| n.clamp(0., 100.) as f32);
            let used = get(self.used).map_or(-1., |n| (n / f64::from(1 << 30)) as f32);
            (load, used)
        }
        /// In degrees Celsius, or -1 when the driver doesn't say.
        pub fn heat(&self) -> f32 {
            let Some(adapter) = self.adapter else {
                return -1.;
            };
            let mut data = D3DKMT_ADAPTER_PERFDATA::default();
            let mut ask = D3DKMT_QUERYADAPTERINFO {
                hAdapter: adapter,
                Type: KMTQAITYPE_ADAPTERPERFDATA,
                pPrivateDriverData: (&raw mut data).cast(),
                PrivateDriverDataSize: size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
            };
            // SAFETY: the answer has the size it says and outlives the call.
            let ok = unsafe { D3DKMTQueryAdapterInfo(&mut ask) } == 0;
            // Tenths of a degree. Drivers without a sensor leave it at 0.
            let known = ok && (1..2000).contains(&data.Temperature);
            if known {
                data.Temperature as f32 / 10.
            } else {
                -1.
            }
        }
    }
    impl Drop for Asked {
        fn drop(&mut self) {
            // SAFETY: both were opened by `new`, and nothing uses them anymore.
            unsafe {
                PdhCloseQuery(self.query);
                if let Some(adapter) = self.adapter {
                    D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: adapter });
                }
            }
        }
    }
}
/// Linux has files about AMD's cards, and NVIDIA's driver brings a library. Intel's
/// don't tell their load to everyone.
#[cfg(not(windows))]
mod ask {
    use super::Which;
    use std::{
        ffi::{CString, c_char, c_int, c_uint, c_void},
        fs,
        path::PathBuf,
    };

    pub enum Asked {
        Files {
            card: PathBuf,
            heat: Option<PathBuf>,
        },
        Nvidia(Nvidia),
    }
    pub struct Nvidia {
        /// Keeps the functions below there.
        library: libloading::Library,
        card: *mut c_void,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Load {
        card: c_uint,
        memory: c_uint,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Memory {
        whole: u64,
        free: u64,
        used: u64,
    }
    impl Nvidia {
        fn new(pci: &str) -> Option<Self> {
            let pci = CString::new(pci).ok()?;
            // SAFETY: NVIDIA's own library, with the signatures from its header.
            unsafe {
                let library = libloading::Library::new("libnvidia-ml.so.1").ok()?;
                let mut card = std::ptr::null_mut();
                {
                    type Find = unsafe extern "C" fn(*const c_char, *mut *mut c_void) -> c_int;
                    let start = library.get::<unsafe extern "C" fn() -> c_int>(b"nvmlInit_v2\0");
                    let find = library.get::<Find>(b"nvmlDeviceGetHandleByPciBusId_v2\0");
                    if start.ok()?() != 0 || find.ok()?(pci.as_ptr(), &mut card) != 0 {
                        return None;
                    }
                }
                Some(Self { library, card })
            }
        }
        fn get<T: Default>(&self, name: &[u8]) -> Option<T> {
            let mut out = T::default();
            // SAFETY: as above. Both functions take the card and where to write.
            unsafe {
                type Get<T> = unsafe extern "C" fn(*mut c_void, *mut T) -> c_int;
                let get = self.library.get::<Get<T>>(name).ok()?;
                (get(self.card, &mut out) == 0).then_some(out)
            }
        }
        fn heat(&self) -> Option<f32> {
            let mut out = 0;
            // SAFETY: as above. 0 is the sensor on the chip.
            unsafe {
                type Get = unsafe extern "C" fn(*mut c_void, c_uint, *mut c_uint) -> c_int;
                let get = self
                    .library
                    .get::<Get>(b"nvmlDeviceGetTemperature\0")
                    .ok()?;
                (get(self.card, 0, &mut out) == 0).then_some(out as f32)
            }
        }
    }

    fn number(file: PathBuf) -> Option<f64> {
        fs::read_to_string(file).ok()?.trim().parse().ok()
    }
    impl Asked {
        pub fn new(which: &Which) -> Option<Self> {
            if which.pci.is_empty() {
                return None;
            }
            if let Some(nvidia) = Nvidia::new(&which.pci) {
                return Some(Self::Nvidia(nvidia));
            }
            Self::files(PathBuf::from("/sys/bus/pci/devices").join(&which.pci))
        }
        pub fn files(card: PathBuf) -> Option<Self> {
            let sensors = fs::read_dir(card.join("hwmon"));
            let sensors = sensors.into_iter().flatten().flatten();
            let heat = sensors.map(|s| s.path().join("temp1_input"));
            let heat = heat.into_iter().find(|f| f.is_file());
            card.is_dir().then_some(Self::Files { card, heat })
        }
        /// The load in percent and the memory in use in gigabytes.
        pub fn counters(&mut self) -> (f32, f32) {
            let giga = f64::from(1 << 30);
            let (load, used) = match self {
                Self::Files { card, .. } => (
                    number(card.join("gpu_busy_percent")).map(|n| n as f32),
                    number(card.join("mem_info_vram_used")).map(|n| (n / giga) as f32),
                ),
                Self::Nvidia(card) => (
                    card.get::<Load>(b"nvmlDeviceGetUtilizationRates\0")
                        .map(|l| l.card as f32),
                    card.get::<Memory>(b"nvmlDeviceGetMemoryInfo\0")
                        .map(|m| (m.used as f64 / giga) as f32),
                ),
            };
            (load.unwrap_or(-1.), used.unwrap_or(-1.))
        }
        pub fn heat(&self) -> f32 {
            let heat = match self {
                Self::Files { heat, .. } => {
                    let heat = heat.clone().and_then(number);
                    heat.map(|n| (n / 1000.) as f32)
                }
                Self::Nvidia(card) => card.heat(),
            };
            heat.unwrap_or(-1.)
        }
    }

    #[test]
    fn the_files_of_a_card_are_understood() {
        let dir = tempfile::tempdir().unwrap();
        let card = dir.path().to_path_buf();
        fs::create_dir_all(card.join("hwmon/hwmon3")).unwrap();
        fs::write(card.join("hwmon/hwmon3/temp1_input"), "51000\n").unwrap();
        fs::write(card.join("gpu_busy_percent"), "37\n").unwrap();
        let mut asked = Asked::files(card.clone()).unwrap();
        assert_eq!((asked.counters(), asked.heat()), ((37., -1.), 51.));
        fs::write(card.join("mem_info_vram_used"), "2147483648\n").unwrap();
        assert_eq!(asked.counters().1, 2.);
        assert!(Asked::files(card.join("none")).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_unknown_values_stay_unknown() {
        let which = Which {
            name: "NVIDIA GeForce RTX 5070 Ti".into(),
            luid: [0; 2],
            pci: String::new(),
            whole: 16.,
        };
        assert_eq!(which.short(), "RTX 5070 Ti");
        let mut watch = Watch::default();
        assert_eq!(watch.now(), None);
        watch.want(true, || Some(which));
        let card = watch.now().unwrap();
        assert_eq!((card.name.str(), card.heat), ("RTX 5070 Ti", -1.));
        watch.want(false, || None);
        assert_eq!(watch.now(), None);
    }
}
