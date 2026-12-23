
// Rays that the graphics card follows itself, through the real shapes of all
// loaded blocks. Other cards walk through the block grid instead.
const HARDWARE = true;
@group(0) @binding(9) var shapes: acceleration_structure;
@group(0) @binding(10) var<storage, read> quads: array<Quad>;
@group(0) @binding(11) var pictures: texture_2d_array<f32>;
@group(0) @binding(12) var makeup: texture_2d_array<f32>; // a: glow of each texture pixel
struct Quad {
  tile: u32,              // of `pictures`, plus glow in the top byte
  color: u32,
  normal: u32,            // the top byte: 64 for glass, or 1 and 2 for plants and leaves
  level: u32,             // sky light and block light
  corners: array<u32, 4>, // place on the tile
}
// Kinds of shapes. Water is not among them.
const SHAPE = 1u;
const CLEAR = 2u; // glass and ice
const FLAME = 4u;
fn spot_on(q: Quad, triangle: u32, b: vec2f) -> vec2f {
  // Every four corners make the triangles 0 1 2 and 0 2 3.
  let one = unpack2x16unorm(q.corners[0]);
  let two = unpack2x16unorm(q.corners[1u + (triangle & 1u)]);
  let three = unpack2x16unorm(q.corners[2u + (triangle & 1u)]);
  return one * (1. - b.x - b.y) + two * b.x + three * b.y;
}
struct Struck { found: bool, far: f32, quad: Quad, texel: vec4f, spot: vec2f }
fn strike(base: vec3f, d: vec3f, far: f32, detail: f32) -> Struck {
  var q: ray_query;
  rayQueryInitialize(&q, shapes, RayDesc(0u, SHAPE | FLAME, 0.002, far, base, d));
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
  out.spot = spot_on(out.quad, hit.primitive_index, hit.barycentrics);
  out.texel = textureSampleLevel(pictures, crisp, out.spot, out.quad.tile & 0xffffffu, detail);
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
  var sun = vec3f(max(dot(n, frame.lamp.xyz), 0.) * sunlit(p + n * 0.06, level.x));
  if sun.x > 0. { sun *= ray_stain(p + n * 0.02, frame.lamp.xyz, 60.); }
  var shines = f32(hit.quad.tile >> 24u) / 255. * 16.;
  if frame.mood.w > 0. && shines < 8. {
    // A blurry look, so small glowing spots light their surroundings evenly.
    let level = log2(f32(textureDimensions(makeup).x)) - 2.;
    shines = textureSampleLevel(makeup, crisp, hit.spot, hit.quad.tile & 0xffffffu, level).a * 16.;
    if shines > 0. && ore(block_at(p - n * 0.02)) { shines *= opt.ores; }
  }
  return Seen(colorful(albedo, block_at(p - n * 0.02)) * (around(level, n) + lamps(level.y) * 0.8 * opt.tinge + frame.lamp_color.rgb * frame.lamp.w * sun + shines * opt.lamps * 0.7), hit.far);
}
// Where the wind has moved the picture on a side of a plant.
fn swayed(q: Quad, spot: vec2f, at: vec3f) -> vec2f {
  let code = i32(q.normal) >> 24u;
  let kind = u32(abs(code));
  if opt.sway == 0. || kind == 0u || kind > 2u { return spot; }
  let n = unpack4x8snorm(q.normal).xyz;
  var w = gust_at(at, kind);
  if kind == 1u { w *= 1. - spot.y; }
  if abs(n.y) > 0.9 { return spot - vec2f(w.x, w.z * sign(n.y)); }
  let along = normalize(vec2f(n.z, -n.x)) * f32(sign(code));
  return spot - vec2f(dot(w.xz, along), -w.y);
}
// What is left of light on its way from p. Glass colors it and anything else
// stops it. `still` is for rays from a plant as it would stand without wind.
fn ray_through(p: vec3f, d: vec3f, far: f32, still: bool) -> vec3f {
  var q: ray_query;
  rayQueryInitialize(&q, shapes, RayDesc(0u, SHAPE | CLEAR, 0.002, far, p, d));
  var left = vec3f(1.);
  for (var i = 0; i < 48 && rayQueryProceed(&q); i++) {
    let maybe = rayQueryGetCandidateIntersection(&q);
    if maybe.kind != RAY_QUERY_INTERSECTION_TRIANGLE { continue; }
    let quad = quads[maybe.instance_custom_data * 64u + maybe.primitive_index / 2u];
    var spot = spot_on(quad, maybe.primitive_index, maybe.barycentrics);
    if (quad.normal >> 24u) == 64u {
      let at = p + d * maybe.t - unpack4x8snorm(quad.normal).xyz * 0.02;
      left *= stain(textureSampleLevel(pictures, crisp, spot, quad.tile & 0xffffffu, 0.), block_at(at));
      continue;
    }
    if !still {
      spot = swayed(quad, spot, p + d * maybe.t);
      if any(spot < vec2f(0.)) || any(spot > vec2f(1.)) { continue; }
    }
    if textureSampleLevel(pictures, crisp, spot, quad.tile & 0xffffffu, 0.).a > 0.5 { rayQueryConfirmIntersection(&q); }
  }
  if rayQueryGetCommittedIntersection(&q).kind != RAY_QUERY_INTERSECTION_NONE { return vec3f(0.); }
  return left;
}
// How glass colors what a ray sees, up to a distance.
fn ray_stain(p: vec3f, d: vec3f, far: f32) -> vec3f {
  var q: ray_query;
  rayQueryInitialize(&q, shapes, RayDesc(0u, CLEAR, 0.002, far, p, d));
  var left = vec3f(1.);
  for (var i = 0; i < 24 && rayQueryProceed(&q); i++) {
    let maybe = rayQueryGetCandidateIntersection(&q);
    if maybe.kind != RAY_QUERY_INTERSECTION_TRIANGLE { continue; }
    let quad = quads[maybe.instance_custom_data * 64u + maybe.primitive_index / 2u];
    let at = p + d * maybe.t - unpack4x8snorm(quad.normal).xyz * 0.02;
    let spot = spot_on(quad, maybe.primitive_index, maybe.barycentrics);
    left *= stain(textureSampleLevel(pictures, crisp, spot, quad.tile & 0xffffffu, 0.), block_at(at));
  }
  return left;
}
