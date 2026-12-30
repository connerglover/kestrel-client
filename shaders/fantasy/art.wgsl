// Fantasy: a painting of Minecraft. Mood and color come before how light behaves.
const LIGHTNING = vec3f(0.78, 0.60, 1.20);
// Moves a color away from gray, by how strong the player wants the colors.
fn vivid(c: vec3f, much: f32) -> vec3f { return max(mix(vec3f(luma(c)), c, 1. + much * opt.wonder), vec3f(0.)); }
fn dusk() -> f32 { return exp(-pow((frame.sun.y - 0.04) * 4.2, 2.)); }
fn sky(d: vec3f) -> vec3f {
  if frame.mood.x == 1. {
    // Embers below, wine-red smoke above.
    return vivid(mix(vec3f(0.105, 0.022, 0.006), vec3f(0.040, 0.005, 0.016), smoothstep(-0.4, 0.5, d.y)), 0.5);
  }
  if frame.mood.x == 2. {
    return vivid(mix(vec3f(0.010, 0.026, 0.036), vec3f(0.024, 0.008, 0.040), smoothstep(-0.3, 0.6, d.y)), 0.5);
  }
  let s = frame.sun.xyz; let day = frame.sun.w; let late = dusk();
  let h = saturate(d.y); let edge = 1. - h;
  let near = saturate(dot(d, s) * 0.5 + 0.5);
  // Day: cobalt, then turquoise, then a warm cream where sky and land meet.
  var c = mix(vec3f(0.035, 0.15, 0.62), vec3f(0.12, 0.56, 0.92), pow(edge, 2.2));
  c = mix(c, vec3f(0.98, 0.83, 0.62), pow(edge, 7.) * 0.75) * 1.12 * day;
  // Evening: violet above, then rose, then gold around the sun.
  var warm = mix(vec3f(0.10, 0.055, 0.34), vec3f(0.85, 0.20, 0.38), smoothstep(0.2, 0.85, edge));
  warm = mix(warm, vec3f(1.75, 0.66, 0.15), pow(edge, 5.) * (0.25 + 0.75 * near));
  c = mix(c, warm * (0.45 + 0.75 * pow(near, 2.)), late * 0.92);
  c += frame.lamp_color.rgb * (pow(near, 40.) * 0.6 + pow(near, 7.) * 0.10) * max(day, late * 0.5);
  // Night is deep blue and teal, never black.
  c += mix(vec3f(0.0075, 0.0095, 0.034), vec3f(0.006, 0.030, 0.040), pow(edge, 2.5)) * opt.night * (1. - day);
  let storm = frame.more.w;
  c = mix(c, mix(vec3f(0.86, 0.95, 1.10), vec3f(0.92, 0.90, 1.14), storm) * luma(c) * mix(0.48, 0.18, storm), frame.side.w * 0.9);
  c *= mix(1., mix(0.55, 1., smoothstep(0., 0.35, abs(d.y))), frame.side.w);
  if frame.flash.w > 0.001 {
    let there = saturate(dot(d, normalize(frame.flash.xyz - frame.eye.xyz)) * 0.5 + 0.5);
    c += LIGHTNING * frame.flash.w * (0.02 + 0.09 * pow(there, 8.));
  }
  return vivid(c, 0.25) * (1. + 0.45 * min(d.y, 0.)) * opt.skylight;
}
fn haze() -> f32 { return array(0.0082 * (1. - 0.3 * dusk()), 0.016, 0.0085)[i32(frame.mood.x)] * (1. + 0.75 * frame.side.w + 0.35 * frame.more.w) * clearer(); }
// Mist lies in valleys and over water, most of all when the sun is low.
fn fogged(d: vec3f, far: f32) -> f32 {
  let depth = pow(far * haze() * opt.fog, 2.);
  if frame.mood.x > 0. { return 1. - exp(-depth); }
  let thick = 0.0045 * opt.mist * (0.45 + 0.55 * dusk() + 0.5 * (1. - frame.sun.w)) * exp(-clamp(frame.eye.y + frame.origin.y - SEA - 1., -8., 120.) / 11.);
  let rise = clamp(far * d.y / 11., -12., 40.);
  let through = select((1. - exp(-rise)) / rise, 1., abs(rise) < 0.001);
  return 1. - exp(-depth - min(thick * far * through, 1.6));
}
fn everywhere() -> vec3f {
  var c = vec3f(0.4, 0.42, 0.5) * frame.mood.z;
  if frame.mood.x == 1. { c += vec3f(0.070, 0.026, 0.024); }
  if frame.mood.x == 2. { c += vec3f(0.020, 0.018, 0.038); }
  // Shadows are blue rather than dark.
  if frame.mood.x == 0. { c += vec3f(0.0016, 0.0018, 0.0042) * opt.wonder; }
  return c;
}
fn lamps(level: f32) -> vec3f {
  // Amber close to the flame, rose where it ends.
  let g = glow(level);
  return mix(vec3f(1.15, 0.34, 0.20), vec3f(1.12, 0.60, 0.20), smoothstep(0.05, 0.6, g)) * 1.75 * g * opt.lamps + 0.0015;
}
const DEEP = vec3f(0.006, 0.062, 0.078);
// Minecraft's own water in painted turquoise. It takes on the color of the sky.
fn pool(c: vec3f) -> vec3f { return vec3f(0.008, 0.13, 0.25) * (0.35 + 6. * luma(c)); }
const SHEEN = 0.9;
const MIRROR = 0.16;
const FADES = vec3f(0.30, 0.070, 0.055);
// Paint: soft shoulders, violet in the shadows and gold in the light.
fn develop(c: vec3f, uv: vec2f) -> vec3f {
  let x = max(c, vec3f(0.)) * 1.06;
  let peak = max(x.r, max(x.g, x.b));
  let kept = x / max(peak, 1e-4);
  let soft = 1. - exp(-peak * 1.28);
  var color = mix(kept * soft, 1. - exp(-x * 1.28), smoothstep(0.7, 4., peak) * 0.8 + 0.2);
  color = pow(saturate(color), vec3f(1. / 2.2));
  let l = luma(color);
  let tone = mix(vec3f(-0.004, -0.012, 0.030), vec3f(0.026, 0.008, -0.026), smoothstep(0.12, 0.75, l));
  color += tone * opt.wonder * smoothstep(0., 0.10, l);
  // Mid tones carry the most color.
  let much = 1. + 0.20 * opt.wonder * smoothstep(0., 0.35, l) * smoothstep(1., 0.6, l);
  return saturate(mix(vec3f(luma(color)), color, much));
}
// Big heaps of cloud with clear sky in between.
fn cloud_field(p: vec3f, detail: i32) -> f32 {
  let q = (p + frame.origin.xyz) * vec3f(0.0085, 0.017, 0.0085) + vec3f(frame.up.w * 0.008, 0., 0.);
  let f = noise(q) * 0.60 + noise(q * 2.4 + 7.) * 0.25;
  if detail > 0 { return f + (1. - abs(noise(q * 6.1 + 3.) * 2. - 1.)) * 0.15; }
  return f + 0.075;
}
fn cloud(p: vec3f, detail: i32) -> f32 {
  return saturate((cloud_field(p, detail) - (0.84 - 0.5 * opt.cover - 0.35 * frame.side.w)) * 6.);
}
fn clouds(d: vec3f, behind: vec3f, pixel: vec2f) -> vec3f {
  if opt.clouds == 0. || abs(d.y) < 0.01 { return behind; }
  let low = 185. - frame.origin.y; let tall = 72.;
  let a = (low - frame.eye.y) / d.y; let b = (low + tall - frame.eye.y) / d.y;
  let t0 = max(min(a, b), 0.);
  let t1 = max(a, b);
  if t0 > 1900. || t1 <= t0 { return behind; }
  let fade = smoothstep(1700., 450., t0) * smoothstep(0.015, 0.10, abs(d.y));
  let sun = frame.lamp_color.rgb * frame.lamp.w; let late = dusk();
  let base = sky_around(vec3f(0., 1., 0.));
  let toward = pow(saturate(dot(d, frame.lamp.xyz)), 6.);
  // Lit sides are cream or peach, the others lavender.
  let lit = sun * mix(vec3f(1.04, 0.98, 0.86), vec3f(1.25, 0.72, 0.62), late);
  let dim = luma(base) * mix(vec3f(0.86, 0.90, 1.30), vec3f(1.05, 0.72, 1.35), late);
  if opt.clouds < 1.5 {
    if a < 0. { return behind; }
    let p = frame.eye.xyz + d * (a + 14. / max(d.y, 0.05));
    let m = cloud(p, 1);
    let shade = cloud(p + frame.lamp.xyz * 22., 0);
    return mix(behind, dim * 0.8 + lit * mix(0.34, 0.12, shade), saturate(m) * 0.92 * fade);
  }
  let steps = 26;
  let stride = min((t1 - t0) / f32(steps), 16.);
  var t = t0 + stride * random(pixel, 7u).x;
  var left = 1.; var sum = vec3f(0.);
  for (var i = 0; i < steps && left > 0.03; i++) {
    let p = frame.eye.xyz + d * t;
    let h = saturate((p.y - low) / tall);
    let m = cloud(p, 1) * smoothstep(0., 0.08, h) * smoothstep(1., 0.35, h);
    if m > 0.01 {
      let shade = cloud(p + frame.lamp.xyz * 9., 0) + cloud(p + frame.lamp.xyz * 24., 0);
      let bright = exp(-shade * 1.05) * (0.42 + 1.1 * toward) + 0.06;
      let part = exp(-m * stride * 0.10);
      sum += (lit * bright + dim * (0.38 + 0.45 * h)) * left * (1. - part);
      left *= part;
    }
    t += stride;
  }
  return mix(behind, behind * left + sum, fade);
}
// Curtains of light far above.
fn aurora(d: vec3f) -> vec3f {
  var sum = vec3f(0.);
  let t = frame.eye.w * 0.02;
  for (var i = 0; i < 7; i++) {
    let h = f32(i) / 6.;
    let q = d.xz / (d.y + 0.12) * (1.4 + 0.55 * h);
    let bend = vec2f(noise(vec3f(q * 0.7, t)), noise(vec3f(q * 0.7 + 31., t))) * 2.2;
    let band = pow(1. - abs(noise(vec3f(q * 0.55 + bend, t * 0.6)) * 2. - 1.), 7.);
    let rays = 0.55 + 0.45 * noise(vec3f((q + bend) * 7., t * 5.));
    sum += mix(vec3f(0.05, 1.0, 0.52), vec3f(0.55, 0.16, 1.0), h) * band * rays * (1. - 0.6 * h);
  }
  return sum * 0.030 * smoothstep(0.05, 0.35, d.y);
}
fn starfield(q: vec3f, size: f32) -> vec3f {
  let r = point_noise(floor(q));
  let f = length(fract(q) - 0.5);
  let shine_ = 0.7 + 0.3 * sin(frame.eye.w * (1. + 3. * fract(r * 311.)) + r * 900.);
  return smoothstep(size, 1., r) * (smoothstep(0.45, 0.05, f) + 0.25 * smoothstep(0.5, 0.2, f)) * shine_
       * mix(vec3f(1., 0.76, 0.62), vec3f(0.62, 0.84, 1.), fract(r * 9173.));
}
fn heavens(d: vec3f, pixel: vec2f) -> vec3f {
  if frame.mood.x == 1. {
    let smoke = noise(d * 3. + vec3f(0., frame.eye.w * 0.02, 0.)) * noise(d * 9. + 5.);
    return sky(d) + vec3f(0.14, 0.030, 0.008) * smoke * smoothstep(0.6, -0.3, d.y);
  }
  if frame.mood.x == 2. {
    let bend = vec3f(noise(d * 2.), noise(d * 2. + 17.), noise(d * 2. + 41.));
    let gas = pow(noise(d * 3. + bend * 2.5 + frame.eye.w * 0.004), 2.) * noise(d * 11. + bend * 3.);
    let tint = mix(vec3f(0.34, 0.07, 0.42), vec3f(0.05, 0.30, 0.36), smoothstep(0.35, 0.65, noise(d * 1.6 + 60.)));
    return sky(d) + tint * gas * 0.8 * (0.5 + 0.5 * opt.wonder) + starfield(d * 130., 0.992) * 0.9 * opt.stars;
  }
  var c = sky(d);
  let toward = dot(d, frame.sun.xyz);
  let up = smoothstep(-0.02, 0.03, d.y) * (1. - frame.side.w);
  // Sun and moon are as big as in a picture book, with a ring of light.
  let day = up * step(-0.05, frame.sun.y);
  c += frame.lamp_color.rgb * (34. * smoothstep(0.9975, 0.9981, toward) + 0.9 * smoothstep(0.985, 0.9975, toward)) * day * opt.sunlight;
  let night = 1. - frame.sun.w;
  let moon = smoothstep(0.9966, 0.9973, -toward) * up;
  c += (vec3f(0.86, 0.90, 1.05) * moon * (0.55 + 0.7 * noise(d * 42.)) + vec3f(0.035, 0.055, 0.10) * smoothstep(0.93, 0.9966, -toward) * up) * (0.15 + 0.85 * night);
  let dark = pow(night, 3.) * (1. - frame.side.w);
  if dark > 0.01 && d.y > 0. && moon < 0.01 {
    let axis = vec3f(0., 0., 1.);
    let east = vec3f(frame.sun.x, frame.sun.y, 0.);
    let turned = vec3f(dot(d, east), dot(d, cross(axis, east)), d.z);
    let low = smoothstep(0., 0.22, d.y) * dark;
    let river = exp(-pow(dot(turned, normalize(vec3f(0.35, 0.2, 0.9))) * 3.4, 2.));
    let dust = noise(turned * 5.) * noise(turned * 14. + 8.);
    c += (starfield(turned * 135., 0.9945) * 1.6 + starfield(turned * 260., 0.990 - 0.02 * river) * 0.45) * low * opt.stars;
    c += mix(vec3f(0.030, 0.020, 0.075), vec3f(0.060, 0.030, 0.050), dust) * river * (0.35 + 1.6 * dust) * low * opt.stars;
    if opt.aurora > 0. { c += aurora(d) * dark * opt.aurora; }
  }
  if frame.side.w > 0.98 { return c; }
  return clouds(d, c, pixel);
}
