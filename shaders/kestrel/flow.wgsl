// Small simulations of fire, lava and water. Each covers a square that repeats
// without a seam, so one of each is enough for the whole world.
//
// Fire is hot gas in three dimensions: it rises because it is hot, drags the air
// around it along, and cools. Lava is a thick sheet that wells up, spreads, and
// grows a skin that the flow stretches and tears. Water is a sea of waves, each
// as fast as gravity makes a wave of its length.
@group(1) @binding(0) var tiling: sampler;
@group(1) @binding(1) var gas: texture_3d<f32>;   // speed in blocks per second, heat
@group(1) @binding(2) var push: texture_3d<f32>;  // pressure, how much gas piles up
@group(1) @binding(3) var molten: texture_2d<f32>; // lava: speed, heat, skin
@group(1) @binding(4) var out_volume: texture_storage_3d<rgba16float, write>;
@group(1) @binding(5) var out_sheet: texture_storage_2d<rgba16float, write>;

const STEP = 1. / 60.;
fn wrapped(p: vec3i, period: vec3i) -> vec3f { return vec3f(((p % period) + period) % period); }
// Noise that repeats after `period` cells. The last part of p runs freely.
fn tiled(p: vec3f, period: i32) -> f32 {
  let i = vec3i(floor(p)); let f = p - floor(p); let w = f * f * f * (f * (f * 6. - 15.) + 10.);
  let all = vec3i(period, period, 4096);
  var c: array<f32, 8>;
  for (var k = 0; k < 8; k++) { c[k] = point_noise(wrapped(i + vec3i(k & 1, (k >> 1u) & 1, k >> 2u), all)); }
  let low = mix(mix(c[0], c[1], w.x), mix(c[2], c[3], w.x), w.y);
  let high = mix(mix(c[4], c[5], w.x), mix(c[6], c[7], w.x), w.y);
  return mix(low, high, w.z);
}

