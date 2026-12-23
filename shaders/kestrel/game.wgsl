// Pictures from a game that draws some things itself, such as mobs and
// particles. Solid ones join the world before it is lit. Thin ones, such as a
// block outline, go over the finished picture.
@group(1) @binding(0) var made: texture_2d<f32>;  // color times alpha, and alpha
@group(1) @binding(1) var reach: texture_2d<f32>; // blocks in front of the eye
@group(1) @binding(2) var front: texture_2d<f32>; // the hand, like `made`
@group(1) @binding(3) var veiled: texture_2d<f32>; // what smoke hides, in the last number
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
  if texel.a < SOLID { discard; }
  let p = spot(c);
  var n = cross(slope(c, vec2i(0, 1), p), slope(c, vec2i(1, 0), p));
  let way = -p;
  n = select(normalize(way), normalize(n), dot(n, n) > 1e-14);
  n = select(n, -n, dot(n, way) < 0.);
  var out: Made;
  let color = pow(texel.rgb, vec3f(2.2));
  let made = made_of(texel.a, max(texel.r, max(texel.g, texel.b)));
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
  if texel.a >= SOLID || texel.a == 0. || hand >= SOLID { discard; }
  // Outlines and rain may float in the open, so far ones use the eye's light.
  let far = textureLoad(reach, c, 0).r;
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
  if texel.a >= SOLID || texel.a == 0. || part == 0. { discard; }
  let far = textureLoad(reach, c, 0).r;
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
@fragment fn hold(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a < SOLID { discard; }
  let p = held(c);
  // A real flame takes the place of the painted end of a torch.
  let end = p - frame.torch[0].xyz;
  if frame.torch[0].w > 0. && dot(end, frame.torch[1].xyz) > 0. && length(end) < frame.torch[0].w * 0.3 { discard; }
  var n = cross(held_slope(c, vec2i(0, 1), p), held_slope(c, vec2i(1, 0), p));
  n = select(vec3f(0., 0., 1.), normalize(n), dot(n, n) > 1e-16);
  n = select(n, -n, dot(n, p) > 0.);
  let albedo = pow(texel.rgb, vec3f(2.2));
  if opt.gloss == 0. { return vec4f(albedo * hand_light(n), 0.); }
  var item = frame.held[0].xyz;
  let pick = i32(frame.held[0].w);
  if pick > 0 && picked(pick, texel.rgb) > frame.held[1].w { item = frame.held[1].xyz; }
  let d = normalize(p);
  let nv = max(dot(n, -d), 0.001);
  let f0 = reflectance(item.y, albedo); let metal = metal_of(item.y);
  let back = gleam(f0, item.x, nv) * min(opt.gloss, 1.);
  var color = albedo * hand_light(n) * (1. - metal * min(opt.gloss, 1.)) * (1. - back);
  let forward = cross(frame.up.xyz, frame.side.xyz);
  let level = light_at(frame.eye.xyz);
  let facing = to_world(n, forward); let look = to_world(d, forward);
  let sun = frame.lamp_color.rgb * frame.lamp.w * sunlit(frame.eye.xyz + frame.lamp.xyz * 0.9, level.x);
  color += shine(facing, -look, frame.lamp.xyz, max(item.x, 0.08), f0) * sun * opt.gloss;
  // Items are flat, so a clear reflection would look like a window.
  let seen = mix(surroundings(reflect(look, facing), level), around(level, facing), 0.5);
  color += min(seen, vec3f(20.)) * back * max(opt.gloss, 1.);
  return vec4f(mix(color, albedo, opt.fullbright) + albedo * item.z * smoothstep(0.3, 0.7, luma(texel.rgb)) * opt.glow, 0.);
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
