//! Shaping, measuring and caching text.
use cosmic_text::{
    Align, Attrs, Buffer, Color, Cursor, Ellipsize, EllipsizeHeightLimit, Family, FontSystem,
    Metrics, Shaping, Style as Slant, Weight, Wrap, fontdb,
};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Style {
    pub text: Rc<str>,
    pub family: Rc<str>,
    pub size: u32,
    pub line: u32,
    pub weight: u16,
    pub spacing: i32,
    pub wrap: bool,
    pub align: u8,
    /// Pieces of the text with a look of their own, one after the other.
    pub runs: Rc<[Run]>,
    /// The font of the names among them, a third larger than the rest.
    pub names: Rc<str>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Run {
    /// The byte after its last letter.
    pub end: usize,
    pub color: Option<[u8; 4]>,
    pub bold: bool,
    pub struck: bool,
    pub under: bool,
    pub slanted: bool,
    pub name: bool,
}
impl Style {
    /// Each run with where it starts.
    pub fn pieces(&self) -> impl Iterator<Item = (usize, &Run)> {
        let starts = std::iter::once(0).chain(self.runs.iter().map(|r| r.end));
        starts.zip(self.runs.iter())
    }
}

pub struct Shaped {
    pub buffer: Buffer,
    pub size: [f32; 2],
}

pub struct Texts {
    pub fonts: FontSystem,
    pub family: Rc<str>,
    /// Fonts from outside the theme, whose letters are made of pixels.
    pub offered: Vec<Rc<str>>,
    cache: HashMap<(Style, Option<u32>), (Rc<Shaped>, u64)>,
    frame: u64,
}

impl Texts {
    pub fn new(files: &[Vec<u8>]) -> Self {
        let mut fonts = FontSystem::new();
        let db = fonts.db_mut();
        db.set_sans_serif_family(if cfg!(windows) {
            "Segoe UI"
        } else if cfg!(target_os = "macos") {
            "Helvetica Neue"
        } else {
            "DejaVu Sans"
        });
        let mut family: Rc<str> = "".into();
        for file in files {
            let source = fontdb::Source::Binary(std::sync::Arc::new(file.clone()));
            for id in db.load_font_source(source) {
                if family.is_empty()
                    && let Some(name) = db.face(id).and_then(|f| f.families.first())
                {
                    family = name.0.as_str().into();
                }
            }
        }
        Self {
            fonts,
            family,
            offered: Vec::new(),
            cache: HashMap::new(),
            frame: 0,
        }
    }

    /// The names of all fonts that letters could use, without the sideways ones.
    pub fn families(&self) -> Vec<String> {
        let all = self.fonts.db().faces().filter_map(|f| f.families.first());
        let all: std::collections::BTreeSet<_> = all.map(|n| n.0.clone()).collect();
        all.into_iter()
            .filter(|n| !n.starts_with(['@', '.']))
            .collect()
    }

    /// Take in a font from outside the theme, instead of one with this name.
    pub fn offer(&mut self, family: &str, files: &[Vec<u8>]) {
        let db = self.fonts.db_mut();
        let same = |f: &&fontdb::FaceInfo| f.families.iter().any(|n| n.0 == family);
        let old: Vec<_> = db.faces().filter(same).map(|f| f.id).collect();
        old.into_iter().for_each(|id| db.remove_face(id));
        for file in files {
            let source = fontdb::Source::Binary(std::sync::Arc::new(file.clone()));
            db.load_font_source(source);
        }
        self.offered.push(family.into());
        self.cache.clear();
    }

    /// Drop text that has not been drawn for a while.
    pub fn next_frame(&mut self) {
        self.frame += 1;
        let frame = self.frame;
        if frame.is_multiple_of(120) {
            self.cache.retain(|_, (_, used)| frame - *used < 120);
        }
    }

    pub fn shape(&mut self, style: &Style, width: Option<f32>) -> Rc<Shaped> {
        // Whole pixels are enough to choose line breaks and keep the cache small.
        let key = (style.clone(), width.map(|w| w.ceil().max(1.) as u32));
        if let Some((shaped, used)) = self.cache.get_mut(&key) {
            *used = self.frame;
            return shaped.clone();
        }
        let size = f32::from_bits(style.size).clamp(1., 512.);
        let line = f32::from_bits(style.line).clamp(1., 1024.);
        let mut buffer = Buffer::new_empty(Metrics::new(size, line));
        if style.wrap {
            buffer.set_wrap(Wrap::WordOrGlyph);
        } else {
            buffer.set_wrap(Wrap::None);
            buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
        }
        buffer.set_size(key.1.map(|w| w as f32), None);
        let family = if style.family.is_empty() {
            Family::SansSerif
        } else {
            Family::Name(&style.family)
        };
        let mut attrs = Attrs::new().family(family).weight(Weight(style.weight));
        if style.spacing != 0 {
            attrs = attrs.letter_spacing(style.spacing as f32 / 1000.);
        }
        let align = match style.align {
            1 => Some(Align::Center),
            2 => Some(Align::Right),
            _ => None,
        };
        if style.runs.is_empty() {
            buffer.set_text(&style.text, &attrs, Shaping::Advanced, align);
        } else {
            let runs = style.pieces().map(|(start, run)| {
                let mut look = attrs.clone();
                if let Some([r, g, b, a]) = run.color {
                    look = look.color(Color::rgba(r, g, b, a));
                }
                if run.slanted {
                    look = look.style(Slant::Italic);
                }
                if run.bold {
                    look = look.weight(Weight(style.weight.max(760)));
                }
                if run.name && !style.names.is_empty() {
                    let family = Family::Name(&style.names);
                    look = look.family(family).weight(Weight(400));
                    look = look.metrics(Metrics::new(size * 4. / 3., line));
                }
                (&style.text[start..run.end], look)
            });
            buffer.set_rich_text(runs, &attrs, Shaping::Advanced, align);
        }
        buffer.shape_until_scroll(&mut self.fonts, false);
        let (mut w, mut h) = (0_f32, 0_f32);
        for run in buffer.layout_runs() {
            w = w.max(run.line_w);
            h = h.max(run.line_top + run.line_height);
        }
        let shaped = Rc::new(Shaped {
            buffer,
            size: [w, h.max(line)],
        });
        self.cache.insert(key, (shaped.clone(), self.frame));
        shaped
    }
}

impl Shaped {
    /// Horizontal position of a byte offset in single-line text.
    pub fn caret(&self, index: usize) -> f32 {
        self.buffer
            .cursor_position(&Cursor::new(0, index))
            .map_or(0., |p| p.0)
    }
    pub fn index_at(&self, x: f32) -> usize {
        self.buffer.hit(x, 1.).map_or(0, |c| c.index)
    }

    /// The left end and the top of a byte offset in text with several lines.
    pub fn place(&self, text: &str, index: usize) -> [f32; 2] {
        let before = &text[..index];
        let line = before.matches('\n').count();
        let start = before.rfind('\n').map_or(0, |i| i + 1);
        self.buffer
            .cursor_position(&Cursor::new(line, index - start))
            .map_or([0.; 2], |p| [p.0, p.1])
    }
    /// The byte offset nearest to a point in text with several lines.
    pub fn index_near(&self, text: &str, at: [f32; 2]) -> usize {
        let y = at[1].clamp(1., (self.size[1] - 1.).max(1.));
        let Some(cursor) = self.buffer.hit(at[0].max(0.), y) else {
            return text.len();
        };
        let start: usize = text
            .split('\n')
            .take(cursor.line)
            .map(|l| l.len() + 1)
            .sum();
        text.floor_char_boundary((start + cursor.index).min(text.len()))
    }
    /// What a selection covers, one area for each line on screen: x, y, width.
    pub fn covered(&self, text: &str, from: usize, to: usize) -> Vec<[f32; 3]> {
        if from >= to {
            return Vec::new();
        }
        let cursor = |index: usize| {
            let before = &text[..index];
            let start = before.rfind('\n').map_or(0, |i| i + 1);
            Cursor::new(before.matches('\n').count(), index - start)
        };
        let (from, to) = (cursor(from), cursor(to));
        let runs = self.buffer.layout_runs();
        runs.flat_map(|run| {
            let top = run.line_top;
            let found: Vec<_> = run.highlight(from, to).collect();
            found.into_iter().map(move |(x, w)| [x, top, w])
        })
        .collect()
    }
}
