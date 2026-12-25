// Minecraft's own picture: its block sheet, its light and its fog, and nothing
// else. Every step does what the game's OpenGL calls do.
struct Frame {
  to_eye: mat4x4f,
  to_clip: mat4x4f,
  fog: vec4f,    // color, and its kind: 0 none, 1 even, 2 and 3 exponential
  range: vec4f,  // start, end, density, and 1 if it counts from the eye
  rest: vec4f,   // where the view starts, as whole blocks and what is left
  feet: vec4i,
}
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var sheet: texture_2d<f32>;
@group(0) @binding(2) var light: texture_2d<f32>;
@group(0) @binding(3) var pixels: sampler;
@group(0) @binding(4) var smooth_light: sampler;
@group(1) @binding(0) var there: texture_2d<f32>;

struct Corner {
  @builtin(position) spot: vec4f,
  @location(0) color: vec4f,
  @location(1) uv: vec2f,
  @location(2) light: vec2f,
  @location(3) eye: vec3f,
}
@vertex fn corner(@location(0) at: vec3f, @location(1) color: vec4f, @location(2) uv: vec2f,
                  @location(3) light: vec2u, @location(4) section: vec3i) -> Corner {
  // The game stretches every section a little, so that no gaps show.
  let p = vec3f(section - frame.feet.xyz) - frame.rest.xyz + (at - 8.) * 1.000001 + 8.;
  let eye = frame.to_eye * vec4f(p, 1.);
  var out: Corner;
  out.spot = frame.to_clip * eye;
  out.spot.z = (out.spot.z + out.spot.w) * 0.5;
  out.color = color;
  out.uv = uv;
  out.light = (vec2f(light) + 8.) / 256.;
  out.eye = eye.xyz;
  return out;
}

fn lit(c: Corner, texel: vec4f) -> vec4f {
  return fogged(texel * c.color * textureSampleLevel(light, smooth_light, c.light, 0.), c.eye);
}
fn fogged(seen: vec4f, eye: vec3f) -> vec4f {
  let away = mix(abs(eye.z), length(eye), frame.range.w);
  let thick = frame.range.z * away;
  var clear = 1.;
  switch u32(frame.fog.w) {
    case 1u: { clear = (frame.range.y - away) / (frame.range.y - frame.range.x); }
    case 2u: { clear = exp(-thick); }
    case 3u: { clear = exp(-thick * thick); }
    default: {}
  }
  return vec4f(mix(frame.fog.rgb, seen.rgb, clamp(clear, 0., 1.)), seen.a);
}

struct Made { @location(0) color: vec4f, @location(1) depth: f32 }
@fragment fn whole(c: Corner) -> Made {
  return Made(vec4f(lit(c, textureSample(sheet, pixels, c.uv)).rgb, 1.), c.spot.z);
}
@fragment fn holes(c: Corner) -> Made {
  let seen = lit(c, textureSample(sheet, pixels, c.uv));
  if seen.a <= 0.5 { discard; }
  return Made(vec4f(seen.rgb, 1.), c.spot.z);
}
// Some blocks keep their full picture at any distance.
@fragment fn sharp(c: Corner) -> Made {
  let seen = lit(c, textureSampleLevel(sheet, pixels, c.uv, 0.));
  if seen.a <= 0.5 { discard; }
  return Made(vec4f(seen.rgb, 1.), c.spot.z);
}
@fragment fn glass(c: Corner) -> @location(0) vec4f {
  let seen = lit(c, textureSample(sheet, pixels, c.uv));
  if seen.a <= 0.1 || c.spot.z > textureLoad(there, vec2i(c.spot.xy), 0).r { discard; }
  return vec4f(seen.rgb * seen.a, seen.a);
}

// Terrain beyond the game's own, see `far.rs`. It always lies behind the rest.
struct Beyond {
  @builtin(position) spot: vec4f,
  @location(0) @interpolate(flat) color: vec3f,
  @location(1) eye: vec3f,
}
@vertex fn beyond(@location(0) at: vec4i, @location(1) color: vec4f, @location(4) corner: vec3i) -> Beyond {
  let p = vec3f(corner - frame.feet.xyz) - frame.rest.xyz + vec3f(at.xyz) / 16.;
  let eye = frame.to_eye * vec4f(p, 1.);
  var out: Beyond;
  out.spot = frame.to_clip * eye;
  // No lens ends too early for it.
  out.spot.z = out.spot.w - 0.5;
  // The game's fixed shade for each side: up, down, north, south, west and east.
  var shade = array(1., 0.5, 0.8, 0.8, 0.6, 0.6);
  out.color = color.rgb * shade[clamp(at.w, 0, 5)];
  out.eye = eye.xyz;
  return out;
}
const BEHIND = 0.999999;
fn daylight(c: Beyond) -> vec4f {
  // Under the open sky, without a lamp.
  return fogged(vec4f(c.color, 1.) * textureSampleLevel(light, smooth_light, vec2f(8., 248.) / 256., 0.), c.eye);
}
@fragment fn land(c: Beyond) -> Made { return Made(vec4f(daylight(c).rgb, 1.), BEHIND); }
@fragment fn lake(c: Beyond) -> Made { return Made(vec4f(daylight(c).rgb, 1.) * 0.8, BEHIND); }
