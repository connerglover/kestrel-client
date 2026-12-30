// Lightning. Every piece of a bolt is a strip that faces the eye: a thin core
// that is far brighter than anything else, and the air that glows around it.
@group(1) @binding(0) var tiles: texture_2d_array<f32>;
struct Strip {
  @builtin(position) clip: vec4f,
  @location(0) across: vec2f, // in widths of the core, and where along the piece
  @location(1) @interpolate(flat) power: f32,
  @location(2) world: vec3f,
  @location(3) @interpolate(flat) long: f32, // the piece, in widths of the core
}
const HALO = 14.;
@vertex fn bolt(@location(0) a: vec3f, @location(1) spot: vec2f, @location(2) power: u32,
                @location(3) b: vec3f, @location(4) wide: f32) -> Strip {
  let p = frame.to_clip * vec4f(a, 1.); let q = frame.to_clip * vec4f(b, 1.);
  let ratio = frame.size.x * frame.size.w;
  // Ends behind the eye have no direction on the screen.
  let one = p.xy / max(p.w, 0.05); let two = q.xy / max(q.w, 0.05);
  var along = (two - one) * vec2f(ratio, 1.);
  let size = length(along);
  along = select(vec2f(0., 1.), along / size, size > 1e-6);
  var c = select(p, q, spot.y > 0.5);
  // Far away it stays at least a pixel wide, and gets dimmer instead.
  let up = length(vec3f(frame.still[0].y, frame.still[1].y, frame.still[2].y));
  let least = 1.1 * frame.size.w * 2. * max(c.w, 0.05);
  let real = wide * up;
  let core = max(real, least);
  let side = vec2f(-along.y / ratio, along.x) * core * HALO * spot.x;
  let past = vec2f(along.x / ratio, along.y) * core * (spot.y * 2. - 1.) * HALO * 0.25;
  c = vec4f(c.xy + (side + past) * 0.5, c.z, c.w);
  let world = select(a, b, spot.y > 0.5);
  return Strip(c, vec2f(spot.x * HALO, spot.y), f32(power) / 4096. * sqrt(min(real / core, 1.)), world, 1.);
}
@fragment fn channel(v: Strip) -> @location(0) vec4f {
  let off = abs(v.across.x);
  let core = exp(-off * off * 0.9);
  let edge = smoothstep(HALO, HALO * 0.5, off);
  let air = 0.016 / (1. + off * off * 0.5) * edge;
  let far = distance(v.world, frame.eye.xyz);
  // Rain takes the light of distant bolts, and clouds hide where they begin.
  let clear = exp(-far * 0.0022 * (1. + frame.side.w)) * smoothstep(206., 178., v.world.y + frame.origin.y);
  let c = vec3f(1., 0.98, 1.05) * core * 46. + vec3f(0.42, 0.45, 1.) * air * 34.;
  return vec4f(c * v.power * clear, 0.);
}
