// SMAA over the finished image, without its diagonals and corners: find the
// edges, follow each to its ends to know the line it stands for, and mix each
// pixel with its neighbor by how much of it is on the other side of that line.
// The areas are worked out here, not read from the usual tables.
@group(0) @binding(0) var image: texture_2d<f32>;
// In `weigh`, the edges; in `blend`, the weights.
@group(0) @binding(1) var found: texture_2d<f32>;

@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let uv = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), 0.0, 1.0);
}

fn inside(t: texture_2d<f32>, at: vec2i) -> vec4f {
    return textureLoad(t, clamp(at, vec2i(0), vec2i(textureDimensions(t)) - 1), 0);
}

// r: an edge with the pixel on the left. g: with the one above.
@fragment fn edges(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let p = vec2i(position.xy);
    let luma = vec3f(0.299, 0.587, 0.114);
    let here = dot(inside(image, p).rgb, luma);
    let left = dot(inside(image, p - vec2i(1, 0)).rgb, luma);
    let up = dot(inside(image, p - vec2i(0, 1)).rgb, luma);
    let change = abs(here - vec2f(left, up));
    return vec4f(step(vec2f(0.08), change), 0.0, 0.0);
}

fn edge(at: vec2i, side: u32) -> bool {
    let size = vec2i(textureDimensions(found));
    if any(at < vec2i(0)) || any(at >= size) { return false; }
    return textureLoad(found, at, 0)[side] > 0.5;
}

// The line of an edge that goes `along` and whose pixels are on the `over` side:
// how much this pixel takes from that side, then how much is taken from it.
// `side` is the channel of this edge; the other one has the edges that cross it.
fn line(p: vec2i, along: vec2i, over: vec2i, side: u32) -> vec2f {
    if !edge(p, side) { return vec2f(0.0); }
    let cross = 1u - side;
    var before = 0;
    var after = 0;
    // shortcut: edges longer than twice this are cut; search in steps of two
    // with a filtered read when a game shows long stairs.
    for (var i = 1; i <= 32; i++) {
        if edge(p - along * (i - 1), cross) || edge(p - along * (i - 1) - over, cross)
            || !edge(p - along * i, side) { break; }
        before = i;
    }
    for (var i = 1; i <= 32; i++) {
        if edge(p + along * i, cross) || edge(p + along * i - over, cross)
            || !edge(p + along * i, side) { break; }
        after = i;
    }
    // Which way each end turns: half a pixel over the edge, or under it.
    let first = p - along * before;
    let past = p + along * (after + 1);
    let h0 = 0.5 * (f32(edge(first - over, cross)) - f32(edge(first, cross)));
    let h1 = 0.5 * (f32(edge(past - over, cross)) - f32(edge(past, cross)));
    let long = f32(before + after + 1);
    var under = 0.0;
    var above = 0.0;
    for (var k = 0; k < 4; k++) {
        // From each end the line reaches the edge at the middle.
        let t = (f32(before) + (f32(k) + 0.5) / 4.0) / long;
        let h = select(h1 * max(2.0 * t - 1.0, 0.0), h0 * (1.0 - 2.0 * t), t < 0.5);
        under += max(-h, 0.0) / 4.0;
        above += max(h, 0.0) / 4.0;
    }
    return vec2f(under, above);
}

// r: from above. g: the one above takes from this. b and a: the same to the left.
@fragment fn weigh(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let p = vec2i(position.xy);
    let flat_one = line(p, vec2i(1, 0), vec2i(0, 1), 1u);
    let upright = line(p, vec2i(0, 1), vec2i(1, 0), 0u);
    return vec4f(flat_one, upright);
}

@fragment fn blend(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let p = vec2i(position.xy);
    let here = inside(found, p);
    let top = here.r;
    let left = here.b;
    let bottom = inside(found, p + vec2i(0, 1)).g;
    let right = inside(found, p + vec2i(1, 0)).a;
    var color = inside(image, p).rgb;
    if max(top, bottom) >= max(left, right) {
        if top + bottom > 0.0 {
            color = color * (1.0 - top - bottom) + inside(image, p - vec2i(0, 1)).rgb * top
                + inside(image, p + vec2i(0, 1)).rgb * bottom;
        }
    } else {
        color = color * (1.0 - left - right) + inside(image, p - vec2i(1, 0)).rgb * left
            + inside(image, p + vec2i(1, 0)).rgb * right;
    }
    return vec4f(color, 1.0);
}
