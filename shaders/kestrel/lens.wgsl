// From the lit scene to the picture on screen.
@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var last: texture_2d<f32>;
@group(1) @binding(2) var depth: texture_depth_2d;
// With the nearest glass in them, now and in the last frame.
@group(1) @binding(3) var front: texture_depth_2d;
@group(1) @binding(4) var old_front: texture_depth_2d;

// A blinded player only sees what is close.
fn shown(c: vec2i) -> vec3f {
  let seen = textureLoad(scene, c, 0).rgb;
  if frame.mood.y <= 0. { return seen; }
  return seen * sight(far_of(textureLoad(depth, c, 0)));
}
// Combine this frame with the ones before it, which smooths edges and noise.
@fragment fn settle(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let c = vec2i(at.xy); let limit = vec2i(frame.size.xy) - 1;
  let now = shown(c);
  // The last number is above 0.5 for the world. What it has above 1 is how much
  // a pixel keeps flickering, and 1 more if it was getting brighter.
  if frame.info.y < 0.5 || opt.smoothing < 1.5 { return vec4f(now, 1.); }
  var thing = false; var shaded = false; var solid_ = false; var near_ = 1.;
  var low = now; var high = now; var mean = vec3f(0.); var square = vec3f(0.);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
    let q = clamp(c + vec2i(x, y), vec2i(0), limit);
    let s = calm(shown(q));
    let kind = textureLoad(scene, q, 0).a;
    thing = thing || (kind > 0.6 && kind < 0.9);
    shaded = shaded || (kind > 0.6 && kind < 0.7);
    solid_ = solid_ || (kind >= 0.7 && kind < 0.9);
    mean += s; square += s * s;
    near_ = min(near_, textureLoad(front, q, 0));
  } }
  mean /= 9.;
  let spread = sqrt(max(square / 9. - mean * mean, vec3f(0.)));
  low = mean - spread * 1.4; high = mean + spread * 1.4;
  let uv = at.xy * frame.size.zw;
  // Glass moves with its own distance, not with what is behind it.
  let old = to_uv(frame.before * vec4f(place(uv, near_), 1.));
  if any(old < vec2f(0.)) || any(old > vec2f(1.)) { return vec4f(now, 1.); }
  // Something in front hid this until now, so the last frame shows that instead.
  let far = (frame.before * vec4f(place(uv, near_), 1.)).w * 0.93 - 0.05;
  let there = vec2i(old * frame.size.xy);
  var hid = 0;
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
    hid += select(0, 1, far_of(textureLoad(old_front, clamp(there + vec2i(x, y), vec2i(0), limit), 0)) < far);
  } }
  // Thin things come and go by themselves while nothing moves.
  let enough = select(9, 3, length((old - uv) * frame.size.xy) > 0.5);
  if hid >= enough { return vec4f(wake(mix(calm(now), mean, 0.5)), 1.); }
  let moved = length((old - uv) * frame.size.xy);
  // Thin lines fall between the pixels in some frames and not in others. What
  // comes and goes like that keeps its average, instead of following each frame.
  let was = sharp_sample(old);
  let kept_ = max(textureLoad(last, vec2i(old * frame.size.xy), 0).a - 1., 0.);
  let rose = kept_ >= 1.;
  // A mob changes a pixel by moving. Its old place must not stay in the picture.
  let restless = select(kept_ - select(0., 1., rose), 0., thing);
  let room = max(restless - 0.03, 0.) * 3. * (1. - smoothstep(4., 40., moved));
  let kept = clamp(was, low - room, high + room);
  // Only a change that turns around is flicker. Others are news, such as a lamp
  // that goes out, and must not leave a ghost.
  let change = luma(calm(now)) - luma(was);
  let rises = select(rose, change > 0., abs(change) > 0.004);
  var quick = 0.28;
  if shaded && !solid_ {
    // Where a shadow came or went, all of the pixels around change alike. The
    // pattern of the ground alone only changes single ones.
    var before = vec3f(0.);
    for (var i = 0; i < 4; i++) {
      let o = (vec2f(f32(i & 1), f32(i >> 1)) * 2. - 1.) * frame.size.zw;
      before += calm(textureSampleLevel(last, soft, old + o, 0.).rgb) * 0.25;
    }
    let news = abs(luma(mean) - luma(before)) / max(max(luma(mean), luma(before)), 0.01);
    quick = mix(0.09, 0.55, smoothstep(0.05, 0.22, news));
  }
  var next = restless * 0.94;
  if rises != rose && !thing { next = mix(restless, min(abs(change), 0.4), 0.16); }
  return vec4f(wake(mix(kept, calm(now), select(mix(0.07, 0.2, saturate(moved / 24.)), quick, thing))), 1. + min(next, 0.9) + select(0., 1., rises));
}
// Very bright pixels would otherwise win every average.
fn calm(c: vec3f) -> vec3f { return c / (1. + luma(c)); }
fn wake(c: vec3f) -> vec3f { return c / max(1. - luma(c), 0.002); }
// A Catmull-Rom filter in five reads, of calm colors. It overshoots beside
// bright things, which would leave black rims around the sun and flames.
fn sharp_sample(uv: vec2f) -> vec3f {
  let p = uv * frame.size.xy; let mid = floor(p - 0.5) + 0.5; let f = p - mid;
  let w0 = f * (-0.5 + f * (1. - 0.5 * f)); let w1 = 1. + f * f * (-2.5 + 1.5 * f);
  let w2 = f * (0.5 + f * (2. - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
  let w = w1 + w2; let a = (mid - 1.) * frame.size.zw; let b = (mid + w2 / w) * frame.size.zw; let e = (mid + 2.) * frame.size.zw;
  let c = calm(textureSampleLevel(last, soft, b, 0.).rgb);
  let n = calm(textureSampleLevel(last, soft, vec2f(b.x, a.y), 0.).rgb);
  let s = calm(textureSampleLevel(last, soft, vec2f(b.x, e.y), 0.).rgb);
  let l = calm(textureSampleLevel(last, soft, vec2f(a.x, b.y), 0.).rgb);
  let r = calm(textureSampleLevel(last, soft, vec2f(e.x, b.y), 0.).rgb);
  let sum = c * w.x * w.y + n * w.x * w0.y + s * w.x * w3.y + l * w0.x * w.y + r * w3.x * w.y;
  let whole = w.x * w0.y + w0.x * w.y + w.x * w.y + w3.x * w.y + w.x * w3.y;
  return clamp(sum / whole, min(c, min(min(n, s), min(l, r))), max(c, max(max(n, s), max(l, r))));
}

// Average brightness, followed slowly like an eye would.
@fragment fn meter() -> @location(0) vec4f {
  var sum = 0.;
  for (var y = 0; y < 12; y++) { for (var x = 0; x < 20; x++) {
    let uv = (vec2f(f32(x), f32(y)) + 0.5) / vec2f(20., 12.);
    sum += log2(max(luma(textureSampleLevel(scene, soft, uv, 0.).rgb), 0.002));
  } }
  let now = sum / 240.;
  let old = textureLoad(last, vec2i(0), 0).r;
  let speed = 1. - exp(-frame.origin.w * 1.6);
  return vec4f(select(now, mix(old, now, speed), frame.info.y > 0.5), 0., 0., 1.);
}

// Bloom: shrink the picture step by step, then add the steps back up.
@fragment fn shrink(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let px = 1. / vec2f(textureDimensions(scene));
  let uv = at.xy * 2. * px;
  var sum = textureSampleLevel(scene, soft, uv, 0.).rgb * 0.5;
  for (var i = 0; i < 4; i++) {
    let o = vec2f(f32(i & 1), f32(i >> 1)) * 2. - 1.;
    sum += textureSampleLevel(scene, soft, uv + o * px * 1.5, 0.).rgb * 0.125;
  }
  return vec4f(min(sum, vec3f(60.)), 1.);
}
@fragment fn spread(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let px = 1. / vec2f(textureDimensions(scene));
  let uv = at.xy * 0.5 * px;
  var sum = vec3f(0.);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
    sum += textureSampleLevel(scene, soft, uv + vec2f(f32(x), f32(y)) * px, 0.).rgb * f32((2 - abs(x)) * (2 - abs(y)));
  } }
  return vec4f(sum / 16., 1.);
}

