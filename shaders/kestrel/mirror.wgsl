// What smooth surfaces and metals reflect. Every pixel follows one ray, spread
// as much as the surface is rough. Neighbors and earlier frames calm it down.
@group(1) @binding(0) var depth: texture_depth_2d;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var light_levels: texture_2d<f32>;
@group(1) @binding(3) var matters: texture_2d<f32>;
@group(1) @binding(4) var last: texture_2d<f32>;  // the previous picture
@group(1) @binding(5) var old: texture_2d<f32>;   // earlier reflections, a: distance of the surface

// Rougher surfaces than this have no reflection worth following.
fn worth(rough: f32, code: f32) -> bool {
  return rough < 0.55 || metal_of(code) > 0.5 && rough < 0.8;
}
// A tiny slope that light from v bounces off, picked by how much each shows.
fn slope_of(n: vec3f, v: vec3f, rough: f32, r: vec2f) -> vec3f {
  let a = rough * rough;
  let s = normalize(cross(select(vec3f(0., 1., 0.), vec3f(1., 0., 0.), abs(n.y) > 0.9), n));
  let t = cross(n, s);
  let local = normalize(vec3f(a * dot(v, s), a * dot(v, t), max(dot(v, n), 0.001)));
  let flat_ = dot(local.xy, local.xy);
  let x = select(vec3f(1., 0., 0.), vec3f(-local.y, local.x, 0.) / sqrt(max(flat_, 1e-9)), flat_ > 1e-7);
  let y = cross(local, x);
  let out = sqrt(r.x); let turn = 2. * PI * r.y;
  let q = out * cos(turn);
  let half_ = 0.5 * (1. + local.z);
  let w = (1. - half_) * sqrt(max(1. - q * q, 0.)) + half_ * out * sin(turn);
  let h = q * x + w * y + sqrt(max(1. - q * q - w * w, 0.)) * local;
  return normalize(s * a * h.x + t * a * h.y + n * max(h.z, 1e-4));
}
@fragment fn mirror(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy);
  let z = textureLoad(depth, c, 0);
  if z >= 1. { return vec4f(0., 0., 0., -1.); }
  let level = textureLoad(light_levels, c, 0);
  let rough = max(level.a, 0.03);
  let p = place(at.xy * frame.size.zw, z);
  let normal = textureLoad(normals, c, 0);
  // Armor and other things that move get a soft look at their surroundings in
  // light.wgsl. Rays from them would hit themselves and never settle.
  if normal.a > 0.9 || !worth(rough, textureLoad(matters, c, 0).r) { return vec4f(0., 0., 0., -1.); }
  let n = normalize(normal.xyz * 2. - 1.);
  let d = normalize(p - frame.eye.xyz);
  let h = select(n, slope_of(n, -d, rough, random(at.xy, 8u).xy), rough > 0.07);
  var r = reflect(d, h);
  if dot(r, n) < 0.01 { r = normalize(r + n * (0.02 - dot(r, n))); }
  let base = p + n * (0.02 + distance(p, frame.eye.xyz) * 0.0015);
  var seen = gather_ray(base, r, 48, level.rg);
  if HARDWARE && opt.rays > 0. { seen.light *= ray_stain(base, r, min(seen.far, 60.)); }
  let hit = find(depth, base, r, 28, random(at.xy, 4u).x);
  if hit.z > 0. && frame.info.y > 0.5 {
    let there = vec2i(hit.xy * frame.size.xy);
    let q = place(hit.xy, textureLoad(depth, there, 0));
    let spot = to_uv(frame.before * vec4f(q, 1.));
    // The last picture already has reflections in it, as seen from where the
    // eye was. Where rays know the blocks, it only adds what they miss.
    let missing = !HARDWARE || opt.rays == 0. || textureLoad(normals, there, 0).a > 0.9;
    if missing && all(spot > vec2f(0.)) && all(spot < vec2f(1.)) {
      seen.light = mix(seen.light, textureSampleLevel(last, soft, spot, 0.).rgb, hit.z);
      seen.far = distance(q, base);
    }
  }
  return vec4f(min(seen.light, vec3f(12.)), min(seen.far, 200.));
}

@group(1) @binding(6) var raw: texture_2d<f32>; // this frame's rays, a: how far they went
fn tame(c: vec3f) -> vec3f { return c / (1. + luma(c)); }
fn untame(c: vec3f) -> vec3f { return c / max(1. - luma(c), 0.02); }
@fragment fn polish(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy); let limit = vec2i(frame.size.xy) - 1;
  let mid = textureLoad(raw, c, 0);
  if mid.a < 0. { return vec4f(0., 0., 0., -1.); }
  let z = textureLoad(depth, c, 0); let far = far_of(z);
  let rough = textureLoad(light_levels, c, 0).a;
  let n = textureLoad(normals, c, 0).xyz * 2. - 1.;
  let stride = 1 + i32(rough * 5.);
  let wide = select(0.3, 3., rough < 0.1);
  var sum = tame(mid.rgb); var reach = mid.a; var weight = 1.;
  var mean = sum; var square = sum * sum; var count = 1.;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
    if x == 0 && y == 0 { continue; }
    let q = clamp(c + vec2i(x, y) * stride, vec2i(0), limit);
    let o = textureLoad(raw, q, 0);
    if o.a < 0. { continue; }
    let same = pow(max(dot(textureLoad(normals, q, 0).xyz * 2. - 1., n), 0.), 32.)
             * exp(-abs(far_of(textureLoad(depth, q, 0)) - far) / (0.1 + far * 0.02 * f32(stride)))
             * exp(-abs(textureLoad(light_levels, q, 0).a - rough) * 12.);
    let w = exp(-f32(x * x + y * y) * wide) * same;
    let light = tame(o.rgb);
    sum += light * w; reach += o.a * w; weight += w;
    mean += light * same; square += light * light * same; count += same;
  } }
  var light = sum / weight; reach /= weight;
  if frame.info.y > 0.5 && opt.smoothing > 1.5 {
    // A mirror's picture moves as if it lay behind the surface. The rougher
    // the surface, the closer to it the picture seems.
    let p = place(at.xy * frame.size.zw, z);
    let d = normalize(p - frame.eye.xyz);
    let was = frame.before * vec4f(p, 1.);
    let image = p + d * min(reach, 60.) * (1. - smoothstep(0.08, 0.5, rough));
    let back = to_uv(frame.before * vec4f(image, 1.));
    if all(back > vec2f(0.)) && all(back < vec2f(1.)) {
      let kept = textureLoad(old, vec2i(back * frame.size.xy), 0);
      if kept.a >= 0. && abs(kept.a - was.w) < 0.1 + was.w * 0.05 {
        // Nothing may stay that this frame's neighborhood doesn't show.
        mean /= count;
        let spread = sqrt(max(square / count - mean * mean, vec3f(0.))) * 1.2 + 0.004;
        let held = clamp(tame(kept.rgb), mean - spread, mean + spread);
        let moved = length((back - at.xy * frame.size.zw) * frame.size.xy);
        light = mix(held, light, mix(mix(0.3, 0.07, saturate(rough * 5.)), 0.35, saturate(moved / 30.)));
      }
    }
  }
  return vec4f(untame(light), far);
}
