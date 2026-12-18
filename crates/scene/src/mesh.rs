//! Greedy solid and cutout geometry plus sortable unit faces for translucent cells.
use super::{Cells, EDGE, Mesh, Palette, Vertex};
use crate::lighting::Section;
use crate::material::{Coverage, Materials};
use std::ops::Range;

const STRIDE: [usize; 3] = [1, EDGE, EDGE * EDGE];
type Plane = [u16; EDGE];
const _: () = assert!(EDGE == u16::BITS as usize);

// Along one axis, a line of 16 cells contains at most 8 solid runs.
// Each exposes at most two ends. Neighbors and merging only remove faces.
const MAX_SOLID_FACES: usize = 3 * EDGE * EDGE * 2 * EDGE.div_ceil(2);
const _: () = assert!(MAX_SOLID_FACES * 4 <= Mesh::PAGE_VERTICES);
// A cutout may reveal any face behind it, even across a region boundary.
pub(crate) const MAX_FACES: usize = 6 * EDGE.pow(3);

/// Build a local-space indexed mesh with outward CCW faces. Neighbors are in
/// -X, +X, -Y, +Y, -Z, +Z order. Missing neighbors leave the boundary exposed.
/// Rebuild both sides of a seam if its occupancy changes.
pub fn mesh(cells: &Cells, palette: &Palette, neighbors: [Option<&Cells>; 6]) -> Mesh {
    extract(cells, palette, neighbors, Coverage::default(), None)
}

/// Low-level renderer users must remesh when the host changes coverage rules.
/// The session API handles this automatically.
pub fn mesh_with_materials(
    cells: &Cells,
    palette: &Palette,
    neighbors: [Option<&Cells>; 6],
    materials: &Materials,
) -> Mesh {
    extract(cells, palette, neighbors, materials.coverage, None)
}

/// Split greedy runs at changes in the light falling on each exposed face.
pub fn mesh_lit(
    cells: &Cells,
    palette: &Palette,
    neighbors: [Option<&Cells>; 6],
    materials: &Materials,
    lighting: &Section,
) -> Mesh {
    extract(
        cells,
        palette,
        neighbors,
        materials.coverage,
        Some(lighting),
    )
}

pub(crate) fn extract(
    cells: &Cells,
    palette: &Palette,
    neighbors: [Option<&Cells>; 6],
    coverage: Coverage,
    lighting: Option<&Section>,
) -> Mesh {
    let mut output = Mesh::default();
    if cells.iter().any(|&id| id != 0) {
        if coverage == Coverage::default() {
            sweep::<0, false>(&mut output, cells, palette, neighbors, coverage, lighting);
            sweep::<1, false>(&mut output, cells, palette, neighbors, coverage, lighting);
            sweep::<2, false>(&mut output, cells, palette, neighbors, coverage, lighting);
        } else {
            sweep::<0, true>(&mut output, cells, palette, neighbors, coverage, lighting);
            sweep::<1, true>(&mut output, cells, palette, neighbors, coverage, lighting);
            sweep::<2, true>(&mut output, cells, palette, neighbors, coverage, lighting);
        }
    }
    output
}

#[derive(Default)]
struct Occupancy {
    present: Plane,
    opaque: Plane,
}

// Pack one bit per cell. Cyclic axes ensure column × row points along +D.
// Specializing D keeps all three strides constant in the innermost loops.
fn occupancy<const D: usize, const MASKED: bool>(
    cells: &Cells,
    depth: usize,
    coverage: Coverage,
) -> Occupancy {
    let du = STRIDE[(D + 1) % 3];
    let dv = STRIDE[(D + 2) % 3];
    let mut plane = Occupancy::default();
    for row in 0..EDGE {
        let start = depth * STRIDE[D] + row * dv;
        let mut present = 0;
        let mut open = 0;
        for col in 0..EDGE {
            let id = cells[start + col * du];
            present |= u16::from(id != 0) << col;
            if MASKED {
                open |= u16::from(coverage.contains(id)) << col;
            }
        }
        plane.present[row] = present;
        plane.opaque[row] = present & !open;
    }
    plane
}

