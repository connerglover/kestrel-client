//! What Windows says about the graphics card: how busy, how warm and how full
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
    let mut asked = ask::Asked::new(which.luid);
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
        pub fn new([low, high]: [u32; 2]) -> Option<Self> {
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
#[cfg(not(windows))]
mod ask {
    pub struct Asked;
    impl Asked {
        pub fn new(_: [u32; 2]) -> Option<Self> {
            None
        }
        pub fn counters(&mut self) -> (f32, f32) {
            (-1., -1.)
        }
        pub fn heat(&self) -> f32 {
            -1.
        }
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
