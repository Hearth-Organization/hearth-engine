// Debug lines: straight coloured lines in the world (physics shapes, paths, aim lines).

struct View { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> view: View;

struct VIn { @location(0) pos: vec3<f32>, @location(1) color: vec4<f32> };
struct Out { @builtin(position) clip: vec4<f32>, @location(0) color: vec4<f32> };

@vertex
fn vs_line(v: VIn) -> Out {
    var o: Out;
    o.clip = view.view_proj * vec4<f32>(v.pos, 1.0);
    o.color = v.color;
    return o;
}

@fragment
fn fs_line(i: Out) -> @location(0) vec4<f32> {
    return i.color;
}
