//! Stage 1 KSS: ID and universal selectors, pressed states, typed HUD properties
//! with custom properties and reversible changes. Unsupported syntax produces
//! a diagnostic rather than silently changing how a theme appears.
//!
//! Declare shared values with `* { --ink: #abc; --step: 4px; }`. Use
//! `color: var(--ink, #fff);` or `padding: calc(2 * var(--step));`.
//! Names are case sensitive. The normal cascade applies at each element,
//! including the pressed state. Only missing names use a fallback. A cycle
//! (even in a fallback) or a type mismatch rejects the whole revision.
//!
//! A background is a hex color or a two-stop gradient. Corner radii take one
//! to four lengths clockwise from the top left, repeating opposite corners.
//! Use `none` to clear a border or shadow. Shadow blur defaults to zero and
//! accepts up to 16 logical pixels. Check physical limits after device scaling.
//!
//! ```
//! use kestrel_styles::Editor;
//! let mut theme = Editor::new("
//!     #panel {
//!         background: linear-gradient(90deg, #286, #101820cc);
//!         border: 1px solid #fff6;
//!         border-radius: 8px 2px;
//!         box-shadow: -2px 4px 6px #0008;
//!     }
//! ")?;
//! theme.set("panel", true, "box-shadow", "none")?;
//! assert!(theme.style("panel", false).shadow.is_some());
//! assert!(theme.style("panel", true).shadow.is_none());
//! # Ok::<(), kestrel_styles::Diagnostic>(())
//! ```
#![forbid(unsafe_code)]

mod editor;
mod parser;
mod snapshot;

pub use editor::Editor;
use std::{collections::BTreeMap, fmt, ops::Range};

pub const MAX_SOURCE_BYTES: usize = 256 * 1024;
pub const MAX_RULES: usize = 4096;
pub const MAX_DECLARATIONS: usize = 16384;

/// Ordered by host authority, never specified by a stylesheet itself.
/// The caller must restrict each layer to its owner's presentation subtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Framework,
    Global,
    Plugin,
    Element,
    User,
}

/// A solid stroke drawn inside the border box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: [u8; 4],
}

/// A two-stop linear fill. The angle is in degrees clockwise from up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearGradient {
    pub angle: f32,
    pub start: [u8; 4],
    pub end: [u8; 4],
}

/// An outer shadow. Positive offsets point right and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub color: [u8; 4],
}

/// Symbolic choices only. A stylesheet cannot open files or fetch fonts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontFamily {
    /// Prefer the host-selected local font, falling back per glyph.
    Resource,
    /// Always use the built-in, antialiased interface typeface.
    Interface,
}

/// Fit a host-provided local background image to its element.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundSize {
    #[default]
    Cover,
    Contain,
    Stretch,
    Tile,
}

/// Coordinates and lengths are in logical pixels. Colors are straight sRGB
/// with a linear alpha channel. Apply group opacity separately when drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub x: f32,
    pub y: f32,
    /// Translation in logical pixels after fitting the layout to the viewport.
    pub offset_x: f32,
    pub offset_y: f32,
    pub font_size: f32,
    pub font_family: FontFamily,
    pub padding: f32,
    /// Uniform radius, or the top-left radius in a multi-corner shorthand.
    pub border_radius: f32,
    /// Clockwise from top left. None uses border_radius for every corner.
    pub corner_radii: Option<[f32; 4]>,
    pub border: Option<Border>,
    pub shadow: Option<Shadow>,
    pub opacity: f32,
    pub scale: f32,
    pub color: [u8; 4],
    /// Solid fill or the first stop of a linear gradient.
    pub background: [u8; 4],
    pub gradient: Option<LinearGradient>,
    /// Request the current element's host-provided image.
    pub background_image: bool,
    pub background_size: BackgroundSize,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            x: 0.,
            y: 0.,
            offset_x: 0.,
            offset_y: 0.,
            font_size: 16.,
            font_family: FontFamily::Resource,
            padding: 8.,
            border_radius: 4.,
            corner_radii: None,
            border: None,
            shadow: None,
            opacity: 1.,
            scale: 1.,
            color: [255; 4],
            background: [28, 34, 44, 238],
            gradient: None,
            background_image: false,
            background_size: BackgroundSize::default(),
        }
    }
}

