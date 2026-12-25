// What is done to the whole image, after the scene and before text and menus.
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var glow: texture_2d<f32>;
// x: how strong the glow is. y: 1 to smooth the edges.
@group(0) @binding(3) var<uniform> finish_with: vec4f;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn at(uv: vec2f) -> vec3f {
    return textureSampleLevel(image, linear, uv, 0.0).rgb;
}

// The mean of four points around, `reach` texels away.
fn around(uv: vec2f, reach: f32) -> vec3f {
    let d = reach / vec2f(textureDimensions(image));
    return 0.25 * (at(uv + d) + at(uv - d) + at(uv + vec2f(d.x, -d.y)) + at(uv + vec2f(-d.x, d.y)));
}

// Only what is near the brightest there is glows.
@fragment fn bright(v: Out) -> @location(0) vec4f {
    let c = around(v.uv, 1.0);
    let top = max(c.r, max(c.g, c.b));
    return vec4f(c * max(top - 0.8, 0.0) / max(top, 0.001) * 5.0, 1.0);
}

@fragment fn down(v: Out) -> @location(0) vec4f {
    return vec4f(around(v.uv, 1.0), 1.0);
}

// Added over the next larger one.
@fragment fn up(v: Out) -> @location(0) vec4f {
    return vec4f(around(v.uv, 0.5), 1.0);
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.299, 0.587, 0.114));
}

// FXAA: blurs along an edge, and nothing where there is none.
fn smoothed(uv: vec2f) -> vec3f {
    let px = 1.0 / vec2f(textureDimensions(image));
    let nw = luma(at(uv + vec2f(-1.0, -1.0) * px));
    let ne = luma(at(uv + vec2f(1.0, -1.0) * px));
    let sw = luma(at(uv + vec2f(-1.0, 1.0) * px));
    let se = luma(at(uv + vec2f(1.0, 1.0) * px));
    let m = luma(at(uv));
    let low = min(m, min(min(nw, ne), min(sw, se)));
    let high = max(m, max(max(nw, ne), max(sw, se)));
    var along = vec2f((sw + se) - (nw + ne), (nw + sw) - (ne + se));
    let reduce = max((nw + ne + sw + se) * 0.03125, 0.0078125);
    let scale = 1.0 / (min(abs(along.x), abs(along.y)) + reduce);
    along = clamp(along * scale, vec2f(-8.0), vec2f(8.0)) * px;
    let near = 0.5 * (at(uv - along / 6.0) + at(uv + along / 6.0));
    let far = 0.5 * near + 0.25 * (at(uv - along * 0.5) + at(uv + along * 0.5));
    return select(far, near, luma(far) < low || luma(far) > high);
}

@fragment fn finish(v: Out) -> @location(0) vec4f {
    var color: vec3f;
    if finish_with.y > 0.5 { color = smoothed(v.uv); } else { color = at(v.uv); }
    color += textureSampleLevel(glow, linear, v.uv, 0.0).rgb * finish_with.x * 0.25;
    return vec4f(color, 1.0);
}
