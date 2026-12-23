// Lights every surface and paints the sky behind them.
@group(1) @binding(0) var depth: texture_depth_2d;
@group(1) @binding(1) var colors: texture_2d<f32>;
@group(1) @binding(2) var normals: texture_2d<f32>;
@group(1) @binding(3) var light_levels: texture_2d<f32>;
@group(1) @binding(4) var bounced: texture_2d<f32>;
@group(1) @binding(5) var guide: texture_2d<f32>;
@group(1) @binding(6) var air: texture_2d<f32>;
@group(1) @binding(7) var matters: texture_2d<f32>;
@group(1) @binding(8) var mirrored: texture_2d<f32>; // a: less than 0 where nothing is reflected
@group(1) @binding(9) var cast_map: texture_depth_2d; // shadows of creatures alone
@group(1) @binding(10) var stains: texture_2d<f32>; // color of sunlight behind glass, a: where the glass is

// Shadows of creatures. Rays only find blocks.
fn creatures(p: vec3f, n: vec3f, turn: f32) -> f32 {
  let size = f32(textureDimensions(cast_map).x);
  if size < 2. { return 1.; }
  let texel = frame.lamp_color.w * f32(textureDimensions(sun_map).x) / size;
  let s = in_sun(p + n * (0.02 + texel * 1.5));
  if any(s.xy <= vec2f(0.)) || any(s.xy >= vec2f(1.)) { return 1.; }
  var sum = 0.;
  for (var i = 0; i < 8; i++) {
    sum += textureSampleCompareLevel(cast_map, sun_compare, s.xy + ring(i, 8, turn) * (0.8 + opt.shadow_softness * 0.5) / size, s.z - 0.00016);
  }
  return sum / 8.;
}
// Whether the shadow of a creature is here, or was a few frames ago.
fn darkened(p: vec3f, n: vec3f) -> bool {
  let size = f32(textureDimensions(cast_map).x);
  if size < 2. || frame.lamp.w <= 0. || opt.shadows == 0. { return false; }
  let s = in_sun(p + n * 0.05);
  if any(s.xy <= vec2f(0.)) || any(s.xy >= vec2f(1.)) { return false; }
  let block = 1. / (frame.lamp_color.w * f32(textureDimensions(sun_map).x));
  var least = textureSampleCompareLevel(cast_map, sun_compare, s.xy, s.z - 0.0003);
  for (var i = 0; i < 12; i++) {
    let far = select(0.25, 0.6, i > 4);
    // What rises beside it is no shadow, so allow for a slope that far away.
    least = min(least, textureSampleCompareLevel(cast_map, sun_compare, s.xy + ring(i, 12, 0.4) * far * block, s.z - 0.0003 - far / 400.));
  }
  return least < 0.5;
}
// `still`: p is where a plant would be without wind.
fn shadow(p: vec3f, n: vec3f, level: f32, pixel: vec2f, still: bool) -> vec3f {
  if frame.lamp.w <= 0. { return vec3f(0.); }
  let texel = frame.lamp_color.w;
  let slope = 1. - max(dot(n, frame.lamp.xyz), 0.);
  let s = in_sun(p + n * (0.02 + texel * (1. + 2. * slope)));
  let rim = min(min(s.x, 1. - s.x), min(s.y, 1. - s.y));
  let open = vec3f(select(smoothstep(0.85, 1., level), 1., frame.mood.x == 2.));
  if HARDWARE && opt.rays > 0. && opt.ray_shadows > 0. {
    if opt.shadows == 0. { return open; }
    let turn = spread_out(pixel) * 2. * PI;
    let wide = 0.011 * opt.shadow_softness;
    let side = normalize(cross(frame.lamp.xyz, vec3f(0., 0.3, 1.)));
    let up = cross(frame.lamp.xyz, side);
    let base = p + n * (0.012 + distance(p, frame.eye.xyz) * 0.0008);
    var clear = vec3f(0.);
    let most = select(16, 1, wide == 0.);
    // The first six are spread over the whole sun. If they agree, there is no edge here.
    for (var i = 0; i < most; i++) {
      if i == 6 && (all(clear == vec3f(0.)) || all(clear == vec3f(6.))) { clear /= 6.; break; }
      let o = ring((i * 7 + 15) % most, most, turn) * wide;
      clear += ray_through(base, normalize(frame.lamp.xyz + side * o.x + up * o.y), 400., still);
      if i == most - 1 { clear /= f32(most); }
    }
    if all(clear <= vec3f(0.)) || rim <= 0. { return clear; }
    return clear * creatures(p, n, turn);
  }
  if opt.shadows == 0. || rim <= 0. { return open; }
  let size = f32(textureDimensions(sun_map).x);
  let bias = 0.00012;
  if opt.shadow_softness == 0. { return colored(stains, s, 0.) * textureSampleCompareLevel(sun_map, sun_compare, s.xy, s.z - bias); }
  // The farther a shadow falls, the blurrier it gets.
  let turn = spread_out(pixel) * 2. * PI;
  let reach = 0.35 * opt.shadow_softness / (texel * size);
  var near = 0.; var found = 0.;
  for (var i = 0; i < 8; i++) {
    let z = textureLoad(sun_map, vec2i((s.xy + ring(i, 8, turn) * reach) * size), 0);
    if z < s.z - bias { near += z; found += 1.; }
  }
  if found == 0. { return colored(stains, s, turn); }
  let drop = (s.z - near / found) * 400.; // the map is 400 blocks deep
  let wide = clamp(drop * 0.03 * opt.shadow_softness, texel * 0.8, 1.2) / (texel * size);
  var sum = 0.;
  for (var i = 0; i < 14; i++) {
    sum += textureSampleCompareLevel(sun_map, sun_compare, s.xy + ring(i, 14, turn) * wide, s.z - bias);
  }
  return mix(open, sum / 14. * colored(stains, s, turn), smoothstep(0., 0.05, rim));
}
// Light of glowing creatures and the like.
fn small_lights(p: vec3f, m: Matter, v: vec3f, pixel: vec2f) -> vec3f {
  var sum = vec3f(0.);
  for (var i = 0; i < i32(frame.more.x); i++) {
    let spot = frame.lights[i * 3];
    let color = frame.lights[i * 3 + 1].rgb;
    let toward = frame.lights[i * 3 + 2].xyz;
    let way = spot.xyz - p; let far = length(way);
    if far >= spot.w { continue; }
    let l = way / max(far, 0.01);
    let fall = pow(1. - pow(far / spot.w, 2.), 2.) / (0.35 + far * far);
    var facing = saturate(dot(m.n, l)) + m.soft * 0.3;
    if dot(toward, toward) > 0. { facing *= smoothstep(0.1, 0.75, dot(-l, toward)); }
    if facing * fall * max(color.r, max(color.g, color.b)) < 0.0005 { continue; }
    // The light has some size, so its shadows have soft edges.
    let aim = way + (random(pixel, 20u + u32(i)) - 0.5) * 0.25;
    let long = length(aim); let d = aim / long; let base = p + m.face * 0.02;
    var open = 1.;
    if HARDWARE && opt.rays > 0. { open = luma(ray_through(base, d, max(long - 0.45, 0.01), false)); }
    else { let hit = trace(base, d, 14); open = select(1., 0., hit.found && hit.distance < long - 0.45); }
    sum += color * fall * open * (m.albedo * (1. - m.metal) * facing + shine(m.n, v, l, max(m.rough, 0.15), m.f0) * opt.gloss);
  }
  return sum * opt.lamps;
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
// One field for all weather: rain lets more of it turn into cloud, so clouds
// grow where they already are until they close.
fn cloud_field(p: vec3f, detail: i32) -> f32 {
  let q = (p + frame.origin.xyz) * vec3f(0.013, 0.03, 0.013) + vec3f(frame.up.w * 0.012, 0., 0.);
  let f = noise(q) * 0.55 + noise(q * 2.3 + 7.) * 0.28;
  if detail > 0 { return f + noise(q * 5.1 + 3.) * 0.17; }
  return f + 0.085;
}
fn cloud(p: vec3f, detail: i32) -> f32 {
  return saturate((cloud_field(p, detail) - (0.84 - 0.5 * opt.cover - 0.35 * frame.side.w)) * 5.);
}
fn clouds(d: vec3f, behind: vec3f, pixel: vec2f) -> vec3f {
  if opt.clouds == 0. || abs(d.y) < 0.01 { return behind; }
  let low = 192.; let tall = 34.;
  let a = (low - frame.eye.y) / d.y; let b = (low + tall - frame.eye.y) / d.y;
  let t0 = max(min(a, b), 0.);
  let t1 = max(a, b);
  if t0 > 1400. || t1 <= t0 { return behind; }
  let fade = smoothstep(1100., 250., t0) * smoothstep(0.02, 0.14, abs(d.y));
  let sun = frame.lamp_color.rgb * frame.lamp.w;
  let base = sky_around(vec3f(0., 1., 0.));
  let toward = pow(saturate(dot(d, frame.lamp.xyz)), 8.);
  if opt.clouds < 1.5 {
    if a < 0. { return behind; }
    let m = cloud(frame.eye.xyz + d * a, 1);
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
// The underside of rain clouds: lumps of thick and thin cloud. They spread out
// from the clouds that are already there, at the same height and with the same
// wind, and a storm only makes them thicker and darker.
fn cover(d: vec3f, behind: vec3f) -> vec3f {
  let rain = frame.side.w; let storm = frame.more.w;
  if rain <= 0.01 || d.y < 0.01 || opt.clouds == 0. { return behind; }
  let far = max(196. - frame.eye.y, 40.) / d.y;
  let at = frame.eye.xyz + d * far;
  let edge = cloud_field(vec3f(at.x, 206., at.z), 1) - (0.84 - 0.5 * opt.cover - 1.1 * rain);
  let there = smoothstep(0., 0.30, edge) * smoothstep(0., 0.25, rain);
  if there <= 0. { return behind; }
  let q = (at.xz + frame.origin.xz + vec2f(frame.up.w * 0.923, 0.)) * 0.0052;
  let t = frame.up.w * 0.009;
  let bend = vec2f(noise(vec3f(q * 0.8, t)), noise(vec3f(q * 0.8 + 19., t))) * 1.7;
  var thick = 0.; var sum = 0.; var size = 1.; var r = q + bend;
  let detail = i32(clamp(6. - log2(max(far / 300., 1.)) * 1.2, 2., 6.));
  for (var i = 0; i < detail; i++) {
    // Round lumps with creases between them, as seen from below.
    let n = noise(vec3f(r, t * (1. + f32(i)) + f32(i) * 7.));
    thick += mix(n, abs(n * 2. - 1.), 0.55) * size; sum += size;
    r = r * 2.17 + 3.7; size *= 0.52;
  }
  thick = smoothstep(0.18, 0.78, thick / sum);
  let light = sky(vec3f(0., 1., 0.)) - LIGHTNING * frame.flash.w * 0.02;
  let thin = mix(vec3f(1.32, 1.32, 1.30), vec3f(1.28, 1.36, 1.41), storm);
  let dense = mix(vec3f(0.48, 0.51, 0.56), vec3f(0.215, 0.235, 0.255), storm);
  // Cloud is gray however blue the sky still is behind it.
  let gray = mix(vec3f(0.93, 0.97, 1.03), vec3f(0.88, 0.96, 1.02), storm) * luma(max(light, vec3f(0.)));
  var c = gray * mix(thin, dense, thick);
  if frame.flash.w > 0.001 {
    // The bolt lights the cloud that it comes from, and thin parts most of all.
    let away = distance(at.xz, frame.flash.xz);
    c += LIGHTNING * frame.flash.w * (0.03 + 2.2 * exp(-away / 38.) + 0.30 * exp(-away / 170.)) * mix(1.25, 0.18, thick);
  }
  // The sun is behind the clouds. They hide it, and glow around where it is.
  let near = saturate(dot(d, frame.sun.xyz)) * smoothstep(-0.1, 0.05, frame.sun.y);
  c += frame.lamp_color.rgb * luma(max(light, vec3f(0.))) * (0.9 * pow(near, 10.) + 1.1 * pow(near, 90.)) * mix(1., 0.55, thick) * mix(1., 0.6, storm);
  let seen = smoothstep(0.01, 0.08, d.y) * exp(-far * 0.00022);
  let dimmed = mix(behind, sky(d), smoothstep(0.35, 0.95, there));
  return mix(dimmed, c, seen * there);
}
// Light of a lightning bolt on something.
fn flashed(p: vec3f, m: Matter, v: vec3f, level: vec2f) -> vec3f {
  if frame.flash.w < 0.002 || frame.mood.x > 0. { return vec3f(0.); }
  let way = frame.flash.xyz - p; let far = length(way); let l = way / max(far, 0.1);
  let open = smoothstep(0.45, 1., level.x);
  if open <= 0. { return vec3f(0.); }
  let power = LIGHTNING * frame.flash.w * 3.2 / (1. + pow(far / 85., 2.));
  let base = p + m.face * (0.02 + distance(p, frame.eye.xyz) * 0.001);
  var clear = vec3f(1.);
  let facing = max(dot(m.n, l), 0.) * step(0., dot(m.face, l));
  if facing > 0. {
    if HARDWARE && opt.rays > 0. { clear = ray_through(base, l, min(far, 160.), false); }
    else { clear = vec3f(select(1., 0., trace(base, l, 40).found)); }
  }
  return power * open * (m.albedo * (1. - m.metal) * (facing * clear + 0.10 * m.open) + shine(m.n, v, l, max(m.rough, 0.12), m.f0) * clear * opt.gloss);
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
  if frame.side.w > 0.98 { return cover(d, c); }
  return cover(d, clouds(d, c, pixel));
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
  var level = vec2f(1., 0.);
  if z >= 1. {
    color = select(heavens(d, at.xy), sky(d), water);
    far = 400.;
  } else {
    let m = matter_of(textureLoad(colors, c, 0), textureLoad(normals, c, 0), textureLoad(light_levels, c, 0), textureLoad(matters, c, 0));
    level = m.level;
    let v = -d;
    let nv = max(dot(m.n, v), 0.001);
    let open = m.open * m.open;
    var ambient = around(level, m.n) * open;
    if opt.bounce > 0. {
      ambient = soft_bounce(uv, m.n, far_of(z)) * mix(1., m.open, 0.4) + (lamps(level.y) * mix(0.7, 0.5, saturate(opt.tinge)) + everywhere() * 0.7) * open;
    }
    // Leaves also catch the light behind them.
    ambient += around(level, -m.n) * m.soft * 0.6 * open;
    var corner = 1.;
    if opt.contact > 0. { corner = mix(1., crease(p, m.face, at.xy), opt.contact); ambient *= corner; }

    // What glances off the surface can't light it from within.
    let back = gleam(m.f0, m.rough, nv) * min(opt.gloss, 1.);
    let kept = (1. - m.metal * min(opt.gloss, 1.)) * (1. - back);
    // Light passes through leaves, so they look for the sun inside themselves.
    var root = p;
    let moves = u32(textureLoad(normals, c, 0).a * 3. + 0.5);
    let sways = HARDWARE && opt.rays > 0. && opt.ray_shadows > 0. && (moves == 1u || moves == 2u);
    if sways { root -= gust_at(p, moves) * select(1., fract(p.y + 0.001), moves == 1u); }
    let from_ = select(root, root + frame.lamp.xyz * 0.45, m.soft > 0.3 && dot(m.face, frame.lamp.xyz) < 0.2);
    let sun = frame.lamp_color.rgb * frame.lamp.w * shadow(from_, m.face, level.x, at.xy, sways) * gathered(p + m.face * 0.05);
    let front = smoothstep(0., 0.08, dot(m.face, frame.lamp.xyz)) * m.lit;
    let facing = max(dot(m.n, frame.lamp.xyz), 0.) * front;
    color = m.albedo * kept * (ambient + sun * facing);
    if m.soft > 0. {
      let through = m.soft * (0.22 + 0.9 * pow(saturate(dot(d, frame.lamp.xyz)), 5.)) * (1. - facing);
      color += m.albedo * sqrt(m.albedo + 0.02) * sun * through;
    }
    color += small_lights(p, m, v, at.xy) + flashed(p, m, v, level);
    if opt.gloss > 0. {
      color += shine(m.n, v, frame.lamp.xyz, max(m.rough, 0.06), m.f0) * sun * front * opt.gloss;
      // Rough surfaces reflect the light around them, others an actual view.
      var seen = mix(ambient, surroundings(reflect(d, m.n), level) * corner * open,
                     1. - smoothstep(0.3, 0.8, m.rough));
      let mirror = textureLoad(mirrored, c, 0);
      if opt.reflections > 1.5 && mirror.a >= 0. { seen = mirror.rgb * mix(1., corner, m.rough); }
      color += min(seen, vec3f(20.)) * back * max(opt.gloss, 1.);
    }
    color = mix(color, m.albedo, opt.fullbright);
    // The eye is used to the dark in the Nether and End, so light looks brighter.
    let used = select(1., 0.4, frame.mood.x > 0.);
    color += m.albedo * m.glow * used * opt.glow * mix(1., 0.1, opt.fullbright);
  }
  if water {
    // Water takes red light away first.
    let depth_of = min(far, 60.) * frame.fluid.w;
    let deep = frame.fluid.rgb * (sky_around(vec3f(0., 1., 0.)) * glow(light_at(frame.eye.xyz).x) + 0.02);
    color = mix(deep, color, exp(-depth_of * vec3f(1.6, 0.8, 0.6)));
  } else if z < 1. && opt.fog > 0. {
    let amount = 1. - exp(-pow(far * haze() * opt.fog, 2.));
    // Caves close by stay dark. Far away, what is in between is open air.
    let bright = select(max(smoothstep(0., 0.6, level.x), smoothstep(48., 128., far)), 1., frame.mood.x > 0.);
    color = mix(color, sky(normalize(vec3f(d.x, max(d.y, 0.04), d.z))) * bright, amount);
  }
  if opt.shafts > 0. {
    let a = textureSampleLevel(air, soft, uv, 0.);
    color = color * a.a + a.rgb;
  }
  // Mobs and other things the game draws may be elsewhere in the next frame.
  let stays = z >= 1. || textureLoad(normals, c, 0).a < 0.9;
  return vec4f(min(max(color, vec3f(0.)), vec3f(500.)), select(THING, select(1., SHADED, stays && z < 1. && darkened(p, normalize(textureLoad(normals, c, 0).xyz * 2. - 1.))), stays));
}