impl Style {
    /// Fit adjacent corner pairs to each edge with one common factor.
    /// Pass the unscaled border box in logical pixels.
    pub fn radii(&self, width: f32, height: f32) -> [f32; 4] {
        if !(width > 0. && height > 0.) {
            return [0.; 4];
        }
        let corners = self.corner_radii.unwrap_or([self.border_radius; 4]);
        let [tl, tr, br, bl] = corners;
        let horizontal = (tl + tr).max(bl + br);
        let vertical = (tl + bl).max(tr + br);
        let factor = (width / horizontal.max(width)).min(height / vertical.max(height));
        corners.map(|r| r * factor)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    /// Half-open UTF-8 byte range, possibly empty at end of input.
    pub span: Range<usize>,
    pub layer: Layer,
    /// One-based source line and Unicode scalar column.
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl Diagnostic {
    fn new(source: &str, layer: Layer, span: Range<usize>, message: impl Into<String>) -> Self {
        let prefix = &source[..span.start];
        Self {
            span,
            layer,
            line: prefix.bytes().filter(|b| *b == b'\n').count() + 1,
            column: prefix
                .rsplit('\n')
                .next()
                .unwrap_or_default()
                .chars()
                .count()
                + 1,
            message: message.into(),
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} {}:{}: {}",
            self.layer, self.line, self.column, self.message
        )
    }
}

impl std::error::Error for Diagnostic {}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Property {
    X,
    Y,
    OffsetX,
    OffsetY,
    FontSize,
    Family,
    Padding,
    Radius,
    Opacity,
    Scale,
    Color,
    Background,
    BackgroundImage,
    BackgroundSize,
    Border,
    BoxShadow,
}

impl Property {
    const COUNT: usize = Self::BoxShadow as usize + 1;

    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "x" => Self::X,
            "y" => Self::Y,
            "offset-x" => Self::OffsetX,
            "offset-y" => Self::OffsetY,
            "font-size" => Self::FontSize,
            "font-family" => Self::Family,
            "padding" => Self::Padding,
            "border-radius" => Self::Radius,
            "opacity" => Self::Opacity,
            "scale" => Self::Scale,
            "color" => Self::Color,
            "background" => Self::Background,
            "background-image" => Self::BackgroundImage,
            "background-size" => Self::BackgroundSize,
            "border" => Self::Border,
            "box-shadow" => Self::BoxShadow,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    Font(FontFamily),
    Scalar(f32),
    Color([u8; 4]),
    Radii([f32; 4]),
    Border(Option<Border>),
    Gradient(LinearGradient),
    Image(bool),
    ImageSize(BackgroundSize),
    Shadow(Option<Shadow>),
}

#[derive(Clone, Debug)]
struct Declaration {
    property: Property,
    value: Value,
    span: Range<usize>,
    single_target: bool,
    level: Layer,
    pressed: bool,
    named: bool,
}

impl Declaration {
    fn priority(&self) -> (Layer, bool, bool, usize) {
        (self.level, self.named, self.pressed, self.span.start)
    }

    fn apply(&self, s: &mut Style) {
        use Property::*;
        match (self.property, self.value) {
            (X, Value::Scalar(x)) => s.x = x,
            (Y, Value::Scalar(x)) => s.y = x,
            (OffsetX, Value::Scalar(x)) => s.offset_x = x,
            (OffsetY, Value::Scalar(x)) => s.offset_y = x,
            (FontSize, Value::Scalar(x)) => s.font_size = x,
            (Family, Value::Font(x)) => s.font_family = x,
            (Padding, Value::Scalar(x)) => s.padding = x,
            (Radius, Value::Radii(corners)) => {
                s.border_radius = corners[0];
                s.corner_radii = (corners != [corners[0]; 4]).then_some(corners);
            }
            (BackgroundImage, Value::Image(image)) => s.background_image = image,
            (BackgroundSize, Value::ImageSize(size)) => s.background_size = size,
            (Border, Value::Border(border)) => s.border = border,
            (BoxShadow, Value::Shadow(shadow)) => s.shadow = shadow,
            (Opacity, Value::Scalar(x)) => s.opacity = x,
            (Scale, Value::Scalar(x)) => s.scale = x,
            (Color, Value::Color(x)) => s.color = x,
            (Background, Value::Color(x)) => s.background = x,
            (Background, Value::Gradient(gradient)) => {
                s.background = gradient.start;
                s.gradient = Some(gradient);
            }
            _ => unreachable!("validated declarations are typed"),
        }
    }
}

type Origin = (Layer, Range<usize>);

#[derive(Default, Debug)]
struct Target {
    // Per-property winners for normal and pressed states. Unconditional
    // declarations remain candidates in the pressed state.
    normal: BTreeMap<Property, Declaration>,
    pressed: BTreeMap<Property, Declaration>,
    custom: BTreeMap<String, [Option<Origin>; 2]>,
}

impl Target {
    fn add(&mut self, pressed: bool, declaration: Declaration) {
        let dst = if pressed {
            &mut self.pressed
        } else {
            &mut self.normal
        };
        if dst
            .get(&declaration.property)
            .is_none_or(|old| old.priority() <= declaration.priority())
        {
            dst.insert(declaration.property, declaration);
        }
    }
    fn candidates(&self, pressed: bool) -> impl Iterator<Item = &Declaration> {
        if pressed { &self.pressed } else { &self.normal }.values()
    }
}

/// A compiled snapshot. Lookups do not parse, allocate or scan unrelated rules.
#[derive(Default, Debug)]
pub struct Sheet {
    any: Target,
    named: BTreeMap<String, Target>,
}

impl Sheet {
    /// Standalone sheets are treated as the editable user layer.
    pub fn parse(source: &str) -> Result<Self, Diagnostic> {
        Self::from_layers([(Layer::User, source)])
    }

