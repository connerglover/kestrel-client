// What smooth surfaces and metals reflect. Every pixel follows one ray, spread
// as much as the surface is rough. Earlier frames and neighbors calm it down.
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
  let was = frame.before * vec4f(p, 1.);
  if !worth(rough, textureLoad(matters, c, 0).r) { return vec4f(0., 0., 0., -1.); }
  let n = normalize(textureLoad(normals, c, 0).xyz * 2. - 1.);
  let d = normalize(p - frame.eye.xyz);
  let h = select(n, slope_of(n, -d, rough, random(at.xy, 8u).xy), rough > 0.07);
  var r = reflect(d, h);
  if dot(r, n) < 0.01 { r = normalize(r + n * (0.02 - dot(r, n))); }
  let base = p + n * (0.02 + distance(p, frame.eye.xyz) * 0.0015);
  var seen = gather_ray(base, r, 48, level.rg);
  let hit = find(depth, base, r, 28, random(at.xy, 4u).x);
  if hit.z > 0. && frame.info.y > 0.5 {
    let q = place(hit.xy, textureLoad(depth, vec2i(hit.xy * frame.size.xy), 0));
    let spot = to_uv(frame.before * vec4f(q, 1.));
    if all(spot > vec2f(0.)) && all(spot < vec2f(1.)) {
      seen.light = mix(seen.light, textureSampleLevel(last, soft, spot, 0.).rgb, hit.z);
      seen.far = distance(q, base);
    }
  }
  var light = min(seen.light, vec3f(12.));
  let far = far_of(z);
  if frame.info.y > 0.5 && opt.smoothing > 1.5 {
    // A mirror's picture moves as if it lay behind the surface.
    let image = p + d * select(0., min(seen.far, 60.), rough < 0.25);
    let back = to_uv(frame.before * vec4f(image, 1.));
    if all(back > vec2f(0.)) && all(back < vec2f(1.)) {
      let kept = textureLoad(old, vec2i(back * frame.size.xy), 0);
      if abs(kept.a - was.w) < 0.1 + was.w * 0.03 {
        light = mix(kept.rgb, light, mix(0.35, 0.08, saturate(rough * 5.)));
      }
    }
  }
  return vec4f(light, far);
}

@group(1) @binding(6) var raw: texture_2d<f32>;
@fragment fn polish(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy); let limit = vec2i(frame.size.xy) - 1;
  let mid = textureLoad(raw, c, 0);
  let rough = textureLoad(light_levels, c, 0).a;
  if mid.a < 0. || rough < 0.1 { return mid; }
  let n = textureLoad(normals, c, 0).xyz * 2. - 1.;
  let stride = 1 + i32(rough * 5.);
  var sum = mid.rgb; var weight = 1.;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
    if x == 0 && y == 0 { continue; }
    let q = clamp(c + vec2i(x, y) * stride, vec2i(0), limit);
    let o = textureLoad(raw, q, 0);
    if o.a < 0. { continue; }
    let w = exp(-f32(x * x + y * y) * 0.3) * pow(max(dot(textureLoad(normals, q, 0).xyz * 2. - 1., n), 0.), 32.)
          * exp(-abs(o.a - mid.a) / (0.1 + mid.a * 0.02 * f32(stride)))
          * exp(-abs(textureLoad(light_levels, q, 0).a - rough) * 12.);
    sum += o.rgb * w; weight += w;
  } }
  return vec4f(sum / weight, mid.a);
}
