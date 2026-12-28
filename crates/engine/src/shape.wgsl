// What needs the depth of the scene: the shade where surfaces meet, the blur of
// what is out of focus, what smooth surfaces mirror, the light that goes from one
// surface to the next and the smear of a moving camera.
struct Shape {
    // From the screen back to the world.
    back: mat4x4f,
    eye: vec4f,
    // x: how strong the contact shade is. y: how far the eye is focused, 0 off.
    // z: how much is mirrored. w: how much light goes between surfaces.
    what: vec4f,
    // From the world to the screen.
    front: mat4x4f,
    // The view before the last step; then in x how much of the movement smears and
    // in y whether the contact shade looks for horizons.
    before: mat4x4f, blur: vec4f,
}
@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var linear: sampler;
@group(0) @binding(2) var depth: texture_depth_2d;
@group(0) @binding(3) var<uniform> shape: Shape;
@group(0) @binding(4) var shade: texture_2d<f32>;
@group(0) @binding(5) var bounced: texture_2d<f32>;
@group(0) @binding(6) var mirrors: texture_2d<f32>;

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

// The shade of `Sky::horizon_contact`: along eight ways over the surface, the
// highest thing seen hides what is under it.
fn horizons(px: vec2i, p: vec3f, n: vec3f, at: vec2f) -> f32 {
    let reach = 1.5;
    let texel = max(distance(p, placed(px + vec2i(1, 0), deep(px))), 0.00001);
    let radius = min(reach / texel, f32(textureDimensions(depth).y) * 0.3);
    let turn = fract(52.9829189 * fract(dot(at, vec2f(0.06711056, 0.00583715))));
    var covered = 0.0;
    for (var way = 0; way < 8; way++) {
        let angle = (f32(way) + turn) * 0.7853982;
        let toward = vec2f(cos(angle), sin(angle)) * radius;
        var high = 0.0;
        for (var i = 0; i < 6; i++) {
            let far = (f32(i) + 0.5) / 6.0;
            let to = seen(px + vec2i(toward * far * far)) - p;
            let away = length(to);
            if away > 0.0001 {
                let near = clamp(1.0 - away * away / (reach * reach), 0.0, 1.0);
                high = max(high, max(dot(n, to / away) - 0.05, 0.0) * near);
            }
        }
        covered += high * high;
    }
    return clamp(1.0 - covered / 8.0 * 1.5 * shape.what.x, 0.0, 1.0);
}

// How open each pixel is: 1 with nothing near it over its surface. One pixel of
// each four is looked at; `apply` spreads them.
// shortcut: 16 samples within 0.7 m; make the reach a choice when a game
// needs another scale.
@fragment fn occlude(v: Out) -> @location(0) vec4f {
    let px = vec2i(v.position.xy) * 2;
    let d = deep(px);
    if d >= 1.0 { return vec4f(1.0); }
    let p = placed(px, d);
    var n = normalize(cross(along(px, p, vec2i(0, 1)), along(px, p, vec2i(1, 0))));
    if dot(n, shape.eye.xyz - p) < 0.0 { n = -n; }
    // `Sky::contact_far`: its last quarter fades out.
    var keep = 1.0;
    if shape.blur.z > 0.0 {
        keep = clamp((shape.blur.z - distance(p, shape.eye.xyz)) / (shape.blur.z * 0.25), 0.0, 1.0);
        if keep == 0.0 { return vec4f(1.0); }
    }
    if shape.blur.y > 0.0 {
        return vec4f(vec3f(mix(1.0, horizons(px, p, n, v.position.xy), keep)), 1.0);
    }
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
    return vec4f(vec3f(clamp(1.0 - covered * 0.6 * shape.what.x * keep, 0.0, 1.0)), 1.0);
}

