// Lights every surface and paints the sky behind them.
@group(1) @binding(0) var depth: texture_depth_2d;
@group(1) @binding(1) var colors: texture_2d<f32>;
@group(1) @binding(2) var normals: texture_2d<f32>;
@group(1) @binding(3) var light_levels: texture_2d<f32>;
@group(1) @binding(4) var bounced: texture_2d<f32>;
@group(1) @binding(5) var guide: texture_2d<f32>;
@group(1) @binding(6) var air: texture_2d<f32>;
@group(1) @binding(7) var last: texture_2d<f32>; // the previous picture

fn shadow(p: vec3f, n: vec3f, level: f32, pixel: vec2f) -> f32 {
  if frame.lamp.w <= 0. { return 0.; }
  let texel = frame.lamp_color.w;
  let slope = 1. - max(dot(n, frame.lamp.xyz), 0.);
  let s = in_sun(p + n * (0.02 + texel * (1. + 2. * slope)));
  let rim = min(min(s.x, 1. - s.x), min(s.y, 1. - s.y));
  let open = smoothstep(0.85, 1., level);
  if opt.shadows == 0. || rim <= 0. { return open; }
  let size = f32(textureDimensions(sun_map).x);
  let bias = 0.00012;
  if opt.shadow_softness == 0. { return textureSampleCompareLevel(sun_map, sun_compare, s.xy, s.z - bias); }
  // The farther a shadow falls, the blurrier it gets.
  let turn = random(pixel, 5u).x * 2. * PI;
  let reach = 0.35 * opt.shadow_softness / (texel * size);
  var near = 0.; var found = 0.;
  for (var i = 0; i < 8; i++) {
    let z = textureLoad(sun_map, vec2i((s.xy + ring(i, 8, turn) * reach) * size), 0);
    if z < s.z - bias { near += z; found += 1.; }
  }
  if found == 0. { return 1.; }
  let drop = (s.z - near / found) * 400.; // the map is 400 blocks deep
  let wide = clamp(drop * 0.03 * opt.shadow_softness, texel * 0.8, 1.2) / (texel * size);
  var sum = 0.;
  for (var i = 0; i < 14; i++) {
    sum += textureSampleCompareLevel(sun_map, sun_compare, s.xy + ring(i, 14, turn) * wide, s.z - bias);
  }
  return mix(open, sum / 14., smoothstep(0., 0.05, rim));
}
// Darken creases by looking for nearby surfaces in front of this one.
fn crease(p: vec3f, n: vec3f, pixel: vec2f) -> f32 {
  let turn = random(pixel, 6u).x * 2. * PI;
  let z = (frame.to_clip * vec4f(p, 1.)).w;
  let reach = min(0.55 / z, 0.12);
  var sum = 0.;
  for (var i = 0; i < 10; i++) {
    let o = ring(i, 10, turn) * reach * vec2f(frame.size.y * frame.size.z, 1.);
    let uv = pixel * frame.size.zw + o;
    if any(uv < vec2f(0.)) || any(uv > vec2f(1.)) { continue; }
    let d = place(uv, textureLoad(depth, vec2i(uv * frame.size.xy), 0)) - p;
    let r = length(d);
    sum += max(dot(n, d) / max(r, 0.001) - 0.08, 0.) * smoothstep(1.2, 0.2, r);
  }
  return saturate(1. - sum / 10. * 1.9);
}
fn cloud(p: vec3f, detail: i32) -> f32 {
  let q = (p + frame.origin.xyz) * vec3f(0.013, 0.03, 0.013) + vec3f(frame.eye.w * 0.012, 0., 0.);
  var f = noise(q) * 0.55 + noise(q * 2.3 + 7.) * 0.28;
  if detail > 0 { f += noise(q * 5.1 + 3.) * 0.17; } else { f += 0.085; }
  return saturate((f - (0.84 - 0.5 * opt.cover - 0.35 * frame.side.w)) * 5.);
}
fn clouds(d: vec3f, behind: vec3f, pixel: vec2f) -> vec3f {
  if opt.clouds == 0. || d.y < 0.03 { return behind; }
  let low = 192.; let tall = 34.;
  let t0 = max((low - frame.eye.y) / d.y, 0.);
  let t1 = max((low + tall - frame.eye.y) / d.y, 0.);
  if t0 > 1400. || t1 <= t0 { return behind; }
  let fade = smoothstep(1100., 250., t0);
  let sun = frame.lamp_color.rgb * frame.lamp.w;
  let base = sky_around(vec3f(0., 1., 0.));
  let toward = pow(saturate(dot(d, frame.lamp.xyz)), 8.);
  if opt.clouds < 1.5 {
    let m = cloud(frame.eye.xyz + d * t0, 1);
    return mix(behind, base * 0.9 + sun * 0.22, saturate(m) * 0.9 * fade);
  }
  let steps = 18;
  let stride = min((t1 - t0) / f32(steps), 12.);
  var t = t0 + stride * random(pixel, 7u).x;
  var left = 1.; var sum = vec3f(0.);
  for (var i = 0; i < steps && left > 0.03; i++) {
    let p = frame.eye.xyz + d * t;
    let h = saturate((p.y - low) / tall);
    let m = cloud(p, 1) * smoothstep(0., 0.15, h) * smoothstep(1., 0.45, h);
    if m > 0.01 {
      let shade = cloud(p + frame.lamp.xyz * 6., 0) + cloud(p + frame.lamp.xyz * 14., 0);
      let bright = exp(-shade * 1.3) * (0.3 + 0.9 * toward) + 0.04;
      let part = exp(-m * stride * 0.09);
      sum += (sun * bright + base * (0.35 + 0.4 * h)) * left * (1. - part);
      left *= part;
    }
    t += stride;
  }
  return mix(behind, behind * left + sum, fade);
}
fn heavens(d: vec3f, pixel: vec2f) -> vec3f {
  if frame.mood.x == 1. { return sky(d); }
  if frame.mood.x == 2. {
    // Slow purple mist with faint stars.
    let mist = noise(d * 4. + 9.) * noise(d * 13. + frame.eye.w * 0.01);
    let q = d * 150.;
    let star = smoothstep(0.996, 1., point_noise(floor(q))) * smoothstep(0.45, 0.05, length(fract(q) - 0.5));
    return sky(d) + vec3f(0.05, 0.028, 0.085) * mist + vec3f(0.35, 0.28, 0.45) * star;
  }
  var c = sky(d);
  let toward = dot(d, frame.sun.xyz);
  let up = smoothstep(-0.02, 0.03, d.y) * (1. - frame.side.w);
  c += frame.lamp_color.rgb * 60. * smoothstep(0.99925, 0.9995, toward) * up * step(-0.05, frame.sun.y) * opt.sunlight;
  let moon = smoothstep(0.9993, 0.9996, -toward) * up;
  c += vec3f(0.75, 0.82, 1.) * moon * (0.5 + 0.8 * noise(d * 90.)) * (1. - frame.sun.w * 0.8);
  // Stars turn with the sun.
  let dark = pow(1. - frame.sun.w, 3.) * (1. - frame.side.w);
  if dark > 0.01 && d.y > 0. && moon < 0.01 {
    let axis = vec3f(0., 0., 1.);
    let east = vec3f(frame.sun.x, frame.sun.y, 0.);
    let q = vec3f(dot(d, east), dot(d, cross(axis, east)), d.z) * 140.;
    let r = point_noise(floor(q));
    let f = length(fract(q) - 0.5);
    c += smoothstep(0.9965, 1., r) * smoothstep(0.45, 0.05, f) * dark * smoothstep(0., 0.25, d.y)
       * mix(vec3f(1., 0.8, 0.6), vec3f(0.7, 0.85, 1.), fract(r * 9173.)) * 1.4;
  }
  return clouds(d, c, pixel);
}
fn soft_bounce(uv: vec2f, n: vec3f, far: f32) -> vec3f {
  let size = vec2f(textureDimensions(guide));
  let spot = uv * size - 0.5; let corner = floor(spot); let f = spot - corner;
  var sum = vec3f(0.); var weight = 0.;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1), f32(i >> 1));
    let c = clamp(vec2i(corner + o), vec2i(0), vec2i(size) - 1);
    let g = textureLoad(guide, c, 0);
    let w = (mix(1. - f.x, f.x, o.x) * mix(1. - f.y, f.y, o.y) + 0.01)
          * (pow(max(dot(g.xyz, n), 0.), 8.) + 0.001) / (0.05 + abs(g.w - far));
    sum += textureLoad(bounced, c, 0).rgb * w; weight += w;
  }
  return sum / max(weight, 1e-5);
}
@fragment fn light(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy);
  let uv = at.xy * frame.size.zw;
  let z = textureLoad(depth, c, 0);
  let p = place(uv, z);
  let d = normalize(p - frame.eye.xyz);
  let water = frame.fluid.w > 0.;
  var color: vec3f;
  var far = distance(p, frame.eye.xyz);
  if z >= 1. {
    color = select(heavens(d, at.xy), sky(d), water);
    far = 400.;
  } else {
    let surface = textureLoad(colors, c, 0);
    let bumps = textureLoad(normals, c, 0);
    let level = textureLoad(light_levels, c, 0);
    let n = normalize(bumps.xyz * 2. - 1.);
    let albedo = surface.rgb;
    let rough = bumps.a; let metal = level.a;
    var ambient = around(level.xy, n) * pow(level.z, 2.);
    if opt.bounce > 0. {
      ambient = soft_bounce(uv, n, far_of(z)) * mix(1., level.z, 0.4) + (lamps(level.y) + everywhere()) * 0.7 * pow(level.z, 2.);
    }
    if opt.contact > 0. { ambient *= mix(1., crease(p, n, at.xy), opt.contact); }
    let sun = frame.lamp_color.rgb * frame.lamp.w * shadow(p, n, level.x, at.xy);
    let facing = max(dot(n, frame.lamp.xyz), 0.);
    color = albedo * (1. - metal) * (ambient + sun * facing);
    if opt.gloss > 0. {
      let f0 = mix(vec3f(0.04), albedo, metal);
      color += shine(n, -d, frame.lamp.xyz, rough, f0) * sun * opt.gloss;
      let clear = (1. - smoothstep(0.15, 0.5, rough)) * opt.gloss;
      if clear > 0.02 || metal > 0. {
        var r = reflect(d, n);
        let wobble = random(at.xy, 8u) - 0.5;
        r = normalize(r + wobble * rough * rough * 0.9);
        if dot(r, n) < 0. { r = reflect(r, n); }
        var seen = sky(r) * glow(level.x) + lamps(level.y) * 0.4;
        if opt.reflections > 1.5 {
          seen = gather_ray(p + n * 0.03, r, 48);
          let hit = find(depth, p + n * 0.03, r, 28, random(at.xy, 4u).x);
          if hit.z > 0. && frame.info.y > 0.5 {
            let q = place(hit.xy, textureLoad(depth, vec2i(hit.xy * frame.size.xy), 0));
            let old = to_uv(frame.before * vec4f(q, 1.));
            if all(old > vec2f(0.)) && all(old < vec2f(1.)) {
              seen = mix(seen, textureSampleLevel(last, soft, old, 0.).rgb, hit.z);
            }
          }
        }
        let edge = f0 + (max(vec3f(1. - rough), f0) - f0) * pow(1. - max(dot(n, -d), 0.), 5.);
        color += min(seen, vec3f(20.)) * edge * max(clear, metal);
      }
    }
    color = mix(color, albedo, opt.fullbright);
    let id = block_at(p - n * 0.03);
    let kind = blocks[id].light;
    color += albedo * surface.a * mix(max(kind.a, 2.), 0.4, opt.fullbright);
  }
  if water {
    // Water takes red light away first.
    let depth_of = min(far, 60.) * frame.fluid.w;
    let deep = frame.fluid.rgb * (sky_around(vec3f(0., 1., 0.)) * glow(light_at(frame.eye.xyz).x) + 0.02);
    color = mix(deep, color, exp(-depth_of * vec3f(1.6, 0.8, 0.6)));
  } else if z < 1. && opt.fog > 0. {
    let amount = 1. - exp(-pow(far * haze() * opt.fog, 2.));
    let level = select(light_at(p).x, 1., frame.mood.x > 0.);
    color = mix(color, sky(normalize(vec3f(d.x, max(d.y, 0.04), d.z))) * smoothstep(0., 0.6, level), amount);
  }
  if opt.shafts > 0. {
    let a = textureSampleLevel(air, soft, uv, 0.);
    color = color * a.a + a.rgb;
  }
  return vec4f(min(max(color, vec3f(0.)), vec3f(500.)), 1.);
}
