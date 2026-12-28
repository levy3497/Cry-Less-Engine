// Turns the six pictures of each probe into the light that arrives from each of
// the six ways, weighted as a matte surface takes it.
struct Colors { above: vec4f, below: vec4f }
// 6 pictures of 16 across, one probe under the other.
@group(0) @binding(0) var atlas: texture_2d<f32>;
// The game's, when the w of `above` is 1.
@group(0) @binding(1) var panorama: texture_2d<f32>;
@group(0) @binding(2) var panorama_sampler: sampler;
@group(0) @binding(3) var<uniform> colors: Colors;
@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}
fn sky(d: vec3f) -> vec3f {
    if colors.above.w != 1.0 { return mix(colors.below.rgb, colors.above.rgb, d.y * 0.5 + 0.5); }
    let uv = vec2f(0.5 - atan2(d.x, d.z) / 6.2831853, acos(clamp(d.y, -1.0, 1.0)) / 3.1415927);
    let level = max(f32(textureNumLevels(panorama)) - 3.0, 0.0);
    let c = textureSampleLevel(panorama, panorama_sampler, uv, level).rgb;
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
@fragment fn gather(@builtin(position) at: vec4f) -> @location(0) vec4f {
    var ways = array(vec3f(1.0, 0.0, 0.0), vec3f(-1.0, 0.0, 0.0), vec3f(0.0, 1.0, 0.0),
        vec3f(0.0, -1.0, 0.0), vec3f(0.0, 0.0, 1.0), vec3f(0.0, 0.0, -1.0));
    let toward = ways[u32(at.x)];
    let row = i32(at.y) * 16;
    var light = vec3f(0.0);
    var all = 0.0;
    for (var face = 0; face < 6; face++) {
        let forward = ways[face];
        let up = select(vec3f(0.0, 1.0, 0.0), vec3f(0.0, 0.0, 1.0), face == 2 || face == 3);
        let right = cross(forward, up);
        for (var y = 0; y < 16; y++) {
            for (var x = 0; x < 16; x++) {
                let u = (f32(x) + 0.5) / 8.0 - 1.0;
                let v = 1.0 - (f32(y) + 0.5) / 8.0;
                let d = normalize(forward + right * u + up * v);
                // A texel near a corner covers less of the way around.
                let weight = max(dot(d, toward), 0.0) * pow(1.0 + u * u + v * v, -1.5);
                if weight == 0.0 { continue; }
                var seen = textureLoad(atlas, vec2i(face * 16 + x, row + y), 0);
                if seen.a == 0.0 { seen = vec4f(sky(d), 1.0); }
                light += seen.rgb * weight;
                all += weight;
            }
        }
    }
    return vec4f(light / all, 1.0);
}
