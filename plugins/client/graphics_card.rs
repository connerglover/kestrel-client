// SPDX-License-Identifier: GPL-3.0-only
#![no_std]
use kestrel_sdk::live::Fixed;

const SHOW: usize = 0;

kestrel_sdk::plugin!(
    r##"{"id": "graphics_card", "name": "Graphics card", "note": "Its load, heat and memory.", "words": "gpu temperature video vram heat", "group": "HUD", "unit": "%", "reads": ["card"], "settings": [
    {"id": "show", "label": "Show", "kind": "choice", "default": "Load and heat", "choices": ["Load", "Load and heat", "All"]}
]}"##,
    () = (),
    |_, g, out| {
        let c = &g.card;
        if c.name.str().is_empty() {
            return;
        }
        out.row("", c.name.str());
        if c.load >= 0. {
            out.measure(None, "Load", Fixed(c.load.into(), 0), "%");
        }
        if g.choice(SHOW) > 0 && c.heat >= 0. {
            out.measure(None, "Heat", Fixed(c.heat.into(), 0), "°C");
        }
        if g.choice(SHOW) > 1 && c.used >= 0. {
            let (used, whole) = (Fixed(c.used.into(), 1), Fixed(c.whole.into(), 0));
            out.measure(None, "Memory", format_args!("{used} of {whole}"), "GB");
        }
    }
);
