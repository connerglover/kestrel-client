// Sunlight and fog between the camera and the world, at half size.
@group(1) @binding(0) var depth: texture_depth_2d;
@fragment fn air(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let pixel = min(vec2i(at.xy) * 2, vec2i(frame.size.xy) - 1);
  let end = place((vec2f(pixel) + 0.5) * frame.size.zw, textureLoad(depth, pixel, 0));
  let way = end - frame.eye.xyz;
  let far = min(length(way), 72.);
  let d = normalize(way);
  let steps = 20;
  let toward = dot(d, frame.lamp.xyz);
  // Haze scatters light mostly forward, so shafts are strongest near the sun.
  let g = 0.72;
  let spread = 0.1 + (1. - g * g) / pow(1. + g * g - 2. * g * toward, 1.5) * 0.2;
  let start = random(at.xy, 9u).x;
  var sum = vec3f(0.); var left = 1.;
  let stride = far / f32(steps);
  let water = frame.fluid.w > 0.;
  for (var i = 0; i < steps; i++) {
    let p = frame.eye.xyz + d * (f32(i) + start) * stride;
    let level = light_at(p);
    let low = exp(-max(p.y - 62., 0.) * 0.035);
    let thick = select(0.0032 * (0.3 + 0.7 * low), 0.03, water) * opt.shafts;
    let light = frame.lamp_color.rgb * frame.lamp.w * sunlit(p, level.x) * spread
              + sky_around(vec3f(0., 1., 0.)) * glow(level.x) * 0.12 + lamps(level.y) * 0.3;
    let part = exp(-thick * stride);
    sum += light * left * (1. - part) * select(vec3f(1.), vec3f(0.25, 0.6, 0.7), water);
    left *= part;
  }
  return vec4f(sum, left);
}
