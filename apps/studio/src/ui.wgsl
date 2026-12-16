// Instances are submitted in presentation order. The scene texture is an
// isolated development backdrop and cannot supply gameplay information.
struct Fragment {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) size: vec2f,
    @location(2) rgba: vec4f,
    @location(3) uv: vec2f,
    @location(4) params: vec3f,
}

@vertex fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) clip: vec4f,
    @location(1) pixels: vec4f,
    @location(2) color: vec4f,
    @location(3) tex: vec4f
) -> Fragment {
    let corners = array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(1,0),vec2f(1,1),vec2f(0,1));
    let q = corners[i];
    var o: Fragment;
    o.position=vec4f(clip.xy+clip.zw*q,0,1);
    o.local=(q-0.5)*pixels.xy;
    o.size=pixels.xy;
    o.rgba=color;
    o.uv=tex.xy+tex.zw*q;
    o.params=vec3f(pixels.zw,q.y);
    return o;
}

@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var linear_sample: sampler;
fn srgb_to_linear(rgb:vec3f) -> vec3f {
    return select(pow((rgb + .055)/1.055,vec3f(2.4)),rgb/12.92,rgb<=vec3f(.04045));
}
fn shade(f:Fragment) -> vec4f {
    if f.params.y > 1.5 {
        let sky=textureSampleLevel(photo,linear_sample,f.uv,0.);
        let brightness=.76+.24*smoothstep(0.,.36,f.params.z)-.28*smoothstep(.62,1.,f.params.z);
        return vec4f(sky.rgb*brightness,1.);
    }
    var coverage=1.;
    if f.params.y > .5 {
        coverage=textureSampleLevel(atlas,linear_sample,f.uv,0.).r;
    } else {
        let radius=min(f.params.x,min(f.size.x,f.size.y)*.5);
        let delta=abs(f.local)-f.size*.5+radius;
        let dist=length(max(delta,vec2f(0.)))+min(max(delta.x,delta.y),0.)-radius;
        coverage=clamp(.5-dist,0.,1.);
    }
    return vec4f(f.rgba.rgb,coverage*f.rgba.a);
}
@fragment fn fs(f:Fragment)->@location(0) vec4f {return shade(f);}
@fragment fn fs_srgb(f:Fragment)->@location(0) vec4f {
    let c=shade(f);
    return vec4f(srgb_to_linear(c.rgb),c.a);
}
