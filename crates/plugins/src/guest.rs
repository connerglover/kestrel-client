//! One plugin, ready to run in its sandbox.
use crate::{
    About, Result,
    about::CHANGES,
    live::{Game, ROOM, Wire},
    run::{Row, Shown},
};
use std::collections::BTreeSet;
use wasmi::{
    CompilationMode, Config, EnforcedLimits, Engine, ExternType, Linker, Memory, Module, Store,
    StoreLimits, StoreLimitsBuilder, TypedFunc,
};
use wasmparser::{Parser, Payload};

const MEMORY: usize = 8 << 20;
/// Instructions for one update. A slower plugin is stopped.
const FUEL: u64 = 400_000;
const ROWS: usize = 64;
const BARS: usize = 120;

/// Refuse anything unusual before compiling it. Wasmi checks every instruction after this.
fn inspect(bytes: &[u8]) -> Result<()> {
    let broken = |_| "This isn't a WebAssembly plugin.".to_string();
    for part in Parser::new(0).parse_all(bytes) {
        match part.map_err(broken)? {
            Payload::ImportSection(s) if s.count() > 0 => {
                return Err("It asks for abilities that plugins don't have.".into());
            }
            Payload::StartSection { .. } => return Err("It would run before it is used.".into()),
            Payload::MemorySection(s) => {
                for m in s {
                    let m = m.map_err(broken)?;
                    let pages = (MEMORY / 65536) as u64;
                    if m.shared || m.memory64 || m.initial > pages {
                        return Err("It needs too much memory.".into());
                    }
                }
            }
            Payload::FunctionSection(s) if s.count() > 4096 => {
                return Err("It is too large.".into());
            }
            _ => {}
        }
    }
    Ok(())
}

pub struct Guest {
    pub about: About,
    store: Store<StoreLimits>,
    memory: Memory,
    input: usize,
    update: TypedFunc<i32, i64>,
    /// What Kestrel left out of its answers, for whoever is making it.
    pub ignored: BTreeSet<String>,
}

impl Guest {
    pub fn new(about: About, bytes: &[u8]) -> Result<Self> {
        inspect(bytes)?;
        let mut config = Config::default();
        config
            .allow_start_fn(false)
            .consume_fuel(true)
            .compilation_mode(CompilationMode::Eager)
            .enforced_limits(EnforcedLimits::strict())
            .wasm_multi_memory(false)
            .set_max_recursion_depth(128)
            .set_max_stack_height(256 * 1024);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(|e| format!("It can't be used. {e}"))?;
        let known = |name: &str| matches!(name, "kestrel_input_v2" | "kestrel_update_v2");
        let odd =
            |e: &wasmi::ExportType<'_>| matches!(e.ty(), ExternType::Func(_)) && !known(e.name());
        if module.exports().any(|e| odd(&e)) {
            return Err("It was made for another version of Kestrel.".into());
        }
        let limits = StoreLimitsBuilder::new()
            .memory_size(MEMORY)
            .memories(1)
            .tables(1)
            .table_elements(4096)
            .instances(1)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(&engine, limits);
        store.limiter(|limits| limits);
        store.set_fuel(FUEL).map_err(|e| e.to_string())?;
        let instance = Linker::new(&engine)
            .instantiate_and_start(&mut store, &module)
            .map_err(|e| format!("It can't be used. {e}"))?;
        let other = |_| "It was made for another version of Kestrel.".to_string();
        let memory = instance
            .get_memory(&store, "memory")
            .ok_or_else(|| other(()))?;
        let place = instance.get_typed_func::<(), i32>(&store, "kestrel_input_v2");
        let input = place
            .map_err(|_| other(()))?
            .call(&mut store, ())
            .map_err(|_| other(()))? as u32 as usize;
        let update = instance
            .get_typed_func(&store, "kestrel_update_v2")
            .map_err(|_| other(()))?;
        if input + ROOM > memory.data_size(&store) {
            return Err(other(()));
        }
        Ok(Self {
            about,
            store,
            memory,
            input,
            update,
            ignored: BTreeSet::new(),
        })
    }
    /// How much memory it uses, in bytes.
    pub fn memory(&self) -> usize {
        self.memory.data_size(&self.store)
    }

