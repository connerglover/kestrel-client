
// Rays that the graphics card follows itself, through the real shapes of all
// loaded blocks. Other cards walk through the block grid instead.
const HARDWARE = true;
@group(0) @binding(9) var shapes: acceleration_structure;
@group(0) @binding(10) var<storage, read> quads: array<Quad>;
@group(0) @binding(11) var pictures: texture_2d_array<f32>;
struct Quad {
  tile: u32,              // of `pictures`, plus glow in the top byte
  color: u32,
  normal: u32,
  level: u32,             // sky light and block light
  corners: array<u32, 4>, // place on the tile
}
const SHAPE = 1u; // everything but water and glass
fn spot_on(q: Quad, triangle: u32, b: vec2f) -> vec2f {
  // Every four corners make the triangles 0 1 2 and 0 2 3.
  let one = unpack2x16unorm(q.corners[0]);
  let two = unpack2x16unorm(q.corners[1u + (triangle & 1u)]);
  let three = unpack2x16unorm(q.corners[2u + (triangle & 1u)]);
  return one * (1. - b.x - b.y) + two * b.x + three * b.y;
}
struct Struck { found: bool, far: f32, quad: Quad, texel: vec4f }
fn strike(base: vec3f, d: vec3f, far: f32, detail: f32) -> Struck {
  var q: ray_query;
  rayQueryInitialize(&q, shapes, RayDesc(0u, SHAPE, 0.002, far, base, d));
  // Holes in leaves and grass let rays through.
  for (var i = 0; i < 24 && rayQueryProceed(&q); i++) {
    let maybe = rayQueryGetCandidateIntersection(&q);
    if maybe.kind != RAY_QUERY_INTERSECTION_TRIANGLE { continue; }
    let quad = quads[maybe.instance_custom_data * 64u + maybe.primitive_index / 2u];
    let spot = spot_on(quad, maybe.primitive_index, maybe.barycentrics);
    if textureSampleLevel(pictures, crisp, spot, quad.tile & 0xffffffu, 0.).a > 0.5 { rayQueryConfirmIntersection(&q); }
  }
  let hit = rayQueryGetCommittedIntersection(&q);
  var out: Struck;
  out.found = hit.kind != RAY_QUERY_INTERSECTION_NONE;
  if !out.found { return out; }
  out.far = hit.t;
  out.quad = quads[hit.instance_custom_data * 64u + hit.primitive_index / 2u];
  if detail >= 0. {
    out.texel = textureSampleLevel(pictures, crisp, spot_on(out.quad, hit.primitive_index, hit.barycentrics), out.quad.tile & 0xffffffu, detail);
  }
  return out;
}
fn ray_light(base: vec3f, d: vec3f, own: vec2f) -> Seen {
  let hit = strike(base, d, 300., 1.);
  let p = base + d * min(hit.far, 300.);
  if !hit.found {
    let level = select(own, vec2f(1., 0.), d.y > 0.);
    if d.y < -0.02 && frame.mood.x == 0. { return Seen(around(level, vec3f(0., 1., 0.)) * 0.3, 300.); }
    return Seen(sky(d) + everywhere() * 0.6 * step(0.5, frame.mood.x), 300.);
  }
  var n = unpack4x8snorm(hit.quad.normal).xyz;
  n = select(n, -n, dot(n, d) > 0.);
  let level = unpack4x8unorm(hit.quad.level).xy;
  let texel = hit.texel;
  let albedo = pow(texel.rgb / max(texel.a, 0.5) * unpack4x8unorm(hit.quad.color).rgb, vec3f(2.2));
  let sun = max(dot(n, frame.lamp.xyz), 0.) * sunlit(p + n * 0.06, level.x);
  let shines = f32(hit.quad.tile >> 24u) / 255. * 16.;
  return Seen(albedo * (around(level, n) + frame.lamp_color.rgb * frame.lamp.w * sun + shines * opt.lamps * 0.7), hit.far);
}
fn ray_clear(p: vec3f, d: vec3f, far: f32) -> f32 { return select(1., 0., strike(p, d, far, -1.).found); }
