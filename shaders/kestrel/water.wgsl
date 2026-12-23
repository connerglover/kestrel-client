// Water and ice, drawn over the lit world.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var depth: texture_depth_2d;
@group(1) @binding(2) var behind: texture_2d<f32>;
@group(1) @binding(3) var clear: texture_depth_2d; // with the nearest glass in it
struct Point {
  @builtin(position) clip: vec4f,
  @location(0) world: vec3f,
  @location(1) uv: vec2f,
  @location(2) @interpolate(flat) tile: u32,
  @location(3) color: vec4f,
  @location(4) level: vec2f,
}
@vertex fn fluid(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
                 @location(3) color: vec4f, @location(4) level: u32, @location(5) offset: vec3f) -> Point {
  let p = pos + offset;
  return Point(frame.to_clip * vec4f(p, 1.), p, uv, tile, color, vec2f(f32(level / 16u), f32(level % 16u)) / 15.);
}
@vertex fn vs(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
              @location(3) color: vec3f, @location(4) code: f32, @location(5) offset: vec3f) -> Point {
  let p = pos + offset;
  let v = max(-code - 1., 0.); let block = floor(v / 16.);
  return Point(frame.to_clip * vec4f(p, 1.), p, uv, tile & 0x3fffffffu, vec4f(color, 1.), vec2f(v - block * 16., block / 16.) / 15.);
}
fn height(q: vec2f) -> f32 {
  let t = frame.eye.w;
  return noise(vec3f(q * 0.55 + vec2f(t * 0.35, t * 0.2), t * 0.25)) * 0.6
       + noise(vec3f(q * 1.5 - vec2f(t * 0.4, t * 0.55), t * 0.4)) * 0.28
       + noise(vec3f(q * 4.1 + vec2f(t * 0.9, -t * 0.5), t * 0.7)) * 0.08;
}
fn normal_of(p: vec3f) -> vec3f {
  let n = normalize(cross(dpdx(p), dpdy(p)));
  return select(n, -n, dot(n, frame.eye.xyz - p) < 0.);
}
fn covered(p: vec3f) -> bool {
  let id = block_at(p + vec3f(0., 0.4, 0.));
  return id != 0u && id != 8u && id != 9u;
}
fn clear_look(v: Point, flat_normal: vec3f, bend: f32, tint: vec3f, fade: vec3f) -> vec3f {
  let p = v.world;
  let d = normalize(p - frame.eye.xyz);
  var n = flat_normal;
  // Under ice or glass there is no wind to make waves.
  if abs(n.y) > 0.7 && bend > 0. && !covered(p) {
    let q = p.xz + frame.origin.xz; let e = 0.06;
    let h = height(q);
    let slope = vec2f(height(q + vec2f(e, 0.)) - h, height(q + vec2f(0., e)) - h) / e
              + ripples(q) * smoothstep(0.9, 1., v.level.x);
    let calm = 1. / (1. + distance(p, frame.eye.xyz) * 0.03);
    n = normalize(vec3f(-slope.x, 0., -slope.y) * bend * 0.35 * calm + n);
  }
  let here = v.clip.xy * frame.size.zw;
  let near = far_of(v.clip.z);
  // Bend the view of what lies below, unless that would pick something in front.
  var uv = here + (n - flat_normal).xz * vec2f(0.5, 0.5) / max(near, 1.) * 0.6;
  var z = textureLoad(depth, vec2i(clamp(uv, vec2f(0.), vec2f(0.999)) * frame.size.xy), 0);
  if far_of(z) < near { uv = here; z = textureLoad(depth, vec2i(v.clip.xy), 0); }
  let below = textureSampleLevel(behind, soft, uv, 0.).rgb;
  let under = frame.fluid.w > 0.;
  let thick = select(min(distance(place(uv, min(z, 0.99999)), p), 60.), 0.3, under);
  let light = around(v.level, vec3f(0., 1., 0.)) + frame.lamp_color.rgb * frame.lamp.w * 0.25 * smoothstep(0.7, 1., v.level.x);
  let through = exp(-thick * fade);
  let body = below * through + tint * light * (1. - through);

  var r = reflect(d, n);
  if dot(r, flat_normal) < 0.02 { r = normalize(r + flat_normal * (0.04 - dot(r, flat_normal))); }
  var seen = sky(r) * glow(v.level.x);
  if opt.reflections > 0. && !under {
    if opt.reflections > 1.5 { seen = gather_ray(p + flat_normal * 0.05, r, 48, v.level).light; }
    let hit = find(depth, p + n * 0.05, r, 36, random(v.clip.xy, 3u).x);
    if hit.z > 0. { seen = mix(seen, textureSampleLevel(behind, soft, hit.xy, 0.).rgb, hit.z); }
  }
  let edge = 0.02 + 0.98 * pow(1. - max(dot(n, -d), 0.), 5.);
  let glint = shine(n, -d, frame.lamp.xyz, 0.09, vec3f(0.02)) * frame.lamp_color.rgb * frame.lamp.w
            * sunlit(p + vec3f(0., 0.05, 0.), v.level.x) * opt.gloss;
  return mix(body, seen, edge) + glint;
}
fn linear(c: vec3f) -> vec3f { return pow(c, vec3f(2.2)); }
fn hazy(c: vec3f, p: vec3f) -> vec3f {
  let far = distance(p, frame.eye.xyz);
  if frame.fluid.w > 0. { return c; }
  let d = (p - frame.eye.xyz) / far;
  return mix(c, sky(normalize(vec3f(d.x, max(d.y, 0.04), d.z))), 1. - exp(-pow(far * haze() * opt.fog, 2.)));
}
fn wet(v: Point) -> vec4f {
  let n = normal_of(v.world);
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  if opt.water < 0.5 {
    let light = mix(around(v.level, vec3f(0., 1., 0.)) + frame.lamp_color.rgb * frame.lamp.w * 0.5 * v.level.x, vec3f(1.), opt.fullbright);
    let below = textureLoad(behind, vec2i(v.clip.xy), 0).rgb;
    return vec4f(hazy(mix(below, linear(texel.rgb * v.color.rgb) * light, texel.a * v.color.a), v.world), 1.);
  }
  let c = clear_look(v, n, opt.waves, vec3f(0.012, 0.075, 0.095), vec3f(0.42, 0.11, 0.075) / opt.clarity);
  return vec4f(hazy(c, v.world), 1.);
}
@fragment fn water(v: Point) -> @location(0) vec4f { return wet(v); }
// Water behind the nearest glass, and in front of it.
@fragment fn water_behind(v: Point) -> @location(0) vec4f {
  let c = wet(v);
  if v.clip.z <= textureLoad(clear, vec2i(v.clip.xy), 0) { discard; }
  return c;
}
@fragment fn water_over(v: Point) -> @location(0) vec4f {
  let c = wet(v);
  if v.clip.z > textureLoad(clear, vec2i(v.clip.xy), 0) { discard; }
  return c;
}
// Where the nearest glass is.
@fragment fn nearest(v: Point) {
  if textureSampleLevel(tiles, crisp, v.uv, v.tile, 0.).a < 0.02 { discard; }
}
// Every side of colored glass takes its share of the light behind it. The
// order makes no difference.
@fragment fn tinted(v: Point) -> @location(0) vec4f {
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let id = block_at(v.world - normal_of(v.world) * 0.02);
  let far = distance(v.world, frame.eye.xyz);
  let fog = 1. - exp(-pow(far * haze() * opt.fog, 2.));
  return vec4f(mix(stain(texel, id), vec3f(1.), fog), 1.);
}
// The nearest side also shows its own color and what it reflects.
@fragment fn ice(v: Point) -> @location(0) vec4f {
  let n = normal_of(v.world);
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let id = block_at(v.world - n * 0.02);
  let color = linear(texel.rgb);
  let d = normalize(v.world - frame.eye.xyz);
  if id == 90u {
    let swirl = color * (1. + 2. * noise(vec3f(v.uv * 3., frame.eye.w * 0.6)));
    return vec4f(swirl * 3. * opt.glow * mix(1., 0.3, opt.fullbright), texel.a * 0.6);
  }
  let light = mix(around(v.level, n) + frame.lamp_color.rgb * frame.lamp.w * max(dot(n, frame.lamp.xyz), 0.)
            * sunlit(v.world + n * 0.06, v.level.x), vec3f(1.), opt.fullbright);
  let solid = texel.a * select(0.3, 0.55, id == 79u || id == 165u);
  let r = reflect(d, n);
  var seen = sky(r) * glow(v.level.x);
  if opt.reflections > 0. && frame.fluid.w <= 0. {
    if opt.reflections > 1.5 { seen = gather_ray(v.world + n * 0.05, r, 48, v.level).light; }
    let hit = find(depth, v.world + n * 0.05, r, 28, random(v.clip.xy, 3u).x);
    if hit.z > 0. { seen = mix(seen, textureSampleLevel(behind, soft, hit.xy, 0.).rgb, hit.z); }
  }
  let edge = (0.04 + 0.96 * pow(1. - max(dot(n, -d), 0.), 5.)) * min(opt.gloss, 1.);
  let glint = shine(n, -d, frame.lamp.xyz, 0.09, vec3f(0.04)) * frame.lamp_color.rgb * frame.lamp.w
            * sunlit(v.world + n * 0.06, v.level.x) * opt.gloss;
  let alpha = solid + (1. - solid) * edge;
  let c = color * light * solid * (1. - edge) + min(seen, vec3f(20.)) * edge + glint;
  return vec4f(hazy(c / max(alpha, 0.001), v.world) * alpha, alpha);
}
