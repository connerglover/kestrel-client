//! Read one or two synthetic room maps from stdin, x varying fastest.
//! Reuse the same volume for edits. Emit block, sky and occupancy bytes per cell.
use kestrel_scene::lighting::{Optics, Volume};
use std::io::{self, Read, Write};

const SIDE: usize = 17;
const CELLS: usize = SIDE.pow(3);

fn position(i: usize) -> [usize; 3] {
    [i % SIDE, i / SIDE % SIDE, i / (SIDE * SIDE)]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut maps = Vec::new();
    io::stdin()
        .take((2 * CELLS + 1) as u64)
        .read_to_end(&mut maps)?;
    if maps.len() != CELLS && maps.len() != 2 * CELLS {
        return Err("expected one or two 17³ maps".into());
    }

    let mut room = Volume::new([SIDE; 3]).ok_or("invalid room size")?;
    let mut previous = [b'.'; CELLS];
    let mut results = Vec::with_capacity(3 * maps.len());
    for map in maps.as_chunks::<CELLS>().0 {
        for (i, &cell) in map.iter().enumerate() {
            if previous[i] == cell {
                continue;
            }
            let optics = match cell {
                b'.' => Optics::AIR,
                b'#' => Optics::SOLID,
                b'G' => Optics::new(0, 0).ok_or("invalid glass")?,
                b'W' => Optics::new(3, 0).ok_or("invalid water")?,
                b'T' => Optics::new(0, 14).ok_or("invalid torch")?,
                b'L' => Optics::new(15, 15).ok_or("invalid lamp")?,
                _ => return Err("unknown synthetic material".into()),
            };
            if !room.set(position(i), optics) {
                return Err("invalid cell position".into());
            }
            previous[i] = cell;
        }
        room.solve();
        for (i, &cell) in previous.iter().enumerate() {
            let light = room.light(position(i)).ok_or("missing light sample")?;
            // Glass and air have identical optics, but only glass is occupied.
            results.extend([light.block, light.sky, u8::from(cell != b'.')]);
        }
    }
    io::stdout().write_all(&results)?;
    Ok(())
}
