// Ray-traced light that arrives after bouncing off blocks, at half size.
// Few rays per frame, blended over time and then smoothed.
@group(1) @binding(0) var depth: texture_depth_2d;
@group(1) @binding(1) var normals: texture_2d<f32>;
@group(1) @binding(2) var old_light: texture_2d<f32>; // a: how many frames it holds
@group(1) @binding(3) var old_guide: texture_2d<f32>; // normal and distance
@group(1) @binding(4) var light_levels: texture_2d<f32>;
struct Out { @location(0) light: vec4f, @location(1) guide: vec4f }

@fragment fn bounce(@builtin(position) at: vec4f) -> Out {
  let pixel = min(vec2i(at.xy) * 2, vec2i(frame.size.xy) - 1);
  let z = textureLoad(depth, pixel, 0);
  if z >= 1. { return Out(vec4f(0.), vec4f(0., 0., 0., 1e4)); }
  let uv = (vec2f(pixel) + 0.5) * frame.size.zw;
  let p = place(uv, z);
  let n = normalize(textureLoad(normals, pixel, 0).xyz * 2. - 1.);
  let away = distance(p, frame.eye.xyz);
  let base = p + n * (0.02 + away * 0.002);
  let rays = array(0, 1, 2, 4, 8)[i32(opt.bounce)];
  let steps = array(0, 24, 36, 48, 72)[i32(opt.bounce)];
  let side = normalize(cross(n, select(vec3f(0., 1., 0.), vec3f(1., 0., 0.), abs(n.y) > 0.9)));
  let up = cross(side, n);
  let own = textureLoad(light_levels, pixel, 0).rg;
  var sum = vec3f(0.);
  for (var i = 0; i < rays; i++) {
    let r = random(at.xy, u32(i) + 1u);
    let turn = r.y * 2. * PI; let out = sqrt(r.x);
    let d = normalize(side * cos(turn) * out + up * sin(turn) * out + n * sqrt(1. - r.x));
    // Rare very bright rays would sparkle, so hold them back a little.
    let seen = gather_ray(base, d, steps, own);
    var light = min(seen.light, vec3f(8.));
    // Light from behind stained glass has its color.
    if HARDWARE && opt.rays > 0. { light *= ray_stain(base, d, min(seen.far, 60.)); }
    sum += light;
  }
  var light = sum / f32(max(rays, 1));
  var count = 1.;
  let was = frame.before * vec4f(p, 1.);
  let back = to_uv(was);
  if frame.info.y > 0.5 && was.w > 0. && all(back > vec2f(0.)) && all(back < vec2f(1.)) {
    let size = vec2f(textureDimensions(old_light));
    let spot = back * size - 0.5; let corner = floor(spot); let f = spot - corner;
    var old = vec4f(0.); var weight = 0.;
    for (var i = 0; i < 4; i++) {
      let o = vec2f(f32(i & 1), f32(i >> 1));
      let c = clamp(vec2i(corner + o), vec2i(0), vec2i(size) - 1);
      let g = textureLoad(old_guide, c, 0);
      let share = mix(1. - f.x, f.x, o.x) * mix(1. - f.y, f.y, o.y)
                * step(0.8, dot(g.xyz, n)) * step(abs(g.w - was.w), 0.1 + was.w * 0.03);
      old += textureLoad(old_light, c, 0) * share; weight += share;
    }
    if weight > 0.05 {
      old /= weight;
      // Lightning is over before forty frames are.
      count = min(old.a + 1., select(40., 5., frame.flash.w > 0.02));
      light = mix(old.rgb, light, 1. / count);
    }
  }
  return Out(vec4f(light, count), vec4f(n, far_of(z)));
}

@group(1) @binding(0) var rough_light: texture_2d<f32>;
@group(1) @binding(1) var guide: texture_2d<f32>;
fn smooth_light(at: vec2f, stride: i32) -> vec4f {
  let c = vec2i(at); let limit = vec2i(textureDimensions(guide)) - 1;
  let g = textureLoad(guide, c, 0);
  let mid = textureLoad(rough_light, c, 0);
  if g.w > 9e3 { return mid; }
  var sum = vec3f(0.); var weight = 0.;
  for (var y = -2; y <= 2; y++) { for (var x = -2; x <= 2; x++) {
    let q = clamp(c + vec2i(x, y) * stride, vec2i(0), limit);
    let o = textureLoad(guide, q, 0);
    let w = exp(-f32(x * x + y * y) * 0.35) * pow(max(dot(o.xyz, g.xyz), 0.), 24.)
          * exp(-abs(o.w - g.w) / (0.15 + g.w * 0.02 * f32(stride)));
    sum += textureLoad(rough_light, q, 0).rgb * w; weight += w;
  } }
  return vec4f(sum / max(weight, 1e-4), mid.a);
}
@fragment fn smooth1(@builtin(position) at: vec4f) -> @location(0) vec4f { return smooth_light(at.xy, 1); }
@fragment fn smooth2(@builtin(position) at: vec4f) -> @location(0) vec4f { return smooth_light(at.xy, 2); }
@fragment fn smooth4(@builtin(position) at: vec4f) -> @location(0) vec4f { return smooth_light(at.xy, 4); }
