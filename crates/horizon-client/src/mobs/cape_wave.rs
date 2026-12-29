//! Capes that hang like cloth, as in Kestrel's `Capes.java`.
use crate::mesher::Vertex;
use kestrel_seam::shared;
use std::{sync::LazyLock, time::Instant};

static BEGAN: LazyLock<Instant> = LazyLock::new(Instant::now);
const ROWS: usize = 16;

/// How far the cape is out at this part of its length, in its own pixels. The top is sewn on.
/// Below it, waves run down and get larger.
fn out_at(down: f32, time: f32, moved: f32) -> f32 {
    (time - down * 5.).sin() * down * (0.5 + moved.min(0.4) * 4.)
}
/// Bends the cape that was just drawn, a box of 10 by 16 by 1 pixels. `uv` is its picture and
/// `moved` how far who wears it came in the last tick.
pub(super) fn wave(all: &mut Vec<Vertex>, from: usize, uv: [f32; 4], moved: f32) {
    let much = shared::CAPES.num();
    // A resource pack may have a cape of another shape.
    if much <= 0. || all.len() != from + 24 {
        return;
    }
    let time = (BEGAN.elapsed().as_secs_f64() * 5.5 % std::f64::consts::TAU) as f32;
    bend(all, from, uv, |down| out_at(down, time, moved) * much);
}
fn bend(all: &mut Vec<Vertex>, from: usize, uv: [f32; 4], out: impl Fn(f32) -> f32) {
    let quads: Vec<[Vertex; 4]> = all.drain(from..).collect::<Vec<_>>().as_chunks().0.to_vec();
    // Where a corner is in the picture, in the cape's pixels.
    let spot = |v: &Vertex| {
        [
            (v.uv[0] - uv[0]) / (uv[2] - uv[0]) * 64.,
            (v.uv[1] - uv[1]) / (uv[3] - uv[1]) * 32.,
        ]
    };
    let mean = |q: &[Vertex; 4], i: usize| q.iter().map(|v| spot(v)[i]).sum::<f32>() / 4.;
    let place = |v: &Vertex| glam::Vec3::from(v.pos);
    // The outer side, whose length and direction all others follow.
    let long = |q: &&[Vertex; 4]| mean(q, 1) > 2.;
    let Some(outer) = quads
        .iter()
        .find(|q| long(q) && (mean(q, 0) - 6.).abs() < 1.)
    else {
        all.extend(quads.into_iter().flatten());
        return;
    };
    let [a, b, c] = [0, 1, 2].map(|i| place(&outer[i]));
    let middle = quads.iter().flatten().map(place).sum::<glam::Vec3>() / 24.;
    let mut away = (b - a).cross(c - b).normalize_or_zero();
    if away.dot((a + c) / 2. - middle) < 0. {
        away = -away;
    }
    // Ten pixels wide.
    let wide = if (spot(&outer[0])[1] - spot(&outer[1])[1]).abs() < 1. {
        b - a
    } else {
        c - b
    };
    let push = away * wide.length() / 10.;
    for quad in quads {
        if !long(&&quad) {
            let down = if mean(&quad, 0) > 11. { 1. } else { 0. };
            all.extend(quad.map(|mut v| {
                v.pos = (place(&v) + push * out(down)).to_array();
                v
            }));
            continue;
        }
        for row in 0..ROWS {
            all.extend(quad.map(|v| {
                // Its partner has the same place across and the other end along.
                let along = |w: &Vertex| spot(w)[1];
                let low = along(&v) > mean(&quad, 1);
                let other = quad.iter().find(|w| {
                    (along(w) > mean(&quad, 1)) != low && (spot(w)[0] - spot(&v)[0]).abs() < 0.1
                });
                let other = other.unwrap_or(&v);
                let (top, end) = if low { (other, &v) } else { (&v, other) };
                let down = (row + usize::from(low)) as f32 / ROWS as f32;
                let mix = |a: f32, b: f32| a + (b - a) * down;
                let at = place(top).lerp(place(end), down) + push * out(down);
                Vertex {
                    pos: at.to_array(),
                    uv: [mix(top.uv[0], end.uv[0]), mix(top.uv[1], end.uv[1])],
                    ..v
                }
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cape_bends_and_stays_whole() {
        let one = |x: f32, y: f32, z: f32, u: f32, v: f32| Vertex {
            pos: [x, y, z],
            uv: [u / 64., v / 32.],
            layer: 0,
            color: !0,
            light: 0,
            normal: [0; 4],
            glint_uv: [0.; 2],
        };
        // Its outer side at z = -1, the inner one at 0, both edges, the top and the end.
        let long = |a: [f32; 2], b: [f32; 2], u: f32, w: f32| {
            [
                one(a[0], 0., a[1], u, 1.),
                one(b[0], 0., b[1], u + w, 1.),
                one(b[0], 16., b[1], u + w, 17.),
                one(a[0], 16., a[1], u, 17.),
            ]
        };
        let flat = |y: f32, u: f32| {
            [
                one(-5., y, -1., u, 1.),
                one(5., y, -1., u + 10., 1.),
                one(5., y, 0., u + 10., 0.),
                one(-5., y, 0., u, 0.),
            ]
        };
        let mut all: Vec<_> = [
            long([-5., -1.], [5., -1.], 1., 10.),
            long([5., 0.], [-5., 0.], 12., 10.),
            long([-5., 0.], [-5., -1.], 0., 1.),
            long([5., -1.], [5., 0.], 11., 1.),
            flat(0., 1.),
            flat(16., 11.),
        ]
        .concat();
        bend(&mut all, 0, [0., 0., 1., 1.], |down| down * 2.);
        assert_eq!(all.len(), 4 * 16 * 4 + 8);
        for v in &all {
            // The top stays, and the end is two pixels further out.
            let [_, y, z] = v.pos;
            let usual = z + y / 16. * 2.;
            assert!(
                usual.abs() < 1e-3 || (usual + 1.).abs() < 1e-3,
                "{:?}",
                v.pos
            );
        }
    }
}
