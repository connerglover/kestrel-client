struct Globals { size: vec2f, pad: vec2f }
@group(0) @binding(0) var<uniform> globals: Globals;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(1) @binding(0) var picture: texture_2d<f32>;

struct Quad {
  @location(0) area: vec4f,
  @location(1) clip: vec4f,
  @location(2) uv: vec4f,
  @location(3) a: vec4f,
  @location(4) b: vec4f,
  @location(5) edge: vec4f,
  // radius, border width, clip radius, shadow blur or saturation or length of a dash
  @location(6) shape: vec4f,
  // kind, gradient angle in radians, opacity, whether pixels stay sharp or a shadow is a glow
  @location(7) more: vec4f,
  // cosine, sine and shift, for the area and for the clip
  @location(8) turn: vec4f,
  @location(9) clip_turn: vec4f,
}
struct Corner {
  @builtin(position) position: vec4f,
  @location(0) at: vec2f,
  @location(1) @interpolate(flat) area: vec4f,
  @location(2) @interpolate(flat) clip: vec4f,
  @location(3) @interpolate(flat) uv: vec4f,
  @location(4) @interpolate(flat) a: vec4f,
  @location(5) @interpolate(flat) b: vec4f,
  @location(6) @interpolate(flat) edge: vec4f,
  @location(7) @interpolate(flat) shape: vec4f,
  @location(8) @interpolate(flat) more: vec4f,
  @location(9) @interpolate(flat) turn: vec4f,
  // The same place as the clip sees it.
  @location(10) within: vec2f,
}
fn turned(t: vec4f, p: vec2f) -> vec2f {
  return vec2f(t.x * p.x - t.y * p.y, t.y * p.x + t.x * p.y) + t.zw;
}

@vertex fn vs(@builtin(vertex_index) i: u32, q: Quad) -> Corner {
  let corner = vec2f(f32(i & 1u), f32(i >> 1u));
  let spread = select(1.0, q.shape.w * 1.5 + 1.0, q.more.x == 1.0);
  let at = q.area.xy - spread + corner * (q.area.zw + 2.0 * spread);
  var out: Corner;
  let shown = turned(q.turn, at);
  out.position = vec4f(shown / globals.size * vec2f(2, -2) + vec2f(-1, 1), 0, 1);
  out.at = at; out.area = q.area; out.clip = q.clip; out.uv = q.uv;
  out.a = q.a; out.b = q.b; out.edge = q.edge; out.shape = q.shape; out.more = q.more; out.turn = q.turn;
  let off = shown - q.clip_turn.zw;
  out.within = vec2f(dot(q.clip_turn.xy, off), q.clip_turn.x * off.y - q.clip_turn.y * off.x);
  return out;
}

fn rounded(p: vec2f, r: vec4f, radius: f32) -> f32 {
  let h = r.zw * 0.5;
  if (radius < 0.0) {
    // Corners in steps: `steps * 4096 + one`. Rectangles that each step makes, together.
    let steps = floor(-radius / 4096.0);
    let one = -radius - steps * 4096.0;
    let far = abs(p - r.xy - h) - h;
    var d = 1e6;
    for (var k = 0.0; k <= steps; k += 1.0) {
      let q = far + vec2f(k, steps - k) * one;
      d = min(d, length(max(q, vec2f(0))) + min(max(q.x, q.y), 0.0));
    }
    return d;
  }
  let q = abs(p - r.xy - h) - h + radius;
  return length(max(q, vec2f(0))) + min(max(q.x, q.y), 0.0) - radius;
}
fn over(top: vec4f, under: vec4f) -> vec4f { return top + under * (1.0 - top.a); }
fn solid(c: vec4f) -> vec4f { return vec4f(c.rgb * c.a, c.a); }
fn noise(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453); }

