struct View {
    anchor: vec4i,
    x: vec4f, y: vec4f, z: vec4f, w: vec4f,
}
@group(0) @binding(0) var<uniform> camera: View;

@group(1) @binding(0) var tiles: texture_2d_array<f32>;
// Physical start layer, next layer, elapsed ticks and duration per material.
@group(1) @binding(1) var<uniform> layer_map: array<vec4u,256>;
struct Surface {
    @builtin(position) clip: vec4f,
    @location(0) color: vec3f,
    @location(1) uv:vec2f,
    @location(2) @interpolate(flat) frame:vec4u,
}

@vertex fn vs(@location(0) packed: vec4u, @location(1) color: vec4f,
              @location(2) origin: vec3i) -> Surface {
    let pos=vec3f(packed.xyz & vec3u(31));
    // Split before subtraction. Nearby positions stay exact even at i32 limits.
    let base = camera.anchor.xyz;
    let high = (origin >> vec3u(12)) - (base >> vec3u(12));
    let low = (origin & vec3i(4095)) - (base & vec3i(4095));
    let offset = vec3f(high) * 4096.0 + vec3f(low);
    let p = vec4f(offset * 16.0 + pos, 1.0);
    let clip = vec4f(dot(camera.x, p), dot(camera.y, p), dot(camera.z, p), dot(camera.w, p));
    let normal = vec3f(packed.xyz >> vec3u(5)) - vec3f(1.0);
    let id = packed.w;
    var uv = vec2f(pos.x*normal.z, -pos.y);
    if normal.y!=0.0 { uv=vec2f(pos.x, pos.z*normal.y); }
    if normal.x!=0.0 { uv=vec2f(-pos.z*normal.x, -pos.y); }
    let light = 0.30 + 0.70 * max(dot(normal, normalize(vec3f(-0.4, 0.85, 0.35))), 0.0);
    let linear = select(pow((color.rgb + 0.055) / 1.055, vec3f(2.4)), color.rgb / 12.92, color.rgb <= vec3f(0.04045));
    return Surface(clip, linear * light, uv, layer_map[id]);
}

fn display_rgb(color:vec3f)->vec3f {
    return select(1.055 * pow(color, vec3f(1.0/2.4)) - 0.055,
                  color * 12.92, color <= vec3f(0.0031308));
}

// Specialize at pipeline creation so a solid-only selection needs no alpha test.
override alpha_test: bool = false;
fn tile_color(in: Surface)->vec3f {
    let frame=in.frame;
    if frame.x == 0u { return vec3f(1.0); }
    // Repeat within the tile. Separate layers avoid atlas bleed on edges.
    let dims=vec2i(textureDimensions(tiles,0));
    let xy=clamp(vec2i(fract(in.uv)*vec2f(dims)), vec2i(0), dims-1);
    let first=textureLoad(tiles,xy,i32(frame.x),0);
    if frame.z == 0u || frame.x == frame.y {
        if alpha_test && first.a < 0.5 { discard; }
        return first.rgb;
    }
    // Mix in encoded byte space. The hardware already decoded the sRGB
    // samples, so restore exact integer codes before weighting them.
    let second=textureLoad(tiles,xy,i32(frame.y),0);
    if alpha_test && mix(first.a,second.a,f32(frame.z)/f32(frame.w)) < 0.5 { discard; }
    let a=vec3u(round(255.0*display_rgb(first.rgb)));
    let b=vec3u(round(255.0*display_rgb(second.rgb)));
    let rgb=vec3f((a*(frame.w-frame.z)+b*frame.z)/frame.w)/255.0;
    return select(pow((rgb+0.055)/1.055,vec3f(2.4)),rgb/12.92,rgb<=vec3f(0.04045));
}
@fragment fn fs_probe(in: Surface)->@location(0) vec4f {
    return vec4f(tile_color(in),1.0);
}
@fragment fn fs(in: Surface) -> @location(0) vec4f {
    return vec4f(tile_color(in)*in.color, 1.0);
}

// Unorm swap chains do not apply an automatic sRGB transfer function.
@fragment fn fs_display(in: Surface) -> @location(0) vec4f {
    return vec4f(display_rgb(tile_color(in)*in.color), 1.0);
}