fn sweep<const D: usize, const MASKED: bool>(
    output: &mut Mesh,
    cells: &Cells,
    palette: &Palette,
    neighbors: [Option<&Cells>; 6],
    coverage: Coverage,
    lighting: Option<&Section>,
) {
    // Slide over three planes. Alpha cells contribute geometry at their own
    // depth, but only the opaque mask can hide faces on adjacent planes.
    let mut before = neighbors[2 * D].map_or([0; EDGE], |n| {
        occupancy::<D, MASKED>(n, EDGE - 1, coverage).opaque
    });
    let mut here = occupancy::<D, MASKED>(cells, 0, coverage);

    let du = STRIDE[(D + 1) % 3];
    let dv = STRIDE[(D + 2) % 3];
    for depth in 0..EDGE {
        let after = if depth + 1 < EDGE {
            occupancy::<D, MASKED>(cells, depth + 1, coverage)
        } else {
            neighbors[2 * D + 1].map_or_else(Occupancy::default, |n| {
                occupancy::<D, MASKED>(n, 0, coverage)
            })
        };
        for (positive, adjacent) in [(false, &before), (true, &after.opaque)] {
            let mut exposed: Plane = std::array::from_fn(|r| here.present[r] & !adjacent[r]);
            for row in 0..EDGE {
                while exposed[row] != 0 {
                    let col = exposed[row].trailing_zeros() as usize;
                    let start = depth * STRIDE[D] + row * dv + col * du;
                    let id = cells[start];
                    let side = 2 * D + usize::from(positive);
                    let light = lighting.map(|l| l.face(start, side));
                    let matches =
                        |i: usize| cells[i] == id && lighting.map(|l| l.face(i, side)) == light;
                    let mut color = palette[id as usize];
                    if let Some(code) = light {
                        color[3] = code;
                    }
                    let mut face = Vertex {
                        packed: [0; 3],
                        material: id,
                        color,
                    };
                    if lighting.is_some() {
                        face.packed[0] = 128;
                    }
                    if MASKED && coverage.blended(id) {
                        exposed[row] &= !(1 << col);
                        let other = if positive && depth == EDGE - 1 {
                            neighbors[side].map_or(0, |n| n[start - depth * STRIDE[D]])
                        } else if !positive && depth == 0 {
                            neighbors[side].map_or(0, |n| n[start + (EDGE - 1) * STRIDE[D]])
                        } else if positive {
                            cells[start + STRIDE[D]]
                        } else {
                            cells[start - STRIDE[D]]
                        };
                        if other != id {
                            let mut packed = [0; 3];
                            packed[D] = depth as u8 | if positive { 64 } else { 0 };
                            packed[(D + 1) % 3] = col as u8 | 32;
                            packed[(D + 2) % 3] = row as u8 | 32;
                            packed[0] |= face.packed[0];
                            output.blended.push(Vertex { packed, ..face });
                        }
                        continue;
                    }
                    let run = (exposed[row] >> col).trailing_ones() as usize;
                    let mut width = 1;
                    while width < run && matches(start + width * du) {
                        width += 1;
                    }

                    // Grow down while an entire run of this material remains.
                    let span = (u16::MAX >> (EDGE - width)) << col;
                    exposed[row] &= !span;
                    let mut end = row + 1;
                    while end < EDGE && exposed[end] & span == span {
                        let next = start + (end - row) * dv;
                        if !(0..width).all(|i| matches(next + i * du)) {
                            break;
                        }
                        exposed[end] &= !span;
                        end += 1;
                    }
                    quad::<D>(output, depth, positive, col..col + width, row..end, face);
                }
            }
        }
        before = here.opaque;
        here = after;
    }
}

