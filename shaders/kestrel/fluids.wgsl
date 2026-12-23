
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
// 1 where a block of fluid ends in the open. Against stone it stays square.
struct Form { low: vec3f, high: vec3f }
fn ends(c: vec3f, lava: bool) -> f32 {
  let id = block_at(c);
  return select(1., 0., same_fluid(id, lava) || (id != 0u && blocks[id].color.a > 0.5));
}
fn form_at(cell: vec3i, lava: bool) -> Form {
  let c = vec3f(cell) + 0.5;
  let above = select(1., 0., same_fluid(block_at(c + vec3f(0., 1., 0.)), lava));
  return Form(vec3f(ends(c - vec3f(1., 0., 0.), lava), ends(c - vec3f(0., 1., 0.), lava), ends(c - vec3f(0., 0., 1.), lava)),
              vec3f(ends(c + vec3f(1., 0., 0.), lava), above, ends(c + vec3f(0., 0., 1.), lava)));
}
struct Landed { hit: bool, p: vec3f, n: vec3f }
// Follow the view from a flat side of a fluid to its rounded body.
fn land_on(start: vec3f, d: vec3f, n: vec3f, body: vec3f, lava: bool, wide: f32) -> Landed {
  let inside = start - n * 0.01;
  var cell = vec3i(floor(inside));
  if body.x < 0. || !same_fluid(block_at(inside), lava) { return Landed(true, start, n); }
  var form = form_at(cell, lava);
  let high = floor(inside.y) + body.x;
  let r = min(wide, max(body.x * 0.45, 0.02));
  var t = 0.; var last = n;
  for (var i = 0; i < 16; i++) {
    let p = start + d * t;
    let now = vec3i(floor(p - n * 0.01));
    if any(now != cell) {
      let id = block_at(vec3f(now) + 0.5);
      if !same_fluid(id, lava) { return Landed(id != 0u && blocks[id].color.a > 0.5, p, last); }
      cell = now; form = form_at(cell, lava);
    }
    let q = p - vec3f(cell);
    let top = high - dot(body.yz, p.xz - start.xz) - f32(cell.y);
    let a = select(vec3f(9.), q, form.low > vec3f(0.5));
    let b = select(vec3f(9.), vec3f(1., top, 1.) - q, form.high > vec3f(0.5));
    let e = max(r - min(a, b), vec3f(0.));
    let far = length(e);
    if far > 1e-4 { last = e * select(vec3f(1.), vec3f(-1.), a < b) / far; }
    if far - r < 0.003 { return Landed(true, p, last); }
    t += far - r;
  }
  return Landed(true, start + d * t, last);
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
