// What is done to the whole image, after the scene and before text and menus.
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var glow: texture_2d<f32>;
// x: how strong the glow is. y: 1 to smooth the edges. z: the exposure of the
// realistic look, whose scene is light past white; 0 without it. w: how much the
// exposure adapts to `adapted`.
// The second: saturation, contrast and warmth, 0 leaving each as it is. w: how much
// of what `measure` sees now goes into `adapted`.
@group(0) @binding(3) var<uniform> finish_with: array<vec4f, 2>;
// One pixel: how many times the light seen should double to be a middle gray.
@group(0) @binding(4) var adapted: texture_2d<f32>;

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

// Mixed over the value before by its alpha. The mean is of the logarithms, so that a
// small lamp does not darken all.
@fragment fn measure() -> @location(0) vec4f {
    var sum = 0.0;
    for (var y = 0; y < 36; y++) {
        for (var x = 0; x < 64; x++) {
            let light = dot(at((vec2f(f32(x), f32(y)) + 0.5) / vec2f(64.0, 36.0)), vec3f(0.2126, 0.7152, 0.0722));
            sum += log2(clamp(light, 0.0001, 10000.0));
        }
    }
    let doubles = clamp(log2(0.18) - sum / (64.0 * 36.0), -3.0, 3.0);
    return vec4f(doubles, 0.0, 0.0, finish_with[1].w);
}

fn exposure() -> f32 {
    return finish_with[0].z * exp2(finish_with[0].w * textureLoad(adapted, vec2i(0), 0).r);
}

// Only what is near white glows, or past it in the realistic look.
@fragment fn bright(v: Out) -> @location(0) vec4f {
    let c = around(v.uv, 1.0);
    let wide = finish_with[0].z > 0.0;
    let top = max(c.r, max(c.g, c.b)) * select(1.0, exposure(), wide);
    let least = select(0.8, 1.0, wide);
    return vec4f(c * max(top - least, 0.0) / max(top, 0.001) * select(5.0, 1.0, wide), 1.0);
}

@fragment fn down(v: Out) -> @location(0) vec4f {
    return vec4f(around(v.uv, 1.0), 1.0);
}

// The larger image on the screen: each pixel is the mean of those it covers.
@fragment fn shrink(v: Out) -> @location(0) vec4f {
    return vec4f(at(v.uv), 1.0);
}

// Added over the next larger one.
@fragment fn up(v: Out) -> @location(0) vec4f {
    return vec4f(around(v.uv, 0.5), 1.0);
}

fn luma(c: vec3f) -> f32 {
    return dot(c, vec3f(0.299, 0.587, 0.114));
}

// A color as it should look, with the glow. In the realistic look the light of the
// scene goes through a film's tone curve (a fit of ACES) and then to sRGB.
fn seen(uv: vec2f) -> vec3f {
    return corrected(toned(uv));
}

fn corrected(color: vec3f) -> vec3f {
    let by = finish_with[1];
    if all(by.xyz == vec3f(0.0)) { return color; }
    var c = mix(vec3f(luma(color)), color, 1.0 + by.x);
    c = (c - 0.5) * (1.0 + by.y) + 0.5;
    c *= vec3f(1.0 + 0.2 * by.z, 1.0, 1.0 - 0.2 * by.z);
    return clamp(c, vec3f(0.0), vec3f(1.0));
}

fn toned(uv: vec2f) -> vec3f {
    var c = at(uv) + textureSampleLevel(glow, linear, uv, 0.0).rgb * finish_with[0].x * 0.25;
    if finish_with[0].z == 0.0 { return c; }
    c *= exposure();
    c = clamp(c * (2.51 * c + 0.03) / (c * (2.43 * c + 0.59) + 0.14), vec3f(0.0), vec3f(1.0));
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}

// FXAA: blurs along an edge, and nothing where there is none.
fn smoothed(uv: vec2f) -> vec3f {
    let px = 1.0 / vec2f(textureDimensions(image));
    let nw = luma(seen(uv + vec2f(-1.0, -1.0) * px));
    let ne = luma(seen(uv + vec2f(1.0, -1.0) * px));
    let sw = luma(seen(uv + vec2f(-1.0, 1.0) * px));
    let se = luma(seen(uv + vec2f(1.0, 1.0) * px));
    let m = luma(seen(uv));
    let low = min(m, min(min(nw, ne), min(sw, se)));
    let high = max(m, max(max(nw, ne), max(sw, se)));
    var along = vec2f((sw + se) - (nw + ne), (nw + sw) - (ne + se));
    let reduce = max((nw + ne + sw + se) * 0.03125, 0.0078125);
    let scale = 1.0 / (min(abs(along.x), abs(along.y)) + reduce);
    along = clamp(along * scale, vec2f(-8.0), vec2f(8.0)) * px;
    let near = 0.5 * (seen(uv - along / 6.0) + seen(uv + along / 6.0));
    let far = 0.5 * near + 0.25 * (seen(uv - along * 0.5) + seen(uv + along * 0.5));
    return select(far, near, luma(far) < low || luma(far) > high);
}

@fragment fn finish(v: Out) -> @location(0) vec4f {
    if finish_with[0].y > 0.5 { return vec4f(smoothed(v.uv), 1.0); }
    return vec4f(seen(v.uv), 1.0);
}
