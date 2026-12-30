// What a look draws its own way: the colors of the sky, the air, lamps and water,
// the shape of clouds, and how light becomes a picture. Every pass can use these.
const LIGHTNING = vec3f(0.62, 0.70, 1.05);
// The clear sky. Cheap enough to use for every reflected and bounced ray.
fn sky(d: vec3f) -> vec3f {
  // Neither place has a sun. This is the color of the air there.
  if frame.mood.x == 1. { return vec3f(0.055, 0.009, 0.006); }
  if frame.mood.x == 2. { return vec3f(0.010, 0.008, 0.014); }
  let s = frame.sun.xyz;
  let day = frame.sun.w;
  let edge = 1. - saturate(d.y);
  let dusk = exp(-pow((s.y - 0.02) * 6., 2.));
  let near = saturate(dot(d, s) * 0.5 + 0.5);
  var c = mix(vec3f(0.09, 0.22, 0.6), vec3f(0.42, 0.62, 0.95), pow(edge, 4.)) * 1.15 * day;
  c = mix(c, vec3f(1.35, 0.5, 0.16) * (0.15 + 0.85 * pow(near, 3.)), dusk * pow(edge, 4.) * 0.85);
  c += frame.lamp_color.rgb * pow(near, 48.) * 0.5 * day;
  c += vec3f(0.006, 0.0095, 0.021) * (0.5 + 0.8 * pow(edge, 2.)) * opt.night * (1. - day);
  // Rain clouds let half of the light through, and those of a storm far less.
  let storm = frame.more.w;
  c = mix(c, mix(vec3f(0.90, 0.96, 1.03), vec3f(0.88, 0.96, 1.02), storm) * luma(c) * mix(0.42, 0.15, storm), frame.side.w * 0.95);
  // Under a closed cover the horizon is no brighter than the rest.
  c *= mix(1., mix(0.55, 1., smoothstep(0., 0.35, abs(d.y))), frame.side.w);
  if frame.flash.w > 0.001 {
    let near_ = saturate(dot(d, normalize(frame.flash.xyz - frame.eye.xyz)) * 0.5 + 0.5);
    c += LIGHTNING * frame.flash.w * (0.02 + 0.09 * pow(near_, 8.));
  }
  return c * (1. + 0.55 * min(d.y, 0.)) * opt.skylight;
}
// How quickly the distance fades into the sky.
fn haze() -> f32 { return array(0.0085, 0.016, 0.007)[i32(frame.mood.x)] * (1. + 0.75 * frame.side.w + 0.35 * frame.more.w) * clearer(); }
// How much of a point the air in front of it hides.
fn fogged(d: vec3f, far: f32) -> f32 { return 1. - exp(-pow(far * haze() * opt.fog, 2.)); }
// Light that is everywhere: the glow of the Nether and End, and night vision.
fn everywhere() -> vec3f {
  var c = vec3f(0.4, 0.42, 0.5) * frame.mood.z;
  if frame.mood.x == 1. { c += vec3f(0.050, 0.026, 0.020); }
  if frame.mood.x == 2. { c += vec3f(0.018, 0.016, 0.026); }
  return c;
}
// Light of torches and the like, by the level the game gives it.
fn lamps(level: f32) -> vec3f { return vec3f(1., 0.58, 0.27) * 1.6 * glow(level) * opt.lamps + 0.0015; }
// Color that deep water has, and how quickly it takes red, green and blue away.
const DEEP = vec3f(0.018, 0.105, 0.165);
const FADES = vec3f(0.75, 0.38, 0.27);
const MIRROR = 0.09; // How much water reflects from straight above. Real water: 0.02.
// What the game's own water looks like, and how much of the sky it shows.
fn pool(c: vec3f) -> vec3f { return c; }
const SHEEN = 0.;
fn filmic(x: vec3f) -> vec3f { // rolls bright light off gently, with deeper darks
  return saturate(x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14));
}
fn natural(x: vec3f) -> vec3f {
  let peak = max(x.r, max(x.g, x.b));
  let kept = x / max(peak, 1e-4);
  // Very bright light shifts toward yellow and white, as with a real flame.
  return mix(kept * roll(vec3f(peak)), roll(x), smoothstep(0.8, 3.5, peak));
}
fn roll(x: vec3f) -> vec3f { return select(1. - 0.3 * exp(-(x - 0.7) / 0.3), x, x < vec3f(0.7)); }
// From light to the colors of a screen.
fn develop(c: vec3f, uv: vec2f) -> vec3f {
  var color = c;
  if opt.tone > 1.5 { color = filmic(color * 0.85); } else if opt.tone > 0.5 { color = natural(color); }
  return pow(saturate(color), vec3f(1. / 2.2));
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
  let low = 192. - frame.origin.y; let tall = 34.;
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
// The sky with everything in it: clouds, sun, moon and stars.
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
  // Rain clouds that have closed hide these.
  if frame.side.w > 0.98 { return c; }
  return clouds(d, c, pixel);
}
