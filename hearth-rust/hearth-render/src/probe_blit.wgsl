// A probe's views made smaller (the blurrier sizes rough surfaces reflect): a 2 x 2 average of the size above.
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

struct Out { @builtin(position) clip: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> Out {
    var o: Out;
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    o.clip = vec4<f32>(xy, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return o;
}

@fragment
fn fs_down(i: Out) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(src, samp, i.uv, 0.0).rgb;
    // no NaN or infinity into the probe
    let ok = (c == c) & (abs(c) < vec3<f32>(1.0e4));
    return vec4<f32>(select(vec3<f32>(0.0), c, ok), 1.0);
}
