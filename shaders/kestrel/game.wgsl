// Pictures from a game that draws some things itself, such as mobs and
// particles. Solid ones join the world before it is lit. Thin ones, such as a
// block outline, go over the finished picture.
@group(1) @binding(0) var made: texture_2d<f32>;  // color times alpha, and alpha
@group(1) @binding(1) var reach: texture_2d<f32>; // blocks in front of the eye
@group(1) @binding(2) var front: texture_2d<f32>; // the hand, like `made`
@group(1) @binding(3) var veiled: texture_2d<f32>; // what smoke hides, in the last number
@group(1) @binding(4) var built: texture_depth_2d; // blocks, for a game that doesn't know them
struct Made {
  @location(0) color: vec4f,
  @location(1) normal: vec4f,
  @location(2) level: vec4f,
  @location(3) matter: vec4f,
  @builtin(frag_depth) depth: f32,
}
// Things are solid from here on. The last few steps say what they are made of,
// because the game's picture has room for nothing else.
const SOLID = 0.92;
// Things that hide this much, such as the edge of a slime, are lit like solid
// ones. Over the finished picture they would shine from far away.
const THICK = 0.6;
// Roughness, reflection or metal, and glow.
fn made_of(alpha: f32, bright: f32) -> vec3f {
  let code = i32(alpha * 255. + 0.5);
  if code >= 254 { return vec3f(0.8, 0.04, 0.); }
  if code >= 247 { return vec3f(0.8, 0.04, smoothstep(0.35, 0.95, bright) * 6. / 16.); } // flames and the like
  if code >= 243 { return vec3f(0.32, 230. / 255., 0.); } // iron
  if code >= 240 { return vec3f(0.24, 231. / 255., 0.); } // gold
  if code >= 236 { return vec3f(0.12, 0.17, 0.); }        // diamond
  return vec3f(0.8, 0.04, 0.);
}
fn depth_of(z: f32) -> f32 {
  let n = frame.info.z; let f = frame.info.w;
  return clamp(f * (z - n) / (max(z, n) * (f - n)), 0., 0.999999);
}
// Whether a block hides something thin this far away. Lines on a block stay.
fn hidden_by(at: vec2f, far: f32) -> bool {
  if KNOWS || far > 90000. { return false; }
  let n = frame.info.z; let f = frame.info.w;
  let wall = n * f / (f - textureLoad(built, vec2i(at * frame.size.zw * vec2f(textureDimensions(built))), 0) * (f - n));
  return far > wall * 1.002 + 0.01;
}
// Measured from the eye. Small numbers keep neighboring points exact, which
// their slope depends on.
fn spot(c: vec2i) -> vec3f { return toward(c) * textureLoad(reach, inside(c), 0).r; }
fn inside(c: vec2i) -> vec2i { return clamp(c, vec2i(0), vec2i(textureDimensions(reach)) - 1); }
fn toward(c: vec2i) -> vec3f { // one block deep
  let size = vec2i(textureDimensions(reach));
  let at = (vec2f(inside(c)) + 0.5) / vec2f(size) * 2. - 1.;
  let m = frame.still;
  let x = vec3f(m[0].x, m[1].x, m[2].x); let y = vec3f(m[0].y, m[1].y, m[2].y);
  return cross(frame.up.xyz, frame.side.xyz) + x / dot(x, x) * at.x - y / dot(y, y) * at.y;
}
// The slope toward whichever neighbor belongs to the same surface.
fn slope(c: vec2i, step: vec2i, p: vec3f) -> vec3f {
  return nearest(spot(c + step) - p, p - spot(c - step), p, (toward(c + step) - toward(c)) * textureLoad(reach, inside(c), 0).r);
}
// Something a single pixel wide has no neighbor of its own. It faces the eye,
// as the far background would give it no slope at all and leave a black dot.
fn nearest(a: vec3f, b: vec3f, p: vec3f, flat_: vec3f) -> vec3f {
  let one = dot(a, a); let two = dot(b, b);
  if !(min(one, two) < dot(p, p) * 0.02) { return flat_; }
  return select(b, a, one < two);
}
@fragment fn things(@builtin(position) at: vec4f) -> Made {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a < THICK { discard; }
  let whole = texel.a >= SOLID;
  let p = spot(c);
  var n = cross(slope(c, vec2i(0, 1), p), slope(c, vec2i(1, 0), p));
  let way = -p;
  n = select(normalize(way), normalize(n), dot(n, n) > 1e-14);
  n = select(n, -n, dot(n, way) < 0.);
  var out: Made;
  let color = pow(texel.rgb / select(texel.a, 1., whole), vec3f(2.2));
  let made = made_of(select(1., texel.a, whole), max(texel.r, max(texel.g, texel.b)));
  out.color = vec4f(color, made.z);
  out.normal = vec4f(n * 0.5 + 0.5, 1.);
  out.level = vec4f(light_at(frame.eye.xyz + p + n * 0.2), 1., made.x);
  out.matter = vec4f(made.y, 0., 1., 0.);
  out.depth = depth_of(textureLoad(reach, c, 0).r);
  return out;
}
@fragment fn thin(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  let hand = textureLoad(front, vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(front))), 0).a;
  if texel.a >= THICK || texel.a == 0. || hand >= SOLID { discard; }
  // Outlines and rain may float in the open, so far ones use the eye's light.
  let far = textureLoad(reach, c, 0).r;
  if hidden_by(at.xy, far) { discard; }
  let here = light_at(frame.eye.xyz + select(vec3f(0.), spot(c), far < 48.));
  // The picture is already as the screen shows it, where levels look even.
  return vec4f(texel.rgb * even(here), texel.a) * sight(far) * (1. - smoked(at.xy));
}
// How much of a see-through thing `smoky` draws, because smoke is in front.
fn smoked(at: vec2f) -> f32 {
  let smoke = textureLoad(veiled, vec2i(at * frame.size.zw * vec2f(textureDimensions(veiled))), 0).a;
  return smoothstep(0.01, 0.22, smoke);
}
// Those parts of see-through things, lit like the world. Smoke goes over them.
@fragment fn smoky(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  let part = smoked(at.xy);
  if texel.a >= THICK || texel.a == 0. || part == 0. { discard; }
  let far = textureLoad(reach, c, 0).r;
  if hidden_by(at.xy, far) { discard; }
  let p = frame.eye.xyz + select(vec3f(0.), spot(c), far < 48.);
  let level = light_at(p);
  var light = around(level, vec3f(0., 0.4, 0.)) + frame.lamp_color.rgb * frame.lamp.w * sunlit(p, level.x) * 0.45;
  light = mix(light, vec3f(1.), opt.fullbright);
  return vec4f(pow(texel.rgb / texel.a, vec3f(2.2)) * light, 1.) * texel.a * sight(far) * part;
}
fn even(level: vec2f) -> f32 {
  let least = max(max(select(0.06, 0.5, frame.mood.x > 0.), opt.fullbright), frame.mood.z * 0.8);
  return max(max(level.x * max(frame.sun.w, 0.18), level.y), least);
}

