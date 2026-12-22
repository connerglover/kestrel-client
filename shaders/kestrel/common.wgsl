// Shared by every pass. `opt` holds every setting of pack.json as a number:
// toggles are 0 or 1, and choices are their position in the list.
struct Frame {
  to_clip: mat4x4f,     // world to screen, with the smoothing jitter
  to_world: mat4x4f,    // its inverse
  still: mat4x4f,       // world to screen, without jitter
  before: mat4x4f,      // the same for the previous frame
  to_sun: mat4x4f,      // world to shadow map
  hand: mat4x4f,        // held item to screen
  eye: vec4f,           // w: seconds
  sun: vec4f,           // direction of the sun, w: how much daylight there is
  lamp: vec4f,          // direction of the sun or moon that casts shadows, w: strength
  lamp_color: vec4f,    // w: size of a shadow map texel in blocks
  fluid: vec4f,         // color of the fluid around the eye, w: its density or 0
  size: vec4f,          // picture size in pixels, and one pixel
  info: vec4f,          // x: frame number, y: 1 if the last frame is usable, z: near, w: far
  origin: vec4f,        // position of this part of the world, w: seconds since the last frame
  side: vec4f, up: vec4f, // camera axes in world space, side.w: how hard it rains
  leafy: array<vec4u, 8>, // two bits per tile: 1 plant, 2 leaves
  mood: vec4f,            // x: 0 Overworld, 1 Nether, 2 End, y: how far a blinded player sees or 0, z: night vision
  cracks: array<vec4i, 8>, // blocks being broken, w: tile with the cracks plus one
}
struct Block { color: vec4f, light: vec4f, more: vec4f } // color.a: solid, light.a: power, more: rough, metal
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<uniform> opt: Settings;
@group(0) @binding(2) var<uniform> blocks: array<Block, 256>;
@group(0) @binding(3) var cells: texture_3d<u32>;     // block numbers
@group(0) @binding(4) var levels: texture_3d<f32>;    // sky and block light
@group(0) @binding(5) var sun_map: texture_depth_2d;
@group(0) @binding(6) var sun_compare: sampler_comparison;
@group(0) @binding(7) var soft: sampler;              // linear
@group(0) @binding(8) var crisp: sampler;             // keeps texture pixels square

const PI = 3.14159265;
// WORLD, the size of the loaded blocks, is added in front of this file.

@vertex fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.);
}
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.2126, 0.7152, 0.0722)); }
fn scramble(v: vec3u) -> vec3u {
  var p = v * 1664525u + 1013904223u;
  p.x += p.y * p.z; p.y += p.z * p.x; p.z += p.x * p.y;
  p ^= p >> vec3u(16u);
  p.x += p.y * p.z; p.y += p.z * p.x; p.z += p.x * p.y;
  return p;
}
fn random(pixel: vec2f, salt: u32) -> vec3f {
  return vec3f(scramble(vec3u(vec2u(pixel), u32(frame.info.x) * 16u + salt)) >> vec3u(8u)) / 16777216.;
}
fn point_noise(p: vec3f) -> f32 {
  return f32(scramble(vec3u(vec3i(p) + 100000)).x >> 8u) / 16777216.;
}
fn noise(p: vec3f) -> f32 {
  let i = floor(p); let f = p - i; let w = f * f * (3. - 2. * f);
  let a = mix(mix(point_noise(i), point_noise(i + vec3f(1, 0, 0)), w.x),
              mix(point_noise(i + vec3f(0, 1, 0)), point_noise(i + vec3f(1, 1, 0)), w.x), w.y);
  let b = mix(mix(point_noise(i + vec3f(0, 0, 1)), point_noise(i + vec3f(1, 0, 1)), w.x),
              mix(point_noise(i + vec3f(0, 1, 1)), point_noise(i + vec3f(1, 1, 1)), w.x), w.y);
  return mix(a, b, w.z);
}
fn far_of(depth: f32) -> f32 { // blocks in front of the camera
  let n = frame.info.z; let f = frame.info.w;
  return n * f / (f - depth * (f - n));
}
fn place(uv: vec2f, depth: f32) -> vec3f {
  let p = frame.to_world * vec4f(uv.x * 2. - 1., 1. - uv.y * 2., depth, 1.);
  return p.xyz / p.w;
}
fn to_uv(clip: vec4f) -> vec2f { return vec2f(0.5, -0.5) * clip.xy / clip.w + 0.5; }
fn glow(level: f32) -> f32 { return pow(max(level, 0.), 2.4); }
// The block at a point, or air outside the loaded part.
fn block_at(p: vec3f) -> u32 {
  let c = vec3i(floor(p));
  if any(c < vec3i(0)) || any(c >= WORLD) { return 0u; }
  return textureLoad(cells, c, 0).r;
}
fn light_at(p: vec3f) -> vec2f { return textureSampleLevel(levels, soft, p / vec3f(WORLD), 0.).rg; }