    /// Give it a look at the game, without the parts it didn't ask for.
    pub fn update(&mut self, game: &Game) -> Result<Shown> {
        let mut seen = Game {
            settings: game.settings,
            held: game.held,
            always: game.always,
            pressed: game.pressed,
            ..Default::default()
        };
        for part in &self.about.reads {
            match &**part {
                "keys" => seen.keys = game.keys,
                "player" => seen.player = game.player,
                "items" => seen.items = game.items,
                "world" => seen.world = game.world,
                "server" => seen.server = game.server,
                "fight" => seen.fight = game.fight,
                "aim" => seen.aim = game.aim,
                "frames" => seen.frames = game.frames,
                "card" => seen.card = game.card,
                "places" => seen.places = game.places,
                "news" => seen.news = game.news,
                "wheel" => seen.wheel = game.wheel,
                _ => {}
            }
        }
        let mut bytes = Vec::with_capacity(ROOM);
        seen.put(&mut |b| bytes.extend_from_slice(b));
        bytes.truncate(ROOM);
        let stopped = |e: wasmi::Error| match e.as_trap_code() {
            Some(wasmi::TrapCode::OutOfFuel) => "It took too long.".to_string(),
            _ => "It ran into a mistake of its own.".to_string(),
        };
        self.memory
            .write(&mut self.store, self.input, &bytes)
            .map_err(|_| "It ran into a mistake of its own.")?;
        self.store.set_fuel(FUEL).map_err(|e| e.to_string())?;
        let answer = self
            .update
            .call(&mut self.store, bytes.len() as i32)
            .map_err(stopped)?;
        let (at, length) = ((answer >> 32) as u32 as usize, answer as u32 as usize);
        let data = self.memory.data(&self.store);
        let text = at.checked_add(length).and_then(|end| data.get(at..end));
        let text = text.filter(|t| t.len() <= ROOM);
        let text = text.and_then(|t| std::str::from_utf8(t).ok());
        let mut ignored = std::mem::take(&mut self.ignored);
        let shown = self.understand(text.ok_or("Its answer can't be read.")?, &mut ignored);
        self.ignored = ignored;
        Ok(shown)
    }

    fn understand(&self, text: &str, ignored: &mut BTreeSet<String>) -> Shown {
        let mut shown = Shown::default();
        let mut leave_out = |why: String| {
            if ignored.len() < 8 {
                ignored.insert(why);
            }
        };
        for line in text.lines() {
            let parts: Vec<_> = line.split('\t').collect();
            let num = |s: &str| s.parse::<f32>().ok().filter(|n| n.is_finite());
            let words = |s: &str| {
                let clean = s.chars().filter(|c| !c.is_control());
                clean.take(80).collect::<String>()
            };
            let tint = |at: usize| {
                let tint = parts.get(at)?.parse::<u32>().ok();
                tint.filter(|t| *t <= 0xff_ffff)
            };
            let row = match parts[..] {
                ["row", label, value] | ["row", label, value, _] => Row::Text {
                    label: words(label),
                    value: words(value),
                    tint: tint(3),
                },
                ["key", name, down] | ["key", name, down, _] => Row::Key {
                    name: words(name),
                    down: down == "1",
                    note: parts.get(3).map_or_else(String::new, |n| words(n)),
                },
                ["item", which, left, value] => {
                    let Some((id, kind)) = which.split_once(':') else {
                        continue;
                    };
                    let (Ok(id), Ok(kind), Some(left)) = (id.parse(), kind.parse(), num(left))
                    else {
                        continue;
                    };
                    Row::Item {
                        id,
                        kind,
                        left: left.clamp(0., 1.),
                        value: words(value),
                    }
                }
                ["effect", id, name, value] | ["effect", id, name, value, _] => {
                    let Ok(id) = id.parse() else { continue };
                    Row::Effect {
                        id,
                        name: words(name),
                        value: words(value),
                        tint: tint(4),
                    }
                }
                ["slot", id, kind, count] => {
                    let (Ok(id), Ok(kind), Ok(count)) = (id.parse(), kind.parse(), count.parse())
                    else {
                        continue;
                    };
                    Row::Slot { id, kind, count }
                }
                ["mark", at, kind, name] => {
                    let Some(at) = num(at) else { continue };
                    Row::Mark {
                        at: at.clamp(0., 1.),
                        kind: words(kind),
                        name: words(name),
                    }
                }
                ["bars", all] => {
                    let one = |b: &str| {
                        let high = num(b.trim_end_matches('!'))? / 100.;
                        Some((high.clamp(0., 1.), b.ends_with('!')))
                    };
                    Row::Bars(all.split(',').filter_map(one).take(BARS).collect())
                }
                ["button", name] if !name.is_empty() => Row::Button(words(name)),
                ["set", what, value] => {
                    let known = CHANGES.iter().find(|c| c.0 == what);
                    let asked = self.about.changes.iter().any(|c| c == what);
                    match (known, asked, num(value)) {
                        (Some(c), true, Some(n)) => {
                            shown.changes.insert(c.0, n.clamp(c.1, c.2));
                        }
                        (None, ..) => leave_out(format!(
                            "It sets {}, which no plugin can change.",
                            words(what)
                        )),
                        (_, false, _) => leave_out(format!(
                            "It sets {what}, which its description doesn't name."
                        )),
                        _ => leave_out(format!("It sets {what} to something that isn't a number.")),
                    }
                    continue;
                }
                _ => continue,
            };
            if shown.rows.len() < ROWS {
                shown.rows.push(row);
            } else {
                leave_out(format!("It shows more than {ROWS} lines."));
            }
        }
        shown
    }
}
