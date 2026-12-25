// The game's panorama behind everything: what is seen where there is no object.
struct Back {
    // From the screen back to the world.
    back: mat4x4f,
    // x: 1 for the realistic look, whose scene is light.
    real: vec4f,
}
@group(0) @binding(0) var panorama: texture_2d<f32>;
@group(0) @binding(1) var around: sampler;
@group(0) @binding(2) var<uniform> behind: Back;

struct Out { @builtin(position) position: vec4f, @location(0) screen: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let screen = vec2f(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    return Out(vec4f(screen, 0.0, 1.0), screen);
}

@fragment fn show(v: Out) -> @location(0) vec4f {
    let near = behind.back * vec4f(v.screen, 0.0, 1.0);
    let far = behind.back * vec4f(v.screen, 1.0, 1.0);
    let d = normalize(far.xyz / far.w - near.xyz / near.w);
    let uv = vec2f(0.5 - atan2(d.x, d.z) / 6.2831853, acos(clamp(d.y, -1.0, 1.0)) / 3.1415927);
    var c = textureSampleLevel(panorama, around, uv, 0.0).rgb;
    if behind.real.x == 1.0 {
        c = select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
    }
    return vec4f(c, 1.0);
}
