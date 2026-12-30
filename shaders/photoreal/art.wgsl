// Photoreal: how a camera would see it. Nothing here glows or is colored for effect.
const LIGHTNING = vec3f(0.66, 0.74, 1.0);
// Sunlight scattered once by air and by haze, with the thickness of the air
// along both ways worked out instead of walked.
const AIR = vec3f(0.0464, 0.108, 0.265);   // straight up: red, green, blue
const DUST = 0.045;
const OZONE = vec3f(0.017, 0.032, 0.0015); // keeps the sky blue once the sun is down
fn mass(up: f32) -> f32 { return 1. / (max(up, 0.) + 0.15 * pow(max(up, 0.) * 57.3 + 3.885, -1.253)); }
fn sky(d: vec3f) -> vec3f {
  if frame.mood.x == 1. { return vec3f(0.050, 0.010, 0.005); }
  if frame.mood.x == 2. { return vec3f(0.009, 0.008, 0.012); }
  let s = frame.sun.xyz; let day = frame.sun.w;
  let up = max(d.y, 0.);
  let mu = dot(d, s);
  let long = min(mass(up), 30.);
  // Below the horizon, only higher air still sees the sun.
  let way = min(mass(max(s.y, 0.)), 36.);
  let sunk = smoothstep(-0.16, 0.02, s.y);
  let seen = exp(-(AIR + DUST * 1.1 + OZONE) * way * 0.72);
  let thick = (AIR + DUST) * long;
  let g = 0.76;
  let mie = 0.119 * (1. - g * g) * (1. + mu * mu) / ((2. + g * g) * pow(max(1. + g * g - 2. * g * mu, 1e-3), 1.5));
  let ray = 0.0597 * (1. + mu * mu);
  // Light that is scattered again fills in what the first pass takes away.
  let lost = 1. - exp(-thick);
  var c = (AIR * ray + DUST * mie) / (AIR + DUST) * lost * mix(seen, vec3f(luma(seen)), 0.25) * 19.;
  c += (AIR / (AIR + DUST)) * lost * seen * 0.30;
  c *= sunk;
  let blue = smoothstep(-0.22, -0.02, s.y) * (1. - smoothstep(0., 0.2, s.y));
  c += vec3f(0.012, 0.026, 0.068) * blue * (0.4 + 0.6 * saturate(dot(normalize(d.xz + 1e-4), normalize(s.xz + 1e-4)) * 0.5 + 0.5));
  c += vec3f(0.0052, 0.0074, 0.0125) * (0.45 + 0.7 * pow(1. - up, 3.)) * opt.night * (1. - day);
  let storm = frame.more.w;
  c = mix(c, mix(vec3f(0.92, 0.97, 1.03), vec3f(0.90, 0.96, 1.01), storm) * luma(c) * mix(0.42, 0.14, storm), frame.side.w * 0.96);
  c *= mix(1., mix(0.55, 1., smoothstep(0., 0.35, abs(d.y))), frame.side.w);
  if frame.flash.w > 0.001 {
    let there = saturate(dot(d, normalize(frame.flash.xyz - frame.eye.xyz)) * 0.5 + 0.5);
    c += LIGHTNING * frame.flash.w * (0.02 + 0.09 * pow(there, 8.));
  }
  return c * (1. + 0.55 * min(d.y, 0.)) * opt.skylight;
}
fn haze() -> f32 { return array(0.0068, 0.015, 0.006)[i32(frame.mood.x)] * (1. + 0.9 * frame.side.w + 0.4 * frame.more.w) * clearer(); }
// How much of a point the air in front of it hides.
fn fogged(d: vec3f, far: f32) -> f32 { return 1. - exp(-pow(far * haze() * opt.fog, 2.)); }
fn everywhere() -> vec3f {
  var c = vec3f(0.42, 0.43, 0.46) * frame.mood.z;
  if frame.mood.x == 1. { c += vec3f(0.046, 0.022, 0.014); }
  if frame.mood.x == 2. { c += vec3f(0.016, 0.015, 0.021); }
  return c;
}
// Open flames burn at about 1900 kelvin, and so does what they light.
fn lamps(level: f32) -> vec3f { return vec3f(1., 0.51, 0.17) * 1.55 * glow(level) * opt.lamps + 0.0008; }
const DEEP = vec3f(0.012, 0.042, 0.044);
const FADES = vec3f(0.62, 0.270, 0.240);
const MIRROR = 0.02;
fn pool(c: vec3f) -> vec3f { return c; }
const SHEEN = 0.;
// A film-like curve after Troy Sobotka's AgX, in Benjamin Wrensch's short form:
// very bright colors turn white the way they do in a camera.
fn develop(c: vec3f, uv: vec2f) -> vec3f {
  let into = mat3x3f(0.842479062253094, 0.0423282422610123, 0.0423756549057051,
                     0.0784335999999992, 0.878468636469772, 0.0784336,
                     0.0792237451477643, 0.0791661274605434, 0.879142973793104);
  let back = mat3x3f(1.19687900512017, -0.0528968517574562, -0.0529716355144438,
                     -0.0980208811401368, 1.15190312990417, -0.0980434501171241,
                     -0.0990297440797205, -0.0989611768448433, 1.15107367264116);
  var x = into * max(c * 2.3, vec3f(1e-10));
  x = saturate((log2(max(x, vec3f(1e-10))) + 12.47393) / (4.026069 + 12.47393));
  let x2 = x * x; let x4 = x2 * x2;
  x = 15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x - 0.00232;
  // A little of the contrast that a photograph gets when it is developed.
  x = pow(max(x, vec3f(0.)), vec3f(1.38));
  x = mix(vec3f(luma(x)), x, 1.32);
  return saturate(back * x);
}
fn cloud_field(p: vec3f, detail: i32) -> f32 {
  let q = (p + frame.origin.xyz) * vec3f(0.0095, 0.021, 0.0095) + vec3f(frame.up.w * 0.009, 0., 0.);
  let f = noise(q) * 0.52 + noise(q * 2.3 + 7.) * 0.26;
  if detail > 0 { return f + noise(q * 5.3 + 3.) * 0.13 + noise(q * 12.7 + 11.) * 0.06 + noise(q * 29. + 5.) * 0.03; }
  return f + 0.11;
}
fn cloud(p: vec3f, detail: i32) -> f32 {
  return saturate((cloud_field(p, detail) - (0.84 - 0.5 * opt.cover - 0.35 * frame.side.w)) * 4.5);
}
fn clouds(d: vec3f, behind: vec3f, pixel: vec2f) -> vec3f {
  if opt.clouds == 0. || abs(d.y) < 0.01 { return behind; }
  let low = 192. - frame.origin.y; let tall = 58.;
  let a = (low - frame.eye.y) / d.y; let b = (low + tall - frame.eye.y) / d.y;
  let t0 = max(min(a, b), 0.);
  let t1 = max(a, b);
  if t0 > 2200. || t1 <= t0 { return behind; }
  let fade = smoothstep(2000., 500., t0) * smoothstep(0.015, 0.10, abs(d.y));
  let sun = frame.lamp_color.rgb * frame.lamp.w;
  let base = sky_around(vec3f(0., 1., 0.));
  let mu = dot(d, frame.lamp.xyz);
  if opt.clouds < 1.5 {
    if a < 0. { return behind; }
    let m = cloud(frame.eye.xyz + d * a, 1);
    return mix(behind, base * 0.9 + sun * 0.22, saturate(m) * 0.9 * fade);
  }
  // Droplets throw most light forward, which gives clouds in front of the sun
  // their bright rim, and a little of it back.
  let ahead = 0.51 / pow(max(1.49 - 1.4 * mu, 0.02), 1.5);
  let phase = min(mix(0.75, ahead, 0.35), 3.2);
  let steps = 40;
  let stride = min((t1 - t0) / f32(steps), 11.);
  var t = t0 + stride * random(pixel, 7u).x;
  var left = 1.; var sum = vec3f(0.);
  for (var i = 0; i < steps && left > 0.02; i++) {
    let p = frame.eye.xyz + d * t;
    let h = saturate((p.y - low) / tall);
    let m = cloud(p, 1) * smoothstep(0., 0.10, h) * smoothstep(1., 0.35, h);
    if m > 0.01 {
      var deep = 0.;
      for (var k = 1; k <= 4; k++) { deep += cloud(p + frame.lamp.xyz * f32(k * k) * 3., 0) * f32(k) * 0.55; }
      // Light that bounces between droplets gets further than the direct way.
      let bright = (exp(-deep * 1.1) + 0.32 * exp(-deep * 0.28)) * phase * 0.62;
      let part = exp(-m * stride * 0.095);
      sum += (sun * bright + base * (0.26 + 0.46 * h)) * left * (1. - part);
      left *= part;
    }
    t += stride;
  }
  return mix(behind, behind * left + sum, fade);
}
fn heavens(d: vec3f, pixel: vec2f) -> vec3f {
  if frame.mood.x == 1. { return sky(d) * (0.7 + 0.6 * noise(d * 5. + vec3f(0., frame.eye.w * 0.015, 0.))); }
  if frame.mood.x == 2. {
    let q = d * 170.;
    let star = smoothstep(0.996, 1., point_noise(floor(q))) * smoothstep(0.35, 0.05, length(fract(q) - 0.5));
    return sky(d) + vec3f(0.020, 0.017, 0.028) * noise(d * 4. + 9.) * noise(d * 13.) + vec3f(0.33, 0.32, 0.36) * star;
  }
  var c = sky(d);
  let toward = dot(d, frame.sun.xyz);
  let up = smoothstep(-0.02, 0.01, d.y) * (1. - frame.side.w);
  // Sun and moon are twice their real width, which is still a quarter of Minecraft's.
  // The edge of the sun is darker than its middle.
  let off = sqrt(max(1. - toward, 0.) / 0.00004);
  c += frame.lamp_color.rgb * 260. * smoothstep(1.03, 0.97, off) * (0.45 + 0.55 * sqrt(max(1. - off * off, 0.))) * up * step(-0.05, frame.sun.y) * opt.sunlight;
  let moon = smoothstep(0.999955, 0.99996, -toward) * up;
  c += vec3f(0.92, 0.93, 0.95) * moon * (0.35 + 0.9 * noise(d * 330.) * (0.6 + 0.4 * noise(d * 900.))) * (1. - frame.sun.w * 0.75);
  let dark = pow(1. - frame.sun.w, 4.) * (1. - frame.side.w);
  if dark > 0.01 && d.y > 0. && moon < 0.01 {
    let axis = vec3f(0., 0., 1.);
    let east = vec3f(frame.sun.x, frame.sun.y, 0.);
    let turned = vec3f(dot(d, east), dot(d, cross(axis, east)), d.z);
    let q = turned * 260.;
    let r = point_noise(floor(q));
    let f = length(fract(q) - 0.5);
    // Few stars are bright and many are faint. Thick air near the horizon dims them.
    let power = pow(smoothstep(0.985, 1., r), 5.);
    let air = exp(-0.22 * min(mass(d.y), 20.));
    c += (power * 1.7 + 0.035 * step(0.985, r)) * smoothstep(0.42, 0.05, f) * dark * air
       * mix(vec3f(1., 0.86, 0.72), vec3f(0.80, 0.89, 1.), fract(r * 9173.));
    let river = exp(-pow(dot(turned, normalize(vec3f(0.35, 0.2, 0.9))) * 4.2, 2.));
    c += vec3f(0.0060, 0.0058, 0.0062) * river * (0.3 + 1.2 * noise(turned * 6.) * noise(turned * 15. + 4.)) * dark * air;
  }
  if frame.side.w > 0.98 { return c; }
  return clouds(d, c, pixel);
}
