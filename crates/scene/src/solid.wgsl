struct View {
    anchor: vec4i,
    x: vec4f, y: vec4f, z: vec4f, w: vec4f,
}
@group(0) @binding(0) var<uniform> camera: View;

struct Surface {
    @builtin(position) clip: vec4f,
    @location(0) color: vec3f,
}

@vertex fn vs(@location(0) pos: vec3f, @location(1) normal: vec3f,
              @location(2) color: vec4f, @location(3) origin: vec3i) -> Surface {
    // Split before subtraction. Nearby positions stay exact even at i32 limits.
    let base = camera.anchor.xyz;
    let high = (origin >> vec3u(12)) - (base >> vec3u(12));
    let low = (origin & vec3i(4095)) - (base & vec3i(4095));
    let offset = vec3f(high) * 4096.0 + vec3f(low);
    let p = vec4f(offset * 16.0 + pos, 1.0);
    let clip = vec4f(dot(camera.x, p), dot(camera.y, p), dot(camera.z, p), dot(camera.w, p));
    let light = 0.30 + 0.70 * max(dot(normal, normalize(vec3f(-0.4, 0.85, 0.35))), 0.0);
    let linear = select(pow((color.rgb + 0.055) / 1.055, vec3f(2.4)), color.rgb / 12.92, color.rgb <= vec3f(0.04045));
    return Surface(clip, linear * light);
}

@fragment fn fs(in: Surface) -> @location(0) vec4f {
    return vec4f(in.color, 1.0);
}

// Unorm swap chains do not apply an automatic sRGB transfer function.
@fragment fn fs_display(in: Surface) -> @location(0) vec4f {
    let display = select(1.055 * pow(in.color, vec3f(1.0/2.4)) - 0.055,
                         in.color * 12.92, in.color <= vec3f(0.0031308));
    return vec4f(display, 1.0);
}
