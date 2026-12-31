//! Cuts the game's sheet of block pictures into the separate tiles that
//! Sparrow's renderer uses.
use kestrel_render::matter::{self, Maps, Rules};
use std::collections::HashMap;
use wgpu as g;

const FORMAT: g::TextureFormat = g::TextureFormat::Rgba8Unorm;
/// Tiles with their own movement come first, where the renderer looks for them.
const MOVING: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Plant,
    Leaves,
    Water,
    Lava,
    Glass,
    Fire,
}
impl Kind {
    pub fn of(name: &str) -> Self {
        let name = name.rsplit_once("blocks/").map_or("", |n| n.1);
        let plants = [
            "tallgrass",
            "deadbush",
            "fern",
            "sapling_",
            "wheat_",
            "carrots_",
            "potatoes_",
            "nether_wart",
        ];
        if name.starts_with("leaves_") {
            Self::Leaves
        } else if name.starts_with("water_") {
            Self::Water
        } else if name.starts_with("lava_") {
            Self::Lava
        } else if name.starts_with("glass") {
            Self::Glass
        } else if name.starts_with("fire_layer_") {
            Self::Fire
        } else if plants.iter().any(|p| name.starts_with(p))
            || (name.starts_with("flower_") && name != "flower_pot")
        {
            Self::Plant
        } else {
            Self::Plain
        }
    }
}

/// One picture on the sheet, in pixels.
pub struct Sprite {
    pub name: String,
    pub at: [u32; 2],
    pub size: [u32; 2],
}

pub struct Tiles {
    sheet: [u32; 2],
    sprites: Vec<(Sprite, Kind, u32)>,
    /// Which sprite covers each small square of the sheet.
    grid: Vec<u16>,
    cell: u32,
    edge: u32,
    texture: g::Texture,
    pub view: g::TextureView,
    pub leafy: [[u32; 4]; 8],
    /// How many of the tiles have maps.
    mapped: usize,
    /// Their pixels, to work out what they are made of.
    pixels: Vec<u8>,
    rules: Rules,
    /// Maps from a resource pack, first directions and then shine.
    given: HashMap<String, [Option<Vec<u8>>; 2]>,
    maps: [g::Texture; 2],
    /// The strongest glow of each block tile.
    glow: Vec<f32>,
}

/// What a rule calls a picture: `stone`, or `items/apple`.
pub fn short(name: &str) -> &str {
    let name = name.rsplit_once(':').map_or(name, |n| n.1);
    let name = name.strip_prefix("blocks/").unwrap_or(name);
    // Pieces of connected textures are made of what the whole picture is.
    name.split('#').next().unwrap_or(name)
}
fn blue(name: &str) -> bool {
    name.contains("#soul_")
}
/// The upper square of a picture, as large as a tile. Taller ones are moving.
fn square(edge: u32, size: [u32; 2], pixels: &[u8]) -> Vec<u8> {
    let wide = size[0].min(size[1]);
    let mut out = Vec::with_capacity((edge * edge * 4) as usize);
    for y in 0..edge {
        for x in 0..edge {
            let i = (y * wide / edge * size[0] + x * wide / edge) as usize * 4;
            let p = [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
            let [a, r, g, b] = u32::from_ne_bytes(p).to_be_bytes();
            out.extend([r, g, b, a]);
        }
    }
    out
}

/// A square tile and its smaller versions. `pick` reads a pixel of the original.
fn levels(edge: u32, size: [u32; 2], pick: impl Fn(u32, u32) -> [u8; 4]) -> Vec<Vec<u8>> {
    let mut base = Vec::with_capacity((edge * edge * 4) as usize);
    let mut holes = false;
    for y in 0..edge {
        for x in 0..edge {
            let p = pick(x * size[0] / edge, y * size[1] / edge);
            holes |= p[3] == 0;
            base.extend(if p[3] == 0 { [0; 4] } else { p });
        }
    }
    let mut all = vec![base];
    let mut n = edge as usize;
    while n > 1 {
        let old = all.last().unwrap();
        n /= 2;
        let mut new = Vec::with_capacity(n * n * 4);
        for y in 0..n {
            for x in 0..n {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(i, j)| {
                    let at = ((y * 2 + j) * n * 2 + x * 2 + i) * 4;
                    [old[at], old[at + 1], old[at + 2], old[at + 3]].map(u32::from)
                });
                let alpha: u32 = four.iter().map(|p| p[3]).sum();
                for c in 0..3 {
                    // Tiles with holes keep their color times how full they are,
                    // which the shaders divide out again.
                    let v = if holes {
                        four.iter().map(|p| p[c]).sum::<u32>() / 4
                    } else {
                        four.iter().map(|p| p[c] * p[3]).sum::<u32>() / alpha.max(1)
                    };
                    new.push(v as u8);
                }
                new.push((alpha / 4) as u8);
            }
        }
        all.push(new);
    }
    all
}