// The light that what is around a pixel sends to it: the mean of what is seen
// there, more from what it faces and from what is near.
// shortcut: 32 samples within 2 m, and nothing checks what stands between; a
// game that needs light around corners needs probes.
@fragment fn gather(v: Out) -> @location(0) vec4f {
    let px = vec2i(v.position.xy) * 2;
    let d = deep(px);
    if d >= 1.0 { return vec4f(0.0); }
    let p = placed(px, d);
    var n = normalize(cross(along(px, p, vec2i(0, 1)), along(px, p, vec2i(1, 0))));
    if dot(n, shape.eye.xyz - p) < 0.0 { n = -n; }
    let reach = 2.5;
    let texel = max(distance(p, placed(px + vec2i(1, 0), d)), 0.00001);
    let radius = min(reach / texel, f32(textureDimensions(depth).y) * 0.35);
    let turn = fract(52.9829189 * fract(dot(v.position.xy, vec2f(0.06711056, 0.00583715))));
    var light = vec3f(0.0);
    for (var i = 0; i < 32; i++) {
        let far = sqrt((f32(i) + 0.5) / 32.0);
        let angle = f32(i) * 2.39996 + turn * 6.2831853;
        let at = px + vec2i(vec2f(cos(angle), sin(angle)) * far * radius);
        if any(at < vec2i(0)) || any(at >= vec2i(textureDimensions(depth))) || deep(at) >= 1.0 { continue; }
        let to = seen(at) - p;
        let away = length(to);
        if away > 0.0001 {
            let near = clamp(1.0 - away * away / (reach * reach), 0.0, 1.0);
            // Clamped, or a lamp's own bulb speckles everything around it.
            let sent = min(textureLoad(image, at, 0).rgb, vec3f(1.5));
            light += sent * max(dot(n, to / away) - 0.05, 0.0) * near;
        }
    }
    return vec4f(light / 32.0, 1.0);
}

// How blurred a surface at this depth is, from 0 to 1.
fn blurred(px: vec2i) -> f32 {
    let focus = shape.what.y;
    let away = distance(seen(px), shape.eye.xyz);
    return clamp((abs(away - focus) / focus - 0.1) * 1.5, 0.0, 1.0);
}

// The way from where the eye looks through a pixel to a point, in metres.
fn far_at(px: vec2i, p: vec3f) -> f32 {
    return distance(p, placed(px, 0.0));
}

// The pixel over a point of the world, or -1 off the screen.
fn pixel(q: vec3f) -> vec2i {
    let c = shape.front * vec4f(q, 1.0);
    if c.w <= 0.0 { return vec2i(-1); }
    let uv = c.xy / c.w * vec2f(0.5, -0.5) + 0.5;
    if any(uv < vec2f(0.0)) || any(uv >= vec2f(1.0)) { return vec2i(-1); }
    return vec2i(uv * vec2f(textureDimensions(depth)));
}

// How far behind what is seen there a point is: under 0 in front of it.
fn behind(px: vec2i, q: vec3f) -> f32 {
    let d = deep(px);
    if d >= 1.0 { return -1.0; }
    return far_at(px, q) - far_at(px, placed(px, d));
}

// What a smooth surface mirrors at this pixel, and in w how sure it is: it
// walks the mirrored ray until it goes behind something on the screen.
// shortcut: 96 steps that grow, about 35 m; the normal is that of the geometry,
// so a normal map does not bend it and a ball mirrors in facets.
fn mirrored(px: vec2i) -> vec4f {
    let mirror = 1.0 - textureLoad(image, px, 0).a;
    let d = deep(px);
    if mirror < 0.005 || d >= 1.0 { return vec4f(0.0); }
    let p = placed(px, d);
    let way = normalize(p - placed(px, 0.0));
    var n = normalize(cross(along(px, p, vec2i(0, 1)), along(px, p, vec2i(1, 0))));
    if dot(n, way) > 0.0 { n = -n; }
    let ray = reflect(way, n);
    let start = p + n * 0.03;
    var t = 0.0;
    var step = 0.03;
    for (var i = 0; i < 96; i++) {
        let next = t + step;
        let q = start + ray * next;
        let at = pixel(q);
        if at.x < 0 { break; }
        let gone = behind(at, q);
        // Far behind is something in front of the ray, not what it hits.
        if gone > 0.0 && gone < max(0.3, step * 1.5) {
            var low = t;
            var high = next;
            for (var k = 0; k < 8; k++) {
                let middle = (low + high) * 0.5;
                let m = start + ray * middle;
                if behind(pixel(m), m) > 0.0 { high = middle; } else { low = middle; }
            }
            let found = start + ray * high;
            let hit = pixel(found);
            // Still well behind: the ray passed back of a thing, it did not hit it.
            if behind(hit, found) > 0.25 {
                t = next;
                step *= 1.045;
                continue;
            }
            let uv = (vec2f(hit) + 0.5) / vec2f(textureDimensions(depth));
            // It fades toward the edges of the screen, where there is nothing more.
            let edge = min(uv, vec2f(1.0) - uv);
            let fade = clamp(min(edge.x, edge.y) * 10.0, 0.0, 1.0);
            // Four points around, so the edge of what is mirrored is not a staircase.
            let texel = 1.0 / vec2f(textureDimensions(image));
            var color = vec3f(0.0);
            for (var k = 0; k < 4; k++) {
                let side = vec2f(f32(k & 1), f32(k >> 1)) - 0.5;
                color += textureSampleLevel(image, linear, uv + side * texel * 2.0, 0.0).rgb;
            }
            return vec4f(color * 0.25, fade);
        }
        t = next;
        step *= 1.045;
    }
    return vec4f(0.0);
}

