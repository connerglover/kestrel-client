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
  // radius, border width, clip radius, shadow blur or saturation
  @location(6) shape: vec4f,
  // kind, gradient angle in radians, opacity, unused
  @location(7) more: vec4f,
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
}

@vertex fn vs(@builtin(vertex_index) i: u32, q: Quad) -> Corner {
  let corner = vec2f(f32(i & 1u), f32(i >> 1u));
  let spread = select(1.0, q.shape.w * 1.5 + 1.0, q.more.x == 1.0);
  let at = q.area.xy - spread + corner * (q.area.zw + 2.0 * spread);
  var out: Corner;
  out.position = vec4f(at / globals.size * vec2f(2, -2) + vec2f(-1, 1), 0, 1);
  out.at = at; out.area = q.area; out.clip = q.clip; out.uv = q.uv;
  out.a = q.a; out.b = q.b; out.edge = q.edge; out.shape = q.shape; out.more = q.more;
  return out;
}

fn rounded(p: vec2f, r: vec4f, radius: f32) -> f32 {
  let h = r.zw * 0.5;
  let q = abs(p - r.xy - h) - h + radius;
  return length(max(q, vec2f(0))) + min(max(q.x, q.y), 0.0) - radius;
}
fn over(top: vec4f, under: vec4f) -> vec4f { return top + under * (1.0 - top.a); }
fn solid(c: vec4f) -> vec4f { return vec4f(c.rgb * c.a, c.a); }
fn noise(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(12.9898, 78.233))) * 43758.5453); }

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
    c = solid(in.a) * s * s;
  } else if (kind == 2.0) {
    let edge = step(0.0, u.x) * step(u.x, 1.0) * step(0.0, u.y) * step(u.y, 1.0);
    c = solid(in.a) * mask * edge;
  } else if (kind == 3.0) {
    let uv = in.uv.xy + u * in.uv.zw;
    let edge = step(0.0, uv.x) * step(uv.x, 1.0) * step(0.0, uv.y) * step(uv.y, 1.0);
    c = solid(seen) * inside * edge;
  } else if (kind == 4.0) {
    var rgb = behind.rgb / max(behind.a, 0.01);
    rgb = mix(vec3f(dot(rgb, vec3f(0.3, 0.59, 0.11))), rgb, in.shape.w);
    let glass = vec4f(clamp(rgb, vec3f(0), vec3f(1)), 1.0);
    c = over(solid(in.edge) * line, over(fill, glass) * inside);
    c = vec4f(clamp(c.rgb + (noise(in.position.xy) - 0.5) * 0.01 * c.a, vec3f(0), vec3f(c.a)), c.a);
  } else {
    c = over(solid(in.edge) * line, fill * inside);
  }
  let keep = clamp(0.5 - rounded(in.at, in.clip, in.shape.z), 0.0, 1.0);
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
@fragment fn place(@builtin(position) p: vec4f) -> @location(0) vec4f {
  return vec4f(textureSampleLevel(picture, linear, p.xy / pass_.size, 0.0).rgb, 1.0);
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
