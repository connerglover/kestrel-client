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
  side: vec4f, up: vec4f, // camera axes in world space, side.w: how closed the rain clouds are, up.w: how far clouds drifted
  leafy: array<vec4u, 8>, // two bits per tile: 1 plant, 2 leaves
  mood: vec4f,            // x: 0 Overworld, 1 Nether, 2 End, y: how far a blinded player sees or 0, z: night vision, w: 1 if tiles have maps
  cracks: array<vec4i, 8>, // blocks being broken, w: tile with the cracks plus one
  held: array<vec4f, 2>,  // the held item: roughness, reflection or metal, glow, which pixels the second is for
  more: vec4f,            // x: how many lights, y: how much rain falls, if it is drawn here, w: how much of a thunderstorm it is
  lights: array<vec4f, 72>, // three for each light: place and reach, color, direction or nothing
  flash: vec4f,           // middle of the brightest lightning, w: its strength
  burns: vec4f,           // x: how high flames burn in front of the eyes, yzw: color of fire in the resource pack, if it isn't the usual one
  torch: array<vec4f, 2>, // where a torch in the hand burns, seen from the eye, w: its size or 0, and which way it points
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
const SHADED = 0.65; // the same for ground that the shadow of a mob is on or was just on
const THING = 0.75; // the last number of a lit pixel that belongs to a mob or a particle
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
// Pixels next to each other get very different values, so a few samples in each
// already look even. Changes every frame.
fn spread_out(pixel: vec2f) -> f32 {
  return fract(52.9829189 * fract(dot(pixel + 5.588238 * (frame.info.x % 64.), vec2f(0.06711056, 0.00583715))));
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

const LIGHTNING = vec3f(0.62, 0.70, 1.05);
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
  c += vec3f(0.006, 0.0095, 0.021) * (0.5 + 0.8 * pow(edge, 2.)) * opt.night * (1. - day);
  // Rain clouds let half of the light through, and those of a storm far less.
  let storm = frame.more.w;
  c = mix(c, mix(vec3f(0.90, 0.96, 1.03), vec3f(0.88, 0.96, 1.02), storm) * luma(c) * mix(0.42, 0.15, storm), frame.side.w * 0.95);
  // Under a closed cover the horizon is no brighter than the rest.
  c *= mix(1., mix(0.55, 1., smoothstep(0., 0.35, abs(d.y))), frame.side.w);
  if frame.flash.w > 0.001 {
    let near_ = saturate(dot(d, normalize(frame.flash.xyz - frame.eye.xyz)) * 0.5 + 0.5);
    c += LIGHTNING * frame.flash.w * (0.02 + 0.09 * pow(near_, 8.));
  }
  return c * (1. + 0.55 * min(d.y, 0.)) * opt.skylight;
}
// How quickly the distance fades into the sky.
fn haze() -> f32 { return array(0.0105, 0.016, 0.007)[i32(frame.mood.x)] * (1. + 0.75 * frame.side.w + 0.35 * frame.more.w); }
fn sky_around(n: vec3f) -> vec3f {
  // Light from below and the horizon softens the blue of the open sky.
  let c = sky(normalize(vec3f(n.x * 0.6, 0.55 + 0.45 * n.y, n.z * 0.6)));
  return mix(c, vec3f(luma(c)), 0.45) * (0.85 + 0.25 * n.y);
}
// Light that reaches a point from everywhere except straight from the sun.
fn around(level: vec2f, n: vec3f) -> vec3f {
  return sky_around(n) * glow(level.x) + lamps(level.y) + everywhere();
}
// What a shiny surface sees in direction d without following a ray: the sky,
// or the ground below.
fn surroundings(d: vec3f, level: vec2f) -> vec3f {
  let above = sky(normalize(vec3f(d.x, max(d.y, 0.02), d.z))) * glow(level.x);
  let below = (sky_around(vec3f(0., 1., 0.)) + frame.lamp_color.rgb * frame.lamp.w * max(frame.lamp.y, 0.) * 0.6) * glow(level.x) * 0.22;
  return mix(below, above, smoothstep(-0.12, 0.06, d.y)) + lamps(level.y) * 0.5 + everywhere();
}
// Light that is everywhere: the glow of the Nether and End, and night vision.
fn everywhere() -> vec3f {
  var c = vec3f(0.4, 0.42, 0.5) * frame.mood.z;
  if frame.mood.x == 1. { c += vec3f(0.050, 0.026, 0.020); }
  if frame.mood.x == 2. { c += vec3f(0.018, 0.016, 0.026); }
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
  if frame.mood.x == 2. && (opt.shadows == 0. || any(s.xy <= vec2f(0.)) || any(s.xy >= vec2f(1.))) { return 1.; }
  if opt.shadows == 0. || any(s.xy <= vec2f(0.)) || any(s.xy >= vec2f(1.)) { return smoothstep(0.85, 1., level); }
  return textureSampleCompareLevel(sun_map, sun_compare, s.xy, s.z - 0.0004);
}

