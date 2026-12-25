// Terrain beyond what the game draws, in flat colors. `far.rs` makes its meshes.
struct Point {
  @builtin(position) clip: vec4f,
  @location(0) @interpolate(flat) color: vec3f,
  @location(1) @interpolate(flat) side: i32,
}
struct Surface {
  @location(0) color: vec4f,  // a: how much it glows
  @location(1) normal: vec4f,
  @location(2) level: vec4f,  // sky light, block light, corner shading, roughness
  @location(3) matter: vec4f, // reflection or metal, water or softness, own shadow, which side of a block
}
@vertex fn land_at(@location(0) at: vec4i, @location(1) color: vec4f, @location(5) offset: vec3f) -> Point {
  return Point(frame.to_clip * vec4f(vec3f(at.xyz) / 16. + offset, 1.), color.rgb, at.w);
}
@fragment fn land(v: Point) -> Surface {
  // Up, down, north, south, west and east, and what light.wgsl calls them.
  var ways = array(vec3f(0., 1., 0.), vec3f(0., -1., 0.), vec3f(0., 0., -1.), vec3f(0., 0., 1.), vec3f(-1., 0., 0.), vec3f(1., 0., 0.));
  var names = array(3., 4., 6., 5., 2., 1.);
  let side = clamp(v.side, 0, 5);
  let color = pow(v.color, vec3f(2.2));
  return Surface(vec4f(color, 0.), vec4f(ways[side] * 0.5 + 0.5, 0.), vec4f(1., 0., 1., 0.95), vec4f(0.04, 0., 1., names[side] / 255.));
}
