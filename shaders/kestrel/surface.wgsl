// Records what every visible point is made of. No light yet.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var bumps: texture_2d_array<f32>;  // direction, open sky, height
@group(1) @binding(2) var matter: texture_2d_array<f32>; // smoothness, reflection or metal, water or softness, glow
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
  @location(1) normal: vec4f,
  @location(2) level: vec4f,  // sky light, block light, corner shading, roughness
  @location(3) matter: vec4f, // reflection or metal, water or softness, own shadow, which side of a block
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

fn side_of(n: vec3f) -> f32 {
  let a = abs(n);
  if a.x > 0.99 { return select(2., 1., n.x > 0.) / 255.; }
  if a.y > 0.99 { return select(4., 3., n.y > 0.) / 255.; }
  if a.z > 0.99 { return select(6., 5., n.z > 0.) / 255.; }
  return 0.;
}

// Texture pixels stand out from their block like tiny steps. A ray walks over
// them. Depth counts in blocks and `way` in texture pixels for each.
struct Steps { count: f32, level: i32, deep: f32, tile: u32 }
fn low_at(cell: vec2f, s: Steps) -> f32 {
  let n = i32(s.count);
  let c = ((vec2i(cell) % n) + n) % n;
  return (1. - textureLoad(bumps, c, s.tile, s.level).a) * s.deep;
}
struct Landing { at: vec2f, depth: f32, wall: vec2f }
fn land(start: vec2f, way: vec2f, s: Steps) -> Landing {
  var cell = floor(start);
  let go = select(vec2f(-1.), vec2f(1.), way >= vec2f(0.));
  let grow = 1. / max(abs(way), vec2f(1e-5));
  var next = grow * select(start - cell, 1. - (start - cell), way >= vec2f(0.));
  var depth = 0.; var wall = vec2f(0.);
  for (var i = 0; i < 48; i++) {
    let low = low_at(cell, s);
    if low <= depth + 1e-4 { break; }
    let out = min(next.x, next.y);
    if low <= out { depth = low; wall = vec2f(0.); break; }
    let across = select(vec2f(0., 1.), vec2f(1., 0.), next.x < next.y);
    depth = out; cell += go * across; next += grow * across; wall = -go * across;
  }
  return Landing(clamp(start + way * depth, cell + 0.02, cell + 0.98), depth, wall);
}
// Whether light still reaches the bottom.
fn climb(from_: vec2f, depth: f32, way: vec2f, s: Steps) -> f32 {
  var cell = floor(from_);
  let go = select(vec2f(-1.), vec2f(1.), way >= vec2f(0.));
  let grow = 1. / max(abs(way), vec2f(1e-5));
  var next = grow * select(from_ - cell, 1. - (from_ - cell), way >= vec2f(0.));
  for (var i = 0; i < 24; i++) {
    let up = min(next.x, next.y);
    if up >= depth { return 1.; }
    let across = select(vec2f(0., 1.), vec2f(1., 0.), next.x < next.y);
    cell += go * across; next += grow * across;
    if low_at(cell, s) < depth - up - 0.002 { return 0.; }
  }
  return 1.;
}

