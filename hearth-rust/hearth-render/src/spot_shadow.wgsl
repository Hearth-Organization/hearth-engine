// A spot light's shadow map: the scene seen from the light.

struct SpotView { view_proj: mat4x4<f32> };
struct Object {
    model: mat4x4<f32>,
    normal: mat4x4<f32>,
    color: vec4<f32>,
    params: vec4<f32>,
    emissive: vec4<f32>,
};

@group(0) @binding(0) var<uniform> spot_view: SpotView;
@group(1) @binding(0) var<uniform> object: Object;

struct VIn { @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32> };

@vertex
fn vs_spot_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return spot_view.view_proj * object.model * vec4<f32>(v.pos, 1.0);
}