impl Tiles {
    /// `pixels` is the whole sheet as red, green, blue and alpha.
    pub fn new(
        device: &g::Device,
        queue: &g::Queue,
        sheet: [u32; 2],
        pixels: &[u8],
        sprites: Vec<Sprite>,
    ) -> Result<Self, String> {
        let fits = |s: &Sprite| {
            (0..2).all(|i| s.size[i] > 0 && s.at[i].saturating_add(s.size[i]) <= sheet[i])
        };
        if pixels.len() != sheet[0] as usize * sheet[1] as usize * 4
            || sprites.is_empty()
            || !sprites.iter().all(fits)
        {
            return Err("The game's block pictures have an unexpected size.".into());
        }
        let limits = device.limits();
        let most = (limits.max_texture_array_layers as usize).min(sprites.len());
        let mut sprites: Vec<_> = sprites
            .into_iter()
            .map(|s| (Kind::of(&s.name), s))
            .collect();
        // Moving plants first, then blocks, then everything else on the sheet.
        sprites.sort_by_key(|(kind, s)| match kind {
            Kind::Plant | Kind::Leaves => 0,
            _ if s.name.contains("blocks/") => 1,
            _ => 2,
        });
        let sprites: Vec<_> = (0..)
            .zip(sprites)
            .map(|(i, (kind, s))| (s, kind, if (i as usize) < most { i } else { 0 }))
            .collect();
        let largest = sprites.iter().flat_map(|s| s.0.size).max().unwrap_or(16);
        let mut edge = largest.next_power_of_two();
        while edge > 16 && u64::from(edge).pow(2) * 6 * most as u64 > 192 << 20 {
            edge /= 2;
        }
        let made = sprites[..most].iter().map(|(s, ..)| {
            levels(edge, s.size, |x, y| {
                let i = ((s.at[1] + y) * sheet[0] + s.at[0] + x) as usize * 4;
                [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
            })
        });
        let steps = edge.ilog2() + 1;
        let mut together = vec![Vec::new(); steps as usize];
        for tile in made {
            for (all, one) in together.iter_mut().zip(tile) {
                all.extend(one);
            }
        }
        let array = |label, layers: usize| {
            device.create_texture(&g::TextureDescriptor {
                label: Some(label),
                size: g::Extent3d {
                    width: edge,
                    height: edge,
                    depth_or_array_layers: layers as u32,
                },
                mip_level_count: steps,
                sample_count: 1,
                dimension: g::TextureDimension::D2,
                format: FORMAT,
                usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
                texture_binding_view_dimension: None,
                view_formats: &[],
            })
        };
        let texture = array("tiles", most);
        // Everything can be in the player's hand, not only blocks.
        let maps = ["bumps", "matter"].map(|n| array(n, most));
        for (level, bytes) in (0..).zip(&together) {
            write(queue, &texture, level, 0, most as u32, bytes);
        }
        let smallest = sprites.iter().flat_map(|s| s.0.size).min().unwrap_or(16);
        let cell = smallest.max(4);
        let wide = sheet[0].div_ceil(cell);
        let mut grid = vec![0; (wide * sheet[1].div_ceil(cell)) as usize];
        for (i, (s, ..)) in sprites.iter().enumerate() {
            for y in s.at[1] / cell..(s.at[1] + s.size[1]).div_ceil(cell) {
                for x in s.at[0] / cell..(s.at[0] + s.size[0]).div_ceil(cell) {
                    grid[(y * wide + x) as usize] = i as u16;
                }
            }
        }
        let mut leafy = [[0; 4]; 8];
        for &(_, kind, layer) in sprites.iter().take(MOVING) {
            let bits = match kind {
                Kind::Plant => 1,
                Kind::Leaves => 2,
                _ => continue,
            };
            let i = layer as usize;
            leafy[i / 64][i / 16 % 4] |= bits << (i % 16 * 2);
        }
        let pixels = together.swap_remove(0);
        Ok(Self {
            mapped: most,
            pixels,
            rules: Rules::default(),
            given: HashMap::new(),
            maps,
            glow: vec![0.; most],
            sheet,
            sprites,
            grid,
            cell,
            edge,
            view: whole(&texture),
            texture,
            leafy,
        })
    }

    /// The color of a resource pack's fire, unless it is yellow or red as usual.
    pub fn fire(&self) -> Option<[f32; 3]> {
        let usual = |s: &&(Sprite, Kind, u32)| s.1 == Kind::Fire && !blue(&s.0.name);
        let (_, _, layer) = self.sprites.iter().find(usual)?;
        let size = (self.edge * self.edge * 4) as usize;
        let pixels = self.pixels.get(*layer as usize * size..)?.get(..size)?;
        let mut sum = [0_f32; 3];
        for p in pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
            for (s, c) in sum.iter_mut().zip(p) {
                *s += (f32::from(*c) / 255.).powf(2.2);
            }
        }
        let [r, g, b] = sum;
        let bright = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        (bright > 0. && !(r >= g && b < r * 0.5)).then(|| sum.map(|c| c / bright))
    }
    /// Whether a tile is the fire of souls, which only later versions have.
    pub fn soul(&self, layer: u32) -> bool {
        let of = |s: &&(Sprite, Kind, u32)| s.1 == Kind::Fire && s.2 == layer;
        self.sprites
            .iter()
            .find(of)
            .is_some_and(|s| blue(&s.0.name))
    }
    pub fn sheet(&self) -> [u32; 2] {
        self.sheet
    }
    /// For each small square of the sheet: where its picture starts, how large
    /// that is, its tile with the size of a square, and the size of the sheet.
    pub fn cells(&self, device: &g::Device, queue: &g::Queue) -> g::TextureView {
        let two = |v: [u32; 2]| v[0] | v[1] << 16;
        let bytes: Vec<u8> = self
            .grid
            .iter()
            .flat_map(|&i| {
                let (s, _, layer) = &self.sprites[i as usize];
                [
                    two(s.at),
                    two(s.size),
                    two([*layer, self.cell]),
                    two(self.sheet),
                ]
            })
            .flat_map(u32::to_ne_bytes)
            .collect();
        let size = self.sheet.map(|n| n.div_ceil(self.cell));
        let texture = device.create_texture(&g::TextureDescriptor {
            label: Some("cells of the sheet"),
            size: g::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: g::TextureDimension::D2,
            format: g::TextureFormat::Rgba32Uint,
            usage: g::TextureUsages::TEXTURE_BINDING | g::TextureUsages::COPY_DST,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let row = g::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * 16),
            rows_per_image: None,
        };
        queue.write_texture(texture.as_image_copy(), &bytes, row, texture.size());
        texture.create_view(&Default::default())
    }

