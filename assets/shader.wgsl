struct VertexInput {
    @location(0) position: vec2<f32>,
    @location(1) color: vec3<f32>,
};

struct VertexOutput {
    @builtin(position) Position: vec4<f32>,
    @location(0) v_color: vec3<f32>,
};

// Storage buffer containing an array of model matrices. Each draw/instance
// will index into this array using the built-in instance index.
@group(0) @binding(0)
var<storage, read> models: array<mat4x4<f32>>;

@vertex
fn vs_main(in: VertexInput, @builtin(instance_index) instance_idx: u32) -> VertexOutput {
    var out: VertexOutput;
    let model = models[instance_idx];
    out.Position = model * vec4<f32>(in.position, 0.0, 1.0);
    out.v_color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(in.v_color, 1.0);
}
