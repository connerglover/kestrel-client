// Pictures from a game that draws some things itself, such as mobs and
// particles. Solid ones join the world before it is lit. Thin ones, such as a
// block outline, go over the finished picture.
@group(1) @binding(0) var made: texture_2d<f32>;  // color times alpha, and alpha
@group(1) @binding(1) var reach: texture_2d<f32>; // blocks in front of the eye
@group(1) @binding(2) var front: texture_2d<f32>; // the hand, like `made`
struct Made {
  @location(0) color: vec4f,
  @location(1) normal: vec4f,
  @location(2) level: vec4f,
  @builtin(frag_depth) depth: f32,
}
fn depth_of(z: f32) -> f32 {
  let n = frame.info.z; let f = frame.info.w;
  return clamp(f * (z - n) / (max(z, n) * (f - n)), 0., 0.999999);
}
// Measured from the eye. Small numbers keep neighboring points exact, which
// their slope depends on.
fn spot(c: vec2i) -> vec3f {
  let size = vec2i(textureDimensions(reach));
  let q = clamp(c, vec2i(0), size - 1);
  let at = (vec2f(q) + 0.5) / vec2f(size) * 2. - 1.;
  let m = frame.still;
  let x = vec3f(m[0].x, m[1].x, m[2].x); let y = vec3f(m[0].y, m[1].y, m[2].y);
  let ray = cross(frame.up.xyz, frame.side.xyz) + x / dot(x, x) * at.x - y / dot(y, y) * at.y;
  return ray * textureLoad(reach, q, 0).r;
}
// The slope toward whichever neighbor belongs to the same surface.
fn slope(c: vec2i, step: vec2i, p: vec3f) -> vec3f {
  let a = spot(c + step) - p; let b = p - spot(c - step);
  return select(b, a, dot(a, a) < dot(b, b));
}
@fragment fn things(@builtin(position) at: vec4f) -> Made {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a < 0.95 { discard; }
  let p = spot(c);
  var n = cross(slope(c, vec2i(0, 1), p), slope(c, vec2i(1, 0), p));
  let way = -p;
  n = select(normalize(way), normalize(n), dot(n, n) > 1e-14);
  n = select(n, -n, dot(n, way) < 0.);
  var out: Made;
  out.color = vec4f(pow(texel.rgb, vec3f(2.2)), 0.);
  out.normal = vec4f(n * 0.5 + 0.5, 0.85);
  out.level = vec4f(light_at(frame.eye.xyz + p + n * 0.2), 1., 0.);
  out.depth = depth_of(textureLoad(reach, c, 0).r);
  return out;
}
@fragment fn thin(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  let hand = textureLoad(front, vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(front))), 0).a;
  if texel.a >= 0.95 || texel.a == 0. || hand >= 0.95 { discard; }
  // Outlines and rain may float in the open, so far ones use the eye's light.
  let far = textureLoad(reach, c, 0).r;
  let here = light_at(frame.eye.xyz + select(vec3f(0.), spot(c), far < 48.));
  // The picture is already as the screen shows it, where levels look even.
  return vec4f(texel.rgb * even(here), texel.a) * sight(far);
}
fn even(level: vec2f) -> f32 {
  let least = max(max(select(0.12, 0.5, frame.mood.x > 0.), opt.fullbright), frame.mood.z * 0.8);
  return max(max(level.x * max(frame.sun.w, 0.3), level.y), least);
}

// The hand and what it holds. Its lens differs from the world's.
fn held(c: vec2i) -> vec3f {
  let size = vec2i(textureDimensions(reach));
  let q = clamp(c, vec2i(0), size - 1);
  let at = (vec2f(q) + 0.5) / vec2f(size) * 2. - 1.;
  return vec3f(at.x / frame.hand[0].x, -at.y / frame.hand[1].y, -1.) * textureLoad(reach, q, 0).r;
}
fn held_slope(c: vec2i, step: vec2i, p: vec3f) -> vec3f {
  let a = held(c + step) - p; let b = p - held(c - step);
  return select(b, a, dot(a, a) < dot(b, b));
}
@fragment fn hold(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a < 0.95 { discard; }
  let p = held(c);
  var n = cross(held_slope(c, vec2i(0, 1), p), held_slope(c, vec2i(1, 0), p));
  n = select(vec3f(0., 0., 1.), normalize(n), dot(n, n) > 1e-16);
  n = select(n, -n, dot(n, p) > 0.);
  return vec4f(pow(texel.rgb, vec3f(2.2)) * hand_light(n), 0.);
}
// See-through items, and what covers the eyes, such as fire. The latter has no
// distance and brings its own brightness.
@fragment fn hold_thin(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy * frame.size.zw * vec2f(textureDimensions(made)));
  let texel = textureLoad(made, c, 0);
  if texel.a >= 0.95 || texel.a == 0. { discard; }
  let far = textureLoad(reach, c, 0).r;
  return vec4f(texel.rgb * select(1., even(light_at(frame.eye.xyz)), far < 8.), texel.a);
}
