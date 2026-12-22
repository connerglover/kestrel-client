//! Build only the trusted fallback face. No font parser ships in Studio.
//! Arbitrary theme fonts require a separate isolated path.
use std::{env, fmt::Write as _, fs, path::PathBuf};

const WIDTH: usize = 1024;
const HEIGHT: usize = 512;
const CELL: usize = 64;
const BASE: f32 = 40.;
const EXTRA: &str = "–←→↑↓×−·✓⌘›‹▲▼⊕◉●○…↩↪↔⌃⌄◆";

fn main() {
    println!("cargo:rerun-if-changed=Manrope-Semibold.ttf");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let font = fontdue::Font::from_bytes(
        include_bytes!("Manrope-Semibold.ttf").as_slice(),
        fontdue::FontSettings::default(),
    )
    .expect("bundled OFL typeface");
    let mut atlas = vec![0u8; WIDTH * HEIGHT];
    let mut metrics = format!(
        "const EXTRA:&str={EXTRA:?};\nconst BASE:f32={BASE:?};\nconst WIDTH:u32={WIDTH};\nconst HEIGHT:u32={HEIGHT};\nstatic GLYPHS:&[Glyph]=&[\n"
    );
    for (i, ch) in (' '..='~').chain(EXTRA.chars()).enumerate() {
        let (m, bytes) = font.rasterize(ch, BASE);
        let x = i % (WIDTH / CELL) * CELL + 2;
        let y = i / (WIDTH / CELL) * CELL + 2;
        assert!(m.width < CELL - 3 && m.height < CELL - 3 && y + m.height < HEIGHT);
        for row in 0..m.height {
            let from = row * m.width;
            let dest = (y + row) * WIDTH + x;
            atlas[dest..dest + m.width].copy_from_slice(&bytes[from..from + m.width]);
        }
        let uv = [
            x as f32 / WIDTH as f32,
            y as f32 / HEIGHT as f32,
            m.width as f32 / WIDTH as f32,
            m.height as f32 / HEIGHT as f32,
        ];
        writeln!(
            metrics,
            "Glyph{{width:{},height:{},xmin:{},ymin:{},advance_width:{:?},uv:{uv:?}}},",
            m.width, m.height, m.xmin, m.ymin, m.advance_width
        )
        .unwrap();
    }
    metrics.push_str("];\n");
    fs::write(out.join("studio-glyphs.rs"), metrics).unwrap();
    fs::write(out.join("studio-atlas.bin"), atlas).unwrap();
}
