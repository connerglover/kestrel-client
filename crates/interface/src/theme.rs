//! Theme packages. A package is a theme.kui file plus local fonts and images.
//! Themes are data. They cannot run programs, open files or reach the network.
use crate::{
    syntax::{self, Contract, File, Name},
    value::Value,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Read},
    path::{Component, Path},
    rc::Rc,
};

pub const ENTRY: &str = "theme.kui";
const SOURCE_LIMIT: u64 = 1 << 20;
const ASSET_LIMIT: u64 = 32 << 20;
const TOTAL_LIMIT: usize = 128 << 20;
const PIXEL_SIDE: u32 = 8192;
const API: f64 = 1.;

pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowSpec {
    pub size: [f64; 2],
    pub least: [f64; 2],
    pub blur: bool,
    /// Wants a picture of what is behind the window.
    pub behind: bool,
}

pub struct Theme {
    pub name: String,
    pub author: String,
    pub window: WindowSpec,
    pub file: File,
    pub(crate) pictures: HashMap<Name, Rc<Picture>>,
    pub(crate) fonts: Rc<Vec<Vec<u8>>>,
    names: HashSet<Name>,
}

/// Read one file from a theme folder. The path must stay inside that folder.
pub fn read_from(folder: &Path, name: &str) -> io::Result<Vec<u8>> {
    let refuse = |m: &str| io::Error::new(io::ErrorKind::InvalidInput, m.to_string());
    let relative = Path::new(name);
    if name.contains(['\\', ':'])
        || relative
            .components()
            .any(|c| !matches!(c, Component::Normal(_)))
    {
        return Err(refuse("Use a file inside the theme folder."));
    }
    let root = folder.canonicalize()?;
    let path = root.join(relative).canonicalize()?;
    if !path.starts_with(&root) {
        return Err(refuse("Use a file inside the theme folder."));
    }
    let limit = if name.ends_with(".kui") {
        SOURCE_LIMIT
    } else {
        ASSET_LIMIT
    };
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(refuse("This file is too large."));
    }
    Ok(bytes)
}

