// Fire as glowing gas. Every fire block is a box, and each pixel looks through
// it. The gas comes from flow.wgsl. Boxes side by side share one blaze, and
// where it ends, that spills over the edge of its blocks and comes out round.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var depth: texture_depth_2d;
@group(1) @binding(2) var hot_gas: texture_3d<f32>; // speed, heat. 4 blocks wide
struct Point {
  @builtin(position) clip: vec4f,
  @location(0) world: vec3f,
  @location(1) @interpolate(flat) corner: vec3f,
  // What it burns on: 1 the ground, 2 west, 4 east, 8 north, 16 south, 32 the ceiling.
  @location(2) @interpolate(flat) sides: u32,
  // Whether souls burn, which is blue.
  @location(3) @interpolate(flat) soul: f32,
}
@vertex fn flame(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
                 @location(3) corner: vec3f, @location(4) code: f32, @location(5) offset: vec3f) -> Point {
  let q = (pos - corner) / vec3f(1., 1.6, 1.) - vec3f(0.5, 0., 0.5);
  let p = corner + offset + vec3f(0.5, 0., 0.5) + q * vec3f(1. + 2. * SPILL, TALL, 1. + 2. * SPILL);
  return Point(frame.to_clip * vec4f(p, 1.), p, corner + offset, u32(uv.x + 0.5), uv.y);
}
fn burns(p: vec3f) -> bool { return block_at(p) == 51u; }
fn gas_at(q: vec3f, high: f32) -> f32 {
  return textureSampleLevel(hot_gas, again, vec3f(q.x / 4., clamp(high / 1.6667, 0.01, 0.99), q.z / 4.), 0.).a;
}
const SPILL = 0.35; const TALL = 1.75;
// How much of the fire's bed is at a point, from 0 to 1. `near` says which of
// the nine blocks around it burn. It is the same from every one of those.
fn bed_at(q: vec2f, near: array<f32, 9>) -> f32 {
  var all = near; var sum = 0.;
  for (var i = 0; i < 9; i++) {
    let far = abs(q - 0.5 - vec2f(f32(i % 3) - 1., f32(i / 3) - 1.));
    let part = 1. - smoothstep(vec2f(0.24), vec2f(0.76), far);
    sum += all[i] * part.x * part.y;
  }
  return sum;
}
// Heat at a point of the box.
fn heat_at(p: vec3f, v: Point, around_: array<f32, 9>) -> f32 {
  let q = p - v.corner; let world = p + frame.origin.xyz; let t = frame.eye.w;
  // Finer curls than the grid has room for, moving up with the gas.
  let up = world * vec3f(7., 5., 7.) - vec3f(0., t * 9., 0.);
  let curl = (vec3f(noise(up), noise(up * 1.3 + 31.), noise(up + 57.)) - 0.5) * 0.10 * saturate(q.y * 2.);
  let w = world + curl;
  // Larger ones sway the edge of the fire, so that it never follows the blocks.
  let slow = world * vec3f(2.3, 1.7, 2.3) - vec3f(0., t * 2.6, 0.);
  let sway = (vec2f(noise(slow + 11.), noise(slow + 83.)) - 0.5) * (0.16 + 0.34 * saturate(q.y));
  let bed = bed_at(q.xz + curl.xz * 0.6 + sway, around_);
  // Without neighbors the flames lean together, as air rushes in from all sides.
  let edge = 1. - bed; let high = saturate(q.y / 1.5);
  let close = edge * (0.75 + 2.1 * high + 0.7 * smoothstep(0.25, 0., q.y)) + 3. * smoothstep(0.75, 0.98, edge);
  let tip = 0.8 * smoothstep(1., TALL, q.y);
  var hot = 0.;
  if (v.sides & 1u) != 0u { hot = gas_at(w, q.y * 0.95 + curl.y) - close - tip; }
  let near = vec4f(q.x, 1. - q.x, q.z, 1. - q.z);
  for (var i = 0u; i < 4u; i++) {
    if (v.sides & (2u << i)) == 0u { continue; }
    let sheet = vec3f(w.x + f32(i) * 1.3, 0., w.z + f32(i) * 0.7);
    let thin = smoothstep(0.04, 0.42 + 0.14 * q.y, near[i] + curl.x) + smoothstep(0., -0.1, near[i]) * 2.;
    // Toward the open side it is the sheet that ends, not the bed.
    let along = select(q.x, q.z, i < 2u) + sway.x; let step_ = select(1, 3, i < 2u);
    var all = around_; var line = 0.;
    for (var k = -1; k <= 1; k++) { line += all[4 + k * step_] * (1. - smoothstep(0.24, 0.76, abs(along - 0.5 - f32(k)))); }
    hot = max(hot, gas_at(sheet, q.y + curl.y) * 1.3 + 0.28 - thin * 2.2 - (1. - line) * (1.3 + 0.9 * high) - 3. * smoothstep(0.55, 0.8, 1. - line) - tip - 0.6 * (1. - smoothstep(0., 0.18, q.y + sway.x)));
  }
  if (v.sides & 32u) != 0u {
    let below = 1. - q.y;
    hot = max(hot, gas_at(w, 0.15 + below * 2.2) - below * 1.1 - edge * 0.9 - 3. * smoothstep(0.75, 0.98, edge) - 2. * step(1., q.y));
  }
  return hot;
}
@fragment fn blaze(v: Point) -> @location(0) vec4f {
  let eye = frame.eye.xyz;
  let d = normalize(v.world - eye);
  let safe = select(d, vec3f(1e-5), abs(d) < vec3f(1e-5));
  let mid = v.corner + 0.5;
  var around_: array<f32, 9>;
  for (var i = 0; i < 9; i++) {
    around_[i] = select(0., 1., i == 4 || burns(mid + vec3f(f32(i % 3) - 1., 0., f32(i / 3) - 1.)));
  }
  // It ends at a neighbor that burns too, since that goes on from there.
  let low = v.corner - vec3f(SPILL * (1. - around_[3]), 0., SPILL * (1. - around_[1]));
  let top = v.corner + vec3f(1. + SPILL * (1. - around_[5]), TALL, 1. + SPILL * (1. - around_[7]));
  let a = (low - eye) / safe; let b = (top - eye) / safe;
  let near = min(a, b); let far = max(a, b);
  let from_ = max(max(near.x, max(near.y, near.z)), 0.05);
  var to = min(far.x, min(far.y, far.z));
  let z = textureLoad(depth, vec2i(v.clip.xy), 0);
  if z < 1. { to = min(to, distance(place(v.clip.xy * frame.size.zw, z), eye)); }
  if to <= from_ { discard; }
  let count = i32(clamp(32. - from_ * 0.4, 10., 32.));
  let stride = (to - from_) / f32(count);
  var t = from_ + stride * spread_out(v.clip.xy);
  var left = 1.; var sum = vec3f(0.); var solid = 0.;
  for (var i = 0; i < count && left > 0.02; i++) {
    let p = eye + d * t;
    let hot = heat_at(p, v, around_);
    if hot > 0.02 {
      let thick = smoothstep(0.02, 0.7, hot);
      // Dense where it burns, and ever thinner toward the tips.
      let high = select(smoothstep(0.1, TALL, p.y - v.corner.y), 0., v.sides == 32u);
      // A fire on a wall is only a thin sheet.
      let dense = select(2.6, 1., (v.sides & 1u) != 0u);
      let part = exp(-thick * stride * mix(9., 2.6, high) * dense);
      let taken = left * (1. - part);
      let c = flame_color(saturate(hot * 1.05));
      sum += select(burnt(c), dyed(c, vec3f(0.08, 1.2, 1.7)), v.soul > 0.5) * taken;
      solid += taken * mix(0.95, 0.35, high);
      left *= part;
    }
    t += stride;
  }
  if left > 0.995 { discard; }
  let used = select(1., 0.4, frame.mood.x > 0.);
  let clear = exp(-pow(from_ * haze() * opt.fog, 2.)) * sight(from_);
  return vec4f(sum * 1.3 * used * opt.glow * mix(1., 0.35, opt.fullbright) * clear, solid * clear);
}
