// Where each point of the image was in the frame before: `motion` is how far it
// moved since, as a part of the image.
struct Views {
    // As the depth was drawn, and back from it to the world.
    seen: mat4x4f, back: mat4x4f,
    // This frame and the one before, without the step aside of TAA.
    now: mat4x4f, before: mat4x4f,
}
@group(0) @binding(0) var<uniform> views: Views;
@group(0) @binding(1) var depth: texture_depth_2d;

fn moved(here: vec4f, there: vec4f) -> vec4f {
    if here.w <= 0.0 || there.w <= 0.0 { return vec4f(0.0); }
    return vec4f((here.xy / here.w - there.xy / there.w) * vec2f(0.5, -0.5), 0.0, 0.0);
}

@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

@fragment fn camera(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let uv = position.xy / vec2f(textureDimensions(depth));
    let deep = textureLoad(depth, vec2i(position.xy), 0);
    let at = views.back * vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), deep, 1.0);
    let world = at / at.w;
    return moved(views.now * world, views.before * world);
}

struct Thing {
    @builtin(position) position: vec4f,
    @location(0) here: vec4f,
    @location(1) there: vec4f,
}

@vertex fn object(
    @location(0) at: vec3f,
    @location(4) a: vec4f, @location(5) b: vec4f, @location(6) c: vec4f, @location(7) d: vec4f,
    @location(8) e: vec4f, @location(9) f: vec4f, @location(10) g: vec4f, @location(11) h: vec4f,
) -> Thing {
    let world = mat4x4f(a, b, c, d) * vec4f(at, 1.0);
    let was = mat4x4f(e, f, g, h) * vec4f(at, 1.0);
    return Thing(views.seen * world, views.now * world, views.before * was);
}

@fragment fn thing(v: Thing) -> @location(0) vec4f {
    // Behind something else.
    if v.position.z > textureLoad(depth, vec2i(v.position.xy), 0) + 0.00002 { discard; }
    return moved(v.here, v.there);
}
