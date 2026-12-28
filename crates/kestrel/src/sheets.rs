//! Minecraft 1.8.9 had its icons on two sheets, and Kestrel's looks know their places there.
//! Today each icon is a file, so this puts them back together.
use image::{RgbaImage, imageops};
use std::collections::HashMap;

/// Each icon: its file, and where it was and how large.
type Icon = (&'static str, u32, u32, u32, u32);

const WIDGETS: &[Icon] = &[
    ("hotbar", 0, 0, 182, 22),
    ("hotbar_selection", 0, 22, 24, 23),
];
const ICONS: &[Icon] = &[
    ("crosshair", 0, 0, 15, 15),
    ("heart/container", 16, 0, 9, 9),
    ("heart/container_blinking", 25, 0, 9, 9),
    ("heart/full", 52, 0, 9, 9),
    ("heart/half", 61, 0, 9, 9),
    ("heart/full_blinking", 70, 0, 9, 9),
    ("heart/half_blinking", 79, 0, 9, 9),
    ("heart/poisoned_full", 88, 0, 9, 9),
    ("heart/poisoned_half", 97, 0, 9, 9),
    ("heart/poisoned_full_blinking", 106, 0, 9, 9),
    ("heart/poisoned_half_blinking", 115, 0, 9, 9),
    ("heart/withered_full", 124, 0, 9, 9),
    ("heart/withered_half", 133, 0, 9, 9),
    ("heart/withered_full_blinking", 142, 0, 9, 9),
    ("heart/withered_half_blinking", 151, 0, 9, 9),
    ("heart/absorbing_full", 160, 0, 9, 9),
    ("heart/absorbing_half", 169, 0, 9, 9),
    // Below them for a world with one life.
    ("heart/container_hardcore", 16, 45, 9, 9),
    ("heart/container_hardcore_blinking", 25, 45, 9, 9),
    ("heart/hardcore_full", 52, 45, 9, 9),
    ("heart/hardcore_half", 61, 45, 9, 9),
    ("heart/hardcore_full_blinking", 70, 45, 9, 9),
    ("heart/hardcore_half_blinking", 79, 45, 9, 9),
    ("heart/poisoned_hardcore_full", 88, 45, 9, 9),
    ("heart/poisoned_hardcore_half", 97, 45, 9, 9),
    ("heart/poisoned_hardcore_full_blinking", 106, 45, 9, 9),
    ("heart/poisoned_hardcore_half_blinking", 115, 45, 9, 9),
    ("heart/withered_hardcore_full", 124, 45, 9, 9),
    ("heart/withered_hardcore_half", 133, 45, 9, 9),
    ("heart/withered_hardcore_full_blinking", 142, 45, 9, 9),
    ("heart/withered_hardcore_half_blinking", 151, 45, 9, 9),
    ("heart/absorbing_hardcore_full", 160, 45, 9, 9),
    ("heart/absorbing_hardcore_half", 169, 45, 9, 9),
    ("armor_empty", 16, 9, 9, 9),
    ("armor_half", 25, 9, 9, 9),
    ("armor_full", 34, 9, 9, 9),
    ("heart/vehicle_container", 52, 9, 9, 9),
    ("heart/vehicle_full", 88, 9, 9, 9),
    ("heart/vehicle_half", 97, 9, 9, 9),
    ("air", 16, 18, 9, 9),
    ("air_bursting", 25, 18, 9, 9),
    ("food_empty", 16, 27, 9, 9),
    ("food_full", 52, 27, 9, 9),
    ("food_half", 61, 27, 9, 9),
    ("food_full_hunger", 88, 27, 9, 9),
    ("food_half_hunger", 97, 27, 9, 9),
    ("food_empty_hunger", 133, 27, 9, 9),
    ("experience_bar_background", 0, 64, 182, 5),
    ("experience_bar_progress", 0, 69, 182, 5),
    ("../boss_bar/pink_background", 0, 74, 182, 5),
    ("../boss_bar/pink_progress", 0, 79, 182, 5),
    ("jump_bar_background", 0, 84, 182, 5),
    ("jump_bar_progress", 0, 89, 182, 5),
    ("../icon/ping_5", 0, 176, 10, 8),
    ("../icon/ping_4", 0, 184, 10, 8),
    ("../icon/ping_3", 0, 192, 10, 8),
    ("../icon/ping_2", 0, 200, 10, 8),
    ("../icon/ping_1", 0, 208, 10, 8),
    ("../icon/ping_unknown", 0, 216, 10, 8),
];
const SHEETS: [(&str, &[Icon]); 2] = [("widgets", WIDGETS), ("icons", ICONS)];

const LETTERS: &str = "textures/font/ascii.png";

fn file(icon: &str) -> String {
    match icon.strip_prefix("../") {
        Some(beside) => format!("textures/gui/sprites/{beside}.png"),
        None => format!("textures/gui/sprites/hud/{icon}.png"),
    }
}

/// The files that came so far, and with nothing for the ones the pack doesn't have.
#[derive(Default)]
pub struct Sheets {
    files: HashMap<String, Option<Vec<u8>>>,
}
impl Sheets {
    /// Every file to ask for.
    pub fn wants() -> Vec<String> {
        let icons = SHEETS.iter().flat_map(|s| s.1).map(|i| file(i.0));
        icons.chain([LETTERS.into()]).collect()
    }
    pub fn forget(&mut self) {
        self.files.clear();
    }
    /// Whether the file belongs here, and the pictures for `Host::tell` that it completes.
    pub fn take(
        &mut self,
        name: &str,
        data: Option<&[u8]>,
    ) -> Option<Vec<(&'static str, Vec<u8>)>> {
        if name == LETTERS {
            return Some(data.map(|d| ("letters", d.to_vec())).into_iter().collect());
        }
        let (sheet, icons) = SHEETS
            .iter()
            .find(|s| s.1.iter().any(|i| file(i.0) == name))?;
        self.files.insert(name.into(), data.map(Into::into));
        let ready = icons.iter().all(|i| self.files.contains_key(&file(i.0)));
        let whole = ready.then(|| self.compose(icons)).flatten();
        Some(whole.map(|w| (*sheet, w)).into_iter().collect())
    }
    fn compose(&self, icons: &[Icon]) -> Option<Vec<u8>> {
        let read = |name: &str| {
            let data = self.files.get(&file(name))?.as_ref()?;
            Some(image::load_from_memory(data).ok()?.into_rgba8())
        };
        let all: Vec<_> = icons.iter().filter_map(|i| Some((i, read(i.0)?))).collect();
        // A pack with finer pictures makes the whole sheet finer.
        let fine = all.iter().map(|(i, p)| p.width() / i.3).max()?.clamp(1, 16);
        let mut sheet = RgbaImage::new(256 * fine, 256 * fine);
        for ((_, x, y, w, h), picture) in all {
            let size = [w * fine, h * fine];
            let picture = if picture.dimensions() == (size[0], size[1]) {
                picture
            } else {
                imageops::resize(&picture, size[0], size[1], imageops::FilterType::Nearest)
            };
            imageops::replace(&mut sheet, &picture, (x * fine).into(), (y * fine).into());
        }
        let mut out = std::io::Cursor::new(Vec::new());
        sheet.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_comes_with_its_last_icon_and_as_fine_as_the_finest() {
        let png = |w, h, c| {
            let mut out = std::io::Cursor::new(Vec::new());
            RgbaImage::from_pixel(w, h, image::Rgba(c))
                .write_to(&mut out, image::ImageFormat::Png)
                .unwrap();
            out.into_inner()
        };
        let mut sheets = Sheets::default();
        assert!(sheets.take("textures/other.png", None).is_none());
        let bar = png(364, 44, [255, 0, 0, 255]);
        let none = sheets.take(&file("hotbar"), Some(&bar));
        assert_eq!(none, Some(Vec::new()));
        let mark = png(24, 23, [0, 255, 0, 255]);
        let done = sheets.take(&file("hotbar_selection"), Some(&mark)).unwrap();
        assert_eq!(done[0].0, "widgets");
        let sheet = image::load_from_memory(&done[0].1).unwrap().into_rgba8();
        assert_eq!(sheet.width(), 512);
        assert_eq!(sheet.get_pixel(363, 43).0, [255, 0, 0, 255]);
        assert_eq!(sheet.get_pixel(0, 44).0, [0, 255, 0, 255]);
        assert_eq!(sheet.get_pixel(0, 90).0, [0; 4]);
    }
}
