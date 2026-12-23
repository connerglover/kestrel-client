// Fire as glowing gas. Every fire block is a box, and each pixel looks through
// it. The gas comes from flow.wgsl. Boxes side by side share one blaze.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var depth: texture_depth_2d;
@group(1) @binding(2) var hot_gas: texture_3d<f32>; // speed, heat. 4 blocks wide
struct Point {
  @builtin(position) clip: vec4f,
  @location(0) world: vec3f,
  @location(1) @interpolate(flat) corner: vec3f,
  // What it burns on: 1 the ground, 2 west, 4 east, 8 north, 16 south, 32 the ceiling.
  @location(2) @interpolate(flat) sides: u32,
}
@vertex fn flame(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
                 @location(3) corner: vec3f, @location(4) code: f32, @location(5) offset: vec3f) -> Point {
  let p = pos + offset;
  return Point(frame.to_clip * vec4f(p, 1.), p, corner + offset, u32(uv.x + 0.5));
}
fn burns(p: vec3f) -> bool { return block_at(p) == 51u; }
fn gas_at(q: vec3f, high: f32) -> f32 {
  return textureSampleLevel(hot_gas, again, vec3f(q.x / 4., clamp(high / 1.6667, 0.01, 0.99), q.z / 4.), 0.).a;
}
// Heat at a point of the box. `open` says which sides have no fire next to them.
fn heat_at(p: vec3f, v: Point, open: vec4f) -> f32 {
  let q = p - v.corner; let world = p + frame.origin.xyz; let t = frame.eye.w;
  // Finer curls than the grid has room for, moving up with the gas.
  let up = world * vec3f(7., 5., 7.) - vec3f(0., t * 9., 0.);
  let curl = (vec3f(noise(up), noise(up * 1.3 + 31.), noise(up + 57.)) - 0.5) * 0.10 * saturate(q.y * 2.);
  let w = world + curl;
  var hot = 0.;
  if (v.sides & 1u) != 0u {
    let edge = min(min(mix(1., q.x, open.x), mix(1., 1. - q.x, open.y)), min(mix(1., q.z, open.z), mix(1., 1. - q.z, open.w)));
    // Without neighbors the flames lean together, as air rushes in from all sides.
    let narrow = 0.10 + 0.42 * saturate(q.y / 1.4);
    hot = gas_at(w, q.y + curl.y) - (1. - smoothstep(0., narrow, edge)) * (0.55 + 0.5 * q.y);
  }
  let near = vec4f(q.x, 1. - q.x, q.z, 1. - q.z);
  for (var i = 0u; i < 4u; i++) {
    if (v.sides & (2u << i)) == 0u { continue; }
    let along = select(q.x, q.z, i < 2u);
    let sheet = vec3f(w.x + f32(i) * 1.3, 0., w.z + f32(i) * 0.7);
    let thin = 1. - smoothstep(0.02, 0.26 + 0.12 * q.y, near[i] + curl.x);
    hot = max(hot, gas_at(sheet, q.y * 1.05 + curl.y) * 1.1 - (1. - thin) * 0.9 - 0.25 * smoothstep(0.36, 0.5, abs(along - 0.5)));
  }
  if (v.sides & 32u) != 0u {
    let below = 1. - q.y;
    hot = max(hot, gas_at(w, 0.15 + below * 2.2) - below * 1.1);
  }
  return hot;
}
@fragment fn blaze(v: Point) -> @location(0) vec4f {
  let eye = frame.eye.xyz;
  let d = normalize(v.world - eye);
  let safe = select(d, vec3f(1e-5), abs(d) < vec3f(1e-5));
  let a = (v.corner - eye) / safe; let b = (v.corner + vec3f(1., 1.6, 1.) - eye) / safe;
  let near = min(a, b); let far = max(a, b);
  let from_ = max(max(near.x, max(near.y, near.z)), 0.05);
  var to = min(far.x, min(far.y, far.z));
  let z = textureLoad(depth, vec2i(v.clip.xy), 0);
  if z < 1. { to = min(to, distance(place(v.clip.xy * frame.size.zw, z), eye)); }
  if to <= from_ { discard; }
  let mid = v.corner + 0.5;
  let open = select(vec4f(1.), vec4f(0.), vec4<bool>(burns(mid - vec3f(1., 0., 0.)), burns(mid + vec3f(1., 0., 0.)),
                                                     burns(mid - vec3f(0., 0., 1.)), burns(mid + vec3f(0., 0., 1.))));
  let count = i32(clamp(28. - from_ * 0.4, 10., 28.));
  let stride = (to - from_) / f32(count);
  var t = from_ + stride * spread_out(v.clip.xy);
  var left = 1.; var sum = vec3f(0.);
  for (var i = 0; i < count && left > 0.02; i++) {
    let hot = heat_at(eye + d * t, v, open);
    if hot > 0.02 {
      let thick = smoothstep(0.03, 0.55, hot);
      let part = exp(-thick * stride * 5.);
      sum += fire_color(hot * 0.92) * (0.30 + 2.6 * hot * hot) * left * (1. - part);
      left *= part;
    }
    t += stride;
  }
  if left > 0.995 { discard; }
  let used = select(1., 0.4, frame.mood.x > 0.);
  let clear = exp(-pow(from_ * haze() * opt.fog, 2.)) * sight(from_);
  return vec4f(sum * 1.5 * used * opt.glow * mix(1., 0.35, opt.fullbright) * clear, (1. - left) * 0.75);
}
