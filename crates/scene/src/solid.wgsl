struct View {
    anchor: vec4i,
    x: vec4f, y: vec4f, z: vec4f, w: vec4f,
    sun: vec4f, // direction toward light, ambient
    fog: vec4f, // linear RGB, inverse span (zero disables fog)
    params: vec4f, // directional strength, fog start, daylight
}
@group(0) @binding(0) var<uniform> camera: View;

@group(1) @binding(0) var tiles: texture_2d_array<f32>;
struct MaterialTable {
    frames: array<vec4u,256>, // layer, next layer, elapsed ticks, duration
    faces: array<vec4u,256>, // +Y ID, -Y ID, packed sRGB tint or zero, padding
}
@group(1) @binding(1) var<uniform> materials: MaterialTable;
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

// Original low-detail meshes. Each instance has eight independent parts,
// with a separate neck pivot for the head and face. +Z is forward.
struct Part {
    center:vec3f,
    size:vec3f,
    tint:vec3f,
}

fn pilot(part:u32)->Part {
    let shell=vec3f(0.12,0.26,0.35);
    let fabric=vec3f(0.10,0.15,0.22);
    let trim=vec3f(1.0,0.56,0.16);
    let side=select(-1.0,1.0,(part&1u)!=0u);
    switch part {
        case 0u: {return Part(vec3f(0,0.99,0),vec3f(0.46,0.68,0.32),shell);}
        case 1u: {return Part(vec3f(0,1.57,0),vec3f(0.44,0.45,0.43),fabric);}
        case 2u: {return Part(vec3f(0,1.60,0.19),vec3f(0.39,0.135,0.08),trim);}
        case 3u: {return Part(vec3f(0,1.21,0),vec3f(0.49,0.115,0.35),trim);}
        case 4u,5u: {return Part(vec3f(side*0.315,1.0,0),vec3f(0.17,0.62,0.25),shell);}
        default: {return Part(vec3f(side*0.124,0.325,0),vec3f(0.218,0.65,0.25),fabric);}
    }
}

fn animal(part:u32,style:u32)->Part {
    let wool=style==2u;
    let hide=select(select(vec3f(0.43,0.26,0.18),vec3f(0.96,0.89,0.73),wool),
                      vec3f(0.92,0.53,0.42),style==1u);
    let face=select(hide*0.82,vec3f(0.33,0.27,0.24),wool);
    switch part {
        case 0u: {return Part(vec3f(0,0.82,0),vec3f(0.79,0.78,1.16),hide);}
        case 1u: {return Part(vec3f(0,1.01,0.64),vec3f(0.53,0.55,0.48),face);}
        case 2u: {return Part(vec3f(0,0.91,0.89),vec3f(0.40,0.20,0.15),hide*1.12);}
        case 3u: {return Part(vec3f(0,1.16,0.61),vec3f(0.77,0.11,0.16),face);}
        default: {
            let side=select(-0.255,0.255,(part&1u)!=0u);
            let end=select(-0.415,0.415,part>=6u);
            return Part(vec3f(side,0.23,end),vec3f(0.20,0.46,0.22),face);
        }
    }
}

fn rotate_body(v:vec3f, yaw:f32, pitch:f32)->vec3f {
    let y=v.y*cos(pitch)-v.z*sin(pitch);
    let z=v.z*cos(pitch)+v.y*sin(pitch);
    return vec3f(v.x*cos(yaw)-z*sin(yaw),y,v.x*sin(yaw)+z*cos(yaw));
}