@fragment fn block(v: Point) -> Surface {
  let n = facing(v.world);
  let du = dpdx(v.uv); let dv = dpdy(v.uv);
  let px = dpdx(v.world); let py = dpdy(v.world);
  let away = distance(v.world, frame.eye.xyz);
  // The texture's own directions in the world, as long as one tile.
  let det = du.x * dv.y - du.y * dv.x;
  let known = abs(det) > 1e-12;
  let safe = select(1., det, known);
  let across = (px * dv.y - py * du.y) / safe;
  let down = (py * du.x - px * dv.x) / safe;
  let mapped = frame.mood.w > 0. && known;

  var uv = v.uv;
  var own = 1.;
  var wall = vec3f(0.);
  let sunk = opt.depth * (1. - smoothstep(12., 24., away));
  if mapped && sunk > 0. && all(uv >= vec2f(0.)) && all(uv <= vec2f(1.)) {
    let wide = i32(textureDimensions(bumps).x);
    let level = max(firstLeadingBit(wide) - 6, 0);
    let s = Steps(f32(wide >> u32(level)), level, 0.12 * sunk, v.tile);
    let d = (v.world - frame.eye.xyz) / away;
    let size = vec2f(max(dot(across, across), 1e-6), max(dot(down, down), 1e-6));
    let way = vec2f(dot(d, across), dot(d, down)) / size / max(-dot(d, n), 0.12) * s.count;
    let spot = land(uv * s.count, way, s);
    if spot.depth > 0. {
      uv = fract(spot.at / s.count);
      wall = normalize(across) * spot.wall.x + normalize(down) * spot.wall.y;
    }
    let up = dot(frame.lamp.xyz, n);
    if up > 0.02 && frame.lamp.w > 0. {
      let toward = vec2f(dot(frame.lamp.xyz, across), dot(frame.lamp.xyz, down)) / size / max(up, 0.1) * s.count;
      own = climb(spot.at, spot.depth, toward, s);
    }
  }
  let smooth_texel = textureSampleGrad(tiles, crisp, uv, v.tile, du, dv);
  let texel = textureSampleLevel(tiles, crisp, uv, v.tile, 0.);
  if texel.a < 0.5 { discard; }
  // The game's meshes carry a fixed shade per side. Real light replaces it.
  let a = abs(n);
  var side = 1.;
  if a.y > 0.95 { side = select(1., 0.5, n.y < 0.); } else if a.z > 0.95 { side = 0.8; } else if a.x > 0.95 { side = 0.6; }
  let tone = min(v.color / side, vec3f(1.));
  let gray = max(tone.r, max(tone.g, tone.b)) - min(tone.r, min(tone.g, tone.b)) < 0.03;
  let color = smooth_texel.rgb / max(smooth_texel.a, 0.5);
  let bright = luma(texel.rgb);

  var normal = n;
  var open = select(1., tone.r, gray);
  var made: vec4f; // smoothness, reflection or metal, water or softness, glow
  if mapped {
    let size = f32(textureDimensions(matter).x);
    let wanted = log2(max(max(length(du), length(dv)) * size, 1.));
    let level = min(i32(wanted), i32(textureNumLevels(matter)) - 1);
    let edge = i32(size) >> u32(level);
    let c = clamp(vec2i(uv * f32(edge)), vec2i(0), vec2i(edge - 1));
    made = textureLoad(matter, c, v.tile, level);
    let bump = textureLoad(bumps, c, v.tile, min(level, i32(textureNumLevels(bumps)) - 1));
    let lean = (bump.xy * 2. - 1.) * (127.5 / 127.) * min(opt.relief * 1.7, 1.7);
    let steady = select(lean, vec2f(0.), abs(lean) < vec2f(0.012));
    normal = normalize(normalize(across) * steady.x + normalize(down) * steady.y + n * sqrt(max(1. - dot(steady, steady), 0.1)));
    if dot(wall, wall) > 0. { normal = normalize(wall + n * 0.2); }
    open *= mix(1., bump.b, saturate(opt.relief * 1.7));
  } else {
    // Without maps, brighter texture pixels count as higher.
    let kind = blocks[block_at(v.world - n * 0.02)];
    let near = 1. - smoothstep(10., 28., away);
    if opt.relief > 0. && near > 0. && known {
      let e = 1. / 40.;
      let h = vec2f(luma(textureSampleLevel(tiles, crisp, uv + vec2f(e, 0.), v.tile, 0.).rgb)
                  - luma(textureSampleLevel(tiles, crisp, uv - vec2f(e, 0.), v.tile, 0.).rgb),
                    luma(textureSampleLevel(tiles, crisp, uv + vec2f(0., e), v.tile, 0.).rgb)
                  - luma(textureSampleLevel(tiles, crisp, uv - vec2f(0., e), v.tile, 0.).rgb));
      normal = normalize(n - (normalize(across) * h.x + normalize(down) * h.y) * opt.relief * near * 2.2);
    }
    let rough = clamp(kind.more.x + (0.5 - bright) * 0.25, 0.04, 1.);
    made = vec4f(1. - rough, select(0.04, 1., kind.more.y > 0.5), 0.08,
                 smoothstep(0.35, 0.75, bright) * max(kind.light.a, 0.) / 16.);
  }
  // Rain and wet ground. Porous blocks drink it and turn dark, others get a film.
  let under_sky = smoothstep(0.9, 1., v.level.x);
  let damp = max(opt.wet, frame.side.w * opt.soak) * under_sky * smoothstep(-0.4, 0.3, n.y);
  let pool = damp * smoothstep(0.6, 1., n.y) * smoothstep(0.35, 0.65, noise((v.world + frame.origin.xyz) * vec3f(0.4, 0., 0.4)));
  let drinks = select(0., min(made.b * 255. / 64., 1.), made.b < 64.5 / 255.) * (1. - metal_of(made.g));
  var rough = 1. - made.r;
  rough = mix(mix(rough, rough * 0.55, damp * (1. - drinks * 0.6)), 0.06, pool);
  let tint = select(tone, vec3f(1.), gray);
  var out: Surface;
  out.color = vec4f(linear(color * tint) * cracked(v.world, n) * (1. - damp * drinks * 0.45) * (1. - 0.2 * pool), made.a);
  out.normal = vec4f(normalize(mix(normal, n, pool)) * 0.5 + 0.5, 0.);
  out.level = vec4f(v.level, open, rough);
  out.matter = vec4f(made.g, made.b, own, side_of(n));
  return out;
}
fn thing(v: Point, light: f32) -> Surface {
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let n = facing(v.world);
  if texel.a < 0.1 { discard; }
  let level = select(light_at(v.world + n * 0.2), v.level, v.level.x >= 0.);
  let color = linear(texel.rgb * v.color) + vec3f(v.hurt * 0.6, 0., 0.);
  return Surface(vec4f(color, light), vec4f(n * 0.5 + 0.5, 0.), vec4f(level, 1., 0.8), vec4f(0.04, 0., 1., 0.));
}
@fragment fn model(v: Point) -> Surface { return thing(v, 0.); }
@fragment fn glowing(v: Point) -> Surface { return thing(v, 0.12); }
@fragment fn lava(v: Point) -> Surface {
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let n = facing(v.world);
  return Surface(vec4f(linear(texel.rgb), (0.5 + 0.5 * luma(texel.rgb)) * 9. / 16.), vec4f(n * 0.5 + 0.5, 0.),
                 vec4f(v.level, 1., 0.7), vec4f(0.04, 0., 1., 0.));
}