/// Which way the nearest edge lies.
fn outward(p: vec2f, r: vec4f, radius: f32) -> vec2f {
  let h = r.zw * 0.5;
  let off = p - r.xy - h;
  let q = abs(off) - h + radius;
  let side = select(vec2f(-1), vec2f(1), off >= vec2f(0));
  if (min(q.x, q.y) > 0.0) { return normalize(q) * side; }
  return select(vec2f(0, side.y), vec2f(side.x, 0), q.x > q.y);
}
/// A pane with a round edge, like a flat drop of water. Light bends as it
/// enters (Snell's law), so the edge shows what lies further in.
fn pane(p: vec2f, d: f32, r: vec4f, radius: f32, lens: vec4f, saturate: f32, turn: vec4f) -> vec3f {
  let out = outward(p, r, max(radius, 0.0));
  let x = clamp(-d / lens.y, 0.004, 1.0);
  let rest = 1.0 - x;
  let height = pow(1.0 - rest * rest * rest * rest, 0.25);
  let slope = min(rest * rest * rest / (height * height * height) * 1.0, 12.0);
  let lean = atan(slope);
  let depth = lens.x * (0.35 + 0.65 * height);
  var rgb = vec3f(0);
  for (var i = 0; i < 3; i++) {
    let index = 1.5 + (f32(i) - 1.0) * lens.w;
    let push = tan(lean - asin(sin(lean) / index)) * depth;
    let at = clamp(turned(turn, p - out * push) / globals.size, vec2f(0.001), vec2f(0.999));
    let c = textureSampleLevel(picture, linear, at, 0.0);
    rgb[i] = c[i] / max(c.a, 0.01);
  }
  rgb = mix(vec3f(dot(rgb, vec3f(0.3, 0.59, 0.11))), rgb, saturate);
  // The steep edge also mirrors what lies outside.
  let steep = pow(1.0 - cos(lean), 2.0);
  let m = textureSampleLevel(picture, linear, clamp(turned(turn, p + out * (lens.y * 1.5 + 6.0)) / globals.size, vec2f(0.001), vec2f(0.999)), 0.0);
  rgb = mix(rgb, m.rgb / max(m.a, 0.01), steep * 0.35 * min(lens.z, 1.0));
  // One lamp above on the left. Light leaves again on the far side.
  let facing = dot(out, normalize(vec2f(-0.55, -0.84)));
  let bright = pow(max(facing, 0.0), 1.6) + 0.55 * pow(max(-facing, 0.0), 2.2) + 0.10;
  let thin = max(lens.y * 0.055, 0.75);
  let rim = exp(-pow((-d - thin * 1.2) / thin, 2.0));
  let glow = exp(-max(-d, 0.0) / max(lens.y * 0.32, 1.0));
  let light = lens.z * (rim * bright * 0.95 + glow * bright * 0.22);
  let shade = lens.z * (glow * (0.16 - 0.12 * bright) + 0.12 * exp(-pow((-d - thin * 3.6) / (thin * 1.4), 2.0)));
  return clamp(rgb * (1.0 - shade) + (1.0 - rgb * 0.6) * light, vec3f(0), vec3f(1));
}

/// Where along a picture to look when its ends keep their size.
fn slice(u: f32, length: f32, edge: f32, cut: f32, tiles: f32) -> f32 {
  let p = clamp(u, 0.0, 1.0) * length;
  let e = max(min(edge, length * 0.5), 0.001);
  if (p < e) { return p / e * cut; }
  if (p > length - e) { return 1.0 - (length - p) / e * cut; }
  return cut + fract((p - e) / max(length - 2.0 * e, 0.001) * tiles * 0.99999) * (1.0 - 2.0 * cut);
}