fn quad<const D: usize>(
    output: &mut Mesh,
    depth: usize,
    positive: bool,
    cols: Range<usize>,
    rows: Range<usize>,
    face: Vertex,
) {
    let plane = (depth + usize::from(positive)) as u8 | if positive { 64 } else { 0 };
    let vertex = |col, row| {
        let mut packed = [0; 3];
        packed[D] = plane;
        packed[(D + 1) % 3] = col as u8 | 32;
        packed[(D + 2) % 3] = row as u8 | 32;
        packed[0] |= face.packed[0];
        Vertex { packed, ..face }
    };
    debug_assert!(output.vertices.len() < MAX_FACES * 4);
    let base = (output.vertices.len() % Mesh::PAGE_VERTICES) as u16;
    if output.vertices.is_empty() {
        // Fit an isolated solid in one allocation per buffer. Fully occluded
        // volumes never reach this point and leave both vectors unallocated.
        output.vertices.reserve(6 * 4);
        output.indices.reserve(6 * 6);
    }
    output.vertices.extend([
        vertex(cols.start, rows.start),
        vertex(cols.end, rows.start),
        vertex(cols.end, rows.end),
        vertex(cols.start, rows.end),
    ]);
    let order = if positive {
        [0, 1, 2, 0, 2, 3]
    } else {
        [0, 2, 1, 0, 3, 2]
    };
    output.indices.extend(order.map(|i| base + i));
}
#[cfg(test)]
mod tests {
    use super::*;

    const EMPTY: Cells = [0; EDGE * EDGE * EDGE];

    fn index([x, y, z]: [usize; 3]) -> usize {
        x + EDGE * (y + EDGE * z)
    }

    // Slow oracle: walk each non-empty cell and inspect six individual neighbors.
    fn reference(
        cells: &Cells,
        neighbors: [Option<&Cells>; 6],
        coverage: Coverage,
    ) -> Vec<[u8; 6]> {
        let mut faces = vec![[0; 6]; cells.len()];
        for (i, &id) in cells.iter().enumerate().filter(|&(_, id)| *id != 0) {
            for (side, neighbor) in neighbors.iter().enumerate() {
                let mut p = [i % EDGE, i / EDGE % EDGE, i / (EDGE * EDGE)];
                let axis = side / 2;
                let delta = if side % 2 == 0 { -1 } else { 1 };
                let q = p[axis] as isize + delta;
                let other = if (0..EDGE as isize).contains(&q) {
                    cells
                } else {
                    neighbor.unwrap_or(&EMPTY)
                };
                p[axis] = q.rem_euclid(EDGE as isize) as usize;
                let neighbor_id = other[index(p)];
                if neighbor_id == 0
                    || (coverage.contains(neighbor_id)
                        && !(coverage.blended(id) && neighbor_id == id))
                {
                    faces[i][side] = id;
                }
            }
        }
        faces
    }

    fn check(cells: &Cells, neighbors: [Option<&Cells>; 6]) -> usize {
        check_with(cells, neighbors, Coverage::default())
    }