// ---- Fire ----
fn gas_size() -> vec3f { return vec3f(textureDimensions(gas)); }
fn cell_in(c: vec3i) -> vec3i {
  let n = vec3i(textureDimensions(gas));
  return vec3i((c.x + n.x) % n.x, clamp(c.y, 0, n.y - 1), (c.z + n.z) % n.z);
}
@compute @workgroup_size(4, 4, 4) fn fire_move(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id); let n = gas_size(); let each = 24.;
  if any(id >= vec3u(n)) { return; }
  let t = frame.eye.w;
  let v = textureLoad(gas, c, 0).xyz;
  // Halfway back first, for paths that curve.
  let half_ = textureSampleLevel(gas, tiling, (vec3f(c) + 0.5 - v * STEP * each * 0.5) / n, 0.).xyz;
  let from_ = (vec3f(c) + 0.5 - half_ * STEP * each) / n;
  var now = textureSampleLevel(gas, tiling, from_, 0.);
  if from_.y > 1. { now = vec4f(0.); }
  let at = (vec3f(c) + 0.5) / each;
  // Swirls that the grid is too coarse to grow by itself.
  let l = textureLoad(gas, cell_in(c - vec3i(1, 0, 0)), 0); let r = textureLoad(gas, cell_in(c + vec3i(1, 0, 0)), 0);
  let d = textureLoad(gas, cell_in(c - vec3i(0, 1, 0)), 0); let u = textureLoad(gas, cell_in(c + vec3i(0, 1, 0)), 0);
  let b = textureLoad(gas, cell_in(c - vec3i(0, 0, 1)), 0); let f = textureLoad(gas, cell_in(c + vec3i(0, 0, 1)), 0);
  let spin = vec3f((u.z - d.z) - (f.y - b.y), (f.x - b.x) - (r.z - l.z), (r.y - l.y) - (u.x - d.x));
  let slope = vec3f(r.a - l.a, u.a - d.a, f.a - b.a);
  let curl = cross(slope / (length(slope) + 0.02), spin);
  let shake = vec3f(tiled(vec3f(at.x * 4., at.z * 4., t * 2.6 + at.y * 3.), 16), 0.5,
                    tiled(vec3f(at.x * 4., at.z * 4., t * 2.6 + at.y * 3. + 77.), 16)) - 0.5;
  now += vec4f((curl * 5. + shake * 16. * min(now.a, 1.)) * STEP, 0.);
  now.y += (now.a * 21. - now.y * 0.9) * STEP;
  now = vec4f(now.xyz * (1. - 0.6 * STEP), now.a);
  // Thin parts lose their heat first, which is what makes tongues.
  now.a = max(now.a - (0.62 + 0.75 * now.a) * STEP, 0.);
  if c.y < 4 {
    let bed = tiled(vec3f(at.x * 3., at.z * 3., t * 1.3), 12) * 0.62 + tiled(vec3f(at.x * 8., at.z * 8., t * 2.9), 32) * 0.38;
    let fuel = smoothstep(0.36, 0.62, bed);
    now.a = mix(now.a, fuel * 1.15, 0.35);
    now.y = mix(now.y, 0.5 + 1.1 * fuel, 0.3);
  }
  textureStore(out_volume, c, clamp(now, vec4f(-9., -9., -9., 0.), vec4f(9., 9., 9., 2.)));
}
@compute @workgroup_size(4, 4, 4) fn fire_pile(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  if any(id >= textureDimensions(gas)) { return; }
  let more = textureLoad(gas, cell_in(c + vec3i(1, 0, 0)), 0).x - textureLoad(gas, cell_in(c - vec3i(1, 0, 0)), 0).x
           + textureLoad(gas, cell_in(c + vec3i(0, 1, 0)), 0).y - textureLoad(gas, cell_in(c - vec3i(0, 1, 0)), 0).y
           + textureLoad(gas, cell_in(c + vec3i(0, 0, 1)), 0).z - textureLoad(gas, cell_in(c - vec3i(0, 0, 1)), 0).z;
  textureStore(out_volume, c, vec4f(textureLoad(push, c, 0).x * 0.8, more * 0.5, 0., 0.));
}
fn pressed(c: vec3i) -> f32 {
  if c.y >= i32(textureDimensions(push).y) { return 0.; } // open at the top
  return textureLoad(push, cell_in(c), 0).x;
}
@compute @workgroup_size(4, 4, 4) fn fire_press(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  if any(id >= textureDimensions(gas)) { return; }
  let own = textureLoad(push, c, 0).y;
  let sum = pressed(c + vec3i(1, 0, 0)) + pressed(c - vec3i(1, 0, 0)) + pressed(c + vec3i(0, 1, 0))
          + pressed(c - vec3i(0, 1, 0)) + pressed(c + vec3i(0, 0, 1)) + pressed(c - vec3i(0, 0, 1));
  textureStore(out_volume, c, vec4f((sum - own) / 6., own, 0., 0.));
}
@compute @workgroup_size(4, 4, 4) fn fire_join(@builtin(global_invocation_id) id: vec3u) {
  let c = vec3i(id);
  if any(id >= textureDimensions(gas)) { return; }
  let now = textureLoad(gas, c, 0);
  let slope = vec3f(pressed(c + vec3i(1, 0, 0)) - pressed(c - vec3i(1, 0, 0)), pressed(c + vec3i(0, 1, 0)) - pressed(c - vec3i(0, 1, 0)),
                    pressed(c + vec3i(0, 0, 1)) - pressed(c - vec3i(0, 0, 1))) * 0.5;
  textureStore(out_volume, c, vec4f(now.xyz - slope, now.a));
}