// The clear sky. Cheap enough to use for every reflected and bounced ray.
fn sky(d: vec3f) -> vec3f {
  // Neither place has a sun. This is the color of the air there.
  if frame.mood.x == 1. { return vec3f(0.055, 0.009, 0.006); }
  if frame.mood.x == 2. { return vec3f(0.010, 0.008, 0.014); }
  let s = frame.sun.xyz;
  let day = frame.sun.w;
  let edge = 1. - saturate(d.y);
  let dusk = exp(-pow((s.y - 0.02) * 6., 2.));
  let near = saturate(dot(d, s) * 0.5 + 0.5);
  var c = mix(vec3f(0.09, 0.22, 0.6), vec3f(0.42, 0.62, 0.95), pow(edge, 4.)) * 1.15 * day;
  c = mix(c, vec3f(1.35, 0.5, 0.16) * (0.15 + 0.85 * pow(near, 3.)), dusk * pow(edge, 4.) * 0.85);
  c += frame.lamp_color.rgb * pow(near, 48.) * 0.5 * day;
  c += vec3f(0.010, 0.016, 0.034) * (0.5 + 0.8 * pow(edge, 2.)) * opt.night * (1. - day);
  c = mix(c, vec3f(0.85, 0.95, 1.05) * luma(c) * 0.6, frame.side.w * 0.9);
  return c * (1. + 0.55 * min(d.y, 0.)) * opt.skylight;
}
// How quickly the distance fades into the sky.
fn haze() -> f32 { return array(0.0105, 0.022, 0.007)[i32(frame.mood.x)]; }
fn sky_around(n: vec3f) -> vec3f {
  // Light from below and the horizon softens the blue of the open sky.
  let c = sky(normalize(vec3f(n.x * 0.6, 0.55 + 0.45 * n.y, n.z * 0.6)));
  return mix(c, vec3f(luma(c)), 0.45) * (0.85 + 0.25 * n.y);
}
// Light that reaches a point from everywhere except straight from the sun.
fn around(level: vec2f, n: vec3f) -> vec3f {
  return sky_around(n) * glow(level.x) + lamps(level.y) + everywhere();
}
// Light that is everywhere: the glow of the Nether and End, and night vision.
fn everywhere() -> vec3f {
  var c = vec3f(0.4, 0.42, 0.5) * frame.mood.z;
  if frame.mood.x == 1. { c += vec3f(0.10, 0.058, 0.045); }
  if frame.mood.x == 2. { c += vec3f(0.085, 0.078, 0.105); }
  return c;
}
// How well a blinded player still sees something this far away.
fn sight(far: f32) -> f32 {
  if frame.mood.y <= 0. { return 1.; }
  return 1. - smoothstep(0.25 * frame.mood.y, frame.mood.y, far);
}
// Light on the held item. `n` is relative to the view: right, up and back.
fn hand_light(n: vec3f) -> vec3f {
  let forward = cross(frame.up.xyz, frame.side.xyz);
  let world = normalize(frame.side.xyz * n.x + frame.up.xyz * n.y - forward * n.z);
  let level = light_at(frame.eye.xyz);
  // The player casts a shadow too, so look for the sun from outside the head.
  let sun = frame.lamp_color.rgb * frame.lamp.w * max(dot(world, frame.lamp.xyz), 0.)
          * sunlit(frame.eye.xyz + frame.lamp.xyz * 0.9, level.x);
  return mix(around(level, world) + sun, vec3f(1.), opt.fullbright);
}
fn lamps(level: f32) -> vec3f { return vec3f(1., 0.58, 0.27) * 1.6 * glow(level) * opt.lamps + 0.0015; }

fn in_sun(p: vec3f) -> vec3f {
  let c = frame.to_sun * vec4f(p, 1.);
  return vec3f(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5, c.z);
}
// One quick look at the shadow map. Beyond it, open sky counts as sunlit.
fn sunlit(p: vec3f, level: f32) -> f32 {
  if frame.lamp.w <= 0. { return 0.; }
  let s = in_sun(p);
  if opt.shadows == 0. || any(s.xy <= vec2f(0.)) || any(s.xy >= vec2f(1.)) { return smoothstep(0.85, 1., level); }
  return textureSampleCompareLevel(sun_map, sun_compare, s.xy, s.z - 0.0004);
}

