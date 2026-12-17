//! Capture three camera angles on an original synthetic scene. Supply a new output directory.
//! Append --shader-presets for a fixed-camera comparison or --shader-pack FILE.json PRESET
//! for an authored preview, optionally followed by --watch. Passes run before readback.
//! All imagery, including the sky, is meshed geometry. No HUD or post-readback painting.
use kestrel_scene::{
    Cells, EDGE, Palette, Region,
    gpu::{Camera, Renderer, Stats},
    lighting::{Optics, Volume},
    material::Materials,
    mesh::{mesh_lit, mesh_with_materials},
    shader::{MAX_PACK_BYTES, Pack, Prepared},
    stream::Ready,
};
use kestrel_studio::{capture, paint::Canvas};
use std::{
    collections::{BTreeMap, HashMap},
    error::Error,
    ffi::OsString,
    fs,
    io::Write,
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
#[path = "gallery/profiles.rs"]
mod profiles;
#[path = "gallery/timings.rs"]
mod timings;
#[path = "gallery/watch.rs"]
mod watch;
const SKY: u32 = 0xffdf9c;
const LIGHT: u32 = 0xfff8ad;
const GLASS: u32 = 0xffd686;
const TIMBER: u32 = 0x612f38;
const CEDAR: u32 = 0xcd6140;
const BRASS: u32 = 0xffb854;
const NEEDLES: [[u32; 3]; 3] = [
    [0xb73f37, 0xe87829, 0xffbd39],
    [0x226271, 0x288578, 0x99af59],
    [0x123c55, 0x146362, 0x209070],
];

// Deterministic variation, without a random stream tied to meshing order.
fn noise(x: i32, z: i32) -> i32 {
    let n = (x as u32).wrapping_mul(0xa22555b9) ^ (z as u32).wrapping_mul(0x9e3779b9);
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    ((n ^ (n >> 15)) & 0x7fff) as i32
}

fn rgb(c: u32) -> [u8; 4] {
    let [_, r, g, b] = c.to_be_bytes();
    [r, g, b, 255]
}

fn tint(color: &mut [u8; 4], target: u32, amount: f32) {
    for (a, b) in color.iter_mut().zip(rgb(target)) {
        *a = ((*a as f32) * (1. - amount) + (b as f32) * amount).round() as u8;
    }
}

struct Landscape {
    regions: BTreeMap<Region, Cells>,
    materials: HashMap<u32, u8>,
    palette: Palette,
    // A height field projected along the light direction, for baked cast shadows.
    shade: HashMap<(i32, i32), i32>,
}

impl Landscape {
    fn voxel(&mut self, x: i32, y: i32, z: i32, color: u32) {
        let next = u8::try_from(self.materials.len() + 1).expect("scene palette overflow");
        let id = *self.materials.entry(color).or_insert(next);
        self.palette[id as usize] = rgb(color);
        let region = [x, y, z].map(|v| v.div_euclid(EDGE as i32));
        let [i, j, k] = [x, y, z].map(|v| v.rem_euclid(EDGE as i32) as usize);
        self.regions
            .entry(region)
            .or_insert_with(|| [0; EDGE.pow(3)])[i + EDGE * (j + EDGE * k)] = id;
        if z > -90 && color != GLASS {
            self.shade
                .entry((x + y, z))
                .and_modify(|h| *h = (*h).max(y))
                .or_insert(y);
        }
    }

    fn block(&mut self, [x, y, z]: Region, [w, h, d]: Region, color: u32) {
        for i in x..x + w {
            for k in z..z + d {
                for j in y..y + h {
                    self.voxel(i, j, k, color);
                }
            }
        }
    }

    fn textures(&self) -> Result<Materials> {
        // Paired needles with gaps between the tips. Use the very same host
        // texture path as a selected pack, without any external image assets.
        let ids: Vec<_> = NEEDLES
            .iter()
            .flatten()
            .filter_map(|c| self.materials.get(c).copied())
            .collect();
        let mut png = Vec::new();
        let mut encoder = png::Encoder::new(&mut png, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        let rows = [
            0b11101110u8,
            0b01111100,
            0b11011111,
            0b11110111,
            0b10111101,
            0b01111111,
            0b11101110,
            0b11011101,
        ];
        let pixels: Vec<_> = (0..64)
            .flat_map(|i| {
                let shade = [255, 236, 222, 249][noise(i, 53) as usize % 4];
                let opaque = rows[i as usize / 8] & (1 << (i % 8)) != 0;
                [shade, shade, shade, if opaque { 255 } else { 0 }]
            })
            .collect();
        encoder.write_header()?.write_image_data(&pixels)?;
        let mut pane = Vec::new();
        let mut encoder = png::Encoder::new(&mut pane, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        // Faint diagonal highlights in warm panes, with a visible lantern behind.
        let samples: Vec<u8> = (0..64)
            .flat_map(|i| match i % 8 + i / 8 {
                5 | 6 => [255, 255, 255, 144],
                9 => [255, 247, 220, 104],
                _ => [255, 219, 171, 66],
            })
            .collect();
        encoder.write_header()?.write_image_data(&samples)?;
        let glass = self.materials[&GLASS];
        Ok(Materials::decode_with_alpha(
            ids.iter().map(|&id| (id, png.as_slice(), None)).chain([(
                glass,
                pane.as_slice(),
                None,
            )]),
            &ids,
            &[glass],
        )?)
    }

    // Solve a 64³ window around the lantern with a full region of padding
    // on each side. The rest of the distant scenery retains its baked palette.
    fn lantern_field(&self) -> Volume {
        let mut field = Volume::new([96; 3]).unwrap();
        for (&[rx, ry, rz], cells) in &self.regions {
            let origin = [rx + 5, ry, rz + 3];
            if !origin.iter().all(|&i| (0..6).contains(&i)) {
                continue;
            }
            let [x, y, z] = origin.map(|i| i as usize * EDGE);
            for (i, &id) in cells.iter().enumerate() {
                if id == 0 || id == self.materials[&GLASS] {
                    continue;
                }
                let cell = if id == self.materials[&LIGHT] {
                    Optics::new(15, 15).unwrap()
                } else {
                    Optics::SOLID
                };
                field.set(
                    [x + i % EDGE, y + i / EDGE % EDGE, z + i / EDGE.pow(2)],
                    cell,
                );
            }
        }
        field.solve();
        field
    }

    fn upload(&self, renderer: &mut Renderer, materials: &Materials) -> Result<()> {
        let lighting = self.lantern_field();
        for (&region, cells) in &self.regions {
            let neighbors = std::array::from_fn(|i| {
                let mut p = region;
                p[i / 2] += if i % 2 == 0 { -1 } else { 1 };
                self.regions.get(&p)
            });
            let [rx, ry, rz] = region;
            let start = [rx + 5, ry, rz + 3];
            let mut mesh = if start.iter().all(|&i| (1..5).contains(&i)) {
                let light = lighting.section(start.map(|i| i as usize * EDGE)).unwrap();
                mesh_lit(cells, &self.palette, neighbors, materials, &light)
            } else {
                mesh_with_materials(cells, &self.palette, neighbors, materials)
            };
            if mesh.indices.is_empty() && mesh.blended.is_empty() {
                continue;
            }
            for v in &mut mesh.vertices {
                let [x, y, z]: Region =
                    std::array::from_fn(|i| region[i] * EDGE as i32 + i32::from(v.position()[i]));
                if v.color == rgb(SKY) {
                    tint(
                        &mut v.color,
                        0xfa809f,
                        ((y - 48) as f32 / 40.).clamp(0., 1.),
                    );
                    tint(
                        &mut v.color,
                        0x575598,
                        ((y - 83) as f32 / 42.).clamp(0., 1.),
                    );
                    let distance = ((x * x + (y - 74).pow(2)) as f32).sqrt();
                    tint(&mut v.color, 0xffd575, (1. - distance / 57.).max(0.));
                } else if z > -90
                    && v.color[..3] != rgb(LIGHT)[..3]
                    && v.color[..3] != rgb(BRASS)[..3]
                {
                    // Average four samples to soften the edge of each projected shadow.
                    let shadow = [(0, 0), (-1, 0), (0, -1), (-1, -1)]
                        .into_iter()
                        .filter(|&(i, k)| {
                            self.shade
                                .get(&(x + y + i, z + k))
                                .is_some_and(|h| *h > y + 1)
                        })
                        .count();
                    tint(&mut v.color, 0x18245a, shadow as f32 * 0.11);
                    tint(&mut v.color, 0x9b92c8, (-z as f32 / 105.).clamp(0., 1.));
                }
            }
            renderer
                .upload(&Ready {
                    region,
                    revision: 1,
                    mesh,
                })
                .map_err(|e| format!("Upload {region:?} failed: {e:?}"))?;
        }
        Ok(())
    }

    fn horizon(&mut self) {
        self.block([-436, 0, -180], [1072, 160, 1], SKY);
        for dx in -15_i32..=15 {
            let r = ((240 - dx * dx) as f32).sqrt() as i32;
            self.block([dx, 74 - r, -175], [1, 2 * r + 1, 1], LIGHT);
        }
        for (x, y, w) in [
            (-224, 76, 43),
            (-207, 80, 25),
            (-12, 62, 44),
            (10, 65, 32),
            (63, 77, 22),
            (77, 78, 18),
        ] {
            self.block([x, y, -161], [w, 2, 1], 0xffd291);
        }
        // Distant birds silhouetted above the saddle.
        for (x, y) in [(-26, 66), (-39, 72), (-48, 68), (-55, 71)] {
            for i in -3_i32..=3 {
                self.voxel(x + i, y + i.abs() / 2, -122, 0x64334b);
            }
        }
        // Two receding ridges, the farther with snowcaps above the tree line.
        for x in -335..515 {
            let t = x as f32;
            let h = (43. + 14. * (t / 21.).sin() + 7. * (t / 8.).cos() + 4. * (t / 3.5).sin())
                as i32
                + noise(x, 0) % 3;
            let snow = (h - 53 + noise(x, 4) % 6).max(0);
            self.block([x, 0, -139], [1, h - snow, 1], 0xd298ab);
            self.block([x, h - snow, -139], [1, snow, 1], 0xffcfb5);
            let h = (26. + 7. * (t / 9.).sin() + 6. * (t / 5.).sin()) as i32 + noise(x, 13) % 5;
            self.block([x, 0, -98], [1, h, 1], 0x907ea9);
        }
    }

    fn pine(&mut self, x: i32, y: i32, z: i32, h: i32) {
        self.block([x, y, z], [1, h, 1], TIMBER);
        let leaves = NEEDLES[(noise(x, z) % 8).min(2) as usize];
        for i in 0..h - 2 {
            let r = ((i + 2) / 5 + i % 4 / 2).min(i);
            for dx in -r..=r {
                for dz in -r..=r {
                    if dx.abs() + dz.abs() <= r + r / 2
                        && (dx.abs() + dz.abs() < r || noise(x + dx, z + dz + i) % 7 != 0)
                    {
                        self.voxel(x + dx, y + h - i, z + dz, leaves[(2 - 3 * i / h) as usize]);
                    }
                }
            }
        }
    }

    fn valley(&mut self) {
        // Overlapping stepped outcrops, with flatter shelves near the lookout and stream.
        let islands = [
            (-29, 0, 30, 26, 28),
            (-48, -22, 36, 37, 32),
            (-61, 14, 23, 29, 19),
            (0, -13, 25, 27, 22),
            (38, -7, 20, 27, 21),
            (57, -21, 30, 42, 32),
            (61, 15, 18, 28, 13),
            (44, 47, 14, 13, 6),
            (-23, 53, 16, 12, 9),
            (-41, 51, 26, 14, 15),
            (-76, -53, 67, 29, 37),
            (-122, -58, 41, 48, 23),
            (-1, -67, 67, 21, 27),
            (90, -54, 58, 41, 51),
        ];
        let mut trees = Vec::new();
        for z in -97..116 {
            for x in -270..417 {
                let n = noise(x, z);
                let ripple = noise(x.div_euclid(4), z) % 18;
                let water = match ripple {
                    0 => 0x43c9d4,
                    1..=4 => 0x2396b7,
                    _ => 0x177399,
                };
                self.voxel(x, 0, z, water);
                if !(-154..=149).contains(&x) {
                    continue;
                }
                let roughness = noise(x.div_euclid(4), z.div_euclid(4)) % 4 - 2;
                let mut h = 0;
                for (cx, cz, w, d, top) in islands {
                    let dist =
                        ((x - cx) as f32 / w as f32).powi(2) + ((z - cz) as f32 / d as f32).powi(2);
                    let drop = ((dist - 0.25).max(0.) * top as f32 * 1.25) as i32;
                    h = h.max(top - drop + roughness);
                }
                if (x + 29).abs() <= 11 && z.abs() <= 11 {
                    h = 28;
                }
                if (26..=39).contains(&x) && (z - 3).abs() <= 4 {
                    h = h.max(21 + (x - 26) / 3);
                }
                if x.abs() <= 7 && (-22..=11).contains(&z) {
                    h = 22;
                }
                if x.abs() <= 8 && (12..32).contains(&z) {
                    h = 0;
                }
                if h <= 0 {
                    continue;
                }
                for y in 1..=h {
                    let rock = match (y + roughness).div_euclid(4).rem_euclid(4) {
                        0 => 0x62445e,
                        1 => 0x996273,
                        2 => 0xaf6862,
                        _ => 0x82526a,
                    };
                    let c = if y < h - 1 {
                        rock
                    } else if y < h {
                        0xad583e
                    } else if h <= 2 {
                        0xffb863
                    } else {
                        [0xf5a441, 0xe78233, 0xe78c31, 0xf6bd46][(n % 4) as usize]
                    };
                    self.voxel(x, y, z, c);
                }
                let clearing = (x + 29).abs() < 18 && z.abs() < 17
                    || x.abs() < 10 && z >= -26
                    || (-22..=40).contains(&x) && (z - 3).abs() < 6;
                if h > 3 && !clearing && n % 63 == 0 {
                    trees.push((x, h, z, 9 + noise(z, x) % 12));
                }
            }
        }
        for (x, y, z, h) in trees {
            self.pine(x, y, z, h);
        }
    }

    fn falls(&mut self) {
        for x in -6..=6 {
            let front = 12 + noise(x, 1) % 2;
            self.block([x, 23, -21], [1, 1, front + 22], 0x46c8d1);
            for y in 1..24 {
                let streak = (noise(x, 5) % 4 + noise(x, y / 6) % 2) as usize;
                let col = [0xbdfcf7, 0x6af2f4, 0x36c6f6, 0x68deff, 0xbbfaff][streak];
                self.block([x, y, 12], [1, 1, front - 11], col);
            }
        }
        for x in -10..=10 {
            for z in 12..25 {
                let r = (x * x + (z - 12) * (z - 12)) as f32;
                let n = noise(x, z);
                if r < 65. {
                    self.block([x, 1, z], [1, 1 + n % 3, 1], 0xd5fffd);
                } else if r < 100. || n % 4 == 0 {
                    self.voxel(x, 0, z, 0x6cf2ee);
                }
            }
        }
    }

    fn bridge(&mut self) {
        for x in -19_i32..=36 {
            let y = 24 + (x - 9).pow(2) / 160;
            self.block(
                [x, y, 1],
                [1, 1, 6],
                if x % 2 == 0 { CEDAR } else { 0xff9752 },
            );
            for z in [1, 6] {
                self.voxel(x, y - 1, z, TIMBER);
                self.voxel(x, y + 3, z, CEDAR);
                if (x - 2) % 5 == 0 {
                    self.block([x, y, z], [1, 4, 1], TIMBER);
                }
            }
        }
        for x in 33..=36 {
            self.block([x, 21, 1], [1, 7, 6], TIMBER);
        }
        for x in [-12, 27] {
            for z in [1, 6] {
                self.block([x, 1, z], [2, 33, 2], TIMBER);
                self.block([x, 33, z], [2, 2, 2], LIGHT);
                self.block([x, 35, z], [2, 1, 2], CEDAR);
            }
        }
    }

    fn lookout(&mut self) {
        let cx = -29;
        for x in [cx - 7, cx + 6] {
            for z in [-7, 6] {
                self.block([x, 29, z], [2, 18, 2], TIMBER);
                self.block([x, 29, z], [2, 2, 2], 0xc69385);
            }
        }
        for i in -6..=6 {
            for side in [-7, 7] {
                for dy in [i, -i] {
                    self.block([cx + i, 37 + dy, side], [1, 2, 1], 0xa04e33);
                    self.block([cx + side, 37 + dy, i], [1, 2, 1], 0xa04e33);
                }
            }
        }
        for (y, w, col) in [
            (44, 9, TIMBER),
            (45, 12, CEDAR),
            (46, 12, BRASS),
            (56, 11, TIMBER),
        ] {
            self.block([cx - w, y, -w], [2 * w + 1, 1, 2 * w + 1], col);
        }
        self.block([cx - 8, 47, -8], [17, 3, 17], CEDAR);
        self.block([cx - 3, 50, -3], [7, 1, 7], BRASS);
        self.block([cx - 2, 51, -2], [5, 4, 5], LIGHT);
        self.block([cx - 3, 55, -3], [7, 1, 7], BRASS);
        for side in [-1, 1] {
            for i in -12..=12 {
                let h = if i % 4 == 0 { 4 } else { 1 };
                self.block([cx + i, 51 - h, 12 * side], [1, h, 1], TIMBER);
                self.block([cx + 12 * side, 51 - h, i], [1, h, 1], TIMBER);
                if i.abs() <= 8 {
                    for y in 50..=55 {
                        let color = if i % 4 == 0 {
                            TIMBER
                        } else if y >= 54 {
                            BRASS
                        } else {
                            GLASS
                        };
                        self.voxel(cx + i, y, 8 * side, color);
                        self.voxel(cx + 8 * side, y, i, color);
                    }
                }
            }
        }
        // Access ladder and warm eaves.
        for dy in 29..46 {
            for x in [cx - 7, cx - 4] {
                self.voxel(x, dy, 9, 0xc77940);
            }
            if dy % 2 == 0 {
                self.block([cx - 6, dy, 9], [2, 1, 1], 0xffb768);
            }
        }
        for layer in 0..6 {
            let w = 11 - layer * 2;
            let color = if layer % 2 == 0 { 0xc9342c } else { 0xf25124 };
            self.block([cx - w, 57 + layer, -w], [2 * w + 1, 1, 2 * w + 1], color);
        }
        self.block([cx - 7, 58, -4], [2, 7, 2], TIMBER);
        self.block([cx, 63, 0], [1, 9, 1], TIMBER);
        self.block([cx + 1, 68, 0], [6, 4, 1], 0xff5027);
        self.block([cx + 3, 68, 0], [2, 4, 1], LIGHT);
        self.block([cx + 7, 67, 0], [4, 4, 1], 0xff6c2a);
    }
}

fn view(eye: [f64; 3], target: [f64; 3], degrees: f32) -> Camera {
    let [x, y, z]: [f32; 3] = std::array::from_fn(|i| (target[i] - eye[i]) as f32);
    Camera {
        eye,
        yaw: x.atan2(-z),
        pitch: y.atan2(x.hypot(z)),
        fov_y: degrees.to_radians(),
        near: 0.2,
        far: 800.,
    }
}

const SIZE: [u32; 2] = [1280, 720];
const SCRATCH_BUDGET: u64 = 96 << 20;
const USAGE: &str =
    "Usage: kestrel-shaders NEW_DIR [--shader-presets | --shader-pack FILE.json PRESET [--watch]]
       kestrel-shaders NEW_DIR --gpu-timings [FILE.json PRESET]
       kestrel-shaders --check FILE.json
       kestrel-shaders --save-profile DATA ID daylight|FILE.json PRESET [KEY=VALUE ...]
       kestrel-shaders --show-profile DATA ID
       kestrel-shaders --clear-profile DATA ID
       kestrel-shaders NEW_DIR --profile DATA ID [FILE.json]";

fn overview() -> Camera {
    view([57., 48., 144.], [-2., 31., 0.], 34.)
}

fn pack_path(file: &OsString) -> Result<&Path> {
    let path = Path::new(file);
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
    {
        return Err(USAGE.into());
    }
    Ok(path)
}

fn read_pack(file: &OsString) -> Result<Pack> {
    let bytes = kestrel_store::read_selected_file(pack_path(file)?, MAX_PACK_BYTES)?;
    Ok(Pack::parse(&bytes)?)
}

fn check(file: &OsString) -> Result<()> {
    let pack = read_pack(file)?;
    let settings = pack.settings();
    let mut report = String::new();
    for preset in &settings.presets {
        let prepared = pack.prepare(&preset.id, &Default::default(), SIZE, SCRATCH_BUDGET)?;
        let values = settings.resolve(&preset.id, &Default::default())?;
        report += &format!(
            "{} · {} passes · {} scratch bytes · {} planned texture reads\n",
            preset.id,
            prepared.passes(),
            prepared.bytes(),
            prepared.samples()
        );
        for page in &settings.pages {
            report += &format!("  {}\n", page.id);
            for c in &page.controls {
                let state = if settings.enabled(&c.id, &values) {
                    ""
                } else {
                    " (inactive)"
                };
                report += &format!("    {} = {}{}\n", c.id, values[&c.id], state);
                if let Some(choices) = &c.choices {
                    for (index, label) in choices.iter().enumerate() {
                        report += &format!("      {}={index}  {label:?}\n", c.id);
                    }
                } else if let (Some(min), Some(max), Some(step)) = (c.min, c.max, c.step) {
                    report += &format!("      Range {min} to {max}, step {step}\n");
                }
            }
        }
    }
    print!("Valid for {}x{} preview\n{report}", SIZE[0], SIZE[1]);
    Ok(())
}

struct Shot {
    id: &'static str,
    camera: Camera,
    shader: Option<Prepared>,
}

fn shots(options: &[OsString]) -> Result<Vec<Shot>> {
    let overview = overview();
    let preview = |pack: &Pack, id, preset: &str| -> Result<Shot> {
        Ok(Shot {
            id,
            camera: overview,
            shader: Some(pack.prepare(preset, &Default::default(), SIZE, SCRATCH_BUDGET)?),
        })
    };
    match options {
        [flag, data, id, files @ ..] if flag == "--profile" => {
            Ok(vec![profiles::shot(data, id, files)?])
        }
        [] => Ok([
            ("overview", overview),
            ("detail", view([10., 58., 76.], [-25., 49., 0.], 36.)),
            ("wide", view([-88., 65., 162.], [-1., 27., 0.], 38.)),
        ]
        .into_iter()
        .map(|(id, camera)| Shot {
            id,
            camera,
            shader: None,
        })
        .collect()),
        [flag] if flag == "--shader-presets" || flag == "--gpu-timings" => {
            let pack = Pack::builtin()?;
            ["potato", "competitive", "balanced", "cinematic"]
                .into_iter()
                .map(|id| preview(&pack, id, id))
                .collect()
        }
        [flag, file, preset] if flag == "--shader-pack" || flag == "--gpu-timings" => {
            let pack = read_pack(file)?;
            // Never construct an output filename from a user-supplied identifier.
            Ok(vec![preview(
                &pack,
                "preview",
                preset.to_str().ok_or(USAGE)?,
            )?])
        }
        _ => Err(USAGE.into()),
    }
}

struct Preview {
    gpu: capture::Offscreen,
    renderer: Renderer,
    canvas: Canvas,
}

impl Preview {
    fn new() -> Result<Self> {
        Self::with_device(capture::Offscreen::new()?)
    }
    fn with_device(gpu: capture::Offscreen) -> Result<Self> {
        let mut world = Landscape {
            regions: BTreeMap::new(),
            materials: HashMap::new(),
            palette: [[0; 4]; 256],
            shade: HashMap::new(),
        };
        world.horizon();
        world.valley();
        world.falls();
        world.bridge();
        world.lookout();

        let mut renderer = Renderer::new(gpu.device(), capture::FORMAT);
        let materials = world.textures()?;
        renderer.set_materials(gpu.queue(), &materials);
        world.upload(&mut renderer, &materials)?;
        let mut canvas = Canvas::new();
        canvas.reset(SIZE[0], SIZE[1]);
        Ok(Self {
            gpu,
            renderer,
            canvas,
        })
    }
}

type Cost = (usize, u64, u64);

fn cost(prepared: &Prepared) -> Cost {
    (prepared.passes(), prepared.bytes(), prepared.samples())
}

fn render(
    gpu: &mut capture::Offscreen,
    renderer: &mut Renderer,
    canvas: &Canvas,
    camera: Camera,
    expected: Option<Cost>,
) -> Result<(Vec<u8>, Stats)> {
    let mut stats = Stats::default();
    let (pixels, _) = gpu.readback_with(canvas, |queue, encoder, target, size| {
        stats = renderer
            .render(queue, encoder, target, size, camera)
            .map_err(|e| format!("Render failed: {e:?}"))?;
        Ok(true)
    })?;
    let encoded = (stats.post_passes, stats.post_bytes, stats.post_samples);
    if stats.post_bypassed || expected.unwrap_or_default() != encoded {
        return Err("Shader plan did not match the encoded frame".into());
    }
    if stats.blended_draws == 0 || pixels.as_chunks::<4>().0.iter().any(|p| p[3] != 255) {
        return Err("Incomplete preview frame".into());
    }
    Ok((pixels, stats))
}

fn write_png(dest: impl Write, pixels: &[u8]) -> Result<()> {
    let mut png = png::Encoder::new(dest, SIZE[0], SIZE[1]);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    let mut writer = png.write_header()?;
    writer.write_image_data(pixels)?;
    writer.finish()?;
    Ok(())
}

pub fn main() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.first().and_then(|s| s.to_str()) {
        Some("--save-profile" | "--clear-profile" | "--show-profile") => {
            return profiles::command(&args);
        }
        Some("--help" | "-h") => {
            println!("{USAGE}");
            return Ok(());
        }
        _ => (),
    }
    if let [flag, file] = args.as_slice()
        && flag == "--check"
    {
        return check(file);
    }
    let [folder, options @ ..] = args.as_slice() else {
        return Err(USAGE.into());
    };
    if folder.as_encoded_bytes().starts_with(b"--") {
        return Err(USAGE.into());
    }
    let dir = Path::new(folder);
    if let [flag, file, preset, follow] = options
        && flag == "--shader-pack"
        && follow == "--watch"
    {
        return watch::run(dir, pack_path(file)?, preset.to_str().ok_or(USAGE)?);
    }
    let shots = shots(options)?;
    let profile = options.first().is_some_and(|flag| flag == "--gpu-timings");
    let compare = shots.len() > 1 && shots[0].shader.is_some();
    kestrel_store::check_new_file(dir)?;
    fs::create_dir(dir)?;
    let Preview {
        mut renderer,
        mut gpu,
        canvas,
    } = if profile {
        Preview::with_device(capture::Offscreen::profiling()?)?
    } else {
        Preview::new()?
    };
    let mut timings = profile.then(|| timings::Report::new(&gpu)).transpose()?;
    let mut frames = Vec::new();
    let mut previous = Vec::new();
    for Shot { id, camera, shader } in shots {
        let effects = shader
            .as_ref()
            .map(|s| s.effects().to_vec())
            .unwrap_or_default();
        let expected = shader.as_ref().map(cost);
        if let Some(prepared) = shader {
            renderer.set_shader(prepared)?;
        }
        let (pixels, stats) = render(&mut gpu, &mut renderer, &canvas, camera, expected)?;
        if let Some(report) = &mut timings {
            report.record(
                &mut gpu,
                &mut renderer,
                &canvas,
                timings::Reference {
                    id,
                    camera,
                    effects: &effects,
                    pixels: &pixels,
                    stats: &stats,
                },
            )?;
        }
        let mut metrics = String::new();
        if let Some((passes, bytes, samples)) = expected {
            eprintln!(
                "{id}: {passes} post passes, {bytes} scratch bytes, {samples} texture samples"
            );
            metrics = format!(r#","passes":{passes},"scratch_bytes":{bytes},"samples":{samples}"#);
        }
        if let Some((other, _)) = previous.iter().find(|(_, data)| data == &pixels) {
            return Err(format!("Identical pixels for {id} and {other}").into());
        }
        let file = fs::File::create_new(dir.join(format!("{id}.png")))?;
        write_png(file, &pixels)?;
        if compare {
            previous.push((id, pixels));
        }
        let Stats {
            draws,
            triangles,
            culled,
            resident_bytes,
            ..
        } = stats;
        frames.push(format!(r#"{{"id":"{id}","draws":{draws},"triangles":{triangles},"culled":{culled},"resident_bytes":{resident_bytes}{metrics}}}"#));
    }
    let mut summary = fs::File::create_new(dir.join("summary.json"))?;
    writeln!(summary, "{{\"frames\":[{}]}}", frames.join(","))?;
    if let Some(report) = timings {
        report.save(dir)?;
    }
    Ok(())
}