// The color that glass leaves in sunlight, from a map seen by the sun.
fn colored(stains: texture_2d<f32>, s: vec3f, turn: f32) -> vec3f {
  let size = vec2f(textureDimensions(stains));
  if size.x < 2. || any(s.xy <= vec2f(0.)) || any(s.xy >= vec2f(1.)) { return vec3f(1.); }
  var sum = vec3f(0.);
  for (var i = 0; i < 4; i++) {
    let c = textureLoad(stains, vec2i(s.xy * size + ring(i, 4, turn) * 1.5), 0);
    sum += select(vec3f(1.), c.rgb, s.z > c.a + 0.0006);
  }
  return sum / 4.;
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
// The light levels at a point. Beyond the loaded blocks, those of the surface
// that asks.
fn level_at(p: vec3f, own: vec2f) -> vec2f {
  if any(p < vec3f(0.)) || any(p >= vec3f(WORLD)) { return own; }
  return light_at(p);
}
struct Seen { light: vec3f, far: f32 }
// The color that light takes on when it bounces off something. A second bounce
// between threads and grains deepens colors, which the picture of a block
// doesn't show, and makes them carry further than grays.
fn colorful(c: vec3f, id: u32) -> vec3f {
  // Grass and leaves shade themselves, so little of their light gets away.
  if id == 2u || id == 18u || id == 31u || id == 106u || id == 161u || id == 175u { return mix(c, vec3f(luma(c)), 0.45) * 0.55; }
  let high = max(c.r, max(c.g, c.b)); let low = min(c.r, min(c.g, c.b));
  let vivid = (high - low) / max(high, 0.001);
  let bright = pow(max(high, 0.001), 1. / (1. + 0.9 * vivid * opt.tinge));
  return pow(c / max(high, 0.001), vec3f(1. + 0.10 * opt.tinge)) * bright * (1. + 0.6 * vivid * opt.tinge);
}
// The light that comes from direction d, and from how far. `own` holds the
// light levels where the ray starts.
fn gather_ray(base: vec3f, d: vec3f, steps: i32, own: vec2f) -> Seen {
  if HARDWARE && opt.rays > 0. { return ray_light(base, d, own); }
  let hit = trace(base, d, steps);
  let p = base + d * hit.distance;
  if !hit.found { return Seen(beyond(p, d, own), 200.); }
  let level = level_at(p + hit.normal * 0.5, own);
  let block = blocks[hit.id];
  let sun = max(dot(hit.normal, frame.lamp.xyz), 0.) * sunlit(p + hit.normal * 0.06, level.x);
  return Seen(colorful(block.color.rgb, hit.id) * (around(level, hit.normal) + frame.lamp_color.rgb * frame.lamp.w * sun)
            + block.light.rgb * block.light.a * 0.5 * opt.lamps, hit.distance);
}
// A ray that found nothing until p.
fn beyond(p: vec3f, d: vec3f, own: vec2f) -> vec3f {
  if frame.mood.x > 0. { return sky(d) + everywhere() * 0.6; }
  let level = level_at(p, own);
  if d.y < -0.02 { return around(level, vec3f(0., 1., 0.)) * 0.3; }
  return sky(d) * smoothstep(0., 0.5, level.x);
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

// One visible point, as surface.wgsl recorded it.
struct Matter {
  albedo: vec3f,
  n: vec3f,       // with the bumps of its texture
  face: vec3f,    // without them
  rough: f32,
  f0: vec3f,      // how much it reflects head-on
  metal: f32,
  glow: f32,
  soft: f32,      // how much light passes through
  level: vec2f,   // sky light and block light
  open: f32,      // corner shading
  lit: f32,       // 0 where its own texture hides the sun
}
const FACES = array(vec3f(0.), vec3f(1., 0., 0.), vec3f(-1., 0., 0.), vec3f(0., 1., 0.), vec3f(0., -1., 0.), vec3f(0., 0., 1.), vec3f(0., 0., -1.));
fn matter_of(color: vec4f, normal: vec4f, level: vec4f, more: vec4f) -> Matter {
  let n = normalize(normal.xyz * 2. - 1.);
  let side = FACES[min(u32(more.a * 255. + 0.5), 6u)];
  let soft = max(more.g * 255. - 65., 0.) / 190.;
  return Matter(color.rgb, n, select(n, side, dot(side, side) > 0.), max(level.a, 0.03), reflectance(more.r, color.rgb),
                metal_of(more.r), color.a * 16., soft, level.rg, level.b, more.b);
}
// Numbers up to 229 are plain reflection. The rest are metals, as in LabPBR.
fn metal_of(code: f32) -> f32 { return step(229.5 / 255., code); }
fn reflectance(code: f32, albedo: vec3f) -> vec3f {
  let k = i32(code * 255. + 0.5);
  if k < 230 { return vec3f(code); }
  if k > 237 { return albedo; }
  let pure = array(vec3f(0.56, 0.57, 0.58), vec3f(1., 0.71, 0.29), vec3f(0.91, 0.92, 0.92), vec3f(0.55, 0.55, 0.55),
                   vec3f(0.95, 0.64, 0.54), vec3f(0.63, 0.63, 0.64), vec3f(0.67, 0.64, 0.59), vec3f(0.97, 0.96, 0.92))[k - 230];
  // The texture still shows, as wear in the metal.
  let tone = albedo / max(max(albedo.r, max(albedo.g, albedo.b)), 0.01);
  return mix(pure, tone * max(pure.r, pure.g), 0.45) * clamp(0.35 + 1.1 * sqrt(luma(albedo)), 0.4, 1.);
}
// How a glossy surface throws back light from direction l (GGX).
fn shine(n: vec3f, v: vec3f, l: vec3f, rough: f32, f0: vec3f) -> vec3f {
  let h = normalize(v + l);
  let nl = max(dot(n, l), 0.); let nv = max(dot(n, v), 0.001); let nh = max(dot(n, h), 0.);
  let a = max(rough * rough, 0.002); let a2 = a * a;
  let m = nh * nh * (a2 - 1.) + 1.;
  let hidden = 0.5 / (nl * sqrt(nv * nv * (1. - a2) + a2) + nv * sqrt(nl * nl * (1. - a2) + a2) + 1e-5);
  return (f0 + (1. - f0) * pow(1. - max(dot(h, v), 0.), 5.)) * min(a2 / (PI * m * m) * hidden, 60.) * nl;
}
// How much of the light from all around a glossy surface throws back. The
// second part makes up for light that bounces between its tiny slopes.
fn gleam(f0: vec3f, rough: f32, nv: f32) -> vec3f {
  let r = rough * vec4f(-1., -0.0275, -0.572, 0.022) + vec4f(1., 0.0425, 1.04, -0.04);
  let k = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
  let ab = vec2f(-1.04, 1.04) * k + r.zw;
  let once = f0 * ab.x + ab.y;
  return once * (1. + f0 * (1. / max(ab.x + ab.y, 0.1) - 1.));
}
// What is left of light after one side of a glass block. `id` is the block.
fn stain(texel: vec4f, id: u32) -> vec3f {
  let c = pow(texel.rgb, vec3f(2.2));
  let peak = max(max(c.r, max(c.g, c.b)), 0.001);
  // Ice is only slightly blue. Clear glass has a thin frame.
  let much = select(select(1.25, 0.25, id == 20u || id == 102u), 0.12, id == 79u);
  return mix(vec3f(0.97), c / peak * mix(0.35, 1., peak), saturate(texel.a * much));
}
// Blocks whose colored spots can glow.
fn ore(id: u32) -> bool {
  return id == 14u || id == 15u || id == 16u || id == 21u || id == 56u || id == 73u || id == 74u || id == 129u || id == 153u;
}
// How much rain comes down. It only starts once clouds are there.
fn falling() -> f32 { return frame.more.y * smoothstep(0.35, 0.95, frame.side.w); }
// Rings where raindrops hit still water, as a slope.
fn ripples(q: vec2f) -> vec2f {
  if frame.more.y <= 0. { return vec2f(0.); }
  var sum = vec2f(0.);
  for (var i = 0; i < 3; i++) {
    let at = q * (1.6 + f32(i) * 0.7) + f32(i) * 17.3;
    let cell = floor(at);
    let when = frame.eye.w * 1.4 + point_noise(vec3f(cell, f32(i)));
    let r = scramble(vec3u(vec3i(vec3f(cell, floor(when))) + 100000));
    let spot = vec2f(vec2u(r.x, r.y) >> vec2u(8u)) / 16777216. * 0.5 + 0.25;
    let away = at - cell - spot; let far = length(away);
    let age = fract(when); let edge = age * 0.42;
    let wave = sin((far - edge) * 55.) * smoothstep(0.09, 0., abs(far - edge)) * (1. - age) * smoothstep(0.5, 0.4, far);
    sum += away / max(far, 0.001) * wave;
  }
  return sum * falling() * mix(0.55, 1., frame.more.w);
}
fn ring(i: i32, count: i32, turn: f32) -> vec2f { // evenly spread points in a circle
  let r = sqrt((f32(i) + 0.5) / f32(count));
  let a = f32(i) * 2.399963 + turn;
  return r * vec2f(cos(a), sin(a));
}
// 1 for plants and 2 for leaves.
fn sways(tile: u32) -> u32 {
  if tile >= 512u { return 0u; }
  return (frame.leafy[tile / 64u][(tile / 16u) % 4u] >> ((tile % 16u) * 2u)) & 3u;
}
// Parts of a torch come twice: with its painted flame, and burnt for a real one.
fn hidden(tile: u32) -> bool { return ((tile >> select(31u, 30u, opt.particles > 0.5)) & 1u) == 1u; }
fn wind(p: vec3f, tile: u32, top: bool) -> vec3f {
  let kind = sways(tile);
  if opt.sway == 0. || kind == 0u || (kind == 1u && !top) { return p; }
  return p + gust_at(p, kind);
}
// How far the wind pushes a plant's top, or leaves.
fn gust_at(p: vec3f, kind: u32) -> vec3f {
  let q = p + frame.origin.xyz; let t = frame.eye.w;
  let gust = 0.6 + 0.4 * sin(t * 0.7 + (q.x + q.z) * 0.12);
  let amount = select(0.035, 0.09, kind == 1u) * opt.sway * gust;
  return amount * vec3f(sin(t * 1.9 + q.x * 1.3 + q.y), 0.35 * sin(t * 2.3 + q.z * 1.7), cos(t * 1.6 + q.z * 1.1 + q.y));
}
// Fire in the color that the resource pack gives it. The hottest parts stay whiter.
fn burnt(c: vec3f) -> vec3f {
  if frame.burns.y + frame.burns.z + frame.burns.w == 0. { return c; }
  let bright = luma(c);
  return mix(frame.burns.yzw, vec3f(1.), 0.55 * smoothstep(0.7, 2.2, bright)) * bright;
}
// The light of burning gas, from its dim edges to its core.
fn flame_color(heat: f32) -> vec3f {
  let c = mix(vec3f(1., 0.20, 0.02), vec3f(1., 0.52, 0.12), smoothstep(0.08, 0.6, heat))
        + vec3f(0., 0.16, 0.13) * smoothstep(0.55, 1., heat);
  return c * (0.75 + 1.6 * heat * heat);
}
