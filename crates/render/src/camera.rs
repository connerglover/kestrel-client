//! Turns the player's eye into a picture's point of view.
pub type Matrix = [[f32; 4]; 4];
pub const NEAR: f32 = 0.05;
pub const FAR: f32 = 4096.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    First,
    Behind,
    Front,
}

/// Where the player looks from. Angles are in degrees. A yaw of 0 faces +Z,
/// and a positive pitch looks down.
#[derive(Clone, Copy, Debug, Default)]
pub struct Eye {
    pub at: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub view: View,
    /// Widens or narrows the field of view, for example while sprinting.
    pub zoom: f32,
    pub step: Step,
}
/// The small camera movement of a walking player.
#[derive(Clone, Copy, Debug, Default)]
pub struct Step {
    pub shift: [f32; 2],
    pub roll: f32,
    pub pitch: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub at: [f32; 3],
    pub side: [f32; 3],
    pub up: [f32; 3],
    pub to_clip: Matrix,
    pub hand: Matrix,
}

pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = dot(v, v).sqrt();
    if n.is_finite() && n > 1e-6 {
        v.map(|c| c / n)
    } else {
        [0., 1., 0.]
    }
}
pub fn times(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|c| std::array::from_fn(|r| (0..4).map(|k| a[k][r] * b[c][k]).sum()))
}
pub fn moved(by: [f32; 3]) -> Matrix {
    let [x, y, z] = by;
    [
        [1., 0., 0., 0.],
        [0., 1., 0., 0.],
        [0., 0., 1., 0.],
        [x, y, z, 1.],
    ]
}
fn turn(axis: usize, degrees: f32) -> Matrix {
    let (s, c) = degrees.to_radians().sin_cos();
    let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
    let mut m = moved([0.; 3]);
    m[a][a] = c;
    m[a][b] = s;
    m[b][a] = -s;
    m[b][b] = c;
    m
}
/// Looks along -Z, as the held item expects.
fn lens(fov: f32, aspect: f32, far: f32) -> Matrix {
    let tall = 1. / (fov.clamp(1., 170.).to_radians() * 0.5).tan();
    opened(tall / aspect, tall, far)
}
fn opened(wide: f32, tall: f32, far: f32) -> Matrix {
    let depth = far / (NEAR - far);
    [
        [wide, 0., 0., 0.],
        [0., tall, 0., 0.],
        [0., 0., depth, -1.],
        [0., 0., depth * NEAR, 0.],
    ]
}

/// Camera choices from the shader pack.
#[derive(Clone, Copy, Debug)]
pub struct Lens {
    pub fov: f32,
    pub hand_fov: f32,
    pub bobbing: f32,
    pub distance: f32,
    pub shoulder: f32,
}

