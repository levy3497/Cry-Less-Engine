// The depth of a multisampled scene as one value each pixel: that of the first
// sample, for what is drawn and done after the scene.
@group(0) @binding(0) var samples: texture_depth_multisampled_2d;

@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

@fragment fn depth(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
    return textureLoad(samples, vec2i(at.xy), 0);
}
