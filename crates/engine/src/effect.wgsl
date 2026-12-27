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
@group(0) @binding(4) var moving: texture_2d<f32>;
// What the pass wrote in the frame before, when it asks.
@group(0) @binding(5) var earlier: texture_2d<f32>;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn color(uv: vec2f) -> vec3f {
    return textureSampleLevel(image, linear, uv, 0.0).rgb;
}
// Of the pixel of the depth that holds `uv`, from its middle.
fn place(uv: vec2f) -> vec3f {
    let size = vec2f(textureDimensions(deep));
    let pixel = clamp(floor(uv * size), vec2f(0.0), size - 1.0);
    let middle = (pixel + 0.5) / size;
    let at = textureLoad(deep, vec2i(pixel), 0);
    let screen = vec4f(middle * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), at, 1.0);
    let world = info.back * screen;
    return world.xyz / world.w;
}
fn depth(uv: vec2f) -> f32 { return distance(place(uv), info.eye.xyz); }
// From the neighbors in depth: of the face itself, without smoothing.
fn normal(uv: vec2f) -> vec3f {
    let step = 1.0 / vec2f(textureDimensions(deep));
    let at = place(uv);
    // Of each way, the neighbor nearer in space: the other may be past an edge.
    var right = place(uv + vec2f(step.x, 0.0)) - at;
    let left = at - place(uv - vec2f(step.x, 0.0));
    if length(left) < length(right) { right = left; }
    var down = place(uv + vec2f(0.0, step.y)) - at;
    let up = at - place(uv - vec2f(0.0, step.y));
    if length(up) < length(down) { down = up; }
    let way = cross(down, right);
    return way / max(length(way), 1e-20);
}
fn motion(uv: vec2f) -> vec2f {
    let size = vec2f(textureDimensions(moving));
    return textureLoad(moving, vec2i(clamp(uv * size, vec2f(0.0), size - 1.0)), 0).xy;
}
fn previous(uv: vec2f) -> vec3f {
    return textureSampleLevel(earlier, linear, uv, 0.0).rgb;
}
fn time() -> f32 { return info.clock.x; }
fn size() -> vec2f { return info.clock.yz; }
fn value() -> vec4f { return info.values; }

@fragment fn show(v: Out) -> @location(0) vec4f {
    // Every binding is used, whatever the pass leaves out.
    _ = image; _ = linear; _ = info; _ = deep; _ = moving; _ = earlier;
    return vec4f(effect(v.uv), 1.0);
}
