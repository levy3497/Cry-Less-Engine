// TAA: each frame is drawn a fraction of a pixel to the side and mixed with the
// ones before, found again where each point has moved them to. With a scene smaller
// than the screen, `upscale` builds the pixels the scene did not have from them.
struct Past {
    // x: how much of this frame. y: pixels of the screen per pixel of the scene.
    mix: vec4f,
    // xy: how far this frame was drawn to the side, as a part of the image.
    jitter: vec4f,
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> past: Past;
@group(0) @binding(4) var history: texture_2d<f32>;
@group(0) @binding(5) var moving: texture_2d<f32>;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

// The movement of the nearest thing around, so that an edge goes with what is in
// front.
fn way(px: vec2i) -> vec2f {
    let last = vec2i(textureDimensions(depth)) - 1;
    var near = 2.0;
    var at = px;
    for (var y = -1; y < 2; y++) {
        for (var x = -1; x < 2; x++) {
            let one = clamp(px + vec2i(x, y), vec2i(0), last);
            let deep = textureLoad(depth, one, 0);
            if deep < near { near = deep; at = one; }
        }
    }
    return textureLoad(moving, at, 0).xy;
}

// The frame before at `uv`, held within the colors now around `px`.
fn held(uv: vec2f, px: vec2i, now: vec3f) -> vec3f {
    var low = now;
    var high = now;
    let last = vec2i(textureDimensions(image)) - 1;
    for (var y = -1; y < 2; y++) {
        for (var x = -1; x < 2; x++) {
            let near = textureLoad(image, clamp(px + vec2i(x, y), vec2i(0), last), 0).rgb;
            low = min(low, near);
            high = max(high, near);
        }
    }
    return clamp(textureSampleLevel(history, linear, uv, 0.0).rgb, low, high);
}

@fragment fn resolve(v: Out) -> @location(0) vec4f {
    let px = vec2i(v.position.xy);
    let now = textureLoad(image, px, 0);
    if past.mix.x >= 1.0 { return now; }
    let uv = v.uv - way(px);
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return now; }
    return vec4f(mix(held(uv, px, now.rgb), now.rgb, past.mix.x), now.a);
}

@fragment fn upscale(v: Out) -> @location(0) vec4f {
    let size = vec2f(textureDimensions(image));
    let at = (v.uv + past.jitter.xy) * size;
    let px = clamp(vec2i(floor(at)), vec2i(0), vec2i(size) - 1);
    let smooth_now = textureSampleLevel(image, linear, v.uv + past.jitter.xy, 0.0);
    if past.mix.x >= 1.0 { return smooth_now; }
    let uv = v.uv - way(px);
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return smooth_now; }
    let now = textureLoad(image, px, 0);
    // How near the sample of this frame fell to this pixel of the screen.
    let far = (at - (vec2f(px) + 0.5)) * past.mix.y;
    let part = min(past.mix.x * past.mix.y * exp(-2.0 * dot(far, far)), 1.0);
    return vec4f(mix(held(uv, px, now.rgb), now.rgb, part), now.a);
}
