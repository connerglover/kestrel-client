// Records what every visible point is made of. No light yet.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
struct Point {
  @builtin(position) clip: vec4f,
  @location(0) world: vec3f,
  @location(1) uv: vec2f,
  @location(2) @interpolate(flat) tile: u32,
  @location(3) color: vec3f,
  @location(4) level: vec2f,
  @location(5) hurt: f32,
}
struct Surface {
  @location(0) color: vec4f,  // a: how much it glows
  @location(1) normal: vec4f, // a: roughness
  @location(2) level: vec4f,  // sky light, block light, corner shading, metal
}
@vertex fn vs(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
              @location(3) color: vec3f, @location(4) code: f32, @location(5) offset: vec3f) -> Point {
  let number = tile & 0x3fffffffu;
  var p = pos + offset;
  // Light levels travel in one number: sky in sixteenths, then block light.
  var level = vec2f(-1.);
  if code < 0. {
    let v = -code - 1.; let block = floor(v / 16.);
    level = vec2f(v - block * 16., block / 16.) / 15.;
    p = wind(p, number, uv.y < 0.5);
  }
  return Point(frame.to_clip * vec4f(p, 1.), p, uv, number, color, level, max(code, 0.));
}
@vertex fn fluid(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
                 @location(3) color: vec4f, @location(4) level: u32, @location(5) offset: vec3f) -> Point {
  let p = pos + offset;
  let l = vec2f(f32(level / 16u), f32(level % 16u)) / 15.;
  return Point(frame.to_clip * vec4f(p, 1.), p, uv, tile, color.rgb, l, 0.);
}
fn facing(p: vec3f) -> vec3f {
  let n = normalize(cross(dpdx(p), dpdy(p)));
  return select(n, -n, dot(n, frame.eye.xyz - p) < 0.);
}
// Cracks in a block that someone is breaking.
fn cracked(p: vec3f, n: vec3f) -> vec3f {
  let cell = vec3i(floor(p - n * 0.02));
  for (var i = 0; i < 8; i++) {
    let crack = frame.cracks[i];
    if crack.w == 0 { break; }
    if any(crack.xyz != cell) { continue; }
    let a = abs(n);
    var uv = vec2f(p.x, -p.y);
    if a.y > max(a.x, a.z) { uv = p.xz; } else if a.x > a.z { uv = vec2f(p.z, -p.y); }
    let texel = textureSampleLevel(tiles, crisp, fract(uv), crack.w - 1, 0.);
    if texel.a > 0.1 { return linear(texel.rgb * 2.); }
  }
  return vec3f(1.);
}
fn linear(c: vec3f) -> vec3f { return pow(max(c, vec3f(0.)), vec3f(2.2)); }

@fragment fn block(v: Point) -> Surface {
  let n = facing(v.world);
  let smooth_texel = textureSample(tiles, crisp, v.uv, v.tile);
  let texel = textureSampleLevel(tiles, crisp, v.uv, v.tile, 0.);
  let du = dpdx(v.uv); let dv = dpdy(v.uv);
  let px = dpdx(v.world); let py = dpdy(v.world);
  if texel.a < 0.5 { discard; }
  // The game's meshes carry a fixed shade per side. Real light replaces it.
  let a = abs(n);
  var side = 1.;
  if a.y > 0.95 { side = select(1., 0.5, n.y < 0.); } else if a.z > 0.95 { side = 0.8; } else if a.x > 0.95 { side = 0.6; }
  let tone = min(v.color / side, vec3f(1.));
  let gray = max(tone.r, max(tone.g, tone.b)) - min(tone.r, min(tone.g, tone.b)) < 0.03;
  let color = smooth_texel.rgb / max(smooth_texel.a, 0.5);
  let id = block_at(v.world - n * 0.02);
  let kind = blocks[id];

  // Treat brighter texture pixels as higher, so light catches their edges.
  var normal = n;
  let det = du.x * dv.y - du.y * dv.x;
  let near = 1. - smoothstep(10., 28., distance(v.world, frame.eye.xyz));
  if opt.relief > 0. && near > 0. && abs(det) > 1e-12 {
    let t = normalize((px * dv.y - py * du.y) / det);
    let b = normalize((py * du.x - px * dv.x) / det);
    let e = 1. / 40.;
    let h = vec2f(luma(textureSampleLevel(tiles, crisp, v.uv + vec2f(e, 0.), v.tile, 0.).rgb)
                - luma(textureSampleLevel(tiles, crisp, v.uv - vec2f(e, 0.), v.tile, 0.).rgb),
                  luma(textureSampleLevel(tiles, crisp, v.uv + vec2f(0., e), v.tile, 0.).rgb)
                - luma(textureSampleLevel(tiles, crisp, v.uv - vec2f(0., e), v.tile, 0.).rgb));
    normal = normalize(n - (t * h.x + b * h.y) * opt.relief * near * 2.2);
  }
  let puddle = opt.wet * smoothstep(0.9, 1., v.level.x) * smoothstep(0.6, 1., n.y)
             * smoothstep(0.35, 0.65, noise((v.world + frame.origin.xyz) * vec3f(0.4, 0., 0.4)));
  let bright = luma(texel.rgb);
  let rough = mix(clamp(kind.more.x + (0.5 - bright) * 0.25, 0.04, 1.), 0.06, puddle);
  var out: Surface;
  out.color = vec4f(linear(color * select(tone, vec3f(1.), gray)) * cracked(v.world, n) * (1. - 0.35 * puddle),
                    select(0., smoothstep(0.35, 0.75, bright), kind.light.a > 0.));
  out.normal = vec4f(mix(normal, n, puddle) * 0.5 + 0.5, rough);
  out.level = vec4f(v.level, select(1., tone.r, gray), kind.more.y);
  return out;
}
fn thing(v: Point, light: f32) -> Surface {
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let n = facing(v.world);
  if texel.a < 0.1 { discard; }
  let level = select(light_at(v.world + n * 0.2), v.level, v.level.x >= 0.);
  let color = linear(texel.rgb * v.color) + vec3f(v.hurt * 0.6, 0., 0.);
  return Surface(vec4f(color, light), vec4f(n * 0.5 + 0.5, 0.85), vec4f(level, 1., 0.));
}
@fragment fn model(v: Point) -> Surface { return thing(v, 0.); }
@fragment fn glowing(v: Point) -> Surface { return thing(v, 1.); }
@fragment fn lava(v: Point) -> Surface {
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let n = facing(v.world);
  return Surface(vec4f(linear(texel.rgb), 0.5 + 0.5 * luma(texel.rgb)), vec4f(n * 0.5 + 0.5, 0.8), vec4f(v.level, 1., 0.));
}