impl Camera {
    /// The exact camera of a game that also draws part of the picture. `view`
    /// takes a position to the eye, looking along -Z. `open` is how much wide
    /// and tall are magnified, the first two numbers of a projection's diagonal.
    pub fn of_game(view: Matrix, open: [f32; 2]) -> Self {
        let [x, y, z, w] = invert(view)[3];
        let row = |i: usize| unit([view[0][i], view[1][i], view[2][i]]);
        let to_clip = opened(open[0], open[1], FAR);
        Self {
            at: [x / w, y / w, z / w],
            side: row(0),
            up: row(1),
            to_clip: times(to_clip, view),
            hand: opened(open[0], open[1], 16.),
        }
    }
    /// `solid` says whether a point is inside a block, to keep the camera out of walls.
    pub fn new(eye: &Eye, lens_: Lens, aspect: f32, solid: &dyn Fn([f32; 3]) -> bool) -> Self {
        let (sy, cy) = eye.yaw.to_radians().sin_cos();
        let (sp, cp) = eye.pitch.to_radians().sin_cos();
        let mut forward = [-cp * sy, -sp, cp * cy];
        let mut side = [-cy, 0., -sy];
        if eye.view == View::Front {
            forward = forward.map(|v| -v);
            side = side.map(|v| -v);
        }
        let up = cross(side, forward);
        let mut at = eye.at;
        if eye.view != View::First {
            let want: [f32; 3] =
                std::array::from_fn(|i| side[i] * lens_.shoulder - forward[i] * lens_.distance);
            let long = dot(want, want).sqrt();
            let way = unit(want);
            // Look around the path as well, so a wall's corner can't cut into view.
            let blocked = |t: f32| {
                (0..8).any(|k| {
                    let o = [k & 1, k >> 1 & 1, k >> 2].map(|b| b as f32 * 0.3 - 0.15);
                    solid(std::array::from_fn(|i| eye.at[i] + way[i] * t + o[i]))
                })
            };
            let mut t = 0.;
            while t < long && !blocked((t + 0.1).min(long)) {
                t += 0.1;
            }
            let t = t.min(long);
            at = std::array::from_fn(|i| eye.at[i] + way[i] * t);
        }
        let b = lens_.bobbing;
        let [x, y] = eye.step.shift;
        let step = times(
            moved([x * b, y * b, 0.]),
            times(turn(2, eye.step.roll * b), turn(0, eye.step.pitch * b)),
        );
        let back = forward.map(|v| -v);
        let axes = [side, up, back];
        let mut view: Matrix = std::array::from_fn(|c| {
            std::array::from_fn(|r| if r < 3 && c < 3 { axes[r][c] } else { 0. })
        });
        view[3] = [-dot(side, at), -dot(up, at), -dot(back, at), 1.];
        let zoom = if eye.zoom > 0. { eye.zoom } else { 1. };
        Self {
            at,
            side,
            up,
            to_clip: times(lens(lens_.fov * zoom, aspect, FAR), times(step, view)),
            hand: times(lens(lens_.hand_fov, aspect, 16.), step),
        }
    }
}

/// Look along the light. The view moves in whole texels so edges don't shimmer.
pub fn sun_matrix(toward: [f32; 3], eye: [f32; 3], range: f32, texels: u32) -> Matrix {
    const DEEP: f32 = 200.;
    let side = if toward[2].abs() < 0.9 {
        [0., 0., 1.]
    } else {
        [1., 0., 0.]
    };
    let right = unit(cross(side, toward));
    let up = cross(toward, right);
    let texel = 2. * range / texels as f32;
    let snap = |v: f32| (v / texel).round() * texel;
    let (x, y, z) = (snap(dot(right, eye)), snap(dot(up, eye)), dot(toward, eye));
    let rows = [
        (right.map(|v| v / range), -x / range),
        (up.map(|v| v / range), -y / range),
        (toward.map(|v| -v / (2. * DEEP)), z / (2. * DEEP) + 0.5),
        ([0.; 3], 1.),
    ];
    std::array::from_fn(|c| std::array::from_fn(|r| rows[r].0.get(c).copied().unwrap_or(rows[r].1)))
}

