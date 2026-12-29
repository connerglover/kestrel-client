//! One plugin, ready to run in its sandbox.
use crate::{
    About, Result,
    about::CHANGES,
    live::{BAD, Game, LONG, ROOM, SHORT, Wire},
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
const COLUMNS: usize = 6;
const LETTERS: usize = 120;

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

/// How much of the game fits into a plugin.
fn room(about: &About) -> usize {
    if about.reads.iter().any(|r| LONG.contains(&&**r)) {
        ROOM
    } else {
        SHORT
    }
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
        if input + room(&about) > memory.data_size(&store) {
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
                "items" => {
                    (seen.items, seen.extra, seen.got) = (game.items, game.extra, game.got);
                }
                "world" => (seen.world, seen.land) = (game.world, game.land),
                "server" => seen.server = game.server,
                "fight" => seen.fight = game.fight,
                "aim" => (seen.aim, seen.act) = (game.aim, game.act),
                "frames" => seen.frames = game.frames,
                "card" => seen.card = game.card,
                "places" => seen.places = game.places,
                "news" => seen.news = game.news,
                "wheel" => seen.wheel = game.wheel,
                "sounds" => seen.heard = game.heard,
                "block" => seen.block = game.block,
                "creatures" => seen.around = game.around,
                "duel" => seen.duel = game.duel,
                "sky" => seen.sky = game.sky,
                _ => {}
            }
        }
        let room = room(&self.about);
        let mut bytes = Vec::with_capacity(ROOM);
        seen.put(&mut |b| bytes.extend_from_slice(b));
        bytes.truncate(room);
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
        // Where the lines go: the HUD, the widget or the plugin's own screen.
        let mut part = 0;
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
                clean.take(LETTERS).collect::<String>()
            };
            let tint = |at: usize| {
                let tint = parts.get(at)?.parse::<i32>().ok();
                tint.filter(|t| (BAD..=0xff_ffff).contains(t))
            };
            let bars = |all: &str| {
                let one = |b: &str| {
                    let high = num(b.trim_end_matches('!'))? / 100.;
                    Some((high.clamp(0., 1.), b.ends_with('!')))
                };
                all.split(',').filter_map(one).take(BARS).collect()
            };
            let row = match parts[..] {
                ["row", label, value] | ["row", label, value, _] | ["row", label, value, _, _] => {
                    Row::Text {
                        label: words(label),
                        value: words(value),
                        unit: parts.get(4).map_or_else(String::new, |n| words(n)),
                        tint: tint(3),
                    }
                }
                ["key", name, down] | ["key", name, down, _] => Row::Key {
                    name: words(name),
                    down: down == "1",
                    note: parts.get(3).map_or_else(String::new, |n| words(n)),
                },
                ["item", which, left, value] | ["item", which, left, value, _] => {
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
                        unit: parts.get(4).map_or_else(String::new, |n| words(n)),
                        tint: None,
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
                ["bars", all] => Row::Bars(bars(all)),
                ["chart", name, all] => Row::Chart(words(name), bars(all)),
                ["button" | "main", name] | ["button", name, _, _] if !name.is_empty() => {
                    Row::Button {
                        name: words(name),
                        main: parts[0] == "main",
                        ask: parts.get(3).map(|text| (words(parts[2]), words(text))),
                    }
                }
                ["tab", name, on] if !name.is_empty() => Row::Tab {
                    name: words(name),
                    on: on == "1",
                },
                [what @ ("head" | "line"), _, ref all @ ..] if !all.is_empty() => Row::Cells {
                    head: what == "head",
                    all: all.iter().take(COLUMNS).map(|c| words(c)).collect(),
                    tint: tint(1),
                },
                ["check", id, name, on] => {
                    let Ok(id) = id.parse() else { continue };
                    Row::Check {
                        id,
                        name: words(name),
                        on: on == "1",
                    }
                }
                ["field", hint, button] if !button.is_empty() => Row::Field {
                    hint: words(hint),
                    button: words(button),
                },
                ["huge", text] => Row::Huge(words(text)),
                ["note", text] => Row::Note(words(text)),
                ["nothing", text] => Row::Nothing(words(text)),
                ["widget"] => {
                    part = 1;
                    continue;
                }
                ["screen"] => {
                    part = 2;
                    continue;
                }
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
            let rows = match part {
                0 => &mut shown.rows,
                1 => &mut shown.widget,
                _ => &mut shown.screen,
            };
            if rows.len() < ROWS {
                rows.push(row);
            } else {
                leave_out(format!("It shows more than {ROWS} lines."));
            }
        }
        shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_to_the_hud_the_widget_and_the_screen() {
        let text = r#"(module (memory (export "memory") 1 4)
            (func (export "kestrel_input_v2") (result i32) i32.const 0)
            (func (export "kestrel_update_v2") (param i32) (result i64) i64.const 0))"#;
        let about = r#"{"id":"a","name":"A","note":"A test","group":"HUD"}"#;
        let about = serde_json::from_str(about).unwrap();
        let guest = Guest::new(about, &wat::parse_str(text).unwrap()).unwrap();
        let mut out = crate::live::Out::new();
        out.row_in(Some(BAD), "Deaths", 5);
        out.row_in(Some(-4), "Odd", 1);
        out.widget();
        out.huge("0:12.4");
        out.screen();
        out.tab("Laps", true);
        out.head(&[&"Lap", &"Time"]);
        out.line(Some(0xff8000), &[&1, &"0:28.1"]);
        out.check(7, "Beds", false);
        out.field("What to do", "Add");
        out.main_button("Start");
        out.careful_button("Clear", "Clear it?", "All laps go.");
        out.chart("Hits", [(0.5, true)].into_iter());
        let mut ignored = BTreeSet::new();
        let text = std::str::from_utf8(out.bytes()).unwrap();
        let shown = guest.understand(text, &mut ignored);
        let tints = shown.rows.iter().map(|r| match r {
            Row::Text { tint, .. } => *tint,
            _ => panic!("{r:?}"),
        });
        assert_eq!(tints.collect::<Vec<_>>(), [Some(BAD), None]);
        assert_eq!(shown.widget, [Row::Huge("0:12.4".into())]);
        let s = |text: &str| text.to_string();
        let button = |name: &str, main, ask| Row::Button {
            name: s(name),
            main,
            ask,
        };
        let screen = [
            Row::Tab {
                name: s("Laps"),
                on: true,
            },
            Row::Cells {
                head: true,
                all: vec![s("Lap"), s("Time")],
                tint: None,
            },
            Row::Cells {
                head: false,
                all: vec![s("1"), s("0:28.1")],
                tint: Some(0xff8000),
            },
            Row::Check {
                id: 7,
                name: s("Beds"),
                on: false,
            },
            Row::Field {
                hint: s("What to do"),
                button: s("Add"),
            },
            button("Start", true, None),
            button("Clear", false, Some((s("Clear it?"), s("All laps go.")))),
            Row::Chart(s("Hits"), vec![(0.5, true)]),
        ];
        assert_eq!(shown.screen, screen);
        assert!(ignored.is_empty());
    }
}
