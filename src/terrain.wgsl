struct Camera {
    view_projection: mat4x4<f32>,
    eye: vec4<f32>,
    fog: vec4<f32>,
    settings: vec4<f32>,
};
@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var atlas: texture_2d<f32>;
@group(0) @binding(2) var atlas_sampler: sampler;
struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) world: vec3<f32>,
};
@vertex fn vs_main(@location(0) position: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) color: vec3<f32>) -> VertexOutput {
    var out: VertexOutput;
    out.clip = camera.view_projection * vec4<f32>(position, 1.0);
    out.uv = uv; out.color = color; out.world = position;
    return out;
}
@fragment fn fs_main(v: VertexOutput) -> @location(0) vec4<f32> {
    let pixel = textureSample(atlas, atlas_sampler, v.uv);
    if pixel.a < 0.1 { discard; }
    let distance = length(v.world - camera.eye.xyz);
    let amount = smoothstep(camera.fog.w * 0.7, camera.fog.w, distance);
    // 1.8.9 shades GL_RGBA8 textures in encoded colour space. The Vulkan surface
    // is sRGB, so undo its transfer function here to preserve the original values.
    let encoded = mix(pixel.rgb * v.color, camera.fog.rgb, amount);
    let luma=dot(encoded,vec3<f32>(0.299,0.587,0.114));
    let rgb=clamp(mix(vec3<f32>(luma),encoded,camera.settings.x),vec3<f32>(0.0),vec3<f32>(1.0));
    let linear=select(rgb/12.92,pow((rgb+0.055)/1.055,vec3<f32>(2.4)),rgb>vec3<f32>(0.04045));
    return vec4<f32>(linear, 1.0);
}
