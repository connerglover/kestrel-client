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
  @location(5) body: vec3f, // see fluids.wgsl
}
@vertex fn fluid(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
                 @location(3) color: vec4f, @location(4) level: u32, @location(5) offset: vec3f) -> Point {
  let p = pos + offset;
  return Point(frame.to_clip * vec4f(p, 1.), p, uv, tile, color, vec2f(f32((level >> 4u) & 15u), f32(level & 15u)) / 15., body_of(level));
}
@vertex fn vs(@location(0) pos: vec3f, @location(1) uv: vec2f, @location(2) tile: u32,
              @location(3) color: vec3f, @location(4) code: f32, @location(5) offset: vec3f) -> Point {
  let p = pos + offset;
  let v = max(-code - 1., 0.); let block = floor(v / 16.);
  return Point(frame.to_clip * vec4f(p, 1.), p, uv, tile & 0x3fffffffu, vec4f(color, 1.), vec2f(v - block * 16., block / 16.) / 15., vec3f(-1., 0., 0.));
}
// Waves at a point of the surface: slope, height and how much of it is foam.
struct Wave { slope: vec3f, high: f32, foam: f32 }
fn waves_at(p: vec3f, n: vec3f, flow: vec2f, level: f32) -> Wave {
  let q = p + frame.origin.xyz; let t = frame.eye.w;
  var out = Wave(vec3f(0.), 0., 0.);
  let top = smoothstep(0.25, 0.75, abs(n.y));
  if top > 0.01 {
    let fast = length(flow);
    let one = carried(WATER, q.xz, flow * 3.2, level);
    // The same sea again, turned and stretched, hides that it repeats.
    let two = carried(WATER, vec2f(q.x * 0.8 - q.z * 0.6, q.x * 0.6 + q.z * 0.8) * 0.62,
                      vec2f(flow.x * 0.8 - flow.y * 0.6, flow.x * 0.6 + flow.y * 0.8) * 2., level);
    let turned = vec2f(two.y * 0.8 + two.z * 0.6, two.z * 0.8 - two.y * 0.6) * 0.62;
    out.slope += vec3f(one.y + turned.x, 0., one.z + turned.y) * 0.72 * (1. + fast) * top;
    out.high += (one.x + two.x) * 0.7 * top;
    // Water that runs quickly breaks into streaks.
    out.foam += smoothstep(0.25, 0.8, fast) * smoothstep(0.02, 0.09, one.x + two.x * 0.5) * top;
    // It churns where a fall lands.
    let c = floor(p - n * 0.02) + vec3f(0.5, 1.5, 0.5); let in_ = p.xz - floor(p.xz);
    var land = 0.;
    if same_fluid(block_at(c - vec3f(1., 0., 0.)), false) { land = max(land, 1. - in_.x); }
    if same_fluid(block_at(c + vec3f(1., 0., 0.)), false) { land = max(land, in_.x); }
    if same_fluid(block_at(c - vec3f(0., 0., 1.)), false) { land = max(land, 1. - in_.y); }
    if same_fluid(block_at(c + vec3f(0., 0., 1.)), false) { land = max(land, in_.y); }
    out.foam += smoothstep(0.15, 0.95, land - 0.35 + noise(vec3f(q.x * 7., q.z * 7., t * 3.)) * 0.55) * top;
  }
  if top < 0.99 {
    // Falling water stretches into strands and speeds up on its way.
    // Against glass or anything else it stands still.
    let free = select(0., 1., block_at(p + n * 0.4) == 0u);
    let side = (1. - top) * mix(0.15, 1., free);
    let along = select(q.x, q.z, abs(n.x) > abs(n.z));
    let run = vec2f(along * 1.9, q.y * 0.20 + t * 1.1);
    let s = sheet(WATER, run, level);
    let two = sheet(WATER, run * vec2f(2.7, 1.6) + vec2f(3., t * 1.3), level);
    let strand = noise(vec3f(along * 5., q.y * 0.35 + t * 2.4, 3.)) * 0.55 + noise(vec3f(along * 13., q.y * 0.9 + t * 5.2, 9.)) * 0.45;
    let x = select(vec3f(1., 0., 0.), vec3f(0., 0., 1.), abs(n.x) > abs(n.z));
    out.slope += (x * (s.y * 1.5 + two.y * 1.2) + vec3f(0., s.z * 0.32 + two.z * 0.3, 0.)) * 0.8 * side;
    out.high += s.x * side;
    out.foam += (smoothstep(0.50, 0.80, strand + (s.x + two.x) * 0.5) * 0.75 + 0.06) * side * free;
  }
  return out;
}
fn normal_of(p: vec3f) -> vec3f {
  let n = normalize(cross(dpdx(p), dpdy(p)));
  return select(n, -n, dot(n, frame.eye.xyz - p) < 0.);
}
fn covered(p: vec3f) -> bool {
  let id = block_at(p + vec3f(0., 0.4, 0.));
  return id != 0u && id != 8u && id != 9u;
}
// The surface seen from inside. Straight up it is a window to the sky. Farther
// off it mirrors what is below, as real water does.
fn from_below(p: vec3f, d: vec3f, n: vec3f, below: vec3f, z: f32, v: Point) -> vec3f {
  // Against glass or ice there is no air, so nothing bends or mirrors.
  let beyond_ = block_at(p - n * 0.4);
  if beyond_ != 0u && !same_fluid(beyond_, false) { return below; }
  let c = max(dot(n, -d), 0.);
  let k = 1. - 1.77 * (1. - c * c);
  let deep = frame.fluid.rgb * (sky_around(vec3f(0., 1., 0.)) * glow(light_at(frame.eye.xyz).x) + 0.02);
  let far = distance(p, frame.eye.xyz) * frame.fluid.w;
  let left = exp(-min(far, 60. * frame.fluid.w) * vec3f(1.6, 0.8, 0.6));
  let out = normalize(d * 1.33 + n * (1.33 * c - sqrt(max(k, 0.))));
  var above = below;
  if z >= 1. {
    let sun = pow(saturate(dot(out, frame.lamp.xyz)), 400.) * 12. + pow(saturate(dot(out, frame.lamp.xyz)), 24.) * 0.5;
    above = mix(deep, (sky(vec3f(out.x, max(out.y, 0.02), out.z)) + frame.lamp_color.rgb * frame.lamp.w * sun) * glow(v.level.x), left);
  }
  var seen = deep;
  let r = reflect(d, n);
  if opt.reflections > 0. {
    // Past the rim of the picture, a blur of what is close to it has to do.
    let there = to_uv(frame.to_clip * vec4f(p + r * 6., 1.));
    let past = max(abs(there.x - 0.5), abs(there.y - 0.5)) - 0.5;
    var near_by = vec3f(0.);
    for (var i = 0; i < 8; i++) {
      let q = there + ring(i, 8, random(v.clip.xy, 4u).x * 2. * PI) * (0.02 + 0.3 * saturate(past));
      near_by += textureSampleLevel(behind, soft, clamp(q, vec2f(0.03), vec2f(0.97)), 0.).rgb / 8.;
    }
    seen = mix(near_by, deep, smoothstep(0., 0.7, past));
    let hit = find(depth, p + n * 0.05, r, 28, random(v.clip.xy, 3u).x);
    if hit.z > 0. { seen = mix(seen, textureSampleLevel(behind, soft, hit.xy, 0.).rgb, hit.z); }
  }
  return mix(mix(deep, seen, left), above, smoothstep(0., 0.16, k) * 0.98);
}
fn clear_look(v: Point, flat_normal: vec3f, wide: f32, bend: f32, tint: vec3f, fade: vec3f) -> vec3f {
  let p = v.world;
  let d = normalize(p - frame.eye.xyz);
  var n = flat_normal;
  // Under ice or glass there is no wind to make waves, and no surface that
  // could reflect: the ice above does that.
  let under_ice = flat_normal.y > 0.7 && covered(p);
  var wave = Wave(vec3f(0.), 0., 0.);
  if !under_ice {
    wave = waves_at(p, flat_normal, v.body.yz, sheet_level(wide));
    let calm = bend / (1. + distance(p, frame.eye.xyz) * 0.012);
    var slope = wave.slope * calm;
    let rings = ripples(p.xz + frame.origin.xz) * smoothstep(0.9, 1., v.level.x) * step(0.7, flat_normal.y) * 0.35;
    slope += vec3f(rings.x, 0., rings.y);
    slope -= flat_normal * dot(slope, flat_normal);
    n = normalize(flat_normal - slope);
  }
  let here = v.clip.xy * frame.size.zw;
  let near = far_of(v.clip.z);
  // Bend the view of what lies below, unless that would pick something in front.
  var uv = here + (n - flat_normal).xz * vec2f(0.5, 0.5) / max(near, 1.) * 0.6;
  var z = textureLoad(depth, vec2i(clamp(uv, vec2f(0.), vec2f(0.999)) * frame.size.xy), 0);
  if far_of(z) < near { uv = here; z = textureLoad(depth, vec2i(v.clip.xy), 0); }
  let below = textureSampleLevel(behind, soft, uv, 0.).rgb;
  let under = frame.fluid.w > 0.;
  let thick = min(distance(place(uv, min(z, 0.99999)), p), 60.);
  if under { return from_below(p, d, n, below, z, v); }
  let light = around(v.level, vec3f(0., 1., 0.)) + frame.lamp_color.rgb * frame.lamp.w * 0.25 * smoothstep(0.7, 1., v.level.x);
  let through = exp(-thick * fade);
  var body = below * through + tint * light * (1. - through);
  if !under_ice {
    // The sun shines through the crests from behind.
    let toward = pow(saturate(dot(normalize(d.xz + vec2f(1e-4)), normalize(frame.lamp.xz + vec2f(1e-4)))), 3.);
    let thin = smoothstep(0.02, 0.12, wave.high) * (1. - abs(d.y)) * smoothstep(0.6, 1., v.level.x);
    body += vec3f(0.03, 0.12, 0.10) * frame.lamp_color.rgb * frame.lamp.w * toward * thin * 0.6;
    body = mix(body, vec3f(0.75, 0.8, 0.82) * light, saturate(wave.foam) * 0.62 * min(bend + 0.4, 1.));
  }

  var r = reflect(d, n);
  if dot(r, flat_normal) < 0.02 { r = normalize(r + flat_normal * (0.04 - dot(r, flat_normal))); }
  var seen = sky(r) * glow(v.level.x);
  if opt.reflections > 0. {
    if opt.reflections > 1.5 { seen = gather_ray(p + flat_normal * 0.05, r, 48, v.level).light; }
    let hit = find(depth, p + n * 0.05, r, 36, random(v.clip.xy, 3u).x);
    if hit.z > 0. { seen = mix(seen, textureSampleLevel(behind, soft, hit.xy, 0.).rgb, hit.z); }
  }
  let edge = (MIRROR + (1. - MIRROR) * pow(1. - max(dot(n, -d), 0.), 5.)) * select(1. - 0.7 * saturate(wave.foam), 0., under_ice);
  let glint = shine(n, -d, frame.lamp.xyz, 0.09, vec3f(0.02)) * frame.lamp_color.rgb * frame.lamp.w
            * sunlit(p + vec3f(0., 0.05, 0.), v.level.x) * opt.gloss * select(1., 0., under_ice);
  return mix(body, seen, edge) + glint;
}
fn linear(c: vec3f) -> vec3f { return pow(c, vec3f(2.2)); }
fn hazy(c: vec3f, p: vec3f) -> vec3f {
  let far = distance(p, frame.eye.xyz);
  if frame.fluid.w > 0. { return c; }
  let d = (p - frame.eye.xyz) / far;
  return mix(c, sky(normalize(vec3f(d.x, max(d.y, 0.04), d.z))), fogged(d, far));
}
fn wet(from_: Point) -> vec4f {
  var v = from_;
  let wide = sqrt(length(dpdx(v.world)) * length(dpdy(v.world)));
  var n = normal_of(v.world);
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  if opt.water < 0.5 {
    let light = mix(around(v.level, vec3f(0., 1., 0.)) + frame.lamp_color.rgb * frame.lamp.w * 0.5 * v.level.x, vec3f(1.), opt.fullbright);
    let below = textureLoad(behind, vec2i(v.clip.xy), 0).rgb;
    var c = mix(below, pool(linear(texel.rgb * v.color.rgb)) * light, texel.a * v.color.a);
    if SHEEN > 0. && frame.fluid.w <= 0. {
      let d = normalize(v.world - frame.eye.xyz);
      let edge = MIRROR + (1. - MIRROR) * pow(1. - max(dot(n, -d), 0.), 4.);
      c = mix(c, sky(reflect(d, n)) * glow(v.level.x), edge * SHEEN);
    }
    return vec4f(hazy(c, v.world), 1.);
  }
  // Water holds together less than lava, so its edges are tighter.
  let away = v.world - frame.eye.xyz;
  let body = land_from(v.world, normalize(away), n, v.body, false, 0.2);
  if !body.hit { discard; }
  v.world = body.p; n = body.n;
  let c = clear_look(v, n, wide, opt.waves, DEEP, FADES / opt.clarity);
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
  let fog = fogged((v.world - frame.eye.xyz) / far, far);
  return vec4f(mix(stain(texel, id), vec3f(1.), fog), 1.);
}
// The nearest side also shows its own color and what it reflects.
@fragment fn ice(v: Point) -> @location(0) vec4f {
  let n = normal_of(v.world);
  let texel = textureSample(tiles, crisp, v.uv, v.tile);
  let id = block_at(v.world - n * 0.02);
  var color = linear(texel.rgb);
  if id == 79u { color = mix(color, vec3f(luma(color)), 0.6); }
  let d = normalize(v.world - frame.eye.xyz);
  if id == 90u {
    let swirl = color * (1. + 2. * noise(vec3f(v.uv * 3., frame.eye.w * 0.6)));
    return vec4f(swirl * 3. * opt.glow * mix(1., 0.3, opt.fullbright), texel.a * 0.6);
  }
  let light = mix(around(v.level, n) + frame.lamp_color.rgb * frame.lamp.w * max(dot(n, frame.lamp.xyz), 0.)
            * sunlit(v.world + n * 0.06, v.level.x), vec3f(1.), opt.fullbright);
  // Ice is clear but for its cracks and bubbles, which are the light spots.
  let frozen = id == 79u;
  let frost = select(1., 0.10 + 0.75 * smoothstep(0.55, 0.85, luma(color)), frozen);
  let solid = texel.a * select(0.3, 0.55, frozen || id == 165u) * frost;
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