// The hand and what it holds. Its lens differs from the world's.
fn held(c: vec2i) -> vec3f { return held_toward(c) * textureLoad(reach, inside(c), 0).r; }
fn held_toward(c: vec2i) -> vec3f {
  let at = (vec2f(inside(c)) + 0.5) / vec2f(textureDimensions(reach)) * 2. - 1.;
  return vec3f(at.x / frame.hand[0].x, -at.y / frame.hand[1].y, -1.);
}
fn held_slope(c: vec2i, step: vec2i, p: vec3f) -> vec3f {
  return nearest(held(c + step) - p, p - held(c - step), p, (held_toward(c + step) - held_toward(c)) * textureLoad(reach, inside(c), 0).r);
}
// What one pixel of the hand shows, as the game drew it a second time.
@group(1) @binding(2) var palms: texture_2d<f32>;  // light on it from each side, then the sun
@group(1) @binding(3) var parts: texture_2d<f32>;  // see `held_part`
@group(1) @binding(4) var bare: texture_2d<f32>;   // its color without light
@group(1) @binding(5) var on_sheet: texture_2d<u32>;  // which tile is where on the game's sheet
@group(1) @binding(6) var held_bumps: texture_2d_array<f32>;
@group(1) @binding(7) var held_matter: texture_2d_array<f32>;
@group(1) @binding(8) var held_eye: texture_2d<f32>; // how bright the world looks
struct Part {
  n: vec3f, across: vec3f, down: vec3f, // seen from the eye: right, up and back
  uv: vec2f,   // on the sheet
  fine: f32,   // how many sizes too large its picture is
  known: bool, // whether it comes from the sheet
}
fn unfold(o: vec2f) -> vec3f {
  var m = vec3f(o, 1. - abs(o.x) - abs(o.y));
  if m.z < 0. { m = vec3f((1. - abs(m.yx)) * select(vec2f(1.), vec2f(-1.), m.xy < vec2f(0.)), m.z); }
  return normalize(m);
}
fn held_part(v: vec4f) -> Part {
  let q = u32(v.x); let across = u32(v.y); let down = u32(v.z);
  let n = unfold(vec2f(f32(q >> 12u), f32(q & 4095u)) / 4095. * 2. - 1.);
  let side = normalize(cross(n, select(vec3f(0., 1., 0.), vec3f(1., 0., 0.), abs(n.y) > 0.9)));
  let up = cross(side, n);
  let turn = ((f32((across >> 1u) & 127u) + 0.5) / 128. - 0.5) * 2. * PI;
  let x = side * cos(turn) + up * sin(turn);
  let y = cross(n, x) * select(-1., 1., (across & 1u) == 1u);
  let fine = down & 255u;
  return Part(n, x, y, vec2f(f32(across >> 8u), f32(down >> 8u)) / 65535., (f32(fine) - 1.) / 16., fine > 0u);
}
// Light around the hand gathers in six sides over a few frames. The seventh
// pixel is the sun, with whatever stands in its way.
@group(1) @binding(0) var old_palms: texture_2d<f32>;
@fragment fn palm(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let i = i32(at.x);
  let eye = frame.eye.xyz;
  let level = light_at(eye);
  let ways = array(vec3f(1., 0., 0.), vec3f(-1., 0., 0.), vec3f(0., 1., 0.), vec3f(0., -1., 0.), vec3f(0., 0., 1.), vec3f(0., 0., -1.));
  var light = vec3f(0.);
  if i == 6 {
    if frame.lamp.w > 0. {
      let side = normalize(cross(frame.lamp.xyz, vec3f(0., 0.3, 1.))); let up = cross(frame.lamp.xyz, side);
      for (var k = 0; k < 6; k++) {
        let r = random(at.xy, u32(k)).xy - 0.5;
        // The player casts a shadow too, so look for the sun from outside the head.
        let base = eye + (side * r.x + up * r.y) * 0.4;
        if HARDWARE && opt.rays > 0. && opt.ray_shadows > 0. && opt.shadows > 0. { light += ray_through(base, frame.lamp.xyz, 300., false) / 6.; }
        else { light += vec3f(sunlit(base + frame.lamp.xyz * 0.9, level.x)) / 6.; }
      }
    }
  } else {
    let n = ways[i];
    light = around(level, n);
    if opt.bounce > 0. {
      light = vec3f(0.);
      let side = ways[(i + 2) % 6]; let up = cross(side, n);
      for (var k = 0; k < 16; k++) {
        let r = random(at.xy, u32(k));
        let turn = r.y * 2. * PI; let out = sqrt(r.x);
        light += min(gather_ray(eye, normalize(side * cos(turn) * out + up * sin(turn) * out + n * sqrt(1. - r.x)), 48, level).light, vec3f(8.)) / 16.;
      }
      light += lamps(level.y) * mix(0.7, 0.5, saturate(opt.tinge)) + everywhere() * 0.7;
    }
    for (var k = 0; k < i32(frame.more.x); k++) {
      let spot = frame.lights[k * 3]; let way = spot.xyz - eye; let far = length(way);
      if far >= spot.w || dot(frame.lights[k * 3 + 2].xyz, frame.lights[k * 3 + 2].xyz) > 0. { continue; }
      light += frame.lights[k * 3 + 1].rgb * pow(1. - pow(far / spot.w, 2.), 2.) / (0.35 + far * far) * max(dot(n, way / max(far, 0.01)), 0.) * opt.lamps;
    }
  }
  let old = textureLoad(old_palms, vec2i(at.xy), 0);
  let count = select(1., min(old.a + 1., 30.), frame.info.y > 0.5);
  return vec4f(mix(old.rgb, light, 1. / count), count);
}
fn palm_light(n: vec3f) -> vec3f {
  let w = n * n;
  return textureLoad(palms, vec2i(select(0, 1, n.x < 0.), 0), 0).rgb * w.x + textureLoad(palms, vec2i(select(2, 3, n.y < 0.), 0), 0).rgb * w.y
       + textureLoad(palms, vec2i(select(4, 5, n.z < 0.), 0), 0).rgb * w.z;
}
// Whether another part of the hand is between this one and the sun.
fn held_shadow(p: vec3f, l: vec3f) -> f32 {
  let size = vec2f(textureDimensions(reach));
  var clear = 1.;
  for (var i = 0; i < 14; i++) {
    let q = p + l * (0.012 + (f32(i) + 0.5) * 0.028);
    if q.z > -0.06 { break; }
    let at = vec2f(q.x * frame.hand[0].x, -q.y * frame.hand[1].y) / -q.z * 0.5 + 0.5;
    if any(at < vec2f(0.)) || any(at >= vec2f(1.)) { break; }
    let c = vec2i(at * size);
    let deep = -q.z - textureLoad(reach, c, 0).r;
    if deep > 0.006 && deep < 0.35 && textureLoad(made, c, 0).a >= SOLID { clear *= 0.35; if clear < 0.1 { return 0.; } }
  }
  return smoothstep(0.1, 1., clear);
}
@fragment fn hold(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a < SOLID { discard; }
  let p = held(c);
  // A real flame takes the place of the painted end of a torch.
  let end = p - frame.torch[0].xyz;
  if frame.torch[0].w > 0. && dot(end, frame.torch[1].xyz) > 0. && length(end) < frame.torch[0].w * 0.3 { discard; }
  let raw = textureLoad(parts, c, 0);
  let whole = raw.a > 0.5;
  let part = held_part(raw);
  var color_ = texel.rgb;
  var face: vec3f;
  if whole { face = part.n; color_ = textureLoad(bare, c, 0).rgb; }
  else {
    face = cross(held_slope(c, vec2i(0, 1), p), held_slope(c, vec2i(1, 0), p));
    face = select(vec3f(0., 0., 1.), normalize(face), dot(face, face) > 1e-16);
    face = select(face, -face, dot(face, p) > 0.);
  }
  let albedo = pow(color_, vec3f(2.2));
  var item = frame.held[0].xyz;
  let pick = i32(frame.held[0].w);
  if pick > 0 && picked(pick, color_) > frame.held[1].w { item = frame.held[1].xyz; }
  item.z *= smoothstep(0.3, 0.7, luma(color_));
  var n = face; var open = 1.; var soft = 0.;
  // An arm has no picture on the sheet, and is no metal.
  if whole && !part.known { item = vec3f(0.75, 0.04, 0.); }
  if whole && part.known && frame.mood.w > 0. {
    let all = textureLoad(on_sheet, vec2i(0), 0);
    let wide = vec2f(f32(all.w & 65535u), f32(all.w >> 16u));
    let on = part.uv * wide;
    let cell = textureLoad(on_sheet, vec2i(on / f32(all.z >> 16u)), 0);
    let size = vec2f(f32(cell.y & 65535u), f32(cell.y >> 16u));
    let uv = clamp((on - vec2f(f32(cell.x & 65535u), f32(cell.x >> 16u))) / size, vec2f(0.), vec2f(0.9999));
    let tile = cell.z & 65535u;
    if tile < textureNumLayers(held_matter) {
      let edge = f32(textureDimensions(held_matter).x);
      let deep = clamp(i32(part.fine + log2(edge / size.x)), 0, i32(textureNumLevels(held_matter)) - 1);
      let spot = vec2i(uv * f32(i32(edge) >> u32(deep)));
      let matter = textureLoad(held_matter, spot, tile, deep);
      let bump = textureLoad(held_bumps, spot, tile, deep);
      item = vec3f(max(1. - matter.r, 0.03), matter.g, matter.a * 16.);
      soft = max(matter.b * 255. - 65., 0.) / 190.;
      let lean = (bump.xy * 2. - 1.) * (127.5 / 127.) * min(opt.relief * 1.7, 1.7);
      let steady = select(lean, vec2f(0.), abs(lean) < vec2f(0.012));
      n = normalize(part.across * steady.x + part.down * steady.y + face * sqrt(max(1. - dot(steady, steady), 0.1)));
      open = mix(1., bump.b, saturate(opt.relief * 1.7));
    }
  }
  let forward = cross(frame.up.xyz, frame.side.xyz);
  let facing = to_world(n, forward); let flat_ = to_world(face, forward);
  let ambient = palm_light(facing) * open * open + palm_light(-facing) * soft * 0.6;
  let l = vec3f(dot(frame.lamp.xyz, frame.side.xyz), dot(frame.lamp.xyz, frame.up.xyz), -dot(frame.lamp.xyz, forward));
  var sun = frame.lamp_color.rgb * frame.lamp.w * textureLoad(palms, vec2i(6, 0), 0).rgb;
  let front = smoothstep(0., 0.08, dot(flat_, frame.lamp.xyz));
  if opt.shadows > 0. && front > 0. && max(sun.r, sun.b) > 0.001 { sun *= held_shadow(p + face * 0.004, l); }
  let straight = max(dot(facing, frame.lamp.xyz), 0.) * front;
  let gloss = min(opt.gloss, 1.);
  let d = normalize(p); let look = to_world(d, forward);
  let f0 = reflectance(item.y, albedo); let metal = metal_of(item.y);
  let back = gleam(f0, item.x, max(dot(n, -d), 0.001)) * gloss;
  var color = albedo * (ambient + sun * straight) * (1. - metal * gloss) * (1. - back);
  if opt.gloss > 0. {
    color += shine(facing, -look, frame.lamp.xyz, max(item.x, 0.08), f0) * sun * front * opt.gloss;
    var seen = ambient;
    let clear = 1. - smoothstep(0.25, 0.7, item.x);
    if clear > 0. {
      let level = light_at(frame.eye.xyz);
      let way = reflect(look, facing);
      var view = surroundings(way, level);
      if opt.reflections > 1.5 { view = min(gather_ray(frame.eye.xyz, way, 48, level).light, vec3f(12.)); }
      // Items are flat, so a clear reflection would look like a window.
      seen = mix(ambient, view * open, clear * 0.7);
    }
    color += min(seen, vec3f(20.)) * back * max(opt.gloss, 1.);
  }
  let used = select(1., 0.4, frame.mood.x > 0.);
  // The eye looks at the world. Something this close in full sun would blind it
  // while it is used to a dark forest, so very bright parts are held back.
  let eye = exp2(clamp((-2.75 - textureLoad(held_eye, vec2i(0), 0).r) * 0.75, -2.5, 1.2));
  let bright = luma(color) * mix(1., eye, opt.adapt);
  color *= select(1., (0.22 + (bright - 0.22) / (1. + (bright - 0.22) * 1.6)) / bright, bright > 0.22);
  return vec4f(mix(color, albedo, opt.fullbright) + albedo * item.z * used * opt.glow * mix(1., 0.1, opt.fullbright), 0.);
}
fn to_world(v: vec3f, forward: vec3f) -> vec3f { return frame.side.xyz * v.x + frame.up.xyz * v.y - forward * v.z; }
// How strongly a pixel has what the second material of an item is for.
fn picked(pick: i32, c: vec3f) -> f32 {
  let high = max(c.r, max(c.g, c.b));
  if pick == 1 { return (high - min(c.r, min(c.g, c.b))) / max(high, 0.05); }
  if pick == 2 { return luma(c); }
  if pick == 3 { return 1. - luma(c); }
  return max(c.r - c.b, 0.) * step(c.g, c.r);
}
// See-through items, and what covers the eyes, such as fire. The latter has no
// distance and brings its own brightness.
@fragment fn hold_thin(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a >= SOLID || texel.a == 0. { discard; }
  let far = textureLoad(reach, c, 0).r;
  return vec4f(texel.rgb * select(1., even(light_at(frame.eye.xyz)), far < 8.), texel.a);
}