// `mirrored` for one pixel of each four: the one that mirrors most, or the edge of
// a smooth surface would lose it. Colors are kept times how sure they are, so that
// `apply` may mix neighbors.
@fragment fn reflect_half(v: Out) -> @location(0) vec4f {
    let first = vec2i(v.position.xy) * 2;
    var px = first;
    var least = textureLoad(image, first, 0).a;
    for (var k = 1; k < 4; k++) {
        let at = min(first + vec2i(k & 1, k >> 1), vec2i(textureDimensions(image)) - 1);
        let alpha = textureLoad(image, at, 0).a;
        if alpha < least {
            least = alpha;
            px = at;
        }
    }
    let found = mirrored(px);
    return vec4f(found.rgb * found.a, found.a);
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
    if shape.what.w > 0.0 {
        // Nine reads apart from each other even out the noise of `gather`.
        let size = vec2f(textureDimensions(bounced));
        var light = vec3f(0.0);
        for (var y = -1; y < 2; y++) {
            for (var x = -1; x < 2; x++) {
                let at = v.uv + vec2f(f32(x), f32(y)) * 2.5 / size;
                light += textureSampleLevel(bounced, linear, at, 0.0).rgb;
            }
        }
        // shortcut: the color of the surface is not kept, so what it returns is
        // taken from how it already looks.
        let returns = clamp(color * 2.0, vec3f(0.0), vec3f(1.0));
        color += light / 9.0 * returns * 8.0 * shape.what.w;
    }
    let mirror = 1.0 - textureLoad(image, px, 0).a;
    if shape.what.z > 0.0 && mirror >= 0.005 {
        let back = textureSampleLevel(mirrors, linear, v.uv, 0.0);
        let shows = min(mirror * shape.what.z, 1.0);
        color = color * (1.0 - shows * back.a) + shows * back.rgb;
    }
    if shape.what.x > 0.0 {
        // Four reads of four each even out the turns of `occlude`.
        let texel = 1.0 / vec2f(textureDimensions(shade));
        var open = 0.0;
        for (var k = 0; k < 4; k++) {
            let side = vec2f(f32(k & 1), f32(k >> 1)) - 0.5;
            open += textureSampleLevel(shade, linear, v.uv + side * texel, 0.0).r;
        }
        // shortcut: the shade dims all the light, the sun's too.
        color *= open / 4.0;
    }
    return vec4f(color, 1.0);
}

// The mean along the way the pixel came on the screen since the last step.
@fragment fn smear(v: Out) -> @location(0) vec4f {
    // The image may be larger than the depth, when TAA built it.
    let px = vec2i(v.uv * vec2f(textureDimensions(depth)));
    let now = textureSampleLevel(image, linear, v.uv, 0.0);
    let old = shape.before * vec4f(placed(px, deep(px)), 1.0);
    if old.w <= 0.0 { return now; }
    var way = (v.uv - (old.xy / old.w * vec2f(0.5, -0.5) + 0.5)) * shape.blur.x;
    // A jump of the camera must not smear the whole screen.
    way *= min(1.0, 0.06 / max(length(way), 0.000001));
    var color = vec3f(0.0);
    for (var i = 0; i < 16; i++) {
        let along = (f32(i) + 0.5) / 16.0 - 0.5;
        color += textureSampleLevel(image, linear, v.uv + way * along, 0.0).rgb;
    }
    return vec4f(color / 16.0, now.a);
}
