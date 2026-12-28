// `Sky::mist` and `Sky::clouds`: the air over everything and the clouds where the
// sky shows. In the alpha, how much of what is behind still comes through.
struct Weather {
    // From the screen back to the world.
    back: mat4x4f,
    // In w, the seconds of the game.
    eye: vec4f,
    // Toward the sun; in w, how thick the mist is.
    sun: vec4f,
    // In w, how high the mist reaches, in metres.
    sun_color: vec4f,
    // In w, how much of the sky the clouds cover.
    ambient: vec4f,
    // In x, the samples of the mist.
    mist: vec4f,
}
@group(0) @binding(0) var<uniform> weather: Weather;
@group(0) @binding(1) var depth: texture_depth_2d;

@vertex fn whole(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32((i << 1u) & 2u) * 2.0 - 1.0, f32(i & 2u) * 2.0 - 1.0, 0.0, 1.0);
}

fn random(p: vec3f) -> f32 {
    let q = fract(p * 0.3183099 + vec3f(0.1, 0.2, 0.3)) * 17.0;
    return fract(q.x * q.y * q.z * (q.x + q.y + q.z));
}

fn noise(p: vec3f) -> f32 {
    let cell = floor(p);
    let part = fract(p);
    let s = part * part * (3.0 - 2.0 * part);
    var sum = 0.0;
    for (var k = 0u; k < 8u; k++) {
        let next = vec3f(vec3u(k, k >> 1u, k >> 2u) & vec3u(1u));
        let share = mix(1.0 - s, s, next);
        sum += share.x * share.y * share.z * random(cell + next);
    }
    return sum;
}

fn shapes(p: vec3f) -> f32 {
    return noise(p) * 0.5 + noise(p * 2.03) * 0.25 + noise(p * 4.01) * 0.15 + noise(p * 8.05) * 0.1;
}

@fragment fn air(@builtin(position) position: vec4f) -> @location(0) vec4f {
    let size = vec2i(textureDimensions(depth));
    let d = textureLoad(depth, min(vec2i(position.xy), size - 1), 0);
    let screen = position.xy / vec2f(size) * vec2f(2.0, -2.0) + vec2f(-1.0, 1.0);
    let near = weather.back * vec4f(screen, 0.0, 1.0);
    let far = weather.back * vec4f(screen, d, 1.0);
    let origin = near.xyz / near.w;
    let way = far.xyz / far.w - origin;
    let dir = normalize(way);
    let time = weather.eye.w;
    var color = vec3f(0.0);
    var through = 1.0;
    // A layer 600 m up, seen where nothing stands before the sky.
    if weather.ambient.w > 0.0 && d >= 1.0 && dir.y > 0.02 {
        let at = origin + dir * ((600.0 - origin.y) / dir.y);
        let q = vec3f(at.x / 350.0 + time * 0.012, 0.0, at.z / 350.0);
        let thick = shapes(q);
        let edge = 0.8 - weather.ambient.w * 0.6;
        let cover = smoothstep(edge, edge + 0.2, thick) * smoothstep(0.02, 0.2, dir.y);
        // Brighter on the side of the sun.
        let toward = shapes(q + vec3f(weather.sun.x, 0.0, weather.sun.z) * 0.15);
        let shone = clamp(0.5 + (thick - toward) * 3.0, 0.1, 1.0) * step(0.0, weather.sun.y);
        color = (weather.ambient.rgb + weather.sun_color.rgb * shone) * cover;
        through = 1.0 - cover;
    }
    if weather.sun.w > 0.0 {
        let reach = select(min(length(way), 80.0), 80.0, d >= 1.0);
        let steps = i32(weather.mist.x);
        let pace = reach / f32(steps);
        let turn = fract(52.9829189 * fract(dot(position.xy, vec2f(0.06711056, 0.00583715))));
        var clear = 1.0;
        for (var i = 0; i < steps; i++) {
            let at = origin + dir * (f32(i) + turn) * pace;
            let uneven = 0.3 + 1.4 * noise(at * 0.25 + vec3f(time * 0.15, 0.0, time * 0.06));
            let density = weather.sun.w * 0.08 * uneven * exp(-max(at.y, 0.0) / weather.sun_color.w);
            clear *= exp(-density * pace);
        }
        // More toward the sun, as in real mist.
        let ahead = pow(max(dot(dir, weather.sun.xyz), 0.0), 8.0);
        let light = weather.ambient.rgb + weather.sun_color.rgb * (0.3 + 0.7 * ahead);
        color = color * clear + light * (1.0 - clear);
        through *= clear;
    }
    return vec4f(color, through);
}