    /// Parse at most one sheet per layer, rejecting the entire candidate on
    /// failure. Source order only breaks ties inside a layer.
    pub fn from_layers<'a>(
        layers: impl IntoIterator<Item = (Layer, &'a str)>,
    ) -> Result<Self, Diagnostic> {
        let mut sheet = Self::default();
        let mut seen = std::collections::BTreeSet::new();
        let mut bytes = 0;
        let mut budget = parser::Budget::default();
        for (layer, source) in layers {
            if !seen.insert(layer) {
                return Err(Diagnostic::new(
                    source,
                    layer,
                    0..0,
                    "duplicate style layer",
                ));
            }
            if source.len() > MAX_SOURCE_BYTES || bytes + source.len() > 1024 * 1024 {
                return Err(Diagnostic::new(
                    source,
                    layer,
                    0..0,
                    "stylesheet byte limit exceeded",
                ));
            }
            bytes += source.len();
            parser::compile(source, layer, &mut budget, &mut sheet)?;
        }
        budget.finish(&mut sheet)?;
        Ok(sheet)
    }

    fn candidates(&self, id: &str, pressed: bool) -> impl Iterator<Item = &Declaration> {
        self.any.candidates(pressed).chain(
            self.named
                .get(id)
                .into_iter()
                .flat_map(move |t| t.candidates(pressed)),
        )
    }

    fn winner(&self, id: &str, pressed: bool, property: Property) -> Option<&Declaration> {
        self.candidates(id, pressed)
            .filter(|d| d.property == property)
            .max_by_key(|d| d.priority())
    }

    /// Query the layer and authored value bytes of a property. For an
    /// expression this points at the use site. Pass a custom name such as
    /// `--ink` to locate the winning definition in the same state.
    pub fn origin(&self, id: &str, pressed: bool, property: &str) -> Option<(Layer, Range<usize>)> {
        if let Some(name) = property.strip_prefix("--") {
            let lookup = |target: &Target| target.custom.get(name)?[pressed as usize].clone();
            return self
                .named
                .get(id)
                .and_then(lookup)
                .or_else(|| lookup(&self.any));
        }
        let d = self.winner(id, pressed, Property::parse(property)?)?;
        Some((d.level, d.span.clone()))
    }

    /// Whether a named or universal rule supplies a visible property in either state.
    pub fn has_style(&self, id: &str) -> bool {
        [false, true]
            .into_iter()
            .any(|state| self.candidates(id, state).next().is_some())
    }

    /// Supply a bare stable element ID, without the selector's hash.
    pub fn resolve(&self, id: &str, pressed: bool) -> Style {
        let mut winners = [None::<&Declaration>; Property::COUNT];
        for d in self.candidates(id, pressed) {
            let entry = &mut winners[d.property as usize];
            if entry.is_none_or(|old| old.priority() <= d.priority()) {
                *entry = Some(d);
            }
        }
        let mut style = Style::default();
        for d in winners.into_iter().flatten() {
            d.apply(&mut style);
        }
        style
    }
}

/// Convenience for a single query. Retain a Sheet when rendering repeated frames.
pub fn resolve(source: &str, id: &str, pressed: bool) -> Result<Style, Diagnostic> {
    Ok(Sheet::parse(source)?.resolve(id, pressed))
}
