struct Frame {
    view: mat4x4f,
    // One for each cascade of the sun's shadows. In reach: how far from the eye it
    // goes, then the bias of the depth, the offset along the normal and, with
    // `Sky::fine_shadows`, how much of the map a metre is.
    shade: array<mat4x4f, 5>, reach: array<vec4f, 5>,
    // The count of lamps is in w; in that of the sun, 1 when light adds up linearly.
    eye: vec4f,
    // In the w of the sun's color, 1 for the realistic look; in that of the ambient
    // one, the seconds of the game.
    sun: vec4f, sun_color: vec4f, ambient: vec4f,
    // Which way a straight view looks; 1 in w when the view is straight.
    look: vec4f,
    // Its color, then in w where it starts; where it ends, 0 without fog.
    fog: vec4f, fog_end: vec4f,
    // In w, how soft the sun's shadows are.
    ground: vec4f,
    // Of the probes: the first one, with 1 in w when there are any; the way from
    // one to the next; how many along each axis.
    grid: vec4f, step: vec4f, count: vec4f,
}
// What a surface of the game reads: where in the world and in the object, the
// direction out of it, where in its image, the seconds of the game and `values`.
struct Point {
    world: vec3f, local: vec3f, normal: vec3f, uv: vec2f, time: f32, values: vec4f,
}
// What the light then falls on. Colors are as seen, like `Color`; the normal is of
// the world and of length 1.
struct Surface {
    color: vec3f, alpha: f32, normal: vec3f, roughness: f32, metal: f32, glow: vec3f,
    // How much of the sun passes through from behind or wraps around, by color.
    through: vec3f,
    // How much the edges seen at a slant shine, as cloth does.
    sheen: f32,
}
// Ready looks for a surface of the game to call.
// Small waves that run with the time, over what faces up.
fn as_water(at: Point, base: Surface) -> Surface {
    var s = base;
    var slope = vec2f(0.0);
    var way = vec2f(1.0, 0.3);
    var turns = 1.3;
    for (var i = 0; i < 4; i++) {
        let d = normalize(way);
        slope += d * cos(dot(at.world.xz, d) * turns + at.time * sqrt(9.8 * turns)) * 0.05;
        way = vec2f(0.4 * way.x - 0.9 * way.y, 0.9 * way.x + 0.4 * way.y);
        turns *= 1.8;
    }
    s.normal = normalize(base.normal - vec3f(slope.x, 0.0, slope.y) * max(base.normal.y, 0.0));
    s.roughness = 0.04;
    s.metal = 0.0;
    return s;
}
// Light goes a little into it and comes out red.
fn as_skin(at: Point, base: Surface) -> Surface {
    var s = base;
    s.roughness = 0.55;
    s.metal = 0.0;
    s.through = base.color * vec3f(0.6, 0.25, 0.18);
    return s;
}
// A thin leaf: lit from behind, it shows its color.
fn as_leaf(at: Point, base: Surface) -> Surface {
    var s = base;
    s.roughness = 0.7;
    s.metal = 0.0;
    s.through = base.color * 0.7;
    return s;
}
fn as_cloth(at: Point, base: Surface) -> Surface {
    var s = base;
    s.roughness = 0.95;
    s.metal = 0.0;
    s.sheen = 1.0;
    return s;
}
// One particle of an emitter, as the engine would fly it: where it is and where
// it left from (`origin`), its size in metres, its color (alpha hides it), its age and how
// long it lasts in seconds, a number of its own from 0 to 1, the seconds of the
// game and the `values` of its `Surfaced`.
struct Speck {
    at: vec3f, origin: vec3f, size: f32, color: vec4f, age: f32, life: f32,
    seed: f32, time: f32, values: vec4f,
}
// The game's `fn` takes the place of the one of the same name, see `surface.rs`.
fn surface(at: Point, base: Surface) -> Surface { return base; } // hook
fn particle(p: Speck) -> Speck { return p; } // hook
fn displace(at: Point) -> vec3f { return vec3f(0.0); } // hook
fn relight(at: Point, s: Surface, light: vec3f) -> vec3f { return light; } // hook
// The object's own picture at any place of it, for a surface of the game: the image
// of its `Pattern` or the texture of its model; white without one. Out of the public
// part for it reads a binding, see `surface.rs`.
fn picture(uv: vec2f, level: f32) -> vec4f { return textureSampleLevel(image, image_sampler, uv, level); }
// The range is in place.w; in color.w, 1 + which maps are its, 0 without a shadow.
// The aim is what `narrowed` takes. The top is of the image that a `Spot` throws, longer
// the narrower it is, and in w the layer of the image; 0 without one.
struct Lamp { place: vec4f, color: vec4f, aim: vec4f, top: vec4f }
@group(0) @binding(0) var<uniform> frame: Frame;
// The shadow pass has only this in its place.
@group(0) @binding(0) var<uniform> cascade: Turn;
struct Turn { view: mat4x4f, time: vec4f }
@group(0) @binding(1) var shadows: texture_depth_2d_array;
@group(0) @binding(2) var compare: sampler_comparison;
@group(0) @binding(3) var<storage, read> lamps: array<Lamp>;
// The game's panorama, when the y of `fog_end` is 1.
@group(0) @binding(4) var panorama: texture_2d<f32>;
@group(0) @binding(5) var panorama_sampler: sampler;
// Six maps for each lamp with a shadow, and what each sees.
@group(0) @binding(6) var lamp_shadows: texture_depth_2d_array;
@group(0) @binding(7) var<storage, read> faces: array<mat4x4f>;
// For each of 16 by 9 parts of the screen, where its list of lamps starts and how
// long it is; then the lists.
@group(0) @binding(8) var<storage, read> reaching: array<u32>;
// What was drawn before the glass, for it to bend; one blank pixel until then.
@group(0) @binding(9) var behind: texture_2d<f32>;
// From the world into the box of each mark; `look` is its layer, then its up.
struct Mark { to: mat4x4f, color: vec4f, look: vec4f }
@group(0) @binding(10) var<storage, read> marks: array<Mark>;
@group(0) @binding(11) var layers: texture_2d_array<f32>;
// The marks of each part of the screen, listed as `reaching` lists the lamps.
@group(0) @binding(12) var<storage, read> marked: array<u32>;
// The light at each probe from each of six ways; see `probes.wgsl`.
@group(0) @binding(13) var probes: texture_2d<f32>;
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;
@group(1) @binding(2) var relief: texture_2d<f32>;
// Of a model's file: red is how open to the light around, then roughness and metal.
@group(1) @binding(3) var finish: texture_2d<f32>;
// What it shines by itself; one black pixel when the file has no picture of that.
@group(1) @binding(4) var shining: texture_2d<f32>;
struct In {
    @location(0) p: vec3f, @location(1) n: vec3f, @location(2) uv: vec2f, @location(3) tint: vec4f,
    @location(4) a: vec4f, @location(5) b: vec4f, @location(6) c: vec4f, @location(7) d: vec4f,
    // w: height of this piece in its object.
    @location(8) color: vec4f,
    // w: roughness.
    @location(9) glow: vec4f,
    // w: 0 none, 1 checker, 2 grid, 3 a picture, whose x and y say which, 4 the
    // finish of a model's file, whose x and y are 1 when its map says the roughness
    // and the metal.
    @location(10) pattern: vec4f,
    // Size, then line width.
    @location(11) measure: vec4f,
    // x: 0 when the back of each face is not drawn. y: alpha under this is not; under
    // 0, the alpha of the image mixes it with what is behind.
    // z: how much of what is behind it hides. w: how much of a metal it is.
    @location(12) sides: vec4f,
}
struct Out {
    @builtin(position) position: vec4f, @location(0) color: vec4f, @location(1) uv: vec2f,
    @location(2) normal: vec3f, @location(3) world: vec3f,
    @location(4) local: vec3f, @location(5) local_normal: vec3f,
    @location(6) @interpolate(flat) glow: vec4f, @location(7) @interpolate(flat) pattern: vec4f,
    @location(8) @interpolate(flat) measure: vec4f, @location(9) @interpolate(flat) sides: vec4f,
}
@vertex fn vs(v: In) -> Out { return placed(v); }
fn placed(v: In) -> Out {
    let model = mat4x4f(v.a, v.b, v.c, v.d);
    // Scale is per axis, so normals are divided by it before normalizing.
    let size = vec3f(dot(v.a.xyz, v.a.xyz), dot(v.b.xyz, v.b.xyz), dot(v.c.xyz, v.c.xyz));
    var world = model * vec4f(v.p, 1.0);
    let normal = (model * vec4f(v.n / size, 0.0)).xyz;
    let local = v.p * sqrt(size) + vec3f(0.0, v.color.w, 0.0);
    world += vec4f(displace(Point(world.xyz, local, normalize(normal), v.uv,
        frame.ambient.w, v.measure)), 0.0);
    return Out(frame.view * world, vec4f(v.color.rgb, 1.0) * v.tint, v.uv, normal,
        world.xyz, local, v.n / sqrt(size), v.glow, v.pattern, v.measure, v.sides);
}
// An emitter of `Particles`: the same for every one of its cubes.
struct Emitter {
    @location(0) p: vec3f, @location(1) n: vec3f,
    // w: how large a new one is.
    @location(4) place: vec4f,
    // w: how much each one differs from it, along every axis.
    @location(5) velocity: vec4f,
    // w: how much it is pulled down.
    @location(6) glow: vec4f,
    // The age of the oldest one, the time between two and how long each lasts.
    @location(7) time: vec3f,
    @location(8) seed: u32,
    // How large one ends, how fast it turns, 1 when it adds to what is behind and
    // 1 when the light falls on it.
    @location(9) look: vec4f,
    // The heights of what they may land on, and in w how much they bounce: under 0
    // they go through. Then the x and z where each begins and ends.
    @location(10) tops: vec4f,
    @location(11) first: vec4f, @location(12) second: vec4f, @location(13) third: vec4f,
    // The `values` of the emitter's `Surfaced`.
    @location(14) values: vec4f,
}
// From -1 to 1, the same for the same particle on every computer.
fn scatter(seed: u32) -> f32 {
    var x = seed * 747796405u + 2891336453u;
    x = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    x = (x >> 22u) ^ x;
    return f32(x >> 8u) / 8388608.0 - 1.0;
}
// Where one is, and in w its size.
fn flown(v: Emitter, i: u32, age: f32) -> vec4f {
    let seed = (v.seed + i) * 3u;
    let aside = vec3f(scatter(seed), scatter(seed + 1u), scatter(seed + 2u));
    let way = v.velocity.xyz + aside * v.velocity.w;
    let size = max(v.place.w * mix(1.0, v.look.x, age / v.time.z), 0.001);
    let pull = v.glow.w;
    var at = v.place.xyz + way * age - vec3f(0.0, pull * age * age / 2.0, 0.0);
    if v.tops.w >= 0.0 {
        // The first of them that its path comes down on.
        var rects = array(v.first, v.second, v.third);
        var hit = age;
        var floor = 0.0;
        for (var k = 0; k < 3; k++) {
            let top = v.tops[k] + size / 2.0;
            let fell = v.place.y - top;
            var t = -1.0;
            if pull > 0.0 && fell >= 0.0 {
                t = (way.y + sqrt(way.y * way.y + 2.0 * pull * fell)) / pull;
            } else if pull == 0.0 && way.y < 0.0 && fell >= 0.0 {
                t = fell / -way.y;
            }
            if t < 0.0 || t >= hit { continue; }
            let on = v.place.xz + way.xz * t;
            if all(on >= rects[k].xy) && all(on <= rects[k].zw) {
                hit = t;
                floor = top;
            }
        }
        if hit < age {
            // It goes up again more slowly and, when it comes down, stays.
            let up = v.tops.w * max(pull * hit - way.y, 0.0);
            var flight = 0.0;
            if pull > 0.0 { flight = 2.0 * up / pull; }
            let after = min(age - hit, flight);
            let along = v.place.xz + way.xz * (hit + after * 0.5);
            at = vec3f(along.x, floor + max(up * after - pull * after * after / 2.0, 0.0), along.y);
        }
    }
    return vec4f(at, size);
}
struct Sprite {
    @builtin(position) position: vec4f, @location(0) uv: vec2f, @location(1) world: vec3f,
    @location(2) @interpolate(flat) color: vec4f, @location(3) @interpolate(flat) add: f32,
    @location(4) @interpolate(flat) lit: f32,
}
// One particle, after the game's `particle` had its say.
fn speck(v: Emitter, i: u32, age: f32) -> Speck {
    let one = flown(v, i, age);
    let seed = scatter((v.seed + i) * 3u + 0x20000000u) * 0.5 + 0.5;
    return particle(Speck(one.xyz, v.place.xyz, one.w, vec4f(v.glow.rgb, 1.0), age,
        v.time.z, seed, frame.ambient.w, v.values));
}
// A particle with a picture: a square that faces the camera.
@vertex fn sprite(v: Emitter, @builtin(vertex_index) k: u32,
    @builtin(instance_index) i: u32) -> Sprite {
    let age = v.time.x - f32(i) * v.time.y;
    let part = clamp(age / v.time.z, 0.0, 1.0);
    let one = speck(v, i, age);
    var corners = array(vec2f(-0.5, -0.5), vec2f(0.5, -0.5), vec2f(0.5, 0.5),
        vec2f(-0.5, -0.5), vec2f(0.5, 0.5), vec2f(-0.5, 0.5));
    let corner = corners[k];
    // Upright, unless it spins.
    let own = scatter((v.seed + i) * 3u + 0x40000000u);
    let angle = select(0.0, own * 3.1415927 + sign(own) * v.look.y * age, v.look.y != 0.0);
    let turned = vec2f(corner.x * cos(angle) - corner.y * sin(angle),
        corner.x * sin(angle) + corner.y * cos(angle));
    let right = normalize(vec3f(frame.view[0].x, frame.view[1].x, frame.view[2].x));
    let up = normalize(vec3f(frame.view[0].y, frame.view[1].y, frame.view[2].y));
    let world = one.at + (right * turned.x + up * turned.y) * one.size;
    // A little inside, for the picture repeats past its edges.
    let uv = mix(vec2f(0.01), vec2f(0.99), vec2f(corner.x + 0.5, 0.5 - corner.y));
    let seen = clamp(part * 10.0, 0.0, 1.0) * clamp((1.0 - part) * 3.0, 0.0, 1.0);
    return Sprite(frame.view * vec4f(world, 1.0), uv, world,
        vec4f(one.color.rgb, one.color.a * seen), v.look.z, v.look.w);
}
@fragment fn sprite_color(v: Sprite) -> @location(0) vec4f {
    let texel = textureSample(image, image_sampler, v.uv);
    let alpha = texel.a * v.color.a;
    let real = frame.sun_color.w == 1.0;
    var color = texel.rgb * v.color.rgb;
    if real { color = lit(color); }
    if v.lit > 0.0 {
        // As what faces up, but the lamps reach it from any side: it is thin.
        let up = vec3f(0.0, 1.0, 0.0);
        var falls = frame.ambient.rgb
            + frame.sun_color.rgb * sunlit(v.world, up, frame.ground.w) * 0.8;
        let list = lamps_at(v.world);
        for (var k = 0u; k < list.y; k++) {
            let i = reaching[list.x + k];
            let away = lamps[i].place.xyz - v.world;
            let distance = max(length(away), 0.0001);
            let fade = clamp(1.0 - distance / lamps[i].place.w, 0.0, 1.0);
            let inside = narrowed(i, -away / distance);
            if inside == 0.0 { continue; }
            var open = 1.0;
            let maps = u32(lamps[i].color.w);
            if maps > 0u && fade > 0.0 {
                open = lamp_open(maps - 1u, lamps[i].place.xyz, v.world, up);
            }
            falls += lamps[i].color.rgb * fade * fade * inside * open;
        }
        color *= falls;
        if !real { color = shown(lit(color)); }
    }
    if frame.fog_end.x > 0.0 {
        let away = distance(v.world, frame.eye.xyz) - frame.fog.w;
        let span = max(frame.fog_end.x - frame.fog.w, 0.001);
        var fog = frame.fog.rgb;
        if real { fog = lit(fog); }
        // What adds light is lost in the fog; what covers takes its color.
        color = mix(color, fog * (1.0 - v.add), clamp(away / span, 0.0, 1.0));
    }
    return vec4f(color * alpha, alpha * (1.0 - v.add));
}
@vertex fn spark(v: Emitter, @builtin(instance_index) i: u32) -> Out {
    let one = speck(v, i, v.time.x - f32(i) * v.time.y);
    let at = one.at;
    // A cube cannot be seen through: its alpha shrinks it.
    let size = one.size * clamp(one.color.a, 0.0, 1.0);
    return placed(In(v.p, v.n, vec2f(0.0), vec4f(1.0),
        vec4f(size, 0.0, 0.0, 0.0), vec4f(0.0, size, 0.0, 0.0), vec4f(0.0, 0.0, size, 0.0),
        vec4f(at, 1.0), vec4f(one.color.rgb * v.look.w, 0.0),
        vec4f(one.color.rgb * (1.0 - v.look.w), 1.0), vec4f(0.0),
        vec4f(1.0, 1.0, 0.0, 0.0), vec4f(1.0, 0.0, 1.0, 0.0)));
}
struct Cast {
    @builtin(position) position: vec4f, @location(0) uv: vec2f,
    @location(1) alpha: f32, @location(2) @interpolate(flat) cutoff: f32,
    @location(3) world: vec3f, @location(4) local: vec3f, @location(5) normal: vec3f,
    @location(6) @interpolate(flat) values: vec4f,
}
@vertex fn shadow(v: In) -> Cast {
    let model = mat4x4f(v.a, v.b, v.c, v.d);
    let size = vec3f(dot(v.a.xyz, v.a.xyz), dot(v.b.xyz, v.b.xyz), dot(v.c.xyz, v.c.xyz));
    let world = (model * vec4f(v.p, 1.0)).xyz;
    let normal = normalize((model * vec4f(v.n / size, 0.0)).xyz);
    let local = v.p * sqrt(size) + vec3f(0.0, v.color.w, 0.0);
    let off = displace(Point(world, local, normal, v.uv, cascade.time.x, v.measure));
    var position = cascade.view * model * vec4f(v.p, 1.0);
    position += cascade.view * vec4f(off, 0.0);
    // What mixes with what is behind shades where it hides half of it.
    return Cast(position, v.uv, v.tint.a, select(v.sides.y, 0.5, v.sides.y < 0.0),
        world + off, local, normal, v.measure);
}
// What is cut out of a surface is cut out of its shadow.
@fragment fn cut(v: Cast) {
    let drawn = textureSample(image, image_sampler, v.uv);
    let at = Point(v.world, v.local, v.normal, v.uv, cascade.time.x, v.values);
    let base = Surface(drawn.rgb, drawn.a * v.alpha, v.normal, 1.0, 0.0, vec3f(0.0), vec3f(0.0), 0.0);
    if surface(at, base).alpha < v.cutoff { discard; }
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
// Each face uses the two axes that it lies along.
fn flat_on(v: Out) -> vec2f {
    let side = abs(v.local_normal);
    if side.y > max(side.x, side.z) { return v.local.xz; }
    if side.x > side.z { return v.local.zy; }
    return v.local.xy;
}
// Where a picture of the game is read: upright, and not mirrored, on the walls.
fn tiled(v: Out) -> vec2f {
    let side = abs(v.local_normal);
    var at = flat_on(v);
    if side.y <= max(side.x, side.z) {
        let turn = select(v.local_normal.z, -v.local_normal.x, side.x > side.z);
        at *= vec2f(select(1.0, -1.0, turn < 0.0), -1.0);
    }
    // With a surface of the game, the size is in the pattern and `measure` its values.
    return at / select(v.measure.xy, vec2f(v.pattern.z), v.pattern.z > 0.0) + 0.5;
}
fn patterned(v: Out, base: vec3f) -> vec3f {
    if v.pattern.w == 0.0 || v.pattern.w >= 3.0 { return base; }
    let at = flat_on(v);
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
// The same of a physical material: GGX, and a metal has no color but its mirror.
fn physical(base: vec3f, roughness: f32, metal: f32, n: vec3f, v: vec3f, l: vec3f) -> vec3f {
    let nl = dot(n, l);
    if nl <= 0.0 { return vec3f(0.0); }
    let a = max(roughness * roughness, 0.045);
    let h = normalize(l + v);
    let nh = max(dot(n, h), 0.0);
    let nv = max(dot(n, v), 0.001);
    let d = nh * nh * (a * a - 1.0) + 1.0;
    let k = a * 0.5;
    let seen = 0.25 / ((nl * (1.0 - k) + k) * (nv * (1.0 - k) + k));
    let f0 = mix(vec3f(0.04), base, metal);
    let f = f0 + (1.0 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    // A light of 1 shows a white matte surface as white, so there is no 1/pi.
    return (base * (1.0 - metal) * (1.0 - f) + f * (a * a / (d * d)) * seen) * nl;
}
// The panorama in a direction, as light; the higher the level, the more blurred.
fn skyward(d: vec3f, level: f32) -> vec3f {
    let uv = vec2f(0.5 - atan2(d.x, d.z) / 6.2831853, acos(clamp(d.y, -1.0, 1.0)) / 3.1415927);
    return lit(textureSampleLevel(panorama, panorama_sampler, uv, level).rgb);
}
// The light of the probes around a point, for a surface that faces `n`; in w, how
// much of it counts, which fades out over one step past the box.
fn probed(world: vec3f, n: vec3f) -> vec4f {
    if frame.grid.w == 0.0 { return vec4f(0.0); }
    let last = frame.count.xyz - 1.0;
    var at = (world - frame.grid.xyz) / frame.step.xyz;
    let past = max(max(-at, at - last), vec3f(0.0));
    let part = clamp(1.0 - max(past.x, max(past.y, past.z)), 0.0, 1.0);
    if part == 0.0 { return vec4f(0.0); }
    at = clamp(at, vec3f(0.0), last);
    let low = max(min(floor(at), last - 1.0), vec3f(0.0));
    let along = at - low;
    let square = n * n;
    let side = vec3i(select(vec3i(0, 2, 4), vec3i(1, 3, 5), n < vec3f(0.0)));
    var light = vec3f(0.0);
    var all = 0.0;
    for (var k = 0u; k < 8u; k++) {
        let next = vec3f(vec3u(k, k >> 1u, k >> 2u) & vec3u(1u));
        let probe = min(low + next, last);
        let toward = frame.grid.xyz + probe * frame.step.xyz - world;
        // One behind the surface may be on the other side of a wall: it counts little.
        let facing = dot(toward / max(length(toward), 0.0001), n) * 0.5 + 0.5;
        let share = mix(1.0 - along, along, next);
        let weight = share.x * share.y * share.z * (facing * facing + 0.02);
        let row = i32(probe.x + frame.count.x * (probe.y + frame.count.y * probe.z));
        light += weight * (square.x * textureLoad(probes, vec2i(side.x, row), 0).rgb
            + square.y * textureLoad(probes, vec2i(side.y, row), 0).rgb
            + square.z * textureLoad(probes, vec2i(side.z, row), 0).rgb);
        all += weight;
    }
    return vec4f(light / max(all, 0.0001), part);
}
// How much of the light from all around reaches a point under what stands over
// it, seen in the last map. In the x of its `reach`, how much `Sky::sky_shade`
// takes.
fn under_sky(world: vec3f, n: vec3f) -> f32 {
    let much = frame.reach[4].x;
    if much == 0.0 { return 1.0; }
    // Off its own surface, or a wall would shade itself.
    let p = (frame.shade[4] * vec4f(world + n * 0.3, 1.0)).xyz;
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    let inside = min(uv, 1.0 - uv);
    let fade = clamp(min(inside.x, inside.y) * 10.0, 0.0, 1.0);
    if fade == 0.0 { return 1.0; }
    let reach = 1.5 * frame.reach[4].w;
    var open = 0.0;
    for (var k = 0; k < 24; k++) {
        let angle = f32(k) * 2.39996;
        let step = vec2f(cos(angle), sin(angle)) * sqrt((f32(k) + 0.5) / 24.0) * reach;
        open += textureSampleCompareLevel(shadows, compare, uv + step, 4, p.z - frame.reach[4].y);
    }
    // A third is left to what comes from the sides and bounces.
    return 1.0 - 0.67 * much * fade * (1.0 - open / 24.0);
}
// What is seen from the middle of the box of the probes along the mirrored ray
// `d` from a point, where it leaves the box; w is 0 where only the sky is. The
// six pictures, of 128, are under the rows of the probes, as `probes.wgsl`
// takes them.
fn captured(world: vec3f, d: vec3f) -> vec4f {
    let low = frame.grid.xyz;
    let high = low + frame.step.xyz * (frame.count.xyz - 1.0);
    let way = select(d, vec3f(0.00001), abs(d) < vec3f(0.00001));
    let ends = max((low - world) / way, (high - world) / way);
    let to = world + way * max(min(ends.x, min(ends.y, ends.z)), 0.0) - (low + high) * 0.5;
    let size = abs(to);
    var face = select(4, 5, to.z < 0.0);
    var forward = vec3f(0.0, 0.0, sign(to.z));
    var up = vec3f(0.0, 1.0, 0.0);
    if size.x >= max(size.y, size.z) {
        face = select(0, 1, to.x < 0.0);
        forward = vec3f(sign(to.x), 0.0, 0.0);
    } else if size.y >= size.z {
        face = select(2, 3, to.y < 0.0);
        forward = vec3f(0.0, sign(to.y), 0.0);
        up = vec3f(0.0, 0.0, 1.0);
    }
    let along = max(dot(to, forward), 0.00001);
    let uv = vec2f(dot(to, cross(forward, up)), -dot(to, up)) / along;
    let at = clamp(uv * 64.0 + 63.5, vec2f(0.0), vec2f(127.0));
    let first = vec2i(at);
    let part = fract(at);
    let corner = vec2i(face * 128, i32(frame.step.w));
    var seen = vec4f(0.0);
    for (var k = 0; k < 4; k++) {
        let next = vec2i(k & 1, k >> 1);
        let share = mix(1.0 - part, part, vec2f(next));
        let texel = textureLoad(probes, corner + min(first + next, vec2i(127)), 0);
        let solid = min(texel.a * 255.0, 1.0);
        seen += vec4f(texel.rgb, 1.0) * solid * share.x * share.y;
    }
    return vec4f(seen.rgb / max(seen.w, 0.0001), seen.w);
}
// What reaches a surface from all around: the ambient light from above, the
// ground's from below, and on smooth surfaces the line between them, mirrored.
fn around(world: vec3f, base: vec3f, roughness: f32, metal: f32, n: vec3f, v: vec3f) -> vec3f {
    var soft = mix(frame.ground.rgb, frame.ambient.rgb, n.y * 0.5 + 0.5);
    let back = reflect(-v, n);
    let sky = clamp(back.y / (roughness + 0.05) * 0.5 + 0.5, 0.0, 1.0);
    var mirrored = mix(frame.ground.rgb, frame.ambient.rgb, sky);
    if frame.fog_end.y == 1.0 {
        // shortcut: the small levels stand for the light from all around; filter
        // the panorama properly when a game shows that it is not enough.
        let blurred = max(f32(textureNumLevels(panorama)) - 3.0, 0.0);
        soft = skyward(n, blurred);
        mirrored = skyward(back, roughness * blurred);
    }
    soft *= under_sky(world, n);
    let near = probed(world, n);
    soft = mix(soft, near.rgb, near.w);
    // Sharp on a smooth surface, the light of the probes on a rough one.
    if frame.step.w > 0.0 && near.w > 0.0 {
        let seen = captured(world, back);
        let room = mix(seen.rgb, probed(world, back).rgb, roughness);
        mirrored = mix(mirrored, room, near.w * seen.w);
    }
    let f0 = mix(vec3f(0.04), base, metal);
    let grazing = max(vec3f(1.0 - roughness), f0) - f0;
    let f = f0 + grazing * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    return base * (1.0 - metal) * soft + f * mirrored * (1.0 - roughness * 0.5);
}
// The normal a map asks for, with the axes of the texture found from how it and
// the place change between pixels.
fn bumped(n: vec3f, world: vec3f, uv: vec2f, map: vec3f) -> vec3f {
    let across = dpdx(world);
    let down = dpdy(world);
    let over = cross(down, n);
    let under = cross(n, across);
    let u = over * dpdx(uv).x + under * dpdy(uv).x;
    let v = over * dpdx(uv).y + under * dpdy(uv).y;
    let longest = max(dot(u, u), dot(v, v));
    if longest == 0.0 { return n; }
    let scale = inverseSqrt(longest);
    let facing = sign(dot(across, over));
    return normalize(mat3x3f(u * scale * facing, -v * scale * facing, n) * (map * 2.0 - 1.0));
}
// How many metres above the surface what shades it is, or -1 with nothing near.
// Only by comparisons, which every graphics API allows on a map of shadows.
fn occluder(i: i32, uv: vec2f, at: f32, reach: f32) -> f32 {
    // The depth that one metre is: the bias is 8 cm of it.
    let metre = frame.reach[i].y / 0.08;
    var above = array<f32, 5>(0.0, 0.3, 1.2, 4.0, 12.0);
    var first = 0.0;
    var gap = 0.0;
    for (var n = 0; n < 5; n++) {
        var shaded = 0.0;
        for (var k = 0; k < 8; k++) {
            let angle = f32(k) * 2.39996;
            let step = vec2f(cos(angle), sin(angle)) * sqrt((f32(k) + 0.5) / 8.0) * reach;
            shaded += 1.0 - textureSampleCompareLevel(shadows, compare, uv + step, i, at - above[n] * metre);
        }
        if n == 0 {
            if shaded == 0.0 { return -1.0; }
            first = shaded;
        } else {
            gap += (above[n] - above[n - 1]) * min(shaded / first, 1.0);
        }
    }
    return gap;
}
// How much of the sun one cascade lets through.
fn open_in(i: i32, world: vec3f, normal: vec3f, soft: f32) -> f32 {
    let p = (frame.shade[i] * vec4f(world + normal * frame.reach[i].z, 1.0)).xyz;
    let uv = p.xy * vec2f(0.5, -0.5) + 0.5;
    let at = p.z - frame.reach[i].y;
    if soft == 0.0 { return textureSampleCompareLevel(shadows, compare, uv, i, at); }
    // Without `Sky::fine_shadows` the softness is in texels, so it is wider in the
    // far cascades. With it, in metres, and wider the farther what shades is.
    var reach = soft * 7.0 / f32(textureDimensions(shadows).x);
    let metre = frame.reach[i].w;
    if metre > 0.0 {
        let gap = occluder(i, uv, at, soft * 0.25 * metre);
        if gap < 0.0 { return 1.0; }
        reach = max(soft * (0.02 + 0.03 * gap) * metre, 1.5 / f32(textureDimensions(shadows).x));
    }
    var lit = 0.0;
    for (var k = 0; k < 16; k++) {
        let angle = f32(k) * 2.39996;
        let step = vec2f(cos(angle), sin(angle)) * sqrt((f32(k) + 0.5) / 16.0) * reach;
        lit += textureSampleCompareLevel(shadows, compare, uv + step, i, at);
    }
    return lit / 16.0;
}
// The nearest cascade that reaches this far. Its last tenth fades into the next
// one, and that of the last one into no shadow.
fn sunlit(world: vec3f, normal: vec3f, soft: f32) -> f32 {
    let away = distance(world, frame.eye.xyz);
    for (var i = 0; i < 4; i++) {
        let fade = clamp((away / frame.reach[i].x - 0.9) * 10.0, 0.0, 1.0);
        if fade == 1.0 { continue; }
        var next = 1.0;
        if fade > 0.0 && i < 3 && frame.reach[min(i + 1, 3)].x > frame.reach[i].x { next = open_in(i + 1, world, normal, soft); }
        return mix(open_in(i, world, normal, soft), next, fade);
    }
    return 1.0;
}
// Whether the lamp in the maps `slot` reaches this point.
fn lamp_open(slot: u32, lamp: vec3f, world: vec3f, normal: vec3f) -> f32 {
    let away = distance(world, lamp);
    // Off the surface by some texels, which grow with the distance, and toward the lamp.
    let texel = 2.0 * away / f32(textureDimensions(lamp_shadows).x);
    let at = world + normal * (0.01 + (1.5 + 6.0 * min(frame.ground.w, 1.0)) * texel) + normalize(lamp - world) * 0.02;
    let way = at - lamp;
    let size = abs(way);
    var face = select(4u, 5u, way.z < 0.0);
    if size.x >= max(size.y, size.z) {
        face = select(0u, 1u, way.x < 0.0);
    } else if size.y >= size.z {
        face = select(2u, 3u, way.y < 0.0);
    }
    let layer = slot * 6u + face;
    let p = faces[layer] * vec4f(at, 1.0);
    let uv = p.xy / p.w * vec2f(0.5, -0.5) + 0.5;
    // Some texels around, or the edge is a staircase; more with `Sky::soft`, up to
    // the rim that each map has beyond its face of the cube.
    let size_of_map = f32(textureDimensions(lamp_shadows).x);
    let reach = (1.5 + 6.0 * min(frame.ground.w, 1.0)) / size_of_map;
    // The hard edge is narrow: half of the reads cover it.
    let reads = select(16, 8, frame.ground.w == 0.0);
    var lit = 0.0;
    for (var k = 0; k < reads; k++) {
        let angle = f32(k) * 2.39996;
        let step = vec2f(cos(angle), sin(angle)) * sqrt((f32(k) + 0.5) / f32(reads)) * reach;
        lit += textureSampleCompareLevel(lamp_shadows, compare, uv + step, i32(layer), p.z / p.w);
    }
    return lit / f32(reads);
}
// The color of a surface with the marks that lie on it.
fn painted(base: vec3f, world: vec3f, normal: vec3f, across: vec3f, down: vec3f) -> vec3f {
    let p = frame.view * vec4f(world, 1.0);
    let at = p.xy / p.w * vec2f(0.5, -0.5) + 0.5;
    let part = vec2u(clamp(at * vec2f(16.0, 9.0), vec2f(0.0), vec2f(15.0, 8.0)));
    let tile = (part.y * 16u + part.x) * 2u;
    var color = base;
    for (var k = 0u; k < marked[tile + 1u]; k++) {
        let i = marked[marked[tile] + k];
        let inside = (marks[i].to * vec4f(world, 1.0)).xyz;
        if any(abs(inside) > vec3f(0.5)) || dot(normal, marks[i].look.yzw) < 0.3 { continue; }
        let x = (marks[i].to * vec4f(across, 0.0)).xz;
        let y = (marks[i].to * vec4f(down, 0.0)).xz;
        let ink = textureSampleGrad(layers, image_sampler, 0.5 - inside.xz,
            i32(marks[i].look.x), -x, -y) * marks[i].color;
        color = mix(color, lit(ink.rgb), ink.a);
    }
    return color;
}
// The part of the screen, of 16 by 9, that a point is in.
fn screen_part(world: vec3f) -> u32 {
    let p = frame.view * vec4f(world, 1.0);
    let at = p.xy / p.w * vec2f(0.5, -0.5) + 0.5;
    let part = vec2u(clamp(at * vec2f(16.0, 9.0), vec2f(0.0), vec2f(15.0, 8.0)));
    return part.y * 16u + part.x;
}
// Where the lamps that may reach a point, or anything between it and the eye, are
// listed: the first and how many.
fn near_lamps(world: vec3f) -> vec2u {
    let i = screen_part(world) * 2u;
    return vec2u(reaching[i], reaching[i + 1u]);
}
// The same for the point alone: the list of its shell around the eye.
fn lamps_at(world: vec3f) -> vec2u {
    let shell = u32(min(log2(max(distance(world, frame.eye.xyz), 1.0)), 7.0));
    let i = 288u + (screen_part(world) * 8u + shell) * 2u;
    return vec2u(reaching[i], reaching[i + 1u]);
}
// How much of a lamp goes this way from it: all, but for a `Spot`.
fn narrowed(i: u32, way: vec3f) -> f32 {
    return clamp(dot(lamps[i].aim.xyz, way) - lamps[i].aim.w, 0.0, 1.0);
}
// What the image of a `Spot` lets through this way from the lamp; all without one.
fn thrown(i: u32, way: vec3f) -> vec3f {
    let top = lamps[i].top;
    if top.w == 0.0 { return vec3f(1.0); }
    let ahead = normalize(lamps[i].aim.xyz);
    let at = vec2f(dot(way, cross(ahead, top.xyz)), -dot(way, top.xyz)) / max(dot(way, ahead), 0.001);
    let edge = 0.5 / f32(textureDimensions(layers).x);
    let uv = clamp(at * 0.5 + 0.5, vec2f(edge), vec2f(1.0 - edge));
    let ink = textureSampleLevel(layers, image_sampler, uv, i32(top.w), 0.0);
    return lit(ink.rgb) * ink.a;
}
// The light that the air between the eye and a point sends to the eye.
fn aired(world: vec3f, pixel: vec2f) -> vec3f {
    let way = world - frame.eye.xyz;
    let far = min(length(way), frame.reach[3].x);
    let to = way / max(length(way), 0.0001);
    let thick = frame.fog_end.w;
    let turn = fract(52.9829189 * fract(dot(pixel, vec2f(0.06711056, 0.00583715))));
    var open = 0.0;
    for (var i = 0; i < 32; i++) {
        let at = frame.eye.xyz + to * far * ((f32(i) + turn) / 32.0);
        // One read: the 32 samples along the way already soften the edge.
        open += sunlit(at, vec3f(0.0), 0.0);
    }
    // More toward the sun, as in real mist.
    let ahead = pow(max(dot(to, frame.sun.xyz), 0.0), 4.0);
    var light = frame.sun_color.rgb * (open / 32.0)
        * (1.0 - exp(-far * thick * 0.03)) * (0.6 + ahead);
    let list = near_lamps(world);
    for (var k = 0u; k < list.y; k++) {
        let i = reaching[list.x + k];
        let toward = lamps[i].place.xyz - frame.eye.xyz;
        if any(lamps[i].aim.xyz != vec3f(0.0)) {
            // Along what the eye sees of the ball that it may light.
            let range = lamps[i].place.w;
            let middle = dot(toward, to);
            let half = sqrt(max(range * range - dot(toward, toward) + middle * middle, 0.0));
            let first = clamp(middle - half, 0.0, far);
            let last = clamp(middle + half, 0.0, far);
            var sent = vec3f(0.0);
            for (var s = 0; s < 16; s++) {
                let off = to * mix(first, last, (f32(s) + turn) / 16.0) - toward;
                let away = max(length(off), 0.0001);
                let fade = clamp(1.0 - away / range, 0.0, 1.0);
                sent += fade * fade * narrowed(i, off / away) * thrown(i, off / away);
            }
            light += lamps[i].color.rgb * sent / 16.0 * (last - first) * thick * 0.15;
            continue;
        }
        let near = distance(to * clamp(dot(toward, to), 0.0, far), toward);
        let fade = clamp(1.0 - near / (lamps[i].place.w * 0.5), 0.0, 1.0);
        light += lamps[i].color.rgb * fade * fade * thick * 0.15;
    }
    return light;
}
// What was drawn behind a pixel of glass, moved against the slope of its surface.
fn bent(world: vec3f, normal: vec3f, how: f32, pixel: vec2f) -> vec3f {
    let here = frame.view * vec4f(world, 1.0);
    let out = frame.view * vec4f(world + normal * 0.3 * how, 1.0);
    let way = (here.xy / here.w - out.xy / out.w) * vec2f(0.5, -0.5);
    let size = vec2f(textureDimensions(behind));
    let at = clamp(pixel + way * size, vec2f(0.0), size - 1.0);
    return textureLoad(behind, vec2i(at), 0).rgb;
}
@fragment fn fs(v: Out, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let uv = select(v.uv, tiled(v), v.pattern.w == 3.0);
    let drawn = textureSample(image, image_sampler, uv);
    let texel = drawn * v.color;
    let map = textureSample(relief, image_sampler, uv).xyz;
    let shines = textureSample(shining, image_sampler, uv).rgb;
    var shine = textureSample(finish, image_sampler, uv).rgb;
    if v.pattern.w != 4.0 { shine = vec3f(1.0); }
    shine = select(shine, vec3f(1.0), vec3<bool>(false, v.pattern.x == 0.0, v.pattern.y == 0.0));
    let real = frame.sun_color.w == 1.0;
    // Before any pixel is dropped: it looks at its neighbors.
    var normal = normalize(v.normal) * select(-1.0, 1.0, front);
    let rough = bumped(normal, v.world, uv, map);
    // Without a map there is one flat pixel, which rounds a little off level.
    if real || textureDimensions(relief).x > 1u { normal = rough; }
    let at = Point(v.world, v.local, normalize(v.normal), uv, frame.ambient.w, v.measure);
    let look = surface(at, Surface(patterned(v, texel.rgb), texel.a, normal,
        v.glow.w * shine.g, v.sides.w * shine.b, v.glow.rgb, vec3f(0.0), 0.0));
    if look.alpha < v.sides.y || (!front && v.sides.x <= 0.0) { discard; }
    if any(look.normal != normal) { normal = normalize(look.normal); }
    let roughness = look.roughness;
    let metal = look.metal;
    var base = lit(look.color);
    base = painted(base, v.world, normalize(v.normal), dpdx(v.world), dpdy(v.world));
    let to_eye = select(normalize(frame.eye.xyz - v.world), -frame.look.xyz, frame.look.w == 1.0);

    let open = sunlit(v.world, normalize(v.normal), frame.ground.w);
    var light: vec3f;
    if real {
        light = around(v.world, base, roughness, metal, normal, to_eye) * shine.r
            + physical(base, roughness, metal, normal, to_eye, frame.sun.xyz)
                * frame.sun_color.rgb * open;
    } else {
        light = base * frame.ambient.rgb * under_sky(v.world, normal)
            + answer(base, roughness, normal, to_eye, frame.sun.xyz) * frame.sun_color.rgb * open;
    }
    // Only of the sun. Its own thickness does not shade it: the shadow is read a
    // step toward the sun.
    if any(look.through > vec3f(0.0)) {
        let facing = dot(normal, frame.sun.xyz);
        let around_it = max((facing + 0.5) / 1.5, 0.0) - max(facing, 0.0) + max(-facing, 0.0) * 0.7;
        let past = sunlit(v.world + frame.sun.xyz * 0.3, frame.sun.xyz, frame.ground.w);
        light += lit(look.through) * frame.sun_color.rgb * around_it * past;
    }
    if look.sheen > 0.0 {
        let rim = pow(1.0 - clamp(dot(normal, to_eye), 0.0, 1.0), 4.0);
        let falls = frame.ambient.rgb + frame.sun_color.rgb * open * max(dot(normal, frame.sun.xyz), 0.0);
        light += base * falls * rim * look.sheen * 1.5;
    }
    let list = lamps_at(v.world);
    for (var k = 0u; k < list.y; k++) {
        let i = reaching[list.x + k];
        let away = lamps[i].place.xyz - v.world;
        let distance = max(length(away), 0.0001);
        let fade = clamp(1.0 - distance / lamps[i].place.w, 0.0, 1.0);
        let inside = narrowed(i, -away / distance);
        if inside == 0.0 { continue; }
        var gives: vec3f;
        if real {
            gives = physical(base, roughness, metal, normal, to_eye, away / distance);
        } else {
            gives = answer(base, roughness, normal, to_eye, away / distance);
        }
        var seen = 1.0;
        let maps = u32(lamps[i].color.w);
        if maps > 0u && fade > 0.0 {
            seen = lamp_open(maps - 1u, lamps[i].place.xyz, v.world, normalize(v.normal));
        }
        light += gives * lamps[i].color.rgb * fade * fade * inside * seen
            * thrown(i, -away / distance);
    }
    // The realistic look stays as light: the tone curve comes after, over the image.
    // A picture of the game shines through itself, not as one flat color.
    let glow = lit(look.glow) * select(vec3f(1.0), lit(drawn.rgb), v.pattern.w == 3.0);
    var color = relight(at, look, light) + glow + lit(shines);
    if !real { color = shown(color); }
    if frame.fog_end.x > 0.0 {
        let away = distance(v.world, frame.eye.xyz) - frame.fog.w;
        let span = max(frame.fog_end.x - frame.fog.w, 0.001);
        var fog = frame.fog.rgb;
        if real { fog = lit(fog); }
        color = mix(color, fog, clamp(away / span, 0.0, 1.0));
    }
    // What mixes with what is behind writes no depth, so it takes its own here; the
    // rest gets it from `mist_add`, after all the solid things.
    let mixes = v.sides.x < 0.0 || v.sides.y < 0.0 || v.sides.z < 1.0;
    if mixes && frame.fog_end.w > 0.0 {
        var mist = aired(v.world, v.position.xy);
        if real { mist = lit(mist); }
        color += mist;
    }
    var alpha = v.sides.z;
    if v.sides.x < 0.0 {
        // What is behind, taken from where the slope of the surface points to,
        // tinted by its color, under the surface itself.
        let through = bent(v.world, normal, -v.sides.x, v.position.xy);
        color = mix(through * mix(vec3f(1.0), base, 0.5), color, alpha);
        alpha = 1.0;
    }
    if v.sides.y < 0.0 { alpha *= look.alpha; }
    // For `shape.wgsl`: 1 minus how much this solid pixel mirrors.
    if frame.fog_end.z > 0.0 && alpha >= 1.0 && v.sides.y >= 0.0 {
        let polish = clamp(1.0 - roughness, 0.0, 1.0);
        let f0 = mix(0.04, dot(base, vec3f(0.299, 0.587, 0.114)), metal);
        let f = f0 + (1.0 - f0) * pow(1.0 - clamp(dot(normal, to_eye), 0.0, 1.0), 5.0);
        alpha = 1.0 - f * polish * polish;
    }
    return vec4f(color, alpha);
}

// `Sky::shafts`, after the solid things: `aired` once for each block of four pixels,
// with in the alpha how far that is, then added to each pixel from the blocks
// around it that are as far as it.
@group(2) @binding(0) var scene_depth: texture_depth_2d;
@group(2) @binding(1) var<uniform> back: mat4x4f;
// Instead of `scene_depth`, with `Sky::msaa`.
@group(2) @binding(2) var scene_samples: texture_depth_multisampled_2d;
@group(3) @binding(0) var half_mist: texture_2d<f32>;

@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, 1.0 - f32(i & 2u) * 2.0, 0.0, 1.0);
}

// The point of the world at `depth` under a pixel of an image `size` large.
fn under(at: vec2i, size: vec2i, depth: f32) -> vec3f {
    let uv = (vec2f(at) + 0.5) / vec2f(size);
    let p = back * vec4f(uv * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0), depth, 1.0);
    return p.xyz / p.w;
}

