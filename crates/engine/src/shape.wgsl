// What needs the depth of the scene: the shade where surfaces meet, and the blur
// of what is out of focus.
struct Shape {
    // From the screen back to the world.
    back: mat4x4f,
    eye: vec4f,
    // x: how strong the contact shade is. y: how far the eye is focused, 0 off.
    what: vec4f,
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> shape: Shape;
@group(0) @binding(4) var shade: texture_2d<f32>;

struct Out { @builtin(position) position: vec4f, @location(0) uv: vec2f }

@vertex fn whole(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Out(vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0), uv);
}

fn deep(px: vec2i) -> f32 {
    return textureLoad(depth, clamp(px, vec2i(0), vec2i(textureDimensions(depth)) - 1), 0);
}

// Where in the world the surface seen at a pixel is.
fn placed(px: vec2i, d: f32) -> vec3f {
    let uv = (vec2f(px) + 0.5) / vec2f(textureDimensions(depth));
    let at = shape.back * vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), d, 1.0);
    return at.xyz / at.w;
}

fn seen(px: vec2i) -> vec3f {
    return placed(px, deep(px));
}

// The difference to the neighbor on the same surface: the shorter of the two.
fn along(px: vec2i, p: vec3f, step: vec2i) -> vec3f {
    let after = seen(px + step) - p;
    let before = p - seen(px - step);
    return select(before, after, dot(after, after) < dot(before, before));
}

// How open each pixel is: 1 with nothing near it over its surface.
// shortcut: 16 samples within 0.7 m; make the reach a choice when a game
// needs another scale.
@fragment fn occlude(v: Out) -> @location(0) vec4f {
    let px = vec2i(v.position.xy);
    let d = deep(px);
    if d >= 1.0 { return vec4f(1.0); }
    let p = placed(px, d);
    var n = normalize(cross(along(px, p, vec2i(0, 1)), along(px, p, vec2i(1, 0))));
    if dot(n, shape.eye.xyz - p) < 0.0 { n = -n; }
    let reach = 0.7;
    let texel = max(distance(p, placed(px + vec2i(1, 0), d)), 0.00001);
    let radius = min(reach / texel, f32(textureDimensions(depth).y) * 0.2);
    // Each pixel turns the spiral its own way; the blur after it evens that out.
    let turn = fract(52.9829189 * fract(dot(v.position.xy, vec2f(0.06711056, 0.00583715))));
    var covered = 0.0;
    for (var i = 0; i < 16; i++) {
        let far = (f32(i) + 0.5) / 16.0;
        let angle = f32(i) * 2.39996 + turn * 6.2831853;
        let to = seen(px + vec2i(vec2f(cos(angle), sin(angle)) * far * radius)) - p;
        let away = length(to);
        if away > 0.0001 {
            covered += max(dot(n, to / away) - 0.1, 0.0) * clamp(1.0 - away * away / (reach * reach), 0.0, 1.0);
        }
    }
    return vec4f(vec3f(clamp(1.0 - covered * 0.6 * shape.what.x, 0.0, 1.0)), 1.0);
}

// How blurred a surface at this depth is, from 0 to 1.
fn blurred(px: vec2i) -> f32 {
    let focus = shape.what.y;
    let away = distance(seen(px), shape.eye.xyz);
    return clamp((abs(away - focus) / focus - 0.1) * 1.5, 0.0, 1.0);
}

@fragment fn apply(v: Out) -> @location(0) vec4f {
    let px = vec2i(v.position.xy);
    var color = textureLoad(image, px, 0).rgb;
    if shape.what.y > 0.0 {
        // A disc as wide as the pixel is out of focus, up to 1.5% of the height.
        let radius = blurred(px) * f32(textureDimensions(depth).y) * 0.015;
        let size = vec2f(textureDimensions(image));
        for (var i = 0; i < 24; i++) {
            let angle = f32(i) * 2.39996;
            let step = vec2f(cos(angle), sin(angle)) * sqrt((f32(i) + 0.5) / 24.0) * radius;
            color += textureSampleLevel(image, linear, v.uv + step / size, 0.0).rgb;
        }
        color /= 25.0;
    }
    if shape.what.x > 0.0 {
        var open = 0.0;
        for (var y = -2; y < 2; y++) {
            for (var x = -2; x < 2; x++) {
                let at = clamp(px + vec2i(x, y), vec2i(0), vec2i(textureDimensions(shade)) - 1);
                open += textureLoad(shade, at, 0).r;
            }
        }
        // shortcut: the shade dims all the light, the sun's too.
        color *= open / 16.0;
    }
    return vec4f(color, 1.0);
}
