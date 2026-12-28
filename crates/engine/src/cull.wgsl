// Chooses the instances that each view sees, and writes how many of them to draw. The
// chosen ones keep their order, so that the same scene always gives the same image.

// Of an instance, as `INSTANCE_FLOATS` in Rust.
const FLOATS = 36u;
// Instances counted together.
const BLOCK = 256u;
// Of the arguments of a draw.
const WORDS = 5u;

// All but the far one, which the matrix does not tell precisely: the GPU cuts there.
struct View { planes: array<vec4f, 5> }
// A run of instances with the same mesh and textures.
struct Batch {
    first: u32, count: u32,
    // Where in the arguments of its draw the first instance goes.
    start: u32, unused: u32,
    // Around the mesh, before it is placed: center and radius.
    ball: vec4f,
}

// Instances, views, batches and blocks of each view.
@group(0) @binding(0) var<uniform> size: vec4u;
@group(0) @binding(1) var<storage, read> views: array<View>;
@group(0) @binding(2) var<storage, read> batches: array<Batch>;
@group(0) @binding(3) var<storage, read> instances: array<f32>;
// Of each block of each view: how many it sees, then how many are seen before it.
@group(0) @binding(4) var<storage, read_write> sums: array<u32>;
@group(0) @binding(5) var<storage, read_write> chosen: array<f32>;
@group(0) @binding(6) var<storage, read_write> draws: array<u32>;

// The batch of an instance: the last one that starts at it or before.
fn batch_of(i: u32) -> u32 {
    var low = 0u;
    var high = size.z;
    while high - low > 1u {
        let middle = (low + high) / 2u;
        if batches[middle].first <= i { low = middle; } else { high = middle; }
    }
    return low;
}

fn column(i: u32, c: u32) -> vec3f {
    let at = i * FLOATS + c * 4u;
    return vec3f(instances[at], instances[at + 1u], instances[at + 2u]);
}

// In doubt, such as with NaN, it is seen.
fn seen(view: u32, i: u32, ball: vec4f) -> bool {
    let x = column(i, 0u);
    let y = column(i, 1u);
    let z = column(i, 2u);
    let center = x * ball.x + y * ball.y + z * ball.z + column(i, 3u);
    // A little more than it is, for rounding.
    let radius = ball.w * max(length(x), max(length(y), length(z))) * 1.001 + 0.001;
    for (var p = 0u; p < 5u; p++) {
        let plane = views[view].planes[p];
        if dot(plane.xyz, center) + plane.w < -radius { return false; }
    }
    return true;
}

// How many of the instances of a run the view sees.
fn count_seen(view: u32, first: u32, end: u32) -> u32 {
    var found = 0u;
    if first >= end { return found; }
    var batch = batch_of(first);
    for (var i = first; i < end; i++) {
        while batch + 1u < size.z && batches[batch + 1u].first <= i { batch++; }
        if seen(view, i, batches[batch].ball) { found++; }
    }
    return found;
}

@compute @workgroup_size(64) fn count(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= size.y * size.w { return; }
    let first = id.x % size.w * BLOCK;
    sums[id.x] = count_seen(id.x / size.w, first, min(first + BLOCK, size.x));
}

@compute @workgroup_size(1) fn add() {
    var total = 0u;
    let blocks = size.y * size.w;
    for (var i = 0u; i < blocks; i++) {
        let own = sums[i];
        sums[i] = total;
        total += own;
    }
    sums[blocks] = total;
}

@compute @workgroup_size(64) fn place(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= size.y * size.w { return; }
    let view = id.x / size.w;
    let first = id.x % size.w * BLOCK;
    let end = min(first + BLOCK, size.x);
    var slot = sums[id.x];
    var batch = batch_of(first);
    for (var i = first; i < end; i++) {
        while batch + 1u < size.z && batches[batch + 1u].first <= i { batch++; }
        if seen(view, i, batches[batch].ball) {
            for (var f = 0u; f < FLOATS; f++) {
                chosen[slot * FLOATS + f] = instances[i * FLOATS + f];
            }
            slot++;
        }
    }
}

// How many chosen instances come before instance `i` of a view.
fn before(view: u32, i: u32) -> u32 {
    let block = i / BLOCK;
    return sums[view * size.w + block] + count_seen(view, block * BLOCK, i);
}

@compute @workgroup_size(64) fn draw(@builtin(global_invocation_id) id: vec3u) {
    if id.x >= size.y * size.z { return; }
    let view = id.x / size.z;
    let batch = batches[id.x % size.z];
    let first = before(view, batch.first);
    let at = id.x * WORDS;
    draws[at + 1u] = before(view, batch.first + batch.count) - first;
    draws[at + batch.start] = first;
}
