// SPDX-License-Identifier: GPL-3.0-only
struct Vertex {
    @builtin(position) position: vec4f,
    @location(0) @interpolate(flat) color: vec4f,
}

// One instance per clipped rectangle, four corners in triangle-strip order.
@vertex fn vertex(
    @builtin(vertex_index) corner: u32,
    @location(0) bounds: vec4f,
    @location(1) color: vec4f,
) -> Vertex {
    let x = select(bounds.x, bounds.z, (corner & 1u) != 0u);
    let y = select(bounds.y, bounds.w, (corner & 2u) != 0u);
    return Vertex(vec4f(x, y, 0.0, 1.0), vec4f(color.rgb * color.a, color.a));
}

@fragment fn fragment(v: Vertex) -> @location(0) vec4f {
    return v.color;
}
