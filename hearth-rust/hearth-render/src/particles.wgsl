// Particles: sprites that always face the camera (sparks, dust, smoke, blood), see-through or glowing.

struct View { view_proj: mat4x4<f32>, right: vec4<f32>, up: vec4<f32> };
@group(0) @binding(0) var<uniform> view: View;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

struct Inst { @location(0) pos_size: vec4<f32>, @location(1) color: vec4<f32>, @location(2) more: vec4<f32> };
struct Out { @builtin(position) clip: vec4<f32>, @location(0) corner: vec2<f32>, @location(1) color: vec4<f32>, @location(2) round: f32 };

@vertex
fn vs_particle(@builtin(vertex_index) i: u32, p: Inst) -> Out {
    var corners = array<vec2<f32>, 6>(vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[i];
    let s = sin(p.more.x);
    let k = cos(p.more.x);
    let r = vec2<f32>(c.x * k - c.y * s, c.x * s + c.y * k);
    let world = p.pos_size.xyz + (view.right.xyz * r.x + view.up.xyz * r.y) * p.pos_size.w * 0.5;
    var o: Out;
    o.clip = view.view_proj * vec4<f32>(world, 1.0);
    o.corner = c;
    o.color = p.color;
    o.round = p.more.y;
    return o;
}

@fragment
fn fs_particle(i: Out) -> @location(0) vec4<f32> {
    let t = textureSample(tex, samp, i.corner * vec2<f32>(0.5, -0.5) + vec2<f32>(0.5));
    var a = i.color.a * t.a;
    if (i.round > 0.5) {
        // A soft round dot when there's no picture.
        let d = length(i.corner);
        a *= clamp(1.0 - d, 0.0, 1.0) * clamp(1.0 - d, 0.0, 1.0) * 1.6;
    }
    return vec4<f32>(i.color.rgb * t.rgb, clamp(a, 0.0, 1.0));
}
