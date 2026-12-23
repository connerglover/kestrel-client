
// What flow.wgsl works out, and the rounded shapes of lava and water.
@group(0) @binding(13) var again: sampler; // repeats
@group(0) @binding(14) var sheets: texture_2d_array<f32>; // each 16 blocks wide
const LAVA = 0;  // height, heat, slope
const WATER = 1; // height, slope, curve
fn sheet(kind: i32, q: vec2f, level: f32) -> vec4f { return textureSampleLevel(sheets, again, q / 16., kind, level); }

// The same without the corners of its pixels, for things right in front of the eye.
fn smooth_sheet(kind: i32, q: vec2f, level: f32) -> vec4f {
  if level > 0.5 { return sheet(kind, q, level); }
  let n = f32(textureDimensions(sheets).x); let p = q / 16. * n - 0.5;
  let i = floor(p); let f = p - i; let g = 1. - f;
  let w0 = g * g * g / 6.; let w1 = 2. / 3. - f * f * (2. - f) * 0.5;
  let w3 = f * f * f / 6.; let w2 = 1. - w0 - w1 - w3;
  let a = (i - 0.5 + w1 / (w0 + w1)) / n; let b = (i + 1.5 + w3 / (w2 + w3)) / n;
  let x = w2.x + w3.x; let y = w2.y + w3.y;
  return mix(mix(textureSampleLevel(sheets, again, a, kind, 0.), textureSampleLevel(sheets, again, vec2f(b.x, a.y), kind, 0.), x),
             mix(textureSampleLevel(sheets, again, vec2f(a.x, b.y), kind, 0.), textureSampleLevel(sheets, again, b, kind, 0.), x), y);
}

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
// The four columns of blocks around a place, in the layer that it is in. Each one
// is `full`, has a surface (`tops`) or is empty. `rise` and `sink` are what it
// turns into at its upper and lower end, unless `keep` says that it goes on.
struct Columns { cell: vec3i, full: vec4f, tops: vec4f, rise: vec4f, sink: vec4f, keep: vec4f }
const EDGE = 0.68; // as dense as the rounded body is at its skin
// Between a dense and an empty block. It lets a body that ends at both reach
// exactly to the border between them, so nothing sticks out or stops early.
const HALF = 2. * EDGE - 1.;
fn columns_at(cell: vec3i, lava: bool) -> Columns {
  var out = Columns(cell, vec4f(0.), vec4f(0.), vec4f(0.), vec4f(0.), vec4f(0.));
  var own: array<u32, 4>; var above: array<u32, 4>;
  var falls = false;
  for (var i = 0; i < 4; i++) {
    let c = vec3f(cell + vec3i(i & 1, 0, i >> 1u)) + 0.5;
    own[i] = block_at(c); above[i] = block_at(c + vec3f(0., 1., 0.));
    falls = falls || (same_fluid(own[i], lava) && same_fluid(above[i], lava));
  }
  for (var i = 0; i < 4; i++) {
    let fluid = same_fluid(own[i], lava);
    let dense = fluid || holds(own[i], lava);
    let more = holds(above[i], lava);
    // A wall ends where the fluid beside it does, unless that goes on.
    let goes_on = select(falls, same_fluid(above[i], lava), fluid);
    out.full[i] = select(0., 1., dense && goes_on);
    out.tops[i] = select(0., 1., dense && !goes_on);
    out.rise[i] = select(select(0., HALF, dense || more), 1., dense && more);
    let under = holds(block_at(vec3f(cell + vec3i(i & 1, -1, i >> 1u)) + 0.5), lava);
    out.sink[i] = select(0., HALF, dense || under);
    out.keep[i] = select(0., 1., fluid || (dense && under));
  }
  return out;
}
fn column_cell(p: vec3f) -> vec3i { return vec3i(floor(vec3f(p.x - 0.5, p.y, p.z - 0.5))); }
// How far inside the rounded body of a fluid a point is. The body is where the
// blocks around, blurred over `wide`, are dense enough. That rounds corners both
// ways, joins one layer to the next and stays within the blocks. `high` is the
// surface above the point.
fn within(p: vec3f, high: f32, around_: Columns, wide: f32) -> f32 {
  let w = saturate((p.xz - vec2f(around_.cell.xz) - 1.) / (2. * wide) + 0.5);
  let share = vec4f((1. - w.x) * (1. - w.y), w.x * (1. - w.y), (1. - w.x) * w.y, w.x * w.y);
  let y = p.y - f32(around_.cell.y);
  let soft_ = wide * 1.2;
  let surface = saturate((high - p.y) / soft_ + EDGE);
  var c = around_.full + around_.tops * surface;
  c = mix(c, around_.rise, smoothstep(1. - wide, 1., y) * (1. - around_.tops));
  c = mix(c, around_.sink, (1. - smoothstep(0., wide, y)) * (1. - around_.keep));
  return (dot(share, c) - EDGE) * soft_;
}
// The height is only known where the view came in. Below that, next to a fall, a
// fluid fills its blocks. One that rises above it is as high as a still one.
fn surface_of(up: i32, known: f32, level: f32) -> f32 {
  return select(level + f32(up) + select(0.89, 1., up < 0), known, up == 0);
}
struct Landed { hit: bool, p: vec3f, n: vec3f }
// Follow the view from a flat side of a fluid to its rounded body.
fn land_on(start: vec3f, d: vec3f, n: vec3f, body: vec3f, lava: bool, wide: f32) -> Landed {
  let first = start - n * 0.01;
  if body.x < 0. { return Landed(true, start, n); }
  if !same_fluid(block_at(first), lava) {
    // The game draws every side a second time, facing in. Those show up where
    // a corner in front of them is rounded off, and must not fill it again.
    let inner = same_fluid(block_at(start + n * 0.01), lava);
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
// The same, from an eye that may be inside a fluid: then the view leaves the body
// before it gets to the flat side, so look back from there. n faces the eye.
fn land_from(start: vec3f, d: vec3f, n: vec3f, body: vec3f, lava: bool, wide: f32) -> Landed {
  if frame.fluid.w <= 0. || !same_fluid(block_at(start + n * 0.01), lava) { return land_on(start, d, n, body, lava, wide); }
  var out = land_on(start, -d, -n, body, lava, wide);
  out.hit = out.hit && distance(out.p, start) < distance(start, frame.eye.xyz) - 0.02;
  out.n = -out.n;
  return out;
}
// Where a fall lands, its side and the surface around it both lean halfway to
// each other, so what covers them goes on from one to the other. The last number
// says how close that place is.
fn landing(p: vec3f, n: vec3f, lava: bool) -> vec4f {
  let reach_ = 0.45;
  let top = floor(p.y + 0.3); // the layer above the surface, or the one a fall is in
  let c = vec2i(floor(p.xz - 0.5));
  let w = saturate((p.xz - vec2f(c) - 1.) / (2. * reach_) + 0.5);
  var there: vec4f; var under = false;
  for (var i = 0; i < 4; i++) {
    let q = vec3f(f32(c.x + (i & 1)) + 0.5, top + 0.5, f32(c.y + (i >> 1u)) + 0.5);
    there[i] = select(0., 1., same_fluid(block_at(q), lava));
    under = under || (there[i] < 0.5 && same_fluid(block_at(q - vec3f(0., 1., 0.)), lava));
  }
  if !under { return vec4f(n, 0.); }
  let share = mix(mix(there.x, there.y, w.x), mix(there.z, there.w, w.x), w.y);
  let away = -vec2f(mix(there.y - there.x, there.w - there.z, w.y), mix(there.z - there.x, there.w - there.y, w.x));
  if dot(away, away) < 1e-4 { return vec4f(n, 0.); }
  let up = p.y - top;
  let near = smoothstep(0., 0.42, share) * (1. - smoothstep(0.14, reach_ + 0.1, abs(up)));
  let side = normalize(vec3f(away.x, 0., away.y));
  // Halfway between both where they meet.
  let both = normalize(side + vec3f(0., 1., 0.));
  return vec4f(normalize(mix(n, both, near)), near);
}
// A sheet that drifts with the flow. It fades between two copies that start
// over in turn, so it never gets pulled out of shape.
fn carried(kind: i32, q: vec2f, flow: vec2f, level: f32) -> vec4f {
  if dot(flow, flow) < 1e-4 { return smooth_sheet(kind, q, level); }
  let turn = frame.eye.w / 2.4;
  let a = fract(turn); let b = fract(turn + 0.5);
  let one = smooth_sheet(kind, q - flow * 2.4 * (a - 0.5) + floor(turn) * vec2f(5.9, 9.8), level);
  let two = smooth_sheet(kind, q - flow * 2.4 * (b - 0.5) + floor(turn + 0.5) * vec2f(8.5, 4.6), level);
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