    /// Bumps and materials of the tiles.
    pub fn maps(&self) -> [g::TextureView; 2] {
        self.maps.each_ref().map(whole)
    }
    /// How brightly a tile glows where it does.
    pub fn glow(&self, layer: u32) -> f32 {
        self.glow.get(layer as usize).copied().unwrap_or(0.)
    }
    /// Work out what every block is made of.
    pub fn dress(&mut self, queue: &g::Queue, rules: &Rules) {
        self.rules = rules.clone();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
        let share = self.mapped.div_ceil(threads).max(1);
        let this = &*self;
        let made: Vec<Vec<Dressed>> = std::thread::scope(|scope| {
            let parts: Vec<_> = (0..this.mapped)
                .step_by(share)
                .map(|start| {
                    let end = (start + share).min(this.mapped);
                    scope.spawn(move || (start..end).map(|i| this.dressed(i)).collect())
                })
                .collect();
            let done = parts.into_iter().map(|p| p.join().unwrap_or_default());
            done.collect()
        });
        for (layer, one) in made.into_iter().flatten().enumerate() {
            self.put(queue, layer, &one);
        }
    }
    fn dressed(&self, layer: usize) -> Dressed {
        let size = (self.edge * self.edge * 4) as usize;
        let pixels = &self.pixels[layer * size..][..size];
        let name = &self.sprites[layer].0.name;
        let rule = self.rules.of(short(name));
        let mut maps = matter::made(&rule, self.edge, pixels);
        if let Some([normal, shine]) = self.given.get(name) {
            matter::given(&mut maps, normal.as_deref(), shine.as_deref());
        }
        let strongest = maps.matter.iter().skip(3).step_by(4).max();
        let glow = f32::from(*strongest.unwrap_or(&0)) / 255. * matter::BRIGHTEST;
        let mut levels = vec![maps];
        let mut n = self.edge;
        while n > 1 {
            levels.push(matter::halved(levels.last().unwrap(), n));
            n /= 2;
        }
        Dressed { levels, glow }
    }
    fn put(&mut self, queue: &g::Queue, layer: usize, one: &Dressed) {
        for (level, maps) in (0..).zip(&one.levels) {
            let [bumps, matter] = &self.maps;
            write(queue, bumps, level, layer as u32, 1, &maps.bumps);
            write(queue, matter, level, layer as u32, 1, &maps.matter);
        }
        self.glow[layer] = one.glow;
    }
    fn block(&self, name: &str) -> Option<usize> {
        let blocks = self.sprites.iter().take(self.mapped);
        blocks.into_iter().position(|s| s.0.name == name)
    }
    /// Take a map from a resource pack. Pixels are 0xAARRGGBB.
    pub fn give(
        &mut self,
        queue: &g::Queue,
        name: &str,
        shine: bool,
        size: [u32; 2],
        pixels: &[u8],
    ) {
        let whole = size[0] as usize * size[1] as usize * 4;
        if size.contains(&0) || pixels.len() != whole {
            return;
        }
        if let Some(layer) = self.block(name) {
            let maps = self.given.entry(name.into()).or_default();
            maps[usize::from(shine)] = Some(square(self.edge, size, pixels));
            let one = self.dressed(layer);
            self.put(queue, layer, &one);
        }
    }

