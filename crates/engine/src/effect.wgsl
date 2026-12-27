// Around a `ScreenPass` that the game wrote.
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
struct Info {
    // Seconds of game time, then the size of the image in pixels.
    clock: vec4f,
    values: vec4f,
    eye: vec4f,
    // From the screen to the world.
    back: mat4x4f,
}
@group(0) @binding(2) var<uniform> info: Info;
@group(0) @binding(3) var deep: texture_depth_2d;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn color(uv: vec2f) -> vec3f {
    return textureSampleLevel(image, linear, uv, 0.0).rgb;
}
fn place(uv: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(deep));
    let pixel = vec2i(clamp(uv * size, vec2f(0.0), size - 1.0));
    let screen = vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), textureLoad(deep, pixel, 0), 1.0);
    let world = info.back * screen;
    return world.xyz / world.w;
}
fn depth(uv: vec2f) -> f32 { return distance(place(uv), info.eye.xyz); }
fn time() -> f32 { return info.clock.x; }
fn size() -> vec2f { return info.clock.yz; }
fn value() -> vec4f { return info.values; }

@fragment fn show(v: Out) -> @location(0) vec4f {
    // Every binding is used, whatever the pass leaves out.
    _ = image; _ = linear; _ = info; _ = deep;
    return vec4f(effect(v.uv), 1.0);
}
