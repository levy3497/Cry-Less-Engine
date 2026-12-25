// Around the effect that the game wrote in `World::effect`.
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
// x: seconds of game time. y, z: size of the image in pixels.
@group(0) @binding(2) var<uniform> info: vec4f;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

// The finished image at a place from 0 to 1, from the top left.
fn color(uv: vec2f) -> vec3f {
    return textureSampleLevel(image, linear, uv, 0.0).rgb;
}
fn time() -> f32 { return info.x; }
fn size() -> vec2f { return info.yz; }

@fragment fn show(v: Out) -> @location(0) vec4f {
    // Every binding is used, whatever the effect leaves out.
    _ = image; _ = linear; _ = info;
    return vec4f(effect(v.uv), 1.0);
}
