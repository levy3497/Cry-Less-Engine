// TAA: each frame is drawn a fraction of a pixel to the side and mixed with the
// ones before, found again where the camera has moved them to.
struct Past {
    // From this frame, as drawn, back to the world.
    back: mat4x4f,
    // This frame and the one before, without the step to the side.
    now: mat4x4f, before: mat4x4f,
    // x: how much of this frame.
    mix: vec4f,
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> past: Past;
@group(0) @binding(4) var history: texture_2d<f32>;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

// shortcut: only the camera is followed; what moves by itself is held back only
// by the colors around it, and may trail. A buffer of velocities would fix it.
@fragment fn resolve(v: Out) -> @location(0) vec4f {
    let px = vec2i(v.position.xy);
    let now = textureLoad(image, px, 0);
    if past.mix.x >= 1.0 { return now; }
    let at = vec4f(v.uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), textureLoad(depth, px, 0), 1.0);
    let world = past.back * at;
    let here = past.now * (world / world.w);
    let there = past.before * (world / world.w);
    if there.w <= 0.0 { return now; }
    let way = (there.xy / there.w - here.xy / here.w) * vec2f(0.5, -0.5);
    let uv = v.uv + way;
    if any(uv < vec2f(0.0)) || any(uv > vec2f(1.0)) { return now; }
    var low = now.rgb;
    var high = now.rgb;
    let last = vec2i(textureDimensions(image)) - 1;
    for (var y = -1; y < 2; y++) {
        for (var x = -1; x < 2; x++) {
            let near = textureLoad(image, clamp(px + vec2i(x, y), vec2i(0), last), 0).rgb;
            low = min(low, near);
            high = max(high, near);
        }
    }
    let old = clamp(textureSampleLevel(history, linear, uv, 0.0).rgb, low, high);
    return vec4f(mix(old, now.rgb, past.mix.x), now.a);
}
