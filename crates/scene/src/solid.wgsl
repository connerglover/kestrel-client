struct View {
    anchor: vec4i,
    x: vec4f, y: vec4f, z: vec4f, w: vec4f,
}
@group(0) @binding(0) var<uniform> camera: View;

@group(1) @binding(0) var tiles: texture_2d_array<f32>;
@group(1) @binding(1) var<uniform> layer_map: array<vec4u,64>;
struct Surface {
    @builtin(position) clip: vec4f,
    @location(0) color: vec3f,
    @location(1) uv:vec2f,
    @location(2) @interpolate(flat) layer:u32,
}

@vertex fn vs(@location(0) pos: vec3f, @location(1) packed: vec4i,
              @location(2) color: vec4f, @location(3) origin: vec3i) -> Surface {
    // Split before subtraction. Nearby positions stay exact even at i32 limits.
    let base = camera.anchor.xyz;
    let high = (origin >> vec3u(12)) - (base >> vec3u(12));
    let low = (origin & vec3i(4095)) - (base & vec3i(4095));
    let offset = vec3f(high) * 4096.0 + vec3f(low);
    let p = vec4f(offset * 16.0 + pos, 1.0);
    let clip = vec4f(dot(camera.x, p), dot(camera.y, p), dot(camera.z, p), dot(camera.w, p));
    let normal = vec3f(packed.xyz);
    let id = u32(packed.w & 255);
    var uv = vec2f(pos.x*normal.z, -pos.y);
    if normal.y!=0.0 { uv=vec2f(pos.x, pos.z*normal.y); }
    if normal.x!=0.0 { uv=vec2f(-pos.z*normal.x, -pos.y); }
    let light = 0.30 + 0.70 * max(dot(normal, normalize(vec3f(-0.4, 0.85, 0.35))), 0.0);
    let linear = select(pow((color.rgb + 0.055) / 1.055, vec3f(2.4)), color.rgb / 12.92, color.rgb <= vec3f(0.04045));
    return Surface(clip, linear * light, uv, layer_map[id / 4u][id % 4u]);
}

fn surface_color(in: Surface)->vec3f {
    if in.layer == 0u { return in.color; }
    // Repeat within the tile. Separate layers avoid atlas bleed on edges.
    let dims=vec2i(textureDimensions(tiles,0));
    let xy=clamp(vec2i(fract(in.uv)*vec2f(dims)), vec2i(0), dims-1);
    return textureLoad(tiles,xy,i32(in.layer),0).rgb * in.color;
}
@fragment fn fs(in: Surface) -> @location(0) vec4f {
    return vec4f(surface_color(in), 1.0);
}

// Unorm swap chains do not apply an automatic sRGB transfer function.
@fragment fn fs_display(in: Surface) -> @location(0) vec4f {
    let color=surface_color(in);
    let display = select(1.055 * pow(color, vec3f(1.0/2.4)) - 0.055,
                         color * 12.92, color <= vec3f(0.0031308));
    return vec4f(display, 1.0);
}