@vertex fn vs_actor(@location(0) center:vec3i,@location(1) bytes:vec4u,
                    @builtin(vertex_index) i:u32)->Surface {
    let style=bytes.x&127u;
    let part=i/36u;
    let face=(i%36u)/6u;
    let axes=array<vec3f,3>(vec3f(1,0,0),vec3f(0,1,0),vec3f(0,0,1));
    let n=axes[face/2u]*select(-1.0,1.0,(face&1u)==1u);
    let corners=array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(1,1),
                               vec2f(0,0),vec2f(1,1),vec2f(0,1));
    let t=corners[i%6u]-0.5;
    let uv=select(t.yx,t,any(n>vec3f(0)));
    var shape=pilot(part);
    var pivot=vec3f(0,1.57,0);
    var scale=vec3f(1);
    if style!=0u {
        shape=animal(part,style);
        pivot=vec3f(0,1.01,0.64);
        if style==1u { scale=vec3f(0.90,0.72,0.86); }
    } else if bytes.x>=128u { scale.y=0.86; }
    let head=part==1u || part==2u || (style!=0u && part==3u);
    let angles=vec3f(bytes.yzw)*0.0245436926;
    let yaw=select(angles.x,angles.y,head);
    let pitch=select(0.0,angles.z,head);
    let offset=select(vec3f(0),pivot,head);
    let corner=n*0.5+abs(n.zxy)*uv.x+abs(n.yzx)*uv.y;
    let anchor=rotate_body(offset*scale,angles.x,0);
    let point=rotate_body((shape.center+corner*shape.size-offset)*scale,yaw,pitch);
    let pos=vec3f(center & vec3i(511))/32.0+anchor+point;
    return lit_surface(vec4u(0),vec4f(shape.tint,1),center>>vec3u(9),pos,rotate_body(n,yaw,pitch));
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
    let normal = vec3f((packed.xyz >> vec3u(5)) & vec3u(3)) - vec3f(1.0);
    return lit_surface(packed,color,origin,pos,normal);
}

fn lit_surface(packed:vec4u,color:vec4f,origin:vec3i,pos:vec3f,normal:vec3f)->Surface {
    // Split before subtraction. Nearby positions stay exact even at i32 limits.
    let base = camera.anchor.xyz;
    let high = (origin >> vec3u(12)) - (base >> vec3u(12));
    let low = (origin & vec3i(4095)) - (base & vec3i(4095));
    let offset = vec3f(high) * 4096.0 + vec3f(low);
    let p = vec4f(offset * 16.0 + pos, 1.0);
    let clip = vec4f(dot(camera.x, p), dot(camera.y, p), dot(camera.z, p), dot(camera.w, p));
    let faces = materials.faces[packed.w];
    let id = select(select(packed.w, faces.x, normal.y > 0.0), faces.y, normal.y < 0.0);
    let tint = materials.faces[id].z;
    let rgb = select(color.rgb, unpack4x8unorm(tint).rgb, tint != 0u);
    var uv = vec2f(pos.x*normal.z, -pos.y);
    if normal.y!=0.0 { uv=vec2f(pos.x, pos.z*normal.y); }
    if normal.x!=0.0 { uv=vec2f(-pos.z*normal.x, -pos.y); }
    let light = camera.sun.w + camera.params.x * max(dot(normal, camera.sun.xyz), 0.0);
    let linear = select(pow((rgb + 0.055) / 1.055, vec3f(2.4)), rgb / 12.92, rgb <= vec3f(0.04045));
    // Movers without a sampled light byte use open sky.
    var illumination=vec3f(light*(0.06+0.94*camera.params.z));
    if (packed.x & 128u)!=0u {
        // Color alpha stores one sky and one block nibble. Texture alpha
        // remains independent for both cutouts and blended surfaces.
        let code=u32(round(color.a*255.0));
        let sky=f32(code>>4u)/15.0;
        let block=f32(code&15u)/15.0;
        illumination=max(vec3f(light*(0.06+0.94*sky*sky*camera.params.z)),
                         vec3f(1.0,0.68,0.35)*block*block);
    }
    return Surface(clip, linear * illumination, uv, materials.frames[id]);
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
    // Weight by coverage before converting back to straight alpha. Hidden
    // RGB cannot color an intermediate frame. 255*255*65535 fits in u32.
    let wa=u32(round(255.0*first.a))*(frame.w-frame.z);
    let wb=u32(round(255.0*second.a))*frame.z;
    let rgb=vec3f((a*wa+b*wb)/max(1u,wa+wb))/255.0;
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
