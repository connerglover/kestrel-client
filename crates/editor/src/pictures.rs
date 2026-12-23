//! Pictures from the theme's folder, and borders made of them.
use crate::{
    Editor,
    source::{number, quote},
};
use kestrel_interface::{Ui, Value, theme};
use std::{fs, path::Path, rc::Rc};

const MOST: u32 = 4096;
/// The most that profiles copy, share and back up.
const BYTES: u64 = 8 << 20;

/// What the border dialog shows.
pub struct Border {
    file: String,
    pub edge: f32,
    pub repeat: bool,
}

/// The pictures in a folder.
fn list(folder: &Path) -> Vec<String> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let names = all.map(|e| e.file_name().to_string_lossy().into_owned());
    let mut names: Vec<_> = names.filter(|n| theme::is_picture(n)).take(200).collect();
    names.sort();
    names
}

/// Copy a picture into a folder. Returns its name there, or why it can't be used.
fn keep(folder: &Path, file: &Path) -> Result<String, String> {
    let failed = |e: std::io::Error| format!("It could not be copied. {e}");
    if fs::metadata(file).map_err(failed)?.len() > BYTES {
        return Err("Its file is larger than 8 MB. Make it smaller and try again.".into());
    }
    let bytes = fs::read(file).map_err(failed)?;
    let Some([w, h]) = theme::measure(&bytes) else {
        return Err("It isn't a PNG or JPEG picture.".into());
    };
    if w > MOST || h > MOST {
        return Err(format!(
            "It is larger than {MOST} x {MOST}. Make it smaller and try again."
        ));
    }
    theme::decode(&bytes).map_err(|_| "It is damaged.".to_string())?;
    let end = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpg"
    };
    let stem = file.file_stem().unwrap_or_default().to_string_lossy();
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let stem: String = stem.to_lowercase().chars().map(plain).take(40).collect();
    let stem = match stem.trim_matches('-') {
        "" => "picture",
        stem => stem,
    };
    for n in 1..100 {
        let more = if n > 1 {
            format!("-{n}")
        } else {
            String::new()
        };
        let name = format!("{stem}{more}.{end}");
        match fs::read(folder.join(&name)) {
            Ok(old) if old == bytes => return Ok(name),
            Ok(_) => {}
            Err(_) => {
                fs::write(folder.join(&name), &bytes).map_err(failed)?;
                return Ok(name);
            }
        }
    }
    Err("There are too many pictures with this name.".into())
}

impl Editor {
    pub(crate) fn open_border(&mut self, ui: &Ui) {
        let Some(i) = self.main().filter(|_| !self.stays()) else {
            return;
        };
        let value = |name: &str| ui.layer_value(&self.layers[i], name);
        let file = value("border_picture").text().to_string();
        let border = Border {
            file: String::new(),
            edge: value("edge").num().unwrap_or(16.) as f32,
            repeat: &*value("edges").text() == "repeat",
        };
        self.border = Some(border);
        if !file.is_empty() {
            self.show_border(&file);
        }
    }
    /// Choose one of the theme's pictures for the border.
    pub(crate) fn show_border(&mut self, name: &str) {
        let Some(border) = &mut self.border else {
            return;
        };
        let read = (self.draft.read)(name).map_err(|e| e.to_string());
        match read.and_then(|b| theme::decode(&b).map_err(|e| e.to_string())) {
            Ok(picture) => {
                border.file = name.into();
                self.chrome
                    .set_picture(&format!("border {name}"), Rc::new(picture));
            }
            Err(e) => self.refused = format!("It could not be read. {e}"),
        }
    }
    pub(crate) fn use_border(&mut self) {
        let Some(border) = self.border.take_if(|b| !b.file.is_empty()) else {
            return;
        };
        self.once(|e| {
            e.write("p:border_picture", &quote(&border.file))?;
            e.write("p:edge", &number(border.edge.into()))?;
            let edges = if border.repeat { "\"repeat\"" } else { "" };
            e.write("p:edges", edges)
        });
    }
    pub(crate) fn border_data(&self) -> Value {
        let Some(border) = &self.border else {
            return Value::Null;
        };
        let files = list(&self.folder);
        let files = files.iter().map(|n| {
            Value::map([
                ("name", n.as_str().into()),
                ("here", (*n == border.file).into()),
            ])
        });
        Value::map([
            ("file", border.file.as_str().into()),
            ("edge", f64::from(border.edge).into()),
            ("at", f64::from((border.edge - 4.) / 56.).into()),
            ("repeat", border.repeat.into()),
            ("files", files.collect()),
        ])
    }
    /// Copy a picture into the theme's folder and use it for the open dialog
    /// or for what is selected.
    pub fn bring(&mut self, ui: &mut Ui, file: &Path) {
        if self.border.is_none() && self.main().is_none() {
            return self.say("Choose the element that the picture is for, then drop it again.");
        }
        if self.stays() {
            return;
        }
        let name = match keep(&self.folder, file) {
            Ok(name) => name,
            Err(e) => return self.refused = e,
        };
        let image = self.main().is_some_and(|i| self.layers[i].kind == "image");
        if self.border.is_none() && image {
            return self.once(|e| e.write("p:source", &quote(&name)));
        }
        if self.border.is_none() {
            self.open_border(ui);
        }
        self.show_border(&name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_copied_once_and_large_ones_refused() {
        let base = std::env::temp_dir().join(format!("kestrel-pictures-{}", std::process::id()));
        let folder = base.join("theme");
        fs::create_dir_all(&folder).unwrap();
        let picture = |name: &str, w: u32, h: u32| {
            let path = base.join(name);
            image::RgbaImage::new(w, h).save(&path).unwrap();
            path
        };
        let small = picture("My Frame.png", 8, 8);
        assert_eq!(keep(&folder, &small).unwrap(), "my-frame.png");
        assert_eq!(keep(&folder, &small).unwrap(), "my-frame.png");
        picture("My Frame.png", 9, 9);
        assert_eq!(keep(&folder, &small).unwrap(), "my-frame-2.png");
        let large = keep(&folder, &picture("large.png", 4097, 1)).unwrap_err();
        assert!(large.contains("4096 x 4096"), "{large}");
        fs::write(base.join("words.png"), "words").unwrap();
        assert!(keep(&folder, &base.join("words.png")).is_err());
        assert_eq!(list(&folder), ["my-frame-2.png", "my-frame.png"]);
        fs::remove_dir_all(base).unwrap();
    }
}