    /// The sprite under a place on the sheet, from 0 to 1.
    pub fn find(&self, uv: [f32; 2]) -> Found<'_> {
        let at = [0, 1].map(|i| {
            let last = self.sheet[i] - 1;
            ((uv[i] * self.sheet[i] as f32).max(0.) as u32).min(last) / self.cell
        });
        let i = at[1] * self.sheet[0].div_ceil(self.cell) + at[0];
        let (sprite, kind, layer) = &self.sprites[self.grid[i as usize] as usize];
        Found {
            sheet: self.sheet,
            sprite,
            kind: *kind,
            layer: *layer,
        }
    }

    /// The middle of a picture on the sheet.
    #[cfg(test)]
    pub fn middle(&self, name: &str) -> Option<[f32; 2]> {
        let sprite = &self.sprites.iter().find(|s| s.0.name.ends_with(name))?.0;
        let place =
            |i: usize| (sprite.at[i] as f32 + sprite.size[i] as f32 / 2.) / self.sheet[i] as f32;
        Some([place(0), place(1)])
    }
    /// Where a sprite is in the list of images.
    pub fn number(&self, name: &str) -> Option<u32> {
        self.sprites.iter().find(|s| s.0.name == name).map(|s| s.2)
    }
    /// Show another frame of an animated picture. Pixels are 0xAARRGGBB.
    pub fn animate(&mut self, queue: &g::Queue, name: &str, size: [u32; 2], pixels: &[u8]) {
        let Some(&(.., layer)) = self.sprites.iter().find(|s| s.0.name == name) else {
            return;
        };
        if size.contains(&0) || pixels.len() != (size[0] * size[1] * 4) as usize {
            return;
        }
        let tile = levels(self.edge, size, |x, y| {
            let i = ((y * size[0] + x) * 4) as usize;
            let p = [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]];
            let [a, r, g, b] = u32::from_ne_bytes(p).to_be_bytes();
            [r, g, b, a]
        });
        for (level, bytes) in (0..).zip(&tile) {
            write(queue, &self.texture, level, layer, 1, bytes);
        }
        // What glows moves along. Large pictures would take too long.
        let i = layer as usize;
        if self.edge <= 32 && self.block(name) == Some(i) && !self.given.contains_key(name) {
            self.pixels[i * tile[0].len()..][..tile[0].len()].copy_from_slice(&tile[0]);
            let one = self.dressed(i);
            self.put(queue, i, &one);
        }
    }
}

