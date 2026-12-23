// Depth of the world as the sun or moon sees it.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
struct Point { @builtin(position) clip: vec4f, @location(0) uv: vec2f, @location(1) @interpolate(flat) tile: u32 }
@vertex fn vs(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
              @location(4) code: f32, @location(5) offset: vec3f) -> Point {
  let number = tile & 0x3fffffffu;
  var p = pos + offset;
  if code < 0. { p = wind(p, number, uv.y < 0.5); }
  return Point(select(frame.to_sun * vec4f(p, 1.), vec4f(0.), hidden(tile)), uv, number);
}
// Things the game drew itself, already seen from the sun.
@group(1) @binding(0) var others: texture_2d<f32>;
@fragment fn others_too(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
  let m = frame.to_sun;
  let range = 1. / length(vec3f(m[0].x, m[1].x, m[2].x));
  let uv = at.xy * frame.lamp_color.w / (2. * range);
  let z = textureLoad(others, vec2i(uv * vec2f(textureDimensions(others))), 0).r;
  if z >= 1. { discard; }
  return z;
}
// The same, but in a map of its own.
@fragment fn others_alone(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
  let z = textureLoad(others, vec2i(at.xy / 2048. * vec2f(textureDimensions(others))), 0).r;
  if z >= 1. { discard; }
  return z;
}
// Color of sunlight behind glass, and how far away the glass is.
@fragment fn stained(v: Point) -> @location(0) vec4f {
  return vec4f(stain(textureSampleLevel(tiles, crisp, v.uv, v.tile, 0.), 0u), v.clip.z);
}
@fragment fn fs(v: Point) {
  if textureSampleLevel(tiles, crisp, v.uv, v.tile, 0.).a < 0.5 { discard; }
}
