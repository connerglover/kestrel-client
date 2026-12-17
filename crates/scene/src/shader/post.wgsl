// Fixed-cost operations. Textures are sampled as linear light through sRGB
// views. Only a final raw UNORM display needs an explicit output transfer.
struct Params {
    grade: vec4f,
    lens: vec4f,
}
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var<uniform> p: Params;

@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let corners = array<vec2f,3>(vec2f(-1,-1),vec2f(3,-1),vec2f(-1,3));
    return vec4f(corners[i],0,1);
}

fn adjacent(pos: vec2i, limit: vec2i) -> vec3f {
    return textureLoad(source,clamp(pos,vec2i(0),limit),0).rgb;
}

@fragment fn fs(@builtin(position) coord: vec4f) -> @location(0) vec4f {
    let xy = vec2i(coord.xy);
    let texel = textureLoad(source,xy,0);
    let size = textureDimensions(source);
    var c = texel.rgb;
    if p.lens.y == 0.0 {
        let lit = c * p.grade.x * vec3f(1.0+p.grade.z*0.18,1.0,1.0-p.grade.z*0.22);
        let gray = dot(lit,vec3f(0.2126,0.7152,0.0722));
        c = mix(vec3f(gray),lit,p.grade.y);
    } else if p.lens.y == 1.0 {
        let last = vec2i(size)-vec2i(1);
        let left = adjacent(xy-vec2i(1,0),last);
        let right = adjacent(xy+vec2i(1,0),last);
        let up = adjacent(xy-vec2i(0,1),last);
        let down = adjacent(xy+vec2i(0,1),last);
        let detail = c - (left+right+up+down)*0.25;
        c += clamp(detail*p.grade.w,vec3f(-0.06),vec3f(0.06));
    } else {
        let centered = coord.xy/vec2f(size)*2.0-1.0;
        c *= 1.0-p.lens.x*smoothstep(0.15,1.85,dot(centered,centered));
    }
    c = clamp(c,vec3f(0),vec3f(1));
    if p.lens.z > 0.0 {
        c = select(1.055*pow(c,vec3f(1.0/2.4))-0.055,c*12.92,c<=vec3f(0.0031308));
    }
    return vec4f(c,texel.a);
}