struct Dressed {
    levels: Vec<Maps>,
    glow: f32,
}
fn whole(texture: &g::Texture) -> g::TextureView {
    texture.create_view(&g::TextureViewDescriptor {
        dimension: Some(g::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

pub struct Found<'a> {
    sheet: [u32; 2],
    sprite: &'a Sprite,
    pub kind: Kind,
    pub layer: u32,
}
impl Found<'_> {
    /// A place on the sheet as a place on this tile.
    pub fn place(&self, uv: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|i| {
            let on = uv[i] * self.sheet[i] as f32 - self.sprite.at[i] as f32;
            (on / self.sprite.size[i] as f32).clamp(0., 1.)
        })
    }
}

fn write(queue: &g::Queue, to: &g::Texture, level: u32, layer: u32, count: u32, bytes: &[u8]) {
    let edge = (to.width() >> level).max(1);
    queue.write_texture(
        g::TexelCopyTextureInfo {
            texture: to,
            mip_level: level,
            origin: g::Origin3d {
                x: 0,
                y: 0,
                z: layer,
            },
            aspect: g::TextureAspect::All,
        },
        bytes,
        g::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(edge * 4),
            rows_per_image: Some(edge),
        },
        g::Extent3d {
            width: edge,
            height: edge,
            depth_or_array_layers: count,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_say_what_moves_and_what_flows() {
        let kind = |n| Kind::of(&format!("minecraft:blocks/{n}"));
        assert_eq!(kind("leaves_oak"), Kind::Leaves);
        assert_eq!(kind("water_flow"), Kind::Water);
        assert_eq!(kind("lava_still"), Kind::Lava);
        assert_eq!(kind("glass_pane_top"), Kind::Glass);
        assert_eq!(kind("glass_red#3"), Kind::Glass);
        assert_eq!(
            short("minecraft:blocks/stone#mcpatcher/ctm/a.properties/4"),
            "stone"
        );
        assert_eq!(kind("fire_layer_0"), Kind::Fire);
        let soul = "minecraft:blocks/fire_layer_0#soul_fire_0";
        assert!(Kind::of(soul) == Kind::Fire && blue(soul));
        assert_eq!(kind("flower_rose"), Kind::Plant);
        assert_eq!(kind("flower_pot"), Kind::Plain);
        assert_eq!(Kind::of("minecraft:items/lava_bucket"), Kind::Plain);
    }

    #[test]
    fn small_versions_keep_the_color_of_what_is_there() {
        // Half of this tile is a hole.
        let half = |x: u32, _| {
            if x == 0 {
                [200, 100, 50, 255]
            } else {
                [9, 9, 9, 0]
            }
        };
        let all = levels(2, [2, 2], half);
        assert_eq!(all[0][4..8], [0; 4]);
        assert_eq!(all[1], [100, 50, 25, 127]);
        // Clear glass keeps its own color.
        let glass = levels(4, [1, 1], |_, _| [80, 90, 100, 60]);
        assert_eq!(glass[2], [80, 90, 100, 60]);
    }
}