@group(1) @binding(3) var bloom: texture_2d<f32>;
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
// Falling drops, in rings around the eye. A drop is only a few millimeters
// wide and falls about nine blocks in a second, so it is a thin, faint streak
// that shows up in front of dark things. Farther ones melt into the haze. They
// pass too quickly to be blended over time, so they come after that.
fn rained(color: vec3f, uv: vec2f, z: f32) -> vec3f {
  let rain = falling() * opt.downpour;
  if rain <= 0. || frame.fluid.w > 0. { return color; }
  let storm = frame.more.w;
  let end = place(uv, min(z, 0.99999));
  let far = distance(end, frame.eye.xyz);
  let d = (end - frame.eye.xyz) / max(far, 0.001);
  let flat_ = length(d.xz);
  if flat_ < 0.05 { return color; }
  let turn = atan2(d.z, d.x);
  let up = length(vec3f(frame.still[0].y, frame.still[1].y, frame.still[2].y));
  let often = min(mix(0.24, 0.40, storm) * rain, 0.6);
  var out = color;
  for (var i = 0; i < 7; i++) {
    let r = 2.9 * pow(1.55, f32(i));
    let t = r / flat_;
    if t > far { break; }
    let p = frame.eye.xyz + d * t;
    // Only under open sky.
    if block_at(p) != 0u { continue; }
    let level = light_at(p);
    let open = smoothstep(0.93, 1., level.x);
    if open <= 0. { continue; }
    let count = floor(2. * PI * r * (14. - 1.2 * f32(i)));
    // Wind makes it slant.
    let slant = p.y * mix(0.03, 0.13, storm) * sin(turn - 0.6) / (2. * PI * r);
    let across = (turn / (2. * PI) + 0.5 + slant) * count;
    let column = floor(across);
    let own = point_noise(vec3f(column, f32(i) * 31., 4.));
    let cell = 2.1 + own * 1.3;
    let fall = (p.y + frame.origin.y + frame.eye.w * (8.2 + own * 2.4)) / cell + own * 57.;
    let drop = scramble(vec3u(vec3i(vec3f(column, floor(fall), f32(i))) + 100000));
    let odds = vec3f(drop >> vec3u(8u)) / 16777216.;
    if odds.x > often { continue; }
    // Blocks from the middle of the streak, and how much of a pixel it fills.
    let pixel = t * 2. / (frame.size.y * up);
    let half_ = 0.0011 + 0.0012 * odds.y;
    let shown = max(half_, pixel * 0.55);
    let aside = abs(fract(across) - 0.2 - 0.6 * odds.z) * 2. * PI * r / count;
    let long = (0.20 + 0.16 * odds.y) / cell;
    let along = fract(fall) / long;
    if along > 1. { continue; }
    let mark = smoothstep(shown * 1.5, shown * 0.3, aside) * smoothstep(0., 0.35, along) * smoothstep(1., 0.5, along);
    let light = sky_around(vec3f(0., 1., 0.)) * 1.35 + lamps(level.y) * 0.35;
    out = mix(out, light, mark * open * 0.50 * sqrt(half_ / shown) * min(0.5 + 0.5 * rain, 1.));
  }
  return out;
}
// Flames that lick up in front of the eyes of someone who burns.
fn burning(color: vec3f, uv: vec2f) -> vec3f {
  let high = frame.burns.x;
  if high <= 0. { return color; }
  let y = 1. - uv.y; let x = (uv.x - 0.5) * frame.size.x * frame.size.w; let t = frame.eye.w;
  // They are higher at the sides, so the middle stays clear.
  let top = high * (0.24 + 0.34 * smoothstep(0.12, 0.55, abs(uv.x - 0.5)));
  if y > top * 1.6 { return color; }
  let bend = (noise(vec3f(x * 2.1, y * 1.8 - t * 1.5, t * 0.4)) - 0.5) * 0.45 * saturate(y / top + 0.2);
  let q = x + bend;
  let gas = noise(vec3f(q * 3.6, y * 2.0 - t * 1.9, t * 0.5)) * 0.56
          + noise(vec3f(q * 8.5, y * 4.2 - t * 3.4, t * 0.9)) * 0.29
          + noise(vec3f(q * 19., y * 8.5 - t * 5.8, t * 1.4)) * 0.15;
  let hot = 0.62 + (gas - 0.5) * 2.4 - y / top * 0.85;
  if hot <= 0. { return color; }
  let thick = smoothstep(0., 0.6, hot);
  let used = select(1., 0.4, frame.mood.x > 0.);
  return color * (1. - thick * 0.6) + burnt(fire_color(min(hot, 1.05) * 0.92)) * (0.5 + 2.4 * hot * hot) * thick * opt.glow * used;
}
@fragment fn finish(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let uv = at.xy * frame.size.zw;
  let c = vec2i(at.xy);
  let first = textureLoad(scene, c, 0);
  let z = textureLoad(depth, c, 0);
  var color = first.rgb;
  let world = first.a > 0.5; // false on the held item
  if world && opt.fringe > 0. {
    let o = (uv - 0.5) * dot(uv - 0.5, uv - 0.5) * 0.012 * opt.fringe;
    color.r = textureSampleLevel(scene, soft, uv + o, 0.).r;
    color.b = textureSampleLevel(scene, soft, uv - o, 0.).b;
  }
  if world && opt.blur > 0. && frame.info.y > 0.5 {
    let old = to_uv(frame.before * vec4f(place(uv, z), 1.));
    var way = (uv - old) * opt.blur;
    way *= min(1., 0.04 / max(length(way), 1e-6));
    let start = random(at.xy, 2u).x - 0.5;
    var sum = color; var weight = 1.;
    for (var i = 0; i < 8; i++) {
      let s = textureSampleLevel(scene, soft, uv + way * ((f32(i) + start) / 8. - 0.5), 0.);
      sum += s.rgb * min(s.a, 1.); weight += min(s.a, 1.);
    }
    color = sum / weight;
  }
  if world && opt.focus > 0. {
    let sharp = far_of(textureLoad(depth, vec2i(frame.size.xy * 0.5), 0));
    let here = far_of(z);
    let wide = min(abs(1. / sharp - 1. / here) * 0.05, 0.014) * opt.focus;
    let turn = random(at.xy, 1u).x * 2. * PI;
    var sum = color; var weight = 1.;
    for (var i = 0; i < 24; i++) {
      let q = uv + ring(i, 24, turn) * wide * vec2f(frame.size.y * frame.size.z, 1.);
      let s = textureSampleLevel(scene, soft, q, 0.);
      // Keep sharp foreground out of a blurred background.
      let w = min(s.a, 1.) * step(here * 0.85, far_of(textureLoad(depth, vec2i(clamp(q, vec2f(0.), vec2f(0.999)) * frame.size.xy), 0)));
      sum += s.rgb * w; weight += w;
    }
    color = sum / weight;
  }
  if opt.bloom > 0. { color = mix(color, textureSampleLevel(bloom, soft, uv, 0.).rgb, opt.bloom * 0.14); }
  if world { color = rained(color, uv, z); }
  color = burning(color, uv);
  // Eyes see little color in the dark.
  let dim = luma(color);
  color = mix(color, dim * vec3f(0.72, 0.92, 1.3), 0.6 * smoothstep(0.03, 0.001, dim) * (1. - opt.fullbright) * (1. - 0.75 * frame.side.w));
  let seen = textureLoad(last, vec2i(0), 0).r;
  // The eye gets used to the dark, but night still looks like night.
  let most = array(1.0, 1.2, 0.7)[i32(frame.mood.x)];
  let wanted = exp2(clamp((-2.75 - seen) * 0.75, -2.5, most));
  // The eye doesn't quite make up for a dark sky. Under a roof it doesn't matter.
  let outside = smoothstep(0.3, 0.9, level_at(frame.eye.xyz, vec2f(0.)).x);
  let gloom = mix(1., mix(0.88, 0.80, frame.more.w), frame.side.w * outside * opt.adapt);
  color *= mix(1., wanted, opt.adapt) * exp2(opt.exposure) * gloom;
  color *= vec3f(1. + 0.18 * opt.warmth, 1., 1. - 0.18 * opt.warmth);
  if opt.tone > 1.5 { color = filmic(color * 0.85); } else if opt.tone > 0.5 { color = natural(color); }
  color = pow(saturate(color), vec3f(1. / 2.2));
  color = mix(vec3f(luma(color)), color, opt.saturation);
  color = (color - 0.45) * opt.contrast + 0.45;
  color *= 1. - opt.vignette * smoothstep(0.25, 0.9, length(uv - 0.5)) * 0.8;
  color += (random(at.xy, 11u).x - 0.5) * (0.09 * opt.grain + 1. / 255.);
  return vec4f(saturate(color), 1.);
}