// ---- Lava ----
fn sheet_at(c: vec2i) -> vec4f {
  let n = vec2i(textureDimensions(molten));
  return textureLoad(molten, (c + n) % n, 0);
}
fn stir(q: vec2f, t: f32) -> f32 {
  return tiled(vec3f(q * 0.25, t * 0.035), 4) * 1.6 + tiled(vec3f(q * 0.75 + 5., t * 0.06 + 9.), 12) * 0.35;
}
@compute @workgroup_size(8, 8) fn lava_move(@builtin(global_invocation_id) id: vec3u) {
  let c = vec2i(id.xy); let n = vec2f(textureDimensions(molten));
  let each = n.x / 16.; let q = (vec2f(c) + 0.5) / each; let t = frame.eye.w;
  let mid = sheet_at(c);
  let far = 3;
  let l = sheet_at(c - vec2i(far, 0)); let r = sheet_at(c + vec2i(far, 0));
  let d = sheet_at(c - vec2i(0, far)); let u = sheet_at(c + vec2i(0, far));
  // Too thick to coast: what pushes it sets its speed. Hot parts well up and
  // spread, and slow currents below turn the sheet.
  let e = 0.05;
  let s = stir(q, t);
  let turn = vec2f(stir(q + vec2f(0., e), t) - s, s - stir(q + vec2f(e, 0.), t)) / e;
  let spread = -vec2f(r.z - l.z, u.z - d.z) * each / (2. * f32(far));
  var v = mix((l.xy + r.xy + d.xy + u.xy) * 0.25, turn * 0.36 + spread * 0.09, 0.06);
  let back = (vec2f(c) + 0.5 - v * STEP * each) / n;
  let was = textureSampleLevel(molten, tiling, back, 0.);
  let well = smoothstep(0.60, 0.80, tiled(vec3f(q * 0.5 + 3., t * 0.05 + 40.), 8));
  let pulled = max((r.x - l.x + u.y - d.y) * each / (2. * f32(far)), 0.);
  let heat = was.z + (well * 0.40 + min(pulled, 1.5) * 0.30 + 0.07 - was.z * 0.42) * STEP;
  let grain = tiled(vec3f(q * 1.5, t * 0.05), 24) * 0.55 + tiled(vec3f(q * 3.5 + 7., t * 0.08), 56) * 0.30
            + tiled(vec3f(q * 8. + 1., t * 0.1), 128) * 0.15;
  let skin = was.a + (grain - was.a) * 0.28 * STEP;
  textureStore(out_sheet, c, vec4f(clamp(v, vec2f(-2.), vec2f(2.)), clamp(heat, 0., 1.5), select(skin, grain, was.a == 0.)));
}
// Height and heat from a point's state. Tears are low and hot, plates stand up.
fn crust(s: vec4f) -> vec2f {
  let ridge = 1. - abs(s.a * 2. - 1.) * 6.5;           // where two parts of the skin part
  let tear = smoothstep(0.50 - 1.4 * s.z, 1.0, ridge);
  let plate = 1. - tear;
  let heat = max(tear * (0.62 + 0.5 * s.z), s.z * s.z * 0.55);
  return vec2f(plate * (0.62 + 0.55 * abs(s.a - 0.5)) + s.z * 0.22, heat);
}
@compute @workgroup_size(8, 8) fn lava_face(@builtin(global_invocation_id) id: vec3u) {
  let c = vec2i(id.xy); let each = f32(textureDimensions(molten).x) / 16.;
  var sum = vec2f(0.);
  let mid = crust(sheet_at(c));
  let l = crust(sheet_at(c - vec2i(1, 0))); let r = crust(sheet_at(c + vec2i(1, 0)));
  let d = crust(sheet_at(c - vec2i(0, 1))); let u = crust(sheet_at(c + vec2i(0, 1)));
  sum = mid * 0.4 + (l + r + d + u) * 0.15;
  textureStore(out_sheet, c, vec4f(sum.x, sum.y, (r.x - l.x) * each * 0.5, (u.x - d.x) * each * 0.5));
}

// ---- Water ----
const WAVES = 44;
@compute @workgroup_size(8, 8) fn water_face(@builtin(global_invocation_id) id: vec3u) {
  let c = vec2i(id.xy); let each = f32(textureDimensions(out_sheet).x) / 16.;
  let q = (vec2f(c) + 0.5) / each; let t = frame.eye.w;
  var height = -0.02; var slope = vec2f(0.); var bend = 0.;
  for (var i = 0; i < WAVES; i++) {
    let r = vec3f(scramble(vec3u(u32(i) + 11u, 7u, 3u)) >> vec3u(8u)) / 16777216.;
    // From eight blocks long to a third of a block, mostly with the wind.
    let size = 2. * pow(23., f32(i) / f32(WAVES - 1));
    let way = 0.6 + (r.x + r.y - 1.) * (1.1 + 1.1 * f32(i) / f32(WAVES));
    let k = round(vec2f(cos(way), sin(way)) * size) * 2. * PI / 16.;
    let long = max(length(k), 0.1);
    let speed = sqrt(9.8 * long * tanh(long * 0.9));
    let turn = dot(k, q) - speed * t + r.z * 2. * PI;
    let tall = 0.034 / pow(long, 1.25);
    let s = sin(turn); let o = cos(turn); let h = tall * exp(s - 1.);
    height += h; slope += h * o * k; bend += h * (o * o - s) * long * long;
  }
  textureStore(out_sheet, c, vec4f(height, slope, bend));
}

// The same picture at half the size, for things far away.
@compute @workgroup_size(8, 8) fn halve(@builtin(global_invocation_id) id: vec3u) {
  let c = vec2i(id.xy) * 2;
  if any(id.xy >= textureDimensions(out_sheet)) { return; }
  textureStore(out_sheet, id.xy, (sheet_at(c) + sheet_at(c + vec2i(1, 0)) + sheet_at(c + vec2i(0, 1)) + sheet_at(c + vec2i(1, 1))) * 0.25);
}