    fn check_with(cells: &Cells, neighbors: [Option<&Cells>; 6], coverage: Coverage) -> usize {
        let palette = std::array::from_fn(|i| [i as u8, 255 - i as u8, 31, 255]);
        let m = extract(cells, &palette, neighbors, coverage, None);
        let mut faces = reference(cells, neighbors, coverage);
        let count = m.vertices.len() / 4;
        assert_eq!(m.vertices.len(), 4 * count);
        assert_eq!(m.indices.len(), 6 * count);
        for (n, corners) in m.vertices.as_chunks::<4>().0.iter().enumerate() {
            let Vertex {
                material, color, ..
            } = corners[0];
            let origin = corners[0].position();
            let normal = corners[0].normal();
            let axis = normal.iter().position(|x| x.abs() == 1).unwrap();
            let positive = normal[axis] > 0;
            let side = 2 * axis + usize::from(positive);
            let u = (axis + 1) % 3;
            let v = (axis + 2) % 3;
            assert_eq!([normal[u], normal[v]], [0; 2]);
            let far = corners[2].position();
            assert!(far[u] > origin[u] && far[v] > origin[v]);
            for (k, vertex) in corners.iter().enumerate() {
                assert_eq!(vertex.normal(), normal);
                assert_eq!(vertex.material, material);
                assert_eq!(vertex.color, color);
                let p = vertex.position();
                assert!(p.iter().all(|&x| usize::from(x) <= EDGE));
                assert_eq!(p[axis], origin[axis]);
                assert_eq!(p[u], if k == 1 || k == 2 { far[u] } else { origin[u] });
                assert_eq!(p[v], if k >= 2 { far[v] } else { origin[v] });
            }

            // The triangles must share the diagonal and wind outward, even
            // on the negative sides. Test the actual indexed geometry.
            for (t, tri) in m.indices[n * 6..n * 6 + 6]
                .as_chunks::<3>()
                .0
                .iter()
                .enumerate()
            {
                let [a, b, c] = std::array::from_fn(|j| {
                    let i = tri[j] as usize + (4 * n / Mesh::PAGE_VERTICES) * Mesh::PAGE_VERTICES;
                    assert_eq!(i / 4, n);
                    m.vertices[i].position().map(i32::from)
                });
                for k in [0, 2, 1 + 2 * t] {
                    assert!(tri.contains(&((4 * n + k) as u16)));
                }
                let cross = (b[u] - a[u]) * (c[v] - a[v]) - (b[v] - a[v]) * (c[u] - a[u]);
                assert!(cross * i32::from(normal[axis]) > 0);
            }

            // Consume each expected unit face once. Duplicates read back zero.
            let mut p = origin.map(|x| x as usize);
            p[axis] = p[axis].checked_sub(usize::from(positive)).unwrap();
            assert!(p[axis] < EDGE);
            for col in origin[u] as usize..far[u] as usize {
                for row in origin[v] as usize..far[v] as usize {
                    p[u] = col;
                    p[v] = row;
                    let id = std::mem::take(&mut faces[index(p)][side]);
                    assert_ne!(id, 0, "unexpected face at {p:?} side {side}");
                    assert_eq!(color, palette[id as usize]);
                    assert_eq!(material, id);
                }
            }
        }
        for face in &m.blended {
            let p = face.position().map(usize::from);
            let normal = face.normal();
            let axis = normal.iter().position(|x| x.abs() == 1).unwrap();
            let side = 2 * axis + usize::from(normal[axis] > 0);
            let id = std::mem::take(&mut faces[index(p)][side]);
            assert!(
                coverage.blended(id),
                "unexpected blend at {p:?} side {side}"
            );
            assert_eq!(face.material, id);
            assert_eq!(face.color, palette[id as usize]);
        }
        assert!(faces.iter().all(|f| *f == [0; 6]), "missing faces");
        count
    }

    #[test]
    fn full_planes_merge_and_solid_seams_disappear() {
        let solid = [1; EMPTY.len()];
        assert_eq!(check(&EMPTY, [Some(&solid); 6]), 0);
        assert_eq!(check(&solid, [None; 6]), 6);
        assert_eq!(check(&solid, [Some(&solid); 6]), 0);
        for side in 0..6 {
            let mut neighbors = [None; 6];
            neighbors[side] = Some(&solid);
            assert_eq!(check(&solid, neighbors), 5);
        }
    }

    #[test]
    fn alpha_masks_match_solid_geometry_and_keep_seams_visible_on_all_axes() {
        let coverage = Coverage::from_lists(&[64], &[127, 192]).unwrap();
        let solid = [1; EMPTY.len()];
        let palette = [[255; 4]; 256];
        let neighbors = [Some(&solid), None, None, Some(&solid), Some(&solid), None];
        assert_eq!(
            mesh(&solid, &palette, neighbors),
            extract(&solid, &palette, neighbors, coverage, None)
        );

        // Every opaque boundary face remains visible behind glass or leaves.
        let leaves = [64; EMPTY.len()];
        let glass = [127; EMPTY.len()];
        for neighbor in [&leaves, &glass] {
            assert_eq!(check_with(&solid, [Some(neighbor); 6], coverage), 6);
        }
        // The seam between identical glass volumes disappears.
        assert_eq!(check_with(&glass, [Some(&glass); 6], coverage), 0);
    }

