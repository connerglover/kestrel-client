
// What flow.wgsl works out, and the rounded shapes of lava and water.
@group(0) @binding(13) var again: sampler; // repeats
@group(0) @binding(14) var sheets: texture_2d_array<f32>; // each 16 blocks wide
const LAVA = 0;  // height, heat, slope
const WATER = 1; // height, slope, curve
fn sheet(kind: i32, q: vec2f, level: f32) -> vec4f { return textureSampleLevel(sheets, again, q / 16., kind, level); }

// The color of something this hot, and how bright it is.
fn fire_color(t: f32) -> vec3f {
  return vec3f(1., 0.13, 0.008) * smoothstep(0.05, 0.6, t) + vec3f(0.35, 0.42, 0.025) * smoothstep(0.4, 0.95, t)
       + vec3f(0.2, 0.3, 0.16) * smoothstep(0.85, 1.35, t);
}
// What a corner of a fluid carries besides its light: the height of the surface
// above it, or less than 0 if unknown, and where the fluid flows.
fn body_of(level: u32) -> vec3f {
  let high = f32((level >> 8u) & 255u);
  let flow = unpack4x8snorm(level).zw;
  return vec3f(select(high / 250., -1., high == 0.), flow);
}
fn same_fluid(id: u32, lava: bool) -> bool { return select(id == 8u || id == 9u, id == 10u || id == 11u, lava); }
// Blocks that a fluid lies against without a gap.
fn holds(id: u32, lava: bool) -> bool {
  return same_fluid(id, lava) || (id != 0u && (blocks[id].color.a > 0.5 || id == 20u || id == 79u || id == 95u));
}
// The four columns of blocks around a place: what holds the fluid at its sides,
// and where the fluid goes on above and below.
struct Columns { cell: vec3i, side: vec4f, up: vec4f, low: vec4f }
fn columns_at(cell: vec3i, lava: bool) -> Columns {
  var out = Columns(cell, vec4f(0.), vec4f(0.), vec4f(0.));
  for (var i = 0; i < 4; i++) {
    let c = vec3f(cell + vec3i(i & 1, 0, i >> 1u)) + 0.5;
    let id = block_at(c); let above = block_at(c + vec3f(0., 1., 0.));
    out.side[i] = select(0., 1., holds(id, lava));
    // A wall that goes on belongs to the fall beside it.
    out.up[i] = select(0., 1., same_fluid(above, lava) || (!same_fluid(id, lava) && holds(id, lava) && holds(above, lava)));
    out.low[i] = select(0., 1., same_fluid(block_at(c - vec3f(0., 1., 0.)), lava));
  }
  return out;
}
fn column_cell(p: vec3f) -> vec3i { return vec3i(floor(vec3f(p.x - 0.5, p.y, p.z - 0.5))); }
// How far inside the rounded body of a fluid a point is. The body is where the
// blocks around, blurred over `wide`, are dense enough. That rounds corners both
// ways and stays within the blocks. `high` is the surface above the point.
fn within(p: vec3f, high: f32, around_: Columns, wide: f32) -> f32 {
  let w = saturate((p.xz - vec2f(around_.cell.xz) - 1.) / (2. * wide) + 0.5);
  let share = vec4f((1. - w.x) * (1. - w.y), w.x * (1. - w.y), (1. - w.x) * w.y, w.x * w.y);
  let floor_ = f32(around_.cell.y); let y = p.y - floor_;
  // Where a fall meets the fluid below it, it spreads out.
  let foot = smoothstep(0.6, 1., dot(share, around_.low)) * (1. - sqrt(1. - pow(1. - saturate(y / (wide * 1.2)), 2.)));
  let side = (dot(share, around_.side) - mix(0.68, 0.5, foot)) * 2. * wide;
  let up = dot(share, around_.up);
  if up >= 0.5 { return min(side, 1. - y + (up - 0.5) * 2. * wide); }
  // The top curves down toward the sides, all the way to the ground if it is thin.
  let whole = clamp(high - floor_, 0.02, 1.);
  let s = 1. - saturate(side / wide);
  return min(side, whole - min(whole, wide * 1.1) * (1. - sqrt(1. - s * s)) - y);
}
// The height is only known where the view came in. Below that a fluid fills its
// blocks, and one that rises above it is as high as a still one.
fn surface_of(up: i32, known: f32, level: f32) -> f32 {
  return select(select(level + f32(up) + 0.89, 9e3, up < 0), known, up == 0);
}
struct Landed { hit: bool, p: vec3f, n: vec3f }
// Follow the view from a flat side of a fluid to its rounded body.
fn land_on(start: vec3f, d: vec3f, n: vec3f, body: vec3f, lava: bool, wide: f32) -> Landed {
  let first = start - n * 0.01;
  if body.x < 0. { return Landed(true, start, n); }
  if !same_fluid(block_at(first), lava) {
    // The game draws every side a second time, facing in. Those show up where
    // a corner in front of them is rounded off, and must not fill it again.
    let inner = frame.fluid.w <= 0. && same_fluid(block_at(start + n * 0.01), lava);
    return Landed(!inner, start, n);
  }
  let level = floor(first.y);
  let high = level + body.x;
  var here = columns_at(column_cell(first), lava);
  var t = 0.; var out_ = 0.;
  var f = within(start - n * 0.001, high, here, wide);
  let begun = f;
  if f < -0.006 {
    for (var i = 0; ; i++) {
      out_ = t; t += clamp(-f * 0.7, 0.02, 0.2);
      let p = start + d * t;
      if i == 32 || !same_fluid(block_at(p), lava) { return Landed(false, p, n); }
      let cell = column_cell(p);
      if any(cell != here.cell) { here = columns_at(cell, lava); }
      f = within(p, surface_of(cell.y - i32(level), high - dot(body.yz, p.xz - start.xz), level), here, wide);
      if f >= 0. { break; }
    }
    for (var i = 0; i < 5; i++) {
      let mid = (out_ + t) * 0.5; let p = start + d * mid;
      let cell = column_cell(p);
      if any(cell != here.cell) { here = columns_at(cell, lava); }
      f = within(p, surface_of(cell.y - i32(level), high - dot(body.yz, p.xz - start.xz), level), here, wide);
      if f >= 0. { t = mid; } else { out_ = mid; }
    }
  }
  let p = start + d * t;
  // Away from the body is where it gets thinner the fastest.
  var away = vec3f(0.);
  let e = 0.02;
  for (var i = 0; i < 4; i++) {
    let way = vec3f(vec3i(((i + 3) >> 1u) & 1, (i >> 1u) & 1, i & 1) * 2 - 1);
    var q = p + way * e;
    // Stay in the same layer, whose surface this is.
    q.y = clamp(q.y, floor(p.y - n.y * 0.002) + 1e-4, floor(p.y - n.y * 0.002) + 0.9999);
    let cell = column_cell(q);
    if any(cell != here.cell) { here = columns_at(cell, lava); }
    away -= way * within(q, surface_of(cell.y - i32(level), high - dot(body.yz, q.xz - start.xz), level), here, wide);
  }
  let long = length(away);
  let round = select(n, away / max(long, 1e-6), long > 1e-5);
  // A side that lies against glass stays flat.
  return Landed(true, p, normalize(mix(round, n, smoothstep(0.06, 0.12, begun)) + n * 1e-3));
}
// A sheet that drifts with the flow. It fades between two copies that start
// over in turn, so it never gets pulled out of shape.
fn carried(kind: i32, q: vec2f, flow: vec2f, level: f32) -> vec4f {
  if dot(flow, flow) < 1e-4 { return sheet(kind, q, level); }
  let turn = frame.eye.w / 2.4;
  let a = fract(turn); let b = fract(turn + 0.5);
  let one = sheet(kind, q - flow * 2.4 * (a - 0.5) + floor(turn) * vec2f(5.9, 9.8), level);
  let two = sheet(kind, q - flow * 2.4 * (b - 0.5) + floor(turn + 0.5) * vec2f(8.5, 4.6), level);
  return mix(one, two, abs(2. * a - 1.));
}
// Which size of a sheet fits a pixel that covers this much of the world.
fn sheet_level(wide: f32) -> f32 {
  return clamp(log2(max(wide * f32(textureDimensions(sheets).x) / 16., 1e-3)), 0., f32(textureNumLevels(sheets)) - 1.);
}
// Sunlight that waves gather into bright lines on the ground below them.
fn gathered(p: vec3f) -> vec3f {
  if !same_fluid(block_at(p), false) || opt.water < 0.5 { return vec3f(1.); }
  var deep = 1. - fract(p.y);
  for (var i = 1; i < 12; i++) {
    if !same_fluid(block_at(p + vec3f(0., f32(i), 0.)), false) { break; }
    deep += 1.;
  }
  let way = frame.lamp.xz / max(frame.lamp.y, 0.3) * 0.7;
  let q = p.xz + frame.origin.xz + way * deep;
  let at = min(deep, 3.) * 0.55 * opt.waves;
  let level = clamp(deep * 0.35, 0., 3.);
  let one = sheet(WATER, q, level).a;
  let two = sheet(WATER, vec2f(q.y, -q.x) * 0.71 + 5., level).a;
  let bright = min(1. / max(abs(1. + one * at), 0.16), 1. / max(abs(1. + two * at), 0.16));
  return mix(1., clamp(bright, 0.35, 4.), 0.85) * exp(-deep * vec3f(0.12, 0.045, 0.042) / opt.clarity);
}