@fragment fn mist(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(scene_depth));
    let at = min(vec2i(position.xy) * 2, size - 1);
    let depth = textureLoad(scene_depth, at, 0);
    // The background has no air before it.
    if depth == 1.0 { return vec4f(0.0, 0.0, 0.0, 60000.0); }
    let world = under(at, size, depth);
    var light = aired(world, position.xy);
    if frame.sun_color.w == 1.0 { light = lit(light); }
    return vec4f(light, distance(world, frame.eye.xyz));
}

// The mist of a pixel that shows something `away` far.
fn added(pixel: vec2i, away: f32) -> vec3f {
    let last = vec2i(textureDimensions(half_mist)) - 1;
    // Block `n` was read at the pixel `2n`.
    let part = vec2f(pixel % 2) * 0.5;
    var sum = vec3f(0.0);
    var weight = 0.0;
    for (var k = 0; k < 4; k++) {
        let step = vec2i(k % 2, k / 2);
        let one = textureLoad(half_mist, min(pixel / 2 + step, last), 0);
        let near = select(1.0 - part, part, step == vec2i(1));
        let w = (near.x * near.y + 0.001) / (0.01 + abs(one.a - away) / away);
        sum += one.rgb * w;
        weight += w;
    }
    return sum / weight;
}

@fragment fn mist_add(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let pixel = vec2i(position.xy);
    let depth = textureLoad(scene_depth, pixel, 0);
    if depth == 1.0 { discard; }
    let world = under(pixel, vec2i(textureDimensions(scene_depth)), depth);
    return vec4f(added(pixel, distance(world, frame.eye.xyz)), 0.0);
}

// With `Sky::msaa`, each sample by itself, or the edges against the background are
// steps in the mist.
@fragment fn mist_add_many(
    @builtin(position) position: vec4f, @builtin(sample_index) sample: u32,
) -> @location(0) vec4f {
    let pixel = vec2i(position.xy);
    let depth = textureLoad(scene_samples, pixel, sample);
    if depth == 1.0 { discard; }
    let world = under(pixel, vec2i(textureDimensions(scene_samples)), depth);
    return vec4f(added(pixel, distance(world, frame.eye.xyz)), 0.0);
}