    #[test]
    fn materials_and_interior_cavities_split_rectangles() {
        let mut cells = [1; EMPTY.len()];
        cells[index([7, 5, 9])] = 0;
        assert_eq!(check(&cells, [None; 6]), 12);
        cells[index([7, 5, 9])] = 1;
        cells[..EDGE * EDGE * 4].fill(255);
        assert_eq!(check(&cells, [None; 6]), 10);
        for z in 0..EDGE {
            cells[index([4, 8, z])] = 0;
        }
        check(&cells, [None; 6]);
    }

    #[test]
    fn deterministic_mixed_occupancy_and_asymmetric_neighbors() {
        let mut seed = 0xf061_9ca7u32;
        for density in [4, 63, 127, 193, 251] {
            let mut sample = || -> Cells {
                std::array::from_fn(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 17;
                    seed ^= seed << 5;
                    if (seed as u8) < density {
                        1 + ((seed >> 8) % 3) as u8
                    } else {
                        0
                    }
                })
            };
            let cells = sample();
            let borders: [Cells; 6] = std::array::from_fn(|_| sample());
            check(&cells, borders.each_ref().map(Some));
            check_with(
                &cells,
                borders.each_ref().map(Some),
                Coverage::new(&[1, 3]).unwrap(),
            );
            check_with(
                &cells,
                borders.each_ref().map(Some),
                Coverage::from_lists(&[1], &[3]).unwrap(),
            );
        }
    }

    fn checkerboard() -> Cells {
        std::array::from_fn(|i| ((i % EDGE + i / EDGE % EDGE + i / (EDGE * EDGE)) % 2) as u8)
    }

    #[test]
    fn isolated_checkerboard_cells_retain_every_face() {
        assert_eq!(check(&checkerboard(), [None; 6]), MAX_SOLID_FACES);
        let worst = mesh(&checkerboard(), &[[255; 4]; 256], [None; 6]);
        assert_eq!(worst.indices.iter().copied().max(), Some(49_151));
        assert_eq!(worst.upload_bytes(), 540_684);
    }

    #[test]
    fn alternating_cutouts_preserve_all_faces_across_index_pages() {
        let cells = checkerboard().map(|id| id + 1);
        let mask = Coverage::new(&[1, 2]).unwrap();
        assert_eq!(check_with(&cells, [Some(&cells); 6], mask), MAX_FACES);
        assert_eq!(
            extract(&cells, &[[255; 4]; 256], [None; 6], mask, None).upload_bytes(),
            1_081_356
        );
    }

    #[test]
    #[ignore = "local timing probe, run optimized with --ignored --nocapture"]
    fn mesh_cost() {
        use std::{hint::black_box, time::Instant};

        let palette = [[255; 4]; 256];
        let solid = [1; EMPTY.len()];
        let terraces = std::array::from_fn(|i| {
            u8::from(i / EDGE % EDGE <= (i % EDGE + i / (EDGE * EDGE)) / 3)
        });
        let checkerboard = checkerboard();
        for (label, cells) in [
            ("solid", &solid),
            ("terraces", &terraces),
            ("checkerboard", &checkerboard),
        ] {
            let run = || {
                black_box(mesh(black_box(cells), &palette, [None; 6]))
                    .indices
                    .len()
                    / 6
            };
            let quads = run();
            for _ in 0..16 {
                assert_eq!(run(), quads);
            }
            let samples: [_; 5] = std::array::from_fn(|_| {
                let start = Instant::now();
                for _ in 0..256 {
                    assert_eq!(run(), quads);
                }
                start.elapsed() / 256
            });
            eprintln!("{label}, {quads} quads, time per mesh {samples:?}");
        }
    }
}
