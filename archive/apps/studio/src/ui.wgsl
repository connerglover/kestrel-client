// Instances are submitted in presentation order. The scene texture is an
// isolated development backdrop and cannot supply gameplay information.
struct Fragment {
    @builtin(position) position: vec4f,
    @location(0) local: vec2f,
    @location(1) size: vec2f,
    @location(2) rgba: vec4f,
    @location(3) uv: vec2f,
    @location(4) params: vec3f,
    @location(5) @interpolate(flat) radii: vec4f,
    @location(6) @interpolate(flat) end: vec4f,
    @location(7) @interpolate(flat) stroke: vec4f,
    @location(8) @interpolate(flat) direction: vec2f,
}

@vertex fn vs(
    @builtin(vertex_index) i: u32,
    @location(0) clip: vec4f,
    @location(1) pixels: vec4f,
    @location(2) color: vec4f,
    @location(3) end: vec4f,
    @location(4) stroke: vec4f,
    @location(5) direction: vec2f,
    @location(6) tex: vec4f
) -> Fragment {
    let corners = array<vec2f,6>(vec2f(0,0),vec2f(1,0),vec2f(0,1),vec2f(1,0),vec2f(1,1),vec2f(0,1));
    let q = corners[i];
    var o: Fragment;
    o.position=vec4f(clip.xy+clip.zw*q,0,1);
    o.local=(q-0.5)*pixels.xy;
    o.size=pixels.xy;
    o.rgba=color;
    o.uv=tex.xy+tex.zw*q;
    o.radii=tex;
    o.end=end;
    o.stroke=stroke;
    o.direction=direction;
    o.params=vec3f(pixels.zw,q.y);
    return o;
}

@group(2) @binding(0) var hud_sprites: texture_2d<f32>;
@group(3) @binding(0) var fps_image: texture_2d<f32>;
@group(3) @binding(1) var keys_image: texture_2d<f32>;
@group(1) @binding(0) var hud_bitmap: texture_2d<f32>;
@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var photo: texture_2d<f32>;
@group(0) @binding(2) var linear_sample: sampler;
fn srgb_to_linear(rgb:vec3f) -> vec3f {
    return select(pow((rgb + .055)/1.055,vec3f(2.4)),rgb/12.92,rgb<=vec3f(.04045));
}
// Each arc owns its corner square. A radius may cross the midline
// when the adjacent corner is small, so quadrant selection is insufficient.
fn distance_to_box(p:vec2f, half_size:vec2f, r:vec4f) -> f32 {
    let l=half_size+p;
    let h=half_size-p;
    if l.x<r.x && l.y<r.x { return length(l-r.x)-r.x; }
    if h.x<r.y && l.y<r.y { return length(vec2f(h.x,l.y)-r.y)-r.y; }
    if h.x<r.z && h.y<r.z { return length(h-r.z)-r.z; }
    if l.x<r.w && h.y<r.w { return length(vec2f(l.x,h.y)-r.w)-r.w; }
    let d=abs(p)-half_size;
    return length(max(d,vec2f(0.)))+min(max(d.x,d.y),0.);
}
fn background(tex:texture_2d<f32>,mode:u32,f:Fragment) -> vec4f {
    let size=vec2f(textureDimensions(tex));
    let ratio=f.size/size;
    var uv=f.local/f.size+0.5;
    if mode==0u {
        uv=f.local/(size*max(ratio.x,ratio.y))+0.5;
    } else if mode==1u {
        uv=f.local/(size*min(ratio.x,ratio.y))+0.5;
        if any(abs(uv-0.5)>vec2f(0.5)) {return vec4f(0.);}
    } else if mode==3u {
        uv=fract((f.local+f.size*0.5)/size);
    }
    return textureSampleLevel(tex,linear_sample,uv,0.);
}
fn shade(f:Fragment) -> vec4f {
    let dx=dpdx(f.uv)*.25;
    let dy=dpdy(f.uv)*.25;
    if f.params.y > 3.5 {
        // Source UVs are in integer texel space. Clamp each mapped crop independently
        // to avoid bleeding from the next cell at fractional scales.
        let texel=clamp(floor(f.uv),f.radii.xy,f.radii.xy+f.radii.zw-1.);
        if f.params.y > 4.5 {
            return textureLoad(hud_sprites,vec2i(texel),0);
        }
        let mask=textureLoad(hud_bitmap,vec2i(texel),0).r;
        return vec4f(f.rgba.rgb,f.rgba.a*mask);
    }
    if f.params.y > 2.5 {
        let blur=f.params.x;
        let distance=distance_to_box(f.local,f.size*.5-blur,f.radii);
        let extent=max(.5,blur);
        return vec4f(f.rgba.rgb,f.rgba.a*(1.-smoothstep(-extent,extent,distance)));
    }
    if f.params.y > 1.5 {
        let sky=textureSampleLevel(photo,linear_sample,f.uv,0.);
        let brightness=.76+.24*smoothstep(0.,.36,f.params.z)-.28*smoothstep(.62,1.,f.params.z);
        return vec4f(sky.rgb*brightness,1.);
    }
    var coverage=1.;
    if f.params.y > .5 {
        coverage=(textureSampleLevel(atlas,linear_sample,f.uv-dx-dy,0.).r
                +textureSampleLevel(atlas,linear_sample,f.uv+dx-dy,0.).r
                +textureSampleLevel(atlas,linear_sample,f.uv+dx+dy,0.).r
                +textureSampleLevel(atlas,linear_sample,f.uv-dx+dy,0.).r)*.25;
    } else {
        let dist=distance_to_box(f.local,f.size*.5,f.radii);
        coverage=clamp(.5-dist,0.,1.);
        let extent=max(.0001,dot(f.size,abs(f.direction)));
        let t=clamp(.5+dot(f.local,f.direction)/extent,0.,1.);
        var fill=mix(f.rgba,f.end,t);
        var opacity=1.;
        if f.params.y < -0.5 {
            // The integer code occupies the existing kind channel for boxes.
            let code=u32(round(-f.params.y))-1u;
            let mode=(code>>8u)&3u;
            opacity=f32(code&255u)/255.;
            var pixel:vec4f;
            if code<1024u {pixel=background(fps_image,mode,f);}
            else {pixel=background(keys_image,mode,f);}
            let a=pixel.a+fill.a*(1.-pixel.a);
            let rgb=pixel.rgb+fill.rgb*fill.a*(1.-pixel.a);
            fill=vec4f(rgb/max(a,.00001),a);
        }
        let inside=clamp(.5-dist-f.params.x,0.,1.);
        let edge=coverage-inside;
        let alpha=inside*fill.a+edge*f.stroke.a;
        let rgb=inside*fill.rgb*fill.a+edge*f.stroke.rgb*f.stroke.a;
        return vec4f(rgb/max(alpha,.00001),alpha*opacity);
    }
    return vec4f(f.rgba.rgb,coverage*f.rgba.a);
}
@fragment fn fs(f:Fragment)->@location(0) vec4f {return shade(f);}
@fragment fn fs_srgb(f:Fragment)->@location(0) vec4f {
    let c=shade(f);
    return vec4f(srgb_to_linear(c.rgb),c.a);
}
