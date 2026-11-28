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

struct VIn { @location(0) pos: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) uv: vec2<f32>, @location(3) joints: vec4<u32>, @location(4) weights: vec4<f32> };
struct Bones { m: array<mat4x4<f32>, 128> };
@group(1) @binding(6) var<uniform> bones: Bones;

// Where a vertex's bones have moved it (or as it is, for things that don't bend).
fn bone_matrix(j: vec4<u32>, w: vec4<f32>) -> mat4x4<f32> {
    if (object.params.w < 0.5) {
        return mat4x4<f32>(vec4<f32>(1.0, 0.0, 0.0, 0.0), vec4<f32>(0.0, 1.0, 0.0, 0.0), vec4<f32>(0.0, 0.0, 1.0, 0.0), vec4<f32>(0.0, 0.0, 0.0, 1.0));
    }
    return bones.m[min(j.x, 127u)] * w.x + bones.m[min(j.y, 127u)] * w.y + bones.m[min(j.z, 127u)] * w.z + bones.m[min(j.w, 127u)] * w.w;
}


@vertex
fn vs_spot_shadow(v: VIn) -> @builtin(position) vec4<f32> {
    return spot_view.view_proj * object.model * bone_matrix(v.joints, v.weights) * vec4<f32>(v.pos, 1.0);
}