/// Read a PNG or JPEG file.
pub fn decode(bytes: &[u8]) -> std::result::Result<Picture, image::ImageError> {
    let mut reader = image::ImageReader::new(io::Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(PIXEL_SIDE);
    limits.max_image_height = Some(PIXEL_SIDE);
    reader.limits(limits);
    let rgba = reader.decode()?.into_rgba8();
    Ok(Picture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

/// How large a PNG or JPEG file is, without reading all of it.
pub fn measure(bytes: &[u8]) -> Option<[u32; 2]> {
    let reader = image::ImageReader::new(io::Cursor::new(bytes)).with_guessed_format();
    reader.ok()?.into_dimensions().ok().map(<[u32; 2]>::from)
}

/// A picture made to fit, for showing many large files at once.
pub fn decode_small(
    bytes: &[u8],
    most: [u32; 2],
) -> std::result::Result<Picture, image::ImageError> {
    let picture = decode(bytes)?;
    let (w, h) = (picture.width, picture.height);
    let by = |size: u32, most: u32| f64::from(most) / f64::from(size.max(1));
    let by = by(w, most[0]).min(by(h, most[1]));
    let Some(rgba) = image::RgbaImage::from_raw(w, h, picture.rgba) else {
        return Err(image::ImageError::Limits(
            image::error::LimitError::from_kind(image::error::LimitErrorKind::DimensionError),
        ));
    };
    let rgba = if by < 1. {
        let size = |n: u32| ((f64::from(n) * by).round() as u32).max(1);
        image::imageops::thumbnail(&rgba, size(w), size(h))
    } else {
        rgba
    };
    Ok(Picture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    })
}

pub fn is_picture(name: &str) -> bool {
    [".png", ".jpg", ".jpeg"].iter().any(|e| name.ends_with(e))
}

impl Theme {
    pub fn from_folder(folder: &Path, contract: Contract) -> Result<Self> {
        Self::load(|name| read_from(folder, name), contract)
    }

    /// Every theme takes this path, including the ones that ship with Kestrel.
    pub fn load(read: impl Fn(&str) -> io::Result<Vec<u8>>, contract: Contract) -> Result<Self> {
        Self::load_file(ENTRY, read, contract)
    }

    /// Load another file of a theme, such as the one for in-game menus.
    pub fn load_file(
        entry: &str,
        read: impl Fn(&str) -> io::Result<Vec<u8>>,
        contract: Contract,
    ) -> Result<Self> {
        let source = read(entry).map_err(|e| format!("{entry}: {e}"))?;
        let source =
            String::from_utf8(source).map_err(|_| format!("{entry} is not UTF-8 text."))?;
        Self::from_source(&source, read, contract, None)
    }

    /// Read a theme from its text. `old` lends the pictures and fonts it has.
    pub fn from_source(
        source: &str,
        read: impl Fn(&str) -> io::Result<Vec<u8>>,
        contract: Contract,
        old: Option<&Self>,
    ) -> Result<Self> {
        if source.len() as u64 > SOURCE_LIMIT {
            return Err("This theme is too long.".into());
        }
        let file = syntax::parse(source, contract).map_err(|e| e.to_string())?;
        let mut total = 0;
        let mut asset = |name: &str| {
            let bytes = read(name).map_err(|e| format!("{name}: {e}"))?;
            total += bytes.len();
            if total > TOTAL_LIMIT {
                return Err("This theme's files are too large together.".to_string());
            }
            Ok(bytes)
        };
        let mut pictures = HashMap::new();
        for name in syntax::texts(source).map_err(|e| e.to_string())? {
            if let Some(picture) = old.and_then(|o| o.pictures.get(&name)) {
                pictures.insert(name, picture.clone());
            } else if is_picture(&name) && !pictures.contains_key(&name) {
                let picture = decode(&asset(&name)?).map_err(|e| format!("{name}: {e}"))?;
                pictures.insert(name, Rc::new(picture));
            }
        }
        let names = |f: &File| f.fonts.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
        let fonts = match old.filter(|o| names(&o.file) == names(&file)) {
            Some(old) => old.fonts.clone(),
            None => {
                let mut fonts = Vec::new();
                for (name, _) in &file.fonts {
                    fonts.push(asset(name)?);
                }
                Rc::new(fonts)
            }
        };
        let find = |list: &[(Name, Value, syntax::Pos)], name: &str| {
            list.iter()
                .find(|e| *e.0 == *name)
                .map(|e| e.1.clone())
                .unwrap_or_default()
        };
        if find(&file.meta, "api").num() != Some(API) {
            return Err(format!("This theme needs api: {API} in its theme block."));
        }
        let name = find(&file.meta, "name").text().to_string();
        if name.is_empty() || name.chars().count() > 60 {
            return Err("Give the theme a name of up to 60 characters.".into());
        }
        let size = |name: &str, or: f64| {
            find(&file.window, name)
                .num()
                .unwrap_or(or)
                .clamp(320., 4096.)
        };
        let window = WindowSpec {
            size: [size("width", 1200.), size("height", 760.)],
            least: [size("min_width", 640.), size("min_height", 440.)],
            blur: find(&file.window, "blur").truthy(),
            behind: find(&file.window, "behind").truthy(),
        };
        Ok(Self {
            name,
            author: find(&file.meta, "author").text().to_string(),
            window,
            file,
            pictures,
            fonts,
            names: syntax::names(source).map_err(|e| e.to_string())?,
        })
    }

    /// Whether the theme mentions a name, such as something the host provides.
    pub fn uses(&self, name: &str) -> bool {
        self.names.contains(name)
    }
    pub fn has_screen(&self, name: &str) -> bool {
        self.file.screens.iter().any(|s| *s.0 == *name)
    }
    /// Whether the theme does something with a shortcut.
    pub fn has_key(&self, name: &str) -> bool {
        self.file.keys.iter().any(|k| *k.0 == *name)
    }
}
