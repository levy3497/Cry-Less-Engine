// Puts the vertices of a model in one pose, once for every pass that draws it.
struct Bone { place: mat4x4f, tilt: mat3x3f }
// Of each vertex, what `render.wgsl` reads, then four bones and their weights.
@group(0) @binding(0) var<storage, read> rest: array<f32>;
@group(0) @binding(1) var<storage, read> bones: array<Bone>;
@group(0) @binding(2) var<storage, read_write> posed: array<f32>;
const REST = 20u;
const POSED = 12u;
fn unit(v: vec3f) -> vec3f {
    let size = length(v);
    if size > 0.0 { return v / size; }
    return vec3f(0.0);
}
@compute @workgroup_size(64) fn pose(@builtin(global_invocation_id) id: vec3u) {
    let first = id.x * REST;
    if first + REST > arrayLength(&rest) { return; }
    let to = id.x * POSED;
    let p = vec4f(rest[first], rest[first + 1u], rest[first + 2u], 1.0);
    let n = vec3f(rest[first + 3u], rest[first + 4u], rest[first + 5u]);
    var place = vec3f(0.0);
    var normal = vec3f(0.0);
    var strongest = vec3f(0.0);
    var most = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let weight = rest[first + 16u + i];
        if weight <= 0.0 { continue; }
        let bone = u32(rest[first + 12u + i]);
        place += (bones[bone].place * p).xyz * weight;
        // Unit length, or a shrunken bone would outweigh the others.
        let one = unit(bones[bone].tilt * n);
        normal += one * weight;
        if weight >= most {
            most = weight;
            strongest = one;
        }
    }
    normal = unit(normal);
    // Bones that cancel out: take the strongest one.
    if all(normal == vec3f(0.0)) { normal = strongest; }
    posed[to] = place.x;
    posed[to + 1u] = place.y;
    posed[to + 2u] = place.z;
    posed[to + 3u] = normal.x;
    posed[to + 4u] = normal.y;
    posed[to + 5u] = normal.z;
    for (var i = 6u; i < POSED; i++) {
        posed[to + i] = rest[first + i];
    }
}
