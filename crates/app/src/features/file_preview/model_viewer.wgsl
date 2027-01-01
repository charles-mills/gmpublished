struct Uniforms {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
    camera_position: vec4<f32>,
}
@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(1) @binding(0) var base: texture_2d<f32>;
@group(1) @binding(1) var base_sampler: sampler;
@group(1) @binding(2) var<uniform> flags: vec4<u32>;

struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
}

@vertex
fn vs_main(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>,
           @location(2) uv: vec2<f32>) -> Vertex {
    return Vertex(uniforms.view_proj * vec4<f32>(position, 1.0), uv, normal);
}

@fragment
fn fs_main(input: Vertex) -> @location(0) vec4<f32> {
    let texel = textureSample(base, base_sampler, input.uv);
    if flags.y != 0u && texel.a < 0.5 { discard; }
    let alpha = select(texel.a, 1.0, flags.x != 0u || flags.y != 0u);
    let normal = input.normal * inverseSqrt(max(dot(input.normal, input.normal), 1e-8));
    let diffuse = max(dot(normal, normalize(uniforms.light.xyz)), 0.0);
    return vec4<f32>(texel.rgb * mix(uniforms.light.w, 1.0, diffuse), alpha);
}
