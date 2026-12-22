// The held item. It has its own field of view and is never blurred.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
struct Point {
  @builtin(position) clip: vec4f,
  @location(0) view: vec3f,
  @location(1) uv: vec2f,
  @location(2) @interpolate(flat) tile: u32,
  @location(3) color: vec3f,
}
@vertex fn vs(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32, @location(3) color: vec3f) -> Point {
  return Point(frame.hand * vec4f(pos, 1.), pos, uv, tile & 0x3fffffffu, color);
}
@fragment fn hand(v: Point) -> @location(0) vec4f {
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  var n = normalize(cross(dpdx(v.view), dpdy(v.view)));
  n = select(n, -n, dot(n, v.view) > 0.);
  if texel.a < 0.1 { discard; }
  let albedo = pow(texel.rgb * v.color, vec3f(2.2));
  return vec4f(albedo * hand_light(n), 0.);
}
