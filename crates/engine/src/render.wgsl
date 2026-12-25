struct Frame {
    view: mat4x4f,
    // One for each cascade of the sun's shadows. In reach: how far from the eye it
    // goes, then the bias of the depth and the offset along the normal.
    shade: array<mat4x4f, 3>, reach: array<vec4f, 3>,
    // The count of lamps is in w; in that of the sun, 1 when light adds up linearly.
    eye: vec4f,
    sun: vec4f, sun_color: vec4f, ambient: vec4f,
    // Which way a straight view looks; 1 in w when the view is straight.
    look: vec4f,
    // Its color, then in w where it starts; where it ends, 0 without fog.
    fog: vec4f, fog_end: vec4f,
}
// The range is in place.w.
struct Lamp { place: vec4f, color: vec4f }
@group(0) @binding(0) var<uniform> frame: Frame;
// The shadow pass has only this in its place.
@group(0) @binding(0) var<uniform> cascade: mat4x4f;
@group(0) @binding(1) var shadows: texture_depth_2d_array;
@group(0) @binding(2) var compare: sampler_comparison;
@group(0) @binding(3) var<storage, read> lamps: array<Lamp>;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
struct In {
    @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) tint: vec4f,
    @location(4) a: vec4f, @location(5) b: vec4f, @location(6) c: vec4f, @location(7) d: vec4f,
    // w: height of this piece in its object.
    @location(8) color: vec4f,
    // w: roughness.
    @location(9) glow: vec4f,
    // w: 0 none, 1 checker, 2 grid.
    @location(10) pattern: vec4f,
    // Size, then line width.
    @location(11) measure: vec4f,
    // x: 0 when the back of each face is not drawn. y: alpha under this is not.
    // z: how much of what is behind it hides.
    @location(12) sides: vec3f,
}
struct Out {
    @builtin(position) position: vec4f, @location(0) color: vec4f, @location(1) uv: vec2f,
    @location(2) normal: vec3f, @location(3) world: vec3f,
    @location(4) local: vec3f, @location(5) local_normal: vec3f,
    @location(6) @interpolate(flat) glow: vec4f, @location(7) @interpolate(flat) pattern: vec4f,
    @location(8) @interpolate(flat) measure: vec4f, @location(9) @interpolate(flat) sides: vec3f,
}
@vertex fn vs(v: In) -> Out {
    let model = mat4x4f(v.a, v.b, v.c, v.d);
    // Scale is per axis, so normals are divided by it before normalizing.
    let size = vec3f(dot(v.a.xyz, v.a.xyz), dot(v.b.xyz, v.b.xyz), dot(v.c.xyz, v.c.xyz));
    let world = model * vec4f(v.p, 1.0);
    let normal = (model * vec4f(v.n / size, 0.0)).xyz;
    let local = v.p * sqrt(size) + vec3f(0.0, v.color.w, 0.0);
    return Out(frame.view * world, vec4f(v.color.rgb, 1.0) * v.tint, v.uv, normal,
        world.xyz, local, v.n / sqrt(size), v.glow, v.pattern, v.measure, v.sides);
}
struct Cast {
    @builtin(position) position: vec4f, @location(0) uv: vec2f,
    @location(1) alpha: f32, @location(2) @interpolate(flat) cutoff: f32,
}
@vertex fn shadow(v: In) -> Cast {
    let position = cascade * mat4x4f(v.a, v.b, v.c, v.d) * vec4f(v.p, 1.0);
    return Cast(position, v.uv, v.tint.a, v.sides.y);
}
// What is cut out of a surface is cut out of its shadow.
@fragment fn cut(v: Cast) {
    if textureSample(image, image_sampler, v.uv).a * v.alpha < v.cutoff { discard; }
}
// A color as light, and back. Without `linear` both leave it as it is.
fn lit(c: vec3f) -> vec3f {
    if frame.sun.w == 0.0 { return c; }
    return select(pow((c + 0.055) / 1.055, vec3f(2.4)), c / 12.92, c <= vec3f(0.04045));
}
fn shown(c: vec3f) -> vec3f {
    if frame.sun.w == 0.0 { return c; }
    return select(1.055 * pow(c, vec3f(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3f(0.0031308));
}
fn patterned(v: Out, base: vec3f) -> vec3f {
    if v.pattern.w == 0.0 { return base; }
    // Each face uses the two axes that it lies along.
    let side = abs(v.local_normal);
    var at = v.local.xy;
    if side.y > max(side.x, side.z) { at = v.local.xz; } else if side.x > side.z { at = v.local.zy; }
    let size = v.measure.xy;
    var on = false;
    if v.pattern.w == 1.0 {
        let cell = vec2i(floor(at / size));
        on = ((cell.x ^ cell.y) & 1) != 0;
    } else {
        on = any(abs(fract(at / size + 0.5) - 0.5) * size < v.measure.zw * 0.5);
    }
    return select(base, v.pattern.rgb, on);
}
// What a surface returns of a white light: its color, and a highlight if it is smooth.
fn answer(base: vec3f, roughness: f32, normal: vec3f, to_eye: vec3f, to_light: vec3f) -> vec3f {
    let facing = dot(normal, to_light);
    if facing <= 0.0 { return vec3f(0.0); }
    let spread = max(roughness * roughness, 0.05);
    let middle = max(dot(normal, normalize(to_light + to_eye)), 0.0);
    return base * facing + (1.0 - roughness) * pow(middle, 2.0 / (spread * spread));
}
// How much of the sun one cascade lets through.
fn open_in(i: i32, world: vec3f, normal: vec3f) -> f32 {
    let p = (frame.shade[i] * vec4f(world + normal * frame.reach[i].z, 1.0)).xyz;
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    return textureSampleCompareLevel(shadows, compare, uv, i, p.z - frame.reach[i].y);
}
// The nearest cascade that reaches this far. Its last tenth fades into the next
// one, and that of the last one into no shadow.
fn sunlit(world: vec3f, normal: vec3f) -> f32 {
    let away = distance(world, frame.eye.xyz);
    for (var i = 0; i < 3; i++) {
        let fade = clamp((away / frame.reach[i].x - 0.9) * 10.0, 0.0, 1.0);
        if fade == 1.0 { continue; }
        var next = 1.0;
        if fade > 0.0 && i < 2 { next = open_in(i + 1, world, normal); }
        return mix(open_in(i, world, normal), next, fade);
    }
    return 1.0;
}
@fragment fn fs(v: Out, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let texel = textureSample(image, image_sampler, v.uv) * v.color;
    if texel.a < v.sides.y || (!front && v.sides.x == 0.0) { discard; }
    let base = lit(patterned(v, texel.rgb));
    let normal = normalize(v.normal) * select(-1.0, 1.0, front);
    let to_eye = select(normalize(frame.eye.xyz - v.world), -frame.look.xyz, frame.look.w == 1.0);

    let open = sunlit(v.world, normalize(v.normal));
    var light = base * frame.ambient.rgb
        + answer(base, v.glow.w, normal, to_eye, frame.sun.xyz) * frame.sun_color.rgb * open;
    // shortcut: every pixel visits every lamp; sort them by tile when a game has dozens.
    for (var i = 0u; i < u32(frame.eye.w); i++) {
        let away = lamps[i].place.xyz - v.world;
        let distance = max(length(away), 0.0001);
        let fade = clamp(1.0 - distance / lamps[i].place.w, 0.0, 1.0);
        light += answer(base, v.glow.w, normal, to_eye, away / distance)
            * lamps[i].color.rgb * fade * fade;
    }
    var color = shown(light + lit(v.glow.rgb));
    if frame.fog_end.x > 0.0 {
        let away = distance(v.world, frame.eye.xyz) - frame.fog.w;
        let span = max(frame.fog_end.x - frame.fog.w, 0.001);
        color = mix(color, frame.fog.rgb, clamp(away / span, 0.0, 1.0));
    }
    return vec4f(color, v.sides.z);
}
