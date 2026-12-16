//! HUD editor chrome. The same geometry drives painting and hit testing.
use crate::paint::Canvas;
use kestrel_styles::Style;

pub struct Ui<'a> {
    pub selected: &'a str,
    pub style: Style,
    pub showing: [bool; 2],
    pub profile: &'a str,
    pub source: &'a str,
    pub error: Option<&'a str>,
    pub code: bool,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Consumed,
    Select(&'static str),
    Toggle(&'static str),
    CycleProfile,
    Set(&'static str, String),
    Reset,
    Undo,
    Redo,
    Preview,
    Save,
    Code(bool),
}

type Color = [u8; 4];
type Rect = [f32; 4];
type Point = [f32; 2];
const SHELL: Color = [19, 23, 28, 246];
const PAPER: Color = [250, 250, 250, 255];
const DIM: Color = [182, 189, 199, 255];
const ACCENT: Color = [255, 165, 103, 255];
const ACTIVE: Color = [255, 165, 103, 30];
const HOVER: Color = [255, 255, 255, 23];
const FIELD: Color = [255, 255, 255, 14];
const DIVIDER: Color = [255, 255, 255, 25];
const INK: Color = [32, 22, 14, 255];

fn contains([x, y, w, h]: Rect, [u, v]: Point) -> bool {
    u >= x && u < x + w && v >= y && v < y + h
}
fn label(c: &mut Canvas, x: f32, y: f32, s: &str, color: Color) {
    c.text([x, y], s, 13., color);
}
fn shell(c: &mut Canvas, r: Rect) {
    let [x, y, w, h] = r;
    for i in 1..=5 {
        let k = i as f32 * 1.8;
        c.rect(
            [x - k, y + 5. - k, w + k * 2., h + k * 2.],
            14. + k,
            [5, 10, 15, 11],
        );
    }
    c.rect(r, 14., SHELL);
}
fn line(c: &mut Canvas, [x, y]: Point, [u, v]: Point, color: Color) {
    let w = (u - x).abs();
    let h = (v - y).abs();
    if w == 0. || h == 0. {
        c.rect(
            [x.min(u) - 0.8, y.min(v) - 0.8, w + 1.6, h + 1.6],
            0.8,
            color,
        );
    } else {
        let steps = w.max(h).ceil() as usize;
        for n in 0..=steps {
            let t = n as f32 / steps as f32;
            c.rect(
                [x + (u - x) * t - 0.9, y + (v - y) * t - 0.9, 1.8, 1.8],
                0.9,
                color,
            );
        }
    }
}
fn icon(c: &mut Canvas, [x, y]: Point, name: &str, color: Color) {
    let mut path = |points: &[(i8, i8)]| {
        for pair in points.windows(2) {
            let p = |(dx, dy): (i8, i8)| [x + dx as f32, y + dy as f32];
            line(c, p(pair[0]), p(pair[1]), color);
        }
    };
    match name {
        "move" => {
            path(&[(-8, 0), (8, 0)]);
            path(&[(0, -8), (0, 8)]);
            path(&[(-2, -6), (0, -8), (2, -6)]);
            path(&[(-2, 6), (0, 8), (2, 6)]);
            path(&[(-6, -2), (-8, 0), (-6, 2)]);
            path(&[(6, -2), (8, 0), (6, 2)]);
        }
        "undo" | "redo" => {
            let s = if name == "undo" { 1 } else { -1 };
            path(&[(-3 * s, -6), (-8 * s, -1), (-3 * s, 4)]);
            path(&[
                (-8 * s, -1),
                (2 * s, -1),
                (5 * s, 0),
                (7 * s, 2),
                (8 * s, 5),
            ]);
        }
        "check" => path(&[(-6, 0), (-2, 4), (7, -5)]),
        "eye" | "off" => {
            path(&[
                (-8, 0),
                (-5, -3),
                (-2, -5),
                (2, -5),
                (5, -3),
                (8, 0),
                (5, 3),
                (2, 5),
                (-2, 5),
                (-5, 3),
                (-8, 0),
            ]);
            if name == "off" {
                path(&[(-7, -7), (7, 7)]);
            } else {
                c.rect([x - 2., y - 2., 4., 4.], 2., color);
            }
        }
        "pin" => {
            path(&[
                (-5, -7),
                (5, -7),
                (3, -5),
                (3, -1),
                (5, 2),
                (-5, 2),
                (-3, -1),
                (-3, -5),
                (-5, -7),
            ]);
            path(&[(0, 2), (0, 7)]);
        }
        "keys" => {
            path(&[(-8, -5), (8, -5), (8, 5), (-8, 5), (-8, -5)]);
            path(&[(-3, 2), (3, 2)]);
            for dx in [-5., -2., 1., 4.] {
                c.rect([x + dx, y - 2., 1.5, 1.5], 0.4, color);
            }
        }
        "text" => {
            path(&[(-5, -3), (-5, -6), (5, -6), (5, -3)]);
            path(&[(0, -6), (0, 6)]);
            path(&[(-3, 6), (3, 6)]);
        }
        "code" => {
            path(&[(-4, -4), (-8, 0), (-4, 4)]);
            path(&[(4, -4), (8, 0), (4, 4)]);
            path(&[(2, -6), (-2, 6)]);
        }
        "reset" => {
            path(&[(-7, -6), (-7, -1), (-2, -1)]);
            path(&[
                (-7, -1),
                (-5, -4),
                (-2, -6),
                (2, -6),
                (5, -4),
                (7, 0),
                (6, 4),
                (3, 6),
                (-2, 6),
                (-5, 4),
            ]);
        }
        "down" => path(&[(-4, -2), (0, 2), (4, -2)]),
        "minus" => path(&[(-3, 0), (3, 0)]),
        "plus" => {
            path(&[(-3, 0), (3, 0)]);
            path(&[(0, -3), (0, 3)]);
        }
        "grip" => {
            for dx in [-2.5, 2.5] {
                for dy in [-5., 0., 5.] {
                    c.rect([x + dx - 1., y + dy - 1., 2., 2.], 1., color);
                }
            }
        }
        "layers" => {
            path(&[(-8, -3), (0, -7), (8, -3), (0, 1), (-8, -3)]);
            path(&[(-8, 1), (0, 5), (8, 1)]);
        }
        "tune" => {
            path(&[(-7, -3), (7, -3)]);
            path(&[(-7, 3), (7, 3)]);
            path(&[(-2, -6), (-2, 0)]);
            path(&[(3, 0), (3, 6)]);
        }
        _ => {}
    }
}

// Scanline fill of the approved falcon silhouette with the eye cut out.
fn mark(c: &mut Canvas, x: f32, y: f32) {
    let shape = [
        (1, 3),
        (27, 9),
        (40, 16),
        (43, 22),
        (33, 20),
        (27, 24),
        (22, 37),
        (9, 23),
        (21, 26),
        (12, 17),
        (24, 20),
        (1, 3),
    ];
    let eye = [(25, 13), (30, 17), (34, 16), (25, 13)];
    for row in 0..32 {
        let mut edges = [0.; 16];
        let mut count = 0;
        let scan = (row as f32 + 0.5) / 0.8;
        for poly in [&shape[..], &eye[..]] {
            for p in poly.windows(2) {
                let (a, b) = (p[0].0 as f32, p[0].1 as f32);
                let (u, v) = (p[1].0 as f32, p[1].1 as f32);
                if (b > scan) != (v > scan) {
                    edges[count] = (a + (u - a) * (scan - b) / (v - b)) * 0.8;
                    count += 1;
                }
            }
        }
        edges[..count].sort_unstable_by(f32::total_cmp);
        for pair in edges[..count].as_chunks::<2>().0 {
            c.rect(
                [x + pair[0], y + row as f32, pair[1] - pair[0], 1.],
                0.,
                ACCENT,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Control {
    Block,
    Arrange,
    Preview,
    Undo,
    Redo,
    Save,
    Reset,
    Profile,
    Choose(&'static str),
    Show(&'static str),
    Code(bool),
    Pin(usize),
    Open(usize),
    Drag(usize),
    Number(&'static str, f32, f32),
    Slide(&'static str),
    Color(&'static str),
    Channel(&'static str, usize),
    Swatch(&'static str, Color),
    Close,
}
#[derive(Clone, Copy)]
struct Hit {
    bounds: Rect,
    action: Control,
}

#[derive(Default)]
pub struct Panels {
    screen: Point,
    positions: [Option<Point>; 2],
    unpinned: [bool; 2],
    peek: Option<usize>,
    front: usize,
    hits: Vec<Hit>,
    cursor: Point,
    down: bool,
    capture: Option<Hit>,
    start: Point,
    picker: Option<&'static str>,
    initialized: bool,
}

fn hex(color: Color) -> String {
    let [r, g, b, a] = color;
    if a == 255 {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
    }
}
fn field_color(ui: &Ui<'_>, key: &str) -> Color {
    if key == "color" {
        ui.style.color
    } else {
        ui.style.background
    }
}

impl Panels {
    pub fn cancel(&mut self) {
        self.down = false;
        self.capture = None;
        self.picker = None;
        self.peek = None;
    }
    fn bounds(&self, i: usize) -> Rect {
        let [w, h] = self.screen;
        let margin = if w > 980. { 24. } else { 12. };
        let width = if w > 980. {
            [244., 286.][i]
        } else {
            [208., 246.][i]
        };
        let height = if i == 0 {
            354.
        } else if h < 590. {
            400.
        } else {
            470.
        };
        let top = if h < 635. { 68. } else { 102. };
        let max_x = (w - width).max(0.);
        let max_y = (h - height - 4.).max(0.);
        let [x, y] =
            self.positions[i].unwrap_or([if i == 0 { margin } else { max_x - margin }, top]);
        [
            x.clamp(0., max_x),
            y.clamp(58f32.min(max_y), max_y),
            width,
            height,
        ]
    }
    fn region(&mut self, bounds: Rect, action: Control) {
        self.hits.push(Hit { bounds, action });
    }
    fn button(&mut self, c: &mut Canvas, r: Rect, action: Control) {
        if contains(r, self.cursor) {
            c.rect(r, 7., HOVER);
        }
        self.region(r, action);
    }
    fn top(&mut self, c: &mut Canvas) {
        let [w, h] = self.screen;
        let wide = w > 980.;
        let margin = if wide { 24. } else { 12. };
        let top = if w > 730. && h > 635. { 20. } else { 8. };
        let cy = top + 23.;
        if w >= 550. {
            mark(c, margin, cy - 16.);
        }
        if w > 730. {
            c.text([margin + 43., cy - 14.], "Kestrel", 22., PAPER);
        }
        if wide {
            c.rect([margin + 132., cy - 9., 1., 18.], 0., [255, 255, 255, 100]);
            c.text([margin + 149., cy - 9.], "HUD editor", 14., PAPER);
        }
        let width = if wide { 242. } else { 190. };
        let x = if w > 730. {
            (w - width) / 2.
        } else if w >= 550. {
            margin + 55.
        } else {
            margin
        };
        shell(c, [x, top, width, 46.]);
        self.region([x, top, width, 46.], Control::Block);
        let edit = width - 118.;
        let r = [x + 5., top + 5., edit, 36.];
        c.rect(r, 8., ACTIVE);
        self.button(c, r, Control::Arrange);
        icon(c, [x + 24., cy], "move", ACCENT);
        label(
            c,
            x + 40.,
            cy - 8.,
            if wide { "Edit layout" } else { "Edit" },
            ACCENT,
        );
        let next = x + edit + 9.;
        self.button(c, [next, top + 5., 104., 36.], Control::Preview);
        icon(c, [next + 18., cy], "eye", PAPER);
        label(c, next + 35., cy - 8., "Preview", PAPER);
        let x = w - margin - 208.;
        shell(c, [x, top, 208., 46.]);
        self.region([x, top, 208., 46.], Control::Block);
        for (i, (action, name)) in [(Control::Undo, "undo"), (Control::Redo, "redo")]
            .into_iter()
            .enumerate()
        {
            let left = x + 5. + i as f32 * 41.;
            self.button(c, [left, top + 5., 40., 36.], action);
            icon(c, [left + 20., cy], name, PAPER);
        }
        c.rect([x + 93., cy - 10., 1., 20.], 0., DIVIDER);
        let done = [x + 103., top + 5., 100., 36.];
        c.rect(done, 8., ACCENT);
        self.button(c, done, Control::Save);
        icon(c, [x + 126., cy], "check", INK);
        c.text([x + 143., cy - 9.], "Done", 14., INK);
    }

    fn panel(&mut self, c: &mut Canvas, i: usize, ui: &Ui<'_>) {
        if self.unpinned[i] && self.peek != Some(i) && !(i == 1 && ui.code) {
            let x = if i == 0 { 0. } else { self.screen[0] - 36. };
            let r = [x, self.screen[1] * 0.42, 36., 46.];
            shell(c, r);
            self.button(c, r, Control::Open(i));
            icon(
                c,
                [x + 18., r[1] + 23.],
                if i == 0 { "layers" } else { "tune" },
                PAPER,
            );
            return;
        }
        let r = self.bounds(i);
        let [x, y, w, _] = r;
        shell(c, r);
        self.region(r, Control::Block);
        self.region([x, y, w, 52.], Control::Drag(i));
        icon(c, [x + 22., y + 26.], "grip", DIM);
        c.text([x + 40., y + 16.], ["Layers", "Appearance"][i], 15., PAPER);
        c.rect([x, y + 52., w, 1.], 0., DIVIDER);
        self.button(c, [x + w - 43., y + 10., 32., 32.], Control::Pin(i));
        icon(
            c,
            [x + w - 27., y + 26.],
            "pin",
            if self.unpinned[i] { DIM } else { ACCENT },
        );
        if i == 0 {
            self.layers(c, r, ui)
        } else {
            self.appearance(c, r, ui)
        }
    }
    fn layers(&mut self, c: &mut Canvas, [x, y, w, _]: Rect, ui: &Ui<'_>) {
        c.text([x + 16., y + 67.], "Profile", 12., DIM);
        let r = [x + 16., y + 93., w - 32., 37.];
        c.rect(r, 8., FIELD);
        self.button(c, r, Control::Profile);
        let chars = ((w - 88.) / 12.) as usize;
        let mut name = ui.profile.chars().take(chars).collect::<String>();
        if ui.profile.len() > name.len() {
            name.push_str("...");
        }
        c.text([x + 27., y + 103.], &name, 14., PAPER);
        icon(c, [x + w - 35., y + 111.], "down", DIM);
        c.rect([x, y + 147., w, 1.], 0., DIVIDER);
        c.text([x + 16., y + 163.], "HUD elements", 12., DIM);
        for (i, (id, title, glyph)) in [
            ("keystrokes", "Keystrokes", "keys"),
            ("fps", "FPS counter", "text"),
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 188. + 46. * i as f32;
            let selected = ui.selected == id;
            let on = ui.showing[1 - i];
            let fg = if !on {
                DIM
            } else if selected {
                [255, 184, 130, 255]
            } else {
                PAPER
            };
            if selected {
                c.rect([x + 10., top, w - 20., 41.], 8., ACTIVE);
            }
            self.button(c, [x + 10., top, w - 60., 41.], Control::Choose(id));
            icon(c, [x + 31., top + 21.], glyph, fg);
            c.text([x + 51., top + 12.], title, 14., fg);
            self.button(c, [x + w - 48., top + 3., 36., 35.], Control::Show(id));
            icon(
                c,
                [x + w - 30., top + 21.],
                if on { "eye" } else { "off" },
                fg,
            );
        }
        c.rect([x, y + 294., w, 1.], 0., DIVIDER);
        self.button(c, [x + 10., y + 305., w - 20., 38.], Control::Reset);
        icon(c, [x + 32., y + 324.], "reset", DIM);
        label(c, x + 51., y + 316., "Reset layout", DIM);
    }
    fn number(&mut self, c: &mut Canvas, x: f32, y: f32, key: &'static str, value: f32) {
        c.rect([x, y, 86., 30.], 6., FIELD);
        for (off, name, step) in [(0., "minus", -1.), (64., "plus", 1.)] {
            self.button(c, [x + off, y, 22., 30.], Control::Number(key, value, step));
            icon(c, [x + off + 11., y + 15.], name, DIM);
        }
        self.button(c, [x + 22., y, 42., 30.], Control::Number(key, value, 0.));
        let n = format!("{value:.0}");
        let size = if n.len() > 5 { 9. } else { 12. };
        c.text(
            [x + 43. - size * 0.31 * n.len() as f32, y + 7.],
            &n,
            size,
            PAPER,
        );
    }
    fn track(&mut self, c: &mut Canvas, [x, y, w, _]: Rect, action: Control, t: f32) {
        let t = t.clamp(0., 1.);
        c.rect([x, y - 2., w, 4.], 2., [96, 101, 109, 255]);
        if t > 0. {
            c.rect([x, y - 2., w * t, 4.], 2., ACCENT);
        }
        let hit = [x, y - 12., w, 24.];
        let radius = if contains(hit, self.cursor) { 8. } else { 6.5 };
        c.rect(
            [x + w * t - radius, y - radius, radius * 2., radius * 2.],
            radius,
            ACCENT,
        );
        self.region(hit, action);
    }
    fn appearance(&mut self, c: &mut Canvas, [x, y, w, h]: Rect, ui: &Ui<'_>) {
        let l = x + 16.;
        let r = x + w - 16.;
        let width = r - l;
        let half = width / 2.;
        c.rect([l, y + 65., width, 37.], 9., [8, 11, 14, 140]);
        for (i, name) in ["Visual", "KSS"].iter().enumerate() {
            let active = ui.code == (i == 1);
            let left = l + 3. + half * i as f32;
            let b = [left, y + 68., half - 6., 31.];
            if active {
                c.rect(b, 7., HOVER);
            }
            self.button(c, b, Control::Code(i == 1));
            let fg = if active { PAPER } else { DIM };
            let mid = left + half / 2. - 3.;
            if i == 1 {
                icon(c, [mid - 19., y + 84.], "code", fg);
            }
            label(c, mid - if i == 1 { 3. } else { 19. }, y + 75., name, fg);
        }
        let start = y + 114.;
        if ui.code {
            self.source(c, [l, start, width, h - 122.], ui);
            return;
        }
        if let Some(key) = self.picker {
            self.colors(c, [l, start, width, h - 122.], key, field_color(ui, key));
            return;
        }
        let style = ui.style;
        let spacing = (h - 124.) / 346.;
        let row = |dy: f32| start + dy * spacing;
        c.text(
            [l, row(1.)],
            if ui.selected == "fps" {
                "FPS counter"
            } else {
                "Keystrokes"
            },
            12.,
            DIM,
        );
        for (left, key, title, v) in [(l, "x", "X", style.x), (r - 104., "y", "Y", style.y)] {
            label(c, left, row(30.) + 6., title, DIM);
            self.number(c, left + 18., row(30.), key, v);
        }
        for (name, key, value, at, t) in [
            (
                "Scale",
                "scale",
                style.scale,
                85.,
                (style.scale - 0.6) / 1.2,
            ),
            ("Opacity", "opacity", style.opacity, 253., style.opacity),
        ] {
            label(c, l, row(at), name, PAPER);
            let display = format!("{:.0}%", value * 100.);
            c.rect([r - 54., row(at) - 5., 54., 26.], 6., FIELD);
            c.text([r - 45., row(at)], &display, 12., PAPER);
            self.track(c, [l, row(at + 33.), width, 0.], Control::Slide(key), t);
        }
        c.rect([x, row(142.), w, 1.], 0., DIVIDER);
        for (name, key, at) in [("Text", "color", 166.), ("Background", "background", 209.)] {
            let color = field_color(ui, key);
            let mut display = color;
            display[3] = 255;
            label(c, l, row(at), name, PAPER);
            self.button(c, [r - 112., row(at) - 8., 116., 32.], Control::Color(key));
            c.text([r - 100., row(at)], &hex(display), 12., DIM);
            c.rect([r - 25., row(at) - 5., 25., 25.], 5., [255, 255, 255, 64]);
            c.rect([r - 24., row(at) - 4., 23., 23.], 4., display);
        }
        label(c, l, row(322.), "Corner radius", PAPER);
        self.number(
            c,
            r - 108.,
            row(322.) - 7.,
            "border-radius",
            style.border_radius,
        );
        label(c, r - 16., row(322.), "px", DIM);
    }
    fn colors(&mut self, c: &mut Canvas, [x, y, w, h]: Rect, key: &'static str, color: Color) {
        label(
            c,
            x,
            y + 6.,
            if key == "color" { "Text" } else { "Background" },
            PAPER,
        );
        let r = [x + w - 59., y, 59., 29.];
        c.rect(r, 6., ACTIVE);
        self.button(c, r, Control::Close);
        label(c, r[0] + 11., y + 6., "Back", ACCENT);
        let mut sample = color;
        sample[3] = 255;
        c.rect([x, y + 41., 45., 31.], 6., sample);
        label(c, x + 55., y + 48., &hex(color), PAPER);
        let gap = (h - 137.) / 4.;
        for (i, name) in ["R", "G", "B", "A"].iter().enumerate() {
            let top = y + 93. + gap * i as f32;
            label(c, x, top - 8., name, DIM);
            self.track(
                c,
                [x + 25., top, w - 64., 0.],
                Control::Channel(key, i),
                f32::from(color[i]) / 255.,
            );
            label(c, x + w - 28., top - 8., &color[i].to_string(), PAPER);
        }
        let palette = [
            [255, 255, 255, 255],
            [21, 25, 32, 255],
            ACCENT,
            [255, 120, 128, 255],
            [158, 203, 255, 255],
            [124, 226, 189, 255],
            [196, 168, 255, 255],
        ];
        let stride = w / palette.len() as f32;
        for (i, pick) in palette.into_iter().enumerate() {
            let b = [x + stride * i as f32, y + h - 38., stride - 5., 27.];
            c.rect(b, 6., pick);
            self.button(c, b, Control::Swatch(key, pick));
        }
    }
    fn source(&self, c: &mut Canvas, [x, y, w, h]: Rect, ui: &Ui<'_>) {
        let footer_height = if ui.error.is_some() { 76. } else { 37. };
        let rows = ((h - footer_height - 21.) / 19.) as usize;
        let cols = ((w - 20.) / 11.) as usize;
        c.rect([x, y, w, rows as f32 * 19. + 16.], 8., [16, 20, 25, 255]);
        // Read only a tail window. The integration editor appends at the end.
        let len = ui.source.len();
        let from = ui.source.ceil_char_boundary(len.saturating_sub(4096));
        let lines: Vec<_> = ui.source[from..].rsplit('\n').take(rows).collect();
        let mut caret = [x + 8., y + 8.];
        for (i, line) in lines.iter().rev().enumerate() {
            let line = line.trim_end_matches('\r');
            let offset = line
                .char_indices()
                .rev()
                .nth(cols - 1)
                .map_or(0, |(pos, _)| pos);
            let top = y + 8. + 19. * i as f32;
            let mut left = x + 8.;
            if offset > 0 {
                left += c.text([left, top], "...", 12., DIM);
            }
            let width =
                c.text([left, top], &line[offset..], 12., [255, 204, 172, 255]) + left - x - 8.;
            caret = [(x + 9. + width).min(x + w - 5.), top];
        }
        c.rect([caret[0], caret[1], 1.5, 15.], 0., ACCENT);
        let footer = y + h - footer_height;
        if let Some(msg) = ui.error {
            let mut rest = msg;
            for row in 0..3 {
                if rest.is_empty() {
                    break;
                }
                let cap = rest
                    .char_indices()
                    .nth(cols + 2)
                    .map_or(rest.len(), |(i, _)| i);
                let split = if cap < rest.len() {
                    rest[..cap].rfind(' ').filter(|i| *i > 0).unwrap_or(cap)
                } else {
                    cap
                };
                c.text(
                    [x, footer + row as f32 * 17.],
                    &rest[..split],
                    12.,
                    [255, 149, 141, 255],
                );
                rest = rest[split..].trim_start();
            }
            c.text([x, footer + 55.], "Esc to discard changes", 12., DIM);
        } else {
            c.text([x, footer], "Edit at end of source", 12., DIM);
            c.text([x, footer + 18.], "Ctrl+A to replace all", 12., DIM);
        }
    }

    pub fn draw(&mut self, c: &mut Canvas, ui: &Ui<'_>) {
        self.screen = [c.width, c.height];
        if !self.initialized {
            self.unpinned = [c.width < 730.; 2];
            self.initialized = true;
        }
        self.hits.clear();
        if self.screen[1] >= 540. && (self.screen[0] > 980. || self.screen[1] > 645.) {
            let w = 376.;
            let x = (self.screen[0] - w) / 2.;
            let y = self.screen[1] - 66.;
            let box_rect = [x, y, w, 44.];
            shell(c, box_rect);
            self.region(box_rect, Control::Block);
            c.text([x + 16., y + 14.], "Drag to position", 12., PAPER);
            c.rect([x + 120., y + 13., 1., 17.], 0., DIVIDER);
            for (offset, width, key, title) in [
                (133., 52., "Arrows", "Nudge"),
                (242., 67., "Right Shift", "Preview"),
            ] {
                c.rect([x + offset, y + 10., width, 24.], 5., HOVER);
                c.text([x + offset + 6., y + 14.], key, 11., PAPER);
                c.text([x + offset + width + 7., y + 14.], title, 12., PAPER);
            }
        }
        for i in [1 - self.front, self.front] {
            self.panel(c, i, ui);
        }
        self.top(c);
    }

    fn edit_value(&self, hit: Hit, pos: Point, ui: &Ui<'_>) -> Command {
        let t = ((pos[0] - hit.bounds[0]) / hit.bounds[2]).clamp(0., 1.);
        match hit.action {
            Control::Slide("scale") => {
                Command::Set("scale", format!("{:.2}", (12. + (24. * t).round()) / 20.))
            }
            Control::Slide("opacity") => Command::Set("opacity", format!("{t:.2}")),
            Control::Number(key, v, step) => {
                let offset = if step == 0. {
                    (pos[0] - self.start[0]).round()
                } else {
                    step
                };
                let limit = match key {
                    "x" => self.screen[0],
                    "y" => self.screen[1],
                    _ => 32.,
                };
                Command::Set(key, format!("{:.0}px", (v + offset).clamp(0., limit)))
            }
            Control::Channel(key, i) => {
                let mut color = field_color(ui, key);
                color[i] = (255. * t).round() as u8;
                Command::Set(key, hex(color))
            }
            _ => Command::Consumed,
        }
    }

    pub fn pointer(&mut self, pos: Point, down: bool, ui: &Ui<'_>) -> Option<Command> {
        self.cursor = pos;
        let pressed = !self.down && down;
        self.down = down;
        if let Some(hit) = self.capture {
            if !down {
                self.capture = None;
                return Some(Command::Consumed);
            }
            return Some(match hit.action {
                Control::Drag(i) => {
                    self.positions[i] = Some([pos[0] - self.start[0], pos[1] - self.start[1]]);
                    Command::Consumed
                }
                Control::Slide(_) | Control::Channel(..) | Control::Number(_, _, 0.) => {
                    self.edit_value(hit, pos, ui)
                }
                _ => Command::Consumed,
            });
        }
        if down && !pressed {
            return None;
        }
        let hit = self
            .hits
            .iter()
            .rev()
            .copied()
            .find(|hit| contains(hit.bounds, pos));
        if let Some(i) = self.peek {
            let [x, y, w, h] = self.bounds(i);
            if !contains([x - 18., y - 4., w + 36., h + 8.], pos) {
                self.peek = None;
                if i == 1 {
                    self.picker = None;
                }
            }
        }
        let hit = hit?;
        if let Control::Open(i) = hit.action {
            // Reveal on the tab's edge so moving into an unpinned panel
            // never requires crossing a dead zone after dragging it elsewhere.
            let [_, _, w, h] = self.bounds(i);
            self.positions[i] = Some([
                if i == 0 { 0. } else { self.screen[0] - w },
                pos[1] - h * 0.45,
            ]);
            self.front = i;
            self.peek = Some(i);
            return Some(Command::Consumed);
        }
        if !pressed {
            return Some(Command::Consumed);
        }
        self.capture = Some(hit);
        self.start = pos;
        if ui.error.is_some()
            && ui.code
            && !matches!(hit.action, Control::Drag(_) | Control::Pin(_))
        {
            return Some(Command::Consumed);
        }
        Some(match hit.action {
            Control::Block | Control::Open(_) => Command::Consumed,
            Control::Arrange | Control::Reset => {
                self.positions = [None; 2];
                self.unpinned = [false; 2];
                self.picker = None;
                self.peek = None;
                if hit.action == Control::Reset {
                    Command::Reset
                } else {
                    Command::Consumed
                }
            }
            Control::Preview => Command::Preview,
            Control::Undo => Command::Undo,
            Control::Redo => Command::Redo,
            Control::Save => Command::Save,
            Control::Profile => {
                self.picker = None;
                Command::CycleProfile
            }
            Control::Choose(id) => {
                self.picker = None;
                Command::Select(id)
            }
            Control::Show(id) => Command::Toggle(id),
            Control::Code(code) => {
                self.picker = None;
                Command::Code(code)
            }
            Control::Pin(i) => {
                self.unpinned[i] = !self.unpinned[i];
                self.peek = None;
                if i == 1 {
                    self.picker = None;
                }
                Command::Consumed
            }
            Control::Drag(i) => {
                self.front = i;
                self.start = [pos[0] - hit.bounds[0], pos[1] - hit.bounds[1]];
                Command::Consumed
            }
            Control::Number(_, _, 0.) => Command::Consumed,
            Control::Number(..) | Control::Slide(_) | Control::Channel(..) => {
                self.edit_value(hit, pos, ui)
            }
            Control::Color(key) => {
                self.picker = Some(key);
                Command::Consumed
            }
            Control::Close => {
                self.picker = None;
                Command::Consumed
            }
            Control::Swatch(key, mut color) => {
                color[3] = field_color(ui, key)[3];
                Command::Set(key, hex(color))
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui() -> Ui<'static> {
        Ui {
            selected: "fps",
            style: Style::default(),
            showing: [true, true],
            profile: "Competitive",
            source: "#fps { y: 0; }",
            error: None,
            code: false,
        }
    }
    fn render(p: &mut Panels, u: &Ui<'_>, w: u32, h: u32) {
        let mut c = Canvas::new();
        c.reset(w, h);
        p.draw(&mut c, u);
    }
    fn point(p: &Panels, action: Control) -> Point {
        let [x, y, w, h] = p.hits.iter().find(|h| h.action == action).unwrap().bounds;
        [x + w / 2., y + h / 2.]
    }
    fn click(p: &mut Panels, u: &Ui<'_>, action: Control) -> Option<Command> {
        let pos = point(p, action);
        let result = p.pointer(pos, true, u);
        p.pointer(pos, false, u);
        result
    }

    #[test]
    fn selects_toggles_and_resets_without_click_through() {
        let mut p = Panels::default();
        let u = ui();
        render(&mut p, &u, 1280, 800);
        assert_eq!(p.pointer([600., 350.], true, &u), None);
        assert_eq!(p.pointer(point(&p, Control::Undo), true, &u), None);
        p.pointer([600., 350.], false, &u);
        assert_eq!(
            click(&mut p, &u, Control::Choose("keystrokes")),
            Some(Command::Select("keystrokes"))
        );
        assert_eq!(
            click(&mut p, &u, Control::Show("fps")),
            Some(Command::Toggle("fps"))
        );
        assert_eq!(
            click(&mut p, &u, Control::Profile),
            Some(Command::CycleProfile)
        );
        assert_eq!(click(&mut p, &u, Control::Reset), Some(Command::Reset));
        assert_eq!(
            click(&mut p, &u, Control::Code(true)),
            Some(Command::Code(true))
        );
        assert_eq!(click(&mut p, &u, Control::Preview), Some(Command::Preview));
        assert_eq!(click(&mut p, &u, Control::Save), Some(Command::Save));
    }

    #[test]
    fn drag_clamps_after_resize_and_unpin_has_a_route_back() {
        let mut p = Panels::default();
        let u = ui();
        render(&mut p, &u, 1280, 800);
        assert_eq!(
            p.pointer(point(&p, Control::Drag(0)), true, &u),
            Some(Command::Consumed)
        );
        p.pointer([1650., 1500.], true, &u);
        p.pointer([1650., 1500.], false, &u);
        render(&mut p, &u, 720, 480);
        let [x, y, w, h] = p.bounds(0);
        assert!(x + w <= 720. && y + h <= 480.);
        click(&mut p, &u, Control::Pin(0));
        render(&mut p, &u, 720, 480);
        p.pointer(point(&p, Control::Open(0)), false, &u);
        render(&mut p, &u, 720, 480);
        assert_eq!(p.peek, Some(0));
        assert_eq!(
            click(&mut p, &u, Control::Profile),
            Some(Command::CycleProfile)
        );
        p.pointer([400., 200.], false, &u);
        assert!(p.peek.is_none());
    }

    #[test]
    fn slider_captures_until_release_and_color_preserves_alpha() {
        let mut p = Panels::default();
        let u = ui();
        render(&mut p, &u, 900, 600);
        assert_eq!(
            p.pointer(point(&p, Control::Slide("scale")), true, &u),
            Some(Command::Set("scale", "1.20".into()))
        );
        assert_eq!(
            p.pointer([0., 300.], true, &u),
            Some(Command::Set("scale", "0.60".into()))
        );
        p.pointer([0., 300.], false, &u);
        assert_eq!(p.pointer([0., 300.], false, &u), None);
        click(&mut p, &u, Control::Color("background"));
        render(&mut p, &u, 900, 600);
        assert_eq!(
            click(&mut p, &u, Control::Swatch("background", ACCENT)),
            Some(Command::Set("background", "#FFA567EE".into()))
        );
        p.cancel();
        assert!(p.picker.is_none());
    }

    #[test]
    fn invalid_code_blocks_profile_change_and_save() {
        let mut p = Panels::default();
        let source = "é🍊".repeat(10000);
        let u = Ui {
            code: true,
            source: &source,
            error: Some("Check value"),
            ..ui()
        };
        render(&mut p, &u, 900, 580);
        for action in [Control::Save, Control::Profile, Control::Code(false)] {
            assert_eq!(click(&mut p, &u, action), Some(Command::Consumed));
        }
    }
}