/// Invert a column-major matrix. A camera matrix always has an inverse.
pub fn invert(m: Matrix) -> Matrix {
    let mut a = m.map(|c| c.map(f64::from));
    let mut b: [[f64; 4]; 4] =
        std::array::from_fn(|i| std::array::from_fn(|j| f64::from(u8::from(i == j))));
    for i in 0..4 {
        let best = (i..4)
            .max_by(|&x, &y| a[x][i].abs().total_cmp(&a[y][i].abs()))
            .unwrap_or(i);
        a.swap(i, best);
        b.swap(i, best);
        let scale = a[i][i];
        if scale == 0. {
            return m;
        }
        a[i] = a[i].map(|v| v / scale);
        b[i] = b[i].map(|v| v / scale);
        let (pa, pb) = (a[i], b[i]);
        for k in (0..4).filter(|&k| k != i) {
            let by = a[k][i];
            for j in 0..4 {
                a[k][j] -= by * pa[j];
                b[k][j] -= by * pb[j];
            }
        }
    }
    b.map(|c| c.map(|v| v as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LENS: Lens = Lens {
        fov: 70.,
        hand_fov: 70.,
        bobbing: 1.,
        distance: 4.,
        shoulder: 0.,
    };
    fn at(m: Matrix, [x, y, z]: [f32; 3]) -> [f32; 4] {
        std::array::from_fn(|r| m[0][r] * x + m[1][r] * y + m[2][r] * z + m[3][r])
    }

    #[test]
    fn the_player_sees_what_they_face() {
        let mut eye = Eye {
            at: [40., 70., 40.],
            ..Default::default()
        };
        let c = Camera::new(&eye, LENS, 16. / 9., &|_| false);
        let p = at(c.to_clip, [40., 70., 50.]);
        assert!(p[0].abs() < 1e-3 && p[1].abs() < 1e-3 && (p[3] - 10.).abs() < 1e-3);
        // Facing south, west is on the right. Up is up.
        assert!(at(c.to_clip, [39., 70., 50.])[0] > 0.);
        assert!(at(c.to_clip, [40., 71., 50.])[1] > 0.);
        eye.pitch = 90.;
        let c = Camera::new(&eye, LENS, 1., &|_| false);
        assert!((at(c.to_clip, [40., 60., 40.])[3] - 10.).abs() < 1e-3);
        let id = times(c.to_clip, invert(c.to_clip));
        for (i, column) in id.iter().enumerate() {
            for (j, v) in column.iter().enumerate() {
                assert!((v - f32::from(u8::from(i == j))).abs() < 1e-2);
            }
        }
    }

    #[test]
    fn a_games_own_camera_gives_the_same_picture() {
        let eye = Eye {
            at: [40., 70., 41.],
            yaw: 33.,
            pitch: 12.,
            ..Default::default()
        };
        let own = Camera::new(&eye, LENS, 1.5, &|_| false);
        let back = cross(own.side, own.up);
        let axes = [own.side, own.up, back];
        let mut view = moved([0.; 3]);
        for (c, column) in view.iter_mut().enumerate().take(3) {
            for r in 0..3 {
                column[r] = axes[r][c];
            }
        }
        let view = times(view, moved(own.at.map(|v| -v)));
        let tall = 1. / 35_f32.to_radians().tan();
        let c = Camera::of_game(view, [tall / 1.5, tall]);
        for i in 0..3 {
            assert!((c.at[i] - own.at[i]).abs() < 1e-3 && (c.up[i] - own.up[i]).abs() < 1e-4);
        }
        for (a, b) in c
            .to_clip
            .as_flattened()
            .iter()
            .zip(own.to_clip.as_flattened())
        {
            assert!((a - b).abs() < 2e-3, "{a} {b}");
        }
    }

    #[test]
    fn third_person_stays_out_of_walls_and_front_looks_back() {
        let mut eye = Eye {
            at: [40., 70., 40.],
            view: View::Behind,
            ..Default::default()
        };
        assert_eq!(Camera::new(&eye, LENS, 1., &|_| false).at, [40., 70., 36.]);
        let wall = |p: [f32; 3]| p[2] < 38.;
        assert!(Camera::new(&eye, LENS, 1., &wall).at[2] > 38.);
        eye.view = View::Front;
        let c = Camera::new(&eye, LENS, 1., &|_| false);
        assert_eq!(c.at, [40., 70., 44.]);
        assert!(at(c.to_clip, eye.at)[3] > 3.9);
    }

    #[test]
    fn the_sun_view_is_centered_and_nearer_things_are_nearer_the_sun() {
        for sun in [
            [0., 1., 0.],
            [0.8, 0.6, 0.],
            [0., 0.1, 1.],
            [-0.5, 0.2, 0.3],
        ] {
            let sun = unit(sun);
            let eye = [48.3, 70.1, 41.7];
            let m = sun_matrix(sun, eye, 64., 2048);
            let c = at(m, eye);
            assert!(c[0].abs() < 1e-3 && c[1].abs() < 1e-3 && (c[2] - 0.5).abs() < 1e-3);
            let near = at(m, std::array::from_fn(|i| eye[i] + sun[i] * 10.));
            assert!(near[2] < c[2] && (near[0] - c[0]).abs() < 1e-3);
        }
    }
}