@fragment fn fs(in: Corner) -> @location(0) vec4f {
  let kind = in.more.x;
  let d = rounded(in.at, in.area, in.shape.x);
  let inside = clamp(0.5 - d, 0.0, 1.0);
  let u = (in.at - in.area.xy) / max(in.area.zw, vec2f(0.001));
  // Sample outside branches so derivatives stay defined.
  let seen = textureSample(picture, linear, in.uv.xy + u * in.uv.zw);
  let mask = textureSampleLevel(atlas, linear, in.uv.xy + u * in.uv.zw, 0.0).r;
  let behind = textureSampleLevel(picture, linear, in.position.xy / globals.size, 0.0);

  let dir = vec2f(sin(in.more.y), -cos(in.more.y));
  let reach = abs(dir.x) + abs(dir.y);
  let t = clamp(dot(u - 0.5, dir) / max(reach, 0.001) + 0.5, 0.0, 1.0);
  // Blend premultiplied ends so fades to transparent keep their color.
  var fill = mix(solid(in.a), solid(in.b), t);
  // A little noise hides banding in slow gradients.
  if (any(in.a != in.b)) {
    fill = vec4f(clamp(fill.rgb + (noise(in.position.xy) - 0.5) / 255.0, vec3f(0), vec3f(fill.a)), fill.a);
  }
  let line = clamp(0.5 - abs(d + in.shape.y * 0.5) + in.shape.y * 0.5, 0.0, 1.0)
    * step(0.01, in.shape.y);

  var c = vec4f(0);
  if (kind == 1.0) {
    let blur = max(in.shape.w, 0.5);
    let s = 1.0 - smoothstep(-blur, blur, d);
    let near = 1.0 - clamp(d / blur, 0.0, 1.0);
    c = solid(in.a) * select(s * s, near * near * (1.0 - inside), in.more.w > 0.5);
  } else if (kind == 2.0) {
    let edge = step(0.0, u.x) * step(u.x, 1.0) * step(0.0, u.y) * step(u.y, 1.0);
    c = solid(in.a) * mask * edge;
  } else if (kind == 3.0) {
    let uv = in.uv.xy + u * in.uv.zw;
    let edge = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    let size = textureDimensions(picture);
    let sharp = textureLoad(picture, min(vec2u(max(uv, vec2f(0)) * vec2f(size)), size - 1u), 0);
    c = solid(select(seen, sharp, in.more.w > 0.5)) * inside * edge;
  } else if (kind == 4.0) {
    var rgb = behind.rgb / max(behind.a, 0.01);
    rgb = mix(vec3f(dot(rgb, vec3f(0.3, 0.59, 0.11))), rgb, in.shape.w);
    let glass = vec4f(clamp(rgb, vec3f(0), vec3f(1)), 1.0);
    c = over(solid(in.edge) * line, over(fill, glass) * inside);
    c = vec4f(clamp(c.rgb + (noise(in.position.xy) - 0.5) * 0.01 * c.a, vec3f(0), vec3f(c.a)), c.a);
  } else if (kind == 5.0) {
    let glass = vec4f(pane(in.at, d, in.area, in.shape.x, in.uv, in.shape.w, in.turn), 1.0);
    c = over(solid(in.edge) * line, over(fill * (1.0 - 0.35 * step(0.0, d + 1.5)), glass) * inside);
  } else if (kind == 6.0) {
    let uv = vec2f(slice(u.x, in.area.z, in.shape.w, in.uv.x, in.uv.z), slice(u.y, in.area.w, in.shape.w, in.uv.y, in.uv.w));
    let size = textureDimensions(picture);
    let sharp = textureLoad(picture, min(vec2u(uv * vec2f(size)), size - 1u), 0);
    c = solid(select(textureSampleLevel(picture, linear, uv, 0.0), sharp, in.more.w > 0.5)) * inside;
  } else {
    let off = abs(in.at - in.area.xy - in.area.zw * 0.5) - in.area.zw * 0.5;
    let along = select(in.at.y, in.at.x, off.y > off.x);
    let gap = step(0.01, in.shape.w) * step(0.5, fract(along / max(in.shape.w * 2.0, 0.01)));
    c = over(solid(in.edge) * line * (1.0 - gap), fill * inside);
  }
  let keep = clamp(0.5 - rounded(in.within, in.clip, in.shape.z), 0.0, 1.0);
  return c * keep * in.more.z;
}

// Full-screen passes for blurring and presenting.
struct Pass { step: vec2f, size: vec2f }
@group(2) @binding(0) var<uniform> pass_: Pass;
@vertex fn full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
  return vec4f(select(-1.0, 3.0, i == 1u), select(-1.0, 3.0, i == 2u), 0, 1);
}
@fragment fn copy(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return textureSampleLevel(picture, linear, p.xy / pass_.size, 0.0);
}
struct Placed { @builtin(position) at: vec4f, @location(0) uv: vec2f }
@vertex fn placed(@builtin(vertex_index) i: u32) -> Placed {
  let uv = vec2f(select(0.0, 2.0, i == 1u), select(0.0, 2.0, i == 2u));
  return Placed(vec4f(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0, 1), uv);
}
@fragment fn place(p: Placed) -> @location(0) vec4f {
  return vec4f(textureSampleLevel(picture, linear, p.uv, 0.0).rgb, 1.0);
}
@fragment fn shrink(@builtin(position) p: vec4f) -> @location(0) vec4f {
  let u = p.xy / pass_.size; let t = 0.25 / pass_.size;
  return 0.25 * (textureSampleLevel(picture, linear, u + t, 0.0) + textureSampleLevel(picture, linear, u - t, 0.0)
    + textureSampleLevel(picture, linear, u + vec2f(t.x, -t.y), 0.0) + textureSampleLevel(picture, linear, u + vec2f(-t.x, t.y), 0.0));
}
@fragment fn blur(@builtin(position) p: vec4f) -> @location(0) vec4f {
  var c = vec4f(0); var n = 0.0;
  for (var i = -6; i <= 6; i++) {
    let x = f32(i) / 3.0; let w = exp(-0.5 * x * x);
    c += w * textureSampleLevel(picture, linear, (p.xy + pass_.step * x) / pass_.size, 0.0); n += w;
  }
  return c / n;
}
