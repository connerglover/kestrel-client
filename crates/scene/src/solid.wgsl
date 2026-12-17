struct View {
    anchor: vec4i,
    x: vec4f, y: vec4f, z: vec4f, w: vec4f,
    sun: vec4f, // direction toward light, ambient
    fog: vec4f, // linear RGB, inverse span (zero disables fog)
    params: vec4f, // directional strength, fog start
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
    return surface(packed,color,origin,vec3f(packed.xyz & vec3u(31)));
}

// One opaque cube per moving block. Split the fixed-point coordinates
// before conversion to float so distant objects stay aligned with terrain.
@vertex fn vs_falling(@location(0) center: vec3i, @location(1) color: vec4f,
                      @builtin(vertex_index) i: u32) -> Surface {
    let face=i/6u;
    let axes=array<vec3i,3>(vec3i(1,0,0),vec3i(0,1,0),vec3i(0,0,1));
    let n=axes[face/2u]*select(-1,1,face%2u==1u);
    let corners=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(1,1),
                               vec2f(0,0),vec2f(1,1),vec2f(0,1));
    let t=corners[i%6u];
    let uv=select(t.yx,t,any(n>vec3i(0)));
    let local=vec3f(center & vec3i(511))/32.0-vec3f(0.5,0,0.5);
    let pos=local+vec3f(max(n,vec3i(0)))+vec3f(abs(n.zxy))*uv.x+vec3f(abs(n.yzx))*uv.y;
    return surface(vec4u(vec3u(n+vec3i(1))<<vec3u(5),0u),color,center>>vec3u(9),pos);
}

// A translucent instance stores just its cell, normal, tint and material.
// Orient both triangles outward using cyclic axes, as in the solid mesher.
@vertex fn vs_blend(@location(0) packed: vec4u, @location(1) color: vec4f,
                     @location(2) origin: vec3i, @builtin(vertex_index) i: u32) -> Surface {
    let n=vec3f((packed.xyz >> vec3u(5)) & vec3u(3))-1.0;
    let u=abs(n.zxy);
    let v=abs(n.yzx);
    let corners=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(1,1),
                               vec2f(0,0),vec2f(1,1),vec2f(0,1));
    let t=corners[i];
    let uv=select(t.yx,t,any(n>vec3f(0.0)));
    let pos=vec3f(packed.xyz & vec3u(31))+max(n,vec3f(0.0))+u*uv.x+v*uv.y;
    return surface(packed,color,origin,pos);
}

fn surface(packed:vec4u,color:vec4f,origin:vec3i,pos:vec3f)->Surface {
    // Split before subtraction. Nearby positions stay exact even at i32 limits.
    let base = camera.anchor.xyz;
    let high = (origin >> vec3u(12)) - (base >> vec3u(12));
    let low = (origin & vec3i(4095)) - (base & vec3i(4095));
    let offset = vec3f(high) * 4096.0 + vec3f(low);
    let p = vec4f(offset * 16.0 + pos, 1.0);
    let clip = vec4f(dot(camera.x, p), dot(camera.y, p), dot(camera.z, p), dot(camera.w, p));
    let normal = vec3f((packed.xyz >> vec3u(5)) & vec3u(3)) - vec3f(1.0);
    let id = packed.w;
    var uv = vec2f(pos.x*normal.z, -pos.y);
    if normal.y!=0.0 { uv=vec2f(pos.x, pos.z*normal.y); }
    if normal.x!=0.0 { uv=vec2f(-pos.z*normal.x, -pos.y); }
    let light = camera.sun.w + camera.params.x * max(dot(normal, camera.sun.xyz), 0.0);
    let linear = select(pow((color.rgb + 0.055) / 1.055, vec3f(2.4)), color.rgb / 12.92, color.rgb <= vec3f(0.04045));
    var illumination=vec3f(light);
    if (packed.x & 128u)!=0u {
        // Color alpha stores one sky and one block nibble. Texture alpha
        // remains independent for both cutouts and blended surfaces.
        let code=u32(round(color.a*255.0));
        let sky=f32(code>>4u)/15.0;
        let block=f32(code&15u)/15.0;
        illumination=max(vec3f(light*(0.06+0.94*sky*sky)),
                         vec3f(1.0,0.68,0.35)*block*block);
    }
    return Surface(clip, linear * illumination, uv, layer_map[id]);
}

fn display_rgb(color:vec3f)->vec3f {
    return select(1.055 * pow(color, vec3f(1.0/2.4)) - 0.055,
                  color * 12.92, color <= vec3f(0.0031308));
}

// Specialize at pipeline creation so a solid-only selection needs no alpha test.
override alpha_test: bool = false;
override translucent: bool = false;
fn tile_color(in: Surface)->vec4f {
    let frame=in.frame;
    if frame.x == 0u { return vec4f(1.0); }
    // Repeat within the tile. Separate layers avoid atlas bleed on edges.
    let dims=vec2i(textureDimensions(tiles,0));
    let xy=clamp(vec2i(fract(in.uv)*vec2f(dims)), vec2i(0), dims-1);
    let first=textureLoad(tiles,xy,i32(frame.x),0);
    if frame.z == 0u || frame.x == frame.y {
        if alpha_test && first.a < 0.5 { discard; }
        return vec4f(first.rgb,select(1.0,first.a,translucent));
    }
    // Mix in encoded byte space. The hardware already decoded the sRGB
    // samples, so restore exact integer codes before weighting them.
    let second=textureLoad(tiles,xy,i32(frame.y),0);
    let alpha=mix(first.a,second.a,f32(frame.z)/f32(frame.w));
    if alpha_test && alpha < 0.5 { discard; }
    let a=vec3u(round(255.0*display_rgb(first.rgb)));
    let b=vec3u(round(255.0*display_rgb(second.rgb)));
    let rgb=vec3f((a*(frame.w-frame.z)+b*frame.z)/frame.w)/255.0;
    let linear=select(pow((rgb+0.055)/1.055,vec3f(2.4)),rgb/12.92,rgb<=vec3f(0.04045));
    return vec4f(linear,select(1.0,alpha,translucent));
}
@fragment fn fs_probe(in: Surface)->@location(0) vec4f {
    return tile_color(in);
}
fn shade(in: Surface) -> vec4f {
    let tile = tile_color(in);
    var rgb = tile.rgb * in.color;
    if camera.fog.w > 0.0 {
        // Fragment position.w is reciprocal clip W. The perspective matrix
        // gives forward distance independent of reversed depth and near/far.
        let t = (1.0 / in.clip.w - camera.params.y) * camera.fog.w;
        rgb = mix(rgb, camera.fog.xyz, smoothstep(0.0, 1.0, t));
    }
    return vec4f(rgb, tile.a);
}
@fragment fn fs(in: Surface) -> @location(0) vec4f {
    return shade(in);
}

// Unorm swap chains do not apply an automatic sRGB transfer function.
@fragment fn fs_display(in: Surface) -> @location(0) vec4f {
    let lit = shade(in);
    return vec4f(display_rgb(lit.rgb), lit.a);
}
