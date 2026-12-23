// Smoke, dust, sparks, drops and glows. The renderer moves them, and draws
// each as two triangles that face the eye. Solid pieces are ordinary models.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var depth: texture_depth_2d;
@group(1) @binding(2) var behind: texture_2d<f32>;
@group(1) @binding(3) var heaps: texture_3d<f32>; // how dense, and which way that rises
const PUFF = 0u; const DROP = 1u; const BUBBLE = 2u; const SPARK = 3u; const MOTE = 4u; const CANDLE = 5u; const TORCH = 6u;
struct Bit {
  @builtin(position) clip: vec4f,
  @location(0) spot: vec2f,  // from the middle, in sizes. Along a streak from its front
  @location(1) far: f32,     // blocks in front of the eye
  @location(2) around: vec3f, // light from all sides
  @location(3) sun: vec3f,
  @location(4) @interpolate(flat) color: vec4f,
  @location(5) @interpolate(flat) made: vec4f, // kind, age, heat, seed
  @location(6) @interpolate(flat) size: vec3f, // blocks, length of the streak in sizes, how much of a pixel it fills. Its tile plus one if it is a puff
  @location(7) world: vec3f,
  @location(8) @interpolate(flat) along: vec2f, // the streak on the screen
}
fn lit_by_small(p: vec3f) -> vec3f {
  var sum = vec3f(0.);
  for (var i = 0; i < i32(frame.more.x); i++) {
    let spot = frame.lights[i * 3]; let far = distance(spot.xyz, p);
    if far >= spot.w { continue; }
    sum += frame.lights[i * 3 + 1].rgb * pow(1. - pow(far / spot.w, 2.), 2.) / (0.35 + far * far);
  }
  return sum * opt.lamps;
}
@vertex fn bit(@builtin(vertex_index) i: u32, @location(0) a: vec4f, @location(1) b: vec4f,
               @location(2) c: vec4f, @location(3) d: vec4f) -> Bit {
  let corner = array(vec2f(-1., -1.), vec2f(1., -1.), vec2f(1., 1.), vec2f(-1., -1.), vec2f(1., 1.), vec2f(-1., 1.))[i];
  let code = u32(d.x); let kind = code & 15u; let late = code >= 16u;
  let at = a.xyz; let eye = frame.eye.xyz;
  let away = max(distance(at, eye), 0.05);
  let up = length(vec3f(frame.still[0].y, frame.still[1].y, frame.still[2].y));
  let pixel = away * 2. / (frame.size.y * up);
  // Small things stay about a pixel wide, and get dimmer instead.
  let least = select(0.55, 0., kind == PUFF || kind == TORCH) * pixel;
  let size = max(a.w, least);
  let fills = a.w / size;
  var wide = 1.; // how many sizes the glow around it takes
  if kind == SPARK { wide = 5.; }
  if kind == MOTE { wide = 4.; }
  let long = length(b.xyz);
  var right = frame.side.xyz; var high = frame.up.xyz;
  var spot = corner * wide;
  var p = at;
  var streak = 0.;
  if kind == CANDLE {
    // It stands upright, whatever way the eye looks.
    let way = at - eye;
    right = normalize(vec3f(-way.z, 0., way.x) + vec3f(1e-5, 0., 0.));
    high = vec3f(0., 1., 0.);
    p += (right * corner.x * 1.6 + high * (corner.y * 1.9 + 1.1)) * size;
  } else if kind == TORCH {
    // Large enough for all of the fire, from wherever the eye looks.
    let way = normalize(at - eye);
    right = normalize(vec3f(-way.z, 0., way.x) + vec3f(1e-5, 0., 0.));
    high = cross(right, way);
    high *= select(-1., 1., high.y >= 0.);
    let tall = (TORCH_HIGH + TORCH_LOW) * 0.5;
    p += (vec3f(0., (TORCH_HIGH - TORCH_LOW) * 0.5, 0.) - way * 0.1) * size;
    p += (right * corner.x * 0.32 + high * corner.y * (tall * abs(high.y) + 0.30 * abs(way.y) + 0.04)) * size;
  } else if long > size * 0.5 && kind != PUFF && kind != BUBBLE && kind != MOTE {
    let line = b.xyz / long;
    let across = normalize(cross(line, at - eye) + vec3f(1e-6, 0., 1e-6));
    streak = long / size;
    spot = vec2f(corner.x * wide, select(-wide, streak + wide, corner.y > 0.));
    p += (across * spot.x - line * spot.y) * size;
    right = across; high = -line;
  } else {
    p += (right * spot.x + high * spot.y) * size;
  }
  var out: Bit;
  if late { out.clip = frame.still * vec4f(p, 1.); } else { out.clip = frame.to_clip * vec4f(p, 1.); }
  out.spot = spot;
  out.far = dot(p - eye, cross(frame.up.xyz, frame.side.xyz));
  let level = light_at(at + vec3f(0., 0.1, 0.));
  let n = select(vec3f(0., 1., 0.), normalize(p - at + vec3f(0., 0.001, 0.)), kind == PUFF);
  out.around = around(level, vec3f(0., n.y, 0.)) + lit_by_small(at) + LIGHTNING * frame.flash.w * 0.4 * glow(level.x);
  out.sun = frame.lamp_color.rgb * frame.lamp.w * sunlit(select(at, p, kind == PUFF), level.x);
  if opt.fullbright > 0. { out.around = mix(out.around, vec3f(1.), opt.fullbright); out.sun *= 1. - opt.fullbright; }
  out.color = c;
  if kind == TORCH { out.around = at; out.sun = b.xyz; out.far = dot(at - eye, cross(frame.up.xyz, frame.side.xyz)); }
  out.made = vec4f(f32(kind), d.y, d.z, b.w);
  out.size = vec3f(size, streak, select(fills, d.w, kind == PUFF));
  out.world = p;
  out.along = vec2f(dot(high, frame.side.xyz), -dot(high, frame.up.xyz));
  return out;
}
// What is between the eye and a particle takes some of it away.
fn clear_to(far: f32) -> f32 {
  let deep = select(0., min(far, 60.) * frame.fluid.w, frame.fluid.w > 0.);
  return exp(-pow(far * haze() * opt.fog, 2.) - deep) * sight(far);
}
fn room(v: Bit) -> f32 { // blocks until something solid
  return far_of(textureLoad(depth, vec2i(v.clip.xy), 0)) - v.far;
}
// Clouds of any size: each is a ball that heaps of smoke eat into.
@fragment fn puff(v: Bit) -> @location(0) vec4f { return puff_at(v); }
fn puff_at(v: Bit) -> vec4f {
  if v.made.x > 0.5 { discard; }
  let r2 = dot(v.spot, v.spot);
  if r2 >= 1. { discard; }
  let deep = sqrt(1. - r2);
  let size = v.size.x;
  let space = saturate(room(v) / (size * (0.35 + 0.65 * deep)) + 0.12) * smoothstep(0.12, 0.35 + size * 0.6, v.far);
  if space <= 0. { discard; }
  let age = v.made.y; let seed = v.made.w;
  let toward = cross(frame.side.xyz, frame.up.xyz);
  let ball = frame.side.xyz * v.spot.x + frame.up.xyz * v.spot.y + toward * deep;
  // Look through it in a few places. The heaps roll outward and up as it grows,
  // and eat into it until only shreds are left.
  let shift = vec3f(seed, seed * 7.3, seed * 3.1) - vec3f(0., age * 0.10, 0.);
  let scale = 0.17 + 0.07 * age;
  var thick = 0.; var lean = vec3f(0.); var body = 0.;
  for (var k = 0; k < 3; k++) {
    let b = ball - toward * deep * f32(k) * 0.8;
    let q = b * scale + shift;
    let big = textureSampleLevel(heaps, again, q, 0.);
    let small = textureSampleLevel(heaps, again, q * 2.9 + big.gba * 0.06 - vec3f(0., age * 0.2, 0.), 0.);
    let lump = big.r * 0.64 + small.r * 0.36;
    let much = saturate((1. - length(b) * 0.92) * 1.5 + (lump - 0.62) * (1.7 + 1.5 * age) - 0.25 * age);
    thick += much * much * (3. - 2. * much);
    if k == 0 { lean = (big.gba - 0.5) * 1.2 + (small.gba - 0.5) * 0.8; body = lump; }
  }
  // Its own round edge never shows.
  thick *= 1. - smoothstep(0.6, 1., r2);
  if thick <= 0. { discard; }
  // Appears at once and thins out for the rest of its life.
  let life = smoothstep(0., 0.06, age) * pow(1. - age, 1.2);
  let alpha = (1. - exp(-thick * v.color.a * 1.5)) * life * space;
  if alpha < 0.002 { discard; }
  let n = normalize(ball * 0.8 + toward * 0.2 - lean * 1.8);
  let l = frame.lamp.xyz;
  let facing = saturate(dot(n, l) * 0.6 + 0.4);
  // Thin smoke glows when the sun is behind it.
  let through = pow(saturate(dot(-toward, l)), 5.) * (1. - alpha) * 1.6;
  let hollow = 0.6 + 0.4 * smoothstep(0.2, 0.7, body);
  let light = v.around * (0.72 + 0.33 * n.y) * hollow + v.sun * (facing * facing * 0.85 + through) * hollow;
  var own = v.color.rgb;
  if v.size.z > 0.5 {
    // Dust has the color of what it came from: the smallest size of its tile.
    let texel = textureSampleLevel(tiles, soft, vec2f(0.5), u32(v.size.z - 0.5), 99.);
    let whole = pow(texel.rgb / max(texel.a, 0.2), vec3f(2.2));
    // Powder is paler than the solid.
    own *= mix(whole, vec3f(luma(whole)), 0.35) * 0.9;
  }
  var c = own * light;
  let heat = v.made.z;
  if heat > 0.02 {
    // Hottest deep inside, where it shows between the heaps.
    let hot = heat * (1.25 - 0.8 * body) * (0.6 + 0.45 * deep);
    c += fire_color(hot) * hot * hot * 9. * opt.glow * mix(1., 0.35, opt.fullbright);
  } else if heat < 0. {
    // Vapor of a potion shines a little by itself.
    c += v.color.rgb * -heat * (0.25 + 0.75 * body) * opt.glow;
  }
  let clear = clear_to(v.far);
  return vec4f(c, 1.) * alpha * clear;
}
// The fire of a torch, as gas in a small space around the end of the stick. It
// starts on the wood, runs up all sides of it and closes above it, and tongues
// tear off at the top. How hot it is at a point, seen from the end of the stick.
const TORCH_LOW = 0.26; const TORCH_HIGH = 0.66;
fn torch_heat(q: vec3f, axis: vec3f, seed: vec3f, wrapped_: f32) -> f32 {
  let t = frame.eye.w; let y = q.y;
  if y < -TORCH_LOW || y > TORCH_HIGH { return 0.; }
  let up = saturate((y + TORCH_LOW) / (TORCH_LOW + TORCH_HIGH));
  // Below the end it follows the stick, and above that it turns upright.
  let lean = axis.xz / max(axis.y, 0.3) * select(0.12 * (1. - exp(-y / 0.12)), y, y < 0.);
  var r = vec3f(q.x - lean.x, y, q.z - lean.y);
  // Air drags it along, more so the higher it is.
  let gust = vec2f(noise(vec3f(t * 1.3, seed.xy)), noise(vec3f(seed.yx, t * 1.1))) - 0.5;
  let big = textureSampleLevel(heaps, again, seed + vec3f(r.x, r.y * 0.6 - t * 0.62, r.z) * 1.05, 0.);
  r += vec3f(gust.x, 0., gust.y) * 0.34 * up * up + (big.gba - 0.5) * vec3f(1., 0.4, 1.) * (0.03 + 0.19 * up);
  let fine = textureSampleLevel(heaps, again, seed.zxy + vec3f(r.x, r.y * 0.26 - t * 0.42, r.z) * 1.7, 0.).r;
  let wide = mix(0.235, 0.145, wrapped_) * smoothstep(0., 0.30, up + 0.10) * pow(saturate(1.04 - pow(up, 1.7)), 0.85) + 0.004;
  let inside = 1. - length(r.xz) / wide;
  return inside * 0.9 + (fine - 0.5) * (0.7 + 1.1 * up) + 0.03 - mix(0.02, 0.2, wrapped_) * up * up + 0.22 * wrapped_ * smoothstep(0.14, 0.02, y);
}
// Seen from the end of the stick `o`, along `d` for `most` blocks.
fn torch_fire(o: vec3f, d: vec3f, most: f32, axis: vec3f, seed: vec3f, wrapped_: f32) -> vec4f {
  // Only what is inside a cylinder around it.
  let a = max(dot(d.xz, d.xz), 1e-6); let b = dot(o.xz, d.xz);
  let inner = b * b - a * (dot(o.xz, o.xz) - 0.09);
  if inner <= 0. { return vec4f(0.); }
  var from_ = (-b - sqrt(inner)) / a; var to = (-b + sqrt(inner)) / a;
  let dy = select(d.y, 1e-5, abs(d.y) < 1e-5);
  let one = (-TORCH_LOW - o.y) / dy; let two = (TORCH_HIGH - o.y) / dy;
  from_ = max(max(from_, min(one, two)), 0.05); to = min(min(to, max(one, two)), most);
  if to <= from_ { return vec4f(0.); }
  let count = i32(clamp(34. - from_, 8., 32.));
  let stride = (to - from_) / f32(count);
  // The same places in every pixel: this never holds still long enough to
  // smooth noise away.
  var t = from_ + stride * 0.5;
  var left = 1.; var sum = vec3f(0.); var solid = 0.;
  for (var i = 0; i < count && left > 0.02; i++) {
    let q = o + d * t;
    let hot = torch_heat(q, axis, seed, wrapped_);
    if hot > 0. {
      let thick = smoothstep(0., 0.8, hot);
      // So dense around the end of the stick that it hides that, and ever
      // thinner toward the tips.
      let wrap = wrapped_ * smoothstep(0.17, 0.05, q.y) * smoothstep(-0.23, -0.11, q.y);
      let high = smoothstep(0.02, TORCH_HIGH * 0.95, q.y) * mix(0.6, 1., wrapped_);
      let part = exp(-thick * stride * mix(12. * (1. - high) * (1. - high) + 0.8 * (1. - high), 130., wrap));
      let heat = saturate(hot * 1.25 + 0.25 * wrap);
      var c = flame_color(heat);
      // The gas that leaves the wood burns blue.
      let low = smoothstep(-0.08, -TORCH_LOW, q.y);
      c = mix(c, vec3f(0.10, 0.22, 1.) * 0.9, low * 0.75 * (1. - smoothstep(0.1, 0.6, heat)));
      let taken = left * (1. - part);
      sum += c * taken; solid += taken * mix(mix(0.8, 0.3, high), 1., wrap);
      left *= part;
    }
    t += stride;
  }
  return vec4f(sum, solid);
}
fn torch_at(v: Bit) -> vec4f {
  let eye = frame.eye.xyz; let d = normalize(v.world - eye); let size = v.size.x;
  let z = textureLoad(depth, vec2i(v.clip.xy), 0);
  var most = 1e6;
  if z < 1. { most = far_of(z) / max(dot(d, cross(frame.up.xyz, frame.side.xyz)), 0.1); }
  return torch_fire((eye - v.around) / size, d, most / size, normalize(v.sun), fract(v.made.w * vec3f(17.3, 41.7, 73.1)), 1. - v.made.z);
}
// The same for a torch in the hand, which has a lens of its own.
@fragment fn torchlit(@builtin(position) at: vec4f) -> @location(0) vec4f {
  // Held items are thinner than their blocks, and this close a smaller fire will
  // do. It burns a little higher too, so that some of the wood shows.
  let size = frame.torch[0].w * 0.78; let axis = frame.torch[1].xyz;
  let screen = at.xy * frame.size.zw * 2. - 1.;
  let ray = vec3f(screen.x / frame.hand[0].x, -screen.y / frame.hand[1].y, -1.);
  var far = textureLoad(behind, vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(behind))), 0).r;
  // The painted flame isn't there, so it hides nothing.
  if dot(ray * far - frame.torch[0].xyz, axis) > 0. { far = 1e3; }
  let upright = vec3f(frame.side.y, frame.up.y, -cross(frame.up.xyz, frame.side.xyz).y);
  // It rises, but not into the eye of someone who looks down.
  let high = normalize(upright + axis);
  let side = normalize(cross(high, select(vec3f(0., 0., 1.), vec3f(1., 0., 0.), abs(high.z) > 0.9)));
  let turn = transpose(mat3x3f(side, high, cross(side, high)));
  let c = torch_fire(turn * (-frame.torch[0].xyz / size - axis * 0.11), turn * normalize(ray), far * length(ray) / size, turn * axis, vec3f(0.31, 0.62, 0.17), 1.);
  if c.a <= 0. { discard; }
  let used = select(1., 0.5, frame.mood.x > 0.);
  return vec4f(c.rgb * opt.glow * used * mix(1., 0.35, opt.fullbright), c.a);
}
// A small open flame. Tongues tear off at the top and rise.
fn flame_at(v: Bit) -> vec4f {
  let t = frame.eye.w; let seed = v.made.w * 40.;
  var x = v.spot.x * 1.6; let y = v.spot.y * 1.9 + 1.1;
  let h = (y + 0.55) / 3.4;
  if h < 0. || h > 1. { return vec4f(0.); }
  // It sways as a whole, and curls travel up through it.
  let gust = noise(vec3f(t * 1.7 + seed, seed, 0.)) - 0.5;
  let curl = noise(vec3f(x * 0.7 + seed, y * 1.1 - t * 4.2, t * 0.8)) - 0.5;
  let fine = noise(vec3f(x * 2.1 + seed, y * 2.3 - t * 7.5, t * 1.7 + 9.)) - 0.5;
  x += (gust * 0.9 + curl * 1.5 + fine * 0.5) * h * h * 1.1 + curl * 0.22 * h;
  // Where it meets the wood, it is as wide as the torch from corner to corner.
  let wide = 0.82 * pow(saturate(h * 7.), 0.5) * pow(1. - saturate((h - 0.17) / 0.83), 0.9) + 0.02;
  let inside = 1. - abs(x) / wide;
  let gas = noise(vec3f(x * 1.9 + seed, y * 1.3 - t * 5.2, t * 1.1 + 4.)) * 0.62
          + noise(vec3f(x * 4.3, y * 2.9 - t * 8.4, t * 1.9 + seed)) * 0.38;
  let hot = inside * 0.95 + (gas - 0.5) * (0.5 + 1.5 * h) - 0.42 * h * h;
  if hot <= 0. { return vec4f(0.); }
  let thick = smoothstep(0., 0.34, hot) * smoothstep(0., 0.10, h);
  // Orange where it is thin and high up, nearly white low in the middle.
  let heat = saturate(hot * 1.15) * (1. - 0.35 * h);
  let c = mix(vec3f(1., 0.22, 0.02), vec3f(1., 0.62, 0.20), smoothstep(0.08, 0.55, heat))
        + vec3f(0., 0.14, 0.24) * smoothstep(0.55, 0.95, heat);
  let blue = vec3f(0.06, 0.14, 0.6) * smoothstep(0.16, 0.02, h) * smoothstep(0., 0.3, inside) * 0.5;
  return vec4f(c * (0.9 + 5.2 * heat * heat) * thick + blue, thick * 0.82);
}
// How much smoke and flames hide of what the game draws over the picture, such as
// a slime. Here `behind` is how far away that is.
@fragment fn veil(v: Bit) -> @location(0) vec4f {
  let c = vec2i(v.clip.xy * frame.size.zw * vec2f(textureDimensions(behind)));
  if v.far > textureLoad(behind, c, 0).r { discard; }
  if u32(v.made.x) == TORCH { return vec4f(torch_at(v).a * clear_to(v.far)); }
  if u32(v.made.x) == CANDLE { return vec4f(flame_at(v).a * clear_to(v.far)); }
  return vec4f(puff_at(v).a);
}
@fragment fn sharp(v: Bit) -> @location(0) vec4f {
  if v.made.x < 0.5 { discard; }
  let kind = u32(v.made.x); let age = v.made.y;
  let space = room(v);
  if space < -0.01 && kind != TORCH { discard; }
  let clear = clear_to(v.far) * smoothstep(0.04, 0.12, v.far);
  if kind == TORCH {
    let c = torch_at(v);
    let used = select(1., 0.5, frame.mood.x > 0.);
    return vec4f(c.rgb * opt.glow * used * mix(1., 0.35, opt.fullbright), c.a) * clear;
  }
  if kind == CANDLE {
    let c = flame_at(v);
    let life = smoothstep(0., 0.1, age) * smoothstep(1., 0.6, age);
    let used = select(1., 0.5, frame.mood.x > 0.);
    return vec4f(c.rgb * opt.glow * used * mix(1., 0.35, opt.fullbright), c.a) * clear * life;
  }
  let along = clamp(v.spot.y, 0., v.size.y);
  let off = vec2f(v.spot.x, v.spot.y - along);
  let r = length(off);
  if kind == SPARK || kind == MOTE {
    var c = v.color.rgb * v.color.a;
    var left = smoothstep(1., 0.55, age) * smoothstep(-0.01, 0.02, age);
    if v.made.z > 0. {
      let hot = v.made.z;
      c = fire_color(hot) * hot * hot * mix(14., 5., smoothstep(0.012, 0.045, v.size.x)); left = smoothstep(1., 0.85, age);
    }
    var core = exp(-r * r * 1.4); var halo = 0.035 / (1. + r * r) * smoothstep(5., 2.5, r);
    if kind == MOTE {
      core = exp(-r * r * 1.1); halo = 0.05 * exp(-r * 0.9) * smoothstep(4., 2.2, r);
      // Dust turns in the air, so it glints now and then.
      left *= 0.55 + 0.45 * sin(frame.eye.w * (3. + 5. * v.made.w) + v.made.w * 60.);
      left *= smoothstep(0., 0.12, age);
    }
    // The front of a streak is the brightest.
    let tail = 1. - 0.7 * along / max(v.size.y, 0.001) * step(0.01, v.size.y);
    let bright = (core + halo) * left * tail * min(v.size.z * 1.4, 1.) * smoothstep(-0.01, 0.03, space);
    return vec4f(c * bright * clear * opt.glow * mix(1., 0.4, opt.fullbright), 0.);
  }
  if r >= 1. { discard; }
  // Water bends what is behind it and mirrors the sky.
  let high = sqrt(1. - r * r);
  let view = select(off, vec2f(-v.along.y, v.along.x) * off.x + v.along * off.y, v.size.y > 0.);
  let flat_ = vec2f(view.x, -view.y);
  let forward = cross(frame.up.xyz, frame.side.xyz);
  let n = normalize(frame.side.xyz * flat_.x + frame.up.xyz * flat_.y - forward * high);
  let d = normalize(v.world - frame.eye.xyz);
  let rim = pow(1. - high, 3.);
  let sky_ = surroundings(reflect(d, n), light_at(v.world));
  let spec = shine(n, -d, frame.lamp.xyz, 0.12, vec3f(0.02)) * v.sun;
  let edge = smoothstep(1., 0.8, r) * min(v.size.z * 1.6, 1.);
  let px = v.clip.xy * frame.size.zw;
  if kind == BUBBLE {
    // Mostly rim, with a bright spot where the light comes from.
    let shown = textureSampleLevel(behind, soft, px - vec2f(flat_.x, -flat_.y) * 0.004 / max(v.far, 0.3), 0.).rgb;
    let ring_ = smoothstep(0.55, 0.95, r);
    let spark = smoothstep(0.30, 0.05, length(flat_ - vec2f(-0.35, 0.42)));
    let c = shown * (1. - ring_ * 0.35) + v.around * (ring_ * 0.42 + spark * 0.9);
    let much = (0.35 + 0.65 * max(ring_, spark)) * edge * clear * smoothstep(1., 0.93, age);
    return vec4f(c, 1.) * much;
  }
  // A drop shows a small picture of everything behind it, upside down.
  let bend = vec2f(flat_.x, -flat_.y) * -0.05 / max(v.far, 0.5);
  let shown = textureSampleLevel(behind, soft, clamp(px + bend, vec2f(0.), vec2f(1.)), 0.).rgb;
  let c = shown * 0.82 + sky_ * (0.10 + 0.75 * rim) + spec * 1.5 + v.around * 0.05;
  // The faster it is, the more it blurs into its streak.
  let blurs = mix(0.9, 0.5, saturate(v.size.y / 14.));
  return vec4f(c, 1.) * edge * blurs * clear;
}
