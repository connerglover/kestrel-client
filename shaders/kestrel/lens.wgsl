// From the lit scene to the picture on screen.
@group(1) @binding(0) var scene: texture_2d<f32>;
@group(1) @binding(1) var last: texture_2d<f32>;
@group(1) @binding(2) var depth: texture_depth_2d;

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
  if frame.info.y < 0.5 || opt.smoothing < 1.5 { return vec4f(now, 1.); }
  var low = now; var high = now; var z = 1.; var mean = vec3f(0.); var square = vec3f(0.);
  for (var y = -1; y <= 1; y++) { for (var x = -1; x <= 1; x++) {
    let q = clamp(c + vec2i(x, y), vec2i(0), limit);
    let s = calm(shown(q));
    mean += s; square += s * s;
    z = min(z, textureLoad(depth, q, 0));
  } }
  mean /= 9.;
  let spread = sqrt(max(square / 9. - mean * mean, vec3f(0.)));
  low = mean - spread * 1.4; high = mean + spread * 1.4;
  let uv = at.xy * frame.size.zw;
  let old = to_uv(frame.before * vec4f(place(uv, z), 1.));
  if any(old < vec2f(0.)) || any(old > vec2f(1.)) { return vec4f(now, 1.); }
  let kept = clamp(calm(sharp_sample(old)), low, high);
  let moved = length((old - uv) * frame.size.xy);
  return vec4f(wake(mix(kept, calm(now), mix(0.07, 0.2, saturate(moved / 24.)))), 1.);
}
// Very bright pixels would otherwise win every average.
fn calm(c: vec3f) -> vec3f { return c / (1. + luma(c)); }
fn wake(c: vec3f) -> vec3f { return c / max(1. - luma(c), 0.002); }
fn sharp_sample(uv: vec2f) -> vec3f { // a Catmull-Rom filter in five reads
  let p = uv * frame.size.xy; let mid = floor(p - 0.5) + 0.5; let f = p - mid;
  let w0 = f * (-0.5 + f * (1. - 0.5 * f)); let w1 = 1. + f * f * (-2.5 + 1.5 * f);
  let w2 = f * (0.5 + f * (2. - 1.5 * f)); let w3 = f * f * (-0.5 + 0.5 * f);
  let w = w1 + w2; let a = (mid - 1.) * frame.size.zw; let b = (mid + w2 / w) * frame.size.zw; let e = (mid + 2.) * frame.size.zw;
  let sum = textureSampleLevel(last, soft, vec2f(b.x, a.y), 0.).rgb * w.x * w0.y
          + textureSampleLevel(last, soft, vec2f(a.x, b.y), 0.).rgb * w0.x * w.y
          + textureSampleLevel(last, soft, b, 0.).rgb * w.x * w.y
          + textureSampleLevel(last, soft, vec2f(e.x, b.y), 0.).rgb * w3.x * w.y
          + textureSampleLevel(last, soft, vec2f(b.x, e.y), 0.).rgb * w.x * w3.y;
  return max(sum / (w.x * w0.y + w0.x * w.y + w.x * w.y + w3.x * w.y + w.x * w3.y), vec3f(0.));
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
      sum += s.rgb * s.a; weight += s.a;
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
      let w = s.a * step(here * 0.85, far_of(textureLoad(depth, vec2i(clamp(q, vec2f(0.), vec2f(0.999)) * frame.size.xy), 0)));
      sum += s.rgb * w; weight += w;
    }
    color = sum / weight;
  }
  if opt.bloom > 0. { color = mix(color, textureSampleLevel(bloom, soft, uv, 0.).rgb, opt.bloom * 0.14); }
  let seen = textureLoad(last, vec2i(0), 0).r;
  let wanted = exp2(clamp((-2.75 - seen) * 0.75, -2.5, 1.8));
  color *= mix(1., wanted, opt.adapt) * exp2(opt.exposure);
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