// Fit the picture to the window.
struct Filled { @builtin(position) at: vec4f, @location(0) uv: vec2f }
@vertex fn fill(@builtin(vertex_index) i: u32) -> Filled {
  let p = vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.);
  return Filled(p, vec2f(0.5, -0.5) * p.xy + 0.5);
}
@fragment fn show(v: Filled) -> @location(0) vec4f {
  let size = vec2f(textureDimensions(scene)); let px = 1. / size;
  let uv = v.uv;
  let mid = textureSampleLevel(scene, soft, uv, 0.).rgb;
  let n = textureSampleLevel(scene, soft, uv - vec2f(0., px.y), 0.).rgb;
  let s = textureSampleLevel(scene, soft, uv + vec2f(0., px.y), 0.).rgb;
  let w = textureSampleLevel(scene, soft, uv - vec2f(px.x, 0.), 0.).rgb;
  let e = textureSampleLevel(scene, soft, uv + vec2f(px.x, 0.), 0.).rgb;
  var color = mid;
  let l = vec4f(luma(n), luma(s), luma(w), luma(e)); let m = luma(mid);
  let low = min(m, min(min(l.x, l.y), min(l.z, l.w))); let high = max(m, max(max(l.x, l.y), max(l.z, l.w)));
  if opt.smoothing > 0.5 && opt.smoothing < 1.5 && high - low > max(0.05, high * 0.12) {
    // Blend along the edge, not across it.
    let across = abs(l.x + l.y - 2. * m) >= abs(l.z + l.w - 2. * m);
    let side = select(select(w, e, abs(l.w - m) > abs(l.z - m)), select(n, s, abs(l.y - m) > abs(l.x - m)), across);
    color = mix(mid, side, 0.35 * saturate(abs((l.x + l.y + l.z + l.w) * 0.25 - m) / (high - low) * 2.));
  }
  if opt.sharpness > 0. {
    let sharper = color + (color - (n + s + w + e) * 0.25) * opt.sharpness;
    color = clamp(sharper, min(mid, min(min(n, s), min(w, e))), max(mid, max(max(n, s), max(w, e))));
  }
  return vec4f(color, 1.);
}