struct Hit { found: bool, id: u32, distance: f32, normal: vec3f }
// Walk through the block grid along a ray.
fn trace(base: vec3f, d: vec3f, steps: i32) -> Hit {
  var cell = vec3i(floor(base));
  let way = vec3i(select(vec3f(-1.), vec3f(1.), d >= vec3f(0.)));
  let grow = abs(1. / select(d, vec3f(1e-6), abs(d) < vec3f(1e-6)));
  var next = grow * select(base - floor(base), 1. - (base - floor(base)), d >= vec3f(0.));
  var hit = Hit(false, 0u, 0., vec3f(0.));
  for (var i = 0; i < steps; i++) {
    let axis = select(select(vec3i(0, 0, 1), vec3i(0, 1, 0), next.y <= next.z),
                      vec3i(1, 0, 0), next.x <= next.y && next.x <= next.z);
    hit.distance = min(next.x, min(next.y, next.z));
    cell += way * axis;
    next += grow * vec3f(axis);
    if any(cell < vec3i(0)) || any(cell >= WORLD) { return hit; }
    let id = textureLoad(cells, cell, 0).r;
    if id != 0u && blocks[id].color.a > 0.5 {
      hit.found = true; hit.id = id; hit.normal = vec3f(-way * axis);
      return hit;
    }
  }
  return hit;
}
// What a ray brings back.
fn gather_ray(base: vec3f, d: vec3f, steps: i32) -> vec3f {
  let hit = trace(base, d, steps);
  let p = base + d * hit.distance;
  if !hit.found {
    if frame.mood.x > 0. { return sky(d) + everywhere() * 0.6; }
    if d.y < -0.02 { return around(light_at(p), vec3f(0., 1., 0.)) * 0.3; }
    return sky(d) * smoothstep(0., 0.5, light_at(clamp(p, vec3f(0.5), vec3f(WORLD) - 0.5)).x);
  }
  let q = p + hit.normal * 0.5;
  let level = light_at(q);
  let block = blocks[hit.id];
  let sun = max(dot(hit.normal, frame.lamp.xyz), 0.) * sunlit(p + hit.normal * 0.06, level.x);
  return block.color.rgb * (around(level, hit.normal) + frame.lamp_color.rgb * frame.lamp.w * sun)
       + block.light.rgb * block.light.a * 0.5 * opt.lamps;
}
// Follow a ray across the picture. xy: where it hits, z: how sure.
fn find(depth: texture_depth_2d, base: vec3f, d: vec3f, steps: i32, jitter: f32) -> vec3f {
  var t = 0.15 + 0.2 * jitter;
  var last = 0.;
  for (var i = 0; i < steps; i++) {
    let c = frame.to_clip * vec4f(base + d * t, 1.);
    let uv = to_uv(c);
    if c.w < 0.1 || any(uv < vec2f(0.)) || any(uv > vec2f(1.)) { return vec3f(0.); }
    let there = far_of(textureLoad(depth, vec2i(uv * frame.size.xy), 0));
    if c.w > there + 0.02 {
      if c.w - there > 0.4 + (t - last) * 1.5 { last = t; t *= 1.18; t += 0.1; continue; }
      var a = last; var b = t; var spot = uv;
      for (var k = 0; k < 5; k++) {
        let m = (a + b) * 0.5;
        let e = frame.to_clip * vec4f(base + d * m, 1.);
        spot = to_uv(e);
        if e.w > far_of(textureLoad(depth, vec2i(spot * frame.size.xy), 0)) { b = m; } else { a = m; }
      }
      let rim = min(min(spot.x, 1. - spot.x), min(spot.y, 1. - spot.y));
      return vec3f(spot, smoothstep(0., 0.08, rim));
    }
    last = t; t *= 1.18; t += 0.1;
  }
  return vec3f(0.);
}
// How a glossy surface throws back light from direction l.
fn shine(n: vec3f, v: vec3f, l: vec3f, rough: f32, f0: vec3f) -> vec3f {
  let h = normalize(v + l);
  let nl = max(dot(n, l), 0.); let nv = max(dot(n, v), 0.001); let nh = max(dot(n, h), 0.);
  let a = max(rough * rough, 0.002); let a2 = a * a;
  let m = nh * nh * (a2 - 1.) + 1.;
  let k = a * 0.5;
  let shape = a2 / (PI * m * m) * 0.25 / ((nl * (1. - k) + k) * (nv * (1. - k) + k));
  return (f0 + (1. - f0) * pow(1. - max(dot(h, v), 0.), 5.)) * min(shape, 60.) * nl;
}
fn ring(i: i32, count: i32, turn: f32) -> vec2f { // evenly spread points in a circle
  let r = sqrt((f32(i) + 0.5) / f32(count));
  let a = f32(i) * 2.399963 + turn;
  return r * vec2f(cos(a), sin(a));
}
fn wind(p: vec3f, tile: u32, top: bool) -> vec3f {
  if opt.sway == 0. || tile >= 512u { return p; }
  let kind = (frame.leafy[tile / 64u][(tile / 16u) % 4u] >> ((tile % 16u) * 2u)) & 3u;
  if kind == 0u || (kind == 1u && !top) { return p; }
  let q = p + frame.origin.xyz; let t = frame.eye.w;
  let gust = 0.6 + 0.4 * sin(t * 0.7 + (q.x + q.z) * 0.12);
  let amount = select(0.035, 0.09, kind == 1u) * opt.sway * gust;
  return p + amount * vec3f(sin(t * 1.9 + q.x * 1.3 + q.y), 0.35 * sin(t * 2.3 + q.z * 1.7), cos(t * 1.6 + q.z * 1.1 + q.y));
}
